//! Persistent JSON history store for forecast simulations (`<runs_dir>/.store`).
//!
//! Shared cleanly between `colm-cli forecast-runs-*` (desktop Tauri sidecar / CLI)
//! and `colm-cli forecast-serve` (browser/IDE web server) so runs persist across
//! page reloads and runtimes without touching historical hindcast databases.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use colm_forecast::{ForecastReport, ForecastWarmStateBundle};
use serde::{Deserialize, Serialize};
use serde_json::Value;

static STORE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn store_mutex() -> &'static Mutex<()> {
    STORE_LOCK.get_or_init(|| Mutex::new(()))
}

struct StoreTxGuard {
    _inproc: MutexGuard<'static, ()>,
    _file: Option<fs::File>,
}

fn lock_store_write(runs_dir: &Path) -> Result<StoreTxGuard> {
    let inproc = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let dir = store_dir(runs_dir);
    fs::create_dir_all(&dir)
        .with_context(|| format!("Failed creating forecast store dir {}", dir.display()))?;
    let file = colm_case::file_lock::exclusive(&dir.join(".store.lock"))?;
    Ok(StoreTxGuard {
        _inproc: inproc,
        _file: Some(file),
    })
}

fn lock_store_read(runs_dir: &Path) -> StoreTxGuard {
    let inproc = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let dir = store_dir(runs_dir);
    let file = if dir.is_dir() {
        colm_case::file_lock::exclusive(&dir.join(".store.lock")).ok()
    } else {
        None
    };
    StoreTxGuard {
        _inproc: inproc,
        _file: file,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastRunSummary {
    pub id: String,
    pub saved_at_iso: String,
    pub site_name: String,
    pub source_id: String,
    pub source_label: String,
    pub spatial_mode: String,
    pub latitude: f64,
    pub longitude: f64,
    pub peak_level: String,
    pub peak_score: f64,
    pub forecast_precip_total_mm: f64,
    pub colm_executed: bool,
    pub hydro_coupled: bool,
    pub active_cells: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forcing_nc_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastRunRecord {
    pub summary: ForecastRunSummary,
    #[serde(default)]
    pub params: Value,
    pub report: ForecastReport,
}

pub fn default_runs_dir() -> PathBuf {
    if let Ok(raw) = std::env::var("COLM_FORECAST_RUNS_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join("CoLM-cases").join("forecast");
    }
    if let Some(home) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join("CoLM-cases").join("forecast");
    }
    std::env::temp_dir().join("colm-forecast-runs")
}

pub fn sanitize_run_id(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        bail!("Invalid forecast run id length");
    }
    if trimmed.starts_with('.') || trimmed.contains("..") {
        bail!("Forecast run id must not start with '.' or contain '..'");
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        bail!("Forecast run id contains unsupported characters");
    }
    Ok(trimmed.to_string())
}

pub fn generate_run_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("fc_{millis}_{seq}")
}

pub fn now_epoch_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn epoch_to_iso_utc(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

pub fn now_iso_utc() -> String {
    epoch_to_iso_utc(now_epoch_s())
}

fn store_dir(runs_dir: &Path) -> PathBuf {
    runs_dir.join(".store")
}

fn index_path(runs_dir: &Path) -> PathBuf {
    store_dir(runs_dir).join("index.json")
}

fn schedule_path(runs_dir: &Path) -> PathBuf {
    store_dir(runs_dir).join("schedule.json")
}

fn alerts_path(runs_dir: &Path) -> PathBuf {
    store_dir(runs_dir).join("alerts.json")
}

fn exposures_path(runs_dir: &Path) -> PathBuf {
    store_dir(runs_dir).join("exposures.json")
}

fn observations_path(runs_dir: &Path) -> PathBuf {
    store_dir(runs_dir).join("observations.json")
}

fn warm_states_dir(runs_dir: &Path) -> PathBuf {
    runs_dir.join(".warm_states")
}

fn record_path(runs_dir: &Path, id: &str) -> PathBuf {
    store_dir(runs_dir).join(format!("{id}.json"))
}

fn format_coord_slug(val: f64, pos: char, neg: char) -> String {
    let hemi = if val < 0.0 { neg } else { pos };
    let centi = (val.abs() * 100.0).round() as u64;
    format!("{centi}{hemi}")
}

fn warm_domain_slug(report: &ForecastReport) -> String {
    if let Some(reg) = report.regional.as_ref() {
        format!(
            "{}_{}_{}_{}_{}",
            reg.spatial_mode,
            format_coord_slug(reg.bbox[0], 'N', 'S'),
            format_coord_slug(reg.bbox[1], 'E', 'W'),
            format_coord_slug(reg.bbox[2], 'N', 'S'),
            format_coord_slug(reg.bbox[3], 'E', 'W'),
        )
    } else {
        format!(
            "point_{}_{}",
            format_coord_slug(report.latitude, 'N', 'S'),
            format_coord_slug(report.longitude, 'E', 'W'),
        )
    }
}

fn copy_self_contained_warm_snapshot(
    src_snap: &Path,
    dest_dir: &Path,
    overwrite_equal_epoch: bool,
) -> Result<()> {
    copy_warm_snapshot_with_publish(src_snap, dest_dir, overwrite_equal_epoch, write_atomic)
}

fn copy_warm_snapshot_with_publish(
    src_snap: &Path,
    dest_dir: &Path,
    overwrite_equal_epoch: bool,
    publish: impl FnOnce(&Path, &[u8]) -> Result<()>,
) -> Result<()> {
    let raw = fs::read_to_string(src_snap)?;
    let mut bundle: ForecastWarmStateBundle = serde_json::from_str(&raw)?;
    if bundle.cells.is_empty() {
        return Ok(());
    }
    let dest_snap = dest_dir.join("t0_state_snapshot.json");
    if dest_snap.is_file() {
        if let Ok(existing_raw) = fs::read_to_string(&dest_snap) {
            if let Ok(existing) = serde_json::from_str::<ForecastWarmStateBundle>(&existing_raw) {
                if !existing.cells.is_empty() {
                    if bundle.valid_t0_epoch_s < existing.valid_t0_epoch_s {
                        return Ok(());
                    }
                    if bundle.valid_t0_epoch_s == existing.valid_t0_epoch_s {
                        if !overwrite_equal_epoch {
                            return Ok(());
                        }
                        if !existing.saved_at_utc.is_empty()
                            && !bundle.saved_at_utc.is_empty()
                            && bundle.saved_at_utc < existing.saved_at_utc
                        {
                            return Ok(());
                        }
                    }
                }
            }
        }
    }
    let restart_dir = dest_dir.join("colm_t0_restart");
    fs::create_dir_all(&restart_dir)?;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let generation = restart_dir.join(format!("generation-{}-{nanos}-{seq}", std::process::id()));
    fs::create_dir(&generation)?;
    let result = (|| {
        for (index, cell) in bundle.cells.iter_mut().enumerate() {
            let Some(src_nc) = cell.t0_restart_nc.as_deref() else {
                continue;
            };
            let dst_nc = generation.join(format!("cell_{index:04}.nc"));
            fs::copy(src_nc, &dst_nc)
                .with_context(|| format!("Failed archiving warm restart {src_nc}"))?;
            cell.t0_restart_nc = Some(dst_nc.display().to_string());
        }
        let bytes = serde_json::to_vec_pretty(&bundle)?;
        publish(&dest_snap, &bytes)
    })();
    if let Err(error) = result {
        let _ = fs::remove_dir_all(&generation);
        return Err(error);
    }
    // The committed JSON only references this generation; older files are now disposable.
    if let Ok(entries) = fs::read_dir(&restart_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path == generation {
                continue;
            }
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("generation-")
                && path.is_dir()
            {
                let _ = fs::remove_dir_all(path);
            } else if path.extension().is_some_and(|ext| ext == "nc") && path.is_file() {
                let _ = fs::remove_file(path);
            }
        }
    }
    Ok(())
}

fn archive_warm_snapshot_unlocked(
    runs_dir: &Path,
    id: &str,
    report: &ForecastReport,
    overwrite_equal_epoch: bool,
) -> Result<()> {
    let mut candidates = vec![
        runs_dir.join(id).join("t0_state_snapshot.json"),
        runs_dir
            .join("jobs")
            .join(id)
            .join("t0_state_snapshot.json"),
    ];
    let nc_trimmed = report.forcing_nc_path.trim();
    if !nc_trimmed.is_empty() {
        if let Some(parent) = Path::new(nc_trimmed).parent() {
            candidates.push(parent.join("t0_state_snapshot.json"));
        }
    }
    let Some(src_snap) = candidates.into_iter().find(|p| p.is_file()) else {
        return Ok(());
    };
    let dest_dir = warm_states_dir(runs_dir).join(warm_domain_slug(report));
    copy_self_contained_warm_snapshot(&src_snap, &dest_dir, overwrite_equal_epoch)?;

    // Keep at most 32 domain warm-state directories on disk (prune oldest mtime first).
    let root = warm_states_dir(runs_dir);
    if let Ok(entries) = fs::read_dir(&root) {
        let mut dirs: Vec<(SystemTime, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if !p.is_dir() {
                    return None;
                }
                let modified = fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                Some((modified, p))
            })
            .collect();
        if dirs.len() > 32 {
            dirs.sort_by_key(|(m, _)| *m);
            let remove_count = dirs.len() - 32;
            for (_, old_dir) in dirs.into_iter().take(remove_count) {
                let _ = fs::remove_dir_all(old_dir);
            }
        }
    }
    Ok(())
}

fn cleanup_run_artifacts_unlocked(runs_dir: &Path, id: &str) {
    for dir in [runs_dir.join(id), runs_dir.join("jobs").join(id)] {
        if dir.is_dir() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

fn risk_rank(level: &str) -> u8 {
    match level {
        "danger" => 3,
        "warning" => 2,
        "watch" => 1,
        _ => 0,
    }
}

pub fn summarize_report(
    id: &str,
    saved_at_iso: String,
    report: &ForecastReport,
) -> ForecastRunSummary {
    let mut peak_level = "normal".to_string();
    let mut peak_score = 0.0_f64;
    for h in &report.hazards {
        let cur_rank = risk_rank(&h.level);
        let best_rank = risk_rank(&peak_level);
        if cur_rank > best_rank || (cur_rank == best_rank && h.score > peak_score) {
            peak_level = h.level.clone();
            peak_score = h.score;
        }
    }
    if let Some(reg) = &report.regional {
        if risk_rank(&reg.hotspot_level) > risk_rank(&peak_level) || reg.hotspot_score > peak_score
        {
            peak_score = peak_score.max(reg.hotspot_score);
            if risk_rank(&reg.hotspot_level) > risk_rank(&peak_level) {
                peak_level = reg.hotspot_level.clone();
            }
        }
    }
    let spatial_mode = report
        .regional
        .as_ref()
        .map(|r| r.spatial_mode.clone())
        .unwrap_or_else(|| "point".to_string());
    let active_cells = report
        .regional
        .as_ref()
        .map(|r| r.active_cells)
        .unwrap_or(1);
    let hydro_coupled =
        report.summary.hydro_coupled || report.regional.as_ref().is_some_and(|r| r.hydro_coupled);

    ForecastRunSummary {
        id: id.to_string(),
        saved_at_iso,
        site_name: report.site_name.clone(),
        source_id: report.source_id.clone(),
        source_label: report.source_label.clone(),
        spatial_mode,
        latitude: report.latitude,
        longitude: report.longitude,
        peak_level,
        peak_score,
        forecast_precip_total_mm: report.summary.forecast_precip_total_mm,
        colm_executed: report.summary.colm_executed,
        hydro_coupled,
        active_cells,
        forcing_nc_path: (!report.forcing_nc_path.trim().is_empty())
            .then(|| report.forcing_nc_path.clone()),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("tmp.{}.{nanos}.{seq}", std::process::id()));
    if let Err(err) = fs::write(&tmp, bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("Failed writing temp file {}", tmp.display()));
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("Failed renaming into {}", path.display()));
    }
    Ok(())
}

fn sort_summaries(items: &mut [ForecastRunSummary]) {
    items.sort_by(|a, b| {
        b.saved_at_iso
            .cmp(&a.saved_at_iso)
            .then_with(|| b.id.cmp(&a.id))
    });
}

fn rebuild_index_unlocked(runs_dir: &Path) -> Result<Vec<ForecastRunSummary>> {
    let dir = store_dir(runs_dir);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name == "index.json"
            || name == "schedule.json"
            || name == "alerts.json"
            || name == "exposures.json"
            || name == "observations.json"
            || !name.ends_with(".json")
            || name.contains(".tmp.")
        {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(rec) = serde_json::from_str::<ForecastRunRecord>(&raw) {
                items.push(rec.summary);
            }
        }
    }
    sort_summaries(&mut items);
    if !items.is_empty() {
        let bytes = serde_json::to_vec_pretty(&items)?;
        let _ = write_atomic(&index_path(runs_dir), &bytes);
    }
    Ok(items)
}

pub fn list_runs(runs_dir: &Path) -> Result<Vec<ForecastRunSummary>> {
    let _guard = lock_store_write(runs_dir)?;
    let idx = index_path(runs_dir);
    if idx.is_file() {
        if let Ok(raw) = fs::read_to_string(&idx) {
            if let Ok(mut items) = serde_json::from_str::<Vec<ForecastRunSummary>>(&raw) {
                items.retain(|item| {
                    sanitize_run_id(&item.id).is_ok() && record_path(runs_dir, &item.id).is_file()
                });
                sort_summaries(&mut items);
                return Ok(items);
            }
        }
    }
    rebuild_index_unlocked(runs_dir)
}

pub fn get_run(runs_dir: &Path, id: &str) -> Result<ForecastRunRecord> {
    let id = sanitize_run_id(id)?;
    let _guard = lock_store_read(runs_dir);
    let path = record_path(runs_dir, &id);
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("Forecast run '{id}' not found at {}", path.display()))?;
    serde_json::from_str(&raw).with_context(|| format!("Corrupt forecast run record '{id}'"))
}

pub fn save_run(
    runs_dir: &Path,
    requested_id: Option<&str>,
    saved_at_iso: Option<String>,
    params: Value,
    report: ForecastReport,
) -> Result<ForecastRunRecord> {
    let id = match requested_id {
        Some(raw) if !raw.trim().is_empty() => sanitize_run_id(raw)?,
        _ => generate_run_id(),
    };
    let saved_at = saved_at_iso
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(now_iso_utc);
    let summary = summarize_report(&id, saved_at, &report);
    let record = ForecastRunRecord {
        summary: summary.clone(),
        params,
        report,
    };

    let _guard = lock_store_write(runs_dir)?;
    archive_warm_snapshot_unlocked(runs_dir, &id, &record.report, true)?;
    let rec_bytes = serde_json::to_vec(&record)?;
    write_atomic(&record_path(runs_dir, &id), &rec_bytes)?;

    let idx = index_path(runs_dir);
    let mut items: Vec<ForecastRunSummary> = if idx.is_file() {
        fs::read_to_string(&idx)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    } else {
        rebuild_index_unlocked(runs_dir).unwrap_or_default()
    };
    items.retain(|existing| existing.id != id);
    items.push(summary);
    sort_summaries(&mut items);
    items.truncate(200);
    let idx_bytes = serde_json::to_vec_pretty(&items)?;
    write_atomic(&idx, &idx_bytes)?;

    Ok(record)
}

pub fn delete_run(runs_dir: &Path, id: &str) -> Result<bool> {
    let id = sanitize_run_id(id)?;
    let _guard = lock_store_write(runs_dir)?;
    let path = record_path(runs_dir, &id);
    if path.is_file() {
        let rec: ForecastRunRecord = serde_json::from_slice(&fs::read(&path)?)?;
        archive_warm_snapshot_unlocked(runs_dir, &id, &rec.report, false)?;
    }
    cleanup_run_artifacts_unlocked(runs_dir, &id);
    let existed = if path.is_file() {
        fs::remove_file(&path)
            .with_context(|| format!("Failed deleting forecast run '{}'", path.display()))?;
        true
    } else {
        false
    };

    let idx = index_path(runs_dir);
    if idx.is_file() {
        if let Ok(raw) = fs::read_to_string(&idx) {
            if let Ok(mut items) = serde_json::from_str::<Vec<ForecastRunSummary>>(&raw) {
                items.retain(|item| item.id != id);
                let idx_bytes = serde_json::to_vec_pretty(&items)?;
                let _ = write_atomic(&idx, &idx_bytes);
            }
        }
    }
    Ok(existed)
}

fn default_past_days() -> u32 {
    2
}

fn default_forecast_days() -> u32 {
    7
}

fn default_spatial_mode() -> String {
    "point".to_string()
}

fn default_interval_min() -> u32 {
    360
}

fn default_retention_runs() -> usize {
    24
}

fn default_alert_min_level() -> String {
    "warning".to_string()
}

pub fn normalize_alert_min_level(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "watch" => "watch".to_string(),
        "danger" => "danger".to_string(),
        _ => "warning".to_string(),
    }
}

fn default_hydro_coupled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastScheduleJobSpec {
    pub site_name: String,
    pub lat: f64,
    pub lon: f64,
    pub source_id: String,
    pub source_label: String,
    #[serde(default = "default_past_days")]
    pub past_days: u32,
    #[serde(default = "default_forecast_days")]
    pub forecast_days: u32,
    #[serde(default)]
    pub run_colm: bool,
    #[serde(default = "default_hydro_coupled")]
    pub hydro_coupled: bool,
    #[serde(default = "default_spatial_mode")]
    pub spatial_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_step_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polygon: Option<Vec<[f64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landtype: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rawdata_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub init_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physics_json: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_json: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastScheduleConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_interval_min")]
    pub interval_min: u32,
    #[serde(default = "default_retention_runs")]
    pub retention_runs: usize,
    #[serde(default = "default_alert_min_level")]
    pub alert_min_level: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<ForecastScheduleJobSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at_iso: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_epoch_s: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_epoch_s: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at_iso: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl Default for ForecastScheduleConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_min: default_interval_min(),
            retention_runs: default_retention_runs(),
            alert_min_level: default_alert_min_level(),
            webhook_url: None,
            job: None,
            last_run_at_iso: None,
            last_run_epoch_s: None,
            next_run_epoch_s: None,
            next_run_at_iso: None,
            last_job_id: None,
            last_run_id: None,
            last_status: Some("idle".to_string()),
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExposureAlertBreach {
    pub exposure_id: String,
    pub name: String,
    pub category: String,
    pub level: String,
    pub lead_hours: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_discharge_m3s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_fos: Option<f64>,
    pub max_precip_mm_h: f64,
    pub reason_zh: String,
    pub reason_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastAlertRecord {
    pub id: String,
    pub created_at_iso: String,
    pub run_id: String,
    pub site_name: String,
    pub source_label: String,
    pub hazard_type: String,
    pub level: String,
    pub score: f64,
    pub title: String,
    pub detail: String,
    #[serde(default)]
    pub webhook_attempted: bool,
    #[serde(default)]
    pub webhook_delivered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_error: Option<String>,
    #[serde(default)]
    pub acknowledged: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exposure_breaches: Vec<ExposureAlertBreach>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastScheduleStateResponse {
    pub schedule: ForecastScheduleConfig,
    pub alerts: Vec<ForecastAlertRecord>,
    pub unread_alert_count: usize,
}

fn load_schedule_unlocked(runs_dir: &Path) -> ForecastScheduleConfig {
    let path = schedule_path(runs_dir);
    if path.is_file() {
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<ForecastScheduleConfig>(&raw) {
                cfg.interval_min = cfg.interval_min.clamp(5, 1440);
                cfg.retention_runs = cfg.retention_runs.clamp(1, 200);
                cfg.alert_min_level = normalize_alert_min_level(&cfg.alert_min_level);
                return cfg;
            }
        }
    }
    ForecastScheduleConfig::default()
}

fn load_alerts_unlocked(runs_dir: &Path) -> Vec<ForecastAlertRecord> {
    let path = alerts_path(runs_dir);
    if path.is_file() {
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(items) = serde_json::from_str::<Vec<ForecastAlertRecord>>(&raw) {
                return items;
            }
        }
    }
    Vec::new()
}

pub fn load_schedule(runs_dir: &Path) -> ForecastScheduleConfig {
    let _guard = lock_store_read(runs_dir);
    load_schedule_unlocked(runs_dir)
}

pub fn seed_default_interval_if_missing(runs_dir: &Path, interval_min: u32) -> Result<()> {
    let _guard = lock_store_write(runs_dir)?;
    let path = schedule_path(runs_dir);
    if !path.is_file() {
        let cfg = ForecastScheduleConfig {
            interval_min: interval_min.clamp(5, 1440),
            ..Default::default()
        };
        let bytes = serde_json::to_vec_pretty(&cfg)?;
        write_atomic(&path, &bytes)?;
    }
    Ok(())
}

pub fn get_schedule_state(runs_dir: &Path) -> ForecastScheduleStateResponse {
    let _guard = lock_store_read(runs_dir);
    let schedule = load_schedule_unlocked(runs_dir);
    let alerts = load_alerts_unlocked(runs_dir);
    let unread_alert_count = alerts.iter().filter(|a| !a.acknowledged).count();
    ForecastScheduleStateResponse {
        schedule,
        alerts,
        unread_alert_count,
    }
}

pub fn save_schedule_user_update(
    runs_dir: &Path,
    mut incoming: ForecastScheduleConfig,
) -> Result<ForecastScheduleConfig> {
    if let Some(url) = incoming.webhook_url.as_mut() {
        let trimmed = url.trim().to_string();
        if trimmed.is_empty() {
            incoming.webhook_url = None;
        } else {
            if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
                bail!("Alert webhook URL must start with http:// or https://");
            }
            *url = trimmed;
        }
    }
    incoming.interval_min = incoming.interval_min.clamp(5, 1440);
    incoming.retention_runs = incoming.retention_runs.clamp(1, 200);
    incoming.alert_min_level = normalize_alert_min_level(&incoming.alert_min_level);

    let _guard = lock_store_write(runs_dir)?;
    let prev = load_schedule_unlocked(runs_dir);

    // Preserve runtime status & telemetry managed by the scheduler loop.
    incoming.last_run_at_iso = prev.last_run_at_iso;
    incoming.last_run_epoch_s = prev.last_run_epoch_s;
    incoming.last_job_id = prev.last_job_id;
    incoming.last_run_id = prev.last_run_id;
    incoming.last_status = prev.last_status.or_else(|| Some("idle".to_string()));
    incoming.last_error = prev.last_error;

    if incoming.enabled && incoming.job.is_some() {
        let next = now_epoch_s() + (incoming.interval_min as i64) * 60;
        incoming.next_run_epoch_s = Some(next);
        incoming.next_run_at_iso = Some(epoch_to_iso_utc(next));
    } else {
        incoming.next_run_epoch_s = None;
        incoming.next_run_at_iso = None;
    }

    let bytes = serde_json::to_vec_pretty(&incoming)?;
    write_atomic(&schedule_path(runs_dir), &bytes)?;
    Ok(incoming)
}

pub fn update_schedule_runtime(
    runs_dir: &Path,
    mut f: impl FnMut(&mut ForecastScheduleConfig),
) -> Result<ForecastScheduleConfig> {
    let _guard = lock_store_write(runs_dir)?;
    let mut cfg = load_schedule_unlocked(runs_dir);
    f(&mut cfg);
    let bytes = serde_json::to_vec_pretty(&cfg)?;
    write_atomic(&schedule_path(runs_dir), &bytes)?;
    Ok(cfg)
}

pub fn acknowledge_alerts(
    runs_dir: &Path,
    ids: Option<&[String]>,
) -> Result<Vec<ForecastAlertRecord>> {
    let _guard = lock_store_write(runs_dir)?;
    let mut alerts = load_alerts_unlocked(runs_dir);
    for alert in &mut alerts {
        match ids {
            None => alert.acknowledged = true,
            Some(target_ids) if target_ids.iter().any(|id| id == &alert.id) => {
                alert.acknowledged = true;
            }
            _ => {}
        }
    }
    let bytes = serde_json::to_vec_pretty(&alerts)?;
    write_atomic(&alerts_path(runs_dir), &bytes)?;
    Ok(alerts)
}

fn list_exposures_unlocked(runs_dir: &Path) -> Vec<ForecastExposurePin> {
    let path = exposures_path(runs_dir);
    if path.is_file() {
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(items) = serde_json::from_str::<Vec<ForecastExposurePin>>(&raw) {
                return items;
            }
        }
    }
    Vec::new()
}

fn breach_level_for_step(
    q: Option<f64>,
    fos: Option<f64>,
    precip: f64,
    pin: &ForecastExposurePin,
) -> (&'static str, &'static str) {
    let mut best_rank = 0u8;
    let mut best_level = "normal";
    let mut driver = "none";

    if let Some(qv) = q.filter(|v| v.is_finite() && *v > 0.0) {
        let ratio = qv / pin.warn_discharge_m3s.max(1.0);
        let (r, l) = if ratio >= 1.5 {
            (3, "danger")
        } else if ratio >= 1.0 {
            (2, "warning")
        } else if ratio >= 0.8 {
            (1, "watch")
        } else {
            (0, "normal")
        };
        if r > best_rank {
            best_rank = r;
            best_level = l;
            driver = "discharge";
        }
    }

    if let Some(fv) = fos.filter(|v| v.is_finite() && *v > 0.0) {
        let danger_fos = (pin.warn_fos - 0.20).max(1.0);
        let (r, l) = if fv <= danger_fos {
            (3, "danger")
        } else if fv <= pin.warn_fos {
            (2, "warning")
        } else if fv <= pin.warn_fos + 0.10 {
            (1, "watch")
        } else {
            (0, "normal")
        };
        if r > best_rank {
            best_rank = r;
            best_level = l;
            driver = "fos";
        }
    }

    if precip.is_finite() && precip > 0.0 {
        let ratio = precip / pin.warn_precip_mm_h.max(1.0);
        let (r, l) = if ratio >= 1.6 {
            (3, "danger")
        } else if ratio >= 1.0 {
            (2, "warning")
        } else if ratio >= 0.8 {
            (1, "watch")
        } else {
            (0, "normal")
        };
        if r > best_rank {
            best_level = l;
            driver = "precip";
        }
    }

    (best_level, driver)
}

/// Evaluate pinned critical exposures (`exposures.json`) against the spatial cell or point report.
pub fn evaluate_exposure_breaches(
    pins: &[ForecastExposurePin],
    report: &ForecastReport,
) -> Vec<ExposureAlertBreach> {
    if pins.is_empty() {
        return Vec::new();
    }
    let t0 = report.summary.t0_index;
    let mut breaches = Vec::new();

    for pin in pins {
        if let Some(reg) = report.regional.as_ref() {
            let max_dist = (reg.step_deg * 1.1).max(0.28);
            let mut nearest = None;
            let mut best_d = f64::INFINITY;
            for cell in &reg.cells {
                let d = (cell.lat - pin.lat).hypot(cell.lon - pin.lon);
                if d <= max_dist && d < best_d {
                    best_d = d;
                    nearest = Some(cell);
                }
            }
            let Some(cell) = nearest else {
                continue;
            };
            let mut peak_q: Option<f64> =
                (cell.routed_discharge_peak_m3s > 0.0).then_some(cell.routed_discharge_peak_m3s);
            let mut min_fos: Option<f64> = (cell.slope_fos_min > 0.0).then_some(cell.slope_fos_min);
            let mut max_p = cell.max_precip_1h_mm;
            let mut best_level = "normal";
            let mut best_driver = "none";
            let mut warn_lead: Option<usize> = None;
            let mut watch_lead: Option<usize> = None;

            if let Some(ref cs) = cell.cell_series {
                let n = cs.precip_mm_h.len();
                let start = t0.min(n);
                for idx in start..n {
                    let qv = cs
                        .routed_discharge_m3s
                        .get(idx)
                        .copied()
                        .filter(|v| *v > 0.0);
                    let fv = cs.slope_fos.get(idx).copied().filter(|v| *v > 0.0);
                    let pv = cs.precip_mm_h[idx];
                    if let Some(q) = qv {
                        peak_q = Some(peak_q.map_or(q, |a| a.max(q)));
                    }
                    if let Some(f) = fv {
                        min_fos = Some(min_fos.map_or(f, |a| a.min(f)));
                    }
                    max_p = max_p.max(pv);
                    let (lvl, drv) = breach_level_for_step(qv, fv, pv, pin);
                    let rk = risk_rank(lvl);
                    if rk >= 1 && watch_lead.is_none() {
                        watch_lead = Some(idx - start);
                    }
                    if rk >= 2 && warn_lead.is_none() {
                        warn_lead = Some(idx - start);
                    }
                    if rk > risk_rank(best_level) {
                        best_level = lvl;
                        best_driver = drv;
                    }
                }
            } else {
                let (lvl, drv) = breach_level_for_step(peak_q, min_fos, max_p, pin);
                best_level = lvl;
                best_driver = drv;
            }

            if risk_rank(best_level) >= 1 {
                let lead_hours = if risk_rank(best_level) >= 2 {
                    warn_lead.or(watch_lead)
                } else {
                    watch_lead
                };
                let (reason_zh, reason_en) =
                    format_breach_reason(best_driver, peak_q, min_fos, max_p, pin);
                breaches.push(ExposureAlertBreach {
                    exposure_id: pin.id.clone(),
                    name: pin.name.clone(),
                    category: pin.category.clone(),
                    level: best_level.to_string(),
                    lead_hours,
                    peak_discharge_m3s: peak_q,
                    min_fos,
                    max_precip_mm_h: max_p,
                    reason_zh,
                    reason_en,
                });
            }
        } else {
            let d = (report.latitude - pin.lat).hypot(report.longitude - pin.lon);
            if d > 0.35 {
                continue;
            }
            let n = report.series.precip_mm_h.len();
            let start = t0.min(n);
            let mut peak_q: Option<f64> = None;
            let mut min_fos: Option<f64> = None;
            let mut max_p = 0.0_f64;
            let mut best_level = "normal";
            let mut best_driver = "none";
            let mut warn_lead: Option<usize> = None;
            let mut watch_lead: Option<usize> = None;

            for idx in start..n {
                let qv = report
                    .series
                    .routed_discharge_m3s
                    .get(idx)
                    .copied()
                    .filter(|v| *v > 0.0);
                let fv = report
                    .series
                    .min_slope_fos
                    .get(idx)
                    .copied()
                    .filter(|v| *v > 0.0);
                let pv = report.series.precip_mm_h[idx];
                if let Some(q) = qv {
                    peak_q = Some(peak_q.map_or(q, |a| a.max(q)));
                }
                if let Some(f) = fv {
                    min_fos = Some(min_fos.map_or(f, |a| a.min(f)));
                }
                max_p = max_p.max(pv);
                let (lvl, drv) = breach_level_for_step(qv, fv, pv, pin);
                let rk = risk_rank(lvl);
                if rk >= 1 && watch_lead.is_none() {
                    watch_lead = Some(idx - start);
                }
                if rk >= 2 && warn_lead.is_none() {
                    warn_lead = Some(idx - start);
                }
                if rk > risk_rank(best_level) {
                    best_level = lvl;
                    best_driver = drv;
                }
            }
            if n == 0 || start >= n {
                max_p = report.summary.max_precip_1h_mm;
                let (lvl, drv) =
                    breach_level_for_step(None, report.summary.min_slope_fos, max_p, pin);
                best_level = lvl;
                best_driver = drv;
            }

            if risk_rank(best_level) >= 1 {
                let lead_hours = if risk_rank(best_level) >= 2 {
                    warn_lead.or(watch_lead)
                } else {
                    watch_lead
                };
                let (reason_zh, reason_en) =
                    format_breach_reason(best_driver, peak_q, min_fos, max_p, pin);
                breaches.push(ExposureAlertBreach {
                    exposure_id: pin.id.clone(),
                    name: pin.name.clone(),
                    category: pin.category.clone(),
                    level: best_level.to_string(),
                    lead_hours,
                    peak_discharge_m3s: peak_q,
                    min_fos,
                    max_precip_mm_h: max_p,
                    reason_zh,
                    reason_en,
                });
            }
        }
    }

    breaches.sort_by(|a, b| {
        risk_rank(&b.level)
            .cmp(&risk_rank(&a.level))
            .then_with(|| {
                a.lead_hours
                    .unwrap_or(usize::MAX)
                    .cmp(&b.lead_hours.unwrap_or(usize::MAX))
            })
            .then_with(|| a.name.cmp(&b.name))
    });
    breaches
}

fn format_breach_reason(
    driver: &str,
    peak_q: Option<f64>,
    min_fos: Option<f64>,
    max_p: f64,
    pin: &ForecastExposurePin,
) -> (String, String) {
    match driver {
        "discharge" => {
            let q = peak_q.unwrap_or(0.0);
            (
                format!("流量 {q:.1} ≥ 阈值 {:.1} m³/s", pin.warn_discharge_m3s),
                format!("Q {q:.1} >= {:.1} m3/s", pin.warn_discharge_m3s),
            )
        }
        "fos" => {
            let f = min_fos.unwrap_or(9.9);
            (
                format!("FoS {f:.2} ≤ 阈值 {:.2}", pin.warn_fos),
                format!("FoS {f:.2} <= {:.2}", pin.warn_fos),
            )
        }
        _ => (
            format!("雨强 {max_p:.1} ≥ 阈值 {:.1} mm/h", pin.warn_precip_mm_h),
            format!("Rain {max_p:.1} >= {:.1} mm/h", pin.warn_precip_mm_h),
        ),
    }
}

pub fn evaluate_and_record_alert(
    runs_dir: &Path,
    summary: &ForecastRunSummary,
    report: &ForecastReport,
) -> Result<Option<ForecastAlertRecord>> {
    let (mut record, webhook_url) = {
        let _guard = lock_store_read(runs_dir);
        let sched = load_schedule_unlocked(runs_dir);
        let min_rank = risk_rank(&sched.alert_min_level).max(1);
        let pins = list_exposures_unlocked(runs_dir);
        let exposure_breaches = evaluate_exposure_breaches(&pins, report);
        let top_exp_rank = exposure_breaches
            .first()
            .map(|b| risk_rank(&b.level))
            .unwrap_or(0);
        let effective_rank = risk_rank(&summary.peak_level).max(top_exp_rank);
        if effective_rank < min_rank {
            return Ok(None);
        }
        let effective_level = match effective_rank {
            3 => "danger",
            2 => "warning",
            1 => "watch",
            _ => "normal",
        }
        .to_string();
        let existing = load_alerts_unlocked(runs_dir);
        if existing.iter().any(|a| a.run_id == summary.id) {
            return Ok(None);
        }

        let top_hazard = report.hazards.iter().max_by(|a, b| {
            risk_rank(&a.level).cmp(&risk_rank(&b.level)).then_with(|| {
                a.score
                    .partial_cmp(&b.score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        let (mut hazard_type, mut title, mut detail) = match top_hazard {
            Some(h) => {
                let label = match h.id.as_str() {
                    "flash_flood" => "山洪/涝渍",
                    "landslide" => "滑坡失稳",
                    "debris_flow" => "泥石流",
                    "frost_freeze" => "冻融/寒潮",
                    "drought_wildfire" => "干旱/火险",
                    _ => h.id.as_str(),
                };
                (
                    h.id.clone(),
                    format!(
                        "{} {} ({:.0})",
                        summary.site_name, label, summary.peak_score
                    ),
                    h.detail_zh.clone(),
                )
            }
            None => (
                "comprehensive".to_string(),
                format!(
                    "{} 灾害风险预警 ({:.0})",
                    summary.site_name, summary.peak_score
                ),
                format!("{} 最高风险等级达到 {}", summary.site_name, effective_level),
            ),
        };
        if let Some(first_exp) = exposure_breaches.first() {
            if risk_rank(&summary.peak_level) < min_rank {
                hazard_type = "exposure_breach".to_string();
                let lead = first_exp
                    .lead_hours
                    .map(|h| format!("T+{h}h"))
                    .unwrap_or_else(|| "预报期".to_string());
                title = format!(
                    "{} 重点承灾点超阈值 ({} 处 · {} {})",
                    summary.site_name,
                    exposure_breaches.len(),
                    first_exp.name,
                    lead
                );
            }
            let summary_list: Vec<String> = exposure_breaches
                .iter()
                .take(3)
                .map(|b| {
                    let lead = b.lead_hours.map(|h| format!(" T+{h}h")).unwrap_or_default();
                    format!("{}({}{})", b.name, b.reason_zh, lead)
                })
                .collect();
            detail = format!("{} | 承灾点预警: {}", detail, summary_list.join("；"));
        }

        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
        let rec = ForecastAlertRecord {
            id: format!("alert_{millis}_{seq}"),
            created_at_iso: now_iso_utc(),
            run_id: summary.id.clone(),
            site_name: summary.site_name.clone(),
            source_label: summary.source_label.clone(),
            hazard_type,
            level: effective_level,
            score: summary.peak_score,
            title,
            detail,
            webhook_attempted: sched.webhook_url.is_some(),
            webhook_delivered: false,
            webhook_error: None,
            acknowledged: false,
            exposure_breaches,
        };
        (rec, sched.webhook_url)
    };

    if let Some(url) = webhook_url {
        let payload = serde_json::json!({
            "event": "colm_forecast_alert",
            "alert": &record,
            "exposureBreaches": &record.exposure_breaches,
            "runSummary": summary,
        });
        match colm_forecast::post_alert_webhook_json(&url, &payload) {
            Ok(_) => {
                record.webhook_delivered = true;
                record.webhook_error = None;
            }
            Err(err) => {
                record.webhook_delivered = false;
                record.webhook_error = Some(err.to_string());
            }
        }
    }

    let _guard = lock_store_write(runs_dir)?;
    let mut alerts = load_alerts_unlocked(runs_dir);
    if alerts.iter().any(|a| a.run_id == record.run_id) {
        return Ok(None);
    }
    alerts.insert(0, record.clone());
    alerts.truncate(100);
    let bytes = serde_json::to_vec_pretty(&alerts)?;
    write_atomic(&alerts_path(runs_dir), &bytes)?;
    Ok(Some(record))
}

fn is_scheduled_summary_unlocked(runs_dir: &Path, item: &ForecastRunSummary) -> bool {
    if item.id.starts_with("job_sched_") || item.id.starts_with("desktop_sched_") {
        return true;
    }
    fs::read_to_string(record_path(runs_dir, &item.id))
        .ok()
        .and_then(|raw| serde_json::from_str::<ForecastRunRecord>(&raw).ok())
        .is_some_and(|rec| rec.params.get("trigger").and_then(|v| v.as_str()) == Some("scheduled"))
}

pub fn prune_scheduled_runs(runs_dir: &Path, retention_runs: usize) -> Result<usize> {
    let keep = retention_runs.max(1);
    let _guard = lock_store_write(runs_dir)?;
    let idx = index_path(runs_dir);
    let mut items = if idx.is_file() {
        fs::read_to_string(&idx)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<ForecastRunSummary>>(&s).ok())
            .unwrap_or_else(|| rebuild_index_unlocked(runs_dir).unwrap_or_default())
    } else {
        rebuild_index_unlocked(runs_dir)?
    };
    sort_summaries(&mut items);

    let mut sched_seen = 0usize;
    let mut removed_ids = Vec::new();
    items.retain(|item| {
        if is_scheduled_summary_unlocked(runs_dir, item) {
            sched_seen += 1;
            if sched_seen > keep {
                removed_ids.push(item.id.clone());
                return false;
            }
        }
        true
    });

    for id in &removed_ids {
        let rec_p = record_path(runs_dir, id);
        if rec_p.is_file() {
            let rec: ForecastRunRecord = serde_json::from_slice(&fs::read(&rec_p)?)?;
            archive_warm_snapshot_unlocked(runs_dir, id, &rec.report, false)?;
        }
    }
    for id in &removed_ids {
        let _ = fs::remove_file(record_path(runs_dir, id));
        cleanup_run_artifacts_unlocked(runs_dir, id);
    }
    if !removed_ids.is_empty() {
        let bytes = serde_json::to_vec_pretty(&items)?;
        write_atomic(&idx, &bytes)?;
    }
    Ok(removed_ids.len())
}

fn default_warn_discharge_m3s() -> f64 {
    120.0
}

fn default_warn_fos() -> f64 {
    1.30
}

fn default_warn_precip_mm_h() -> f64 {
    15.0
}

fn normalize_exposure_category(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "reservoir" | "bridge" | "school" | "hydropower" => raw.trim().to_ascii_lowercase(),
        _ => "settlement".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ForecastExposurePin {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub population: u32,
    #[serde(default = "default_warn_discharge_m3s")]
    pub warn_discharge_m3s: f64,
    #[serde(default = "default_warn_fos")]
    pub warn_fos: f64,
    #[serde(default = "default_warn_precip_mm_h")]
    pub warn_precip_mm_h: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

pub fn list_exposures(runs_dir: &Path) -> Vec<ForecastExposurePin> {
    let _guard = lock_store_read(runs_dir);
    list_exposures_unlocked(runs_dir)
}

pub fn save_exposures(
    runs_dir: &Path,
    incoming: Vec<ForecastExposurePin>,
) -> Result<Vec<ForecastExposurePin>> {
    let mut normalized = Vec::with_capacity(incoming.len().min(200));
    for mut item in incoming.into_iter().take(200) {
        if !item.lat.is_finite() || !(-90.0..=90.0).contains(&item.lat) {
            bail!("Invalid exposure latitude: {}", item.lat);
        }
        if !item.lon.is_finite() || !(-180.0..=180.0).contains(&item.lon) {
            bail!("Invalid exposure longitude: {}", item.lon);
        }
        let id_clean = match sanitize_run_id(&item.id) {
            Ok(ok) => ok,
            Err(_) => {
                let millis = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
                format!("exp_{millis}_{seq}")
            }
        };
        let trimmed_name = item.name.trim();
        item.id = id_clean;
        item.name = if trimmed_name.is_empty() {
            "承灾点".to_string()
        } else {
            trimmed_name.chars().take(80).collect()
        };
        item.category = normalize_exposure_category(&item.category);
        item.warn_discharge_m3s = if item.warn_discharge_m3s.is_finite() {
            item.warn_discharge_m3s.max(1.0)
        } else {
            default_warn_discharge_m3s()
        };
        item.warn_fos = if item.warn_fos.is_finite() {
            item.warn_fos.clamp(0.5, 4.5)
        } else {
            default_warn_fos()
        };
        item.warn_precip_mm_h = if item.warn_precip_mm_h.is_finite() {
            item.warn_precip_mm_h.max(1.0)
        } else {
            default_warn_precip_mm_h()
        };
        if let Some(ref mut n) = item.note {
            let tn = n.trim().to_string();
            if tn.is_empty() {
                item.note = None;
            } else {
                *n = tn;
            }
        }
        normalized.push(item);
    }

    let _guard = lock_store_write(runs_dir)?;
    let bytes = serde_json::to_vec_pretty(&normalized)?;
    write_atomic(&exposures_path(runs_dir), &bytes)?;
    Ok(normalized)
}

fn normalize_obs_variable(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "runoff" => "runoff".to_string(),
        "soil_moisture" | "sm" | "theta" => "soil_moisture".to_string(),
        "swe" | "scv" | "snow" => "swe".to_string(),
        "temp" | "temperature" | "t2m" => "temp".to_string(),
        _ => "discharge".to_string(),
    }
}

fn slug_token(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "site".to_string()
    } else {
        trimmed.chars().take(32).collect()
    }
}

fn fnv1a_32_hex(input: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in input.as_bytes() {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

fn normalize_coord_for_key(val: f64) -> f64 {
    if val.abs() < 5e-5 {
        0.0
    } else {
        val
    }
}

fn derived_observation_station_key(site_clean: &str, lat: f64, lon: f64, var_norm: &str) -> String {
    let slug = slug_token(site_clean);
    let lat_n = normalize_coord_for_key(lat);
    let lon_n = normalize_coord_for_key(lon);
    let lat_tok = format_coord_slug(lat_n, 'N', 'S');
    let lon_tok = format_coord_slug(lon_n, 'E', 'W');
    let sig = format!("{site_clean}|{lat_n:.4}|{lon_n:.4}");
    let hash8 = fnv1a_32_hex(&sig);
    format!("{slug}_{lat_tok}_{lon_tok}_{hash8}__{var_norm}")
}

fn same_observation_station(
    existing: &ForecastObservationRecord,
    site_clean: &str,
    lat: f64,
    lon: f64,
) -> bool {
    let dist = ((existing.lat - lat).powi(2) + (existing.lon - lon).powi(2)).sqrt();
    if dist > 0.02 {
        return false;
    }
    let a = existing.site_name.trim();
    let b = site_clean.trim();
    a.is_empty() || b.is_empty() || a == b
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ForecastObservationRecord {
    #[serde(default)]
    pub station_key: String,
    pub site_name: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub variable: String,
    pub csv_text: String,
    #[serde(default)]
    pub updated_at_iso: String,
}

fn list_observations_unlocked(runs_dir: &Path) -> Vec<ForecastObservationRecord> {
    let path = observations_path(runs_dir);
    if path.is_file() {
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(items) = serde_json::from_str::<Vec<ForecastObservationRecord>>(&raw) {
                return items;
            }
        }
    }
    Vec::new()
}

pub fn list_observations(runs_dir: &Path) -> Vec<ForecastObservationRecord> {
    let _guard = lock_store_read(runs_dir);
    list_observations_unlocked(runs_dir)
}

pub fn save_observation(
    runs_dir: &Path,
    mut incoming: ForecastObservationRecord,
) -> Result<ForecastObservationRecord> {
    if !incoming.lat.is_finite() || !(-90.0..=90.0).contains(&incoming.lat) {
        bail!("Invalid observation station latitude: {}", incoming.lat);
    }
    if !incoming.lon.is_finite() || !(-180.0..=180.0).contains(&incoming.lon) {
        bail!("Invalid observation station longitude: {}", incoming.lon);
    }
    if incoming.csv_text.trim().is_empty() {
        bail!("Observation CSV text must not be empty");
    }
    if incoming.csv_text.len() > 256 * 1024 {
        bail!("Observation CSV text exceeds 256 KB limit");
    }
    let var_norm = normalize_obs_variable(&incoming.variable);
    let trimmed_site = incoming.site_name.trim();
    let site_clean: String = if trimmed_site.is_empty() {
        format!("{:.2},{:.2}", incoming.lat, incoming.lon)
    } else {
        trimmed_site.chars().take(80).collect()
    };
    let derived_key =
        derived_observation_station_key(&site_clean, incoming.lat, incoming.lon, &var_norm);
    incoming.site_name = site_clean.clone();
    incoming.variable = var_norm.clone();
    incoming.updated_at_iso = now_iso_utc();

    let _guard = lock_store_write(runs_dir)?;
    let mut list = list_observations_unlocked(runs_dir);
    let key = match sanitize_run_id(&incoming.station_key) {
        Ok(ok) => {
            let collides = list.iter().any(|item| {
                item.station_key == ok
                    && (!same_observation_station(item, &site_clean, incoming.lat, incoming.lon)
                        || item.variable != var_norm)
            });
            if collides {
                derived_key
            } else {
                ok
            }
        }
        Err(_) => derived_key,
    };
    incoming.station_key = key;
    list.retain(|item| item.station_key != incoming.station_key);
    list.insert(0, incoming.clone());
    list.truncate(120);
    let bytes = serde_json::to_vec_pretty(&list)?;
    write_atomic(&observations_path(runs_dir), &bytes)?;
    Ok(incoming)
}

pub fn delete_observation(runs_dir: &Path, station_key: &str) -> Result<bool> {
    let key = sanitize_run_id(station_key)?;
    let _guard = lock_store_write(runs_dir)?;
    let mut list = list_observations_unlocked(runs_dir);
    let before = list.len();
    list.retain(|item| item.station_key != key);
    if list.len() == before {
        return Ok(false);
    }
    let bytes = serde_json::to_vec_pretty(&list)?;
    write_atomic(&observations_path(runs_dir), &bytes)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use colm_forecast::HourlyData;

    fn sample_report(site: &str) -> ForecastReport {
        let hourly = HourlyData {
            time: vec![
                "2026-11-12T00:00".to_string(),
                "2026-11-12T01:00".to_string(),
                "2026-11-12T02:00".to_string(),
            ],
            temperature_2m: vec![Some(10.0), Some(11.0), Some(12.0)],
            dew_point_2m: vec![Some(7.0), Some(8.0), Some(9.0)],
            surface_pressure: vec![Some(1008.0), Some(1007.0), Some(1006.0)],
            precipitation: vec![Some(1.0), Some(6.0), Some(14.0)],
            wind_speed_10m: vec![Some(3.0), Some(4.0), Some(5.0)],
            shortwave_radiation: vec![Some(120.0), Some(180.0), Some(90.0)],
            cloud_cover: vec![Some(60.0), Some(80.0), Some(95.0)],
            elevation_m: Some(260.0),
            ..Default::default()
        };
        colm_forecast::build_forecast_report(
            &hourly,
            site,
            "ecmwf_ifs025",
            "ECMWF IFS 0.25",
            31.1,
            103.6,
            0,
            1,
            "tmp/forcing.nc",
        )
        .unwrap()
    }

    fn temp_runs_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "colm_forecast_store_{label}_{}_{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn saves_lists_gets_rebuilds_index_and_deletes_runs() {
        let dir = temp_runs_dir("crud");
        let rep1 = sample_report("Wenchuan");
        let rec1 = save_run(
            &dir,
            Some("run_alpha"),
            Some("2026-11-12T01:00:00Z".to_string()),
            serde_json::json!({ "siteName": "Wenchuan" }),
            rep1,
        )
        .unwrap();
        assert_eq!(rec1.summary.id, "run_alpha");

        let rep2 = sample_report("Lushan");
        save_run(
            &dir,
            Some("run_beta"),
            Some("2026-11-12T02:00:00Z".to_string()),
            serde_json::json!({ "siteName": "Lushan" }),
            rep2,
        )
        .unwrap();

        let listed = list_runs(&dir).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "run_beta");
        assert_eq!(listed[1].id, "run_alpha");

        let loaded = get_run(&dir, "run_alpha").unwrap();
        assert_eq!(loaded.report.site_name, "Wenchuan");

        // Remove index.json and confirm rebuild preserves records
        fs::remove_file(index_path(&dir)).unwrap();
        let rebuilt = list_runs(&dir).unwrap();
        assert_eq!(rebuilt.len(), 2);

        assert!(delete_run(&dir, "run_alpha").unwrap());
        assert!(!delete_run(&dir, "run_alpha").unwrap());
        let after_del = list_runs(&dir).unwrap();
        assert_eq!(after_del.len(), 1);
        assert_eq!(after_del[0].id, "run_beta");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_traversal_run_ids() {
        assert!(sanitize_run_id("../etc/passwd").is_err());
        assert!(sanitize_run_id(".hidden").is_err());
        assert!(sanitize_run_id("a/b").is_err());
        assert!(sanitize_run_id("ok_run-2026.v1").is_ok());
    }

    #[test]
    fn schedule_and_alerts_roundtrip_and_prunes_only_scheduled_runs() {
        let dir = temp_runs_dir("sched_alerts");

        // Create 3 scheduled runs and 1 manual run
        for (id, ts) in [
            ("job_sched_100_1", "2026-11-12T01:00:00Z"),
            ("job_sched_200_2", "2026-11-12T02:00:00Z"),
            ("fc_manual_1", "2026-11-12T02:30:00Z"),
            ("job_sched_300_3", "2026-11-12T03:00:00Z"),
        ] {
            save_run(
                &dir,
                Some(id),
                Some(ts.to_string()),
                serde_json::json!({ "siteName": "Wenchuan" }),
                sample_report("Wenchuan"),
            )
            .unwrap();
        }

        // Rebuild index must ignore schedule.json & alerts.json
        let cfg = ForecastScheduleConfig {
            enabled: true,
            interval_min: 60,
            retention_runs: 2,
            alert_min_level: "watch".to_string(),
            job: Some(ForecastScheduleJobSpec {
                site_name: "Wenchuan".to_string(),
                lat: 31.1,
                lon: 103.6,
                source_id: "ecmwf_ifs025".to_string(),
                source_label: "ECMWF IFS 0.25".to_string(),
                past_days: 2,
                forecast_days: 7,
                run_colm: false,
                hydro_coupled: false,
                spatial_mode: "point".to_string(),
                bbox: None,
                grid_step_deg: None,
                polygon: None,
                landtype: None,
                rawdata_path: None,
                init_mode: None,
                physics_json: None,
                model_id: None,
                model_revision: None,
                overlay_json: None,
                runtime_path: None,
            }),
            ..Default::default()
        };
        let saved_cfg = save_schedule_user_update(&dir, cfg).unwrap();
        assert!(saved_cfg.enabled);
        assert!(saved_cfg.next_run_epoch_s.is_some());

        // Evaluate alert for a warning/watch run
        let rec = get_run(&dir, "job_sched_300_3").unwrap();
        let alert = evaluate_and_record_alert(&dir, &rec.summary, &rec.report)
            .unwrap()
            .expect("alert should be created for peak >= watch");
        assert!(!alert.acknowledged);

        // Rebuild index must not fail or absorb schedule/alert files
        fs::remove_file(index_path(&dir)).unwrap();
        let rebuilt = list_runs(&dir).unwrap();
        assert_eq!(rebuilt.len(), 4);

        // Prune to 2 scheduled runs -> deletes job_sched_100_1, preserves fc_manual_1
        let removed = prune_scheduled_runs(&dir, 2).unwrap();
        assert_eq!(removed, 1);
        let after_prune = list_runs(&dir).unwrap();
        let ids: Vec<&str> = after_prune.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["job_sched_300_3", "fc_manual_1", "job_sched_200_2"]
        );

        // Acknowledge alert and verify unread count drops to 0
        let state_before = get_schedule_state(&dir);
        assert_eq!(state_before.unread_alert_count, 1);
        acknowledge_alerts(&dir, Some(std::slice::from_ref(&alert.id))).unwrap();
        let state_after = get_schedule_state(&dir);
        assert_eq!(state_after.unread_alert_count, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exposures_roundtrip_and_ignored_by_index_rebuild() {
        let dir = temp_runs_dir("exposures");
        assert!(list_exposures(&dir).is_empty());

        save_run(
            &dir,
            Some("run_exp_1"),
            Some("2026-11-12T04:00:00Z".to_string()),
            serde_json::json!({ "siteName": "Wenchuan" }),
            sample_report("Wenchuan"),
        )
        .unwrap();

        let saved = save_exposures(
            &dir,
            vec![ForecastExposurePin {
                id: "".to_string(),
                name: " 映秀镇中心小学 ".to_string(),
                category: "school".to_string(),
                lat: 31.06,
                lon: 103.49,
                population: 680,
                warn_discharge_m3s: 150.0,
                warn_fos: 1.25,
                warn_precip_mm_h: 18.0,
                note: Some("位于下游峡谷冲积扇".to_string()),
            }],
        )
        .unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].id.starts_with("exp_"));
        assert_eq!(saved[0].name, "映秀镇中心小学");
        assert_eq!(saved[0].category, "school");

        let loaded = list_exposures(&dir);
        assert_eq!(loaded, saved);

        // Out-of-range coordinates must be rejected
        let bad = save_exposures(
            &dir,
            vec![ForecastExposurePin {
                id: "bad_1".to_string(),
                name: "Bad".to_string(),
                category: "bridge".to_string(),
                lat: 120.0,
                lon: 103.0,
                population: 0,
                warn_discharge_m3s: 50.0,
                warn_fos: 1.2,
                warn_precip_mm_h: 10.0,
                note: None,
            }],
        );
        assert!(bad.is_err());

        // Rebuild index must ignore exposures.json
        fs::remove_file(index_path(&dir)).unwrap();
        let rebuilt = list_runs(&dir).unwrap();
        assert_eq!(rebuilt.len(), 1);
        assert_eq!(rebuilt[0].id, "run_exp_1");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exposure_breach_triggers_alert_even_when_domain_hazard_is_normal_and_ignores_far_pins() {
        let dir = temp_runs_dir("exp_alerts");
        let hourly = HourlyData {
            time: vec![
                "2026-11-12T00:00".to_string(),
                "2026-11-12T01:00".to_string(),
                "2026-11-12T02:00".to_string(),
            ],
            temperature_2m: vec![Some(14.0), Some(15.0), Some(14.0)],
            dew_point_2m: vec![Some(10.0), Some(11.0), Some(11.0)],
            surface_pressure: vec![Some(1008.0), Some(1007.0), Some(1006.0)],
            precipitation: vec![Some(0.2), Some(0.4), Some(2.6)],
            wind_speed_10m: vec![Some(2.0), Some(2.5), Some(3.0)],
            shortwave_radiation: vec![Some(100.0), Some(150.0), Some(120.0)],
            cloud_cover: vec![Some(40.0), Some(50.0), Some(70.0)],
            elevation_m: Some(260.0),
            ..Default::default()
        };
        let mut rep = colm_forecast::build_forecast_report(
            &hourly,
            "CN-Cng",
            "ecmwf_ifs025",
            "ECMWF IFS",
            41.79,
            115.75,
            1,
            1,
            "tmp/forcing.nc",
        )
        .unwrap();
        // Ensure domain hazard is normal while t0=1 -> t=2 has 2.6 mm/h
        for h in &mut rep.hazards {
            h.level = "normal".to_string();
            h.score = 12.0;
        }
        rep.summary.t0_index = 1;

        save_exposures(
            &dir,
            vec![
                ForecastExposurePin {
                    id: "exp_near".to_string(),
                    name: "锡林水库".to_string(),
                    category: "reservoir".to_string(),
                    lat: 41.82,
                    lon: 115.72,
                    population: 120,
                    warn_discharge_m3s: 120.0,
                    warn_fos: 1.25,
                    warn_precip_mm_h: 2.0,
                    note: None,
                },
                ForecastExposurePin {
                    id: "exp_far".to_string(),
                    name: "远端站点".to_string(),
                    category: "bridge".to_string(),
                    lat: 23.13,
                    lon: 113.26,
                    population: 0,
                    warn_discharge_m3s: 1.0,
                    warn_fos: 2.0,
                    warn_precip_mm_h: 0.5,
                    note: None,
                },
            ],
        )
        .unwrap();

        let rec = save_run(
            &dir,
            Some("run_normal_domain"),
            Some("2026-11-12T01:00:00Z".to_string()),
            serde_json::json!({}),
            rep,
        )
        .unwrap();
        assert_eq!(rec.summary.peak_level, "normal");

        let alert = evaluate_and_record_alert(&dir, &rec.summary, &rec.report)
            .unwrap()
            .expect("pinned reservoir breach should fire alert even for normal domain hazard");
        assert_eq!(alert.level, "warning");
        assert_eq!(alert.exposure_breaches.len(), 1);
        assert_eq!(alert.exposure_breaches[0].exposure_id, "exp_near");
        assert_eq!(alert.exposure_breaches[0].lead_hours, Some(1));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn observations_roundtrip_ignored_by_index_and_pruning_cleans_artifacts_preserving_warm_state()
    {
        let dir = temp_runs_dir("obs_and_cleanup");
        let rep1 = sample_report("CN-Cng");
        // Create fake work dirs and warm state snapshot for desktop_sched_1
        let work_dir = dir.join("desktop_sched_1");
        fs::create_dir_all(work_dir.join("colm_case")).unwrap();
        let snap = colm_forecast::ForecastWarmStateBundle {
            saved_at_utc: "2026-11-12T01:00:00Z".to_string(),
            valid_t0_iso: "2026-11-12T01:00".to_string(),
            valid_t0_epoch_s: 1794445200,
            spatial_mode: "point".to_string(),
            source_id: "ecmwf_ifs025".to_string(),
            cells: vec![colm_forecast::CellWarmStateSnapshot {
                cell_idx: 0,
                lat: 31.1,
                lon: 103.6,
                soil_liq_m3m3: [0.25; 10],
                soil_temp_c: [5.0; 10],
                t_grnd_k: 278.15,
                zwt_m: 1.5,
                wa_mm: 4000.0,
                snowdp_m: 0.0,
                scv_mm: 0.0,
                channel_storage_m3: 1234.0,
                t0_restart_nc: None,
            }],
        };
        fs::write(
            work_dir.join("t0_state_snapshot.json"),
            serde_json::to_vec(&snap).unwrap(),
        )
        .unwrap();

        save_run(
            &dir,
            Some("desktop_sched_1"),
            Some("2026-11-12T01:00:00Z".to_string()),
            serde_json::json!({ "trigger": "scheduled" }),
            rep1,
        )
        .unwrap();
        assert!(warm_states_dir(&dir)
            .join("point_3110N_10360E")
            .join("t0_state_snapshot.json")
            .is_file());

        save_run(
            &dir,
            Some("desktop_sched_2"),
            Some("2026-11-12T02:00:00Z".to_string()),
            serde_json::json!({ "trigger": "scheduled" }),
            sample_report("CN-Cng"),
        )
        .unwrap();

        // Save persistent station observation
        let saved_obs = save_observation(
            &dir,
            ForecastObservationRecord {
                station_key: "".to_string(),
                site_name: "CN-Cng".to_string(),
                lat: 41.79,
                lon: 115.75,
                variable: "temp".to_string(),
                csv_text: "time_iso,obs_temp_c\n2026-11-12T00:00,-12.5\n".to_string(),
                updated_at_iso: "".to_string(),
            },
        )
        .unwrap();
        assert_eq!(
            saved_obs.station_key,
            derived_observation_station_key("CN-Cng", 41.79, 115.75, "temp")
        );
        assert!(saved_obs.station_key.starts_with("cn-cng_4179N_11575E_"));
        assert!(saved_obs.station_key.ends_with("__temp"));
        assert_eq!(list_observations(&dir).len(), 1);

        // Index rebuild must ignore observations.json
        fs::remove_file(index_path(&dir)).unwrap();
        assert_eq!(list_runs(&dir).unwrap().len(), 2);

        // Prune to 1 scheduled run -> removes desktop_sched_1 work_dir & json, keeps .warm_states
        let removed = prune_scheduled_runs(&dir, 1).unwrap();
        assert_eq!(removed, 1);
        assert!(!work_dir.exists());
        assert!(warm_states_dir(&dir)
            .join("point_3110N_10360E")
            .join("t0_state_snapshot.json")
            .is_file());

        assert!(delete_observation(&dir, &saved_obs.station_key).unwrap());
        assert!(list_observations(&dir).is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn chinese_sites_and_legacy_keys_never_overwrite_each_other() {
        let dir = temp_runs_dir("cn_obs_keys");
        let gz = save_observation(
            &dir,
            ForecastObservationRecord {
                station_key: String::new(),
                site_name: "广州站".to_string(),
                lat: 23.13,
                lon: 113.26,
                variable: "discharge".to_string(),
                csv_text: "time_iso,obs_discharge_m3s\n2026-11-12T00:00,45.0\n".to_string(),
                updated_at_iso: String::new(),
            },
        )
        .unwrap();
        let bj = save_observation(
            &dir,
            ForecastObservationRecord {
                station_key: String::new(),
                site_name: "北京站".to_string(),
                lat: 39.90,
                lon: 116.40,
                variable: "discharge".to_string(),
                csv_text: "time_iso,obs_discharge_m3s\n2026-11-12T00:00,12.0\n".to_string(),
                updated_at_iso: String::new(),
            },
        )
        .unwrap();
        assert_ne!(gz.station_key, bj.station_key);
        assert!(gz.station_key.starts_with("site_2313N_11326E_"));
        assert!(bj.station_key.starts_with("site_3990N_11640E_"));

        // Legacy unhashed caller collision guard: saving another station under the same legacy
        // key must not clobber the first station's record.
        let legacy_first = save_observation(
            &dir,
            ForecastObservationRecord {
                station_key: "site__temp".to_string(),
                site_name: "成都站".to_string(),
                lat: 30.67,
                lon: 104.06,
                variable: "temp".to_string(),
                csv_text: "time_iso,obs_temp_c\n2026-11-12T00:00,14.0\n".to_string(),
                updated_at_iso: String::new(),
            },
        )
        .unwrap();
        assert_eq!(legacy_first.station_key, "site__temp");

        let legacy_second = save_observation(
            &dir,
            ForecastObservationRecord {
                station_key: "site__temp".to_string(),
                site_name: "拉萨站".to_string(),
                lat: 29.65,
                lon: 91.11,
                variable: "temp".to_string(),
                csv_text: "time_iso,obs_temp_c\n2026-11-12T00:00,3.0\n".to_string(),
                updated_at_iso: String::new(),
            },
        )
        .unwrap();
        assert_ne!(legacy_second.station_key, "site__temp");

        let all = list_observations(&dir);
        assert_eq!(all.len(), 4);
        let _ = fs::remove_dir_all(&dir);
    }

    fn two_cell_warm_fixture(source: &Path, epoch: i64) -> PathBuf {
        fs::create_dir_all(source).unwrap();
        let cells = (0..2)
            .map(|index| {
                let restart = source.join(format!("cell_{index}.nc"));
                fs::write(&restart, format!("state-{epoch}-{index}")).unwrap();
                colm_forecast::CellWarmStateSnapshot {
                    cell_idx: index,
                    lat: 31.1,
                    lon: 103.6 + index as f64 * 0.25,
                    soil_liq_m3m3: [0.3; 10],
                    soil_temp_c: [15.0; 10],
                    t_grnd_k: 288.15,
                    zwt_m: 1.0,
                    wa_mm: 1000.0,
                    snowdp_m: 0.0,
                    scv_mm: 0.0,
                    channel_storage_m3: 42.0,
                    t0_restart_nc: Some(restart.display().to_string()),
                }
            })
            .collect();
        let bundle = ForecastWarmStateBundle {
            saved_at_utc: String::new(),
            valid_t0_iso: String::new(),
            valid_t0_epoch_s: epoch,
            spatial_mode: "point".into(),
            source_id: "test".into(),
            cells,
        };
        let snapshot = source.join("t0_state_snapshot.json");
        fs::write(&snapshot, serde_json::to_vec(&bundle).unwrap()).unwrap();
        snapshot
    }

    #[test]
    fn failed_warm_archive_keeps_previous_json_and_every_restart_file() {
        for fail_publish in [true, false] {
            let dir = temp_runs_dir(if fail_publish {
                "archive_publish_fault"
            } else {
                "archive_copy_fault"
            });
            let archive = dir.join("archive");
            let old_snap = two_cell_warm_fixture(&dir.join("old"), 1000);
            copy_self_contained_warm_snapshot(&old_snap, &archive, true).unwrap();
            let old_json = fs::read(archive.join("t0_state_snapshot.json")).unwrap();
            let old: ForecastWarmStateBundle = serde_json::from_slice(&old_json).unwrap();
            let old_files: Vec<_> = old
                .cells
                .iter()
                .map(|cell| {
                    let path = PathBuf::from(cell.t0_restart_nc.as_ref().unwrap());
                    let bytes = fs::read(&path).unwrap();
                    (path, bytes)
                })
                .collect();
            let new_snap = two_cell_warm_fixture(&dir.join("new"), 2000);
            let result = if fail_publish {
                let blocked = dir.join("blocked-publish");
                fs::create_dir(&blocked).unwrap();
                copy_warm_snapshot_with_publish(&new_snap, &archive, true, |_, bytes| {
                    write_atomic(&blocked, bytes)
                })
            } else {
                fs::remove_file(dir.join("new/cell_1.nc")).unwrap();
                copy_self_contained_warm_snapshot(&new_snap, &archive, true)
            };
            assert!(result.is_err(), "archive must report its failed operation");
            assert_eq!(
                fs::read(archive.join("t0_state_snapshot.json")).unwrap(),
                old_json
            );
            for (path, bytes) in old_files {
                assert_eq!(
                    fs::read(path).unwrap(),
                    bytes,
                    "archive changed an old restart file"
                );
            }
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn archive_failure_blocks_save_delete_and_prune_without_removing_sources() {
        for action in ["save", "delete", "prune"] {
            let dir = temp_runs_dir(action);
            let id = "job_sched_archive_failure";
            if action != "save" {
                save_run(
                    &dir,
                    Some(id),
                    Some("2026-11-12T00:00:00Z".into()),
                    serde_json::json!({"trigger": "scheduled"}),
                    sample_report("Test"),
                )
                .unwrap();
            }
            if action == "prune" {
                save_run(
                    &dir,
                    Some("job_sched_newer"),
                    Some("2026-11-13T00:00:00Z".into()),
                    serde_json::json!({"trigger":"scheduled"}),
                    sample_report("Test"),
                )
                .unwrap();
            }
            let work = dir.join(id);
            two_cell_warm_fixture(&work, 1000);
            fs::remove_file(work.join("cell_1.nc")).unwrap();
            let result = match action {
                "save" => {
                    save_run(&dir, Some(id), None, Value::Null, sample_report("Test")).map(|_| ())
                }
                "delete" => delete_run(&dir, id).map(|_| ()),
                _ => prune_scheduled_runs(&dir, 0).map(|_| ()),
            };
            assert!(result.is_err(), "{action} must report archive failure");
            assert!(work.join("t0_state_snapshot.json").is_file());
            assert_eq!(fs::read(work.join("cell_0.nc")).unwrap(), b"state-1000-0");
            assert_eq!(record_path(&dir, id).is_file(), action != "save");
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn archive_generations_keep_same_basename_cells_distinct_and_cleanup_after_commit() {
        let dir = temp_runs_dir("archive_generations");
        let archive = dir.join("archive");
        let old_snap = two_cell_warm_fixture(&dir.join("old"), 1000);
        copy_self_contained_warm_snapshot(&old_snap, &archive, true).unwrap();
        let old: ForecastWarmStateBundle =
            serde_json::from_slice(&fs::read(archive.join("t0_state_snapshot.json")).unwrap())
                .unwrap();
        let new_snap = two_cell_warm_fixture(&dir.join("new"), 2000);
        let mut next: ForecastWarmStateBundle =
            serde_json::from_slice(&fs::read(&new_snap).unwrap()).unwrap();
        for (index, cell) in next.cells.iter_mut().enumerate() {
            let parent = dir.join(format!("source-{index}"));
            fs::create_dir(&parent).unwrap();
            let path = parent.join("t0_restart.nc");
            fs::write(&path, format!("distinct-{index}")).unwrap();
            cell.t0_restart_nc = Some(path.display().to_string());
        }
        fs::write(&new_snap, serde_json::to_vec(&next).unwrap()).unwrap();
        copy_self_contained_warm_snapshot(&new_snap, &archive, true).unwrap();
        let committed: ForecastWarmStateBundle =
            serde_json::from_slice(&fs::read(archive.join("t0_state_snapshot.json")).unwrap())
                .unwrap();
        for (index, cell) in committed.cells.iter().enumerate() {
            assert_eq!(
                fs::read(cell.t0_restart_nc.as_ref().unwrap()).unwrap(),
                format!("distinct-{index}").as_bytes()
            );
        }
        for cell in old.cells {
            assert!(!Path::new(cell.t0_restart_nc.as_ref().unwrap()).exists());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn older_archive_cannot_overwrite_newer_restart_bytes() {
        let dir = temp_runs_dir("warm_restart_bytes");
        let source = dir.join("source");
        let archive = dir.join("archive");
        fs::create_dir_all(&source).unwrap();
        let restart = source.join("point_t0_restart.nc");
        let snapshot = source.join("t0_state_snapshot.json");
        let make_bundle = |epoch| colm_forecast::ForecastWarmStateBundle {
            saved_at_utc: String::new(),
            valid_t0_iso: String::new(),
            valid_t0_epoch_s: epoch,
            spatial_mode: "point".to_owned(),
            source_id: "test".to_owned(),
            cells: vec![colm_forecast::CellWarmStateSnapshot {
                cell_idx: 0,
                lat: 31.1,
                lon: 103.6,
                soil_liq_m3m3: [0.3; 10],
                soil_temp_c: [15.0; 10],
                t_grnd_k: 288.15,
                zwt_m: 1.0,
                wa_mm: 1000.0,
                snowdp_m: 0.0,
                scv_mm: 0.0,
                channel_storage_m3: 42.0,
                t0_restart_nc: Some(restart.display().to_string()),
            }],
        };
        fs::write(&restart, b"new restart").unwrap();
        fs::write(&snapshot, serde_json::to_vec(&make_bundle(2000)).unwrap()).unwrap();
        copy_self_contained_warm_snapshot(&snapshot, &archive, true).unwrap();
        fs::write(&restart, b"old restart").unwrap();
        fs::write(&snapshot, serde_json::to_vec(&make_bundle(1000)).unwrap()).unwrap();
        copy_self_contained_warm_snapshot(&snapshot, &archive, false).unwrap();
        let archived: ForecastWarmStateBundle =
            serde_json::from_slice(&fs::read(archive.join("t0_state_snapshot.json")).unwrap())
                .unwrap();
        assert_eq!(archived.valid_t0_epoch_s, 2000);
        assert_eq!(
            fs::read(archived.cells[0].t0_restart_nc.as_ref().unwrap()).unwrap(),
            b"new restart"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn deleting_or_pruning_older_run_never_regresses_newer_warm_snapshot() {
        let dir = temp_runs_dir("warm_monotonic");
        let make_snap =
            |epoch_s: i64, soil: f64, iso: &str| colm_forecast::ForecastWarmStateBundle {
                saved_at_utc: iso.to_string(),
                valid_t0_iso: iso.to_string(),
                valid_t0_epoch_s: epoch_s,
                spatial_mode: "point".to_string(),
                source_id: "ecmwf_ifs025".to_string(),
                cells: vec![colm_forecast::CellWarmStateSnapshot {
                    cell_idx: 0,
                    lat: 31.1,
                    lon: 103.6,
                    soil_liq_m3m3: [soil; 10],
                    soil_temp_c: [5.0; 10],
                    t_grnd_k: 278.15,
                    zwt_m: 1.5,
                    wa_mm: 4000.0,
                    snowdp_m: 0.0,
                    scv_mm: 0.0,
                    channel_storage_m3: 888.0,
                    t0_restart_nc: None,
                }],
            };

        let rep_old = sample_report("CN-Cng");
        let work_old = dir.join("run_old");
        fs::create_dir_all(&work_old).unwrap();
        fs::write(
            work_old.join("t0_state_snapshot.json"),
            serde_json::to_vec(&make_snap(1_794_441_600, 0.15, "2026-11-12T00:00:00Z")).unwrap(),
        )
        .unwrap();
        save_run(
            &dir,
            Some("run_old"),
            Some("2026-11-12T00:00:00Z".to_string()),
            serde_json::json!({ "trigger": "scheduled" }),
            rep_old,
        )
        .unwrap();

        let rep_new = sample_report("CN-Cng");
        let work_new = dir.join("run_new");
        fs::create_dir_all(&work_new).unwrap();
        fs::write(
            work_new.join("t0_state_snapshot.json"),
            serde_json::to_vec(&make_snap(1_794_463_200, 0.37, "2026-11-12T06:00:00Z")).unwrap(),
        )
        .unwrap();
        save_run(
            &dir,
            Some("run_new"),
            Some("2026-11-12T06:00:00Z".to_string()),
            serde_json::json!({ "trigger": "scheduled" }),
            rep_new,
        )
        .unwrap();

        // Deleting old run attempts to re-archive old snapshot; newer snapshot must stay!
        assert!(delete_run(&dir, "run_old").unwrap());
        let archived_path = warm_states_dir(&dir)
            .join("point_3110N_10360E")
            .join("t0_state_snapshot.json");
        let archived: colm_forecast::ForecastWarmStateBundle =
            serde_json::from_slice(&fs::read(&archived_path).unwrap()).unwrap();
        assert_eq!(archived.valid_t0_epoch_s, 1_794_463_200);
        assert!((archived.cells[0].soil_liq_m3m3[0] - 0.37).abs() < 1e-6);

        fs::create_dir_all(&work_old).unwrap();
        fs::write(
            work_old.join("t0_state_snapshot.json"),
            serde_json::to_vec(&make_snap(1_794_441_600, 0.15, "2026-11-12T00:00:00Z")).unwrap(),
        )
        .unwrap();
        save_run(
            &dir,
            Some("run_old"),
            Some("2026-11-12T00:00:00Z".to_owned()),
            serde_json::json!({ "trigger": "scheduled" }),
            sample_report("CN-Cng"),
        )
        .unwrap();
        assert_eq!(prune_scheduled_runs(&dir, 1).unwrap(), 1);
        let archived: ForecastWarmStateBundle =
            serde_json::from_slice(&fs::read(&archived_path).unwrap()).unwrap();
        assert_eq!(archived.valid_t0_epoch_s, 1_794_463_200);
        assert!(!work_old.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn observation_writer_child() {
        let Ok(root) = std::env::var("COLM_OBSERVATION_TEST_ROOT") else {
            return;
        };
        let root = PathBuf::from(root);
        let id = std::env::var("COLM_OBSERVATION_TEST_ID").unwrap();
        fs::write(root.join(format!("ready-{id}")), b"ready").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !root.join("go").is_file() {
            assert!(
                std::time::Instant::now() < deadline,
                "parent did not release writers"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        save_observation(
            &root,
            ForecastObservationRecord {
                station_key: format!("station-{id}"),
                site_name: format!("Station {id}"),
                lat: 22.54,
                lon: 114.06,
                variable: "discharge".to_owned(),
                csv_text: "time_iso,obs_discharge_m3s\n2026-11-12T00:00,8.0\n".repeat(3000),
                updated_at_iso: String::new(),
            },
        )
        .unwrap();
    }

    #[test]
    fn concurrent_process_observation_writes_preserve_every_station() {
        let dir = temp_runs_dir("cross_process_writes");
        fs::create_dir_all(&dir).unwrap();
        let mut children: Vec<_> = (0..8)
            .map(|id| {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "forecast_store::tests::observation_writer_child",
                        "--nocapture",
                    ])
                    .env("COLM_OBSERVATION_TEST_ROOT", &dir)
                    .env("COLM_OBSERVATION_TEST_ID", id.to_string())
                    .spawn()
                    .unwrap()
            })
            .collect();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !(0..8).all(|id| dir.join(format!("ready-{id}")).is_file()) {
            assert!(
                std::time::Instant::now() < deadline,
                "writers did not start"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let store = store_dir(&dir);
        fs::create_dir_all(&store).unwrap();
        let held_lock = colm_case::file_lock::exclusive(&store.join(".store.lock")).unwrap();
        fs::write(dir.join("go"), b"go").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(120));
        let blocked = children
            .iter_mut()
            .all(|child| child.try_wait().unwrap().is_none());
        drop(held_lock);
        for child in &mut children {
            assert!(child.wait().unwrap().success());
        }
        assert!(blocked, "writers bypassed the cross-process store lock");
        let records = list_observations(&dir);
        assert_eq!(records.len(), 8);
        for id in 0..8 {
            assert!(records
                .iter()
                .any(|record| record.station_key == format!("station-{id}")));
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
