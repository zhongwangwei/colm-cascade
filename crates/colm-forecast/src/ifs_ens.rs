//! Pure-Rust Open-Meteo ECMWF IFS-ENS 51-member probabilistic ensemble client.
//!
//! Queries `https://ensemble-api.open-meteo.com/v1/ensemble?models=ecmwf_ifs025`,
//! aggregates control + 50 perturbed ensemble members (`_member01`..`_member50`) into
//! ensemble-mean CoLM meteorological forcing alongside pointwise P10/P50/P90 quantile
//! bands, hourly exceedance probabilities, and true member-by-member event total &
//! rolling 24-hour storm exceedance probabilities.

use anyhow::{bail, Context, Result};
use serde_json::{Map, Value};

use crate::client::{vector_mean_wind_dir_deg, EnsembleMemberForcing, HourlyData};
use crate::region::{RegionalEnsembleMemberGrid, RegionalGridSpec, RegionalHourlyGrid};

const ENSEMBLE_VARIABLES: &str = concat!(
    "temperature_2m,dew_point_2m,surface_pressure,precipitation,wind_speed_10m,wind_direction_10m,",
    "shortwave_radiation,cloud_cover,soil_temperature_0_to_7cm,",
    "soil_temperature_7_to_28cm,soil_temperature_28_to_100cm,soil_temperature_100_to_255cm,",
    "soil_moisture_0_to_7cm,soil_moisture_7_to_28cm,soil_moisture_28_to_100cm,soil_moisture_100_to_255cm,snow_depth"
);

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Compute linear-interpolated quantile `q` in `[0.0, 1.0]` on an already sorted slice.
fn linear_quantile(sorted: &[f64], q: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    if sorted.len() == 1 {
        return Some(sorted[0]);
    }
    let pos = q.clamp(0.0, 1.0) * ((sorted.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - (lo as f64);
    Some(sorted[lo] + frac * (sorted[hi] - sorted[lo]))
}

struct ParsedEnsLocation {
    elevation_m: Option<f64>,
    time: Vec<String>,
    temp_members: Vec<Vec<Option<f64>>>,
    dew_members: Vec<Vec<Option<f64>>>,
    psurf_members: Vec<Vec<Option<f64>>>,
    precip_members: Vec<Vec<Option<f64>>>,
    wind_members: Vec<Vec<Option<f64>>>,
    wind_dir_members: Vec<Vec<Option<f64>>>,
    sw_members: Vec<Vec<Option<f64>>>,
    cloud_members: Vec<Vec<Option<f64>>>,
    soil_t0_7: Vec<Vec<Option<f64>>>,
    soil_t7_28: Vec<Vec<Option<f64>>>,
    soil_t28_100: Vec<Vec<Option<f64>>>,
    soil_t100_289: Vec<Vec<Option<f64>>>,
    soil_m0_7: Vec<Vec<Option<f64>>>,
    soil_m7_28: Vec<Vec<Option<f64>>>,
    soil_m28_100: Vec<Vec<Option<f64>>>,
    soil_m100_289: Vec<Vec<Option<f64>>>,
    snow_depth: Vec<Vec<Option<f64>>>,
}

fn parse_opt_f64_array(val: &Value, len: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; len];
    if let Some(arr) = val.as_array() {
        for (i, item) in arr.iter().take(len).enumerate() {
            out[i] = item.as_f64().filter(|v| v.is_finite());
        }
    }
    out
}

/// Extract control series (`prefix`) and sorted perturbed member series (`{prefix}_memberNN`).
fn extract_member_arrays(
    hourly: &Map<String, Value>,
    prefix: &str,
    len: usize,
) -> Vec<Vec<Option<f64>>> {
    let mut out = Vec::new();
    if let Some(ctrl) = hourly.get(prefix) {
        out.push(parse_opt_f64_array(ctrl, len));
    }
    let member_prefix = format!("{prefix}_member");
    let mut member_keys: Vec<&String> = hourly
        .keys()
        .filter(|k| k.starts_with(&member_prefix))
        .collect();
    member_keys.sort();
    for key in member_keys {
        if let Some(val) = hourly.get(key) {
            out.push(parse_opt_f64_array(val, len));
        }
    }
    out
}

fn parse_location_object(obj: &Value) -> Result<ParsedEnsLocation> {
    if obj.get("error").and_then(Value::as_bool).unwrap_or(false) {
        let reason = obj
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("Unknown ensemble API error");
        bail!("Open-Meteo ECMWF IFS-ENS API error: {reason}");
    }

    let elevation_m = obj
        .get("elevation")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite());

    let hourly = obj
        .get("hourly")
        .and_then(Value::as_object)
        .context("Missing 'hourly' object in Open-Meteo ECMWF IFS-ENS response")?;

    let time: Vec<String> = hourly
        .get("time")
        .and_then(Value::as_array)
        .context("Missing 'hourly.time' array in ECMWF IFS-ENS response")?
        .iter()
        .map(|v| v.as_str().unwrap_or_default().to_string())
        .collect();

    if time.is_empty() {
        bail!("ECMWF IFS-ENS returned empty hourly.time array");
    }

    let len = time.len();
    let temp_members = extract_member_arrays(hourly, "temperature_2m", len);
    let precip_members = extract_member_arrays(hourly, "precipitation", len);
    if temp_members.is_empty() || precip_members.is_empty() {
        bail!("ECMWF IFS-ENS response missing temperature_2m or precipitation members");
    }

    Ok(ParsedEnsLocation {
        elevation_m,
        time,
        temp_members,
        dew_members: extract_member_arrays(hourly, "dew_point_2m", len),
        psurf_members: extract_member_arrays(hourly, "surface_pressure", len),
        precip_members,
        wind_members: extract_member_arrays(hourly, "wind_speed_10m", len),
        wind_dir_members: extract_member_arrays(hourly, "wind_direction_10m", len),
        sw_members: extract_member_arrays(hourly, "shortwave_radiation", len),
        cloud_members: extract_member_arrays(hourly, "cloud_cover", len),
        soil_t0_7: extract_member_arrays(hourly, "soil_temperature_0_to_7cm", len),
        soil_t7_28: extract_member_arrays(hourly, "soil_temperature_7_to_28cm", len),
        soil_t28_100: extract_member_arrays(hourly, "soil_temperature_28_to_100cm", len),
        soil_t100_289: extract_member_arrays(hourly, "soil_temperature_100_to_255cm", len),
        soil_m0_7: extract_member_arrays(hourly, "soil_moisture_0_to_7cm", len),
        soil_m7_28: extract_member_arrays(hourly, "soil_moisture_7_to_28cm", len),
        soil_m28_100: extract_member_arrays(hourly, "soil_moisture_28_to_100cm", len),
        soil_m100_289: extract_member_arrays(hourly, "soil_moisture_100_to_255cm", len),
        snow_depth: extract_member_arrays(hourly, "snow_depth", len),
    })
}

fn has_valid_member_at(members: &[Vec<Option<f64>>], t: usize) -> bool {
    members
        .iter()
        .any(|m| m.get(t).copied().flatten().is_some())
}

/// Find inclusive start and exclusive end indices with valid non-null core forcing.
fn find_valid_bounds(loc: &ParsedEnsLocation) -> Result<(usize, usize)> {
    let n = loc.time.len();
    let is_valid = |t: usize| {
        has_valid_member_at(&loc.temp_members, t) && has_valid_member_at(&loc.precip_members, t)
    };
    let start = (0..n)
        .find(|&t| is_valid(t))
        .context("ECMWF IFS-ENS returned all-null leading timesteps")?;
    let end_incl = (start..n)
        .rfind(|&t| is_valid(t))
        .context("ECMWF IFS-ENS returned no valid non-null timesteps")?;
    Ok((start, end_incl + 1))
}

fn member_mean_at(members: &[Vec<Option<f64>>], t: usize) -> Option<f64> {
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for m in members {
        if let Some(v) = m.get(t).copied().flatten() {
            sum += v;
            cnt += 1;
        }
    }
    if cnt > 0 {
        Some(sum / (cnt as f64))
    } else {
        None
    }
}

fn member_or_mean_at(members: &[Vec<Option<f64>>], m_idx: Option<usize>, t: usize) -> Option<f64> {
    if let Some(mi) = m_idx {
        if let Some(v) = members.get(mi).and_then(|m| m.get(t).copied().flatten()) {
            return Some(v);
        }
    }
    member_mean_at(members, t)
}

fn member_forecast_precip_total(
    loc: &ParsedEnsLocation,
    m_idx: usize,
    trim_start: usize,
    trim_end: usize,
    t0_idx: usize,
) -> f64 {
    let abs_start = (trim_start + t0_idx).min(trim_end);
    loc.precip_members
        .get(m_idx)
        .map(|series| {
            series[abs_start..trim_end]
                .iter()
                .filter_map(|&v| v.filter(|x| x.is_finite()).map(|x| x.max(0.0)))
                .sum()
        })
        .unwrap_or(0.0)
}

fn pick_quantile_member_specs(
    ranked: &[usize],
    target_count: usize,
) -> Vec<(&'static str, f64, usize)> {
    let m = ranked.len();
    if m == 0 {
        return Vec::new();
    }
    if m == 1 {
        return vec![("ifs_ens_p50", 1.0, ranked[0])];
    }
    if m == 2 {
        return vec![
            ("ifs_ens_p10", 0.5, ranked[0]),
            ("ifs_ens_p90", 0.5, ranked[1]),
        ];
    }
    let pick_unique = |specs: &[(&'static str, f64, f64)]| -> Vec<(&'static str, f64, usize)> {
        let mut used = vec![false; m];
        let mut out = Vec::with_capacity(specs.len());
        for &(id, weight, q) in specs {
            let desired = ((m - 1) as f64 * q).round() as usize;
            let mut chosen = desired.min(m - 1);
            if used[chosen] {
                // Find closest unused rank index
                let mut best = None;
                let mut best_dist = usize::MAX;
                for (pos, &u) in used.iter().enumerate() {
                    if !u {
                        let d = pos.abs_diff(desired);
                        if d < best_dist {
                            best_dist = d;
                            best = Some(pos);
                        }
                    }
                }
                if let Some(alt) = best {
                    chosen = alt;
                }
            }
            used[chosen] = true;
            out.push((id, weight, ranked[chosen]));
        }
        out
    };
    if target_count >= 5 && m >= 5 {
        return pick_unique(&[
            ("ifs_ens_p10", 0.15, 0.10),
            ("ifs_ens_p25", 0.20, 0.25),
            ("ifs_ens_p50", 0.30, 0.50),
            ("ifs_ens_p75", 0.20, 0.75),
            ("ifs_ens_p90", 0.15, 0.90),
        ]);
    }
    pick_unique(&[
        ("ifs_ens_p10", 0.25, 0.10),
        ("ifs_ens_p50", 0.50, 0.50),
        ("ifs_ens_p90", 0.25, 0.90),
    ])
}

fn extract_coherent_series(
    loc: &ParsedEnsLocation,
    trim_start: usize,
    trim_end: usize,
    t0_idx: usize,
    stats: Option<MemberProbStats>,
    member_idx: Option<usize>,
) -> HourlyData {
    let mut out = if let Some(stats) = stats {
        HourlyData {
            time: loc.time[trim_start..trim_end].to_vec(),
            elevation_m: loc.elevation_m,
            ensemble_member_count: Some(stats.ensemble_member_count),
            t0_index_hint: Some(t0_idx),
            precip_p10: stats.precip_p10,
            precip_p50: stats.precip_p50,
            precip_p90: stats.precip_p90,
            temp_p10: stats.temp_p10,
            temp_p90: stats.temp_p90,
            precip_prob_ge3_pct: stats.precip_prob_ge3_pct,
            precip_prob_ge10_pct: stats.precip_prob_ge10_pct,
            total_precip_quantiles_mm: stats.total_precip_quantiles_mm,
            prob_24h_ge25_pct: stats.prob_24h_ge25_pct,
            prob_24h_ge50_pct: stats.prob_24h_ge50_pct,
            ..Default::default()
        }
    } else {
        HourlyData {
            time: loc.time[trim_start..trim_end].to_vec(),
            elevation_m: loc.elevation_m,
            t0_index_hint: Some(t0_idx),
            ..Default::default()
        }
    };

    for t in trim_start..trim_end {
        out.temperature_2m
            .push(member_or_mean_at(&loc.temp_members, member_idx, t));
        out.dew_point_2m
            .push(member_or_mean_at(&loc.dew_members, member_idx, t));
        out.surface_pressure
            .push(member_or_mean_at(&loc.psurf_members, member_idx, t));
        out.precipitation
            .push(member_or_mean_at(&loc.precip_members, member_idx, t).map(|v| v.max(0.0)));
        out.wind_speed_10m
            .push(member_or_mean_at(&loc.wind_members, member_idx, t).map(|v| v.max(0.0)));
        let wind_dir = if let Some(mi) = member_idx {
            loc.wind_dir_members
                .get(mi)
                .and_then(|m| m.get(t).copied().flatten())
                .map(|d| d.rem_euclid(360.0))
                .or_else(|| mean_wind_dir_at(loc, t))
        } else {
            mean_wind_dir_at(loc, t)
        };
        out.wind_direction_10m.push(wind_dir);
        out.shortwave_radiation
            .push(member_or_mean_at(&loc.sw_members, member_idx, t).map(|v| v.max(0.0)));
        out.cloud_cover.push(
            member_or_mean_at(&loc.cloud_members, member_idx, t).map(|v| v.clamp(0.0, 100.0)),
        );
        out.soil_temperature_0_to_7cm
            .push(member_or_mean_at(&loc.soil_t0_7, member_idx, t));
        out.soil_temperature_7_to_28cm
            .push(member_or_mean_at(&loc.soil_t7_28, member_idx, t));
        out.soil_temperature_28_to_100cm
            .push(member_or_mean_at(&loc.soil_t28_100, member_idx, t));
        out.soil_temperature_100_to_289cm.push(member_or_mean_at(
            &loc.soil_t100_289,
            member_idx,
            t,
        ));
        out.soil_moisture_0_to_7cm
            .push(member_or_mean_at(&loc.soil_m0_7, member_idx, t));
        out.soil_moisture_7_to_28cm
            .push(member_or_mean_at(&loc.soil_m7_28, member_idx, t));
        out.soil_moisture_28_to_100cm
            .push(member_or_mean_at(&loc.soil_m28_100, member_idx, t));
        out.soil_moisture_100_to_289cm
            .push(member_or_mean_at(&loc.soil_m100_289, member_idx, t));
        out.snow_depth
            .push(member_or_mean_at(&loc.snow_depth, member_idx, t).map(|v| v.max(0.0)));
    }

    out
}

fn mean_wind_dir_at(loc: &ParsedEnsLocation, t: usize) -> Option<f64> {
    let dir_samples: Vec<(f64, f64, f64)> = loc
        .wind_dir_members
        .iter()
        .enumerate()
        .filter_map(|(mi, m)| {
            let dir = m.get(t).copied().flatten()?;
            let spd = loc
                .wind_members
                .get(mi)
                .and_then(|wm| wm.get(t).copied().flatten())
                .unwrap_or(2.0);
            Some((spd, dir, 1.0))
        })
        .collect();
    vector_mean_wind_dir_deg(&dir_samples)
}

/// Aggregated pointwise quantiles, exceedance probabilities, and event totals across ensemble members.
pub(crate) struct MemberProbStats {
    pub ensemble_member_count: u32,
    pub precip_p10: Vec<Option<f64>>,
    pub precip_p50: Vec<Option<f64>>,
    pub precip_p90: Vec<Option<f64>>,
    pub temp_p10: Vec<Option<f64>>,
    pub temp_p90: Vec<Option<f64>>,
    pub precip_prob_ge3_pct: Vec<Option<f64>>,
    pub precip_prob_ge10_pct: Vec<Option<f64>>,
    pub total_precip_quantiles_mm: Option<(f64, f64, f64)>,
    pub prob_24h_ge25_pct: Option<f64>,
    pub prob_24h_ge50_pct: Option<f64>,
}

/// Compute pointwise P10/P50/P90 quantiles, hourly exceedance probabilities, and member-wise
/// event total & rolling 24h peak storm exceedances over `t0_idx..n`.
pub(crate) fn compute_member_probabilistic_stats(
    precip_members: &[&[Option<f64>]],
    temp_members: &[&[Option<f64>]],
    n: usize,
    t0_idx: usize,
) -> MemberProbStats {
    let member_count = precip_members.len().max(temp_members.len()).max(1) as u32;
    let mut precip_p10 = Vec::with_capacity(n);
    let mut precip_p50 = Vec::with_capacity(n);
    let mut precip_p90 = Vec::with_capacity(n);
    let mut temp_p10 = Vec::with_capacity(n);
    let mut temp_p90 = Vec::with_capacity(n);
    let mut precip_prob_ge3_pct = Vec::with_capacity(n);
    let mut precip_prob_ge10_pct = Vec::with_capacity(n);

    for t in 0..n {
        let mut p_vals: Vec<f64> = precip_members
            .iter()
            .filter_map(|m| m.get(t).copied().flatten().map(|v| v.max(0.0)))
            .collect();
        if p_vals.is_empty() {
            precip_p10.push(None);
            precip_p50.push(None);
            precip_p90.push(None);
            precip_prob_ge3_pct.push(None);
            precip_prob_ge10_pct.push(None);
        } else {
            p_vals.sort_by(f64::total_cmp);
            let denom = p_vals.len() as f64;
            let ge3 = p_vals.iter().filter(|&&v| v >= 3.0).count() as f64;
            let ge10 = p_vals.iter().filter(|&&v| v >= 10.0).count() as f64;
            precip_p10.push(linear_quantile(&p_vals, 0.10).map(round2));
            precip_p50.push(linear_quantile(&p_vals, 0.50).map(round2));
            precip_p90.push(linear_quantile(&p_vals, 0.90).map(round2));
            precip_prob_ge3_pct.push(Some(round1((ge3 / denom) * 100.0)));
            precip_prob_ge10_pct.push(Some(round1((ge10 / denom) * 100.0)));
        }

        let mut t_vals: Vec<f64> = temp_members
            .iter()
            .filter_map(|m| m.get(t).copied().flatten())
            .collect();
        if t_vals.is_empty() {
            temp_p10.push(None);
            temp_p90.push(None);
        } else {
            t_vals.sort_by(f64::total_cmp);
            temp_p10.push(linear_quantile(&t_vals, 0.10).map(round2));
            temp_p90.push(linear_quantile(&t_vals, 0.90).map(round2));
        }
    }

    let mut total_precip_quantiles_mm = None;
    let mut prob_24h_ge25_pct = None;
    let mut prob_24h_ge50_pct = None;

    if n > 0 && !precip_members.is_empty() {
        let t0_clamped = t0_idx.min(n - 1);
        let mut member_totals = Vec::with_capacity(precip_members.len());
        let mut member_max24 = Vec::with_capacity(precip_members.len());

        for m in precip_members {
            let mut fcst_sum = 0.0_f64;
            let mut peak_24h = 0.0_f64;
            for t in t0_clamped..n {
                let v = m.get(t).copied().flatten().unwrap_or(0.0).max(0.0);
                fcst_sum += v;
                let win_start = t.saturating_sub(23);
                let sum24: f64 = (win_start..=t)
                    .map(|k| m.get(k).copied().flatten().unwrap_or(0.0).max(0.0))
                    .sum();
                if sum24 > peak_24h {
                    peak_24h = sum24;
                }
            }
            member_totals.push(fcst_sum);
            member_max24.push(peak_24h);
        }

        member_totals.sort_by(f64::total_cmp);
        let q10 = linear_quantile(&member_totals, 0.10).unwrap_or(0.0);
        let q50 = linear_quantile(&member_totals, 0.50).unwrap_or(0.0);
        let q90 = linear_quantile(&member_totals, 0.90).unwrap_or(0.0);
        total_precip_quantiles_mm = Some((round1(q10), round1(q50), round1(q90)));

        let denom = member_max24.len() as f64;
        let cnt25 = member_max24.iter().filter(|&&v| v >= 25.0).count() as f64;
        let cnt50 = member_max24.iter().filter(|&&v| v >= 50.0).count() as f64;
        prob_24h_ge25_pct = Some(round1((cnt25 / denom) * 100.0));
        prob_24h_ge50_pct = Some(round1((cnt50 / denom) * 100.0));
    }

    MemberProbStats {
        ensemble_member_count: member_count,
        precip_p10,
        precip_p50,
        precip_p90,
        temp_p10,
        temp_p90,
        precip_prob_ge3_pct,
        precip_prob_ge10_pct,
        total_precip_quantiles_mm,
        prob_24h_ge25_pct,
        prob_24h_ge50_pct,
    }
}

fn finalize_location(
    loc: &ParsedEnsLocation,
    trim_start: usize,
    trim_end: usize,
    past_days: u32,
) -> Result<HourlyData> {
    if trim_start >= trim_end || trim_end > loc.time.len() {
        bail!(
            "Invalid ensemble trim window [{trim_start}..{trim_end}) for len {}",
            loc.time.len()
        );
    }

    let n = trim_end - trim_start;
    let t0_idx = ((past_days as usize) * 24)
        .saturating_sub(trim_start)
        .min(n.saturating_sub(1));

    let precip_slices: Vec<&[Option<f64>]> = loc
        .precip_members
        .iter()
        .map(|m| &m[trim_start..trim_end])
        .collect();
    let temp_slices: Vec<&[Option<f64>]> = loc
        .temp_members
        .iter()
        .map(|m| &m[trim_start..trim_end])
        .collect();
    let stats = compute_member_probabilistic_stats(&precip_slices, &temp_slices, n, t0_idx);

    let mut out = extract_coherent_series(loc, trim_start, trim_end, t0_idx, Some(stats), None);
    let n_members = loc.precip_members.len();
    if n_members >= 2 {
        let mut ranked_totals: Vec<(usize, f64)> = (0..n_members)
            .map(|mi| {
                (
                    mi,
                    member_forecast_precip_total(loc, mi, trim_start, trim_end, t0_idx),
                )
            })
            .collect();
        ranked_totals.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let ranked_indices: Vec<usize> = ranked_totals.into_iter().map(|(mi, _)| mi).collect();
        for (member_id, weight, mi) in pick_quantile_member_specs(&ranked_indices, 5) {
            out.ensemble_members.push(EnsembleMemberForcing {
                member_id: member_id.to_string(),
                weight,
                hourly: extract_coherent_series(loc, trim_start, trim_end, t0_idx, None, Some(mi)),
            });
        }
    }

    Ok(out)
}

fn parse_raw_locations(resp_str: &str, expected_count: usize) -> Result<Vec<ParsedEnsLocation>> {
    let parsed: Value = serde_json::from_str(resp_str)
        .context("Failed to parse Open-Meteo ECMWF IFS-ENS JSON payload")?;

    match parsed {
        Value::Array(items) => {
            if items.len() != expected_count {
                bail!(
                    "Open-Meteo ECMWF IFS-ENS batch returned {} locations, expected {expected_count}",
                    items.len()
                );
            }
            items.iter().map(parse_location_object).collect()
        }
        Value::Object(_) => {
            if expected_count != 1 {
                bail!(
                    "Open-Meteo ECMWF IFS-ENS returned a single object for {expected_count} locations"
                );
            }
            Ok(vec![parse_location_object(&parsed)?])
        }
        _ => bail!("Unexpected JSON root type from Open-Meteo ECMWF IFS-ENS"),
    }
}

/// Parse a single-point Open-Meteo ECMWF IFS-ENS response into `HourlyData`
/// with trimmed valid timestamps and 51-member probabilistic diagnostics.
pub fn parse_ifs_ens_response(resp_str: &str, past_days: u32) -> Result<HourlyData> {
    let mut locs = parse_raw_locations(resp_str, 1)?;
    let loc = locs.pop().context("Empty IFS-ENS location list")?;
    let (start, end) = find_valid_bounds(&loc)?;
    finalize_location(&loc, start, end, past_days)
}

/// Parse a multi-coordinate Open-Meteo ECMWF IFS-ENS batch response into aligned `HourlyData` cells.
pub fn parse_ifs_ens_batch_response(
    resp_str: &str,
    expected_count: usize,
    past_days: u32,
) -> Result<Vec<HourlyData>> {
    let locs = parse_raw_locations(resp_str, expected_count)?;
    finalize_aligned_locations(&locs, past_days)
}

fn common_valid_bounds(locs: &[ParsedEnsLocation]) -> Result<(usize, usize)> {
    if locs.is_empty() {
        bail!("No ensemble locations to finalize");
    }
    let mut start = 0usize;
    let mut end = locs[0].time.len();
    for loc in locs {
        let (s, e) = find_valid_bounds(loc)?;
        start = start.max(s);
        end = end.min(e).min(loc.time.len());
    }
    if start >= end {
        bail!("No overlapping valid ensemble timesteps across regional cells");
    }
    Ok((start, end))
}

fn finalize_aligned_locations(
    locs: &[ParsedEnsLocation],
    past_days: u32,
) -> Result<Vec<HourlyData>> {
    let (start, end) = common_valid_bounds(locs)?;
    locs.iter()
        .map(|loc| finalize_location(loc, start, end, past_days))
        .collect()
}

fn build_ifs_ens_grid_from_raw(
    spec: &RegionalGridSpec,
    all_raw: &[ParsedEnsLocation],
    past_days: u32,
) -> Result<RegionalHourlyGrid> {
    let active = spec.active_cells();
    if all_raw.len() != active.len() {
        bail!(
            "IFS-ENS regional response count ({}) does not match active cells ({})",
            all_raw.len(),
            active.len()
        );
    }
    let (start, end) = common_valid_bounds(all_raw)?;
    let aligned: Vec<HourlyData> = all_raw
        .iter()
        .map(|loc| finalize_location(loc, start, end, past_days))
        .collect::<Result<Vec<_>>>()?;
    let mut grid = RegionalHourlyGrid::from_active_series(spec.clone(), aligned)?;

    let n = end - start;
    let t0_idx = ((past_days as usize) * 24)
        .saturating_sub(start)
        .min(n.saturating_sub(1));
    let n_members = all_raw
        .iter()
        .map(|loc| loc.precip_members.len())
        .min()
        .unwrap_or(0);
    if n_members >= 2 {
        let mut ranked_totals: Vec<(usize, f64)> = (0..n_members)
            .map(|mi| {
                let mut w_sum = 0.0;
                let mut p_sum = 0.0;
                for (loc, &(_, _, lat, _)) in all_raw.iter().zip(active.iter()) {
                    let w = lat.to_radians().cos().abs().max(0.1);
                    w_sum += w;
                    p_sum += w * member_forecast_precip_total(loc, mi, start, end, t0_idx);
                }
                (mi, if w_sum > 0.0 { p_sum / w_sum } else { 0.0 })
            })
            .collect();
        ranked_totals.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let ranked_indices: Vec<usize> = ranked_totals.into_iter().map(|(mi, _)| mi).collect();
        let ny = spec.ny();
        let nx = spec.nx();
        for (member_id, weight, selected_mi) in pick_quantile_member_specs(&ranked_indices, 3) {
            let mut cell_data = vec![None; ny * nx];
            for (loc, &(iy, ix, _, _)) in all_raw.iter().zip(active.iter()) {
                let series =
                    extract_coherent_series(loc, start, end, t0_idx, None, Some(selected_mi));
                cell_data[iy * nx + ix] = Some(series);
            }
            grid.ensemble_members.push(RegionalEnsembleMemberGrid {
                member_id: member_id.to_string(),
                weight,
                cell_data,
            });
        }
    }

    Ok(grid)
}

fn build_ensemble_url(
    lats_csv: &str,
    lons_csv: &str,
    past_days: u32,
    forecast_days: u32,
) -> String {
    format!(
        "https://ensemble-api.open-meteo.com/v1/ensemble?latitude={lats_csv}&longitude={lons_csv}&models=ecmwf_ifs025&past_days={past_days}&forecast_days={forecast_days}&wind_speed_unit=ms&timezone=GMT&hourly={ENSEMBLE_VARIABLES}"
    )
}

fn build_ens_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(8)))
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .into()
}

/// Fetch single-point 51-member ECMWF IFS-ENS forecast via Open-Meteo Ensemble API (key-free).
pub fn fetch_ecmwf_ifs_ens(
    lat: f64,
    lon: f64,
    past_days: u32,
    forecast_days: u32,
) -> Result<HourlyData> {
    let url = build_ensemble_url(
        &format!("{lat:.4}"),
        &format!("{lon:.4}"),
        past_days,
        forecast_days,
    );
    let agent = build_ens_agent();
    let resp_str = agent
        .get(&url)
        .call()
        .context("Failed to connect to Open-Meteo ECMWF IFS-ENS API")?
        .body_mut()
        .read_to_string()
        .context("Failed to read response body from Open-Meteo ECMWF IFS-ENS API")?;

    parse_ifs_ens_response(&resp_str, past_days)
}

/// Fetch regional/watershed 51-member ECMWF IFS-ENS grid across every active cell in `spec`.
pub fn fetch_ecmwf_ifs_ens_grid(
    spec: &RegionalGridSpec,
    past_days: u32,
    forecast_days: u32,
) -> Result<RegionalHourlyGrid> {
    let active = spec.active_cells();
    let mut all_raw = Vec::with_capacity(active.len());
    // Each ensemble location returns ~700 arrays, so batch conservatively to keep payload bounded.
    const BATCH_LIMIT: usize = 4;
    let agent = build_ens_agent();

    for chunk in active.chunks(BATCH_LIMIT) {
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
        let url = build_ensemble_url(&lats_csv, &lons_csv, past_days, forecast_days);
        let resp_str = agent
            .get(&url)
            .call()
            .context("Failed to connect to Open-Meteo ECMWF IFS-ENS batch API")?
            .body_mut()
            .read_to_string()
            .context("Failed reading Open-Meteo ECMWF IFS-ENS batch response")?;
        all_raw.extend(parse_raw_locations(&resp_str, chunk.len())?);
    }

    build_ifs_ens_grid_from_raw(spec, &all_raw, past_days)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_members_trims_leading_nulls_and_computes_true_member_quantiles() {
        // 1 leading null hour, 1 past hour (t0 untrimmed=2 -> trimmed t0=1), 2 forecast hours.
        // Control + 4 perturbed = 5 members.
        // Forecast totals:
        //   control: 0 + 0 = 0
        //   m01: 2 + 2 = 4
        //   m02: 5 + 5 = 10
        //   m03: 10 + 20 = 30 (>=25 mm/24h)
        //   m04: 30 + 25 = 55 (>=25 & >=50 mm/24h)
        let json = r#"{
            "elevation": 2555.0,
            "hourly": {
                "time": ["2026-11-12T00:00", "2026-11-12T01:00", "2026-11-12T02:00", "2026-11-12T03:00"],
                "temperature_2m": [null, 4.0, 6.0, 8.0],
                "temperature_2m_member01": [null, 5.0, 7.0, 9.0],
                "temperature_2m_member02": [null, 6.0, 8.0, 10.0],
                "temperature_2m_member03": [null, 7.0, 9.0, 11.0],
                "temperature_2m_member04": [null, 8.0, 10.0, 12.0],
                "dew_point_2m": [null, 1.0, 2.0, 3.0],
                "surface_pressure": [null, 750.0, 751.0, 752.0],
                "precipitation": [null, 0.0, 0.0, 0.0],
                "precipitation_member01": [null, 0.0, 2.0, 2.0],
                "precipitation_member02": [null, 0.0, 5.0, 5.0],
                "precipitation_member03": [null, 0.0, 10.0, 20.0],
                "precipitation_member04": [null, 0.0, 30.0, 25.0],
                "wind_speed_10m": [null, 2.0, 3.0, 4.0],
                "shortwave_radiation": [null, 100.0, 200.0, 300.0],
                "cloud_cover": [null, 40.0, 60.0, 80.0],
                "soil_temperature_0_to_7cm": [null, 3.0, 4.0, 5.0],
                "soil_moisture_0_to_7cm": [null, 0.25, 0.26, 0.27],
                "snow_depth": [null, 0.02, 0.02, 0.01]
            }
        }"#;

        // With past_days=0 -> untrimmed t0=0, trimmed start=1 => t0_index_hint = 0 (first valid step),
        // or test t0 shifting by simulating 25 steps where leading 1 is null; let's test direct behavior:
        let hourly = parse_ifs_ens_response(json, 0).expect("valid ensemble json");
        assert_eq!(hourly.elevation_m, Some(2555.0));
        assert_eq!(hourly.ensemble_member_count, Some(5));
        assert_eq!(hourly.time.len(), 3, "leading null hour trimmed");
        assert_eq!(hourly.time[0], "2026-11-12T01:00");
        assert_eq!(hourly.t0_index_hint, Some(0));

        // Mean temp at step 1 (trimmed): mean([6,7,8,9,10]) = 8.0
        assert!((hourly.temperature_2m[1].unwrap() - 8.0).abs() < 1e-6);
        // Quantile ordering at step 1 (sorted precip: [0, 2, 5, 10, 30])
        assert!(hourly.precip_p10[1].unwrap() <= hourly.precip_p50[1].unwrap());
        assert!(hourly.precip_p50[1].unwrap() <= hourly.precip_p90[1].unwrap());
        assert!((hourly.precip_p50[1].unwrap() - 5.0).abs() < 1e-6);
        // 3 of 5 members >= 3 mm/h at trimmed step 1 -> 60.0%
        assert!((hourly.precip_prob_ge3_pct[1].unwrap() - 60.0).abs() < 1e-6);
        // 2 of 5 members >= 10 mm/h at trimmed step 1 -> 40.0%
        assert!((hourly.precip_prob_ge10_pct[1].unwrap() - 40.0).abs() < 1e-6);

        // True member totals sorted: [0, 4, 10, 30, 55] -> P50=10.0, P10=1.6, P90=45.0
        let (tot_p10, tot_p50, tot_p90) = hourly.total_precip_quantiles_mm.unwrap();
        assert!(tot_p10 < tot_p50 && tot_p50 < tot_p90);
        assert!((tot_p50 - 10.0).abs() < 1e-6);
        assert!((tot_p90 - 45.0).abs() < 1e-6);

        // 2 of 5 members >= 25 mm/24h -> 40.0%, 1 of 5 >= 50 mm/24h -> 20.0%
        assert!((hourly.prob_24h_ge25_pct.unwrap() - 40.0).abs() < 1e-6);
        assert!((hourly.prob_24h_ge50_pct.unwrap() - 20.0).abs() < 1e-6);

        // Coherent quantile trajectories should track all 5 sorted members (0, 4, 10, 30, 55 mm)
        assert_eq!(hourly.ensemble_members.len(), 5);
        assert_eq!(hourly.ensemble_members[0].member_id, "ifs_ens_p10");
        assert_eq!(hourly.ensemble_members[1].member_id, "ifs_ens_p25");
        assert_eq!(hourly.ensemble_members[2].member_id, "ifs_ens_p50");
        assert_eq!(hourly.ensemble_members[3].member_id, "ifs_ens_p75");
        assert_eq!(hourly.ensemble_members[4].member_id, "ifs_ens_p90");
        let w_sum: f64 = hourly.ensemble_members.iter().map(|m| m.weight).sum();
        assert!((w_sum - 1.0).abs() < 1e-6);
        assert!((hourly.ensemble_members[0].hourly.temperature_2m[1].unwrap() - 6.0).abs() < 1e-6);
        assert!((hourly.ensemble_members[0].hourly.precipitation[1].unwrap() - 0.0).abs() < 1e-6);
        assert!((hourly.ensemble_members[1].hourly.precipitation[1].unwrap() - 2.0).abs() < 1e-6);
        assert!((hourly.ensemble_members[2].hourly.temperature_2m[1].unwrap() - 8.0).abs() < 1e-6);
        assert!((hourly.ensemble_members[2].hourly.precipitation[1].unwrap() - 5.0).abs() < 1e-6);
        assert!((hourly.ensemble_members[3].hourly.precipitation[1].unwrap() - 10.0).abs() < 1e-6);
        assert!((hourly.ensemble_members[4].hourly.temperature_2m[1].unwrap() - 10.0).abs() < 1e-6);
        assert!((hourly.ensemble_members[4].hourly.precipitation[1].unwrap() - 30.0).abs() < 1e-6);
    }

    #[test]
    fn regional_ifs_ens_selects_spatially_coherent_domain_members() {
        let spec = RegionalGridSpec {
            mode: crate::region::SpatialDomainKind::Bbox,
            bbox: crate::region::BoundingBox {
                south: 30.0,
                west: 103.0,
                north: 30.25,
                east: 103.0,
            },
            step_deg: 0.25,
            lats: vec![30.0, 30.25],
            lons: vec![103.0],
            active_mask: vec![true, true],
            polygon: Vec::new(),
        };
        let batch_json = r#"[
            {
                "elevation": 500.0,
                "hourly": {
                    "time": ["2026-11-12T00:00", "2026-11-12T01:00"],
                    "temperature_2m": [15.0, 14.0],
                    "temperature_2m_member01": [12.0, 11.0],
                    "temperature_2m_member02": [9.0, 8.0],
                    "precipitation": [1.0, 1.0],
                    "precipitation_member01": [5.0, 5.0],
                    "precipitation_member02": [20.0, 20.0]
                }
            },
            {
                "elevation": 800.0,
                "hourly": {
                    "time": ["2026-11-12T00:00", "2026-11-12T01:00"],
                    "temperature_2m": [13.0, 12.0],
                    "temperature_2m_member01": [10.0, 9.0],
                    "temperature_2m_member02": [7.0, 6.0],
                    "precipitation": [2.0, 2.0],
                    "precipitation_member01": [6.0, 6.0],
                    "precipitation_member02": [22.0, 22.0]
                }
            }
        ]"#;
        let raw = parse_raw_locations(batch_json, 2).unwrap();
        let grid = build_ifs_ens_grid_from_raw(&spec, &raw, 0).unwrap();
        assert_eq!(grid.ensemble_members.len(), 3);
        let p90 = &grid.ensemble_members[2];
        assert_eq!(p90.member_id, "ifs_ens_p90");
        // Both cells in ifs_ens_p90 come consistently from member02
        let c0 = p90.cell_data[0].as_ref().unwrap();
        let c1 = p90.cell_data[1].as_ref().unwrap();
        assert!((c0.precipitation[1].unwrap() - 20.0).abs() < 1e-6);
        assert!((c0.temperature_2m[1].unwrap() - 8.0).abs() < 1e-6);
        assert!((c1.precipitation[1].unwrap() - 22.0).abs() < 1e-6);
        assert!((c1.temperature_2m[1].unwrap() - 6.0).abs() < 1e-6);
    }

    #[test]
    fn parses_batch_array_and_propagates_api_errors() {
        let ok_batch = r#"[
            {
                "elevation": 100.0,
                "hourly": {
                    "time": ["2026-11-12T00:00", "2026-11-12T01:00"],
                    "temperature_2m": [null, 10.0],
                    "precipitation": [null, 1.0],
                    "precipitation_member01": [null, 3.0]
                }
            },
            {
                "elevation": 200.0,
                "hourly": {
                    "time": ["2026-11-12T00:00", "2026-11-12T01:00"],
                    "temperature_2m": [11.0, 12.0],
                    "precipitation": [0.0, 2.0],
                    "precipitation_member01": [0.0, 4.0]
                }
            }
        ]"#;
        let items = parse_ifs_ens_batch_response(ok_batch, 2, 0).unwrap();
        assert_eq!(items.len(), 2);
        // Common valid alignment trims leading null from item 0 -> both cells have 1 hour
        assert_eq!(items[0].time, vec!["2026-11-12T01:00"]);
        assert_eq!(items[1].time, vec!["2026-11-12T01:00"]);

        let err_json = r#"{"error":true,"reason":"Invalid models"}"#;
        let err = parse_ifs_ens_response(err_json, 1).unwrap_err();
        assert!(err.to_string().contains("Invalid models"));
    }
}
