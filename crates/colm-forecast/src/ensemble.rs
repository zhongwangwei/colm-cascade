//! Pure-Rust multi-model weighted ensemble forcing assimilator.
//!
//! Fetches ECMWF IFS Official (`ecmwf_ifs_official`), ECMWF AIFS Official
//! (`ecmwf_aifs025`), and NOAA GFS Official (`noaa_gfs`) concurrently over
//! pure-Rust HTTPS Range + GRIB2, aligns them on their common hourly UTC grid,
//! and synthesizes a physically consistent weighted-mean `HourlyData` forcing
//! series with real `LWdown` and initial soil profile.

use std::collections::{BTreeMap, HashMap};

use anyhow::{bail, Result};

use crate::client::{EnsembleMemberForcing, HourlyData};
use crate::ecmwf_open_data::{fetch_ecmwf_aifs_025_grid, fetch_ecmwf_open_data_ifs_grid};
use crate::ifs_ens::compute_member_probabilistic_stats;
use crate::noaa_gfs::fetch_noaa_gfs_025_grid;
use crate::region::{RegionalEnsembleMemberGrid, RegionalGridSpec, RegionalHourlyGrid};
use crate::{fetch_ecmwf_aifs_025, fetch_ecmwf_open_data_ifs, fetch_noaa_gfs_025};

const ENSEMBLE_WEIGHTS: [(&str, f64); 3] = [
    ("ecmwf_ifs_official", 0.45),
    ("ecmwf_aifs025", 0.30),
    ("noaa_gfs", 0.25),
];

/// Fetch and fuse `ecmwf_ifs_official`, `ecmwf_aifs025`, and `noaa_gfs` into a single weighted hourly forcing series.
pub fn fetch_multi_model_ensemble(
    lat: f64,
    lon: f64,
    past_days: u32,
    forecast_days: u32,
) -> Result<HourlyData> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        bail!("Point ({lat}, {lon}) is outside valid geographic range");
    }

    let results: Vec<(&'static str, f64, Result<HourlyData>)> = std::thread::scope(|scope| {
        let h_ifs = scope.spawn(|| fetch_ecmwf_open_data_ifs(lat, lon, past_days, forecast_days));
        let h_aifs = scope.spawn(|| fetch_ecmwf_aifs_025(lat, lon, past_days, forecast_days));
        let h_gfs = scope.spawn(|| fetch_noaa_gfs_025(lat, lon, past_days, forecast_days));

        vec![
            (
                ENSEMBLE_WEIGHTS[0].0,
                ENSEMBLE_WEIGHTS[0].1,
                h_ifs
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("IFS worker panicked"))),
            ),
            (
                ENSEMBLE_WEIGHTS[1].0,
                ENSEMBLE_WEIGHTS[1].1,
                h_aifs
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("AIFS worker panicked"))),
            ),
            (
                ENSEMBLE_WEIGHTS[2].0,
                ENSEMBLE_WEIGHTS[2].1,
                h_gfs
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("GFS worker panicked"))),
            ),
        ]
    });

    let mut active_owned: Vec<(&'static str, f64, HourlyData)> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    for (id, weight, res) in results {
        match res {
            Ok(data) if !data.time.is_empty() => active_owned.push((id, weight, data)),
            Ok(_) => failures.push(format!("{id}: returned empty time series")),
            Err(err) => failures.push(format!("{id}: {err}")),
        }
    }

    for msg in &failures {
        eprintln!("[!] Warning: multi_model member skipped ({msg})");
    }

    if active_owned.len() < 2 {
        bail!(
            "multi_model ensemble requires at least 2 active NWP drivers, got {} (errors: {})",
            active_owned.len(),
            failures.join(" | ")
        );
    }

    let member_refs: Vec<(&str, f64, &HourlyData)> =
        active_owned.iter().map(|(id, w, d)| (*id, *w, d)).collect();
    let blended = blend_hourly_members_with_past(&member_refs, past_days)?;

    let precip_totals: Vec<String> = active_owned
        .iter()
        .map(|(id, w, d)| {
            let sum: f64 = d.precipitation.iter().flatten().sum();
            format!("{id}(w={w:.2})={sum:.1}mm")
        })
        .collect();
    eprintln!(
        "[*] multi_model blended {}/3 official GRIB2 sources over {}h ({} -> {}): {}",
        active_owned.len(),
        blended.time.len(),
        blended.time.first().map(String::as_str).unwrap_or("-"),
        blended.time.last().map(String::as_str).unwrap_or("-"),
        precip_totals.join(", ")
    );

    Ok(blended)
}

/// Fetch official multi-model ensemble (IFS + AIFS + GFS) across every active cell in `spec`.
pub fn fetch_multi_model_ensemble_grid(
    spec: &RegionalGridSpec,
    past_days: u32,
    forecast_days: u32,
) -> Result<RegionalHourlyGrid> {
    let results: Vec<(&'static str, f64, Result<RegionalHourlyGrid>)> =
        std::thread::scope(|scope| {
            let g_ifs =
                scope.spawn(|| fetch_ecmwf_open_data_ifs_grid(spec, past_days, forecast_days));
            let g_aifs = scope.spawn(|| fetch_ecmwf_aifs_025_grid(spec, past_days, forecast_days));
            let g_gfs = scope.spawn(|| fetch_noaa_gfs_025_grid(spec, past_days, forecast_days));

            vec![
                (
                    ENSEMBLE_WEIGHTS[0].0,
                    ENSEMBLE_WEIGHTS[0].1,
                    g_ifs
                        .join()
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("IFS grid worker panicked"))),
                ),
                (
                    ENSEMBLE_WEIGHTS[1].0,
                    ENSEMBLE_WEIGHTS[1].1,
                    g_aifs
                        .join()
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("AIFS grid worker panicked"))),
                ),
                (
                    ENSEMBLE_WEIGHTS[2].0,
                    ENSEMBLE_WEIGHTS[2].1,
                    g_gfs
                        .join()
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("GFS grid worker panicked"))),
                ),
            ]
        });

    let mut active_grids: Vec<(&'static str, f64, RegionalHourlyGrid)> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    for (id, weight, res) in results {
        match res {
            Ok(grid) => active_grids.push((id, weight, grid)),
            Err(err) => failures.push(format!("{id}: {err}")),
        }
    }

    if active_grids.len() < 2 {
        bail!(
            "multi_model grid ensemble requires at least 2 active NWP drivers, got {} (errors: {})",
            active_grids.len(),
            failures.join(" | ")
        );
    }

    let active_refs: Vec<(&str, f64, &RegionalHourlyGrid)> =
        active_grids.iter().map(|(id, w, g)| (*id, *w, g)).collect();
    assemble_multi_model_ensemble_grid(spec, &active_refs, past_days)
}

fn assemble_multi_model_ensemble_grid(
    spec: &RegionalGridSpec,
    active_grids: &[(&str, f64, &RegionalHourlyGrid)],
    past_days: u32,
) -> Result<RegionalHourlyGrid> {
    let active_cells = spec.active_cells();
    let ny = spec.ny();
    let nx = spec.nx();
    let mut blended_series = Vec::with_capacity(active_cells.len());
    let mut member_grids: Vec<RegionalEnsembleMemberGrid> = active_grids
        .iter()
        .map(|(id, weight, _)| RegionalEnsembleMemberGrid {
            member_id: (*id).to_string(),
            weight: *weight,
            cell_data: vec![None; ny * nx],
        })
        .collect();

    for (iy, ix, _, _) in &active_cells {
        let cell_idx = iy * nx + ix;
        let mut member_refs = Vec::new();
        for (id, weight, grid) in active_grids {
            if let Some(hourly) = grid.cell_data.get(cell_idx).and_then(|opt| opt.as_ref()) {
                member_refs.push((*id, *weight, hourly));
            }
        }
        if member_refs.len() < 2 {
            bail!("Cell at ({iy}, {ix}) has fewer than 2 active members in multi_model grid");
        }
        let mut blended_cell = blend_hourly_members_with_past(&member_refs, past_days)?;
        let cell_members = std::mem::take(&mut blended_cell.ensemble_members);
        for mem in cell_members {
            if let Some(mg) = member_grids
                .iter_mut()
                .find(|g| g.member_id == mem.member_id)
            {
                mg.cell_data[cell_idx] = Some(mem.hourly);
            }
        }
        blended_series.push(blended_cell);
    }

    let mut grid = RegionalHourlyGrid::from_active_series(spec.clone(), blended_series)?;
    let w_sum: f64 = member_grids
        .iter()
        .filter(|mg| mg.cell_data.iter().any(Option::is_some))
        .map(|mg| mg.weight)
        .sum();
    grid.ensemble_members = member_grids
        .into_iter()
        .filter(|mg| mg.cell_data.iter().any(Option::is_some))
        .map(|mut mg| {
            if w_sum > 0.0 {
                mg.weight /= w_sum;
            }
            mg
        })
        .collect();
    Ok(grid)
}

fn weighted_opt(
    values: &[(&HourlyData, f64, Option<usize>)],
    getter: fn(&HourlyData, usize) -> Option<f64>,
) -> Option<f64> {
    let mut sum = 0.0;
    let mut w_sum = 0.0;
    for (data, weight, idx_opt) in values {
        let Some(idx) = *idx_opt else {
            continue;
        };
        if let Some(val) = getter(data, idx).filter(|v| v.is_finite()) {
            sum += weight * val;
            w_sum += weight;
        }
    }
    if w_sum > 0.0 {
        Some(sum / w_sum)
    } else {
        None
    }
}

fn blend_opt_series(
    members: &[(&str, f64, &HourlyData)],
    time_maps: &[HashMap<&str, usize>],
    common_times: &[String],
    getter: fn(&HourlyData) -> &[Option<f64>],
    clamp_fn: fn(f64) -> f64,
) -> Vec<Option<f64>> {
    common_times
        .iter()
        .map(|ts| {
            let mut sum = 0.0;
            let mut w_sum = 0.0;
            for ((_, w, data), tmap) in members.iter().zip(time_maps.iter()) {
                let Some(&idx) = tmap.get(ts.as_str()) else {
                    continue;
                };
                if let Some(val) = getter(data)
                    .get(idx)
                    .and_then(|v| *v)
                    .filter(|v| v.is_finite())
                {
                    sum += w * val;
                    w_sum += w;
                }
            }
            if w_sum > 0.0 {
                Some(clamp_fn(sum / w_sum))
            } else {
                None
            }
        })
        .collect()
}

/// Blend multiple aligned or partially overlapping `HourlyData` member series by normalized weights.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn blend_hourly_members(members: &[(&str, f64, &HourlyData)]) -> Result<HourlyData> {
    blend_hourly_members_with_past(members, 0)
}

/// Blend `HourlyData` member series by normalized weights and populate inter-model
/// probabilistic spread/exceedances anchored at `past_days * 24` in `common_times`.
pub(crate) fn blend_hourly_members_with_past(
    members: &[(&str, f64, &HourlyData)],
    past_days: u32,
) -> Result<HourlyData> {
    if members.is_empty() {
        bail!("Cannot blend zero forecast ensemble members");
    }

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut time_maps: Vec<HashMap<&str, usize>> = Vec::with_capacity(members.len());
    for (_, _, data) in members {
        let mut map = HashMap::with_capacity(data.time.len());
        for (idx, ts) in data.time.iter().enumerate() {
            if map.insert(ts.as_str(), idx).is_none() {
                *counts.entry(ts.clone()).or_insert(0) += 1;
            }
        }
        time_maps.push(map);
    }

    let n_members = members.len();
    let common_times: Vec<String> = counts
        .into_iter()
        .filter_map(|(ts, c)| if c == n_members { Some(ts) } else { None })
        .collect();

    if common_times.len() < 2 {
        bail!(
            "Ensemble members share only {} common timestamps; need at least 2 hours",
            common_times.len()
        );
    }

    let id = |v: f64| v;
    let non_neg = |v: f64| v.max(0.0);
    let pct_clamp = |v: f64| v.clamp(0.0, 100.0);
    let soil_moist_clamp = |v: f64| v.clamp(0.0, 1.0);

    let temperature_2m = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.temperature_2m,
        id,
    );
    let mut dew_point_2m =
        blend_opt_series(members, &time_maps, &common_times, |d| &d.dew_point_2m, id);
    for (td, t2m) in dew_point_2m.iter_mut().zip(temperature_2m.iter()) {
        if let (Some(td_v), Some(t_v)) = (*td, *t2m) {
            if td_v > t_v {
                *td = Some(t_v);
            }
        }
    }

    let surface_pressure = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.surface_pressure,
        non_neg,
    );
    let precipitation = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.precipitation,
        non_neg,
    );
    let wind_speed_10m = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.wind_speed_10m,
        non_neg,
    );
    let wind_direction_10m: Vec<Option<f64>> = common_times
        .iter()
        .map(|ts| {
            let mut samples = Vec::with_capacity(members.len());
            for (mi, (_, w, data)) in members.iter().enumerate() {
                if let Some(&idx) = time_maps[mi].get(ts.as_str()) {
                    if let Some(dir) = data.wind_direction_10m.get(idx).copied().flatten() {
                        let spd = data
                            .wind_speed_10m
                            .get(idx)
                            .copied()
                            .flatten()
                            .unwrap_or(2.0);
                        samples.push((spd, dir, *w));
                    }
                }
            }
            crate::client::vector_mean_wind_dir_deg(&samples)
        })
        .collect();
    let shortwave_radiation = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.shortwave_radiation,
        non_neg,
    );
    let longwave_radiation = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.longwave_radiation,
        non_neg,
    );
    let cloud_cover = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.cloud_cover,
        pct_clamp,
    );

    let soil_temperature_0_to_7cm = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.soil_temperature_0_to_7cm,
        id,
    );
    let soil_temperature_7_to_28cm = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.soil_temperature_7_to_28cm,
        id,
    );
    let soil_temperature_28_to_100cm = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.soil_temperature_28_to_100cm,
        id,
    );
    let soil_temperature_100_to_289cm = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.soil_temperature_100_to_289cm,
        id,
    );

    let soil_moisture_0_to_7cm = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.soil_moisture_0_to_7cm,
        soil_moist_clamp,
    );
    let soil_moisture_7_to_28cm = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.soil_moisture_7_to_28cm,
        soil_moist_clamp,
    );
    let soil_moisture_28_to_100cm = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.soil_moisture_28_to_100cm,
        soil_moist_clamp,
    );
    let soil_moisture_100_to_289cm = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.soil_moisture_100_to_289cm,
        soil_moist_clamp,
    );
    let snow_depth = blend_opt_series(
        members,
        &time_maps,
        &common_times,
        |d| &d.snow_depth,
        non_neg,
    );

    let elev_inputs: Vec<(&HourlyData, f64, Option<usize>)> =
        members.iter().map(|(_, w, d)| (*d, *w, Some(0))).collect();
    let elevation_m = weighted_opt(&elev_inputs, |d, _| d.elevation_m);

    let n = common_times.len();
    let t0_idx = ((past_days as usize) * 24).min(n.saturating_sub(1));
    let align_member_series =
        |getter: fn(&HourlyData) -> &[Option<f64>], clamp_non_neg: bool| -> Vec<Vec<Option<f64>>> {
            members
                .iter()
                .enumerate()
                .map(|(mi, (_, _, data))| {
                    let src = getter(data);
                    common_times
                        .iter()
                        .map(|ts| {
                            time_maps[mi]
                                .get(ts.as_str())
                                .and_then(|&idx| src.get(idx).copied().flatten())
                                .map(|v| if clamp_non_neg { v.max(0.0) } else { v })
                        })
                        .collect()
                })
                .collect()
        };
    let precip_aligned = align_member_series(|d| d.precipitation.as_slice(), true);
    let temp_aligned = align_member_series(|d| d.temperature_2m.as_slice(), false);
    let precip_slices: Vec<&[Option<f64>]> = precip_aligned.iter().map(Vec::as_slice).collect();
    let temp_slices: Vec<&[Option<f64>]> = temp_aligned.iter().map(Vec::as_slice).collect();
    let stats = compute_member_probabilistic_stats(&precip_slices, &temp_slices, n, t0_idx);

    let slice_field = |src: &[Option<f64>], tmap: &HashMap<&str, usize>, clamp_non_neg: bool| {
        common_times
            .iter()
            .map(|ts| {
                tmap.get(ts.as_str())
                    .and_then(|&idx| src.get(idx).copied().flatten())
                    .filter(|v| v.is_finite())
                    .map(|v| if clamp_non_neg { v.max(0.0) } else { v })
            })
            .collect::<Vec<Option<f64>>>()
    };
    let total_weight: f64 = members.iter().map(|(_, w, _)| (*w).max(0.0)).sum();
    let ensemble_members: Vec<EnsembleMemberForcing> = members
        .iter()
        .enumerate()
        .map(|(mi, (id, w, data))| {
            let tmap = &time_maps[mi];
            let norm_w = if total_weight > 0.0 {
                (*w).max(0.0) / total_weight
            } else {
                1.0 / (members.len() as f64)
            };
            EnsembleMemberForcing {
                member_id: (*id).to_string(),
                weight: norm_w,
                hourly: HourlyData {
                    time: common_times.clone(),
                    temperature_2m: slice_field(&data.temperature_2m, tmap, false),
                    dew_point_2m: slice_field(&data.dew_point_2m, tmap, false),
                    surface_pressure: slice_field(&data.surface_pressure, tmap, true),
                    precipitation: slice_field(&data.precipitation, tmap, true),
                    wind_speed_10m: slice_field(&data.wind_speed_10m, tmap, true),
                    wind_direction_10m: slice_field(&data.wind_direction_10m, tmap, false),
                    shortwave_radiation: slice_field(&data.shortwave_radiation, tmap, true),
                    cloud_cover: slice_field(&data.cloud_cover, tmap, true),
                    soil_temperature_0_to_7cm: slice_field(
                        &data.soil_temperature_0_to_7cm,
                        tmap,
                        false,
                    ),
                    soil_temperature_7_to_28cm: slice_field(
                        &data.soil_temperature_7_to_28cm,
                        tmap,
                        false,
                    ),
                    soil_temperature_28_to_100cm: slice_field(
                        &data.soil_temperature_28_to_100cm,
                        tmap,
                        false,
                    ),
                    soil_temperature_100_to_289cm: slice_field(
                        &data.soil_temperature_100_to_289cm,
                        tmap,
                        false,
                    ),
                    soil_moisture_0_to_7cm: slice_field(&data.soil_moisture_0_to_7cm, tmap, true),
                    soil_moisture_7_to_28cm: slice_field(&data.soil_moisture_7_to_28cm, tmap, true),
                    soil_moisture_28_to_100cm: slice_field(
                        &data.soil_moisture_28_to_100cm,
                        tmap,
                        true,
                    ),
                    soil_moisture_100_to_289cm: slice_field(
                        &data.soil_moisture_100_to_289cm,
                        tmap,
                        true,
                    ),
                    snow_depth: slice_field(&data.snow_depth, tmap, true),
                    longwave_radiation: slice_field(&data.longwave_radiation, tmap, true),
                    elevation_m: data.elevation_m,
                    t0_index_hint: Some(t0_idx),
                    ..Default::default()
                },
            }
        })
        .collect();

    Ok(HourlyData {
        time: common_times,
        temperature_2m,
        dew_point_2m,
        surface_pressure,
        precipitation,
        wind_speed_10m,
        wind_direction_10m,
        shortwave_radiation,
        cloud_cover,
        soil_temperature_0_to_7cm,
        soil_temperature_7_to_28cm,
        soil_temperature_28_to_100cm,
        soil_temperature_100_to_289cm,
        soil_moisture_0_to_7cm,
        soil_moisture_7_to_28cm,
        soil_moisture_28_to_100cm,
        soil_moisture_100_to_289cm,
        snow_depth,
        longwave_radiation,
        elevation_m,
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
        ensemble_members,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_member(
        times: &[&str],
        temps: &[f64],
        precips: &[f64],
        snow: Option<f64>,
        elev: f64,
    ) -> HourlyData {
        let n = times.len();
        HourlyData {
            time: times.iter().map(|s| (*s).to_string()).collect(),
            temperature_2m: temps.iter().map(|&v| Some(v)).collect(),
            dew_point_2m: temps.iter().map(|&v| Some(v - 2.0)).collect(),
            surface_pressure: vec![Some(1010.0); n],
            precipitation: precips.iter().map(|&v| Some(v)).collect(),
            wind_speed_10m: vec![Some(3.0); n],
            shortwave_radiation: vec![Some(200.0); n],
            cloud_cover: vec![Some(50.0); n],
            soil_temperature_0_to_7cm: vec![Some(10.0); n],
            soil_temperature_7_to_28cm: vec![Some(11.0); n],
            soil_temperature_28_to_100cm: vec![Some(12.0); n],
            soil_temperature_100_to_289cm: vec![Some(12.5); n],
            soil_moisture_0_to_7cm: vec![Some(0.30); n],
            soil_moisture_7_to_28cm: vec![Some(0.32); n],
            soil_moisture_28_to_100cm: vec![Some(0.35); n],
            soil_moisture_100_to_289cm: vec![Some(0.36); n],
            snow_depth: vec![snow; n],
            longwave_radiation: vec![Some(300.0); n],
            elevation_m: Some(elev),
            ..Default::default()
        }
    }

    #[test]
    fn blends_overlapping_timestamps_and_renormalizes_sparse_fields() {
        let ifs = mk_member(
            &["2026-11-12T00:00", "2026-11-12T01:00", "2026-11-12T02:00"],
            &[10.0, 12.0, 14.0],
            &[0.0, 2.0, 4.0],
            Some(0.02),
            100.0,
        );
        let aifs = mk_member(
            &["2026-11-12T01:00", "2026-11-12T02:00", "2026-11-12T03:00"],
            &[20.0, 22.0, 24.0],
            &[4.0, 0.0, 0.0],
            None, // AIFS lacks snow_depth
            104.0,
        );
        let mut gfs = mk_member(
            &["2026-11-12T01:00", "2026-11-12T02:00"],
            &[16.0, 18.0],
            &[1.0, 2.0],
            Some(0.04),
            96.0,
        );
        // Test dewpoint physical clamp when member dewpoint is artificially higher than temp
        gfs.dew_point_2m = vec![Some(30.0), Some(16.0)];

        let blended = blend_hourly_members(&[
            ("ecmwf_ifs_official", 0.45, &ifs),
            ("ecmwf_aifs025", 0.30, &aifs),
            ("noaa_gfs", 0.25, &gfs),
        ])
        .expect("blend succeeds");

        assert_eq!(blended.time, vec!["2026-11-12T01:00", "2026-11-12T02:00"]);
        // 0.45*12 + 0.30*20 + 0.25*16 = 5.4 + 6.0 + 4.0 = 15.4
        assert!((blended.temperature_2m[0].unwrap() - 15.4).abs() < 1e-9);
        // 0.45*2.0 + 0.30*4.0 + 0.25*1.0 = 0.9 + 1.2 + 0.25 = 2.35
        assert!((blended.precipitation[0].unwrap() - 2.35).abs() < 1e-9);
        // snow_depth ignores None AIFS: (0.45*0.02 + 0.25*0.04)/(0.45+0.25) = 0.019/0.70
        assert!((blended.snow_depth[0].unwrap() - (0.019 / 0.70)).abs() < 1e-9);
        // dewpoint clamped <= T2m
        assert!(blended.dew_point_2m[0].unwrap() <= blended.temperature_2m[0].unwrap() + 1e-12);
        // elev: 0.45*100 + 0.30*104 + 0.25*96 = 45 + 31.2 + 24 = 100.2
        assert!((blended.elevation_m.unwrap() - 100.2).abs() < 1e-9);
        // probabilistic spread across [1.0, 2.0, 4.0] mm/h and [12.0, 16.0, 20.0] C
        assert_eq!(blended.ensemble_member_count, Some(3));
        assert_eq!(blended.t0_index_hint, Some(0));
        assert!((blended.precip_p10[0].unwrap() - 1.2).abs() < 1e-6);
        assert!((blended.precip_p50[0].unwrap() - 2.0).abs() < 1e-6);
        assert!((blended.precip_p90[0].unwrap() - 3.6).abs() < 1e-6);
        assert!((blended.temp_p10[0].unwrap() - 12.8).abs() < 1e-6);
        assert!((blended.temp_p90[0].unwrap() - 19.2).abs() < 1e-6);
        assert_eq!(blended.precip_prob_ge3_pct[0], Some(33.3));
        assert_eq!(blended.precip_prob_ge10_pct[0], Some(0.0));
        // member totals over 2h: ifs=6.0, aifs=4.0, gfs=3.0 => quantiles (3.2, 4.0, 5.6)
        assert_eq!(blended.total_precip_quantiles_mm, Some((3.2, 4.0, 5.6)));
    }

    #[test]
    fn multi_model_probabilistic_past_t0_and_24h_exceedances() {
        let times_storage: Vec<String> = (0..30)
            .map(|h| {
                let day = 12 + (h / 24);
                let hr = h % 24;
                format!("2026-11-{day:02}T{hr:02}:00")
            })
            .collect();
        let times: Vec<&str> = times_storage.iter().map(String::as_str).collect();
        let temps = vec![15.0; 30];

        // 24h dry spinup followed by 6h forecast rain:
        // ifs: 6 * 9 = 54mm (>= 50mm & >= 25mm)
        // aifs: 6 * 5 = 30mm (>= 25mm, < 50mm)
        // gfs: 6 * 1 = 6mm (< 25mm)
        let mut p_ifs = vec![0.0; 30];
        let mut p_aifs = vec![0.0; 30];
        let mut p_gfs = vec![0.0; 30];
        for h in 24..30 {
            p_ifs[h] = 9.0;
            p_aifs[h] = 5.0;
            p_gfs[h] = 1.0;
        }
        // Check intense 1h >= 10mm threshold only on ifs hour 25
        p_ifs[25] = 11.0;

        let ifs = mk_member(&times, &temps, &p_ifs, Some(0.0), 100.0);
        let aifs = mk_member(&times, &temps, &p_aifs, None, 100.0);
        let gfs = mk_member(&times, &temps, &p_gfs, Some(0.0), 100.0);

        let blended = blend_hourly_members_with_past(
            &[
                ("ecmwf_ifs_official", 0.45, &ifs),
                ("ecmwf_aifs025", 0.30, &aifs),
                ("noaa_gfs", 0.25, &gfs),
            ],
            1,
        )
        .expect("blend with past_days=1 succeeds");

        assert_eq!(blended.ensemble_member_count, Some(3));
        assert_eq!(blended.t0_index_hint, Some(24));
        assert_eq!(blended.precip_prob_ge3_pct[25], Some(66.7));
        assert_eq!(blended.precip_prob_ge10_pct[25], Some(33.3));
        assert_eq!(blended.prob_24h_ge25_pct, Some(66.7));
        assert_eq!(blended.prob_24h_ge50_pct, Some(33.3));
        // Totals: gfs=6.0, aifs=30.0, ifs=56.0 => P10=10.8, P50=30.0, P90=50.8
        assert_eq!(blended.total_precip_quantiles_mm, Some((10.8, 30.0, 50.8)));

        // Coherent aligned members are preserved with normalized weights
        assert_eq!(blended.ensemble_members.len(), 3);
        let w_tot: f64 = blended.ensemble_members.iter().map(|m| m.weight).sum();
        assert!((w_tot - 1.0).abs() < 1e-9);
        assert_eq!(blended.ensemble_members[0].member_id, "ecmwf_ifs_official");
        assert_eq!(
            blended.ensemble_members[0].hourly.precipitation[25],
            Some(11.0)
        );
    }

    #[test]
    fn assembles_multi_model_grid_with_coherent_member_grids() {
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
        let times = ["2026-11-12T00:00", "2026-11-12T01:00"];
        let g_ifs = RegionalHourlyGrid::from_active_series(
            spec.clone(),
            vec![
                mk_member(&times, &[10.0, 12.0], &[1.0, 5.0], None, 500.0),
                mk_member(&times, &[9.0, 11.0], &[2.0, 6.0], None, 600.0),
            ],
        )
        .unwrap();
        let g_gfs = RegionalHourlyGrid::from_active_series(
            spec.clone(),
            vec![
                mk_member(&times, &[14.0, 16.0], &[0.0, 1.0], None, 500.0),
                mk_member(&times, &[13.0, 15.0], &[0.5, 1.5], None, 600.0),
            ],
        )
        .unwrap();
        let assembled = assemble_multi_model_ensemble_grid(
            &spec,
            &[
                ("ecmwf_ifs_official", 0.45, &g_ifs),
                ("noaa_gfs", 0.25, &g_gfs),
            ],
            0,
        )
        .unwrap();
        assert_eq!(assembled.ensemble_members.len(), 2);
        assert_eq!(
            assembled.ensemble_members[0].member_id,
            "ecmwf_ifs_official"
        );
        assert_eq!(assembled.ensemble_members[1].member_id, "noaa_gfs");
        let ifs_c0 = assembled.ensemble_members[0].cell_data[0].as_ref().unwrap();
        let ifs_c1 = assembled.ensemble_members[0].cell_data[1].as_ref().unwrap();
        assert_eq!(ifs_c0.precipitation[1], Some(5.0));
        assert_eq!(ifs_c1.precipitation[1], Some(6.0));
    }
}
