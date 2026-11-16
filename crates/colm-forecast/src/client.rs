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

/// Perturbation parameters applied to meteorological forcing before CoLM-rs
/// NetCDF rendering & simulation ("What-If Stress Sandbox -> Exact Physics Run").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForcingStressSpec {
    pub precip_multiplier: f64,
    pub sat_offset_pct: f64,
    pub storm_shift_hours: i32,
}

impl Default for ForcingStressSpec {
    fn default() -> Self {
        Self {
            precip_multiplier: 1.0,
            sat_offset_pct: 0.0,
            storm_shift_hours: 0,
        }
    }
}

impl ForcingStressSpec {
    pub fn is_active(self) -> bool {
        (self.precip_multiplier - 1.0).abs() > 1e-4
            || self.sat_offset_pct.abs() > 1e-4
            || self.storm_shift_hours != 0
    }
}

fn shift_post_t0_opt_series(values: &mut [Option<f64>], t0: usize, n: usize, shift_h: i32) {
    if shift_h == 0 || t0 >= n || values.len() < n {
        return;
    }
    let orig = values.to_owned();
    for (idx, item) in values.iter_mut().enumerate().take(n).skip(t0) {
        let src = (idx as isize) - (shift_h as isize);
        *item = if src >= (t0 as isize) && (src as usize) < n {
            orig[src as usize]
        } else {
            Some(0.0)
        };
    }
}

/// Reuse the source ensemble's statistics only when every member is available.
pub(crate) fn recompute_ensemble_stats_with_members(
    data: &mut HourlyData,
    members: &[&HourlyData],
    t0: usize,
) {
    if members.is_empty()
        || data
            .ensemble_member_count
            .is_some_and(|n| n as usize != members.len())
    {
        return;
    }
    let precip: Vec<&[Option<f64>]> = members.iter().map(|m| m.precipitation.as_slice()).collect();
    let temp: Vec<&[Option<f64>]> = members
        .iter()
        .map(|m| m.temperature_2m.as_slice())
        .collect();
    let stats =
        crate::ifs_ens::compute_member_probabilistic_stats(&precip, &temp, data.time.len(), t0);
    data.precip_p10 = stats.precip_p10;
    data.precip_p50 = stats.precip_p50;
    data.precip_p90 = stats.precip_p90;
    data.precip_prob_ge3_pct = stats.precip_prob_ge3_pct;
    data.precip_prob_ge10_pct = stats.precip_prob_ge10_pct;
    data.total_precip_quantiles_mm = stats.total_precip_quantiles_mm;
    data.prob_24h_ge25_pct = stats.prob_24h_ge25_pct;
    data.prob_24h_ge50_pct = stats.prob_24h_ge50_pct;
}

/// Perturb single-point (and embedded coherent ensemble members') hourly forcing
/// cleanly in place before CoLM-rs NetCDF generation and `GridRiverLakeFlow` execution.
pub fn apply_stress_to_hourly(data: &mut HourlyData, past_days: u32, spec: ForcingStressSpec) {
    if !spec.is_active() || data.time.is_empty() {
        return;
    }
    let mult = spec.precip_multiplier.clamp(0.2, 5.0);
    let sat_off = spec.sat_offset_pct.clamp(-25.0, 35.0);
    let shift = spec.storm_shift_hours.clamp(-24, 24);
    let n = data.time.len();
    let t0 = data
        .t0_index_hint
        .unwrap_or_else(|| (past_days as usize) * 24)
        .min(n.saturating_sub(1));

    // 1. Pre-T0 spin-up wetness perturbation: scale antecedent rain and add/remove a gentle
    // pre-storm soaking pulse when antecedent rainfall alone is sparse.
    if sat_off.abs() > 1e-4 && t0 > 0 {
        let pre_scale = (1.0 + sat_off / 25.0).clamp(0.15, 2.8);
        let mut pre_sum = 0.0_f64;
        for v in data.precipitation.iter_mut().take(t0) {
            if let Some(val) = v.as_mut() {
                *val = (*val * pre_scale).max(0.0);
                pre_sum += *val;
            }
        }
        if sat_off > 0.0 && pre_sum < 5.0 {
            let start_w = t0.saturating_sub(14);
            let end_w = t0.saturating_sub(2).max(start_w + 1).min(t0);
            let pulse_h = ((end_w - start_w) as f64).max(1.0);
            let add_rate = (sat_off * 0.8) / pulse_h;
            for idx in start_w..end_w {
                if let Some(slot) = data.precipitation.get_mut(idx) {
                    *slot = Some(slot.unwrap_or(0.0) + add_rate);
                }
            }
        }
        // Shift NWP surface/root initial soil wetness consistently so step-0 profile tracks sat_off
        let dtheta = sat_off * 0.0022;
        for sm_vec in [
            &mut data.soil_moisture_0_to_7cm,
            &mut data.soil_moisture_7_to_28cm,
            &mut data.soil_moisture_28_to_100cm,
        ] {
            for slot in sm_vec.iter_mut() {
                if let Some(v) = slot.as_mut() {
                    *v = (*v + dtheta).clamp(0.04, 0.48);
                }
            }
        }
    }

    // 2. Post-T0 storm timing shift
    if shift != 0 {
        shift_post_t0_opt_series(&mut data.precipitation, t0, n, shift);
        shift_post_t0_opt_series(&mut data.precip_p10, t0, n, shift);
        shift_post_t0_opt_series(&mut data.precip_p50, t0, n, shift);
        shift_post_t0_opt_series(&mut data.precip_p90, t0, n, shift);
        shift_post_t0_opt_series(&mut data.precip_prob_ge3_pct, t0, n, shift);
        shift_post_t0_opt_series(&mut data.precip_prob_ge10_pct, t0, n, shift);
    }

    // 3. Post-T0 precipitation intensity multiplier
    let precip_scaled = (mult - 1.0).abs() > 1e-4;
    if precip_scaled {
        for vec_opt in [
            &mut data.precipitation,
            &mut data.precip_p10,
            &mut data.precip_p50,
            &mut data.precip_p90,
        ] {
            for v in vec_opt.iter_mut().skip(t0) {
                if let Some(val) = v.as_mut() {
                    *val = (*val * mult).max(0.0);
                }
            }
        }
        if let Some((p10, p50, p90)) = data.total_precip_quantiles_mm.as_mut() {
            *p10 *= mult;
            *p50 *= mult;
            *p90 *= mult;
        }
    }

    for mem in &mut data.ensemble_members {
        apply_stress_to_hourly(&mut mem.hourly, past_days, spec);
    }

    // Quantiles alone cannot recover threshold probabilities or shifted event totals.
    // Preserve the exact hourly translation, but remove summaries requiring all members.
    for probabilities in [
        &mut data.precip_prob_ge3_pct,
        &mut data.precip_prob_ge10_pct,
    ] {
        for (idx, value) in probabilities.iter_mut().enumerate() {
            if (idx < t0 && sat_off.abs() > 1e-4) || (idx >= t0 && precip_scaled) {
                *value = None;
            }
        }
    }
    if sat_off.abs() > 1e-4 {
        for quantiles in [
            &mut data.precip_p10,
            &mut data.precip_p50,
            &mut data.precip_p90,
        ] {
            quantiles.iter_mut().take(t0).for_each(|v| *v = None);
        }
    }
    data.prob_24h_ge25_pct = None;
    data.prob_24h_ge50_pct = None;
    if shift != 0 {
        data.total_precip_quantiles_mm = None;
    }
    let members = std::mem::take(&mut data.ensemble_members);
    let member_refs: Vec<&HourlyData> = members.iter().map(|m| &m.hourly).collect();
    recompute_ensemble_stats_with_members(data, &member_refs, t0);
    data.ensemble_members = members;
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
                            if let Some(hdr_end) =
                                accumulated.windows(4).position(|w| w == b"\r\n\r\n")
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

    #[test]
    fn stress_spec_perturbs_post_t0_precip_timing_and_pre_t0_soil_moisture() {
        let mut h = HourlyData {
            time: (0..48)
                .map(|i| format!("2026-11-12T{:02}:00", i % 24))
                .collect(),
            precipitation: (0..48)
                .map(|i| Some(if i == 30 { 10.0 } else { 0.0 }))
                .collect(),
            soil_moisture_0_to_7cm: vec![Some(0.22); 48],
            t0_index_hint: Some(24),
            ..Default::default()
        };
        apply_stress_to_hourly(
            &mut h,
            1,
            ForcingStressSpec {
                precip_multiplier: 1.5,
                sat_offset_pct: 15.0,
                storm_shift_hours: 3,
            },
        );
        // Storm at idx 30 shifts to idx 33 and multiplies by 1.5 -> 15.0 mm/h
        assert!((h.precipitation[30].unwrap() - 0.0).abs() < 1e-6);
        assert!((h.precipitation[33].unwrap() - 15.0).abs() < 1e-6);
        // Pre-T0 soaking pulse adds positive rain before idx 24 and boosts soil moisture
        let pre_rain: f64 = h.precipitation[..24].iter().filter_map(|&v| v).sum();
        assert!(pre_rain > 10.0);
        assert!(h.soil_moisture_0_to_7cm[0].unwrap() > 0.24);
    }

    #[test]
    fn stress_recomputes_ensemble_probabilities_and_quantiles_after_precip_scaling() {
        let times: Vec<String> = (0..48)
            .map(|i| format!("2026-11-{:02}T{:02}:00", 12 + (i / 24), i % 24))
            .collect();
        let make_member = |id: &str, rain_h: f64| EnsembleMemberForcing {
            member_id: id.to_string(),
            weight: 1.0 / 3.0,
            hourly: HourlyData {
                time: times.clone(),
                precipitation: (0..48)
                    .map(|i| Some(if (24..30).contains(&i) { rain_h } else { 0.0 }))
                    .collect(),
                temperature_2m: vec![Some(18.0); 48],
                t0_index_hint: Some(24),
                ..Default::default()
            },
        };
        let mut h = HourlyData {
            time: times.clone(),
            precipitation: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 8.0 } else { 0.0 }))
                .collect(),
            temperature_2m: vec![Some(18.0); 48],
            t0_index_hint: Some(24),
            ensemble_member_count: Some(3),
            precip_p10: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 8.0 } else { 0.0 }))
                .collect(),
            precip_p50: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 8.0 } else { 0.0 }))
                .collect(),
            precip_p90: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 8.0 } else { 0.0 }))
                .collect(),
            precip_prob_ge3_pct: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 100.0 } else { 0.0 }))
                .collect(),
            precip_prob_ge10_pct: vec![Some(0.0); 48],
            total_precip_quantiles_mm: Some((48.0, 48.0, 48.0)),
            prob_24h_ge25_pct: Some(100.0),
            prob_24h_ge50_pct: Some(0.0),
            ensemble_members: vec![
                make_member("p10", 8.0),
                make_member("p50", 8.0),
                make_member("p90", 8.0),
            ],
            ..Default::default()
        };

        // Scaling 48 mm storm down to 0.2x -> 9.6 mm must drop P(24h>=25mm) from 100% -> 0%
        apply_stress_to_hourly(
            &mut h,
            1,
            ForcingStressSpec {
                precip_multiplier: 0.2,
                sat_offset_pct: 0.0,
                storm_shift_hours: 0,
            },
        );
        assert_eq!(h.prob_24h_ge25_pct, Some(0.0));
        assert_eq!(h.prob_24h_ge50_pct, Some(0.0));
        assert_eq!(h.precip_prob_ge3_pct[25], Some(0.0));
        assert!((h.total_precip_quantiles_mm.unwrap().2 - 9.6).abs() < 1e-6);

        // Summary-only payload cannot recover exact probabilities from quantiles.
        let mut summary_only = HourlyData {
            ensemble_members: Vec::new(),
            prob_24h_ge25_pct: Some(100.0),
            precip_prob_ge3_pct: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 100.0 } else { 0.0 }))
                .collect(),
            precip_p10: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 8.0 } else { 0.0 }))
                .collect(),
            precip_p50: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 8.0 } else { 0.0 }))
                .collect(),
            precip_p90: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 8.0 } else { 0.0 }))
                .collect(),
            total_precip_quantiles_mm: Some((48.0, 48.0, 48.0)),
            precipitation: (0..48)
                .map(|i| Some(if (24..30).contains(&i) { 8.0 } else { 0.0 }))
                .collect(),
            time: times,
            t0_index_hint: Some(24),
            ensemble_member_count: Some(51),
            ..Default::default()
        };
        apply_stress_to_hourly(
            &mut summary_only,
            1,
            ForcingStressSpec {
                precip_multiplier: 0.2,
                sat_offset_pct: 0.0,
                storm_shift_hours: 0,
            },
        );
        assert_eq!(summary_only.prob_24h_ge25_pct, None);
        assert_eq!(summary_only.precip_prob_ge3_pct[25], None);

        // Verify downstream hazard risk score drops instead of staying boosted at watch/25+
        let report = crate::hazard::build_forecast_report(
            &h,
            "StressDry",
            "ecmwf_ifs_ens",
            "IFS-ENS",
            23.1,
            113.3,
            1,
            1,
            "",
        )
        .unwrap();
        let flood = report.hazards.iter().find(|hz| hz.id == "flood").unwrap();
        assert_eq!(flood.level, "normal");
        assert!(
            flood.score < 25.0,
            "expected low score, got {}",
            flood.score
        );
    }
    fn stress_test_ensemble() -> HourlyData {
        let mut data = HourlyData {
            time: (0..4).map(|h| format!("2026-11-12T{h:02}:00")).collect(),
            precipitation: vec![Some(0.0), Some(0.0), Some(0.0), Some(20.0)],
            precip_p10: vec![Some(0.0), Some(0.0), Some(0.0), Some(20.0)],
            precip_p50: vec![Some(0.0), Some(0.0), Some(0.0), Some(20.0)],
            precip_p90: vec![Some(0.0), Some(0.0), Some(0.0), Some(20.0)],
            precip_prob_ge3_pct: vec![Some(0.0), Some(0.0), Some(0.0), Some(100.0)],
            precip_prob_ge10_pct: vec![Some(0.0), Some(0.0), Some(0.0), Some(100.0)],
            total_precip_quantiles_mm: Some((20.0, 20.0, 20.0)),
            prob_24h_ge25_pct: Some(0.0),
            prob_24h_ge50_pct: Some(0.0),
            t0_index_hint: Some(1),
            ..Default::default()
        };
        data.ensemble_members = (0..3)
            .map(|i| EnsembleMemberForcing {
                member_id: format!("member-{i}"),
                weight: 1.0 / 3.0,
                hourly: data.clone(),
            })
            .collect();
        data.ensemble_member_count = Some(3);
        data
    }

    #[test]
    fn stress_full_members_recompute_amplified_and_shifted_event_statistics() {
        let mut amplified = stress_test_ensemble();
        apply_stress_to_hourly(
            &mut amplified,
            0,
            ForcingStressSpec {
                precip_multiplier: 3.0,
                ..Default::default()
            },
        );
        assert_eq!(
            amplified.total_precip_quantiles_mm,
            Some((60.0, 60.0, 60.0))
        );
        assert_eq!(amplified.prob_24h_ge25_pct, Some(100.0));
        assert_eq!(amplified.prob_24h_ge50_pct, Some(100.0));

        let mut shifted = stress_test_ensemble();
        apply_stress_to_hourly(
            &mut shifted,
            0,
            ForcingStressSpec {
                storm_shift_hours: 1,
                ..Default::default()
            },
        );
        assert_eq!(shifted.total_precip_quantiles_mm, Some((0.0, 0.0, 0.0)));
        assert_eq!(shifted.prob_24h_ge25_pct, Some(0.0));
        assert_eq!(shifted.precip_prob_ge3_pct, vec![Some(0.0); 4]);
    }

    #[test]
    fn stress_representative_members_do_not_claim_full_ensemble_probabilities() {
        let mut partial = stress_test_ensemble();
        partial.ensemble_member_count = Some(51);
        apply_stress_to_hourly(
            &mut partial,
            0,
            ForcingStressSpec {
                precip_multiplier: 3.0,
                ..Default::default()
            },
        );
        assert_eq!(partial.total_precip_quantiles_mm, Some((60.0, 60.0, 60.0)));
        assert_eq!(partial.precip_p90[3], Some(60.0));
        assert_eq!(partial.precip_prob_ge3_pct[0], Some(0.0));
        assert!(partial.precip_prob_ge3_pct[1..].iter().all(Option::is_none));
        assert_eq!(partial.prob_24h_ge25_pct, None);
        assert_eq!(partial.prob_24h_ge50_pct, None);

        let mut shifted = stress_test_ensemble();
        shifted.ensemble_member_count = Some(51);
        apply_stress_to_hourly(
            &mut shifted,
            0,
            ForcingStressSpec {
                storm_shift_hours: -1,
                ..Default::default()
            },
        );
        assert_eq!(shifted.precip_p90[2], Some(20.0));
        assert_eq!(shifted.precip_prob_ge3_pct[2], Some(100.0));
        assert_eq!(shifted.total_precip_quantiles_mm, None);
        assert_eq!(shifted.prob_24h_ge25_pct, None);
    }
}
