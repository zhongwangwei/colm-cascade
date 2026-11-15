//! Open-Meteo API client for ECMWF IFS forecasts and past transition data.

use anyhow::{bail, Context, Result};
use serde::Deserialize;

/// Raw hourly output from Open-Meteo forecast API.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct HourlyData {
    pub time: Vec<String>,
    #[serde(default)]
    pub temperature_2m: Vec<Option<f64>>,
    #[serde(default)]
    pub dew_point_2m: Vec<Option<f64>>,
    #[serde(default)]
    pub surface_pressure: Vec<Option<f64>>,
    #[serde(default)]
    pub precipitation: Vec<Option<f64>>,
    #[serde(default)]
    pub wind_speed_10m: Vec<Option<f64>>,
    #[serde(default)]
    pub wind_direction_10m: Vec<Option<f64>>,
    #[serde(default)]
    pub shortwave_radiation: Vec<Option<f64>>,
    #[serde(default)]
    pub cloud_cover: Vec<Option<f64>>,
    #[serde(default)]
    pub soil_temperature_0_to_7cm: Vec<Option<f64>>,
    #[serde(default)]
    pub soil_temperature_7_to_28cm: Vec<Option<f64>>,
    #[serde(default)]
    pub soil_temperature_28_to_100cm: Vec<Option<f64>>,
    #[serde(default, alias = "soil_temperature_100_to_255cm")]
    pub soil_temperature_100_to_289cm: Vec<Option<f64>>,
    #[serde(default)]
    pub soil_moisture_0_to_7cm: Vec<Option<f64>>,
    #[serde(default)]
    pub soil_moisture_7_to_28cm: Vec<Option<f64>>,
    #[serde(default)]
    pub soil_moisture_28_to_100cm: Vec<Option<f64>>,
    #[serde(default, alias = "soil_moisture_100_to_255cm")]
    pub soil_moisture_100_to_289cm: Vec<Option<f64>>,
    #[serde(default)]
    pub snow_depth: Vec<Option<f64>>,
    /// Direct surface downward longwave radiation [W/m^2] when supplied by NWP (e.g. ECMWF `strd`).
    #[serde(default)]
    pub longwave_radiation: Vec<Option<f64>>,
    /// Elevation reported at the grid cell (meters), when returned.
    #[serde(skip)]
    pub elevation_m: Option<f64>,
    /// Number of ensemble members when sourced from a probabilistic ensemble (e.g. 51 for IFS-ENS).
    #[serde(skip)]
    pub ensemble_member_count: Option<u32>,
    /// Index of forecast initialization `T0` in `time` when leading archive nulls were trimmed.
    #[serde(skip)]
    pub t0_index_hint: Option<usize>,
    /// Hourly precipitation quantiles across ensemble members [mm/h].
    #[serde(skip)]
    pub precip_p10: Vec<Option<f64>>,
    #[serde(skip)]
    pub precip_p50: Vec<Option<f64>>,
    #[serde(skip)]
    pub precip_p90: Vec<Option<f64>>,
    /// Hourly 2m temperature P10 / P90 bounds across ensemble members [°C].
    #[serde(skip)]
    pub temp_p10: Vec<Option<f64>>,
    #[serde(skip)]
    pub temp_p90: Vec<Option<f64>>,
    /// Hourly exceedance probability (%) of precipitation >= 3 mm/h across ensemble members.
    #[serde(skip)]
    pub precip_prob_ge3_pct: Vec<Option<f64>>,
    /// Hourly exceedance probability (%) of precipitation >= 10 mm/h across ensemble members.
    #[serde(skip)]
    pub precip_prob_ge10_pct: Vec<Option<f64>>,
    /// Member-by-member forecast-window cumulative precipitation quantiles `(P10, P50, P90)` [mm].
    #[serde(skip)]
    pub total_precip_quantiles_mm: Option<(f64, f64, f64)>,
    /// Probability (%) across ensemble members that forecast max 24h precipitation >= 25 mm.
    #[serde(skip)]
    pub prob_24h_ge25_pct: Option<f64>,
    /// Probability (%) across ensemble members that forecast max 24h precipitation >= 50 mm.
    #[serde(skip)]
    pub prob_24h_ge50_pct: Option<f64>,
    /// Physically coherent ensemble member forcing trajectories when available
    /// (`ifs_ens_p10`/`p50`/`p90` or `ecmwf_ifs_official`/`ecmwf_aifs025`/`noaa_gfs`).
    #[serde(skip)]
    pub ensemble_members: Vec<EnsembleMemberForcing>,
}

/// Single physically coherent ensemble member atmospheric forcing trajectory.
#[derive(Debug, Clone)]
pub struct EnsembleMemberForcing {
    pub member_id: String,
    pub weight: f64,
    pub hourly: HourlyData,
}

#[derive(Debug, Deserialize)]
struct ApiResponse {
    #[serde(default)]
    error: Option<bool>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    elevation: Option<f64>,
    hourly: Option<HourlyData>,
}

/// Compute area/speed-weighted vector mean meteorological wind direction (`0..360°`,
/// clockwise from North, direction wind blows *from*).
///
/// Input items are `(wind_speed_ms, wind_dir_from_deg, weight)`.
pub fn vector_mean_wind_dir_deg(samples: &[(f64, f64, f64)]) -> Option<f64> {
    let mut u_sum = 0.0_f64;
    let mut v_sum = 0.0_f64;
    let mut w_sum = 0.0_f64;
    for &(speed_ms, dir_deg, weight) in samples {
        if !speed_ms.is_finite() || !dir_deg.is_finite() || !weight.is_finite() || weight <= 0.0 {
            continue;
        }
        let eff_w = weight * speed_ms.max(0.2);
        let rad = dir_deg.to_radians();
        u_sum += -eff_w * rad.sin();
        v_sum += -eff_w * rad.cos();
        w_sum += eff_w;
    }
    if w_sum <= 0.0 || (u_sum.abs() < 1e-12 && v_sum.abs() < 1e-12) {
        return None;
    }
    let dir = (-u_sum).atan2(-v_sum).to_degrees().rem_euclid(360.0);
    Some((dir * 10.0).round() / 10.0)
}

/// Fetch combined past transition + future forecast for ECMWF IFS 0.25 deg model.
///
/// `past_days`: number of days prior to current date (e.g. 5 to fill the ERA5 latency gap).
/// `forecast_days`: number of days of forward prediction (e.g. 7 or 14).
fn build_open_meteo_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(8)))
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .into()
}

pub fn fetch_open_meteo_ifs(
    lat: f64,
    lon: f64,
    past_days: u32,
    forecast_days: u32,
) -> Result<HourlyData> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?\
        latitude={lat}&longitude={lon}&timezone=GMT&\
        past_days={past_days}&forecast_days={forecast_days}&wind_speed_unit=ms&\
        models=ecmwf_ifs025&\
        hourly=temperature_2m,dew_point_2m,surface_pressure,precipitation,wind_speed_10m,wind_direction_10m,shortwave_radiation,cloud_cover,\
        soil_temperature_0_to_7cm,soil_temperature_7_to_28cm,soil_temperature_28_to_100cm,soil_temperature_100_to_255cm,\
        soil_moisture_0_to_7cm,soil_moisture_7_to_28cm,soil_moisture_28_to_100cm,soil_moisture_100_to_255cm,snow_depth"
    );

    let agent = build_open_meteo_agent();
    let resp_str = agent
        .get(&url)
        .call()
        .context("Failed to connect to Open-Meteo API")?
        .body_mut()
        .read_to_string()
        .context("Failed to read response body from Open-Meteo")?;

    parse_open_meteo_response(&resp_str)
}

/// Parse an Open-Meteo forecast JSON payload and propagate grid elevation onto `HourlyData`.
pub fn parse_open_meteo_response(resp_str: &str) -> Result<HourlyData> {
    let resp: ApiResponse =
        serde_json::from_str(resp_str).context("Failed to parse Open-Meteo JSON response")?;

    if resp.error.unwrap_or(false) {
        let reason = resp
            .reason
            .unwrap_or_else(|| "Unknown API error".to_string());
        bail!("Open-Meteo API error: {reason}");
    }

    let mut hourly = resp
        .hourly
        .context("No hourly data present in Open-Meteo response")?;
    hourly.elevation_m = resp.elevation;
    Ok(hourly)
}

/// Parse an Open-Meteo single or batch JSON payload into `Vec<HourlyData>`.
pub fn parse_open_meteo_batch_response(
    resp_str: &str,
    expected_count: usize,
) -> Result<Vec<HourlyData>> {
    if expected_count == 1 && resp_str.trim_start().starts_with('{') {
        return Ok(vec![parse_open_meteo_response(resp_str)?]);
    }
    let trimmed = resp_str.trim_start();
    if trimmed.starts_with('[') {
        let items: Vec<ApiResponse> = serde_json::from_str(trimmed)
            .context("Failed to parse Open-Meteo batch JSON array response")?;
        if items.len() != expected_count {
            bail!(
                "Open-Meteo batch returned {} locations, expected {expected_count}",
                items.len()
            );
        }
        let mut out = Vec::with_capacity(items.len());
        for resp in items {
            if resp.error.unwrap_or(false) {
                let reason = resp
                    .reason
                    .unwrap_or_else(|| "Unknown API error".to_string());
                bail!("Open-Meteo API error: {reason}");
            }
            let mut hourly = resp
                .hourly
                .context("No hourly data present in Open-Meteo batch item")?;
            hourly.elevation_m = resp.elevation;
            out.push(hourly);
        }
        Ok(out)
    } else {
        Ok(vec![parse_open_meteo_response(trimmed)?])
    }
}

/// Fetch Open-Meteo ECMWF IFS 0.25 deg hourly series across every active cell in `spec`
/// using batched multi-coordinate API queries across bounded worker threads.
pub fn fetch_open_meteo_ifs_grid(
    spec: &crate::region::RegionalGridSpec,
    past_days: u32,
    forecast_days: u32,
) -> Result<crate::region::RegionalHourlyGrid> {
    let active = spec.active_cells();
    const BATCH_LIMIT: usize = 64;
    let chunks: Vec<&[(usize, usize, f64, f64)]> = active.chunks(BATCH_LIMIT).collect();
    let workers = chunks.len().clamp(1, 4);
    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let mut chunk_results: Vec<Option<Result<Vec<HourlyData>>>> =
        (0..chunks.len()).map(|_| None).collect();
    let results_mutex = std::sync::Mutex::new(&mut chunk_results);

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let agent = build_open_meteo_agent();
                loop {
                    let cidx = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if cidx >= chunks.len() {
                        break;
                    }
                    let chunk = chunks[cidx];
                    let res = (|| -> Result<Vec<HourlyData>> {
                        let lats_csv: String = chunk
                            .iter()
                            .map(|&(_, _, lat, _)| format!("{lat:.4}"))
                            .collect::<Vec<_>>()
                            .join(",");
                        let lons_csv: String = chunk
                            .iter()
                            .map(|&(_, _, _, lon)| format!("{lon:.4}"))
                            .collect::<Vec<_>>()
                            .join(",");
                        let url = format!(
                            "https://api.open-meteo.com/v1/forecast?\
                            latitude={lats_csv}&longitude={lons_csv}&timezone=GMT&\
                            past_days={past_days}&forecast_days={forecast_days}&wind_speed_unit=ms&\
                            models=ecmwf_ifs025&\
                            hourly=temperature_2m,dew_point_2m,surface_pressure,precipitation,wind_speed_10m,wind_direction_10m,shortwave_radiation,cloud_cover,\
                            soil_temperature_0_to_7cm,soil_temperature_7_to_28cm,soil_temperature_28_to_100cm,soil_temperature_100_to_255cm,\
                            soil_moisture_0_to_7cm,soil_moisture_7_to_28cm,soil_moisture_28_to_100cm,soil_moisture_100_to_255cm,snow_depth"
                        );
                        let resp_str = agent
                            .get(&url)
                            .call()
                            .context("Failed to connect to Open-Meteo batch API")?
                            .body_mut()
                            .read_to_string()
                            .context("Failed reading Open-Meteo batch response")?;
                        parse_open_meteo_batch_response(&resp_str, chunk.len())
                    })();
                    let mut guard = results_mutex.lock().unwrap();
                    guard[cidx] = Some(res);
                }
            });
        }
    });

    let mut all_series = Vec::with_capacity(active.len());
    for slot in chunk_results {
        let batch = slot.context("Missing Open-Meteo batch result")??;
        all_series.extend(batch);
    }
    crate::region::RegionalHourlyGrid::from_active_series(spec.clone(), all_series)
}

/// Deliver a JSON alert webhook payload to an HTTP/HTTPS endpoint with an 8s timeout.
pub fn post_alert_webhook_json(url: &str, payload: &serde_json::Value) -> Result<u16> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        bail!("Alert webhook URL must start with http:// or https://");
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(8)))
        .timeout_connect(Some(std::time::Duration::from_secs(5)))
        .http_status_as_error(false)
        .build()
        .into();
    let resp = agent
        .post(trimmed)
        .header("User-Agent", "colm-forecast-webhook/1.0")
        .send_json(payload)
        .with_context(|| format!("Failed sending webhook POST to {trimmed}"))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        bail!("Webhook endpoint {trimmed} responded with HTTP {status}");
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_open_meteo_response_attaches_elevation_and_soil() {
        let json = r#"{
            "elevation": 147.0,
            "hourly": {
                "time": ["2026-11-12T00:00", "2026-11-12T01:00"],
                "temperature_2m": [5.2, 4.9],
                "precipitation": [0.0, 0.4],
                "soil_temperature_0_to_7cm": [-2.5, -2.3],
                "soil_moisture_0_to_7cm": [0.27, 0.27],
                "snow_depth": [0.01, 0.01]
            }
        }"#;
        let parsed = parse_open_meteo_response(json).expect("valid response");
        assert_eq!(parsed.elevation_m, Some(147.0));
        assert_eq!(parsed.time.len(), 2);
        assert_eq!(parsed.temperature_2m, vec![Some(5.2), Some(4.9)]);
        assert_eq!(
            parsed.soil_temperature_0_to_7cm,
            vec![Some(-2.5), Some(-2.3)]
        );
        assert_eq!(parsed.soil_moisture_0_to_7cm, vec![Some(0.27), Some(0.27)]);
        assert_eq!(parsed.snow_depth, vec![Some(0.01), Some(0.01)]);
        assert!(parsed.soil_moisture_28_to_100cm.is_empty());
    }

    #[test]
    fn vector_mean_wind_dir_handles_north_wraparound() {
        let avg = vector_mean_wind_dir_deg(&[(5.0, 350.0, 1.0), (5.0, 10.0, 1.0)]).unwrap();
        assert!(
            !(1.0..=359.0).contains(&avg),
            "expected ~0 deg across 350/10 wrap-around, got {avg}"
        );
        let east = vector_mean_wind_dir_deg(&[(4.0, 90.0, 1.0), (4.0, 90.0, 2.0)]).unwrap();
        assert!((east - 90.0).abs() < 0.1);
        assert_eq!(vector_mean_wind_dir_deg(&[]), None);
    }

    #[test]
    fn parse_open_meteo_response_surfaces_api_error() {
        let json = r#"{"error": true, "reason": "Invalid coordinate"}"#;
        let err = parse_open_meteo_response(json).expect_err("should fail");
        assert!(err.to_string().contains("Invalid coordinate"));
    }

    #[test]
    fn post_alert_webhook_json_validates_scheme_and_posts_json() {
        let invalid = post_alert_webhook_json("ftp://example.com/hook", &serde_json::json!({}));
        assert!(invalid.is_err());

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut sock, _) = listener.accept().unwrap();
            sock.set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .ok();
            let mut accumulated = Vec::new();
            let mut chunk = [0u8; 2048];
            let mut expected_total: Option<usize> = None;
            loop {
                match sock.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        accumulated.extend_from_slice(&chunk[..n]);
                        if expected_total.is_none() {
                            if let Some(hdr_end) = accumulated
                                .windows(4)
                                .position(|w| w == b"\r\n\r\n")
                            {
                                let hdr = String::from_utf8_lossy(&accumulated[..hdr_end]);
                                let content_len = hdr
                                    .lines()
                                    .find_map(|line| {
                                        let (k, v) = line.split_once(':')?;
                                        if k.trim().eq_ignore_ascii_case("content-length") {
                                            v.trim().parse::<usize>().ok()
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or(0);
                                expected_total = Some(hdr_end + 4 + content_len);
                            }
                        }
                        if let Some(total) = expected_total {
                            if accumulated.len() >= total {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let req = String::from_utf8_lossy(&accumulated).to_string();
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                .unwrap();
            req
        });

        let url = format!("http://{addr}/alert");
        let status = post_alert_webhook_json(
            &url,
            &serde_json::json!({"alertId": "al_1", "level": "warning"}),
        )
        .expect("webhook POST succeeds");
        assert_eq!(status, 200);

        let req = server.join().unwrap();
        assert!(req.starts_with("POST /alert "));
        assert!(req.to_ascii_lowercase().contains("application/json"));
        assert!(req.contains("al_1"));
    }
}
