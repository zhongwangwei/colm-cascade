//! Pure-Rust Copernicus Climate Data Store (CDS / CADS Retrieve v1) client
//! for point ERA5-Land hourly time-series downloads (`reanalysis-era5-land-timeseries`).
//!
//! Replaces external Python + `cdsapi` runtime dependencies while keeping full
//! on-disk manifest & NetCDF cache compatibility with `colm-forcing`.

use std::fs::{File, OpenOptions};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context, Result};
use colm_forcing::civil::{civil_from_days, days_from_civil};
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

const DEFAULT_CDS_API_URL: &str = "https://cds.climate.copernicus.eu/api";
const ERA5_LAND_DATASET: &str = "reanalysis-era5-land-timeseries";
const STALE_LOCK_AGE_SECS: u64 = 7200;

const ERA5_VARIABLES: [&str; 8] = [
    "2m_temperature",
    "2m_dewpoint_temperature",
    "surface_pressure",
    "total_precipitation",
    "10m_u_component_of_wind",
    "10m_v_component_of_wind",
    "surface_solar_radiation_downwards",
    "surface_thermal_radiation_downwards",
];

/// Parsed `~/.cdsapirc` configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdsApiConfig {
    pub url: String,
    pub key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManifestLocation {
    longitude: f64,
    latitude: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManifestRequest {
    variable: Vec<String>,
    location: ManifestLocation,
    date: Vec<String>,
    data_format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheManifest {
    dataset: String,
    request: ManifestRequest,
    files: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct JobStatusInfo {
    #[serde(rename = "jobID")]
    job_id: Option<String>,
    status: String,
    #[serde(default)]
    message: Option<String>,
}

struct DownloadLockGuard {
    path: PathBuf,
}

impl Drop for DownloadLockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Format helpful `~/.cdsapirc` setup instructions (pure Rust, zero Python required).
pub fn cds_api_config_help(path: &Path) -> String {
    format!(
        "没有找到可用的 CDS API 配置：{}\n\
         请按以下步骤配置（已内置纯 Rust CDS 客户端，无需安装 Python 或 cdsapi）：\n\
         1. 登录 https://cds.climate.copernicus.eu/how-to-api\n\
         2. 将该页面提供的配置内容（url 与 key）原样保存到 {}\n\
         3. 打开 https://cds.climate.copernicus.eu/datasets/reanalysis-era5-land-timeseries 并接受数据许可\n\
         4. 返回软件，再次点击 ERA5-Land 下载。\n\
         软件仅读取本地 ~/.cdsapirc 与 Copernicus 官方 CDS 接口通信，不会展示或外传您的凭据。",
        path.display(),
        path.display()
    )
}

/// Locate `~/.cdsapirc` path from `HOME` / `USERPROFILE`.
pub fn default_cdsapirc_path() -> Result<PathBuf> {
    let variables = if cfg!(windows) {
        ["USERPROFILE", "HOME"]
    } else {
        ["HOME", "USERPROFILE"]
    };
    let home = variables
        .into_iter()
        .find_map(|name| std::env::var_os(name).filter(|value| !value.is_empty()))
        .context("无法确定用户主目录，不能查找 ~/.cdsapirc")?;
    Ok(PathBuf::from(home).join(".cdsapirc"))
}

/// Validate and parse `.cdsapirc` content.
pub fn parse_cdsapirc_str(content: &str, path_hint: &Path) -> Result<CdsApiConfig> {
    let mut url: Option<String> = None;
    let mut key: Option<String> = None;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let k_lower = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match k_lower.as_str() {
            "url" if !val.is_empty() => url = Some(val.to_string()),
            "key" if !val.is_empty() => key = Some(val.to_string()),
            _ => {}
        }
    }
    let Some(key) = key else {
        bail!(
            "~/.cdsapirc 缺少有效的 `key:` 字段。\n{}",
            cds_api_config_help(path_hint)
        );
    };
    Ok(CdsApiConfig {
        url: url.unwrap_or_else(|| DEFAULT_CDS_API_URL.to_string()),
        key,
    })
}

/// Load `~/.cdsapirc` from a specific path.
pub fn load_cds_api_config_at(path: &Path) -> Result<CdsApiConfig> {
    let metadata = std::fs::metadata(path).with_context(|| cds_api_config_help(path))?;
    if !metadata.is_file() || metadata.len() == 0 {
        bail!("{}", cds_api_config_help(path));
    }
    let content = std::fs::read_to_string(path).with_context(|| cds_api_config_help(path))?;
    parse_cdsapirc_str(&content, path)
}

/// Normalize a CDS base URL (e.g. `https://cds.climate.copernicus.eu/api`) into CADS Retrieve v1 root.
pub fn normalize_cads_retrieve_base(raw_url: &str) -> String {
    let trimmed = raw_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/retrieve/v1") {
        return trimmed.to_string();
    }
    if trimmed.ends_with("/v2") {
        let prefix = trimmed.trim_end_matches("/v2").trim_end_matches('/');
        return format!("{prefix}/retrieve/v1");
    }
    format!("{trimmed}/retrieve/v1")
}

fn parse_yyyy_mm_dd(s: &str) -> Result<(i32, u32, u32)> {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 {
        bail!("Invalid date '{s}', expected YYYY-MM-DD");
    }
    let y = parts[0].parse::<i32>()?;
    let m = parts[1].parse::<u32>()?;
    let d = parts[2].parse::<u32>()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        bail!("Out-of-range calendar date '{s}'");
    }
    Ok((y, m, d))
}

fn shift_date_days(s: &str, delta_days: i64) -> Result<String> {
    let (y, m, d) = parse_yyyy_mm_dd(s)?;
    let shifted = days_from_civil(y, m, d) + delta_days;
    let (sy, sm, sd) = civil_from_days(shifted);
    Ok(format!("{sy:04}-{sm:02}-{sd:02}"))
}

fn parse_manifest_dates(date_range: &str) -> Option<(i64, i64)> {
    let (a, b) = date_range.split_once('/')?;
    let (ya, ma, da) = parse_yyyy_mm_dd(a).ok()?;
    let (yb, mb, db) = parse_yyyy_mm_dd(b).ok()?;
    Some((days_from_civil(ya, ma, da), days_from_civil(yb, mb, db)))
}

fn cached_files_cover_request(
    cache_dir: &Path,
    expected_vars: &[String],
    grid_lat: f64,
    grid_lon: f64,
    start_day: i64,
    end_day: i64,
) -> Option<Vec<PathBuf>> {
    let entries = std::fs::read_dir(cache_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str())?;
        if !name.starts_with("era5land_timeseries_") || !name.ends_with(".json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<CacheManifest>(&raw) else {
            continue;
        };
        if manifest.request.variable != expected_vars {
            continue;
        }
        if (manifest.request.location.latitude - grid_lat).abs() > 1e-6
            || (manifest.request.location.longitude - grid_lon).abs() > 1e-6
            || manifest.request.date.len() != 1
        {
            continue;
        }
        let Some((saved_start, saved_end)) = parse_manifest_dates(&manifest.request.date[0]) else {
            continue;
        };
        if saved_start <= start_day && saved_end >= end_day && !manifest.files.is_empty() {
            let paths: Vec<PathBuf> = manifest
                .files
                .iter()
                .map(|file_name| cache_dir.join(file_name))
                .collect();
            if paths
                .iter()
                .all(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0))
            {
                return Some(paths);
            }
        }
    }
    None
}

fn acquire_download_lock(cache_dir: &Path) -> Result<DownloadLockGuard> {
    let lock_path = cache_dir.join(".download.lock.pid");
    let mut announced = false;
    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(mut file) => {
                let _ = writeln!(file, "pid={}", std::process::id());
                return Ok(DownloadLockGuard { path: lock_path });
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                if let Ok(meta) = std::fs::metadata(&lock_path) {
                    if let Ok(modified) = meta.modified() {
                        if SystemTime::now()
                            .duration_since(modified)
                            .is_ok_and(|age| age.as_secs() > STALE_LOCK_AGE_SECS)
                        {
                            let _ = std::fs::remove_file(&lock_path);
                            continue;
                        }
                    }
                }
                if !announced {
                    println!(
                        "another ERA5-Land request is writing this shared point cache; waiting…"
                    );
                    announced = true;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("Failed acquiring cache lock {}", lock_path.display())
                });
            }
        }
    }
}

/// Extract result download HREF from CADS `/jobs/{id}/results` JSON payload.
pub(crate) fn extract_result_href(json: &serde_json::Value) -> Option<String> {
    if let Some(href) = json
        .get("asset")
        .and_then(|v| v.get("value"))
        .and_then(|v| v.get("href"))
        .and_then(|v| v.as_str())
    {
        return Some(href.to_string());
    }
    if let Some(href) = json.get("href").and_then(|v| v.as_str()) {
        return Some(href.to_string());
    }
    if let Some(obj) = json.as_object() {
        for val in obj.values() {
            if let Some(href) = val
                .get("value")
                .and_then(|v| v.get("href"))
                .and_then(|v| v.as_str())
                .or_else(|| val.get("href").and_then(|v| v.as_str()))
            {
                return Some(href.to_string());
            }
        }
    }
    None
}

fn format_cds_http_error(status: u16, body: &str, url: &str) -> String {
    let parsed_detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.get("detail")
                .and_then(|d| d.as_str())
                .or_else(|| v.get("message").and_then(|d| d.as_str()))
                .or_else(|| v.get("title").and_then(|d| d.as_str()))
                .map(ToOwned::to_owned)
        });
    let detail = parsed_detail.unwrap_or_else(|| body.trim().to_string());
    format!(
        "ERA5-Land CDS request failed (HTTP {status} at {url}): {detail}\n\
         Check ~/.cdsapirc and accept the dataset terms at \
         https://cds.climate.copernicus.eu/datasets/reanalysis-era5-land-timeseries"
    )
}

fn is_zip_file(path: &Path) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic).is_ok() && &magic == b"PK\x03\x04"
}

fn unpack_or_install_download(
    download_path: &Path,
    cache_dir: &Path,
    key: &str,
) -> Result<Vec<PathBuf>> {
    let mut created = Vec::new();
    if is_zip_file(download_path) {
        let reader = BufReader::new(File::open(download_path)?);
        let mut archive = ZipArchive::new(reader).context("Invalid ZIP archive from CDS")?;
        let mut nc_idx = 0usize;
        for i in 0..archive.len() {
            let mut member = archive.by_index(i)?;
            if member.is_dir() {
                continue;
            }
            let Some(base_name) = Path::new(member.name())
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToOwned::to_owned)
            else {
                continue;
            };
            if !base_name.to_ascii_lowercase().ends_with(".nc") {
                continue;
            }
            let target = cache_dir.join(format!("{key}_{nc_idx:02}_{base_name}"));
            let part = cache_dir.join(format!(".{key}_{nc_idx:02}_{base_name}.part"));
            {
                let mut out_file = File::create(&part)?;
                std::io::copy(&mut member, &mut out_file)?;
                out_file.flush()?;
            }
            std::fs::rename(&part, &target)?;
            created.push(target);
            nc_idx += 1;
        }
        if created.is_empty() {
            bail!("ERA5-Land ZIP response contains no NetCDF (.nc) file");
        }
    } else {
        let target = cache_dir.join(format!("{key}.nc"));
        std::fs::rename(download_path, &target)?;
        created.push(target);
    }

    if created
        .iter()
        .any(|p| !std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0))
    {
        bail!("ERA5-Land download produced an empty NetCDF file");
    }
    Ok(created)
}

/// Download a point ERA5-Land hourly NetCDF time series from Copernicus CDS in pure Rust.
pub fn download_era5land_timeseries(
    destination: &Path,
    latitude: f64,
    longitude: f64,
    start: &str,
    end: &str,
) -> Result<PathBuf> {
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        bail!("ERA5-Land point is outside the valid latitude/longitude range");
    }
    let (sy, sm, sd) = parse_yyyy_mm_dd(start)?;
    let (ey, em, ed) = parse_yyyy_mm_dd(end)?;
    if days_from_civil(sy, sm, sd) > days_from_civil(ey, em, ed) {
        bail!("ERA5-Land start date {start} is after end date {end}");
    }

    let cdsapirc_path = default_cdsapirc_path()?;
    let cfg = load_cds_api_config_at(&cdsapirc_path)?;
    let retrieve_base = normalize_cads_retrieve_base(&cfg.url);

    std::fs::create_dir_all(destination)
        .with_context(|| format!("cannot create {}", destination.display()))?;
    let grid_lat = (latitude * 10.0).round() / 10.0;
    let grid_lon = (longitude * 10.0).round() / 10.0;
    let point_cache = destination.join(colm_forcing::era5_point_cache_name(grid_lat, grid_lon));
    std::fs::create_dir_all(&point_cache)
        .with_context(|| format!("cannot create {}", point_cache.display()))?;

    let padded_start = shift_date_days(start, -1)?;
    let padded_end = shift_date_days(end, 1)?;
    let (psy, psm, psd) = parse_yyyy_mm_dd(&padded_start)?;
    let (pey, pem, ped) = parse_yyyy_mm_dd(&padded_end)?;
    let padded_start_days = days_from_civil(psy, psm, psd);
    let padded_end_days = days_from_civil(pey, pem, ped);

    let variables: Vec<String> = ERA5_VARIABLES.iter().map(|s| (*s).to_string()).collect();
    if cached_files_cover_request(
        &point_cache,
        &variables,
        grid_lat,
        grid_lon,
        padded_start_days,
        padded_end_days,
    )
    .is_some()
    {
        println!("cached {}", point_cache.display());
        println!("ERA5-Land cache ready: {}", point_cache.display());
        return Ok(point_cache);
    }

    let _lock = acquire_download_lock(&point_cache)?;
    if cached_files_cover_request(
        &point_cache,
        &variables,
        grid_lat,
        grid_lon,
        padded_start_days,
        padded_end_days,
    )
    .is_some()
    {
        println!("cached {}", point_cache.display());
        println!("ERA5-Land cache ready: {}", point_cache.display());
        return Ok(point_cache);
    }

    let key = format!("era5land_timeseries_{padded_start}_{padded_end}");
    let request_meta = ManifestRequest {
        variable: variables,
        location: ManifestLocation {
            longitude: grid_lon,
            latitude: grid_lat,
        },
        date: vec![format!("{padded_start}/{padded_end}")],
        data_format: "netcdf".to_string(),
    };

    println!(
        "submitting {grid_lat:.1}, {grid_lon:.1}: {padded_start} to {padded_end}; CDS may queue the request"
    );

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent("colm-era5-rust/0.2")
        .build()
        .into();

    let exec_url = format!("{retrieve_base}/processes/{ERA5_LAND_DATASET}/execution");
    let exec_body = serde_json::json!({ "inputs": request_meta });
    let mut submit_resp = agent
        .post(&exec_url)
        .header("PRIVATE-TOKEN", &cfg.key)
        .header("Accept", "application/json")
        .send_json(&exec_body)
        .with_context(|| format!("Failed connecting to CDS endpoint {exec_url}"))?;
    let submit_status = submit_resp.status().as_u16();
    let submit_text = submit_resp.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&submit_status) {
        bail!(
            "{}",
            format_cds_http_error(submit_status, &submit_text, &exec_url)
        );
    }
    let mut job_info: JobStatusInfo = serde_json::from_str(&submit_text)
        .with_context(|| format!("Invalid CDS job response: {submit_text}"))?;
    let job_id = job_info
        .job_id
        .clone()
        .context("CDS execution response missing jobID")?;

    let status_url = format!("{retrieve_base}/jobs/{job_id}");
    let mut poll_secs = 2u64;
    loop {
        match job_info.status.as_str() {
            "successful" => break,
            "failed" | "rejected" | "dismissed" => {
                bail!(
                    "CDS ERA5-Land job {job_id} {}: {}",
                    job_info.status,
                    job_info
                        .message
                        .unwrap_or_else(|| "no server detail".to_string())
                );
            }
            _ => {
                std::thread::sleep(Duration::from_secs(poll_secs));
                poll_secs = (poll_secs + 1).min(6);
                let mut poll_resp = agent
                    .get(&status_url)
                    .header("PRIVATE-TOKEN", &cfg.key)
                    .header("Accept", "application/json")
                    .call()
                    .with_context(|| format!("Polling CDS job {job_id}"))?;
                let st = poll_resp.status().as_u16();
                let txt = poll_resp.body_mut().read_to_string().unwrap_or_default();
                if !(200..300).contains(&st) {
                    bail!("{}", format_cds_http_error(st, &txt, &status_url));
                }
                job_info = serde_json::from_str(&txt)
                    .with_context(|| format!("Invalid CDS poll JSON: {txt}"))?;
            }
        }
    }

    let results_url = format!("{retrieve_base}/jobs/{job_id}/results");
    let mut res_resp = agent
        .get(&results_url)
        .header("PRIVATE-TOKEN", &cfg.key)
        .header("Accept", "application/json")
        .call()
        .with_context(|| format!("Fetching CDS job results {job_id}"))?;
    let res_status = res_resp.status().as_u16();
    let res_text = res_resp.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&res_status) {
        bail!(
            "{}",
            format_cds_http_error(res_status, &res_text, &results_url)
        );
    }
    let res_json: serde_json::Value = serde_json::from_str(&res_text)
        .with_context(|| format!("Invalid CDS results JSON: {res_text}"))?;
    let download_href = extract_result_href(&res_json)
        .with_context(|| format!("CDS results missing asset href: {res_text}"))?;

    let download_tmp = point_cache.join(format!(".{key}.{}.download", std::process::id()));
    let download_agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(600)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent("colm-era5-rust/0.2")
        .build()
        .into();

    let download_result = (|| -> Result<Vec<PathBuf>> {
        let mut dl_resp = download_agent
            .get(&download_href)
            .call()
            .with_context(|| format!("Downloading ERA5-Land payload from {download_href}"))?;
        let dl_status = dl_resp.status().as_u16();
        if !(200..300).contains(&dl_status) {
            let err_txt = dl_resp.body_mut().read_to_string().unwrap_or_default();
            bail!(
                "{}",
                format_cds_http_error(dl_status, &err_txt, &download_href)
            );
        }
        {
            let mut out_file = File::create(&download_tmp)?;
            let mut reader = dl_resp.body_mut().as_reader();
            std::io::copy(&mut reader, &mut out_file)?;
            out_file.flush()?;
        }
        unpack_or_install_download(&download_tmp, &point_cache, &key)
    })();

    if download_tmp.exists() {
        let _ = std::fs::remove_file(&download_tmp);
    }
    let created = download_result?;

    let manifest = CacheManifest {
        dataset: ERA5_LAND_DATASET.to_string(),
        request: request_meta,
        files: created
            .iter()
            .filter_map(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(ToOwned::to_owned)
            })
            .collect(),
    };
    let manifest_path = point_cache.join(format!("{key}.json"));
    let part_manifest = point_cache.join(format!("{key}.json.part"));
    std::fs::write(&part_manifest, serde_json::to_string_pretty(&manifest)?)?;
    std::fs::rename(&part_manifest, &manifest_path)?;

    println!("ERA5-Land cache ready: {}", point_cache.display());
    Ok(point_cache)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cdsapirc_and_normalizes_cads_v1_url() {
        let raw = "\n# CDS key\nurl: https://cds.climate.copernicus.eu/api\nkey: 12345678-aaaa-bbbb-cccc-1234567890ab\n";
        let cfg = parse_cdsapirc_str(raw, Path::new("/tmp/.cdsapirc")).unwrap();
        assert_eq!(cfg.url, "https://cds.climate.copernicus.eu/api");
        assert_eq!(cfg.key, "12345678-aaaa-bbbb-cccc-1234567890ab");
        assert_eq!(
            normalize_cads_retrieve_base(&cfg.url),
            "https://cds.climate.copernicus.eu/api/retrieve/v1"
        );
        assert_eq!(
            normalize_cads_retrieve_base("https://cds.climate.copernicus.eu/api/v2/"),
            "https://cds.climate.copernicus.eu/api/retrieve/v1"
        );
    }

    #[test]
    fn missing_cdsapirc_lists_pure_rust_steps_without_python() {
        let path = std::env::temp_dir().join(format!(
            "colm-cdsapi-missing-rust-{}-.cdsapirc",
            std::process::id()
        ));
        let msg = load_cds_api_config_at(&path).unwrap_err().to_string();
        assert!(msg.contains("https://cds.climate.copernicus.eu/how-to-api"));
        assert!(msg.contains("reanalysis-era5-land-timeseries"));
        assert!(msg.contains("纯 Rust"));
        assert!(!msg.contains("pip install cdsapi"));
    }

    #[test]
    fn extracts_cads_results_asset_href_and_checks_manifest_cache() {
        let payload = serde_json::json!({
            "asset": {
                "value": {
                    "type": "application/zip",
                    "href": "https://object-store.os-api.cci2.ecmwf.int/example/data.zip"
                }
            }
        });
        assert_eq!(
            extract_result_href(&payload).as_deref(),
            Some("https://object-store.os-api.cci2.ecmwf.int/example/data.zip")
        );

        let dir = std::env::temp_dir().join(format!("colm_cds_cache_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("era5land_sample.nc"), b"CDF\x01mock").unwrap();
        let vars: Vec<String> = ERA5_VARIABLES.iter().map(|s| (*s).to_string()).collect();
        let manifest = CacheManifest {
            dataset: ERA5_LAND_DATASET.to_string(),
            request: ManifestRequest {
                variable: vars.clone(),
                location: ManifestLocation {
                    longitude: 115.8,
                    latitude: 41.8,
                },
                date: vec!["2024-01-01/2024-12-31".to_string()],
                data_format: "netcdf".to_string(),
            },
            files: vec!["era5land_sample.nc".to_string()],
        };
        std::fs::write(
            dir.join("era5land_timeseries_2024-01-01_2024-12-31.json"),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();

        let hit = cached_files_cover_request(
            &dir,
            &vars,
            41.8,
            115.8,
            days_from_civil(2024, 3, 1),
            days_from_civil(2024, 3, 15),
        );
        assert!(hit.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
