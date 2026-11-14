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

pub fn now_iso_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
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

fn store_dir(runs_dir: &Path) -> PathBuf {
    runs_dir.join(".store")
}

fn index_path(runs_dir: &Path) -> PathBuf {
    store_dir(runs_dir).join("index.json")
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
        if name == "index.json" || !name.ends_with(".json") || name.contains(".tmp.") {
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
}
