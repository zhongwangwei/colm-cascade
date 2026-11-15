//! Shared pure-Rust HTTP Range fetching, GRIB2 bilinear decoding, solar
//! diurnal weighting, and hourly forcing series reconstruction used by
//! `ecmwf_open_data` and `noaa_gfs`.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::io::Cursor;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use colm_forcing::civil::{civil_from_days, days_from_civil};
use grib::{Grib2SubmessageDecoder, LatLons};

use crate::client::HourlyData;

pub(crate) const USER_AGENT: &str = "colm-disaster-forecast/0.2 (pure-rust-grib2)";
pub(crate) const COALESCE_MAX_GAP_BYTES: u64 = 256 * 1024;
pub(crate) const COALESCE_MAX_SPAN_BYTES: u64 = 8 * 1024 * 1024;
pub(crate) const RANGE_WORKER_THREADS: usize = 4;
pub(crate) const GRAVITY: f64 = 9.80665;

#[derive(Debug, Clone)]
pub(crate) struct ByteRequest<K> {
    pub field: K,
    pub offset: u64,
    pub length: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct CoalescedChunk<K> {
    pub start: u64,
    pub end_inclusive: u64,
    pub items: Vec<ByteRequest<K>>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct InstSample {
    pub t2m_c: f64,
    pub d2m_c: f64,
    pub sp_hpa: f64,
    pub u10_ms: f64,
    pub v10_ms: f64,
    pub tcc_pct: f64,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct InitialSoilState {
    pub elev_m: Option<f64>,
    pub sd_m: Option<f64>,
    pub sot1_c: Option<f64>,
    pub sot2_c: Option<f64>,
    pub sot3_c: Option<f64>,
    pub sot4_c: Option<f64>,
    pub vsw1: Option<f64>,
    pub vsw2: Option<f64>,
    pub vsw3: Option<f64>,
    pub vsw4: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GridPointSample {
    pub dlat: f64,
    pub dlon: f64,
    pub val: f64,
}

/// Format UTC epoch seconds as `"YYYY-MM-DDTHH:MM"`.
pub(crate) fn epoch_to_iso_hour(epoch_s: i64) -> String {
    let days = epoch_s.div_euclid(86_400);
    let rem = epoch_s.rem_euclid(86_400);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}")
}

/// Format UTC cycle epoch as `(YYYYMMDD, HH)`.
pub(crate) fn epoch_to_ymd_hh(cycle_epoch: i64) -> (String, String) {
    let days = cycle_epoch.div_euclid(86_400);
    let rem = cycle_epoch.rem_euclid(86_400);
    let hour = rem / 3600;
    let (year, month, day) = civil_from_days(days);
    (format!("{year:04}{month:02}{day:02}"), format!("{hour:02}"))
}

pub(crate) fn build_http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .user_agent(USER_AGENT)
        .build()
        .into()
}

fn sleep_backoff(attempt: usize, retry_after_header: Option<&str>) {
    if let Some(secs) = retry_after_header
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&s| s > 0 && s <= 30)
    {
        std::thread::sleep(Duration::from_secs(secs));
        return;
    }
    let ms = 250u64.saturating_mul(1u64 << attempt.min(5));
    std::thread::sleep(Duration::from_millis(ms));
}

pub(crate) fn fetch_bytes_with_retry(
    agent: &ureq::Agent,
    url: &str,
    range: Option<(u64, u64)>,
) -> Result<Option<Vec<u8>>> {
    const MAX_ATTEMPTS: usize = 5;
    let mut last_err: Option<String> = None;
    for attempt in 0..MAX_ATTEMPTS {
        let req = agent.get(url);
        let req = if let Some((start, end_incl)) = range {
            req.header("Range", &format!("bytes={start}-{end_incl}"))
        } else {
            req
        };
        match req.call() {
            Ok(mut resp) => {
                let status = resp.status().as_u16();
                if status == 404 || status == 403 {
                    return Ok(None);
                }
                if status == 429 || status == 503 || status >= 500 {
                    let retry_after = resp
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .map(ToOwned::to_owned);
                    last_err = Some(format!("HTTP {status} from {url}"));
                    sleep_backoff(attempt, retry_after.as_deref());
                    continue;
                }
                if status != 200 && status != 206 {
                    bail!("Unexpected HTTP {status} from {url}");
                }
                let body = match resp
                    .body_mut()
                    .with_config()
                    .limit(64 * 1024 * 1024)
                    .read_to_vec()
                {
                    Ok(bytes) => bytes,
                    Err(err) => {
                        last_err = Some(format!("Failed reading response body from {url}: {err}"));
                        sleep_backoff(attempt, None);
                        continue;
                    }
                };
                if let Some((start, end_incl)) = range {
                    let expected = (end_incl - start + 1) as usize;
                    if body.len() != expected {
                        last_err = Some(format!(
                            "Short byte-range read from {url}: expected {expected}, got {}",
                            body.len()
                        ));
                        sleep_backoff(attempt, None);
                        continue;
                    }
                }
                return Ok(Some(body));
            }
            Err(err) => {
                last_err = Some(format!("{err}"));
                sleep_backoff(attempt, None);
            }
        }
    }
    bail!(
        "HTTP request failed after retries for {url}: {}",
        last_err.unwrap_or_else(|| "unknown error".to_string())
    )
}

pub(crate) fn fetch_with_mirror_fallback(
    agent: &ureq::Agent,
    mirrors: &[String],
    rel_suffix: &str,
    range: Option<(u64, u64)>,
) -> Result<Vec<u8>> {
    let mut errors = Vec::new();
    for base in mirrors {
        let rel = rel_suffix.trim_start_matches('/');
        let url = format!("{}/{}", base.trim_end_matches('/'), rel);
        match fetch_bytes_with_retry(agent, &url, range) {
            Ok(Some(bytes)) => return Ok(bytes),
            Ok(None) => errors.push(format!("{url}: HTTP 404/403")),
            Err(err) => errors.push(format!("{url}: {err}")),
        }
    }
    bail!(
        "All mirrors failed for {rel_suffix}: {}",
        errors.join(" | ")
    )
}

/// Coalesce sorted `(offset, length)` requests separated by small gaps into fewer HTTP Range calls.
pub(crate) fn coalesce_byte_requests<K>(
    mut requests: Vec<ByteRequest<K>>,
) -> Vec<CoalescedChunk<K>> {
    requests.sort_by_key(|r| r.offset);
    let mut chunks: Vec<CoalescedChunk<K>> = Vec::new();
    for req in requests {
        if req.length == 0 {
            continue;
        }
        let req_end_incl = req.offset + req.length - 1;
        if let Some(last) = chunks.last_mut() {
            let gap = req.offset.saturating_sub(last.end_inclusive + 1);
            let new_end = last.end_inclusive.max(req_end_incl);
            let span = new_end - last.start + 1;
            if gap <= COALESCE_MAX_GAP_BYTES && span <= COALESCE_MAX_SPAN_BYTES {
                last.end_inclusive = new_end;
                last.items.push(req);
                continue;
            }
        }
        chunks.push(CoalescedChunk {
            start: req.offset,
            end_inclusive: req_end_incl,
            items: vec![req],
        });
    }
    chunks
}

#[inline]
pub(crate) fn wrap_dlon_180(diff: f64) -> f64 {
    let mut d = (diff + 180.0).rem_euclid(360.0) - 180.0;
    if d < -180.0 {
        d += 360.0;
    }
    d
}

/// Interpolate a global GRIB2 field bilinearly to `(target_lat, target_lon)`, handling antimeridian
/// wraparound and coastal missing-value bitmaps cleanly.
pub(crate) fn interpolate_grid_candidates(candidates: &[GridPointSample]) -> Option<f64> {
    let mut nw: Option<GridPointSample> = None;
    let mut ne: Option<GridPointSample> = None;
    let mut sw: Option<GridPointSample> = None;
    let mut se: Option<GridPointSample> = None;

    let pick_closer = |slot: &mut Option<GridPointSample>, p: GridPointSample| {
        let d2 = p.dlat * p.dlat + p.dlon * p.dlon;
        let replace = match slot {
            None => true,
            Some(prev) => d2 < (prev.dlat * prev.dlat + prev.dlon * prev.dlon),
        };
        if replace {
            *slot = Some(p);
        }
    };

    for &p in candidates {
        if !p.val.is_finite() {
            continue;
        }
        if p.dlat >= -1e-9 && p.dlon <= 1e-9 {
            pick_closer(&mut nw, p);
        }
        if p.dlat >= -1e-9 && p.dlon >= -1e-9 {
            pick_closer(&mut ne, p);
        }
        if p.dlat <= 1e-9 && p.dlon <= 1e-9 {
            pick_closer(&mut sw, p);
        }
        if p.dlat <= 1e-9 && p.dlon >= -1e-9 {
            pick_closer(&mut se, p);
        }
    }

    if let (Some(c_nw), Some(c_ne), Some(c_sw), Some(c_se)) = (nw, ne, sw, se) {
        let lat_top = 0.5 * (c_nw.dlat + c_ne.dlat);
        let lat_bot = 0.5 * (c_sw.dlat + c_se.dlat);
        let lon_left = 0.5 * (c_nw.dlon + c_sw.dlon);
        let lon_right = 0.5 * (c_ne.dlon + c_se.dlon);
        let ty = if (lat_top - lat_bot).abs() > 1e-9 {
            (-lat_bot / (lat_top - lat_bot)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tx = if (lon_right - lon_left).abs() > 1e-9 {
            (-lon_left / (lon_right - lon_left)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let bot = c_sw.val * (1.0 - tx) + c_se.val * tx;
        let top = c_nw.val * (1.0 - tx) + c_ne.val * tx;
        return Some(bot * (1.0 - ty) + top * ty);
    }

    // Coastal or boundary fallback: inverse-distance weighting over nearby finite corners
    let mut num = 0.0;
    let mut den = 0.0;
    for &p in candidates {
        if !p.val.is_finite() {
            continue;
        }
        let d2 = p.dlat * p.dlat + p.dlon * p.dlon;
        if d2 < 1e-12 {
            return Some(p.val);
        }
        let w = 1.0 / d2;
        num += w * p.val;
        den += w;
    }
    if den > 0.0 {
        Some(num / den)
    } else {
        None
    }
}

pub(crate) fn decode_grib2_points(
    slice: &[u8],
    targets: &[(f64, f64)],
) -> Result<Vec<Option<f64>>> {
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let grib2 = grib::from_reader(Cursor::new(slice)).context("Failed parsing GRIB2 slice")?;
    let mut iter = grib2.iter();
    let (_, submessage) = iter
        .next()
        .context("No GRIB2 submessage found in byte-range slice")?;
    let latlons = submessage
        .latlons()
        .context("Failed iterating GRIB2 grid coordinates")?;
    let decoder =
        Grib2SubmessageDecoder::from(submessage).context("Failed constructing GRIB2 decoder")?;
    let values = decoder
        .dispatch()
        .context("Failed unpacking GRIB2 message values")?;

    if targets.len() == 1 {
        let (target_lat, target_lon) = targets[0];
        let dlon_window = if target_lat.abs() > 89.5 { 360.0 } else { 0.75 };
        let mut candidates = Vec::with_capacity(32);
        for ((glat, glon), raw_val) in latlons.zip(values) {
            let dlat = glat - target_lat;
            if dlat.abs() > 0.55 {
                continue;
            }
            let dlon = wrap_dlon_180(glon - target_lon);
            if dlon.abs() > dlon_window {
                continue;
            }
            let val = raw_val as f64;
            if val.is_finite() {
                candidates.push(GridPointSample { dlat, dlon, val });
            }
        }
        return Ok(vec![interpolate_grid_candidates(&candidates)]);
    }

    let mut min_lat = f64::INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    for &(lat, _) in targets {
        min_lat = min_lat.min(lat);
        max_lat = max_lat.max(lat);
    }

    let mut regional_points: Vec<(f64, f64, f64)> = Vec::new();
    for ((glat, glon), raw_val) in latlons.zip(values) {
        if glat < min_lat - 0.65 || glat > max_lat + 0.65 {
            continue;
        }
        let val = raw_val as f64;
        if val.is_finite() {
            regional_points.push((glat, glon, val));
        }
    }

    let mut out = Vec::with_capacity(targets.len());
    let mut candidates = Vec::with_capacity(32);
    for &(target_lat, target_lon) in targets {
        candidates.clear();
        let dlon_window = if target_lat.abs() > 89.5 { 360.0 } else { 0.75 };
        for &(glat, glon, val) in &regional_points {
            let dlat = glat - target_lat;
            if dlat.abs() > 0.55 {
                continue;
            }
            let dlon = wrap_dlon_180(glon - target_lon);
            if dlon.abs() > dlon_window {
                continue;
            }
            candidates.push(GridPointSample { dlat, dlon, val });
        }
        out.push(interpolate_grid_candidates(&candidates));
    }
    Ok(out)
}

#[allow(dead_code)]
pub(crate) fn decode_grib2_point(
    slice: &[u8],
    target_lat: f64,
    target_lon: f64,
) -> Result<Option<f64>> {
    Ok(decode_grib2_points(slice, &[(target_lat, target_lon)])?
        .into_iter()
        .next()
        .flatten())
}

/// Theoretical solar elevation sine (`max(0, sin(alpha))`) at `(lat_deg, lon_deg)` for UTC epoch.
pub(crate) fn solar_elevation_weight(lat_deg: f64, lon_deg: f64, utc_epoch_s: i64) -> f64 {
    let days = utc_epoch_s.div_euclid(86_400);
    let (year, _month, _day) = civil_from_days(days);
    let jan1_days = days_from_civil(year, 1, 1);
    let doy = (days - jan1_days) as f64 + 1.0;
    let rem = utc_epoch_s.rem_euclid(86_400) as f64;
    let utc_hours = rem / 3600.0;

    let gamma = 2.0 * std::f64::consts::PI * (doy - 1.0 + (utc_hours - 12.0) / 24.0) / 365.0;
    let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin()
        - 0.006758 * (2.0 * gamma).cos()
        + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.001480 * (3.0 * gamma).sin();
    let eqt_min = 229.18
        * (0.000075 + 0.001868 * gamma.cos()
            - 0.032077 * gamma.sin()
            - 0.014615 * (2.0 * gamma).cos()
            - 0.040849 * (2.0 * gamma).sin());
    let solar_time_min = utc_hours * 60.0 + 4.0 * lon_deg + eqt_min;
    let hour_angle = ((solar_time_min / 4.0) - 180.0).to_radians();
    let lat_rad = lat_deg.to_radians();
    let sin_alpha = lat_rad.sin() * decl.sin() + lat_rad.cos() * decl.cos() * hour_angle.cos();
    sin_alpha.max(0.0)
}

/// Distribute `total_j_m2` shortwave energy over slots `(h_epochs[k] - 1h, h_epochs[k]]`
/// conserving exact interval energy (`sum(sw[k] * 3600) == total_j_m2`).
pub(crate) fn distribute_shortwave_j(
    total_j_m2: f64,
    hour_epochs: &[i64],
    lat_deg: f64,
    lon_deg: f64,
) -> Vec<f64> {
    let n = hour_epochs.len();
    if n == 0 || total_j_m2 <= 0.0 {
        return vec![0.0; n];
    }
    let weights: Vec<f64> = hour_epochs
        .iter()
        .map(|&t| solar_elevation_weight(lat_deg, lon_deg, t - 1800))
        .collect();
    let w_sum: f64 = weights.iter().sum();
    if w_sum > 1e-6 {
        weights
            .into_iter()
            .map(|w| (total_j_m2 / 3600.0) * (w / w_sum))
            .collect()
    } else {
        let uniform = total_j_m2 / ((n as f64) * 3600.0);
        vec![uniform; n]
    }
}

/// Interpolate instantaneous knots and merge hourly flux buckets into `HourlyData`.
pub(crate) fn build_hourly_series(
    start_epoch: i64,
    total_hours: usize,
    inst_knots: &BTreeMap<i64, InstSample>,
    acc_hourly: &HashMap<i64, (f64, f64, f64)>,
    soil_source: &InitialSoilState,
) -> Result<HourlyData> {
    if inst_knots.is_empty() {
        bail!("Decoded zero valid instantaneous GRIB2 grid steps");
    }
    let knot_times: Vec<i64> = inst_knots.keys().copied().collect();
    let knot_vals: Vec<InstSample> = inst_knots.values().copied().collect();

    let interp_inst = |t: i64| -> InstSample {
        match knot_times.binary_search(&t) {
            Ok(i) => knot_vals[i],
            Err(0) => knot_vals[0],
            Err(pos) if pos >= knot_times.len() => *knot_vals.last().unwrap(),
            Err(pos) => {
                let t0 = knot_times[pos - 1];
                let t1 = knot_times[pos];
                let a = ((t - t0) as f64) / ((t1 - t0).max(1) as f64);
                let v0 = knot_vals[pos - 1];
                let v1 = knot_vals[pos];
                InstSample {
                    t2m_c: v0.t2m_c + a * (v1.t2m_c - v0.t2m_c),
                    d2m_c: v0.d2m_c + a * (v1.d2m_c - v0.d2m_c),
                    sp_hpa: v0.sp_hpa + a * (v1.sp_hpa - v0.sp_hpa),
                    u10_ms: v0.u10_ms + a * (v1.u10_ms - v0.u10_ms),
                    v10_ms: v0.v10_ms + a * (v1.v10_ms - v0.v10_ms),
                    tcc_pct: v0.tcc_pct + a * (v1.tcc_pct - v0.tcc_pct),
                }
            }
        }
    };

    let mut hourly = HourlyData {
        elevation_m: soil_source.elev_m,
        ..Default::default()
    };

    for idx in 0..total_hours {
        let t = start_epoch + (idx as i64) * 3600;
        let inst = interp_inst(t);
        let wind = inst.u10_ms.hypot(inst.v10_ms);
        let wind_dir = if wind > 1e-3 {
            ((-inst.u10_ms).atan2(-inst.v10_ms).to_degrees()).rem_euclid(360.0)
        } else {
            0.0
        };
        let (pr, sw, lw) = acc_hourly
            .get(&t)
            .copied()
            .or_else(|| acc_hourly.get(&(t + 3600)).copied())
            .unwrap_or((0.0, 0.0, f64::NAN));

        hourly.time.push(epoch_to_iso_hour(t));
        hourly.temperature_2m.push(Some(inst.t2m_c));
        hourly.dew_point_2m.push(Some(inst.d2m_c));
        hourly.surface_pressure.push(Some(inst.sp_hpa));
        hourly.precipitation.push(Some(pr));
        hourly.wind_speed_10m.push(Some(wind));
        hourly.wind_direction_10m.push(Some(wind_dir));
        hourly.shortwave_radiation.push(Some(sw));
        hourly.cloud_cover.push(Some(inst.tcc_pct));
        hourly
            .longwave_radiation
            .push(if lw.is_finite() && lw > 0.0 {
                Some(lw)
            } else {
                None
            });
        hourly
            .snow_depth
            .push(if idx == 0 { soil_source.sd_m } else { None });
        hourly
            .soil_temperature_0_to_7cm
            .push(if idx == 0 { soil_source.sot1_c } else { None });
        hourly
            .soil_temperature_7_to_28cm
            .push(if idx == 0 { soil_source.sot2_c } else { None });
        hourly
            .soil_temperature_28_to_100cm
            .push(if idx == 0 { soil_source.sot3_c } else { None });
        hourly
            .soil_temperature_100_to_289cm
            .push(if idx == 0 { soil_source.sot4_c } else { None });
        hourly
            .soil_moisture_0_to_7cm
            .push(if idx == 0 { soil_source.vsw1 } else { None });
        hourly
            .soil_moisture_7_to_28cm
            .push(if idx == 0 { soil_source.vsw2 } else { None });
        hourly
            .soil_moisture_28_to_100cm
            .push(if idx == 0 { soil_source.vsw3 } else { None });
        hourly
            .soil_moisture_100_to_289cm
            .push(if idx == 0 { soil_source.vsw4 } else { None });
    }

    Ok(hourly)
}
