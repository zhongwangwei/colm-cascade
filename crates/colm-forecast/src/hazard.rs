//! Hydrological and secondary-hazard diagnostics derived from Open-Meteo hourly forcing.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::client::HourlyData;
use crate::model_run::{ColmHourlyOutputs, RegionalColmOutputs, COLM_SOIL_DEPTHS_CM};
use crate::nc_writer::iso_to_epoch_seconds;
use crate::radiation::calculate_forcing_step;
use crate::region::{RegionalCellSeries, RegionalCellSummary, RegionalHourlyGrid, RegionalSummary};

/// Hourly converted CoLM forcing, physical outputs, and precursor curves for UI visualization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastSeries {
    pub time_iso: Vec<String>,
    pub epoch_s: Vec<i64>,
    pub temp_c: Vec<f64>,
    pub dewpoint_c: Vec<f64>,
    pub rh_pct: Vec<f64>,
    pub qair_g_kg: Vec<f64>,
    pub psurf_hpa: Vec<f64>,
    pub precip_mm_h: Vec<f64>,
    pub forecast_cum_precip_mm: Vec<f64>,
    pub wind_ms: Vec<f64>,
    /// Meteorological 10m wind direction (`0..360°`, direction wind blows *from*).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wind_dir_deg: Vec<f64>,
    pub sw_down_w_m2: Vec<f64>,
    pub lw_down_w_m2: Vec<f64>,
    pub cloud_pct: Vec<f64>,
    pub api_mm: Vec<f64>,
    pub saturation_proxy_pct: Vec<f64>,
    pub runoff_proxy_mm_h: Vec<f64>,
    /// Genuine CoLM-rs physical outputs (populated when CoLM single-point execution succeeded).
    #[serde(default)]
    pub colm_rsur_mm_h: Vec<f64>,
    #[serde(default)]
    pub colm_rsub_mm_h: Vec<f64>,
    #[serde(default)]
    pub colm_rnof_mm_h: Vec<f64>,
    #[serde(default)]
    pub colm_qinfl_mm_h: Vec<f64>,
    #[serde(default)]
    pub colm_h2osoi_surf_m3m3: Vec<f64>,
    #[serde(default)]
    pub colm_h2osoi_root_m3m3: Vec<f64>,
    #[serde(default)]
    pub colm_soil_sat_pct: Vec<f64>,
    #[serde(default)]
    pub colm_scv_mm: Vec<f64>,
    #[serde(default)]
    pub colm_snowdp_m: Vec<f64>,
    #[serde(default)]
    pub colm_t_grnd_c: Vec<f64>,
    #[serde(default)]
    pub colm_lfevpa_w_m2: Vec<f64>,
    #[serde(default)]
    pub colm_fsena_w_m2: Vec<f64>,
    #[serde(default)]
    pub colm_rnet_w_m2: Vec<f64>,
    #[serde(default)]
    pub colm_etr_mm_h: Vec<f64>,
    #[serde(default)]
    pub routed_discharge_m3s: Vec<f64>,
    #[serde(default)]
    pub min_slope_fos: Vec<f64>,
    #[serde(default)]
    pub precip_p10_mm_h: Vec<f64>,
    #[serde(default)]
    pub precip_p50_mm_h: Vec<f64>,
    #[serde(default)]
    pub precip_p90_mm_h: Vec<f64>,
    #[serde(default)]
    pub temp_p10_c: Vec<f64>,
    #[serde(default)]
    pub temp_p90_c: Vec<f64>,
    #[serde(default)]
    pub precip_prob_ge3_pct: Vec<f64>,
    #[serde(default)]
    pub precip_prob_ge10_pct: Vec<f64>,
    /// Bottom depths (cm) corresponding to `soil_moisture_layers_m3m3` and `soil_temp_layers_c`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub soil_layer_depths_cm: Vec<f64>,
    /// Multi-layer volumetric soil moisture `[layer][hour]` (m3/m3): 10-layer CoLM or 3-layer NWP.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub soil_moisture_layers_m3m3: Vec<Vec<f64>>,
    /// Multi-layer soil temperature `[layer][hour]` (deg C): 10-layer CoLM or 3-layer NWP.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub soil_temp_layers_c: Vec<Vec<f64>>,
}

/// Risk level assessment for a specific secondary-hazard category.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HazardAssessment {
    pub id: String,
    pub level: String,
    pub score: f64,
    pub peak_value: f64,
    pub unit: String,
    pub peak_time: Option<String>,
    pub detail_zh: String,
    pub detail_en: String,
}

/// Elevated-risk time window automatically detected along the forecast trajectory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskWindow {
    pub hazard_id: String,
    pub level: String,
    pub start_time: String,
    pub end_time: String,
    pub peak_value: f64,
    pub unit: String,
    pub summary_zh: String,
    pub summary_en: String,
}

/// Aggregate meteorological, hydrological, and CoLM-rs physical indicators across the horizon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastSummary {
    pub t0_index: usize,
    pub t0_time: String,
    pub t0_epoch_s: i64,
    pub past_hours: usize,
    pub forecast_hours: usize,
    pub past_precip_total_mm: f64,
    pub forecast_precip_total_mm: f64,
    pub max_precip_1h_mm: f64,
    pub max_precip_1h_time: Option<String>,
    pub max_precip_24h_mm: f64,
    pub max_precip_24h_time: Option<String>,
    pub temp_min_c: f64,
    pub temp_max_c: f64,
    pub wind_max_ms: f64,
    pub api_at_t0_mm: f64,
    pub api_peak_forecast_mm: f64,
    pub saturation_peak_pct: f64,
    pub zero_crossings_forecast: u32,
    pub max_dry_spell_hours: u32,
    pub rainy_hours_forecast: u32,
    pub mean_sw_down_w_m2: f64,
    pub mean_lw_down_w_m2: f64,
    #[serde(default)]
    pub colm_executed: bool,
    #[serde(default)]
    pub colm_case_dir: Option<String>,
    #[serde(default)]
    pub colm_runtime_ms: Option<u64>,
    #[serde(default)]
    pub colm_landtype: Option<i32>,
    #[serde(default)]
    pub colm_runoff_scheme: Option<i32>,
    #[serde(default)]
    pub colm_runoff_total_mm: f64,
    #[serde(default)]
    pub colm_runoff_peak_mm_h: f64,
    #[serde(default)]
    pub colm_runoff_peak_time: Option<String>,
    #[serde(default)]
    pub colm_soil_surf_peak_m3m3: f64,
    #[serde(default)]
    pub colm_soil_sat_peak_pct: f64,
    #[serde(default)]
    pub colm_soil_sat_peak_time: Option<String>,
    #[serde(default)]
    pub colm_scv_peak_mm: f64,
    #[serde(default)]
    pub colm_snowmelt_max_24h_mm: f64,
    #[serde(default)]
    pub hydro_coupled: bool,
    #[serde(default)]
    pub routed_discharge_peak_m3s: f64,
    #[serde(default)]
    pub routed_discharge_peak_time: Option<String>,
    #[serde(default)]
    pub min_slope_fos: Option<f64>,
    #[serde(default)]
    pub min_slope_fos_time: Option<String>,
    #[serde(default)]
    pub ensemble_member_count: Option<u32>,
    #[serde(default)]
    pub forecast_precip_p10_mm: Option<f64>,
    #[serde(default)]
    pub forecast_precip_p50_mm: Option<f64>,
    #[serde(default)]
    pub forecast_precip_p90_mm: Option<f64>,
    #[serde(default)]
    pub prob_24h_ge25_pct: Option<f64>,
    #[serde(default)]
    pub prob_24h_ge50_pct: Option<f64>,
}

/// Complete serializable forecast payload consumed by the desktop GUI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastReport {
    pub site_name: String,
    pub source_id: String,
    pub source_label: String,
    pub latitude: f64,
    pub longitude: f64,
    pub past_days: u32,
    pub forecast_days: u32,
    pub generated_at_iso: String,
    pub forcing_nc_path: String,
    pub summary: ForecastSummary,
    pub hazards: Vec<HazardAssessment>,
    pub risk_windows: Vec<RiskWindow>,
    pub series: ForecastSeries,
    #[serde(default)]
    pub regional: Option<RegionalSummary>,
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn format_utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Civil date from Unix days (Howard Hinnant's algorithm)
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

fn saturation_vapor_pressure_hpa(temp_c: f64) -> f64 {
    6.112 * ((17.67 * temp_c) / (temp_c + 243.5)).exp()
}

fn level_from_thresholds(value: f64, watch: f64, warning: f64, danger: f64) -> &'static str {
    if value >= danger {
        "danger"
    } else if value >= warning {
        "warning"
    } else if value >= watch {
        "watch"
    } else {
        "normal"
    }
}

#[allow(clippy::too_many_arguments)]
fn detect_windows<F>(
    series: &ForecastSeries,
    start_idx: usize,
    hazard_id: &str,
    unit: &str,
    values: &[f64],
    watch_threshold: f64,
    warning_threshold: f64,
    danger_threshold: f64,
    summarize: F,
) -> Vec<RiskWindow>
where
    F: Fn(&str, &str, f64, usize) -> (String, String),
{
    let mut windows = Vec::new();
    let mut i = start_idx;
    while i < values.len() {
        if values[i] >= watch_threshold {
            let win_start = i;
            let mut peak = values[i];
            while i + 1 < values.len() && values[i + 1] >= watch_threshold {
                i += 1;
                if values[i] > peak {
                    peak = values[i];
                }
            }
            let win_end = i;
            let duration_h = win_end - win_start + 1;
            let level =
                level_from_thresholds(peak, watch_threshold, warning_threshold, danger_threshold);
            let start_time = series.time_iso[win_start].clone();
            let end_time = series.time_iso[win_end].clone();
            let (summary_zh, summary_en) = summarize(&start_time, &end_time, peak, duration_h);
            windows.push(RiskWindow {
                hazard_id: hazard_id.to_string(),
                level: level.to_string(),
                start_time,
                end_time,
                peak_value: round2(peak),
                unit: unit.to_string(),
                summary_zh,
                summary_en,
            });
        }
        i += 1;
    }
    windows
}

/// Build a full diagnostic `ForecastReport` from fetched Open-Meteo `HourlyData`
/// without executing `colm-rs` physics.
#[allow(clippy::too_many_arguments)]
pub fn build_forecast_report(
    data: &HourlyData,
    site_name: &str,
    source_id: &str,
    source_label: &str,
    latitude: f64,
    longitude: f64,
    past_days: u32,
    forecast_days: u32,
    forcing_nc_path: &str,
) -> Result<ForecastReport> {
    build_forecast_report_with_model(
        data,
        site_name,
        source_id,
        source_label,
        latitude,
        longitude,
        past_days,
        forecast_days,
        forcing_nc_path,
        None,
    )
}

fn round_vec(values: &[f64], f: fn(f64) -> f64) -> Vec<f64> {
    values.iter().map(|&v| f(v)).collect()
}

fn extract_opt_vec(values: &[Option<f64>], n: usize, f: fn(f64) -> f64) -> Vec<f64> {
    if values.len() != n || !values.iter().any(Option::is_some) {
        return Vec::new();
    }
    values.iter().map(|v| f(v.unwrap_or(0.0))).collect()
}

fn fill_opt_series(values: &[Option<f64>], n: usize, fallback: &[f64], default_v: f64) -> Vec<f64> {
    let first_valid = values.iter().flatten().copied().find(|v| v.is_finite());
    let mut last = first_valid;
    (0..n)
        .map(|i| {
            if let Some(Some(v)) = values.get(i) {
                if v.is_finite() {
                    last = Some(*v);
                    return *v;
                }
            }
            last.unwrap_or_else(|| fallback.get(i).copied().unwrap_or(default_v))
        })
        .collect()
}

fn extract_wind_dir_series(data: &HourlyData, n: usize) -> Vec<f64> {
    let has_any = data
        .wind_direction_10m
        .iter()
        .flatten()
        .any(|v| v.is_finite());
    if !has_any {
        return Vec::new();
    }
    fill_opt_series(&data.wind_direction_10m, n, &[], 0.0)
        .into_iter()
        .map(|d| round1(d.rem_euclid(360.0)))
        .collect()
}

fn extract_soil_profile_layers(
    data: &HourlyData,
    colm_outputs: Option<&ColmHourlyOutputs>,
    temp_c: &[f64],
    n: usize,
) -> (Vec<f64>, Vec<Vec<f64>>, Vec<Vec<f64>>) {
    if let Some(c) = colm_outputs {
        if c.soil_liq_layers_m3m3.len() == 10 {
            let moist: Vec<Vec<f64>> = c
                .soil_liq_layers_m3m3
                .iter()
                .map(|row| round_vec(row, round3))
                .collect();
            let temps: Vec<Vec<f64>> = if c.soil_temp_layers_c.len() == 10 {
                c.soil_temp_layers_c
                    .iter()
                    .map(|row| round_vec(row, round2))
                    .collect()
            } else {
                (0..10)
                    .map(|l| {
                        let depth_bias = (l as f64) * 0.25;
                        temp_c
                            .iter()
                            .map(|&t| round2(t * 0.75 + 12.0 - depth_bias))
                            .collect()
                    })
                    .collect()
            };
            return (COLM_SOIL_DEPTHS_CM.to_vec(), moist, temps);
        }
    }

    let has_nwp_moist = [
        &data.soil_moisture_0_to_7cm,
        &data.soil_moisture_7_to_28cm,
        &data.soil_moisture_28_to_100cm,
    ]
    .iter()
    .any(|arr| arr.iter().flatten().any(|v| v.is_finite()));
    if !has_nwp_moist {
        return (Vec::new(), Vec::new(), Vec::new());
    }

    let m0 = fill_opt_series(&data.soil_moisture_0_to_7cm, n, &[], 0.25);
    let m1 = fill_opt_series(&data.soil_moisture_7_to_28cm, n, &m0, 0.26);
    let m2 = fill_opt_series(&data.soil_moisture_28_to_100cm, n, &m1, 0.28);

    let t0 = fill_opt_series(&data.soil_temperature_0_to_7cm, n, temp_c, 12.0);
    let t1 = fill_opt_series(&data.soil_temperature_7_to_28cm, n, &t0, 12.0);
    let t2 = fill_opt_series(&data.soil_temperature_28_to_100cm, n, &t1, 12.0);

    (
        vec![7.0, 28.0, 100.0],
        vec![m0, m1, m2]
            .into_iter()
            .map(|r| round_vec(&r, round3))
            .collect(),
        vec![t0, t1, t2]
            .into_iter()
            .map(|r| round_vec(&r, round2))
            .collect(),
    )
}

/// Build a full diagnostic `ForecastReport` enriched with genuine single-point `colm-rs` outputs.
#[allow(clippy::too_many_arguments)]
pub fn build_forecast_report_with_model(
    data: &HourlyData,
    site_name: &str,
    source_id: &str,
    source_label: &str,
    latitude: f64,
    longitude: f64,
    past_days: u32,
    forecast_days: u32,
    forcing_nc_path: &str,
    colm_outputs: Option<&ColmHourlyOutputs>,
) -> Result<ForecastReport> {
    let n = data.time.len();
    if n == 0 {
        bail!("Empty hourly data provided for forecast diagnostics");
    }

    let first_epoch = iso_to_epoch_seconds(&data.time[0]).unwrap_or(0);
    let t0_index = data
        .t0_index_hint
        .unwrap_or_else(|| (past_days as usize) * 24)
        .min(n.saturating_sub(1));

    let mut epoch_s = Vec::with_capacity(n);
    let mut temp_c = Vec::with_capacity(n);
    let mut dewpoint_c = Vec::with_capacity(n);
    let mut rh_pct = Vec::with_capacity(n);
    let mut qair_g_kg = Vec::with_capacity(n);
    let mut psurf_hpa = Vec::with_capacity(n);
    let mut precip_mm_h = Vec::with_capacity(n);
    let mut forecast_cum_precip_mm = Vec::with_capacity(n);
    let mut wind_ms = Vec::with_capacity(n);
    let mut sw_down_w_m2 = Vec::with_capacity(n);
    let mut lw_down_w_m2 = Vec::with_capacity(n);
    let mut cloud_pct = Vec::with_capacity(n);
    let mut api_mm = Vec::with_capacity(n);
    let mut saturation_proxy_pct = Vec::with_capacity(n);
    let mut runoff_proxy_mm_h = Vec::with_capacity(n);

    // Hourly Antecedent Precipitation Index decay factor: 0.85 per day => 0.85^(1/24) per hour.
    let api_decay_hourly = 0.85_f64.powf(1.0 / 24.0);
    let mut current_api = 0.0_f64;
    let mut cum_forecast_precip = 0.0_f64;

    for i in 0..n {
        let ep = iso_to_epoch_seconds(&data.time[i]).unwrap_or(first_epoch + (i as i64) * 3600);
        let t_c = data
            .temperature_2m
            .get(i)
            .copied()
            .flatten()
            .unwrap_or(15.0);
        let td_c = data
            .dew_point_2m
            .get(i)
            .copied()
            .flatten()
            .unwrap_or(t_c - 5.0);
        let p_hpa = data
            .surface_pressure
            .get(i)
            .copied()
            .flatten()
            .unwrap_or(1013.25);
        let pr_mm = data
            .precipitation
            .get(i)
            .copied()
            .flatten()
            .unwrap_or(0.0)
            .max(0.0);
        let w_ms = data
            .wind_speed_10m
            .get(i)
            .copied()
            .flatten()
            .unwrap_or(2.0)
            .max(0.0);
        let sw = data
            .shortwave_radiation
            .get(i)
            .copied()
            .flatten()
            .unwrap_or(0.0)
            .max(0.0);
        let cld = data
            .cloud_cover
            .get(i)
            .copied()
            .flatten()
            .unwrap_or(20.0)
            .clamp(0.0, 100.0);

        let step = calculate_forcing_step(t_c, td_c, p_hpa, pr_mm, w_ms, sw, cld);
        let es = saturation_vapor_pressure_hpa(t_c).max(0.01);
        let ea = saturation_vapor_pressure_hpa(td_c);
        let rh = ((ea / es) * 100.0).clamp(1.0, 100.0);

        if i >= t0_index {
            cum_forecast_precip += pr_mm;
        }

        // Accumulate API across the past transition days to maintain realistic soil wetting inertia.
        current_api = current_api * api_decay_hourly + pr_mm;
        let sat_pct = (18.0 + (current_api / 65.0) * 82.0).clamp(5.0, 99.0);
        let sat_frac = (sat_pct / 100.0).clamp(0.0, 1.0);
        let runoff = pr_mm * (0.12 + 0.88 * sat_frac.powf(1.5));

        epoch_s.push(ep);
        temp_c.push(round2(t_c));
        dewpoint_c.push(round2(td_c));
        rh_pct.push(round1(rh));
        qair_g_kg.push(round3((step.q_air as f64) * 1000.0));
        psurf_hpa.push(round1(p_hpa));
        precip_mm_h.push(round2(pr_mm));
        forecast_cum_precip_mm.push(round2(cum_forecast_precip));
        wind_ms.push(round2(w_ms));
        sw_down_w_m2.push(round1(step.sw_down as f64));
        lw_down_w_m2.push(round1(step.lw_down as f64));
        cloud_pct.push(round1(cld));
        api_mm.push(round2(current_api));
        saturation_proxy_pct.push(round1(sat_pct));
        runoff_proxy_mm_h.push(round2(runoff));
    }

    let wind_dir_deg = extract_wind_dir_series(data, n);
    let (soil_layer_depths_cm, soil_moisture_layers_m3m3, soil_temp_layers_c) =
        extract_soil_profile_layers(data, colm_outputs, &temp_c, n);

    let round_opt = |f_sel: fn(&ColmHourlyOutputs) -> &[f64], r_fn: fn(f64) -> f64| -> Vec<f64> {
        colm_outputs
            .map(|c| round_vec(f_sel(c), r_fn))
            .unwrap_or_default()
    };

    let series = ForecastSeries {
        time_iso: data.time.clone(),
        epoch_s,
        temp_c,
        dewpoint_c,
        rh_pct,
        qair_g_kg,
        psurf_hpa,
        precip_mm_h,
        forecast_cum_precip_mm,
        wind_ms,
        wind_dir_deg,
        sw_down_w_m2,
        lw_down_w_m2,
        cloud_pct,
        api_mm,
        saturation_proxy_pct,
        runoff_proxy_mm_h,
        colm_rsur_mm_h: round_opt(|c| &c.rsur_mm_h, round3),
        colm_rsub_mm_h: round_opt(|c| &c.rsub_mm_h, round3),
        colm_rnof_mm_h: round_opt(|c| &c.rnof_mm_h, round3),
        colm_qinfl_mm_h: round_opt(|c| &c.qinfl_mm_h, round3),
        colm_h2osoi_surf_m3m3: round_opt(|c| &c.h2osoi_surf_m3m3, round3),
        colm_h2osoi_root_m3m3: round_opt(|c| &c.h2osoi_root_m3m3, round3),
        colm_soil_sat_pct: round_opt(|c| &c.soil_sat_pct, round1),
        colm_scv_mm: round_opt(|c| &c.scv_mm, round2),
        colm_snowdp_m: round_opt(|c| &c.snowdp_m, round3),
        colm_t_grnd_c: round_opt(|c| &c.t_grnd_c, round2),
        colm_lfevpa_w_m2: round_opt(|c| &c.lfevpa_w_m2, round1),
        colm_fsena_w_m2: round_opt(|c| &c.fsena_w_m2, round1),
        colm_rnet_w_m2: round_opt(|c| &c.rnet_w_m2, round1),
        colm_etr_mm_h: round_opt(|c| &c.etr_mm_h, round3),
        routed_discharge_m3s: Vec::new(),
        min_slope_fos: Vec::new(),
        precip_p10_mm_h: extract_opt_vec(&data.precip_p10, n, round2),
        precip_p50_mm_h: extract_opt_vec(&data.precip_p50, n, round2),
        precip_p90_mm_h: extract_opt_vec(&data.precip_p90, n, round2),
        temp_p10_c: extract_opt_vec(&data.temp_p10, n, round2),
        temp_p90_c: extract_opt_vec(&data.temp_p90, n, round2),
        precip_prob_ge3_pct: extract_opt_vec(&data.precip_prob_ge3_pct, n, round1),
        precip_prob_ge10_pct: extract_opt_vec(&data.precip_prob_ge10_pct, n, round1),
        soil_layer_depths_cm,
        soil_moisture_layers_m3m3,
        soil_temp_layers_c,
    };

    let past_precip_total_mm: f64 = series.precip_mm_h[..t0_index].iter().sum();
    let forecast_precip_total_mm: f64 = series.precip_mm_h[t0_index..].iter().sum();

    let mut max_precip_1h_mm = 0.0_f64;
    let mut max_precip_1h_time = None;
    let mut temp_min_c = f64::INFINITY;
    let mut temp_max_c = f64::NEG_INFINITY;
    let mut wind_max_ms = 0.0_f64;
    let mut api_peak_forecast_mm = 0.0_f64;
    let mut api_peak_time = None;
    let mut saturation_peak_pct = 0.0_f64;
    let mut sat_peak_time = None;
    let mut zero_crossings_forecast = 0_u32;
    let mut current_dry_run = 0_u32;
    let mut max_dry_spell_hours = 0_u32;
    let mut rainy_hours_forecast = 0_u32;
    let mut sw_sum = 0.0_f64;
    let mut lw_sum = 0.0_f64;

    for i in t0_index..n {
        let p = series.precip_mm_h[i];
        let t = series.temp_c[i];
        let w = series.wind_ms[i];
        let api = series.api_mm[i];
        let sat = series.saturation_proxy_pct[i];

        if p > max_precip_1h_mm {
            max_precip_1h_mm = p;
            max_precip_1h_time = Some(series.time_iso[i].clone());
        }
        if t < temp_min_c {
            temp_min_c = t;
        }
        if t > temp_max_c {
            temp_max_c = t;
        }
        if w > wind_max_ms {
            wind_max_ms = w;
        }
        if api > api_peak_forecast_mm {
            api_peak_forecast_mm = api;
            api_peak_time = Some(series.time_iso[i].clone());
        }
        if sat > saturation_peak_pct {
            saturation_peak_pct = sat;
            sat_peak_time = Some(series.time_iso[i].clone());
        }
        if i > t0_index {
            let prev_t = series.temp_c[i - 1];
            if (prev_t <= 0.0 && t > 0.0) || (prev_t >= 0.0 && t < 0.0) {
                zero_crossings_forecast += 1;
            }
        }
        if p < 0.1 {
            current_dry_run += 1;
            if current_dry_run > max_dry_spell_hours {
                max_dry_spell_hours = current_dry_run;
            }
        } else {
            rainy_hours_forecast += 1;
            current_dry_run = 0;
        }
        sw_sum += series.sw_down_w_m2[i];
        lw_sum += series.lw_down_w_m2[i];
    }

    if !temp_min_c.is_finite() {
        temp_min_c = 0.0;
        temp_max_c = 0.0;
    }

    // Rolling 24-hour accumulated precipitation ending at forecast hour i
    let mut max_precip_24h_mm = 0.0_f64;
    let mut max_precip_24h_time = None;
    for i in t0_index..n {
        let win_start = i.saturating_sub(23);
        let sum24: f64 = series.precip_mm_h[win_start..=i].iter().sum();
        if sum24 > max_precip_24h_mm {
            max_precip_24h_mm = sum24;
            max_precip_24h_time = Some(series.time_iso[i].clone());
        }
    }

    let forecast_hours = n.saturating_sub(t0_index);
    let mean_sw = if forecast_hours > 0 {
        sw_sum / forecast_hours as f64
    } else {
        0.0
    };
    let mean_lw = if forecast_hours > 0 {
        lw_sum / forecast_hours as f64
    } else {
        0.0
    };
    let api_at_t0_mm = series.api_mm[t0_index];

    // Optional genuine CoLM-rs forecast diagnostics
    let has_colm = colm_outputs.is_some() && series.colm_rnof_mm_h.len() == n;
    let mut colm_runoff_total_mm = 0.0_f64;
    let mut colm_runoff_peak_mm_h = 0.0_f64;
    let mut colm_runoff_peak_time = None;
    let mut colm_runoff_max_24h_mm = 0.0_f64;
    let mut colm_soil_surf_peak_m3m3 = 0.0_f64;
    let mut colm_soil_sat_peak_pct = 0.0_f64;
    let mut colm_soil_sat_min_pct = f64::INFINITY;
    let mut colm_soil_sat_peak_time = None;
    let mut colm_scv_peak_mm = 0.0_f64;
    let mut colm_snowmelt_max_24h_mm = 0.0_f64;
    let mut colm_snowmelt_peak_time = None;
    let mut colm_tgrnd_crossings = 0_u32;

    if has_colm {
        for i in t0_index..n {
            let rnof = series.colm_rnof_mm_h[i];
            colm_runoff_total_mm += rnof;
            if rnof > colm_runoff_peak_mm_h {
                colm_runoff_peak_mm_h = rnof;
                colm_runoff_peak_time = Some(series.time_iso[i].clone());
            }
            let win_start = i.saturating_sub(23);
            let sum_r24: f64 = series.colm_rnof_mm_h[win_start..=i].iter().sum();
            if sum_r24 > colm_runoff_max_24h_mm {
                colm_runoff_max_24h_mm = sum_r24;
            }
            let surf = series.colm_h2osoi_surf_m3m3[i];
            if surf > colm_soil_surf_peak_m3m3 {
                colm_soil_surf_peak_m3m3 = surf;
            }
            let csat = series.colm_soil_sat_pct[i];
            if csat > colm_soil_sat_peak_pct {
                colm_soil_sat_peak_pct = csat;
                colm_soil_sat_peak_time = Some(series.time_iso[i].clone());
            }
            if csat < colm_soil_sat_min_pct {
                colm_soil_sat_min_pct = csat;
            }
            let scv = series.colm_scv_mm[i];
            if scv > colm_scv_peak_mm {
                colm_scv_peak_mm = scv;
            }
            if i >= 24 {
                let melt24 = (series.colm_scv_mm[i - 24] - scv).max(0.0);
                if melt24 > colm_snowmelt_max_24h_mm {
                    colm_snowmelt_max_24h_mm = melt24;
                    colm_snowmelt_peak_time = Some(series.time_iso[i].clone());
                }
            }
            if i > t0_index {
                let prev_tg = series.colm_t_grnd_c[i - 1];
                let tg = series.colm_t_grnd_c[i];
                if (prev_tg <= 0.0 && tg > 0.0) || (prev_tg >= 0.0 && tg < 0.0) {
                    colm_tgrnd_crossings += 1;
                }
            }
        }
    }
    if !colm_soil_sat_min_pct.is_finite() {
        colm_soil_sat_min_pct = 0.0;
    }

    // Flood & Flash Runoff hazard
    let mut flood_metric = if has_colm {
        max_precip_24h_mm
            .max(max_precip_1h_mm * 2.5)
            .max(colm_runoff_max_24h_mm * 2.0)
            .max(colm_runoff_peak_mm_h * 5.0)
    } else {
        max_precip_24h_mm.max(max_precip_1h_mm * 2.5)
    };
    if data.ensemble_member_count.is_some() {
        if data.prob_24h_ge50_pct.unwrap_or(0.0) >= 50.0 {
            flood_metric = flood_metric.max(50.0);
        } else if data.prob_24h_ge25_pct.unwrap_or(0.0) >= 50.0 {
            flood_metric = flood_metric.max(25.0);
        }
    }
    let flood_level = level_from_thresholds(flood_metric, 25.0, 50.0, 100.0);
    let flood_score = round1(((flood_metric / 100.0) * 100.0).clamp(0.0, 100.0));
    let mut flood_detail_zh = if has_colm {
        format!(
            "CoLM 模拟累计径流 {:.1} mm（峰值 f_rnof {:.2} mm/h），期间累计降水 {:.1} mm，最大 24h {:.1} mm。",
            colm_runoff_total_mm, colm_runoff_peak_mm_h, forecast_precip_total_mm, max_precip_24h_mm
        )
    } else {
        format!(
            "未来{forecast_days}天累计降水 {:.1} mm，最大 24h 过程 {:.1} mm，1h 峰值 {:.1} mm/h。",
            forecast_precip_total_mm, max_precip_24h_mm, max_precip_1h_mm
        )
    };
    let mut flood_detail_en = if has_colm {
        format!(
            "CoLM total runoff {:.1} mm (peak f_rnof {:.2} mm/h); {forecast_days}d precip {:.1} mm (max 24h {:.1} mm).",
            colm_runoff_total_mm, colm_runoff_peak_mm_h, forecast_precip_total_mm, max_precip_24h_mm
        )
    } else {
        format!(
            "Forecast {forecast_days}d total precip {:.1} mm; max 24h {:.1} mm, peak 1h {:.1} mm/h.",
            forecast_precip_total_mm, max_precip_24h_mm, max_precip_1h_mm
        )
    };
    if let (Some(m_cnt), Some((q10, q50, q90))) =
        (data.ensemble_member_count, data.total_precip_quantiles_mm)
    {
        let p25 = data.prob_24h_ge25_pct.unwrap_or(0.0);
        let p50 = data.prob_24h_ge50_pct.unwrap_or(0.0);
        flood_detail_zh.push_str(&format!(
            " {m_cnt}成员集合过程降水 P10–P90 = {q10:.1}–{q90:.1} mm（P50 {q50:.1} mm），24h≥25mm/≥50mm 概率 {p25:.0}% / {p50:.0}%。"
        ));
        flood_detail_en.push_str(&format!(
            " {m_cnt}-member event precip P10–P90 = {q10:.1}–{q90:.1} mm (P50 {q50:.1} mm); P(24h≥25mm)={p25:.0}%, P(≥50mm)={p50:.0}%."
        ));
    }
    let flood_hazard = HazardAssessment {
        id: "flood".to_string(),
        level: flood_level.to_string(),
        score: flood_score,
        peak_value: round2(if has_colm && colm_runoff_peak_mm_h > 0.0 {
            colm_runoff_peak_mm_h
        } else {
            max_precip_24h_mm
        }),
        unit: if has_colm && colm_runoff_peak_mm_h > 0.0 {
            "mm/h f_rnof".to_string()
        } else {
            "mm/24h".to_string()
        },
        peak_time: colm_runoff_peak_time
            .clone()
            .or_else(|| max_precip_24h_time.clone())
            .or_else(|| max_precip_1h_time.clone()),
        detail_zh: flood_detail_zh,
        detail_en: flood_detail_en,
    };

    // Landslide & Slope Saturation hazard
    let slide_metric = if has_colm {
        colm_soil_sat_peak_pct.max(saturation_peak_pct * 0.85)
    } else {
        saturation_peak_pct
    };
    let slide_level = level_from_thresholds(slide_metric, 55.0, 75.0, 88.0);
    let slide_score = round1(((slide_metric - 18.0) / 81.0 * 100.0).clamp(0.0, 100.0));
    let landslide_hazard = HazardAssessment {
        id: "landslide".to_string(),
        level: slide_level.to_string(),
        score: slide_score,
        peak_value: round1(if has_colm {
            colm_soil_sat_peak_pct
        } else {
            saturation_peak_pct
        }),
        unit: if has_colm {
            "% h2osoi/θs".to_string()
        } else {
            "% API-Sat".to_string()
        },
        peak_time: if has_colm {
            colm_soil_sat_peak_time
                .clone()
                .or(sat_peak_time)
                .or(api_peak_time)
        } else {
            sat_peak_time.or(api_peak_time)
        },
        detail_zh: if has_colm {
            format!(
                "CoLM 0–60 cm 根区峰值饱和度 {:.1}%（表层含水率峰值 {:.3} m³/m³），前期雨量指数 API₀ = {:.1} mm。",
                colm_soil_sat_peak_pct, colm_soil_surf_peak_m3m3, api_at_t0_mm
            )
        } else {
            format!(
                "起报时刻前期雨量指数 API = {:.1} mm，预报峰值饱和前兆 {:.1}%（峰值 API {:.1} mm）。",
                api_at_t0_mm, saturation_peak_pct, api_peak_forecast_mm
            )
        },
        detail_en: if has_colm {
            format!(
                "CoLM 0–60 cm peak saturation {:.1}% (0–10 cm peak {:.3} m3/m3); T0 API {:.1} mm.",
                colm_soil_sat_peak_pct, colm_soil_surf_peak_m3m3, api_at_t0_mm
            )
        } else {
            format!(
                "T0 Antecedent Precip Index {:.1} mm; forecast peak saturation proxy {:.1}% (API {:.1} mm).",
                api_at_t0_mm, saturation_peak_pct, api_peak_forecast_mm
            )
        },
    };

    // Snowmelt & Freeze-Thaw hazard
    let mut snowmelt_peak_temp = 0.0_f64;
    let mut snowmelt_peak_time = None;
    let mut cold_precip_hours = 0_u32;
    for i in t0_index..n {
        if series.temp_c[i] <= 2.0 && series.precip_mm_h[i] >= 0.2 {
            cold_precip_hours += 1;
        }
        if series.temp_c[i] > 0.0 && temp_min_c <= 0.0 && series.temp_c[i] > snowmelt_peak_temp {
            snowmelt_peak_temp = series.temp_c[i];
            snowmelt_peak_time = Some(series.time_iso[i].clone());
        }
    }
    let ft_crossings = if has_colm {
        zero_crossings_forecast.max(colm_tgrnd_crossings)
    } else {
        zero_crossings_forecast
    };
    let ft_metric =
        (ft_crossings as f64) + (cold_precip_hours as f64) * 0.5 + (colm_snowmelt_max_24h_mm * 0.8);
    let snow_level = level_from_thresholds(ft_metric, 6.0, 12.0, 20.0);
    let snow_score = round1(((ft_metric / 20.0) * 100.0).clamp(0.0, 100.0));
    let snowmelt_hazard = HazardAssessment {
        id: "snowmelt".to_string(),
        level: snow_level.to_string(),
        score: snow_score,
        peak_value: if has_colm && colm_snowmelt_max_24h_mm > 0.1 {
            round1(colm_snowmelt_max_24h_mm)
        } else {
            ft_crossings as f64
        },
        unit: if has_colm && colm_snowmelt_max_24h_mm > 0.1 {
            "mm/24h SWE".to_string()
        } else {
            "crossings".to_string()
        },
        peak_time: colm_snowmelt_peak_time.or(snowmelt_peak_time),
        detail_zh: if has_colm {
            format!(
                "CoLM 雪当量峰值 {:.1} mm（24h 最大消融 {:.1} mm），地表/气温 0℃ 冻融穿越 {} 次，最低气温 {:.1}℃。",
                colm_scv_peak_mm, colm_snowmelt_max_24h_mm, ft_crossings, temp_min_c
            )
        } else {
            format!(
                "0℃ 冻融穿越 {zero_crossings_forecast} 次，低温降水时段 {cold_precip_hours} h，最低气温 {:.1}℃。",
                temp_min_c
            )
        },
        detail_en: if has_colm {
            format!(
                "CoLM peak SWE {:.1} mm (max 24h melt {:.1} mm), {ft_crossings} 0C crossings, Tmin {:.1} C.",
                colm_scv_peak_mm, colm_snowmelt_max_24h_mm, temp_min_c
            )
        } else {
            format!(
                "{zero_crossings_forecast} freeze-thaw 0C crossings, {cold_precip_hours}h sub-2C precip, Tmin {:.1} C.",
                temp_min_c
            )
        },
    };

    // Soil Drought & Dry-Spell hazard
    let dry_days = (max_dry_spell_hours as f64) / 24.0;
    let low_soil_sat = has_colm && colm_soil_sat_min_pct < 28.0;
    let drought_level = if (forecast_precip_total_mm < 5.0 && dry_days >= 10.0)
        || (low_soil_sat && dry_days >= 7.0)
    {
        "danger"
    } else if (dry_days >= 7.0 && api_peak_forecast_mm < 15.0)
        || (has_colm && colm_soil_sat_min_pct < 34.0 && dry_days >= 5.0)
    {
        "warning"
    } else if dry_days >= 5.0 && forecast_precip_total_mm < 15.0 {
        "watch"
    } else {
        "normal"
    };
    let sat_deficit_pts = if has_colm {
        ((42.0 - colm_soil_sat_min_pct.min(42.0)) / 42.0) * 35.0
    } else {
        ((30.0 - api_at_t0_mm.min(30.0)) / 30.0) * 30.0
    };
    let drought_score = round1(((dry_days / 14.0) * 65.0 + sat_deficit_pts).clamp(0.0, 100.0));
    let drought_hazard = HazardAssessment {
        id: "drought".to_string(),
        level: drought_level.to_string(),
        score: drought_score,
        peak_value: round1(dry_days),
        unit: "days dry".to_string(),
        peak_time: None,
        detail_zh: if has_colm {
            format!(
                "最长无有效降水 {max_dry_spell_hours} h（{:.1} 天），CoLM 根区最低饱和度 {:.1}%，降水时数 {rainy_hours_forecast} h。",
                dry_days, colm_soil_sat_min_pct
            )
        } else {
            format!(
                "最长连续无有效降水 {max_dry_spell_hours} h（{:.1} 天），预报期内降水时数 {rainy_hours_forecast} h。",
                dry_days
            )
        },
        detail_en: if has_colm {
            format!(
                "Max dry spell {max_dry_spell_hours}h ({:.1} days); CoLM min root-zone sat {:.1}%; {rainy_hours_forecast} wet hours.",
                dry_days, colm_soil_sat_min_pct
            )
        } else {
            format!(
                "Max dry spell {max_dry_spell_hours}h ({:.1} days); {rainy_hours_forecast} wet hours across forecast.",
                dry_days
            )
        },
    };

    let mut risk_windows = detect_windows(
        &series,
        t0_index,
        "flood",
        "mm/h",
        &series.precip_mm_h,
        3.0,
        8.0,
        20.0,
        |s, e, peak, dur| {
            (
                format!("强降水过程 ({dur}h)：峰值 {peak:.1} mm/h ({s} ~ {e})"),
                format!("Heavy rain event ({dur}h): peak {peak:.1} mm/h ({s} ~ {e})"),
            )
        },
    );
    if has_colm {
        risk_windows.extend(detect_windows(
            &series,
            t0_index,
            "flood",
            "mm/h f_rnof",
            &series.colm_rnof_mm_h,
            0.5,
            2.0,
            5.0,
            |s, e, peak, dur| {
                (
                    format!("CoLM 强产流过程 ({dur}h)：峰值 {peak:.2} mm/h ({s} ~ {e})"),
                    format!("CoLM high runoff ({dur}h): peak {peak:.2} mm/h ({s} ~ {e})"),
                )
            },
        ));
    }
    let slide_series = if has_colm {
        &series.colm_soil_sat_pct
    } else {
        &series.saturation_proxy_pct
    };
    let slide_unit = if has_colm {
        "% h2osoi/θs"
    } else {
        "% API-Sat"
    };
    risk_windows.extend(detect_windows(
        &series,
        t0_index,
        "landslide",
        slide_unit,
        slide_series,
        55.0,
        75.0,
        88.0,
        |s, e, peak, dur| {
            (
                format!("坡体高饱和前兆窗口 ({dur}h)：峰值 {peak:.1}% ({s} ~ {e})"),
                format!("Elevated saturation precursor ({dur}h): peak {peak:.1}% ({s} ~ {e})"),
            )
        },
    ));
    risk_windows.truncate(12);

    let meta = colm_outputs.map(|c| &c.metadata);
    let summary = ForecastSummary {
        t0_index,
        t0_time: series.time_iso[t0_index].clone(),
        t0_epoch_s: series.epoch_s[t0_index],
        past_hours: t0_index,
        forecast_hours,
        past_precip_total_mm: round1(past_precip_total_mm),
        forecast_precip_total_mm: round1(forecast_precip_total_mm),
        max_precip_1h_mm: round2(max_precip_1h_mm),
        max_precip_1h_time,
        max_precip_24h_mm: round1(max_precip_24h_mm),
        max_precip_24h_time,
        temp_min_c: round1(temp_min_c),
        temp_max_c: round1(temp_max_c),
        wind_max_ms: round1(wind_max_ms),
        api_at_t0_mm: round1(api_at_t0_mm),
        api_peak_forecast_mm: round1(api_peak_forecast_mm),
        saturation_peak_pct: round1(if has_colm {
            colm_soil_sat_peak_pct.max(saturation_peak_pct)
        } else {
            saturation_peak_pct
        }),
        zero_crossings_forecast: ft_crossings,
        max_dry_spell_hours,
        rainy_hours_forecast,
        mean_sw_down_w_m2: round1(mean_sw),
        mean_lw_down_w_m2: round1(mean_lw),
        colm_executed: has_colm,
        colm_case_dir: meta.map(|m| m.case_dir.clone()),
        colm_runtime_ms: meta.map(|m| m.runtime_ms),
        colm_landtype: meta.map(|m| m.landtype),
        colm_runoff_scheme: meta.map(|m| m.runoff_scheme),
        colm_runoff_total_mm: round2(colm_runoff_total_mm),
        colm_runoff_peak_mm_h: round3(colm_runoff_peak_mm_h),
        colm_runoff_peak_time,
        colm_soil_surf_peak_m3m3: round3(colm_soil_surf_peak_m3m3),
        colm_soil_sat_peak_pct: round1(colm_soil_sat_peak_pct),
        colm_soil_sat_peak_time,
        colm_scv_peak_mm: round1(colm_scv_peak_mm),
        colm_snowmelt_max_24h_mm: round1(colm_snowmelt_max_24h_mm),
        hydro_coupled: false,
        routed_discharge_peak_m3s: 0.0,
        routed_discharge_peak_time: None,
        min_slope_fos: None,
        min_slope_fos_time: None,
        ensemble_member_count: data.ensemble_member_count,
        forecast_precip_p10_mm: data.total_precip_quantiles_mm.map(|v| round1(v.0)),
        forecast_precip_p50_mm: data.total_precip_quantiles_mm.map(|v| round1(v.1)),
        forecast_precip_p90_mm: data.total_precip_quantiles_mm.map(|v| round1(v.2)),
        prob_24h_ge25_pct: data.prob_24h_ge25_pct.map(round1),
        prob_24h_ge50_pct: data.prob_24h_ge50_pct.map(round1),
    };

    Ok(ForecastReport {
        site_name: site_name.to_string(),
        source_id: source_id.to_string(),
        source_label: source_label.to_string(),
        latitude,
        longitude,
        past_days,
        forecast_days,
        generated_at_iso: format_utc_now(),
        forcing_nc_path: forcing_nc_path.to_string(),
        summary,
        hazards: vec![
            flood_hazard,
            landslide_hazard,
            snowmelt_hazard,
            drought_hazard,
        ],
        risk_windows,
        series,
        regional: None,
    })
}

fn risk_rank(level: &str) -> u8 {
    match level {
        "danger" => 3,
        "warning" => 2,
        "watch" => 1,
        _ => 0,
    }
}

fn level_from_score(score: f64) -> &'static str {
    if score >= 85.0 {
        "danger"
    } else if score >= 55.0 {
        "warning"
    } else if score >= 28.0 {
        "watch"
    } else {
        "normal"
    }
}

/// Apply single-point 1-cell runoff routing discharge (m^3/s) over a representative
/// 0.25 deg grid patch (~625 km^2) when `CoLM-Hydro` coupled mode is chosen on a single site.
pub fn apply_point_hydro_coupling(report: &mut ForecastReport) {
    let n = report.series.epoch_s.len();
    if n == 0 {
        return;
    }
    let cell_area_m2 = 625.0_f64 * 1_000_000.0 * report.latitude.to_radians().cos().abs().max(0.2);
    let reach_len_m = cell_area_m2.sqrt();
    let lag_k_s = (reach_len_m / 1.5).max(300.0);
    let dt_s = 3600.0;
    let alpha = (-dt_s / lag_k_s).exp();
    let has_colm = report.series.colm_rnof_mm_h.len() == n;

    let mut q_series = Vec::with_capacity(n);
    let mut storage = 0.0_f64;
    let mut q_peak = 0.0_f64;
    let mut q_peak_time = None;
    let t0 = report.summary.t0_index.min(n);

    for t in 0..n {
        let rnof = if has_colm {
            report.series.colm_rnof_mm_h[t].max(0.0)
        } else {
            report.series.runoff_proxy_mm_h[t].max(0.0)
        };
        let q_in = rnof * 1e-3 * cell_area_m2 / dt_s;
        let q_out = if t == 0 {
            storage = lag_k_s * q_in;
            q_in
        } else {
            let next_s = alpha * storage + (1.0 - alpha) * lag_k_s * q_in;
            let r = (q_in - (next_s - storage) / dt_s).max(0.0);
            storage = next_s;
            r
        };
        let q_round = round2(q_out);
        q_series.push(q_round);
        if t >= t0 && q_round > q_peak {
            q_peak = q_round;
            q_peak_time = Some(report.series.time_iso[t].clone());
        }
    }

    report.series.routed_discharge_m3s = q_series;
    report.series.min_slope_fos = vec![5.0; n];
    report.summary.hydro_coupled = true;
    report.summary.routed_discharge_peak_m3s = round2(q_peak);
    report.summary.routed_discharge_peak_time = q_peak_time;
    report.summary.min_slope_fos = Some(5.0);
    report.summary.min_slope_fos_time = report.summary.colm_soil_sat_peak_time.clone();
    if let Some(flood) = report.hazards.iter_mut().find(|h| h.id == "flood") {
        flood.detail_zh.push_str(&format!(
            " CoLM-Hydro 单格点演算峰值流量 {:.1} m³/s（邻域二维汇流需切换至区域/流域模式）。",
            q_peak
        ));
        flood.detail_en.push_str(&format!(
            " CoLM-Hydro single-cell routed peak {:.1} m3/s (switch to BBox/Watershed for full 2D D8 routing).",
            q_peak
        ));
    }
}

/// Build a complete regional / catchment ForecastReport with domain-mean curves
/// plus per-grid-cell CoLM physical risk diagnostics & hotspot detection.
#[allow(clippy::too_many_arguments)]
pub fn build_regional_forecast_report(
    grid: &RegionalHourlyGrid,
    site_name: &str,
    source_id: &str,
    source_label: &str,
    past_days: u32,
    forecast_days: u32,
    forcing_nc_path: &str,
    regional_colm: Option<&RegionalColmOutputs>,
) -> Result<ForecastReport> {
    build_regional_forecast_report_with_options(
        grid,
        site_name,
        source_id,
        source_label,
        past_days,
        forecast_days,
        forcing_nc_path,
        regional_colm,
        false,
    )
}

/// Build a regional / catchment ForecastReport with optional 2D CoLM-Hydro D8 channel
/// routing and distributed infinite-slope stability (`FoS`) coupling.
#[allow(clippy::too_many_arguments)]
pub fn build_regional_forecast_report_with_options(
    grid: &RegionalHourlyGrid,
    site_name: &str,
    source_id: &str,
    source_label: &str,
    past_days: u32,
    forecast_days: u32,
    forcing_nc_path: &str,
    regional_colm: Option<&RegionalColmOutputs>,
    hydro_coupled: bool,
) -> Result<ForecastReport> {
    let mean_hourly = grid.domain_mean_hourly()?;
    let (center_lat, center_lon) = grid.spec.bbox.center();
    let domain_colm = regional_colm.map(|r| &r.domain_mean);

    let mut report = build_forecast_report_with_model(
        &mean_hourly,
        site_name,
        source_id,
        source_label,
        round3(center_lat),
        round3(center_lon),
        past_days,
        forecast_days,
        forcing_nc_path,
        domain_colm,
    )?;

    let hydro_sol = if hydro_coupled {
        Some(crate::hydro_routing::solve_regional_hydro_coupling(
            grid,
            regional_colm,
            report.summary.t0_index,
        ))
    } else {
        None
    };

    let nx = grid.nx();
    let active_cells = grid.spec.active_cells();
    let n_active_f = (active_cells.len().max(1)) as f64;
    let avg_cell_area_km2 = (grid.spec.active_area_km2() / n_active_f).max(1.0);
    let mut cell_summaries = Vec::with_capacity(active_cells.len());
    let mut at_risk_count = 0usize;
    let mut hotspot_idx = 0usize;
    let mut hotspot_score = -1.0_f64;

    for &(iy, ix, lat, lon) in &active_cells {
        let flat_idx = iy * nx + ix;
        let hourly = grid.cell_data[flat_idx]
            .as_ref()
            .expect("active cell has hourly data");
        let cell_colm = regional_colm.and_then(|rc| rc.cell_outputs[flat_idx].as_ref());
        let cell_report = build_forecast_report_with_model(
            hourly,
            &format!("{site_name}_{iy}_{ix}"),
            source_id,
            source_label,
            lat,
            lon,
            past_days,
            forecast_days,
            forcing_nc_path,
            cell_colm,
        )?;

        let score_of = |id: &str| -> f64 {
            cell_report
                .hazards
                .iter()
                .find(|h| h.id == id)
                .map(|h| h.score)
                .unwrap_or(0.0)
        };
        let mut flood_score = score_of("flood");
        let mut landslide_score = score_of("landslide");
        let snowmelt_score = score_of("snowmelt");
        let drought_score = score_of("drought");

        let (
            slope_deg,
            drainage_area_km2,
            routed_discharge_peak_m3s,
            slope_fos_min,
            flow_to_iy,
            flow_to_ix,
        ) = if let Some(ref sol) = hydro_sol {
            let slp = round2(sol.slopes_deg[flat_idx]);
            let da = round1(sol.drainage_area_km2[flat_idx]);
            let q_pk = round2(sol.routed_discharge_peak_m3s[flat_idx]);
            let fos = round2(sol.slope_fos_min[flat_idx]);
            let to_iy = sol.flow_to_iy[flat_idx];
            let to_ix = sol.flow_to_ix[flat_idx];

            let norm_area = (avg_cell_area_km2 * da.max(avg_cell_area_km2))
                .sqrt()
                .max(1.0);
            let q_eq_mm_h = (q_pk * 3.6) / norm_area;
            let routed_flood_score = (q_eq_mm_h * 18.0).clamp(0.0, 100.0);
            flood_score = flood_score.max(round1(routed_flood_score));

            if fos < 2.0 {
                let fos_slide_score = ((2.0 - fos) / 0.9 * 100.0).clamp(0.0, 100.0);
                landslide_score = landslide_score.max(round1(fos_slide_score));
            }
            (slp, da, q_pk, fos, to_iy, to_ix)
        } else {
            (0.0, 0.0, 0.0, 5.0, None, None)
        };

        let overall_score = flood_score
            .max(landslide_score)
            .max(snowmelt_score)
            .max(drought_score);
        let base_level = cell_report
            .hazards
            .iter()
            .max_by_key(|h| (risk_rank(&h.level), (h.score * 10.0) as i64))
            .map(|h| h.level.as_str())
            .unwrap_or("normal");
        let coupled_level = level_from_score(overall_score);
        let overall_level = if risk_rank(coupled_level) > risk_rank(base_level) {
            coupled_level.to_string()
        } else {
            base_level.to_string()
        };

        if risk_rank(&overall_level) >= 1 {
            at_risk_count += 1;
        }

        if overall_score > hotspot_score {
            hotspot_score = overall_score;
            hotspot_idx = cell_summaries.len();
        }

        let cell_runoff_series: Vec<f64> =
            if cell_report.summary.colm_executed && !cell_report.series.colm_rnof_mm_h.is_empty() {
                cell_report.series.colm_rnof_mm_h.clone()
            } else {
                cell_report.series.runoff_proxy_mm_h.clone()
            };
        let cell_sat_series: Vec<f64> = if cell_report.summary.colm_executed
            && !cell_report.series.colm_soil_sat_pct.is_empty()
        {
            cell_report.series.colm_soil_sat_pct.clone()
        } else {
            cell_report.series.saturation_proxy_pct.clone()
        };
        let cell_routed_series: Vec<f64> = if let Some(ref sol) = hydro_sol {
            sol.cell_routed_discharge_m3s
                .get(flat_idx)
                .map(|v| v.iter().map(|&q| round2(q)).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let cell_fos_series: Vec<f64> = if let Some(ref sol) = hydro_sol {
            let raw_slope = sol.slopes_deg[flat_idx];
            cell_sat_series
                .iter()
                .map(|&sat| {
                    round2(crate::hydro_routing::compute_infinite_slope_fos(
                        raw_slope, sat,
                    ))
                })
                .collect()
        } else {
            Vec::new()
        };

        let mut cell_hazards = cell_report.hazards.clone();
        if hydro_sol.is_some() {
            if let Some(flood_h) = cell_hazards.iter_mut().find(|h| h.id == "flood") {
                flood_h.score = round1(flood_score);
                let lvl = level_from_score(flood_h.score);
                if risk_rank(lvl) > risk_rank(&flood_h.level) {
                    flood_h.level = lvl.to_string();
                }
            }
            if let Some(slide_h) = cell_hazards.iter_mut().find(|h| h.id == "landslide") {
                slide_h.score = round1(landslide_score);
                let lvl = level_from_score(slide_h.score);
                if risk_rank(lvl) > risk_rank(&slide_h.level) {
                    slide_h.level = lvl.to_string();
                }
            }
        }

        let cell_series_src = cell_report.series;
        cell_summaries.push(RegionalCellSummary {
            iy,
            ix,
            lat: round3(lat),
            lon: round3(lon),
            elevation_m: hourly.elevation_m.map(round1),
            forecast_precip_total_mm: cell_report.summary.forecast_precip_total_mm,
            max_precip_1h_mm: cell_report.summary.max_precip_1h_mm,
            colm_runoff_total_mm: cell_report.summary.colm_runoff_total_mm,
            colm_runoff_peak_mm_h: cell_report.summary.colm_runoff_peak_mm_h,
            soil_sat_peak_pct: cell_report.summary.saturation_peak_pct,
            colm_scv_peak_mm: cell_report.summary.colm_scv_peak_mm,
            overall_level,
            overall_score: round1(overall_score),
            flood_score: round1(flood_score),
            landslide_score: round1(landslide_score),
            snowmelt_score: round1(snowmelt_score),
            drought_score: round1(drought_score),
            slope_deg,
            drainage_area_km2,
            routed_discharge_peak_m3s,
            slope_fos_min,
            flow_to_iy,
            flow_to_ix,
            ensemble_precip_p10_mm: hourly.total_precip_quantiles_mm.map(|v| round1(v.0)),
            ensemble_precip_p50_mm: hourly.total_precip_quantiles_mm.map(|v| round1(v.1)),
            ensemble_precip_p90_mm: hourly.total_precip_quantiles_mm.map(|v| round1(v.2)),
            prob_24h_ge25_pct: hourly.prob_24h_ge25_pct.map(round1),
            prob_24h_ge50_pct: hourly.prob_24h_ge50_pct.map(round1),
            landtype: cell_report.summary.colm_landtype,
            hazards: cell_hazards,
            cell_series: Some(RegionalCellSeries {
                precip_mm_h: cell_series_src.precip_mm_h,
                runoff_mm_h: cell_runoff_series,
                soil_sat_pct: cell_sat_series,
                routed_discharge_m3s: cell_routed_series,
                temp_c: cell_series_src.temp_c,
                dewpoint_c: cell_series_src.dewpoint_c,
                rh_pct: cell_series_src.rh_pct,
                wind_ms: cell_series_src.wind_ms,
                wind_dir_deg: cell_series_src.wind_dir_deg,
                psurf_hpa: cell_series_src.psurf_hpa,
                sw_down_w_m2: cell_series_src.sw_down_w_m2,
                lw_down_w_m2: cell_series_src.lw_down_w_m2,
                cloud_pct: cell_series_src.cloud_pct,
                api_mm: cell_series_src.api_mm,
                colm_rsur_mm_h: cell_series_src.colm_rsur_mm_h,
                colm_rsub_mm_h: cell_series_src.colm_rsub_mm_h,
                colm_qinfl_mm_h: cell_series_src.colm_qinfl_mm_h,
                colm_h2osoi_surf_m3m3: cell_series_src.colm_h2osoi_surf_m3m3,
                colm_h2osoi_root_m3m3: cell_series_src.colm_h2osoi_root_m3m3,
                colm_scv_mm: cell_series_src.colm_scv_mm,
                colm_snowdp_m: cell_series_src.colm_snowdp_m,
                colm_t_grnd_c: cell_series_src.colm_t_grnd_c,
                colm_lfevpa_w_m2: cell_series_src.colm_lfevpa_w_m2,
                colm_fsena_w_m2: cell_series_src.colm_fsena_w_m2,
                colm_rnet_w_m2: cell_series_src.colm_rnet_w_m2,
                colm_etr_mm_h: cell_series_src.colm_etr_mm_h,
                slope_fos: cell_fos_series,
                precip_p10_mm_h: cell_series_src.precip_p10_mm_h,
                precip_p50_mm_h: cell_series_src.precip_p50_mm_h,
                precip_p90_mm_h: cell_series_src.precip_p90_mm_h,
                precip_prob_ge3_pct: cell_series_src.precip_prob_ge3_pct,
                precip_prob_ge10_pct: cell_series_src.precip_prob_ge10_pct,
                soil_layer_depths_cm: cell_series_src.soil_layer_depths_cm,
                soil_moisture_layers_m3m3: cell_series_src.soil_moisture_layers_m3m3,
                soil_temp_layers_c: cell_series_src.soil_temp_layers_c,
            }),
        });
    }

    let n_active = cell_summaries.len().max(1);
    let hotspot = &cell_summaries[hotspot_idx];
    let area_at_risk_pct = round1((at_risk_count as f64) / (n_active as f64) * 100.0);

    let (outlet_lat, outlet_lon, outlet_discharge_peak_m3s, min_slope_fos) = if let Some(ref sol) =
        hydro_sol
    {
        let outlet_peak_q = round2(sol.outlet_discharge_peak_m3s);
        let domain_min_fos = round2(sol.min_slope_fos);
        let q_peak_time = sol
            .outlet_discharge_peak_time_idx
            .and_then(|idx| report.series.time_iso.get(idx).cloned());
        let fos_min_time = sol
            .min_slope_fos_time_idx
            .and_then(|idx| report.series.time_iso.get(idx).cloned());

        report.series.routed_discharge_m3s = sol
            .outlet_discharge_m3s
            .iter()
            .map(|&v| round2(v))
            .collect();
        report.series.min_slope_fos = sol
            .domain_min_slope_fos
            .iter()
            .map(|&v| round2(v))
            .collect();
        report.summary.hydro_coupled = true;
        report.summary.routed_discharge_peak_m3s = outlet_peak_q;
        report.summary.routed_discharge_peak_time = q_peak_time.clone();
        report.summary.min_slope_fos = Some(domain_min_fos);
        report.summary.min_slope_fos_time = fos_min_time.clone();

        let max_cell_flood = cell_summaries
            .iter()
            .map(|c| c.flood_score)
            .fold(0.0_f64, f64::max);
        let max_cell_slide = cell_summaries
            .iter()
            .map(|c| c.landslide_score)
            .fold(0.0_f64, f64::max);

        if let Some(flood) = report.hazards.iter_mut().find(|h| h.id == "flood") {
            if max_cell_flood > flood.score {
                flood.score = round1(max_cell_flood);
                let lvl = level_from_score(flood.score);
                if risk_rank(lvl) > risk_rank(&flood.level) {
                    flood.level = lvl.to_string();
                }
            }
            flood.detail_zh.push_str(&format!(
                " CoLM-Hydro D8 汇流出口 ({:.2}°N, {:.2}°E) 峰值流量 {:.1} m³/s。",
                sol.outlet_lat, sol.outlet_lon, outlet_peak_q
            ));
            flood.detail_en.push_str(&format!(
                " CoLM-Hydro D8 outlet ({:.2}N, {:.2}E) peak Q {:.1} m3/s.",
                sol.outlet_lat, sol.outlet_lon, outlet_peak_q
            ));
        }
        if let Some(slide) = report.hazards.iter_mut().find(|h| h.id == "landslide") {
            if max_cell_slide > slide.score {
                slide.score = round1(max_cell_slide);
                let lvl = level_from_score(slide.score);
                if risk_rank(lvl) > risk_rank(&slide.level) {
                    slide.level = lvl.to_string();
                }
            }
            slide.detail_zh.push_str(&format!(
                " 分布式无限边坡安全系数最低 FoS = {:.2}。",
                domain_min_fos
            ));
            slide.detail_en.push_str(&format!(
                " Distributed infinite-slope minimum FoS = {:.2}.",
                domain_min_fos
            ));
        }

        if domain_min_fos <= 1.35 {
            let instability_curve: Vec<f64> = report
                .series
                .min_slope_fos
                .iter()
                .map(|&f| (2.0 - f).max(0.0))
                .collect();
            let mut fos_windows = detect_windows(
                &report.series,
                report.summary.t0_index,
                "landslide",
                "FoS",
                &instability_curve,
                0.45, // FoS <= 1.55
                0.65, // FoS <= 1.35
                0.95, // FoS <= 1.05
                |s, e, peak, dur| {
                    let min_f = (2.0 - peak).max(0.4);
                    (
                        format!("边坡稳定安全系数降至 FoS {min_f:.2} ({dur}h 失稳窗口：{s} ~ {e})"),
                        format!(
                            "Infinite-slope FoS drops to {min_f:.2} ({dur}h window: {s} ~ {e})"
                        ),
                    )
                },
            );
            report.risk_windows.append(&mut fos_windows);
            report.risk_windows.truncate(12);
        }

        (
            Some(round3(sol.outlet_lat)),
            Some(round3(sol.outlet_lon)),
            outlet_peak_q,
            Some(domain_min_fos),
        )
    } else {
        (None, None, 0.0, None)
    };

    let max_prob_24h_ge25_pct = cell_summaries
        .iter()
        .filter_map(|c| c.prob_24h_ge25_pct)
        .fold(None, |acc: Option<f64>, v| {
            Some(acc.map_or(v, |a| a.max(v)))
        });
    let max_prob_24h_ge50_pct = cell_summaries
        .iter()
        .filter_map(|c| c.prob_24h_ge50_pct)
        .fold(None, |acc: Option<f64>, v| {
            Some(acc.map_or(v, |a| a.max(v)))
        });

    report.regional = Some(RegionalSummary {
        spatial_mode: grid.spec.mode.as_str().to_string(),
        bbox: [
            round3(grid.spec.bbox.south),
            round3(grid.spec.bbox.west),
            round3(grid.spec.bbox.north),
            round3(grid.spec.bbox.east),
        ],
        step_deg: grid.spec.step_deg,
        ny: grid.ny(),
        nx,
        active_cells: grid.spec.active_count(),
        area_km2: round1(grid.spec.active_area_km2()),
        area_at_risk_pct,
        hotspot_lat: hotspot.lat,
        hotspot_lon: hotspot.lon,
        hotspot_level: hotspot.overall_level.clone(),
        hotspot_score: hotspot.overall_score,
        polygon: grid.spec.polygon.clone(),
        hydro_coupled,
        outlet_lat,
        outlet_lon,
        outlet_discharge_peak_m3s,
        min_slope_fos,
        max_prob_24h_ge25_pct,
        max_prob_24h_ge50_pct,
        cells: cell_summaries,
    });

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_hourly(hours: usize, storm_hour: usize, storm_mm: f64) -> HourlyData {
        let mut time = Vec::with_capacity(hours);
        let mut temp = Vec::with_capacity(hours);
        let mut dew = Vec::with_capacity(hours);
        let mut p = Vec::with_capacity(hours);
        let mut rain = Vec::with_capacity(hours);
        let mut wind = Vec::with_capacity(hours);
        let mut sw = Vec::with_capacity(hours);
        let mut cld = Vec::with_capacity(hours);

        for h in 0..hours {
            let day = 1 + (h / 24);
            let hr = h % 24;
            time.push(format!("2026-11-{day:02}T{hr:02}:00"));
            // Crosses 0 C diurnally
            let t = -1.0 + 5.0 * ((hr as f64) / 24.0 * std::f64::consts::PI).sin();
            temp.push(Some(t));
            dew.push(Some(t - 3.0));
            p.push(Some(1010.0));
            rain.push(Some(if h >= storm_hour && h < storm_hour + 4 {
                storm_mm
            } else {
                0.0
            }));
            wind.push(Some(4.0));
            sw.push(Some(if (6..=18).contains(&hr) { 350.0 } else { 0.0 }));
            cld.push(Some(40.0));
        }

        HourlyData {
            time,
            temperature_2m: temp,
            dew_point_2m: dew,
            surface_pressure: p,
            precipitation: rain,
            wind_speed_10m: wind,
            shortwave_radiation: sw,
            cloud_cover: cld,
            ..Default::default()
        }
    }

    #[test]
    fn builds_report_with_t0_split_and_hazard_windows() {
        // 5 past days (120h) + 5 forecast days (120h) = 240h; heavy storm at hour 140
        let data = synthetic_hourly(240, 140, 15.0);
        let report = build_forecast_report(
            &data,
            "CN-Cng",
            "ecmwf_ifs025",
            "ECMWF IFS 0.25°",
            41.79,
            115.75,
            5,
            5,
            "out/forecast/CN-Cng.nc",
        )
        .expect("report succeeds");

        assert!(!report.summary.colm_executed);
        assert_eq!(report.summary.t0_index, 120);
        assert_eq!(report.summary.forecast_hours, 120);
        assert!((report.summary.forecast_precip_total_mm - 60.0).abs() < 0.2);
        assert!(report.summary.zero_crossings_forecast > 0);
        let flood = report.hazards.iter().find(|h| h.id == "flood").unwrap();
        assert_eq!(flood.level, "warning");
        assert!(!report.risk_windows.is_empty());
        let json = serde_json::to_string(&report).expect("json serializes cleanly");
        assert!(json.contains("\"saturation_proxy_pct\""));
    }

    #[test]
    fn builds_report_with_colm_outputs_drives_runoff_and_soil_hazards() {
        let data = synthetic_hourly(72, 48, 2.0);
        let n = data.time.len();
        let mut rnof = vec![0.05; n];
        rnof[50] = 6.2;
        let mut soil_sat = vec![35.0; n];
        soil_sat[52] = 89.5;
        soil_sat[53] = 89.0;
        let colm = ColmHourlyOutputs {
            metadata: crate::model_run::ColmRunMetadata {
                case_dir: "/tmp/case".into(),
                case_name: "CN-Cng".into(),
                runtime_ms: 420,
                landtype: 10,
                runoff_scheme: 3,
                init_mode: "warm_spinup".into(),
                history_files: vec!["hist.nc".into()],
                matched_steps: n,
            },
            rsur_mm_h: rnof.clone(),
            rsub_mm_h: vec![0.01; n],
            rnof_mm_h: rnof,
            qinfl_mm_h: vec![0.4; n],
            h2osoi_surf_m3m3: vec![0.35; n],
            h2osoi_root_m3m3: vec![0.40; n],
            soil_sat_pct: soil_sat,
            scv_mm: vec![0.0; n],
            snowdp_m: vec![0.0; n],
            t_grnd_c: vec![2.0; n],
            lfevpa_w_m2: vec![20.0; n],
            fsena_w_m2: vec![15.0; n],
            rnet_w_m2: vec![50.0; n],
            etr_mm_h: vec![0.02; n],
            soil_liq_layers_m3m3: vec![],
            soil_temp_layers_c: vec![],
        };
        let report = build_forecast_report_with_model(
            &data,
            "CN-Cng",
            "ecmwf_ifs025",
            "ECMWF IFS 0.25°",
            41.79,
            115.75,
            1,
            2,
            "out/forecast/CN-Cng.nc",
            Some(&colm),
        )
        .expect("report with CoLM outputs succeeds");

        assert!(report.summary.colm_executed);
        assert_eq!(report.summary.colm_runtime_ms, Some(420));
        assert!((report.summary.colm_runoff_peak_mm_h - 6.2).abs() < 1e-3);
        let landslide = report.hazards.iter().find(|h| h.id == "landslide").unwrap();
        assert_eq!(landslide.level, "danger");
        assert!(landslide.detail_zh.contains("CoLM 0–60 cm"));
    }

    #[test]
    fn builds_regional_report_with_hotspot_detection_and_area_metrics() {
        let bbox = crate::region::BoundingBox::validated(29.0, 116.0, 29.5, 116.5).unwrap();
        let spec = crate::region::RegionalGridSpec::build(
            crate::region::SpatialDomainKind::Bbox,
            bbox,
            Some(0.25),
            None,
        )
        .unwrap();

        let n_active = spec.active_count();
        let mut active_series = Vec::with_capacity(n_active);
        for i in 0..n_active {
            // Give cell 4 high rainfall
            let rain_storm = if i == 4 { 25.0 } else { 1.0 };
            active_series.push(synthetic_hourly(48, 26, rain_storm));
        }
        let grid =
            crate::region::RegionalHourlyGrid::from_active_series(spec, active_series).unwrap();
        let report = build_regional_forecast_report(
            &grid,
            "Poyang_Basin",
            "ecmwf_ifs025",
            "ECMWF IFS 0.25°",
            1,
            1,
            "out/poyang.nc",
            None,
        )
        .expect("regional report succeeds");

        let reg = report.regional.expect("has regional summary");
        assert_eq!(reg.active_cells, 9);
        assert_eq!(reg.cells.len(), 9);
        assert!(reg.area_km2 > 0.0);
        assert!(reg.area_at_risk_pct > 0.0);
        // Cell 4 with 25 mm/h rain storm should be detected as regional hotspot
        assert_eq!(reg.hotspot_score, reg.cells[4].overall_score);
        assert!(reg.cells[4].forecast_precip_total_mm > 80.0);
        assert!(!reg.hydro_coupled);
    }

    #[test]
    fn builds_hydro_coupled_regional_report_with_d8_routing_and_fos() {
        let bbox = crate::region::BoundingBox::validated(33.25, 104.0, 33.75, 104.5).unwrap();
        let spec = crate::region::RegionalGridSpec::build(
            crate::region::SpatialDomainKind::Bbox,
            bbox,
            Some(0.25),
            None,
        )
        .unwrap();

        let elevs = [
            900.0, 1200.0, 1500.0, 1400.0, 1750.0, 2100.0, 2000.0, 2400.0, 2800.0,
        ];
        let mut active_series = Vec::with_capacity(elevs.len());
        for &el in &elevs {
            let mut h = synthetic_hourly(72, 48, 22.0);
            h.elevation_m = Some(el);
            active_series.push(h);
        }
        let grid =
            crate::region::RegionalHourlyGrid::from_active_series(spec, active_series).unwrap();
        let report = build_regional_forecast_report_with_options(
            &grid,
            "CN-Zq-Basin",
            "ecmwf_ifs025",
            "ECMWF IFS 0.25°",
            1,
            2,
            "out/zq.nc",
            None,
            true,
        )
        .expect("hydro-coupled regional report succeeds");

        assert!(report.summary.hydro_coupled);
        assert!(report.summary.routed_discharge_peak_m3s > 0.0);
        assert!(report.summary.min_slope_fos.unwrap() < 2.2);
        assert_eq!(report.series.routed_discharge_m3s.len(), 72);
        assert_eq!(report.series.min_slope_fos.len(), 72);

        let reg = report.regional.expect("regional summary present");
        assert!(reg.hydro_coupled);
        assert!(reg.outlet_lat.is_some() && reg.outlet_lon.is_some());
        assert!(reg.outlet_discharge_peak_m3s > 0.0);
        // Outlet cell 0 has accumulated drainage area > cell area and no downstream neighbor
        assert!(reg.cells[0].drainage_area_km2 > reg.cells[8].drainage_area_km2 * 3.0);
        assert_eq!(reg.cells[0].flow_to_iy, None);
        assert_eq!(reg.cells[0].flow_to_ix, None);
        assert!(reg.cells[8].flow_to_iy.is_some() && reg.cells[8].flow_to_ix.is_some());
        assert!(reg.cells[8].slope_deg > 1.0);
        let outlet_cs = reg.cells[0]
            .cell_series
            .as_ref()
            .expect("outlet cell_series populated");
        assert_eq!(outlet_cs.precip_mm_h.len(), 72);
        assert_eq!(outlet_cs.runoff_mm_h.len(), 72);
        assert_eq!(outlet_cs.soil_sat_pct.len(), 72);
        assert_eq!(
            outlet_cs.routed_discharge_m3s,
            report.series.routed_discharge_m3s
        );
    }

    #[test]
    fn builds_probabilistic_ensemble_report_with_quantile_bands_and_regional_prob() {
        let json = r#"{
            "elevation": 1200.0,
            "hourly": {
                "time": ["2026-11-12T00:00", "2026-11-12T01:00", "2026-11-12T02:00"],
                "temperature_2m": [5.0, 6.0, 7.0],
                "temperature_2m_member01": [6.0, 7.0, 8.0],
                "temperature_2m_member02": [7.0, 8.0, 9.0],
                "dew_point_2m": [2.0, 3.0, 4.0],
                "surface_pressure": [880.0, 881.0, 882.0],
                "precipitation": [0.0, 0.0, 1.0],
                "precipitation_member01": [0.0, 5.0, 10.0],
                "precipitation_member02": [10.0, 20.0, 30.0],
                "wind_speed_10m": [2.0, 3.0, 4.0],
                "shortwave_radiation": [0.0, 100.0, 250.0],
                "cloud_cover": [30.0, 70.0, 90.0]
            }
        }"#;
        let h0 = crate::ifs_ens::parse_ifs_ens_response(json, 0).unwrap();
        let mut h1 = h0.clone();
        h1.prob_24h_ge25_pct = Some(66.7);

        let report = build_forecast_report(
            &h0,
            "CN-Ens",
            "ecmwf_ifs_ens",
            "ECMWF IFS-ENS 51-Member Ensemble",
            33.5,
            104.25,
            0,
            1,
            "out/ens.nc",
        )
        .unwrap();
        assert_eq!(report.summary.ensemble_member_count, Some(3));
        assert!(
            report.summary.forecast_precip_p10_mm.unwrap()
                < report.summary.forecast_precip_p90_mm.unwrap()
        );
        assert_eq!(report.series.precip_p10_mm_h.len(), 3);
        assert_eq!(report.series.precip_p90_mm_h.len(), 3);
        assert!(report.hazards[0].detail_zh.contains("P10–P90"));

        let bbox = crate::region::BoundingBox::validated(33.25, 104.0, 33.5, 104.25).unwrap();
        let spec = crate::region::RegionalGridSpec::build(
            crate::region::SpatialDomainKind::Bbox,
            bbox,
            Some(0.25),
            None,
        )
        .unwrap();
        let grid = crate::region::RegionalHourlyGrid::from_active_series(
            spec,
            vec![h0.clone(), h0.clone(), h0, h1],
        )
        .unwrap();
        let reg_report = build_regional_forecast_report_with_options(
            &grid,
            "CN-Ens-Reg",
            "ecmwf_ifs_ens",
            "ECMWF IFS-ENS",
            0,
            1,
            "out/ens_reg.nc",
            None,
            false,
        )
        .unwrap();
        assert_eq!(reg_report.summary.ensemble_member_count, Some(3));
        let reg = reg_report.regional.unwrap();
        assert!((reg.max_prob_24h_ge25_pct.unwrap() - 66.7).abs() < 1e-6);
        let first_cell = &reg.cells[0];
        assert_eq!(first_cell.hazards.len(), 4);
        let cs = first_cell.cell_series.as_ref().unwrap();
        assert_eq!(cs.temp_c.len(), 3);
        assert_eq!(cs.rh_pct.len(), 3);
        assert_eq!(cs.wind_ms.len(), 3);
        assert_eq!(cs.api_mm.len(), 3);
        assert_eq!(cs.precip_p10_mm_h.len(), 3);
        assert_eq!(cs.precip_p90_mm_h.len(), 3);
    }

    #[test]
    fn series_preserves_wind_dir_and_layered_soil_profile_with_backward_compat() {
        let mut data = synthetic_hourly(24, 10, 4.0);
        let n = data.time.len();
        data.wind_direction_10m = (0..n).map(|i| Some(((i * 15) % 360) as f64)).collect();
        data.soil_moisture_0_to_7cm = vec![Some(0.32); n];
        data.soil_moisture_7_to_28cm = vec![Some(0.35); n];
        data.soil_moisture_28_to_100cm = vec![Some(0.38); n];
        data.soil_temperature_0_to_7cm = vec![Some(14.0); n];
        data.soil_temperature_7_to_28cm = vec![Some(13.2); n];
        data.soil_temperature_28_to_100cm = vec![Some(12.5); n];

        let nwp_report = build_forecast_report(
            &data,
            "CN-Pyl",
            "ecmwf_ifs025",
            "ECMWF IFS 0.25°",
            29.15,
            116.20,
            0,
            1,
            "out/nwp.nc",
        )
        .unwrap();
        assert_eq!(nwp_report.series.wind_dir_deg.len(), n);
        assert_eq!(
            nwp_report.series.soil_layer_depths_cm,
            vec![7.0, 28.0, 100.0]
        );
        assert_eq!(nwp_report.series.soil_moisture_layers_m3m3.len(), 3);
        assert_eq!(nwp_report.series.soil_temp_layers_c.len(), 3);

        // CoLM 10-layer overrides 3-layer NWP when executed
        let colm = ColmHourlyOutputs {
            metadata: crate::model_run::ColmRunMetadata {
                case_dir: "/tmp/case".into(),
                case_name: "CN-Pyl".into(),
                runtime_ms: 210,
                landtype: 12,
                runoff_scheme: 3,
                init_mode: "warm_spinup".into(),
                history_files: vec!["hist.nc".into()],
                matched_steps: n,
            },
            rsur_mm_h: vec![0.1; n],
            rsub_mm_h: vec![0.05; n],
            rnof_mm_h: vec![0.15; n],
            qinfl_mm_h: vec![0.8; n],
            h2osoi_surf_m3m3: vec![0.34; n],
            h2osoi_root_m3m3: vec![0.39; n],
            soil_sat_pct: vec![78.0; n],
            scv_mm: vec![0.0; n],
            snowdp_m: vec![0.0; n],
            t_grnd_c: vec![15.0; n],
            lfevpa_w_m2: vec![40.0; n],
            fsena_w_m2: vec![20.0; n],
            rnet_w_m2: vec![120.0; n],
            etr_mm_h: vec![0.05; n],
            soil_liq_layers_m3m3: (0..10).map(|l| vec![0.30 + l as f64 * 0.01; n]).collect(),
            soil_temp_layers_c: (0..10).map(|l| vec![16.0 - l as f64 * 0.3; n]).collect(),
        };
        let colm_report = build_forecast_report_with_model(
            &data,
            "CN-Pyl",
            "ecmwf_ifs025",
            "ECMWF IFS 0.25°",
            29.15,
            116.20,
            0,
            1,
            "out/colm.nc",
            Some(&colm),
        )
        .unwrap();
        assert_eq!(colm_report.series.soil_layer_depths_cm, COLM_SOIL_DEPTHS_CM);
        assert_eq!(colm_report.series.soil_moisture_layers_m3m3.len(), 10);
        assert_eq!(colm_report.series.soil_temp_layers_c.len(), 10);

        // Legacy saved reports lacking new fields deserialize with empty vectors
        let mut legacy_val = serde_json::to_value(&nwp_report).unwrap();
        let series_obj = legacy_val
            .get_mut("series")
            .and_then(|v| v.as_object_mut())
            .unwrap();
        series_obj.remove("wind_dir_deg");
        series_obj.remove("soil_layer_depths_cm");
        series_obj.remove("soil_moisture_layers_m3m3");
        series_obj.remove("soil_temp_layers_c");
        let parsed_legacy: ForecastReport = serde_json::from_value(legacy_val).unwrap();
        assert!(parsed_legacy.series.wind_dir_deg.is_empty());
        assert!(parsed_legacy.series.soil_moisture_layers_m3m3.is_empty());
    }
}
