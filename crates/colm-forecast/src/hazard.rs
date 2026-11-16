//! Hydrological and secondary-hazard diagnostics derived from Open-Meteo hourly forcing.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::client::HourlyData;
use crate::model_run::{
    colm_layer_src_idx, derive_point_surface_spec, ColmHourlyOutputs, ForecastInitDiagnostics,
    MaterializedSoilHydraulics, RegionalCellSurfaceSpec, RegionalColmOutputs,
    SoilPhysiographicClass, COLM_SOIL_DEPTHS_CM,
};
use crate::nc_writer::iso_to_epoch_seconds;
use crate::radiation::calculate_forcing_step;
use crate::region::{RegionalCellSeries, RegionalCellSummary, RegionalHourlyGrid, RegionalSummary};

/// Hourly converted CoLM forcing, physical outputs, and precursor curves for UI visualization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastSeries {
    pub time_iso: Vec<String>,
    pub epoch_s: Vec<i64>,
    /// Earlier aligned values are padding, not simulated physical observations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colm_valid_from_epoch_s: Option<i64>,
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
    pub colm_zwt_m: Vec<f64>,
    #[serde(default)]
    pub colm_wdsrf_mm: Vec<f64>,
    #[serde(default)]
    pub colm_frcsat: Vec<f64>,
    #[serde(default)]
    pub colm_rsur_ie_mm_h: Vec<f64>,
    #[serde(default)]
    pub colm_rsur_se_mm_h: Vec<f64>,
    #[serde(default)]
    pub colm_snowmelt_mm_h: Vec<f64>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flood_depth_m: Vec<f64>,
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

/// Detailed physical sub-hazard link inside the 6-hazard disaster chain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubHazardAssessment {
    pub id: String,
    pub title: String,
    pub score: f64,
    pub level: String,
    pub peak_time: Option<String>,
    pub hotspot_cell_id: Option<String>,
    pub physical_metric_label: String,
    pub physical_metric_value: f64,
    pub summary: String,
}

/// End-to-end chain provenance, 6-sub-hazard breakdown, and cross-domain cascades.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisasterChainSummary {
    pub init_diagnostics: ForecastInitDiagnostics,
    pub sub_hazards: Vec<SubHazardAssessment>,
    pub coupled_cascades: Vec<String>,
    pub multi_outlet_count: usize,
    pub domain_peak_outflow_m3s: f64,
    pub max_inundation_depth_m: f64,
    pub min_wetting_fos: f64,
    pub min_paw_fraction: f64,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rawdata_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hybrid_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_parameter_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t0_channel_storage_m3: Option<f64>,
}

/// Summary of a single physically coherent ensemble member after nonlinear
/// hydrological, land-surface, and slope-stability propagation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HydroEnsembleMemberSummary {
    pub member_id: String,
    pub weight: f64,
    pub forecast_precip_total_mm: f64,
    pub peak_runoff_mm_h: f64,
    pub peak_discharge_m3s: Option<f64>,
    pub peak_soil_sat_pct: f64,
    pub min_slope_fos: Option<f64>,
    pub overall_risk_level: String,
    pub overall_risk_score: f64,
}

/// Physical hydrological and multi-hazard ensemble envelope built by propagating
/// coherent member trajectories nonlinearly through CoLM and GridRiverLakeFlow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HydroEnsembleSpread {
    pub propagation_mode: String,
    pub member_count: usize,
    pub discharge_p10_m3s: Vec<Option<f64>>,
    pub discharge_p50_m3s: Vec<Option<f64>>,
    pub discharge_p90_m3s: Vec<Option<f64>>,
    pub runoff_p10_mm_h: Vec<Option<f64>>,
    pub runoff_p50_mm_h: Vec<Option<f64>>,
    pub runoff_p90_mm_h: Vec<Option<f64>>,
    pub peak_discharge_quantiles_m3s: Option<[f64; 3]>,
    pub min_fos_quantiles: Option<[f64; 3]>,
    pub prob_warning_or_higher_pct: f64,
    pub prob_danger_pct: f64,
    pub members: Vec<HydroEnsembleMemberSummary>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disaster_chain: Option<DisasterChainSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hydro_ensemble: Option<HydroEnsembleSpread>,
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

fn round_q(v: f64) -> f64 {
    if v.abs() < 10.0 {
        round3(v)
    } else {
        round2(v)
    }
}

fn fmt_q(v: f64) -> String {
    let a = v.abs();
    if a < 0.1 {
        format!("{v:.3}")
    } else if a < 10.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.1}")
    }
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
    if values.len() != n {
        return Vec::new();
    }
    // This wire format cannot represent partial missing values; never substitute zero probability.
    values
        .iter()
        .map(|v| v.filter(|value| value.is_finite()).map(f))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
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

    let has_layer4 = data
        .soil_moisture_100_to_289cm
        .iter()
        .flatten()
        .any(|v| v.is_finite())
        || data
            .soil_temperature_100_to_289cm
            .iter()
            .flatten()
            .any(|v| v.is_finite());

    if has_layer4 {
        let m3 = fill_opt_series(&data.soil_moisture_100_to_289cm, n, &m2, 0.28);
        let t3 = fill_opt_series(&data.soil_temperature_100_to_289cm, n, &t2, 12.0);
        return (
            vec![7.0, 28.0, 100.0, 289.0],
            vec![m0, m1, m2, m3]
                .into_iter()
                .map(|r| round_vec(&r, round3))
                .collect(),
            vec![t0, t1, t2, t3]
                .into_iter()
                .map(|r| round_vec(&r, round2))
                .collect(),
        );
    }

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

const FOS_CAP: f64 = 5.0;

/// Compute physically-based Infinite-Slope Factor of Safety (`FoS`) from macro DEM
/// slope angle (`deg`) and hourly soil saturation percentage (`0..100`).
///
/// Uses an empirical subgrid hillslope scaling (`beta_eff = clamp(6 + 5.5*beta, 6..42)`)
/// so gentle alluvial plains stay unconditionally safe (`FoS = 5.0`) while steep mountain
/// catchments (`>= 0.25 deg` macro relief) respond sensitively as CoLM pore pressure rises.
pub fn compute_infinite_slope_fos(macro_slope_deg: f64, soil_sat_pct: f64) -> f64 {
    if !macro_slope_deg.is_finite() || macro_slope_deg < 0.25 {
        return FOS_CAP;
    }
    let beta_eff_deg = (6.0 + 5.5 * macro_slope_deg).clamp(6.0, 42.0);
    let beta = beta_eff_deg.to_radians();
    let mw = if soil_sat_pct.is_finite() {
        (soil_sat_pct / 100.0).clamp(0.05, 1.0)
    } else {
        0.35
    };
    let phi = 30.0_f64.to_radians();
    // Dimensionless cohesion C* = c' / (gamma_s * z_slip) ≈ 0.22; gamma_w / gamma_s ≈ 0.50
    let c_term = 0.22 / (beta.sin() * beta.cos()).max(1e-4);
    let f_term = (phi.tan() / beta.tan().max(1e-4)) * (1.0 - 0.50 * mw);
    (c_term + f_term).clamp(0.4, FOS_CAP)
}

fn resolve_effective_hydraulics(
    soil_class: SoilPhysiographicClass,
    surface_spec: Option<&RegionalCellSurfaceSpec>,
    soil_hydraulics: Option<&MaterializedSoilHydraulics>,
) -> MaterializedSoilHydraulics {
    if let Some(h) = soil_hydraulics.copied() {
        return h;
    }
    if let Some(spec) = surface_spec {
        if let Some(h) = spec.soil_hydraulics {
            return h;
        }
        return MaterializedSoilHydraulics::from_soil_class(
            spec.soil_class,
            None,
            Some(spec.elvstd_m),
            Some(spec.sloperatio),
            spec.impervious_frac,
        );
    }
    MaterializedSoilHydraulics::from_soil_class(soil_class, None, None, None, 0.0)
}

/// Lu & Godt (2008) VGM unsaturated-to-saturated infinite-slope Factor of Safety (`FoS`).
pub fn compute_infinite_slope_fos_with_hydraulics(
    hyd: &MaterializedSoilHydraulics,
    fallback_class: SoilPhysiographicClass,
    sloperatio: f64,
    elvstd_m: f64,
    soil_moist_10_or_root: &[f64],
    zwt_m: f64,
    qinfl_mm_h: f64,
) -> f64 {
    let slope_ratio = hyd
        .sloperatio
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(sloperatio)
        .max(0.0);
    let elvstd = hyd
        .elvstd_m
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(elvstd_m)
        .max(0.0);
    let tan_beta = slope_ratio
        .max(0.02 + 0.0011 * elvstd.clamp(0.0, 350.0))
        .clamp(0.005, 1.15);
    if tan_beta < 0.08 && elvstd < 15.0 {
        return 3.5;
    }

    let (c_kpa, phi_deg, _) = hyd.effective_cohesion_kpa_and_phi_deg(fallback_class);
    let phi = phi_deg.to_radians();
    let beta = tan_beta.atan();
    let sin_b = beta.sin();
    let cos_b = beta.cos();
    let cos2_b = cos_b * cos_b;
    let sin_cos_b = (sin_b * cos_b).max(1.0e-4);
    const GAMMA_W: f64 = 9.81;

    // Candidate translational slip horizons (layer_idx 0..9, depth z_f [m]) including z_slab = 1.2 m
    const SLIP_HORIZONS: [(usize, usize, f64); 6] = [
        (3, 4, 0.29),
        (4, 5, 0.50),
        (5, 6, 0.83),
        (6, 7, 1.20),
        (6, 7, 1.38),
        (7, 8, 2.29),
    ];

    let mut min_fos = FOS_CAP;
    for &(up_l, lo_l, z_f) in &SLIP_HORIZONS {
        let s_up = colm_layer_src_idx(up_l);
        let s_lo = colm_layer_src_idx(lo_l);
        let tr_up = hyd.theta_r[s_up].clamp(0.0, 0.35);
        let ts_up = hyd.theta_s[s_up].max(tr_up + 0.05);
        let tr_lo = hyd.theta_r[s_lo].clamp(0.0, 0.35);
        let ts_lo = hyd.theta_s[s_lo].max(tr_lo + 0.05);

        let fallback_th = soil_moist_10_or_root
            .first()
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.28);
        let th_up = soil_moist_10_or_root
            .get(up_l)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(fallback_th)
            .clamp(tr_up, ts_up);
        let th_lo = soil_moist_10_or_root
            .get(lo_l)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(th_up)
            .clamp(tr_lo, ts_lo);

        let se_up = ((th_up - tr_up) / (ts_up - tr_up)).clamp(0.02, 0.999);
        let se_lo = ((th_lo - tr_lo) / (ts_lo - tr_lo)).clamp(0.02, 0.999);

        let gamma_s = ((hyd.bd_all_kg_m3[s_up].clamp(900.0, 2100.0) + 1000.0 * th_up) * 9.80616
            / 1000.0)
            .clamp(15.5, 22.8);

        let perched = (se_up - se_lo) > 0.12 || se_up >= 0.88 || qinfl_mm_h >= 6.0;
        let (u_w, suction_term) = if zwt_m.is_finite() && zwt_m < z_f {
            (GAMMA_W * (z_f - zwt_m.max(0.0)), 0.0)
        } else if perched {
            let perch_se = ((se_up - 0.55) / 0.45).clamp(0.0, 0.85);
            let q_frac = (qinfl_mm_h.max(0.0) / 30.0).clamp(0.0, 0.35);
            let h_p = z_f * (perch_se + q_frac).clamp(0.0, 0.95);
            (GAMMA_W * h_p, 0.0)
        } else {
            // Lu & Godt (2008) suction stress magnitude: |sigma^s| = S_e * |psi_kPa|
            let n_v = hyd.n_vgm[s_up].max(1.05);
            let m_v = 1.0 - 1.0 / n_v;
            let alpha_cm = hyd.alpha_vgm_cm[s_up].max(1.0e-4);
            let inner = (se_up.powf(-1.0 / m_v) - 1.0).max(0.0);
            let psi_cm = inner.powf(1.0 / n_v) / alpha_cm;
            let psi_kpa = (psi_cm * 0.0980665).min(200.0);
            let sig_s = (se_up * psi_kpa).clamp(0.0, 35.0);
            (0.0, sig_s)
        };

        let eff_normal = (gamma_s * z_f * cos2_b - u_w + suction_term).max(0.0);
        let fos_z =
            ((c_kpa + eff_normal * phi.tan()) / (gamma_s * z_f * sin_cos_b)).clamp(0.4, FOS_CAP);
        if fos_z < min_fos {
            min_fos = fos_z;
        }
    }

    min_fos
}

/// Evaluate hourly 10-layer Lu & Godt (2008) VGM infinite-slope Factor of Safety (`FoS`) across
/// candidate slip interfaces (0.29..2.29 m) and Caine-Guzzetti critical rainfall I–D exceedance.
#[allow(clippy::too_many_arguments)]
fn compute_wetting_front_fos_series(
    macro_slope_deg: f64,
    surface_spec: Option<&RegionalCellSurfaceSpec>,
    soil_hyd: Option<&MaterializedSoilHydraulics>,
    soil_class: SoilPhysiographicClass,
    soil_moist_layers: &[Vec<f64>],
    soil_sat_pct: &[f64],
    zwt_series_m: &[f64],
    qinfl_series_mm_h: &[f64],
    precip_mm_h: &[f64],
    n: usize,
) -> (Vec<f64>, f64) {
    let mut caine_max_ratio = 0.0_f64;
    for dur_h in [3_usize, 6, 12, 24] {
        let thresh_mm_h = 11.5 * (dur_h as f64).powf(-0.58);
        for i in 0..n {
            let start = i + 1 - dur_h.min(i + 1);
            let win_sum: f64 = precip_mm_h[start..=i].iter().sum();
            let intensity = win_sum / (dur_h.min(i + 1).max(1) as f64);
            let r = intensity / thresh_mm_h;
            if r > caine_max_ratio {
                caine_max_ratio = r;
            }
        }
    }

    let hyd = resolve_effective_hydraulics(soil_class, surface_spec, soil_hyd);
    let elvstd_m = surface_spec
        .map(|s| s.elvstd_m)
        .or(hyd.elvstd_m)
        .unwrap_or_else(|| {
            if macro_slope_deg.is_finite() && macro_slope_deg >= 0.25 {
                (macro_slope_deg * 45.0).clamp(15.0, 260.0)
            } else {
                5.0
            }
        });
    let sloperatio = surface_spec
        .map(|s| s.sloperatio)
        .or(hyd.sloperatio)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or_else(|| {
            if macro_slope_deg.is_finite() && macro_slope_deg >= 0.25 {
                (6.0 + 5.5 * macro_slope_deg)
                    .clamp(6.0, 42.0)
                    .to_radians()
                    .tan()
            } else {
                0.01
            }
        });

    let tan_beta = sloperatio
        .max(0.02 + 0.0011 * elvstd_m.clamp(0.0, 350.0))
        .clamp(0.005, 1.15);
    if tan_beta < 0.08
        && elvstd_m < 15.0
        && (!macro_slope_deg.is_finite() || macro_slope_deg < 0.25)
    {
        return (vec![5.0; n], caine_max_ratio);
    }

    let (theta_s_root, _, _) = hyd.root_zone_theta_s_fc_wp();
    let mut out = Vec::with_capacity(n);
    let mut profile = Vec::with_capacity(10);
    for t in 0..n {
        let sat = soil_sat_pct
            .get(t)
            .copied()
            .unwrap_or(45.0)
            .clamp(5.0, 100.0);
        let zwt_m = zwt_series_m
            .get(t)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or_else(|| (5.0 - 4.2 * (sat / 100.0)).clamp(0.45, 7.5));
        let qinfl = qinfl_series_mm_h.get(t).copied().unwrap_or(0.0).max(0.0);
        profile.clear();
        if soil_moist_layers.len() == 10 {
            for row in soil_moist_layers.iter().take(10) {
                profile.push(row.get(t).copied().unwrap_or(theta_s_root * (sat / 100.0)));
            }
        } else {
            profile.push(theta_s_root * (sat / 100.0));
        }
        let fos_t = compute_infinite_slope_fos_with_hydraulics(
            &hyd, soil_class, sloperatio, elvstd_m, &profile, zwt_m, qinfl,
        );
        out.push(round2(fos_t));
    }
    (out, caine_max_ratio)
}

/// Compute minimum Plant Available Water fraction `PAW`, atmospheric ET demand deficit, and
/// physical agrometeorological drought score (`0..100`) using VGM `-33 kPa` FC and `-1500 kPa` WP.
#[allow(clippy::too_many_arguments)]
fn compute_cell_paw_and_drought(
    temp_c: &[f64],
    sw_down_w_m2: &[f64],
    rnet_w_m2: &[f64],
    etr_mm_h: &[f64],
    precip_mm_h: &[f64],
    h2osoi_root: &[f64],
    soil_sat_pct: &[f64],
    soil_class: SoilPhysiographicClass,
    soil_hyd: Option<&MaterializedSoilHydraulics>,
    t0_idx: usize,
) -> (f64, f64) {
    let n = temp_c.len();
    if n == 0 || t0_idx >= n {
        return (1.0, 0.0);
    }
    let hyd = soil_hyd.copied().unwrap_or_else(|| {
        MaterializedSoilHydraulics::from_soil_class(soil_class, None, None, None, 0.0)
    });
    let (theta_s, theta_fc, theta_wp) = hyd.root_zone_theta_s_fc_wp();

    let mut paw_min = 1.2_f64;
    let mut et_deficit_sum = 0.0_f64;
    let mut precip_sum = 0.0_f64;
    let mut dry_run = 0_u32;
    let mut max_dry = 0_u32;

    for (i, &temp_val) in temp_c.iter().enumerate().take(n).skip(t0_idx) {
        let theta = if let Some(&v) = h2osoi_root.get(i) {
            v
        } else {
            soil_sat_pct.get(i).copied().unwrap_or(50.0) / 100.0 * theta_s
        };
        let paw = ((theta - theta_wp) / (theta_fc - theta_wp)).clamp(0.0, 1.2);
        if paw < paw_min {
            paw_min = paw;
        }
        let tc = temp_val.clamp(-20.0, 50.0);
        let es = 0.6108 * ((17.27 * tc) / (tc + 237.3)).exp();
        let delta = 4098.0 * es / (tc + 237.3).powi(2);
        let gamma = 0.066_f64;
        let rn = rnet_w_m2
            .get(i)
            .copied()
            .unwrap_or_else(|| sw_down_w_m2.get(i).copied().unwrap_or(0.0) * 0.62)
            .max(0.0);
        // Priestley-Taylor reference ET (mm/h)
        let et0 = (1.26 * (delta / (delta + gamma)) * rn * 3600.0 / 2.45e6).clamp(0.0, 1.2);
        let eta = etr_mm_h
            .get(i)
            .copied()
            .unwrap_or_else(|| et0 * paw.clamp(0.15, 1.0));
        et_deficit_sum += (et0 - eta).max(0.0);
        let pr = precip_mm_h.get(i).copied().unwrap_or(0.0).max(0.0);
        precip_sum += pr;
        if pr < 0.2 {
            dry_run += 1;
            if dry_run > max_dry {
                max_dry = dry_run;
            }
        } else {
            dry_run = 0;
        }
    }

    let dry_days = (max_dry as f64) / 24.0;
    let paw_stress = ((0.75 - paw_min.min(0.75)) / 0.75) * 60.0;
    let dry_pts = (dry_days / 12.0).min(1.0) * 28.0;
    let water_bal_pts = if precip_sum < 10.0 {
        ((et_deficit_sum - precip_sum).max(0.0) / 18.0).min(1.0) * 18.0
    } else {
        0.0
    };
    let score = round1((paw_stress + dry_pts + water_bal_pts).clamp(0.0, 100.0));
    (round2(paw_min.clamp(0.0, 1.2)), score)
}

#[derive(Debug, Clone)]
struct PeakTrack {
    score: f64,
    metric: f64,
    cell_id: Option<String>,
    peak_time: Option<String>,
}

fn classify_soil_physiographic(lat: f64, elev_m: f64) -> SoilPhysiographicClass {
    if lat < 26.5 && elev_m <= 60.0 {
        SoilPhysiographicClass::AlluvialDeltaClayLoam
    } else if lat < 26.5 {
        SoilPhysiographicClass::SubtropicalRedClayLoam
    } else if elev_m >= 650.0 {
        SoilPhysiographicClass::MountainGravellySandyLoam
    } else {
        SoilPhysiographicClass::TemperateSiltyLoam
    }
}

#[allow(clippy::too_many_arguments)]
fn assemble_disaster_chain_summary(
    init_diagnostics: ForecastInitDiagnostics,
    flash_peak: &PeakTrack,
    river_peak: &PeakTrack,
    urban_peak: &PeakTrack,
    slide_peak: &PeakTrack,
    drought_peak: &PeakTrack,
    snow_peak: &PeakTrack,
    multi_outlet_count: usize,
    domain_peak_outflow_m3s: f64,
    max_inundation_depth_m: f64,
    min_wetting_fos: f64,
    max_caine_domain: f64,
) -> DisasterChainSummary {
    let sub_hazards = vec![
        SubHazardAssessment {
            id: "flash_flood".to_string(),
            title: "山洪暴发 (Flash Flood)".to_string(),
            score: round1(flash_peak.score),
            level: level_from_score(flash_peak.score).to_string(),
            peak_time: flash_peak.peak_time.clone(),
            hotspot_cell_id: flash_peak.cell_id.clone(),
            physical_metric_label: "Peak 6h Rain (mm)".to_string(),
            physical_metric_value: round1(flash_peak.metric),
            summary: format!(
                "Headwater 6h peak rainfall {:.1} mm driving hillslope surface runoff",
                flash_peak.metric
            ),
        },
        SubHazardAssessment {
            id: "river_flood".to_string(),
            title: "河道超警与漫滩淹没 (Riverine Overbank)".to_string(),
            score: round1(river_peak.score),
            level: level_from_score(river_peak.score).to_string(),
            peak_time: river_peak.peak_time.clone(),
            hotspot_cell_id: river_peak.cell_id.clone(),
            physical_metric_label: "Flood Depth (m)".to_string(),
            physical_metric_value: round2(max_inundation_depth_m),
            summary: format!(
                "Bankfull exceedance across {} outlet(s); peak depth {:.2} m, outflow {:.0} m³/s",
                multi_outlet_count.max(1),
                max_inundation_depth_m,
                domain_peak_outflow_m3s
            ),
        },
        SubHazardAssessment {
            id: "urban_waterlogging".to_string(),
            title: "城市内涝积水 (Urban Waterlogging)".to_string(),
            score: round1(urban_peak.score),
            level: level_from_score(urban_peak.score).to_string(),
            peak_time: urban_peak.peak_time.clone(),
            hotspot_cell_id: urban_peak.cell_id.clone(),
            physical_metric_label: "Max Ponding (m)".to_string(),
            physical_metric_value: round2(urban_peak.metric),
            summary: format!(
                "Impervious storm drainage exceedance peak ponding {:.2} m",
                urban_peak.metric
            ),
        },
        SubHazardAssessment {
            id: "landslide".to_string(),
            title: "浅层滑坡与渗流失稳 (Landslide FoS)".to_string(),
            score: round1(slide_peak.score),
            level: level_from_score(slide_peak.score).to_string(),
            peak_time: slide_peak.peak_time.clone(),
            hotspot_cell_id: slide_peak.cell_id.clone(),
            physical_metric_label: "Min Wetting FoS".to_string(),
            physical_metric_value: round2(min_wetting_fos),
            summary: format!(
                "10-layer wetting-front min FoS {:.2}; Caine I–D ratio {:.2}",
                min_wetting_fos, max_caine_domain
            ),
        },
        SubHazardAssessment {
            id: "drought".to_string(),
            title: "农业气象干旱 (PAW Drought Stress)".to_string(),
            score: round1(drought_peak.score),
            level: level_from_score(drought_peak.score).to_string(),
            peak_time: None,
            hotspot_cell_id: drought_peak.cell_id.clone(),
            physical_metric_label: "Min Root PAW".to_string(),
            physical_metric_value: round2(drought_peak.metric),
            summary: format!(
                "Minimum root-zone Plant Available Water {:.0}% with Priestley-Taylor ET deficit",
                drought_peak.metric * 100.0
            ),
        },
        SubHazardAssessment {
            id: "snowmelt".to_string(),
            title: "融雪与冻融侵蚀 (Snowmelt & Freeze-Thaw)".to_string(),
            score: round1(snow_peak.score),
            level: level_from_score(snow_peak.score).to_string(),
            peak_time: snow_peak.peak_time.clone(),
            hotspot_cell_id: snow_peak.cell_id.clone(),
            physical_metric_label: "Peak SWE (mm)".to_string(),
            physical_metric_value: round1(snow_peak.metric),
            summary: format!(
                "Peak SWE {:.1} mm with 0°C surface thermal transitions",
                snow_peak.metric
            ),
        },
    ];

    let mut coupled_cascades = Vec::new();
    if flash_peak.score >= 35.0 && slide_peak.score >= 35.0 {
        coupled_cascades.push(
            "Heavy Storm → Perched Wetting Front (FoS Drop) → Hillslope Debris/Landslide"
                .to_string(),
        );
    }
    if flash_peak.score >= 35.0 && (river_peak.score >= 35.0 || max_inundation_depth_m >= 0.05) {
        coupled_cascades.push(
            "Headwater Runoff Surge → GridRiverLakeFlow HLL Channel Routing → Floodplain Overbank Inundation"
                .to_string(),
        );
    }
    if urban_peak.score >= 35.0 && max_inundation_depth_m >= 0.05 {
        coupled_cascades.push(
            "Coastal Storm + High Outflow Stage → Impervious Urban Drainage Backwater Ponding"
                .to_string(),
        );
    }
    if coupled_cascades.is_empty() {
        coupled_cascades.push(
            "Routine Hydrometeorological Monitoring: No critical multi-hazard cascade triggered"
                .to_string(),
        );
    }

    DisasterChainSummary {
        init_diagnostics,
        sub_hazards,
        coupled_cascades,
        multi_outlet_count,
        domain_peak_outflow_m3s: round2(domain_peak_outflow_m3s),
        max_inundation_depth_m: round2(max_inundation_depth_m),
        min_wetting_fos: round2(min_wetting_fos),
        min_paw_fraction: round2(drought_peak.metric),
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_point_disaster_chain(
    site_name: &str,
    series: &ForecastSeries,
    summary: &ForecastSummary,
    hazards: &[HazardAssessment],
    lat: f64,
    lon: f64,
    elev_m: f64,
    soil_hyd: Option<&MaterializedSoilHydraulics>,
    init_mode: &str,
    q_peak_m3s: f64,
    river_depth_peak_m: f64,
    stage_ratio_peak: f64,
    multi_outlet_count: usize,
) -> (Vec<f64>, f64, DisasterChainSummary) {
    let n = series.time_iso.len();
    let t0 = summary.t0_index.min(n);
    let point_spec = derive_point_surface_spec(
        lat,
        lon,
        Some(elev_m),
        soil_hyd.and_then(|h| h.sloperatio),
        None,
        summary.colm_landtype,
    );
    let soil_class = point_spec.soil_class;
    let impervious: f64 = soil_hyd
        .map(|h| h.urban_fraction)
        .filter(|u| *u > 0.0)
        .unwrap_or({
            if point_spec.landtype == 13 {
                0.65
            } else if elev_m <= 40.0 {
                0.24
            } else {
                0.08
            }
        });
    let cell_spec = RegionalCellSurfaceSpec {
        landtype: point_spec.landtype,
        sloperatio: soil_hyd
            .and_then(|h| h.sloperatio)
            .unwrap_or(point_spec.sloperatio),
        elvstd_m: soil_hyd
            .and_then(|h| h.elvstd_m)
            .unwrap_or(point_spec.elvstd_m),
        soil_class,
        impervious_frac: impervious,
        soil_hydraulics: soil_hyd.copied(),
    };
    let sat_arr = if summary.colm_executed && !series.colm_soil_sat_pct.is_empty() {
        &series.colm_soil_sat_pct
    } else {
        &series.saturation_proxy_pct
    };

    let (computed_fos, caine_ratio) = compute_wetting_front_fos_series(
        2.0,
        Some(&cell_spec),
        soil_hyd,
        soil_class,
        &series.soil_moisture_layers_m3m3,
        sat_arr,
        &series.colm_zwt_m,
        &series.colm_qinfl_mm_h,
        &series.precip_mm_h,
        n,
    );
    let fos_series = if !series.min_slope_fos.is_empty() {
        series.min_slope_fos.clone()
    } else {
        computed_fos
    };
    let min_wet_fos = fos_series
        .get(t0..)
        .unwrap_or(&fos_series)
        .iter()
        .copied()
        .fold(5.0_f64, f64::min);

    let (paw_min, paw_drought_score) = compute_cell_paw_and_drought(
        &series.temp_c,
        &series.sw_down_w_m2,
        &series.colm_rnet_w_m2,
        &series.colm_etr_mm_h,
        &series.precip_mm_h,
        &series.colm_h2osoi_root_m3m3,
        sat_arr,
        soil_class,
        soil_hyd,
        t0,
    );

    let mut max_3h = 0.0_f64;
    let mut max_6h = 0.0_f64;
    let mut max_6h_time = summary.max_precip_1h_time.clone();
    let mut wdsrf_peak_m = 0.0_f64;
    let mut rsur_ie_3h_max = 0.0_f64;
    let mut rsur_se_6h_max = 0.0_f64;
    let mut frcsat_peak = 0.0_f64;

    let has_native_pond_vars = summary.colm_executed
        && (!series.colm_wdsrf_mm.is_empty()
            || !series.colm_rsur_ie_mm_h.is_empty()
            || !series.colm_rsur_se_mm_h.is_empty());

    for t in t0..n {
        let s3: f64 = series.precip_mm_h[t.saturating_sub(2)..=t].iter().sum();
        let s6: f64 = series.precip_mm_h[t.saturating_sub(5)..=t].iter().sum();
        if s3 > max_3h {
            max_3h = s3;
        }
        if s6 > max_6h {
            max_6h = s6;
            max_6h_time = series.time_iso.get(t).cloned();
        }
        if let Some(&wd_mm) = series.colm_wdsrf_mm.get(t) {
            wdsrf_peak_m = wdsrf_peak_m.max((wd_mm / 1000.0).max(0.0));
        }
        if series.colm_rsur_ie_mm_h.len() == n {
            let ie3: f64 = series.colm_rsur_ie_mm_h[t.saturating_sub(2)..=t]
                .iter()
                .sum();
            rsur_ie_3h_max = rsur_ie_3h_max.max(ie3);
        }
        if series.colm_rsur_se_mm_h.len() == n {
            let se6: f64 = series.colm_rsur_se_mm_h[t.saturating_sub(5)..=t]
                .iter()
                .sum();
            rsur_se_6h_max = rsur_se_6h_max.max(se6);
        }
        if let Some(&f_sat) = series.colm_frcsat.get(t) {
            frcsat_peak = frcsat_peak.max(f_sat.clamp(0.0, 1.0));
        }
    }

    let cap_1h = (26.0 - 12.0 * impervious).max(12.0);
    let excess_3h = (max_3h - 2.4 * cap_1h).max(0.0);
    let ponding_m = if has_native_pond_vars {
        wdsrf_peak_m.max((rsur_ie_3h_max / 1000.0) * (0.45 + 0.55 * impervious))
    } else {
        (excess_3h / 1000.0) * (0.35 + 0.65 * impervious)
    };
    let max_depth = river_depth_peak_m.max(ponding_m);

    let base_score = |id: &str| {
        hazards
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.score)
            .unwrap_or(0.0)
    };
    let flash_s = if has_native_pond_vars {
        ((rsur_se_6h_max * 1.1)
            + (rsur_ie_3h_max * 0.9)
            + (frcsat_peak * 18.0)
            + (summary.colm_runoff_peak_mm_h * 7.5)
            + (stage_ratio_peak * 22.0))
            .max(base_score("flood") * 0.85)
            .clamp(0.0, 100.0)
    } else {
        ((max_6h * 0.45) + (summary.colm_runoff_peak_mm_h * 7.5) + (stage_ratio_peak * 22.0))
            .max(base_score("flood") * 0.85)
            .clamp(0.0, 100.0)
    };
    let river_s = if q_peak_m3s > 0.0 {
        ((stage_ratio_peak * 42.0) + (river_depth_peak_m * 35.0)).clamp(0.0, 100.0)
    } else {
        (base_score("flood") * 0.5).clamp(0.0, 100.0)
    };
    let urban_s = if has_native_pond_vars {
        ((wdsrf_peak_m * 180.0) + (rsur_ie_3h_max * (1.2 + 1.5 * impervious)) + (max_depth * 24.0))
            .clamp(0.0, 100.0)
    } else {
        ((excess_3h * (0.8 + 1.2 * impervious))
            + ((summary.max_precip_1h_mm - cap_1h).max(0.0) * 1.4)
            + (max_depth * 24.0))
            .clamp(0.0, 100.0)
    };
    let slide_fos_s = if min_wet_fos < 2.0 {
        ((2.0 - min_wet_fos) / 0.9 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let slide_s = base_score("landslide").max(slide_fos_s);
    let drought_s = base_score("drought").max(paw_drought_score);
    let snow_s = base_score("snowmelt");

    let has_4layer = series.soil_layer_depths_cm.last().copied().unwrap_or(0.0) > 150.0;
    let init_diagnostics = ForecastInitDiagnostics {
        init_mode: init_mode.to_string(),
        source_kind: if summary.colm_executed {
            "colm_point_coupled".to_string()
        } else {
            "nwp_fast_proxy".to_string()
        },
        matched_warm_cells: usize::from(init_mode == "warm_restart" && summary.colm_executed),
        total_active_cells: 1,
        assimilated_4layer_soil: has_4layer,
        assimilated_snowpack: true,
        hydrated_hydraulic_equilibrium: summary.colm_executed,
        heterogeneous_soil_classes: vec![soil_class.label().to_string()],
        warm_snapshot_path: None,
        surface_source: summary.surface_source.clone().or_else(|| {
            Some(if summary.colm_executed {
                "terrain_climate_fallback".to_string()
            } else {
                "nwp_fast_proxy".to_string()
            })
        }),
        rawdata_path: summary.rawdata_path.clone(),
    };

    let cell_ref = Some(site_name.to_string());
    let chain = assemble_disaster_chain_summary(
        init_diagnostics,
        &PeakTrack {
            score: flash_s,
            metric: max_6h,
            cell_id: cell_ref.clone(),
            peak_time: max_6h_time.clone(),
        },
        &PeakTrack {
            score: river_s,
            metric: max_depth,
            cell_id: cell_ref.clone(),
            peak_time: summary
                .routed_discharge_peak_time
                .clone()
                .or_else(|| max_6h_time.clone()),
        },
        &PeakTrack {
            score: urban_s,
            metric: ponding_m.max(max_depth),
            cell_id: cell_ref.clone(),
            peak_time: summary.max_precip_1h_time.clone(),
        },
        &PeakTrack {
            score: slide_s,
            metric: min_wet_fos,
            cell_id: cell_ref.clone(),
            peak_time: summary.colm_soil_sat_peak_time.clone(),
        },
        &PeakTrack {
            score: drought_s,
            metric: paw_min,
            cell_id: cell_ref.clone(),
            peak_time: None,
        },
        &PeakTrack {
            score: snow_s,
            metric: summary.colm_scv_peak_mm,
            cell_id: cell_ref,
            peak_time: max_6h_time,
        },
        multi_outlet_count,
        q_peak_m3s,
        max_depth,
        min_wet_fos,
        round2(caine_ratio),
    );
    (fos_series, min_wet_fos, chain)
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

    let mut series = ForecastSeries {
        time_iso: data.time.clone(),
        epoch_s,
        colm_valid_from_epoch_s: colm_outputs
            .and_then(|c| c.metadata.simulation_start_epoch_s)
            .map(|start| start.saturating_add(1)),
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
        colm_zwt_m: round_opt(|c| &c.zwt_m, round3),
        colm_wdsrf_mm: round_opt(|c| &c.wdsrf_mm, round2),
        colm_frcsat: round_opt(|c| &c.frcsat, round3),
        colm_rsur_ie_mm_h: round_opt(|c| &c.rsur_ie_mm_h, round3),
        colm_rsur_se_mm_h: round_opt(|c| &c.rsur_se_mm_h, round3),
        colm_snowmelt_mm_h: round_opt(|c| &c.snowmelt_mm_h, round3),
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
        flood_depth_m: Vec::new(),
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
    let mut rain_on_snow_max_24h_mm = 0.0_f64;
    let mut colm_tgrnd_crossings = 0_u32;

    if has_colm {
        let has_mass_bal_snowmelt = series.colm_snowmelt_mm_h.len() == n;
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
            let melt24 = if has_mass_bal_snowmelt {
                series.colm_snowmelt_mm_h[win_start..=i].iter().sum()
            } else if i >= 24 {
                (series.colm_scv_mm[i - 24] - scv).max(0.0)
            } else {
                0.0
            };
            if melt24 > colm_snowmelt_max_24h_mm {
                colm_snowmelt_max_24h_mm = melt24;
                colm_snowmelt_peak_time = Some(series.time_iso[i].clone());
            }
            let ros24: f64 = (win_start..=i)
                .map(|j| {
                    let snow_present = series.colm_scv_mm.get(j).copied().unwrap_or(0.0) > 5.0
                        || colm_outputs
                            .and_then(|c| c.fsno.get(j))
                            .copied()
                            .unwrap_or(0.0)
                            > 0.1;
                    if snow_present && series.temp_c.get(j).copied().unwrap_or(0.0) > 0.5 {
                        series.precip_mm_h[j]
                    } else {
                        0.0
                    }
                })
                .sum();
            if ros24 > rain_on_snow_max_24h_mm {
                rain_on_snow_max_24h_mm = ros24;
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
        flood_detail_zh.push_str(&format!(
            " {m_cnt}成员集合过程降水 P10–P90 = {q10:.1}–{q90:.1} mm（P50 {q50:.1} mm）。"
        ));
        flood_detail_en.push_str(&format!(
            " {m_cnt}-member event precip P10–P90 = {q10:.1}–{q90:.1} mm (P50 {q50:.1} mm)."
        ));
    }
    for (threshold, probability) in [(25, data.prob_24h_ge25_pct), (50, data.prob_24h_ge50_pct)] {
        if let Some(probability) = probability {
            flood_detail_zh.push_str(&format!(" 24h≥{threshold}mm 概率 {probability:.0}%。"));
            flood_detail_en.push_str(&format!(" P(24h≥{threshold}mm)={probability:.0}%."));
        }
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
    let ft_metric = (ft_crossings as f64)
        + (cold_precip_hours as f64) * 0.5
        + (colm_snowmelt_max_24h_mm * 0.8)
        + if has_colm {
            rain_on_snow_max_24h_mm * 0.35
        } else {
            0.0
        };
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
    let point_surface_spec = derive_point_surface_spec(
        latitude,
        longitude,
        Some(data.elevation_m.unwrap_or(50.0)),
        colm_outputs
            .and_then(|c| c.soil_hydraulics.as_ref())
            .and_then(|h| h.sloperatio),
        None,
        colm_outputs.map(|c| c.metadata.landtype),
    );
    let sat_for_paw = if has_colm && !series.colm_soil_sat_pct.is_empty() {
        &series.colm_soil_sat_pct
    } else {
        &series.saturation_proxy_pct
    };
    let (paw_min, paw_drought_score) = compute_cell_paw_and_drought(
        &series.temp_c,
        &series.sw_down_w_m2,
        &series.colm_rnet_w_m2,
        &series.colm_etr_mm_h,
        &series.precip_mm_h,
        &series.colm_h2osoi_root_m3m3,
        sat_for_paw,
        point_surface_spec.soil_class,
        colm_outputs.and_then(|c| c.soil_hydraulics.as_ref()),
        t0_index,
    );
    let low_soil_sat = has_colm && colm_soil_sat_min_pct < 28.0;
    let drought_level = if (forecast_precip_total_mm < 5.0 && dry_days >= 10.0)
        || (low_soil_sat && dry_days >= 7.0)
        || (has_colm && paw_min < 0.18 && dry_days >= 5.0)
    {
        "danger"
    } else if (dry_days >= 7.0 && api_peak_forecast_mm < 15.0)
        || (has_colm && colm_soil_sat_min_pct < 34.0 && dry_days >= 5.0)
        || (has_colm && paw_min < 0.32 && dry_days >= 4.0)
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
    let legacy_drought_score = ((dry_days / 14.0) * 65.0 + sat_deficit_pts).clamp(0.0, 100.0);
    let drought_score = round1(legacy_drought_score.max(paw_drought_score));
    let drought_hazard = HazardAssessment {
        id: "drought".to_string(),
        level: drought_level.to_string(),
        score: drought_score,
        peak_value: round1(dry_days),
        unit: "days dry".to_string(),
        peak_time: None,
        detail_zh: if has_colm {
            format!(
                "最长无有效降水 {max_dry_spell_hours} h（{:.1} 天），CoLM 根区最低饱和度 {:.1}%，最低可用水分 PAW_min = {:.2}，降水时数 {rainy_hours_forecast} h。",
                dry_days, colm_soil_sat_min_pct, paw_min
            )
        } else {
            format!(
                "最长连续无有效降水 {max_dry_spell_hours} h（{:.1} 天），预报期内降水时数 {rainy_hours_forecast} h。",
                dry_days
            )
        },
        detail_en: if has_colm {
            format!(
                "Max dry spell {max_dry_spell_hours}h ({:.1} days); CoLM min root-zone sat {:.1}% (PAW_min {:.2}); {rainy_hours_forecast} wet hours.",
                dry_days, colm_soil_sat_min_pct, paw_min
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
    let mut summary = ForecastSummary {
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
        surface_source: meta.map(|m| m.surface_source.clone()),
        rawdata_path: meta.and_then(|m| m.rawdata_path.clone()),
        runtime_path: meta.and_then(|m| m.runtime_path.clone()),
        model_id: meta.and_then(|m| m.model_id.clone()),
        model_revision: meta.and_then(|m| m.model_revision),
        hybrid_enabled: meta.map(|m| m.hybrid_enabled),
        applied_parameter_count: meta.map(|m| m.applied_parameter_count),
        t0_channel_storage_m3: None,
    };

    let init_mode_hint = colm_outputs
        .map(|c| c.metadata.init_mode.as_str())
        .unwrap_or("nwp_proxy");
    let (point_fos_series, point_min_fos, point_chain) = compute_point_disaster_chain(
        site_name,
        &series,
        &summary,
        &[
            flood_hazard.clone(),
            landslide_hazard.clone(),
            snowmelt_hazard.clone(),
            drought_hazard.clone(),
        ],
        latitude,
        longitude,
        data.elevation_m.unwrap_or(50.0),
        colm_outputs.and_then(|c| c.soil_hydraulics.as_ref()),
        init_mode_hint,
        0.0,
        0.0,
        0.0,
        0,
    );
    series.min_slope_fos = point_fos_series;
    summary.min_slope_fos = Some(round2(point_min_fos));
    summary.min_slope_fos_time = summary.colm_soil_sat_peak_time.clone();

    let hydro_ensemble = if data.ensemble_members.len() >= 2 {
        let mut member_reports = Vec::with_capacity(data.ensemble_members.len());
        for mem in &data.ensemble_members {
            let mut mh = mem.hourly.clone();
            mh.ensemble_members.clear();
            let mut m_rep = build_forecast_report(
                &mh,
                site_name,
                &mem.member_id,
                &mem.member_id,
                latitude,
                longitude,
                past_days,
                forecast_days,
                forcing_nc_path,
            )?;
            apply_point_hydro_coupling_with_soil(
                &mut m_rep,
                mh.elevation_m.or(data.elevation_m),
                colm_outputs.and_then(|c| c.soil_hydraulics.as_ref()),
            );
            member_reports.push((mem.member_id.clone(), mem.weight, m_rep));
        }
        build_hydro_ensemble_spread("grid_riverlake_nonlinear", &member_reports)
    } else {
        None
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
        disaster_chain: Some(point_chain),
        hydro_ensemble,
    })
}

fn weighted_quantile(samples: &[(f64, f64)], q: f64) -> Option<f64> {
    let mut clean: Vec<(f64, f64)> = samples
        .iter()
        .copied()
        .filter(|(v, w)| v.is_finite() && w.is_finite() && *w > 0.0)
        .collect();
    if clean.is_empty() {
        return None;
    }
    clean.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total_w: f64 = clean.iter().map(|(_, w)| *w).sum();
    if total_w <= 0.0 {
        return None;
    }
    let q_clamped = q.clamp(0.0, 1.0);
    let mut cum_prev = 0.0;
    let mut prev_cdf = 0.0;
    let mut prev_val = clean[0].0;
    for (idx, (val, w)) in clean.iter().enumerate() {
        let wn = *w / total_w;
        let cdf = cum_prev + 0.5 * wn;
        if idx == 0 {
            if q_clamped <= cdf {
                return Some(*val);
            }
        } else if q_clamped <= cdf {
            let span = (cdf - prev_cdf).max(1e-12);
            let frac = ((q_clamped - prev_cdf) / span).clamp(0.0, 1.0);
            return Some(prev_val + frac * (*val - prev_val));
        }
        cum_prev += wn;
        prev_cdf = cdf;
        prev_val = *val;
    }
    Some(clean[clean.len() - 1].0)
}

fn report_runoff_series(report: &ForecastReport) -> &[f64] {
    let n = report.series.time_iso.len();
    if report.summary.colm_executed && report.series.colm_rnof_mm_h.len() == n {
        &report.series.colm_rnof_mm_h
    } else {
        &report.series.runoff_proxy_mm_h
    }
}

fn report_overall_risk(report: &ForecastReport) -> (String, f64) {
    let mut best_rank = 0u8;
    let mut best_level = "normal".to_string();
    let mut best_score = 0.0_f64;
    for h in &report.hazards {
        let r = risk_rank(&h.level);
        if r > best_rank || (r == best_rank && h.score > best_score) {
            best_rank = r;
            best_level = h.level.clone();
            best_score = h.score;
        }
    }
    if let Some(reg) = report.regional.as_ref() {
        let r = risk_rank(&reg.hotspot_level);
        if r > best_rank || (r == best_rank && reg.hotspot_score > best_score) {
            best_level = reg.hotspot_level.clone();
            best_score = reg.hotspot_score;
        }
    }
    (best_level, round1(best_score))
}

/// Aggregate physically propagated ensemble member `ForecastReport`s into
/// nonlinear discharge, runoff, FoS, and hazard-probability ensemble spread.
pub fn build_hydro_ensemble_spread(
    propagation_mode: &str,
    member_reports: &[(String, f64, ForecastReport)],
) -> Option<HydroEnsembleSpread> {
    if member_reports.len() < 2 {
        return None;
    }
    let raw_w_sum: f64 = member_reports
        .iter()
        .map(|(_, w, _)| if w.is_finite() && *w > 0.0 { *w } else { 0.0 })
        .sum();
    let n_members = member_reports.len();
    let norm_weights: Vec<f64> = member_reports
        .iter()
        .map(|(_, w, _)| {
            if raw_w_sum > 0.0 && w.is_finite() && *w > 0.0 {
                *w / raw_w_sum
            } else {
                1.0 / (n_members as f64)
            }
        })
        .collect();

    let n_steps = member_reports
        .iter()
        .map(|(_, _, r)| r.series.time_iso.len())
        .min()
        .unwrap_or(0);
    let mut discharge_p10_m3s = Vec::with_capacity(n_steps);
    let mut discharge_p50_m3s = Vec::with_capacity(n_steps);
    let mut discharge_p90_m3s = Vec::with_capacity(n_steps);
    let mut runoff_p10_mm_h = Vec::with_capacity(n_steps);
    let mut runoff_p50_mm_h = Vec::with_capacity(n_steps);
    let mut runoff_p90_mm_h = Vec::with_capacity(n_steps);

    for t in 0..n_steps {
        let q_samples: Vec<(f64, f64)> = member_reports
            .iter()
            .zip(norm_weights.iter())
            .filter_map(|((_, _, r), &w)| {
                r.series
                    .routed_discharge_m3s
                    .get(t)
                    .copied()
                    .map(|v| (v, w))
            })
            .collect();
        discharge_p10_m3s.push(weighted_quantile(&q_samples, 0.10).map(round_q));
        discharge_p50_m3s.push(weighted_quantile(&q_samples, 0.50).map(round_q));
        discharge_p90_m3s.push(weighted_quantile(&q_samples, 0.90).map(round_q));

        let r_samples: Vec<(f64, f64)> = member_reports
            .iter()
            .zip(norm_weights.iter())
            .filter_map(|((_, _, r), &w)| report_runoff_series(r).get(t).copied().map(|v| (v, w)))
            .collect();
        runoff_p10_mm_h.push(weighted_quantile(&r_samples, 0.10).map(round2));
        runoff_p50_mm_h.push(weighted_quantile(&r_samples, 0.50).map(round2));
        runoff_p90_mm_h.push(weighted_quantile(&r_samples, 0.90).map(round2));
    }

    let mut members = Vec::with_capacity(n_members);
    let mut peak_q_samples = Vec::new();
    let mut min_fos_samples = Vec::new();
    let mut w_warning = 0.0_f64;
    let mut w_danger = 0.0_f64;

    for ((member_id, _, r), &w) in member_reports.iter().zip(norm_weights.iter()) {
        let rnof = report_runoff_series(r);
        let t0 = r.summary.t0_index.min(rnof.len());
        let peak_runoff = if r.summary.colm_executed {
            r.summary.colm_runoff_peak_mm_h
        } else {
            rnof.get(t0..)
                .unwrap_or(rnof)
                .iter()
                .copied()
                .fold(0.0_f64, f64::max)
        };
        let peak_discharge_m3s = if let Some(reg) = r.regional.as_ref() {
            let dom_peak = reg
                .domain_total_outflow_m3s
                .get(r.summary.t0_index.min(reg.domain_total_outflow_m3s.len())..)
                .unwrap_or(&reg.domain_total_outflow_m3s)
                .iter()
                .copied()
                .fold(0.0_f64, f64::max);
            let peak = dom_peak.max(reg.outlet_discharge_peak_m3s);
            if reg.hydro_coupled || peak > 0.0 {
                Some(round_q(peak))
            } else {
                None
            }
        } else if r.summary.hydro_coupled || !r.series.routed_discharge_m3s.is_empty() {
            let qt0 = r.summary.t0_index.min(r.series.routed_discharge_m3s.len());
            let series_peak = r.series.routed_discharge_m3s[qt0..]
                .iter()
                .copied()
                .fold(0.0_f64, f64::max);
            Some(round_q(
                r.summary.routed_discharge_peak_m3s.max(series_peak),
            ))
        } else {
            None
        };
        if let Some(pq) = peak_discharge_m3s {
            peak_q_samples.push((pq, w));
        }

        let min_slope_fos = r
            .regional
            .as_ref()
            .and_then(|reg| reg.min_slope_fos)
            .or(r.summary.min_slope_fos)
            .map(round2);
        if let Some(fos) = min_slope_fos {
            min_fos_samples.push((fos, w));
        }

        let (overall_risk_level, overall_risk_score) = report_overall_risk(r);
        let rank = risk_rank(&overall_risk_level);
        if rank >= 2 {
            w_warning += w;
        }
        if rank >= 3 {
            w_danger += w;
        }

        members.push(HydroEnsembleMemberSummary {
            member_id: member_id.clone(),
            weight: round3(w),
            forecast_precip_total_mm: round2(r.summary.forecast_precip_total_mm),
            peak_runoff_mm_h: round3(peak_runoff),
            peak_discharge_m3s,
            peak_soil_sat_pct: round1(r.summary.saturation_peak_pct),
            min_slope_fos,
            overall_risk_level,
            overall_risk_score,
        });
    }

    let peak_discharge_quantiles_m3s = if !peak_q_samples.is_empty() {
        Some([
            round_q(weighted_quantile(&peak_q_samples, 0.10)?),
            round_q(weighted_quantile(&peak_q_samples, 0.50)?),
            round_q(weighted_quantile(&peak_q_samples, 0.90)?),
        ])
    } else {
        None
    };

    let min_fos_quantiles = if !min_fos_samples.is_empty() {
        Some([
            round2(weighted_quantile(&min_fos_samples, 0.10)?),
            round2(weighted_quantile(&min_fos_samples, 0.50)?),
            round2(weighted_quantile(&min_fos_samples, 0.90)?),
        ])
    } else {
        None
    };

    Some(HydroEnsembleSpread {
        propagation_mode: propagation_mode.to_string(),
        member_count: n_members,
        discharge_p10_m3s,
        discharge_p50_m3s,
        discharge_p90_m3s,
        runoff_p10_mm_h,
        runoff_p50_mm_h,
        runoff_p90_mm_h,
        peak_discharge_quantiles_m3s,
        min_fos_quantiles,
        prob_warning_or_higher_pct: round1(w_warning * 100.0),
        prob_danger_pct: round1(w_danger * 100.0),
        members,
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

/// Apply single-point 1-unit-catchment routing (`m^3/s`) and `FloodplainCurve` inundation
/// using native CoLM `GridRiverLakeFlow` over a representative ~0.25° catchment element.
pub fn apply_point_hydro_coupling(report: &mut ForecastReport) {
    apply_point_hydro_coupling_with_soil(report, None, None);
}

/// Apply single-point `GridRiverLakeFlow` routing and coupled disaster-chain analysis
/// using explicit DEM elevation and materialized CoLM soil/slope hydraulics when available.
pub fn apply_point_hydro_coupling_with_soil(
    report: &mut ForecastReport,
    elevation_m_opt: Option<f64>,
    soil_hydraulics: Option<&crate::model_run::MaterializedSoilHydraulics>,
) {
    apply_point_hydro_coupling_with_state(report, elevation_m_opt, soil_hydraulics, None);
}

/// Apply single-point `GridRiverLakeFlow` routing and coupled disaster-chain analysis
/// using explicit DEM elevation, materialized CoLM soil/slope hydraulics, and optional
/// warm-restarted channel water storage (`m³`).
pub fn apply_point_hydro_coupling_with_state(
    report: &mut ForecastReport,
    elevation_m_opt: Option<f64>,
    soil_hydraulics: Option<&crate::model_run::MaterializedSoilHydraulics>,
    warm_channel_storage_m3: Option<f64>,
) {
    let n = report.series.epoch_s.len();
    if n == 0 {
        return;
    }
    let has_colm = report.series.colm_rnof_mm_h.len() == n;
    let rnof_vec: Vec<f64> = if has_colm {
        report.series.colm_rnof_mm_h.clone()
    } else {
        report.series.runoff_proxy_mm_h.clone()
    };

    let elev_m = soil_hydraulics
        .and_then(|s| s.elevation_m)
        .or(elevation_m_opt)
        .unwrap_or(50.0);
    let slope_deg = soil_hydraulics
        .and_then(|s| s.sloperatio)
        .map(|sr| sr.atan().to_degrees().clamp(0.2, 35.0))
        .unwrap_or_else(|| {
            derive_point_surface_spec(
                report.latitude,
                report.longitude,
                Some(elev_m),
                soil_hydraulics.and_then(|s| s.elvstd_m),
                None,
                report.summary.colm_landtype,
            )
            .sloperatio
            .atan()
            .to_degrees()
            .clamp(0.2, 25.0)
        });
    let warm_start_index = report
        .series
        .colm_valid_from_epoch_s
        .map(|valid_from| {
            report
                .series
                .epoch_s
                .partition_point(|&epoch| epoch < valid_from)
                .saturating_sub(1)
        })
        .unwrap_or(report.summary.t0_index);
    let rl = crate::grid_riverlake::solve_point_grid_riverlake_with_warm_at(
        report.latitude,
        elev_m,
        slope_deg,
        &rnof_vec,
        report.summary.t0_index,
        warm_channel_storage_m3,
        warm_start_index,
    );
    let t0 = report.summary.t0_index.min(n);

    let q_series: Vec<f64> = rl.discharge_m3s.iter().map(|&v| round_q(v)).collect();
    let fd_series: Vec<f64> = rl.flood_depth_m.iter().map(|&v| round3(v)).collect();
    let mut q_peak = 0.0_f64;
    let mut q_peak_time = None;
    let mut max_fd = 0.0_f64;
    let mut max_sr = 0.0_f64;

    for idx in t0..n {
        let qv = q_series[idx];
        if qv > q_peak {
            q_peak = qv;
            q_peak_time = report.series.time_iso.get(idx).cloned();
        }
        let fd = fd_series[idx];
        if fd > max_fd {
            max_fd = fd;
        }
        let sr = rl.stage_ratio.get(idx).copied().unwrap_or(0.0);
        if sr > max_sr {
            max_sr = sr;
        }
    }

    report.series.routed_discharge_m3s = q_series;
    report.series.flood_depth_m = fd_series;
    report.summary.hydro_coupled = true;
    report.summary.routed_discharge_peak_m3s = round_q(q_peak);
    report.summary.routed_discharge_peak_time = q_peak_time;
    report.summary.t0_channel_storage_m3 = Some(round2(rl.storage_at_t0_m3));

    let init_mode_hint = report
        .disaster_chain
        .as_ref()
        .map(|d| d.init_diagnostics.init_mode.clone())
        .unwrap_or_else(|| {
            if report.summary.colm_executed {
                "warm_spinup".to_string()
            } else {
                "nwp_proxy".to_string()
            }
        });
    let (fos_series, min_wet_fos, updated_chain) = compute_point_disaster_chain(
        &report.site_name,
        &report.series,
        &report.summary,
        &report.hazards,
        report.latitude,
        report.longitude,
        elev_m,
        soil_hydraulics,
        &init_mode_hint,
        q_peak,
        max_fd,
        max_sr,
        1,
    );
    report.series.min_slope_fos = fos_series;
    report.summary.min_slope_fos = Some(round2(min_wet_fos));
    report.summary.min_slope_fos_time = report.summary.colm_soil_sat_peak_time.clone();
    report.disaster_chain = Some(updated_chain);
    if let Some(flood) = report.hazards.iter_mut().find(|h| h.id == "flood") {
        let q_txt = fmt_q(q_peak);
        flood.detail_zh.push_str(&format!(
            " CoLM GridRiverLakeFlow 单单元河湖流演算峰值流量 {q_txt} m³/s，最大漫滩水深 {max_fd:.2} m（切换至区域/流域模式可启用多河系二维网格河湖流）。",
        ));
        flood.detail_en.push_str(&format!(
            " CoLM GridRiverLakeFlow 1-cell HLL routed peak {q_txt} m3/s, max floodplain depth {max_fd:.2} m (switch to BBox/Watershed for multi-basin network routing).",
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

/// Build a regional / catchment ForecastReport with optional native CoLM `GridRiverLakeFlow`
/// river-lake routing and secondary distributed infinite-slope stability (`FoS`) diagnostics.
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
    build_regional_forecast_report_with_chain(
        grid,
        site_name,
        source_id,
        source_label,
        past_days,
        forecast_days,
        forcing_nc_path,
        regional_colm,
        hydro_coupled,
        None,
        "warm_spinup",
    )
}

/// Build a full-chain regional ForecastReport with optional warm-restarted channel storage,
/// heterogeneous 10-layer soil-moisture wetting-front `FoS`, 6 physical sub-hazards,
/// multi-outlet coastal river routing, and automatic `>64`-cell horizon payload compaction.
#[allow(clippy::too_many_arguments)]
pub fn build_regional_forecast_report_with_chain(
    grid: &RegionalHourlyGrid,
    site_name: &str,
    source_id: &str,
    source_label: &str,
    past_days: u32,
    forecast_days: u32,
    forcing_nc_path: &str,
    regional_colm: Option<&RegionalColmOutputs>,
    hydro_coupled: bool,
    warm_channel_storage_m3: Option<&[f64]>,
    init_mode_hint: &str,
) -> Result<ForecastReport> {
    let mut mean_hourly = grid.domain_mean_hourly()?;
    mean_hourly.ensemble_members.clear();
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
        let runtime_dir_opt = report
            .summary
            .runtime_path
            .as_deref()
            .map(std::path::Path::new);
        Some(
            crate::grid_riverlake::solve_regional_grid_riverlake_with_runtime(
                grid,
                regional_colm,
                report.summary.t0_index,
                warm_channel_storage_m3,
                runtime_dir_opt,
            ),
        )
    } else {
        None
    };

    let nx = grid.nx();
    let t0_idx = report.summary.t0_index;
    let active_cells = grid.spec.active_cells();
    let n_active_cells = active_cells.len();
    let n_active_f = (n_active_cells.max(1)) as f64;
    let avg_cell_area_km2 = (grid.spec.active_area_km2() / n_active_f).max(1.0);
    let mut cell_summaries = Vec::with_capacity(n_active_cells);
    let mut at_risk_count = 0usize;
    let mut hotspot_idx = 0usize;
    let mut hotspot_score = -1.0_f64;

    // Track 6 sub-hazard peaks across the spatial domain
    let mut flash_peak = PeakTrack {
        score: 0.0,
        metric: 0.0,
        cell_id: None,
        peak_time: None,
    };
    let mut river_peak = PeakTrack {
        score: 0.0,
        metric: 0.0,
        cell_id: None,
        peak_time: None,
    };
    let mut urban_peak = PeakTrack {
        score: 0.0,
        metric: 0.0,
        cell_id: None,
        peak_time: None,
    };
    let mut slide_peak = PeakTrack {
        score: 0.0,
        metric: 5.0,
        cell_id: None,
        peak_time: None,
    };
    let mut drought_peak = PeakTrack {
        score: 0.0,
        metric: 1.0,
        cell_id: None,
        peak_time: None,
    };
    let mut snow_peak = PeakTrack {
        score: 0.0,
        metric: 0.0,
        cell_id: None,
        peak_time: None,
    };
    let mut max_caine_domain = 0.0_f64;
    let mut domain_min_slope_fos = vec![FOS_CAP; report.series.time_iso.len()];
    let mut domain_fos_min = FOS_CAP;
    let mut domain_fos_min_time_idx: Option<usize> = None;

    for &(iy, ix, lat, lon) in &active_cells {
        let flat_idx = iy * nx + ix;
        let cell_id = format!("({iy},{ix})");
        let hourly = grid.cell_data[flat_idx]
            .as_ref()
            .expect("active cell has hourly data");
        let cell_colm = regional_colm.and_then(|rc| rc.cell_outputs[flat_idx].as_ref());
        let cell_surface =
            regional_colm.and_then(|rc| rc.cell_surfaces.get(flat_idx).and_then(|s| *s));
        let soil_class = cell_surface.map(|s| s.soil_class).unwrap_or_else(|| {
            classify_soil_physiographic(lat, hourly.elevation_m.unwrap_or(50.0))
        });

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

        let cell_series_src = cell_report.series;
        let n_steps = cell_series_src.time_iso.len();
        let eval_t0 = cell_report.summary.t0_index.min(n_steps);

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
        let base_drought_score = score_of("drought");

        let cell_runoff_series: Vec<f64> =
            if cell_report.summary.colm_executed && !cell_series_src.colm_rnof_mm_h.is_empty() {
                cell_series_src.colm_rnof_mm_h.clone()
            } else {
                cell_series_src.runoff_proxy_mm_h.clone()
            };
        let cell_sat_series: Vec<f64> =
            if cell_report.summary.colm_executed && !cell_series_src.colm_soil_sat_pct.is_empty() {
                cell_series_src.colm_soil_sat_pct.clone()
            } else {
                cell_series_src.saturation_proxy_pct.clone()
            };

        let eff_hyd = cell_surface
            .as_ref()
            .and_then(|s| s.soil_hydraulics.as_ref())
            .or_else(|| cell_colm.and_then(|c| c.soil_hydraulics.as_ref()));

        let (paw_fraction_min, paw_drought_score) = compute_cell_paw_and_drought(
            &cell_series_src.temp_c,
            &cell_series_src.sw_down_w_m2,
            &cell_series_src.colm_rnet_w_m2,
            &cell_series_src.colm_etr_mm_h,
            &cell_series_src.precip_mm_h,
            &cell_series_src.colm_h2osoi_root_m3m3,
            &cell_sat_series,
            soil_class,
            eff_hyd,
            eval_t0,
        );
        let drought_score = base_drought_score.max(paw_drought_score);

        // Compute 3h/6h rainfall & native CoLM ponding/saturation-excess runoff metrics from eval_t0
        let mut max_3h_rain_mm = 0.0_f64;
        let mut max_6h_rain_mm = 0.0_f64;
        let mut wdsrf_peak_m = 0.0_f64;
        let mut rsur_ie_3h_max = 0.0_f64;
        let mut rsur_se_6h_max = 0.0_f64;
        let mut frcsat_peak = 0.0_f64;
        let has_native_pond_vars = cell_report.summary.colm_executed
            && (!cell_series_src.colm_wdsrf_mm.is_empty()
                || !cell_series_src.colm_rsur_ie_mm_h.is_empty()
                || !cell_series_src.colm_rsur_se_mm_h.is_empty());
        let mut max_1h_time = cell_report.summary.max_precip_1h_time.clone();
        for t in eval_t0..n_steps {
            let s3: f64 = cell_series_src.precip_mm_h[t.saturating_sub(2)..=t]
                .iter()
                .sum();
            let s6: f64 = cell_series_src.precip_mm_h[t.saturating_sub(5)..=t]
                .iter()
                .sum();
            if s3 > max_3h_rain_mm {
                max_3h_rain_mm = s3;
                if max_1h_time.is_none() {
                    max_1h_time = cell_series_src.time_iso.get(t).cloned();
                }
            }
            if s6 > max_6h_rain_mm {
                max_6h_rain_mm = s6;
            }
            if let Some(&wd_mm) = cell_series_src.colm_wdsrf_mm.get(t) {
                wdsrf_peak_m = wdsrf_peak_m.max((wd_mm / 1000.0).max(0.0));
            }
            if cell_series_src.colm_rsur_ie_mm_h.len() == n_steps {
                let ie3: f64 = cell_series_src.colm_rsur_ie_mm_h[t.saturating_sub(2)..=t]
                    .iter()
                    .sum();
                rsur_ie_3h_max = rsur_ie_3h_max.max(ie3);
            }
            if cell_series_src.colm_rsur_se_mm_h.len() == n_steps {
                let se6: f64 = cell_series_src.colm_rsur_se_mm_h[t.saturating_sub(5)..=t]
                    .iter()
                    .sum();
                rsur_se_6h_max = rsur_se_6h_max.max(se6);
            }
            if let Some(&f_sat) = cell_series_src.colm_frcsat.get(t) {
                frcsat_peak = frcsat_peak.max(f_sat.clamp(0.0, 1.0));
            }
        }

        let impervious_frac = eff_hyd
            .map(|h| h.urban_fraction)
            .filter(|u| *u > 0.0)
            .or_else(|| cell_surface.map(|s| s.impervious_frac))
            .unwrap_or_else(|| {
                if hourly.elevation_m.unwrap_or(50.0) <= 40.0 {
                    0.24
                } else {
                    0.06
                }
            });
        let cap_1h = (26.0 - 12.0 * impervious_frac).max(12.0);
        let excess_3h = (max_3h_rain_mm - 2.4 * cap_1h).max(0.0);

        let (
            slope_deg,
            drainage_area_km2,
            routed_discharge_peak_m3s,
            peak_stage_ratio,
            peak_flood_depth_m,
            slope_fos_min,
            flow_to_iy,
            flow_to_ix,
            cell_routed_series,
            cell_flood_series,
            cell_fos_series,
            flash_flood_score,
            river_flood_score,
            urban_waterlogging_score,
        ) = if let Some(ref sol) = hydro_sol {
            let slp = round2(sol.slopes_deg[flat_idx]);
            let da = round1(sol.drainage_area_km2[flat_idx]);
            let q_pk = round_q(sol.routed_discharge_peak_m3s[flat_idx]);
            let sr_pk = round2(sol.peak_stage_ratio[flat_idx]);
            let fd_pk = round2(sol.peak_flood_depth_m[flat_idx]);
            let to_iy = sol.flow_to_iy[flat_idx];
            let to_ix = sol.flow_to_ix[flat_idx];

            let (fos_vec, caine_r) = compute_wetting_front_fos_series(
                sol.slopes_deg[flat_idx],
                cell_surface.as_ref(),
                eff_hyd,
                soil_class,
                &cell_series_src.soil_moisture_layers_m3m3,
                &cell_sat_series,
                &cell_series_src.colm_zwt_m,
                &cell_series_src.colm_qinfl_mm_h,
                &cell_series_src.precip_mm_h,
                n_steps,
            );
            if caine_r > max_caine_domain {
                max_caine_domain = caine_r;
            }
            for (t, &fval) in fos_vec.iter().enumerate() {
                if let Some(slot) = domain_min_slope_fos.get_mut(t) {
                    if fval < *slot {
                        *slot = fval;
                    }
                }
                if t >= eval_t0 && fval < domain_fos_min {
                    domain_fos_min = fval;
                    domain_fos_min_time_idx = Some(t);
                }
            }
            let min_wet_fos = fos_vec[eval_t0..].iter().copied().fold(FOS_CAP, f64::min);
            let fos = round2(min_wet_fos);

            let norm_area = (avg_cell_area_km2 * da.max(avg_cell_area_km2))
                .sqrt()
                .max(1.0);
            let q_eq_mm_h = (q_pk * 3.6) / norm_area;
            let routed_flood_score = (q_eq_mm_h * 18.0).clamp(0.0, 100.0);
            flood_score = flood_score.max(round1(routed_flood_score));

            let is_headwater = da <= 2500.0 || slp >= 1.2;
            let flash_s = if is_headwater {
                let raw = if has_native_pond_vars {
                    (rsur_se_6h_max * 1.1)
                        + (rsur_ie_3h_max * 0.9)
                        + (frcsat_peak * 18.0)
                        + (cell_report.summary.colm_runoff_peak_mm_h * 7.5)
                        + (sr_pk * 22.0)
                } else {
                    (max_6h_rain_mm * 0.45)
                        + (cell_report.summary.colm_runoff_peak_mm_h * 7.5)
                        + (sr_pk * 22.0)
                };
                round1(raw.clamp(0.0, 100.0))
            } else if has_native_pond_vars {
                round1(((rsur_se_6h_max * 0.7) + (frcsat_peak * 12.0)).clamp(0.0, 65.0))
            } else {
                round1((max_6h_rain_mm * 0.25).clamp(0.0, 65.0))
            };
            let river_s = if da >= 800.0 {
                round1(((sr_pk * 42.0) + (fd_pk * 35.0)).clamp(0.0, 100.0))
            } else {
                round1((sr_pk * 25.0).clamp(0.0, 70.0))
            };
            let ponding_m = if has_native_pond_vars {
                wdsrf_peak_m.max((rsur_ie_3h_max / 1000.0) * (0.45 + 0.55 * impervious_frac))
            } else {
                (excess_3h / 1000.0) * (0.35 + 0.65 * impervious_frac)
            };
            let combined_fd = round2(fd_pk + ponding_m);
            let urban_s = round1(
                if has_native_pond_vars {
                    (wdsrf_peak_m * 180.0)
                        + (rsur_ie_3h_max * (1.2 + 1.5 * impervious_frac))
                        + (combined_fd * 24.0)
                } else {
                    (excess_3h * (0.8 + 1.2 * impervious_frac))
                        + ((cell_report.summary.max_precip_1h_mm - cap_1h).max(0.0) * 1.4)
                        + (combined_fd * 24.0)
                }
                .clamp(0.0, 100.0),
            );
            flood_score = flood_score.max(flash_s).max(river_s).max(urban_s);

            let caine_boost = if slp >= 0.45 && caine_r >= 0.85 {
                ((caine_r - 0.85) * 40.0).clamp(0.0, 28.0)
            } else {
                0.0
            };
            if fos < 2.0 {
                let fos_slide_score = (((2.0 - fos) / 0.9 * 100.0) + caine_boost).clamp(0.0, 100.0);
                landslide_score = landslide_score.max(round1(fos_slide_score));
            } else if caine_boost > 0.0 {
                landslide_score = landslide_score.max(round1(caine_boost));
            }

            let q_vec = sol
                .cell_routed_discharge_m3s
                .get(flat_idx)
                .map(|v| v.iter().map(|&q| round_q(q)).collect())
                .unwrap_or_default();
            let fd_vec = sol
                .cell_flood_depth_m
                .get(flat_idx)
                .map(|v| v.iter().map(|&d| round3(d)).collect())
                .unwrap_or_default();

            (
                slp,
                da,
                q_pk,
                sr_pk,
                combined_fd.max(fd_pk),
                fos,
                to_iy,
                to_ix,
                q_vec,
                fd_vec,
                fos_vec,
                flash_s,
                river_s,
                urban_s,
            )
        } else {
            let (_, caine_r) = compute_wetting_front_fos_series(
                0.0,
                cell_surface.as_ref(),
                eff_hyd,
                soil_class,
                &cell_series_src.soil_moisture_layers_m3m3,
                &cell_sat_series,
                &cell_series_src.colm_zwt_m,
                &cell_series_src.colm_qinfl_mm_h,
                &cell_series_src.precip_mm_h,
                n_steps,
            );
            if caine_r > max_caine_domain {
                max_caine_domain = caine_r;
            }
            let ponding_m = round2(if has_native_pond_vars {
                wdsrf_peak_m.max((rsur_ie_3h_max / 1000.0) * (0.45 + 0.55 * impervious_frac))
            } else {
                (excess_3h / 1000.0) * (0.35 + 0.65 * impervious_frac)
            });
            let flash_s = round1(
                if has_native_pond_vars {
                    (rsur_se_6h_max * 1.1)
                        + (rsur_ie_3h_max * 0.9)
                        + (frcsat_peak * 18.0)
                        + cell_report.summary.colm_runoff_peak_mm_h * 6.0
                } else {
                    (max_6h_rain_mm * 0.45) + cell_report.summary.colm_runoff_peak_mm_h * 6.0
                }
                .clamp(0.0, 100.0),
            );
            let urban_s = round1(
                if has_native_pond_vars {
                    (wdsrf_peak_m * 180.0)
                        + (rsur_ie_3h_max * (1.2 + 1.5 * impervious_frac))
                        + ponding_m * 20.0
                } else {
                    (excess_3h * (0.8 + 1.2 * impervious_frac)) + ponding_m * 20.0
                }
                .clamp(0.0, 100.0),
            );
            flood_score = flood_score.max(flash_s).max(urban_s);
            (
                0.0,
                0.0,
                0.0,
                0.0,
                ponding_m,
                5.0,
                None,
                None,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                flash_s,
                0.0,
                urban_s,
            )
        };

        if slope_fos_min < slide_peak.metric || landslide_score > slide_peak.score {
            if landslide_score >= slide_peak.score {
                slide_peak.score = landslide_score;
                slide_peak.cell_id = Some(cell_id.clone());
                slide_peak.peak_time = cell_report
                    .summary
                    .colm_soil_sat_peak_time
                    .clone()
                    .or_else(|| max_1h_time.clone());
            }
            if slope_fos_min < slide_peak.metric {
                slide_peak.metric = slope_fos_min;
            }
        }
        if flash_flood_score > flash_peak.score {
            flash_peak = PeakTrack {
                score: flash_flood_score,
                metric: max_6h_rain_mm,
                cell_id: Some(cell_id.clone()),
                peak_time: max_1h_time.clone(),
            };
        }
        if river_flood_score > river_peak.score || peak_flood_depth_m > river_peak.metric {
            if river_flood_score >= river_peak.score {
                river_peak.score = river_flood_score;
                river_peak.cell_id = Some(cell_id.clone());
                river_peak.peak_time = max_1h_time.clone();
            }
            if peak_flood_depth_m > river_peak.metric {
                river_peak.metric = peak_flood_depth_m;
            }
        }
        if urban_waterlogging_score > urban_peak.score {
            urban_peak = PeakTrack {
                score: urban_waterlogging_score,
                metric: peak_flood_depth_m,
                cell_id: Some(cell_id.clone()),
                peak_time: max_1h_time.clone(),
            };
        }
        if paw_fraction_min < drought_peak.metric || drought_score > drought_peak.score {
            if drought_score >= drought_peak.score {
                drought_peak.score = drought_score;
                drought_peak.cell_id = Some(cell_id.clone());
            }
            if paw_fraction_min < drought_peak.metric {
                drought_peak.metric = paw_fraction_min;
            }
        }
        if snowmelt_score > snow_peak.score {
            snow_peak = PeakTrack {
                score: snowmelt_score,
                metric: cell_report.summary.colm_scv_peak_mm,
                cell_id: Some(cell_id.clone()),
                peak_time: max_1h_time.clone(),
            };
        }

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
            peak_flood_depth_m,
            peak_stage_ratio,
            flash_flood_score,
            urban_waterlogging_score,
            paw_fraction_min,
            soil_class: soil_class.label().to_string(),
            ensemble_precip_p10_mm: hourly.total_precip_quantiles_mm.map(|v| round1(v.0)),
            ensemble_precip_p50_mm: hourly.total_precip_quantiles_mm.map(|v| round1(v.1)),
            ensemble_precip_p90_mm: hourly.total_precip_quantiles_mm.map(|v| round1(v.2)),
            prob_24h_ge25_pct: hourly.prob_24h_ge25_pct.map(round1),
            prob_24h_ge50_pct: hourly.prob_24h_ge50_pct.map(round1),
            ensemble_discharge_p10_m3s: None,
            ensemble_discharge_p90_m3s: None,
            prob_hydro_exceed_pct: None,
            landtype: cell_report.summary.colm_landtype,
            hazards: cell_hazards,
            cell_series: Some(RegionalCellSeries {
                colm_valid_from_epoch_s: cell_series_src.colm_valid_from_epoch_s,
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
                flood_depth_m: cell_flood_series,
            }),
        });
    }

    // Payload compaction for high-resolution grids (>64 cells): keep full 10 soil layers on the
    // top 16 risk hotspot cells and compact to 4 representative soil horizons [1, 4, 6, 8] elsewhere
    // while retaining full hourly surface & discharge trajectories for smooth map playback.
    if cell_summaries.len() > 64 {
        let mut ranked_indices: Vec<usize> = (0..cell_summaries.len()).collect();
        ranked_indices.sort_by(|&a, &b| {
            cell_summaries[b]
                .overall_score
                .total_cmp(&cell_summaries[a].overall_score)
        });
        let mut is_top_hotspot = vec![false; cell_summaries.len()];
        for &idx in ranked_indices.iter().take(16) {
            is_top_hotspot[idx] = true;
        }
        const COMPACT_IDX: [usize; 4] = [0, 3, 5, 7];
        for (i, cell) in cell_summaries.iter_mut().enumerate() {
            if is_top_hotspot[i] {
                continue;
            }
            if let Some(ref mut cs) = cell.cell_series {
                if cs.soil_moisture_layers_m3m3.len() == 10 {
                    cs.soil_layer_depths_cm = COMPACT_IDX
                        .iter()
                        .filter_map(|&l| cs.soil_layer_depths_cm.get(l).copied())
                        .collect();
                    cs.soil_moisture_layers_m3m3 = COMPACT_IDX
                        .iter()
                        .filter_map(|&l| cs.soil_moisture_layers_m3m3.get(l).cloned())
                        .collect();
                    cs.soil_temp_layers_c = COMPACT_IDX
                        .iter()
                        .filter_map(|&l| cs.soil_temp_layers_c.get(l).cloned())
                        .collect();
                }
            }
        }
    }

    let n_active = cell_summaries.len().max(1);
    let hotspot = &cell_summaries[hotspot_idx];
    let hotspot_lat = hotspot.lat;
    let hotspot_lon = hotspot.lon;
    let hotspot_level = hotspot.overall_level.clone();
    let hotspot_score_val = hotspot.overall_score;
    let area_at_risk_pct = round1((at_risk_count as f64) / (n_active as f64) * 100.0);

    let max_inundation_depth_m = round2(
        cell_summaries
            .iter()
            .map(|c| c.peak_flood_depth_m)
            .fold(0.0_f64, f64::max),
    );

    let (
        outlet_lat,
        outlet_lon,
        outlet_discharge_peak_m3s,
        min_slope_fos,
        outlets,
        domain_total_outflow_m3s,
        t0_channel_storage_m3,
        domain_peak_outflow_m3s,
    ) = if let Some(ref sol) = hydro_sol {
        let outlet_peak_q = round_q(sol.outlet_discharge_peak_m3s);
        let domain_min_fos = round2(domain_fos_min.min(slide_peak.metric));
        let q_peak_time = sol
            .outlet_discharge_peak_time_idx
            .and_then(|idx| report.series.time_iso.get(idx).cloned());
        let fos_min_time =
            domain_fos_min_time_idx.and_then(|idx| report.series.time_iso.get(idx).cloned());

        report.series.routed_discharge_m3s = sol
            .outlet_discharge_m3s
            .iter()
            .map(|&v| round_q(v))
            .collect();
        report.series.min_slope_fos = domain_min_slope_fos.iter().map(|&v| round2(v)).collect();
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
            let q_txt = fmt_q(outlet_peak_q);
            flood.detail_zh.push_str(&format!(
                " CoLM GridRiverLakeFlow 原生河湖流主出口 ({:.2}°N, {:.2}°E) 峰值流量 {q_txt} m³/s，多流域口门 {} 个，最大漫滩淹没 {:.2} m。",
                sol.outlet_lat, sol.outlet_lon, sol.outlets.len(), max_inundation_depth_m
            ));
            flood.detail_en.push_str(&format!(
                " CoLM GridRiverLakeFlow outlet ({:.2}N, {:.2}E) peak Q {q_txt} m3/s across {} outlets; max inundation {:.2} m.",
                sol.outlet_lat, sol.outlet_lon, sol.outlets.len(), max_inundation_depth_m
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
                " 分布式 10 层湿润锋边坡稳定最小安全系数 FoS = {:.2}（Caine I–D 比 {:.2}）。",
                domain_min_fos, max_caine_domain
            ));
            slide.detail_en.push_str(&format!(
                " Distributed 10-layer wetting-front minimum FoS = {:.2} (Caine I-D ratio {:.2}).",
                domain_min_fos, max_caine_domain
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
                0.45,
                0.65,
                0.95,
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

        let total_outflow: Vec<f64> = sol
            .domain_total_outflow_m3s
            .iter()
            .map(|&v| round_q(v))
            .collect();
        let peak_total_q = round_q(
            total_outflow
                .get(t0_idx..)
                .unwrap_or(&total_outflow)
                .iter()
                .copied()
                .fold(0.0_f64, f64::max),
        );

        (
            Some(round3(sol.outlet_lat)),
            Some(round3(sol.outlet_lon)),
            outlet_peak_q,
            Some(domain_min_fos),
            sol.outlets.clone(),
            total_outflow,
            sol.storage_at_t0_m3.clone(),
            peak_total_q.max(outlet_peak_q),
        )
    } else {
        (
            None,
            None,
            0.0,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            0.0,
        )
    };

    let init_diagnostics = if let Some(rc) = regional_colm {
        rc.init_diagnostics.clone()
    } else {
        let has_4 = !report.series.soil_layer_depths_cm.is_empty()
            && report
                .series
                .soil_layer_depths_cm
                .last()
                .copied()
                .unwrap_or(0.0)
                > 150.0;
        ForecastInitDiagnostics {
            init_mode: init_mode_hint.to_string(),
            source_kind: "nwp_fast_proxy".to_string(),
            matched_warm_cells: 0,
            total_active_cells: n_active_cells,
            assimilated_4layer_soil: has_4,
            assimilated_snowpack: true,
            hydrated_hydraulic_equilibrium: false,
            heterogeneous_soil_classes: cell_summaries
                .iter()
                .map(|c| c.soil_class.clone())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            warm_snapshot_path: None,
            surface_source: Some("nwp_fast_proxy".to_string()),
            rawdata_path: None,
        }
    };

    report.disaster_chain = Some(assemble_disaster_chain_summary(
        init_diagnostics,
        &flash_peak,
        &river_peak,
        &urban_peak,
        &slide_peak,
        &drought_peak,
        &snow_peak,
        outlets.len(),
        domain_peak_outflow_m3s,
        max_inundation_depth_m,
        min_slope_fos.unwrap_or(slide_peak.metric),
        round2(max_caine_domain),
    ));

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
        hotspot_lat,
        hotspot_lon,
        hotspot_level,
        hotspot_score: hotspot_score_val,
        polygon: grid.spec.polygon.clone(),
        hydro_coupled,
        outlet_lat,
        outlet_lon,
        outlet_discharge_peak_m3s,
        min_slope_fos,
        max_prob_24h_ge25_pct,
        max_prob_24h_ge50_pct,
        outlets,
        domain_total_outflow_m3s,
        max_inundation_depth_m,
        t0_channel_storage_m3,
        cells: cell_summaries,
    });

    if grid.ensemble_members.len() >= 2 {
        let mut member_reports = Vec::with_capacity(grid.ensemble_members.len());
        for mem_grid in &grid.ensemble_members {
            let child_grid = grid.member_as_grid(mem_grid);
            let child_report = build_regional_forecast_report_with_chain(
                &child_grid,
                site_name,
                &mem_grid.member_id,
                &mem_grid.member_id,
                past_days,
                forecast_days,
                forcing_nc_path,
                None,
                hydro_coupled,
                warm_channel_storage_m3,
                init_mode_hint,
            )?;
            member_reports.push((mem_grid.member_id.clone(), mem_grid.weight, child_report));
        }
        report.hydro_ensemble =
            build_hydro_ensemble_spread("grid_riverlake_nonlinear", &member_reports);
        populate_regional_cell_ensemble_metrics(&mut report, &member_reports);
    }

    Ok(report)
}

/// Populate per-grid-cell ensemble discharge quantiles (`P10`/`P90`) and
/// hydrological warning exceedance probabilities from member regional reports.
pub fn populate_regional_cell_ensemble_metrics(
    report: &mut ForecastReport,
    member_reports: &[(String, f64, ForecastReport)],
) {
    if member_reports.len() < 2 {
        return;
    }
    let Some(reg) = report.regional.as_mut() else {
        return;
    };
    let raw_w_sum: f64 = member_reports
        .iter()
        .map(|(_, w, _)| if w.is_finite() && *w > 0.0 { *w } else { 0.0 })
        .sum();
    let n_mem = member_reports.len();
    let norm_weights: Vec<f64> = member_reports
        .iter()
        .map(|(_, w, _)| {
            if raw_w_sum > 0.0 && w.is_finite() && *w > 0.0 {
                *w / raw_w_sum
            } else {
                1.0 / (n_mem as f64)
            }
        })
        .collect();

    for cell in &mut reg.cells {
        let mut q_samples = Vec::new();
        let mut w_exceed = 0.0_f64;
        let mut w_cov = 0.0_f64;
        for ((_, _, m_rep), &w) in member_reports.iter().zip(norm_weights.iter()) {
            let Some(m_reg) = m_rep.regional.as_ref() else {
                continue;
            };
            let Some(mc) = m_reg
                .cells
                .iter()
                .find(|c| c.iy == cell.iy && c.ix == cell.ix)
            else {
                continue;
            };
            w_cov += w;
            let qv = if reg.hydro_coupled || mc.routed_discharge_peak_m3s > 0.0 {
                mc.routed_discharge_peak_m3s
            } else {
                mc.colm_runoff_peak_mm_h
            };
            if qv.is_finite() {
                q_samples.push((qv, w));
            }
            if risk_rank(&mc.overall_level) >= 2
                || mc.flood_score >= 45.0
                || mc.peak_flood_depth_m >= 0.05
            {
                w_exceed += w;
            }
        }
        if !q_samples.is_empty() {
            cell.ensemble_discharge_p10_m3s = weighted_quantile(&q_samples, 0.10).map(round_q);
            cell.ensemble_discharge_p90_m3s = weighted_quantile(&q_samples, 0.90).map(round_q);
        }
        if w_cov > 0.0 {
            cell.prob_hydro_exceed_pct = Some(round1((w_exceed / w_cov * 100.0).clamp(0.0, 100.0)));
        }
    }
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
    fn unavailable_ensemble_probabilities_are_not_reported_as_zero() {
        let mut data = synthetic_hourly(72, 48, 2.0);
        data.ensemble_member_count = Some(51);
        data.total_precip_quantiles_mm = Some((12.0, 24.0, 36.0));
        data.prob_24h_ge25_pct = None;
        data.prob_24h_ge50_pct = None;
        data.precip_prob_ge3_pct = vec![Some(20.0); data.time.len()];
        data.precip_prob_ge3_pct[48..].fill(None);
        let report =
            build_forecast_report(&data, "site", "ensemble", "ensemble", 23.0, 113.0, 1, 2, "")
                .unwrap();
        let flood = report.hazards.iter().find(|h| h.id == "flood").unwrap();
        assert!(flood.detail_zh.contains("P10–P90"));
        assert!(!flood.detail_zh.contains("概率"));
        assert!(!flood.detail_en.contains("P(24h"));
        assert!(report.series.precip_prob_ge3_pct.is_empty());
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
                surface_source: "terrain_climate_fallback".into(),
                rawdata_path: None,
                runtime_path: None,
                model_id: None,
                model_revision: None,
                hybrid_enabled: false,
                applied_parameter_count: 0,
                t0_restart_nc: None,
                simulation_start_epoch_s: None,
            },
            soil_hydraulics: None,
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
            zwt_m: vec![],
            wa_mm: vec![],
            wdsrf_mm: vec![],
            frcsat: vec![],
            rsur_ie_mm_h: vec![],
            rsur_se_mm_h: vec![],
            forc_snow_mm_h: vec![],
            fevpg_mm_h: vec![],
            fsno: vec![],
            snowmelt_mm_h: vec![],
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
                surface_source: "terrain_climate_fallback".into(),
                rawdata_path: None,
                runtime_path: None,
                model_id: None,
                model_revision: None,
                hybrid_enabled: false,
                applied_parameter_count: 0,
                t0_restart_nc: None,
                simulation_start_epoch_s: None,
            },
            soil_hydraulics: None,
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
            zwt_m: vec![],
            wa_mm: vec![],
            wdsrf_mm: vec![],
            frcsat: vec![],
            rsur_ie_mm_h: vec![],
            rsur_se_mm_h: vec![],
            forc_snow_mm_h: vec![],
            fevpg_mm_h: vec![],
            fsno: vec![],
            snowmelt_mm_h: vec![],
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

    #[test]
    fn builds_full_disaster_chain_with_6_subhazards_and_compacts_large_grids() {
        // 1. Single-point mode populates 6 sub-hazards & updates on hydro coupling
        let point_data = synthetic_hourly(72, 48, 28.0);
        let mut point_report = build_forecast_report(
            &point_data,
            "Guangzhou_Pt",
            "ecmwf_ifs_official",
            "ECMWF IFS 0.25°",
            23.13,
            113.26,
            1,
            2,
            "out/gz.nc",
        )
        .unwrap();
        let pt_chain = point_report
            .disaster_chain
            .as_ref()
            .expect("single-point disaster_chain should be populated");
        assert_eq!(pt_chain.sub_hazards.len(), 6);
        let pt_ids: Vec<&str> = pt_chain.sub_hazards.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            pt_ids,
            vec![
                "flash_flood",
                "river_flood",
                "urban_waterlogging",
                "landslide",
                "drought",
                "snowmelt",
            ]
        );
        apply_point_hydro_coupling(&mut point_report);
        let coupled_pt_chain = point_report.disaster_chain.as_ref().unwrap();
        assert_eq!(coupled_pt_chain.multi_outlet_count, 1);
        assert!(coupled_pt_chain.domain_peak_outflow_m3s > 0.0);

        // 2. Large >64-cell (8x9 = 72 cells) regional grid with 10-layer CoLM outputs
        let bbox = crate::region::BoundingBox::validated(22.0, 112.0, 23.75, 114.0).unwrap();
        let spec = crate::region::RegionalGridSpec::build(
            crate::region::SpatialDomainKind::Bbox,
            bbox,
            Some(0.25),
            None,
        )
        .unwrap();
        assert_eq!(spec.ny(), 8);
        assert_eq!(spec.nx(), 9);
        let n_active = spec.active_count();
        assert_eq!(n_active, 72);

        let n_hours = 48_usize;
        let mut active_series = Vec::with_capacity(n_active);
        let mut cell_outputs = Vec::with_capacity(n_active);
        let mut cell_surfaces = Vec::with_capacity(n_active);

        for idx in 0..n_active {
            let iy = idx / spec.nx();
            let ix = idx % spec.nx();
            let mut h = synthetic_hourly(n_hours, 30, if idx == 40 { 32.0 } else { 8.0 });
            h.elevation_m = Some(30.0 + (iy as f64) * 280.0 + (ix as f64) * 60.0);
            active_series.push(h);

            // Synthetic 10-layer CoLM output with perched shallow saturation on cell 40
            let moist_layers: Vec<Vec<f64>> = (0..10)
                .map(|l| {
                    let base = if idx == 40 && l == 5 { 0.43 } else { 0.30 };
                    vec![base; n_hours]
                })
                .collect();
            let temp_layers: Vec<Vec<f64>> = (0..10)
                .map(|l| vec![20.0 - l as f64 * 0.2; n_hours])
                .collect();
            cell_outputs.push(Some(ColmHourlyOutputs {
                metadata: crate::model_run::ColmRunMetadata {
                    case_dir: "/tmp/gd".into(),
                    case_name: format!("gd_{idx}"),
                    runtime_ms: 15,
                    landtype: 2,
                    runoff_scheme: 3,
                    init_mode: "warm_restart".into(),
                    history_files: vec![],
                    matched_steps: n_hours,
                    surface_source: "terrain_climate_fallback".into(),
                    rawdata_path: None,
                    runtime_path: None,
                    model_id: None,
                    model_revision: None,
                    hybrid_enabled: false,
                    applied_parameter_count: 0,
                    t0_restart_nc: None,
                    simulation_start_epoch_s: None,
                },
                soil_hydraulics: None,
                rsur_mm_h: vec![if idx == 40 { 8.5 } else { 1.2 }; n_hours],
                rsub_mm_h: vec![0.35; n_hours],
                rnof_mm_h: vec![if idx == 40 { 8.85 } else { 1.55 }; n_hours],
                qinfl_mm_h: vec![2.5; n_hours],
                h2osoi_surf_m3m3: vec![0.38; n_hours],
                h2osoi_root_m3m3: vec![if idx == 40 { 0.41 } else { 0.29 }; n_hours],
                soil_sat_pct: vec![if idx == 40 { 89.0 } else { 64.0 }; n_hours],
                scv_mm: vec![0.0; n_hours],
                snowdp_m: vec![0.0; n_hours],
                t_grnd_c: vec![22.0; n_hours],
                lfevpa_w_m2: vec![45.0; n_hours],
                fsena_w_m2: vec![18.0; n_hours],
                rnet_w_m2: vec![130.0; n_hours],
                etr_mm_h: vec![0.08; n_hours],
                zwt_m: vec![],
                wa_mm: vec![],
                wdsrf_mm: vec![],
                frcsat: vec![],
                rsur_ie_mm_h: vec![],
                rsur_se_mm_h: vec![],
                forc_snow_mm_h: vec![],
                fevpg_mm_h: vec![],
                fsno: vec![],
                snowmelt_mm_h: vec![],
                soil_liq_layers_m3m3: moist_layers,
                soil_temp_layers_c: temp_layers,
            }));
            cell_surfaces.push(Some(crate::model_run::RegionalCellSurfaceSpec {
                landtype: 2,
                sloperatio: 0.08 + (iy as f64) * 0.02,
                elvstd_m: 120.0,
                soil_class: if iy <= 2 {
                    SoilPhysiographicClass::AlluvialDeltaClayLoam
                } else {
                    SoilPhysiographicClass::SubtropicalRedClayLoam
                },
                impervious_frac: if iy <= 1 { 0.24 } else { 0.06 },
                soil_hydraulics: None,
            }));
        }

        let grid =
            crate::region::RegionalHourlyGrid::from_active_series(spec, active_series).unwrap();
        let regional_colm = RegionalColmOutputs {
            domain_mean: cell_outputs[40].clone().unwrap(),
            cell_outputs,
            cell_surfaces,
            init_diagnostics: ForecastInitDiagnostics {
                init_mode: "warm_restart".into(),
                source_kind: "t0_state_snapshot".into(),
                matched_warm_cells: n_active,
                total_active_cells: n_active,
                assimilated_4layer_soil: true,
                assimilated_snowpack: true,
                hydrated_hydraulic_equilibrium: true,
                heterogeneous_soil_classes: vec![
                    "AlluvialDeltaClayLoam".into(),
                    "SubtropicalRedClayLoam".into(),
                ],
                warm_snapshot_path: Some("/tmp/t0_state_snapshot.json".into()),
                surface_source: Some("terrain_climate_fallback".into()),
                rawdata_path: None,
            },
        };

        let report = build_regional_forecast_report_with_chain(
            &grid,
            "Guangdong_Test",
            "ecmwf_ifs_official",
            "ECMWF IFS 0.25°",
            1,
            1,
            "out/gd.nc",
            Some(&regional_colm),
            true,
            None,
            "warm_restart",
        )
        .expect("regional chain report succeeds");

        let chain = report
            .disaster_chain
            .expect("regional disaster_chain present");
        assert_eq!(chain.sub_hazards.len(), 6);
        assert!(chain.min_wetting_fos < 5.0);
        assert!((0.0..=1.2).contains(&chain.min_paw_fraction));
        assert!(chain.multi_outlet_count >= 1);

        let reg = report.regional.expect("regional present");
        assert_eq!(reg.cells.len(), 72);
        assert!(!reg.outlets.is_empty());
        assert_eq!(reg.domain_total_outflow_m3s.len(), n_hours);
        // >64-cell compaction: top-16 keep all 10 soil layers, others compact to 4 representative horizons
        let ten_layer_cells = reg
            .cells
            .iter()
            .filter(|c| {
                c.cell_series
                    .as_ref()
                    .map(|cs| cs.soil_layer_depths_cm.len() == 10)
                    .unwrap_or(false)
            })
            .count();
        let four_layer_cells = reg
            .cells
            .iter()
            .filter(|c| {
                c.cell_series
                    .as_ref()
                    .map(|cs| cs.soil_layer_depths_cm.len() == 4)
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(ten_layer_cells, 16);
        assert_eq!(four_layer_cells, 72 - 16);
    }

    #[test]
    fn mass_balance_snowmelt_detects_concurrent_snowfall_and_melt() {
        let n = 48_usize;
        let data = synthetic_hourly(n, 12, 1.5);
        let colm = ColmHourlyOutputs {
            metadata: crate::model_run::ColmRunMetadata {
                case_dir: "/tmp/snow".into(),
                case_name: "snow_test".into(),
                runtime_ms: 10,
                landtype: 11,
                runoff_scheme: 3,
                init_mode: "warm_restart".into(),
                history_files: vec![],
                matched_steps: n,
                surface_source: "terrain_climate_fallback".into(),
                rawdata_path: None,
                runtime_path: None,
                model_id: None,
                model_revision: None,
                hybrid_enabled: false,
                applied_parameter_count: 0,
                t0_restart_nc: None,
                simulation_start_epoch_s: None,
            },
            soil_hydraulics: None,
            rsur_mm_h: vec![1.2; n],
            rsub_mm_h: vec![0.3; n],
            rnof_mm_h: vec![1.5; n],
            qinfl_mm_h: vec![1.0; n],
            h2osoi_surf_m3m3: vec![0.32; n],
            h2osoi_root_m3m3: vec![0.30; n],
            soil_sat_pct: vec![65.0; n],
            // Steady SCV during concurrent snowfall & melt: naive diff would be 0.0
            scv_mm: vec![40.0; n],
            snowdp_m: vec![0.20; n],
            t_grnd_c: vec![0.2; n],
            lfevpa_w_m2: vec![10.0; n],
            fsena_w_m2: vec![5.0; n],
            rnet_w_m2: vec![40.0; n],
            etr_mm_h: vec![0.02; n],
            zwt_m: vec![2.0; n],
            wa_mm: vec![0.0; n],
            wdsrf_mm: vec![0.0; n],
            frcsat: vec![0.1; n],
            rsur_ie_mm_h: vec![0.2; n],
            rsur_se_mm_h: vec![1.0; n],
            forc_snow_mm_h: vec![2.5; n],
            fevpg_mm_h: vec![0.0; n],
            fsno: vec![0.85; n],
            snowmelt_mm_h: vec![2.5; n],
            soil_liq_layers_m3m3: (0..10).map(|_| vec![0.30; n]).collect(),
            soil_temp_layers_c: (0..10).map(|_| vec![1.5; n]).collect(),
        };
        let report = build_forecast_report_with_model(
            &data,
            "Snow_Station",
            "ecmwf_ifs025",
            "ECMWF IFS",
            36.0,
            100.0,
            0,
            2,
            "out/snow.nc",
            Some(&colm),
        )
        .unwrap();
        assert!(
            report.summary.colm_snowmelt_max_24h_mm >= 55.0,
            "expected mass-balance 24h melt ~60mm even at constant SCV, got {}",
            report.summary.colm_snowmelt_max_24h_mm
        );
    }

    #[test]
    fn lu_godt_vgm_fos_responds_to_water_table_and_flat_terrain_stays_stable() {
        let hyd = MaterializedSoilHydraulics::from_soil_class(
            SoilPhysiographicClass::SubtropicalRedClayLoam,
            Some(320.0),
            Some(95.0),
            Some(0.45),
            0.02,
        );
        let prof_dry = vec![0.26; 10];
        let prof_wet = vec![0.41; 10];
        let fos_deep_wt = compute_infinite_slope_fos_with_hydraulics(
            &hyd,
            SoilPhysiographicClass::SubtropicalRedClayLoam,
            0.45,
            95.0,
            &prof_dry,
            4.5,
            0.2,
        );
        let fos_shallow_wt = compute_infinite_slope_fos_with_hydraulics(
            &hyd,
            SoilPhysiographicClass::SubtropicalRedClayLoam,
            0.45,
            95.0,
            &prof_wet,
            0.3,
            12.0,
        );
        assert!(
            fos_shallow_wt < fos_deep_wt,
            "shallow zwt + high qinfl must lower FoS ({fos_shallow_wt} vs {fos_deep_wt})"
        );

        let n = 24;
        let flat_spec = RegionalCellSurfaceSpec {
            landtype: 12,
            sloperatio: 0.01,
            elvstd_m: 4.0,
            soil_class: SoilPhysiographicClass::AlluvialDeltaClayLoam,
            impervious_frac: 0.05,
            soil_hydraulics: Some(hyd),
        };
        let (fos_flat, _) = compute_wetting_front_fos_series(
            0.05,
            Some(&flat_spec),
            Some(&hyd),
            SoilPhysiographicClass::AlluvialDeltaClayLoam,
            &[],
            &vec![90.0; n],
            &vec![0.2; n],
            &vec![5.0; n],
            &vec![2.0; n],
            n,
        );
        assert!(
            fos_flat.iter().all(|&f| f >= 3.0),
            "flat floodplain terrain must remain stable (>= 3.0), got {:?}",
            fos_flat
        );
    }

    #[test]
    fn vgm_paw_uses_matric_potential_fc_and_wp_and_native_wdsrf_scores_waterlogging() {
        let n = 24;
        let sand_hyd = MaterializedSoilHydraulics::from_soil_class(
            SoilPhysiographicClass::MountainGravellySandyLoam,
            None,
            None,
            None,
            0.0,
        );
        let mut clay_hyd = MaterializedSoilHydraulics::from_soil_class(
            SoilPhysiographicClass::SubtropicalRedClayLoam,
            None,
            None,
            None,
            0.0,
        );
        clay_hyd.theta_r = [0.095; 8];
        clay_hyd.theta_s = [0.46; 8];
        clay_hyd.alpha_vgm_cm = [0.012; 8];
        clay_hyd.n_vgm = [1.22; 8];

        let temp = vec![28.0; n];
        let sw = vec![450.0; n];
        let rnet = vec![260.0; n];
        let etr = vec![0.10; n];
        let precip = vec![0.0; n];
        let root_theta = vec![0.18; n];
        let sat = vec![45.0; n];

        let (paw_sand, score_sand) = compute_cell_paw_and_drought(
            &temp,
            &sw,
            &rnet,
            &etr,
            &precip,
            &root_theta,
            &sat,
            SoilPhysiographicClass::MountainGravellySandyLoam,
            Some(&sand_hyd),
            0,
        );
        let (paw_clay, score_clay) = compute_cell_paw_and_drought(
            &temp,
            &sw,
            &rnet,
            &etr,
            &precip,
            &root_theta,
            &sat,
            SoilPhysiographicClass::SubtropicalRedClayLoam,
            Some(&clay_hyd),
            0,
        );
        assert!(
            paw_sand > paw_clay,
            "at theta=0.18, sandy loam holds more available water above -1500kPa WP than dense clay ({paw_sand} vs {paw_clay})"
        );
        assert!(
            score_clay > score_sand,
            "clay at theta=0.18 near wilting point must yield higher drought score ({score_clay} vs {score_sand})"
        );

        let mut data = synthetic_hourly(n, 0, 4.0);
        data.elevation_m = Some(15.0);
        let ponded_colm = ColmHourlyOutputs {
            metadata: crate::model_run::ColmRunMetadata {
                case_dir: "/tmp/urban".into(),
                case_name: "urban_pond".into(),
                runtime_ms: 10,
                landtype: 13,
                runoff_scheme: 0,
                init_mode: "warm_restart".into(),
                history_files: vec![],
                matched_steps: n,
                surface_source: "rawdata_mksrfdata".into(),
                rawdata_path: None,
                runtime_path: None,
                model_id: None,
                model_revision: None,
                hybrid_enabled: false,
                applied_parameter_count: 0,
                t0_restart_nc: None,
                simulation_start_epoch_s: None,
            },
            soil_hydraulics: Some(MaterializedSoilHydraulics::from_soil_class(
                SoilPhysiographicClass::AlluvialDeltaClayLoam,
                Some(15.0),
                Some(3.0),
                Some(0.01),
                0.72,
            )),
            rsur_mm_h: vec![16.0; n],
            rsub_mm_h: vec![0.5; n],
            rnof_mm_h: vec![16.5; n],
            qinfl_mm_h: vec![1.0; n],
            h2osoi_surf_m3m3: vec![0.44; n],
            h2osoi_root_m3m3: vec![0.42; n],
            soil_sat_pct: vec![95.0; n],
            scv_mm: vec![0.0; n],
            snowdp_m: vec![0.0; n],
            t_grnd_c: vec![24.0; n],
            lfevpa_w_m2: vec![40.0; n],
            fsena_w_m2: vec![20.0; n],
            rnet_w_m2: vec![140.0; n],
            etr_mm_h: vec![0.08; n],
            zwt_m: vec![0.4; n],
            wa_mm: vec![0.0; n],
            wdsrf_mm: vec![180.0; n],
            frcsat: vec![0.75; n],
            rsur_ie_mm_h: vec![15.0; n],
            rsur_se_mm_h: vec![1.0; n],
            forc_snow_mm_h: vec![0.0; n],
            fevpg_mm_h: vec![0.05; n],
            fsno: vec![0.0; n],
            snowmelt_mm_h: vec![0.0; n],
            soil_liq_layers_m3m3: (0..10).map(|_| vec![0.42; n]).collect(),
            soil_temp_layers_c: (0..10).map(|_| vec![22.0; n]).collect(),
        };
        let report = build_forecast_report_with_model(
            &data,
            "Urban_Test",
            "ecmwf_ifs025",
            "ECMWF IFS",
            23.1,
            113.3,
            0,
            1,
            "out/urban.nc",
            Some(&ponded_colm),
        )
        .unwrap();
        let chain = report.disaster_chain.unwrap();
        let urban_sub = chain
            .sub_hazards
            .iter()
            .find(|s| s.id == "urban_waterlogging")
            .unwrap();
        assert!(
            urban_sub.score >= 55.0,
            "native CoLM wdsrf_mm=180 & rsur_ie=15 must drive urban waterlogging hazard (>=55), got {}",
            urban_sub.score
        );
    }

    #[test]
    fn builds_point_and_regional_nonlinear_hydro_ensemble_spread() {
        let mut dry = synthetic_hourly(72, 36, 0.5);
        dry.elevation_m = Some(400.0);
        let mut mid = synthetic_hourly(72, 36, 8.0);
        mid.elevation_m = Some(400.0);
        let mut extreme = synthetic_hourly(72, 36, 28.0);
        extreme.elevation_m = Some(400.0);

        let mut mean_data = synthetic_hourly(72, 36, 12.0);
        mean_data.elevation_m = Some(400.0);
        mean_data.ensemble_members = vec![
            crate::client::EnsembleMemberForcing {
                member_id: "ifs_ens_p10".to_string(),
                weight: 0.25,
                hourly: dry.clone(),
            },
            crate::client::EnsembleMemberForcing {
                member_id: "ifs_ens_p50".to_string(),
                weight: 0.50,
                hourly: mid.clone(),
            },
            crate::client::EnsembleMemberForcing {
                member_id: "ifs_ens_p90".to_string(),
                weight: 0.25,
                hourly: extreme.clone(),
            },
        ];

        let mut point_rep = build_forecast_report(
            &mean_data,
            "Ens_Point",
            "ecmwf_ifs_ens",
            "ECMWF IFS-ENS",
            31.2,
            103.5,
            1,
            2,
            "out/ens_pt.nc",
        )
        .unwrap();
        apply_point_hydro_coupling(&mut point_rep);

        let spread = point_rep
            .hydro_ensemble
            .as_ref()
            .expect("point hydro_ensemble populated");
        assert_eq!(spread.propagation_mode, "grid_riverlake_nonlinear");
        assert_eq!(spread.member_count, 3);
        let pq = spread.peak_discharge_quantiles_m3s.unwrap();
        assert!(pq[0] <= pq[1] && pq[1] <= pq[2]);
        let fos_q = spread.min_fos_quantiles.unwrap();
        assert!(fos_q[0] <= fos_q[1] && fos_q[1] <= fos_q[2]);
        assert!(
            spread.prob_warning_or_higher_pct >= 0.0 && spread.prob_warning_or_higher_pct <= 100.0
        );
        for t in 0..mean_data.time.len() {
            let p10 = spread.discharge_p10_m3s[t].unwrap();
            let p50 = spread.discharge_p50_m3s[t].unwrap();
            let p90 = spread.discharge_p90_m3s[t].unwrap();
            assert!(p10 <= p50 + 1e-9 && p50 <= p90 + 1e-9);
        }

        // Regional coherent grid ensemble propagation
        let spec = crate::region::RegionalGridSpec {
            mode: crate::region::SpatialDomainKind::Bbox,
            bbox: crate::region::BoundingBox {
                south: 31.0,
                west: 103.25,
                north: 31.25,
                east: 103.5,
            },
            step_deg: 0.25,
            lats: vec![31.0, 31.25],
            lons: vec![103.25, 103.5],
            active_mask: vec![true; 4],
            polygon: Vec::new(),
        };
        let mut grid =
            RegionalHourlyGrid::from_active_series(spec.clone(), vec![mean_data.clone(); 4])
                .unwrap();
        grid.ensemble_members = vec![
            crate::region::RegionalEnsembleMemberGrid {
                member_id: "ifs_ens_p10".to_string(),
                weight: 0.25,
                cell_data: vec![Some(dry); 4],
            },
            crate::region::RegionalEnsembleMemberGrid {
                member_id: "ifs_ens_p50".to_string(),
                weight: 0.50,
                cell_data: vec![Some(mid); 4],
            },
            crate::region::RegionalEnsembleMemberGrid {
                member_id: "ifs_ens_p90".to_string(),
                weight: 0.25,
                cell_data: vec![Some(extreme); 4],
            },
        ];
        let reg_rep = build_regional_forecast_report_with_chain(
            &grid,
            "Ens_Basin",
            "ecmwf_ifs_ens",
            "ECMWF IFS-ENS",
            1,
            2,
            "out/ens_reg.nc",
            None,
            true,
            None,
            "nwp_proxy",
        )
        .unwrap();
        let reg_spread = reg_rep
            .hydro_ensemble
            .as_ref()
            .expect("regional hydro_ensemble populated");
        assert_eq!(reg_spread.propagation_mode, "grid_riverlake_nonlinear");
        assert_eq!(reg_spread.member_count, 3);
        let rpq = reg_spread.peak_discharge_quantiles_m3s.unwrap();
        assert!(
            rpq[0] < rpq[2],
            "extreme member must yield strictly higher outlet peak Q: {rpq:?}"
        );
        assert!(
            reg_spread.prob_warning_or_higher_pct >= 25.0,
            "extreme 28mm/h storm member must raise warning+ exceedance >= 25%"
        );
        let reg_cell = &reg_rep.regional.as_ref().unwrap().cells[0];
        assert!(
            reg_cell.ensemble_discharge_p90_m3s.unwrap()
                > reg_cell.ensemble_discharge_p10_m3s.unwrap(),
            "cell-level ensemble P90 discharge must exceed P10"
        );
        assert!(reg_cell.prob_hydro_exceed_pct.unwrap() >= 25.0);
    }
}
