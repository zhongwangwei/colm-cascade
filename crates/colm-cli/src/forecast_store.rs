//! Persistent JSON history store for forecast simulations (`<runs_dir>/.store`).
//!
//! Shared cleanly between `colm-cli forecast-runs-*` (desktop Tauri sidecar / CLI)
//! and `colm-cli forecast-serve` (browser/IDE web server) so runs persist across
//! page reloads and runtimes without touching historical hindcast databases.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use colm_forecast::ForecastReport;
use serde::{Deserialize, Serialize};
use serde_json::Value;

static STORE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn store_mutex() -> &'static Mutex<()> {
    STORE_LOCK.get_or_init(|| Mutex::new(()))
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

fn record_path(runs_dir: &Path, id: &str) -> PathBuf {
    store_dir(runs_dir).join(format!("{id}.json"))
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
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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

    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let path = record_path(runs_dir, &id);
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
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
    load_schedule_unlocked(runs_dir)
}

pub fn seed_default_interval_if_missing(runs_dir: &Path, interval_min: u32) -> Result<()> {
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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

    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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

pub fn evaluate_and_record_alert(
    runs_dir: &Path,
    summary: &ForecastRunSummary,
    report: &ForecastReport,
) -> Result<Option<ForecastAlertRecord>> {
    let (mut record, webhook_url) = {
        let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
        let sched = load_schedule_unlocked(runs_dir);
        let min_rank = risk_rank(&sched.alert_min_level).max(1);
        if risk_rank(&summary.peak_level) < min_rank {
            return Ok(None);
        }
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
        let (hazard_type, title, detail) = match top_hazard {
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
                format!(
                    "{} 最高风险等级达到 {}",
                    summary.site_name, summary.peak_level
                ),
            ),
        };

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
            level: summary.peak_level.clone(),
            score: summary.peak_score,
            title,
            detail,
            webhook_attempted: sched.webhook_url.is_some(),
            webhook_delivered: false,
            webhook_error: None,
            acknowledged: false,
        };
        (rec, sched.webhook_url)
    };

    if let Some(url) = webhook_url {
        let payload = serde_json::json!({
            "event": "colm_forecast_alert",
            "alert": &record,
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

    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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

pub fn prune_scheduled_runs(runs_dir: &Path, retention_runs: usize) -> Result<usize> {
    let keep = retention_runs.max(1);
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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
        if item.id.starts_with("job_sched_") {
            sched_seen += 1;
            if sched_seen > keep {
                removed_ids.push(item.id.clone());
                return false;
            }
        }
        true
    });

    for id in &removed_ids {
        let _ = fs::remove_file(record_path(runs_dir, id));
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
    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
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

    let _guard = store_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let bytes = serde_json::to_vec_pretty(&normalized)?;
    write_atomic(&exposures_path(runs_dir), &bytes)?;
    Ok(normalized)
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
        acknowledge_alerts(&dir, Some(&[alert.id.clone()])).unwrap();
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
}
