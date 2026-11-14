//! Real single-point CoLM-rs execution for forecast hazard simulation.
//!
//! Builds a self-contained `site.nc`, `forcing.nml`, and `case.nml`, executes
//! `mksrfdata-rs -> mkinidata-rs -> colm-rs`, and extracts hourly land-surface
//! hydrology, snow, soil moisture, and surface energy outputs from the
//! generated NetCDF history files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{bail, ensure, Context, Result};
use colm_case::{
    fields as build_case_fields, render as render_case_nml, required, CaseSpec, Dirs, Layout,
    Spinup, Window,
};
use colm_forcing::{civil::days_from_civil, render as render_forcing_nml, summarize, ForcingSpec};
use colm_namelist::Value;

use crate::nc_writer::with_netcdf_lock;

/// CoLM standard 10-layer soil thicknesses (meters).
const DZ_SOIL_10: [f64; 10] = [
    0.0175, 0.0276, 0.0455, 0.0750, 0.1236, 0.2038, 0.3360, 0.5539, 0.9133, 1.5060,
];

/// CoLM standard 10-layer bottom cumulative depths in centimeters (`0–380.2 cm`).
pub const COLM_SOIL_DEPTHS_CM: [f64; 10] =
    [1.8, 4.5, 9.1, 16.6, 29.0, 49.4, 83.0, 138.4, 229.7, 380.2];

/// CoLM canonical canopy top heights by IGBP class 1..=17 (from `MOD_Const_LC.F90`).
const HTOP0_IGBP: [f64; 17] = [
    17.0, 35.0, 17.0, 20.0, 20.0, 0.5, 0.5, 1.0, 0.5, 0.5, 0.5, 0.5, 1.0, 0.5, 0.5, 0.5, 0.5,
];

/// Verified 10-layer USDA Silty-Loam soil profile baseline from `oracle/cases/CN-Cng/site.nc`.
const SOIL_ALPHA_VGM: [f64; 10] = [
    0.0086978307575007,
    0.0086978307575007,
    0.00868218405298942,
    0.0372507704540877,
    0.00739007755740595,
    0.00817254137899279,
    0.0247253769390675,
    0.0420623366245503,
    0.0103095209065632,
    0.0103095209065632,
];
const SOIL_BA_ALPHA: [f64; 10] = [0.2, 0.2, 0.2, 0.2, 0.24, 0.2, 0.24, 0.38, 0.2, 0.2];
const SOIL_BA_BETA: [f64; 10] = [10.0, 10.0, 10.0, 10.0, 26.0, 10.0, 26.0, 35.0, 10.0, 10.0];
const SOIL_BD_ALL: [f64; 10] = [
    1331.8999639,
    1331.8999639,
    1350.89994585,
    1407.90000475,
    1524.87997228,
    1458.23997792,
    1424.8799953,
    1436.3999772,
    1509.99999,
    1509.99999,
];
const SOIL_CSOL: [f64; 10] = [
    1170317.2271408,
    1170317.2271408,
    1184416.08021456,
    1229468.94655923,
    1314072.3155488,
    1264604.43466214,
    1213112.28358589,
    1192905.97257773,
    1300663.32885478,
    1300663.32885478,
];
const SOIL_K_S: [f32; 10] = [
    11.19954, 11.19954, 10.82138, 10.63617, 9.669287, 10.54736, 15.87875, 29.28713, 11.32518,
    11.32518,
];
const SOIL_K_SOLIDS: [f32; 10] = [
    1.730982, 1.730982, 1.746377, 1.797348, 1.884688, 1.843038, 1.802301, 1.88408, 1.923361,
    1.923361,
];
const SOIL_L_VGM: [f32; 10] = [0.5; 10];
const SOIL_LAMBDA: [f32; 10] = [
    0.1220232, 0.1220232, 0.1212469, 0.1102151, 0.1065663, 0.1086052, 0.1326441, 0.1707753,
    0.1369763, 0.1369763,
];
const SOIL_N_VGM: [f32; 10] = [
    1.368682, 1.368682, 1.372433, 1.104447, 1.392468, 1.351992, 1.140542, 1.196721, 1.146694,
    1.146694,
];
const SOIL_OM_DENSITY: [f32; 10] = [
    20.49379, 20.49379, 20.16787, 17.72591, 10.61791, 13.10102, 11.18186, 7.566636, 7.028748,
    7.028748,
];
const SOIL_PSI_S: [f32; 10] = [
    -42.78526, -42.78526, -43.56354, -47.10331, -53.88759, -50.5215, -39.77059, -28.37461,
    -61.07874, -61.07874,
];
const SOIL_THETA_R: [f32; 10] = [
    0.1137403, 0.1137403, 0.1134707, 0.3225022, 0.111848, 0.1135086, 0.09664658, 0.1154943,
    0.09291141, 0.09291141,
];
const SOIL_THETA_S: [f32; 10] = [
    0.5015838, 0.5015838, 0.4947032, 0.4746473, 0.4371025, 0.4586799, 0.4712531, 0.4681967,
    0.4399913, 0.4399913,
];
const SOIL_TKDRY: [f32; 10] = [
    0.1608113, 0.1608113, 0.1649473, 0.1782902, 0.1983446, 0.1876981, 0.1820429, 0.1867466,
    0.2125503, 0.2125503,
];
const SOIL_TKSATF: [f32; 10] = [
    2.622891, 2.622891, 2.631175, 2.663343, 2.707226, 2.695154, 2.663183, 2.776982, 2.769398,
    2.769398,
];
const SOIL_TKSATU: [f32; 10] = [
    1.3057, 1.3057, 1.322417, 1.376445, 1.474116, 1.424161, 1.382874, 1.448107, 1.501924, 1.501924,
];
const SOIL_VF_GRAVELS: [f32; 10] = [
    0.07624151, 0.07624151, 0.07520333, 0.07233236, 0.2160251, 0.112318, 0.08624165, 0.07145499,
    0.0, 0.0,
];
const SOIL_VF_OM: [f32; 10] = [
    0.0316291,
    0.0316291,
    0.03070224,
    0.02595459,
    0.01450996,
    0.01861691,
    0.01626758,
    0.01094482,
    0.009654723,
    0.009654723,
];
const SOIL_VF_QUARTZ: [f32; 10] = [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.35, 0.4, 0.1, 0.1];
const SOIL_VF_SAND: [f32; 10] = [
    0.07137035, 0.07137035, 0.0804685, 0.09017131, 0.09233579, 0.09559716, 0.1884731, 0.3395121,
    0.09903453, 0.09903453,
];
const SOIL_WF_GRAVELS: [f32; 10] = [
    0.07988588, 0.07988588, 0.07876231, 0.07557355, 0.2232831, 0.1167435, 0.08960754, 0.07407407,
    0.0, 0.0,
];
const SOIL_WF_SAND: [f32; 10] = [0.08, 0.08, 0.09, 0.1, 0.12, 0.11, 0.21, 0.37, 0.1, 0.1];
const SOIL_VF_CLAY: [f64; 10] = [
    0.205189761705697,
    0.205189761705697,
    0.20340648246929,
    0.20288543542847,
    0.169282283401117,
    0.193366981577128,
    0.177254427224398,
    0.144522027578205,
    0.222827687859535,
    0.222827687859535,
];
const SOIL_WF_CLAY: [f64; 10] = [
    0.230000000447035,
    0.230000000447035,
    0.22749999910593,
    0.224999999627471,
    0.220000000670552,
    0.222500000149012,
    0.197500001639128,
    0.157499998807907,
    0.224999999627471,
    0.224999999627471,
];
const SOIL_WF_OM: [f64; 10] = [
    0.0153868835710775,
    0.0153868835710775,
    0.0149292090228286,
    0.0125903176501278,
    0.00696311097974965,
    0.00898413159540514,
    0.00784758282920223,
    0.00526777758895741,
    0.00465479973850447,
    0.00465479973850447,
];

/// Initial soil moisture and temperature profile for step-0 restart assimilation.
#[derive(Debug, Clone, Copy, Default)]
pub struct InitialSoilProfile {
    pub theta_0_7cm: Option<f64>,
    pub theta_7_28cm: Option<f64>,
    pub theta_28_100cm: Option<f64>,
    pub temp_0_7cm_c: Option<f64>,
    pub temp_7_28cm_c: Option<f64>,
    pub temp_28_100cm_c: Option<f64>,
    pub t2m_c: Option<f64>,
}

/// Input parameters for running a single-point pure-Rust CoLM forecast case.
pub struct ColmRunRequest<'a> {
    pub case_dir: &'a Path,
    pub site_name: &'a str,
    pub latitude: f64,
    pub longitude: f64,
    pub elevation_m: Option<f64>,
    pub landtype: i32,
    pub forcing_nc: &'a Path,
    pub expected_epochs_s: &'a [i64],
    pub init_mode: &'a str,
    pub physics_overrides: &'a BTreeMap<String, String>,
    pub initial_soil: Option<InitialSoilProfile>,
    pub restart_path: Option<&'a Path>,
    pub sidecar_dir: Option<&'a Path>,
}

/// Execution metadata produced alongside simulated hourly variables.
#[derive(Debug, Clone)]
pub struct ColmRunMetadata {
    pub case_dir: String,
    pub case_name: String,
    pub runtime_ms: u64,
    pub landtype: i32,
    pub runoff_scheme: i32,
    pub init_mode: String,
    pub history_files: Vec<String>,
    pub matched_steps: usize,
}

/// Hourly simulated outputs aligned index-for-index to `HourlyData` / `ForecastSeries`.
#[derive(Debug, Clone)]
pub struct ColmHourlyOutputs {
    pub metadata: ColmRunMetadata,
    pub rsur_mm_h: Vec<f64>,
    pub rsub_mm_h: Vec<f64>,
    pub rnof_mm_h: Vec<f64>,
    pub qinfl_mm_h: Vec<f64>,
    pub h2osoi_surf_m3m3: Vec<f64>,
    pub h2osoi_root_m3m3: Vec<f64>,
    pub soil_sat_pct: Vec<f64>,
    pub scv_mm: Vec<f64>,
    pub snowdp_m: Vec<f64>,
    pub t_grnd_c: Vec<f64>,
    pub lfevpa_w_m2: Vec<f64>,
    pub fsena_w_m2: Vec<f64>,
    pub rnet_w_m2: Vec<f64>,
    pub etr_mm_h: Vec<f64>,
    /// Optional 10-layer CoLM volumetric soil water profile `[layer 0..10][hour]` (m3/m3).
    pub soil_liq_layers_m3m3: Vec<Vec<f64>>,
    /// Optional 10-layer CoLM soil temperature profile `[layer 0..10][hour]` (deg C).
    pub soil_temp_layers_c: Vec<Vec<f64>>,
}

/// Build an ASCII-safe case identifier accepted by CoLM file paths and Fortran/Rust namelists.
fn sanitize_case_name(site_name: &str, landtype: i32) -> String {
    let filtered: String = site_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = filtered.trim_matches('_');
    if trimmed.is_empty() {
        format!("forecast_igbp_{landtype}")
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn depth_weighted_mean(values: &[f64], max_depth_m: f64) -> f64 {
    let mut num = 0.0_f64;
    let mut den = 0.0_f64;
    let mut depth = 0.0_f64;
    for (v, &dz) in values.iter().zip(DZ_SOIL_10.iter()) {
        if depth >= max_depth_m {
            break;
        }
        let w = dz.min(max_depth_m - depth);
        if v.is_finite() {
            num += v * w;
            den += w;
        }
        depth += dz;
    }
    if den > 0.0 {
        num / den
    } else {
        0.0
    }
}

fn seasonal_lai_sai(landtype: i32, latitude: f64) -> ([f32; 12], [f32; 12]) {
    let (lai_min, lai_max, sai_base) = match landtype {
        1 | 2 => (3.8_f32, 5.2_f32, 0.85_f32), // Evergreen Forest
        3 => (0.4, 3.8, 0.55),                 // Deciduous Needleleaf
        4 | 5 => (0.4, 4.6, 0.65),             // Deciduous Broadleaf / Mixed Forest
        6 | 7 => (0.3, 1.8, 0.35),             // Shrublands
        8 | 9 => (0.35, 2.2, 0.35),            // Woody Savannas / Savannas
        10 => (0.2, 1.9, 0.40),                // Grasslands
        11 => (0.3, 2.1, 0.35),                // Permanent Wetlands
        12 | 14 => (0.2, 3.2, 0.45),           // Croplands / Mosaic
        13 => (0.2, 1.0, 0.30),                // Urban (non-urban LCT mode)
        15 => (0.0, 0.0, 0.05),                // Permanent Snow and Ice
        16 => (0.05, 0.25, 0.15),              // Barren
        17 => (0.0, 0.0, 0.0),                 // Water Bodies
        _ => (0.2, 1.9, 0.40),
    };
    let nh_shape = [
        0.05_f32, 0.06, 0.14, 0.32, 0.62, 0.88, 1.00, 0.92, 0.65, 0.34, 0.14, 0.06,
    ];
    let shift = if latitude < 0.0 { 6 } else { 0 };
    let mut lai = [0.0_f32; 12];
    let mut sai = [0.0_f32; 12];
    for m in 0..12 {
        let w = nh_shape[(m + shift) % 12];
        lai[m] = lai_min + (lai_max - lai_min) * w;
        let senescent_bump = if (m + shift) % 12 == 8 { 0.12 } else { 0.0 };
        sai[m] = sai_base + senescent_bump;
    }
    (lai, sai)
}

/// Write a self-contained single-point `site.nc` satisfying all CoLM `USE_SITE_*` checks.
fn write_synthetic_site_nc(
    path: &Path,
    latitude: f64,
    longitude: f64,
    elevation_m: f64,
    landtype: i32,
    lai_years: &[i32],
) -> Result<()> {
    let clamped_lt = landtype.clamp(1, 17);
    let canopy_height = HTOP0_IGBP[(clamped_lt - 1) as usize] as f32;
    let (lai_12, sai_12) = seasonal_lai_sai(clamped_lt, latitude);

    let n_years = lai_years.len().max(1);
    let mut lai_all = Vec::with_capacity(n_years * 12);
    let mut sai_all = Vec::with_capacity(n_years * 12);
    for _ in 0..n_years {
        lai_all.extend_from_slice(&lai_12);
        sai_all.extend_from_slice(&sai_12);
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = netcdf::create(path)
        .with_context(|| format!("failed to create site NetCDF {}", path.display()))?;

    file.add_dimension("LAI_year", n_years)?;
    file.add_dimension("month", 12)?;
    file.add_dimension("soil", 10)?;

    let mut v_lon = file.add_variable::<f32>("longitude", &[])?;
    v_lon.put_attribute("units", "degrees east")?;
    v_lon.put_value(longitude as f32, ())?;

    let mut v_lat = file.add_variable::<f32>("latitude", &[])?;
    v_lat.put_attribute("units", "degrees north")?;
    v_lat.put_value(latitude as f32, ())?;

    file.add_variable::<i32>("IGBP_classification", &[])?
        .put_value(clamped_lt, ())?;

    let mut v_htop = file.add_variable::<f32>("canopy_height", &[])?;
    v_htop.put_attribute("units", "m")?;
    v_htop.put_value(canopy_height, ())?;

    file.add_variable::<i32>("LAI_year", &["LAI_year"])?
        .put_values(lai_years, ..)?;

    let mut v_lai = file.add_variable::<f32>("LAI_monthly", &["LAI_year", "month"])?;
    v_lai.put_attribute("units", "m2/m2")?;
    v_lai.put_values(&lai_all, ..)?;

    let mut v_sai = file.add_variable::<f32>("SAI_monthly", &["LAI_year", "month"])?;
    v_sai.put_attribute("units", "m2/m2")?;
    v_sai.put_values(&sai_all, ..)?;

    // Scalar surface/topography/albedo/texture fields required by self-contained mode
    file.add_variable::<f64>("elevation", &[])?
        .put_value(elevation_m, ())?;
    file.add_variable::<f64>("lakedepth", &[])?
        .put_value(0.0_f64, ())?;
    file.add_variable::<f64>("elvstd", &[])?
        .put_value(0.5_f64, ())?;
    file.add_variable::<f64>("sloperatio", &[])?
        .put_value(0.005_f64, ())?;
    file.add_variable::<i32>("soil_texture", &[])?
        .put_value(8_i32, ())?;
    file.add_variable::<f64>("soil_s_v_alb", &[])?
        .put_value(0.14_f64, ())?;
    file.add_variable::<f64>("soil_d_v_alb", &[])?
        .put_value(0.25_f64, ())?;
    file.add_variable::<f64>("soil_s_n_alb", &[])?
        .put_value(0.28_f64, ())?;
    file.add_variable::<f64>("soil_d_n_alb", &[])?
        .put_value(0.39_f64, ())?;

    // 10-layer soil profile arrays
    file.add_variable::<f64>("soil_alpha_vgm", &["soil"])?
        .put_values(&SOIL_ALPHA_VGM, ..)?;
    file.add_variable::<f64>("soil_BA_alpha", &["soil"])?
        .put_values(&SOIL_BA_ALPHA, ..)?;
    file.add_variable::<f64>("soil_BA_beta", &["soil"])?
        .put_values(&SOIL_BA_BETA, ..)?;
    file.add_variable::<f64>("soil_BD_all", &["soil"])?
        .put_values(&SOIL_BD_ALL, ..)?;
    file.add_variable::<f64>("soil_csol", &["soil"])?
        .put_values(&SOIL_CSOL, ..)?;
    file.add_variable::<f32>("soil_k_s", &["soil"])?
        .put_values(&SOIL_K_S, ..)?;
    file.add_variable::<f32>("soil_k_solids", &["soil"])?
        .put_values(&SOIL_K_SOLIDS, ..)?;
    file.add_variable::<f32>("soil_L_vgm", &["soil"])?
        .put_values(&SOIL_L_VGM, ..)?;
    file.add_variable::<f32>("soil_lambda", &["soil"])?
        .put_values(&SOIL_LAMBDA, ..)?;
    file.add_variable::<f32>("soil_n_vgm", &["soil"])?
        .put_values(&SOIL_N_VGM, ..)?;
    file.add_variable::<f32>("soil_OM_density", &["soil"])?
        .put_values(&SOIL_OM_DENSITY, ..)?;
    file.add_variable::<f32>("soil_psi_s", &["soil"])?
        .put_values(&SOIL_PSI_S, ..)?;
    file.add_variable::<f32>("soil_theta_r", &["soil"])?
        .put_values(&SOIL_THETA_R, ..)?;
    file.add_variable::<f32>("soil_theta_s", &["soil"])?
        .put_values(&SOIL_THETA_S, ..)?;
    file.add_variable::<f32>("soil_tkdry", &["soil"])?
        .put_values(&SOIL_TKDRY, ..)?;
    file.add_variable::<f32>("soil_tksatf", &["soil"])?
        .put_values(&SOIL_TKSATF, ..)?;
    file.add_variable::<f32>("soil_tksatu", &["soil"])?
        .put_values(&SOIL_TKSATU, ..)?;
    file.add_variable::<f32>("soil_vf_gravels", &["soil"])?
        .put_values(&SOIL_VF_GRAVELS, ..)?;
    file.add_variable::<f32>("soil_vf_om", &["soil"])?
        .put_values(&SOIL_VF_OM, ..)?;
    file.add_variable::<f32>("soil_vf_quartz_mineral", &["soil"])?
        .put_values(&SOIL_VF_QUARTZ, ..)?;
    file.add_variable::<f32>("soil_vf_sand", &["soil"])?
        .put_values(&SOIL_VF_SAND, ..)?;
    file.add_variable::<f32>("soil_wf_gravels", &["soil"])?
        .put_values(&SOIL_WF_GRAVELS, ..)?;
    file.add_variable::<f32>("soil_wf_sand", &["soil"])?
        .put_values(&SOIL_WF_SAND, ..)?;
    file.add_variable::<f64>("soil_vf_clay", &["soil"])?
        .put_values(&SOIL_VF_CLAY, ..)?;
    file.add_variable::<f64>("soil_wf_clay", &["soil"])?
        .put_values(&SOIL_WF_CLAY, ..)?;
    file.add_variable::<f64>("soil_wf_om", &["soil"])?
        .put_values(&SOIL_WF_OM, ..)?;

    file.add_attribute(
        "source",
        "Generated by colm-forecast for single-point real-time hazard execution",
    )?;
    Ok(())
}

fn parse_override_value(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case(".true.") || trimmed.eq_ignore_ascii_case("true") {
        return Value::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case(".false.") || trimmed.eq_ignore_ascii_case("false") {
        return Value::Bool(false);
    }
    if let Ok(i) = trimmed.parse::<i64>() {
        return Value::Int(i);
    }
    if trimmed.parse::<f64>().is_ok() {
        return Value::Real {
            text: trimmed.to_owned(),
        };
    }
    let unquoted = trimmed
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .or_else(|| trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')))
        .unwrap_or(trimmed);
    Value::Str(unquoted.to_owned())
}

fn is_protected_field(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.starts_with("def_dir_")
        || lower == "def_case_name"
        || lower == "def_forcing_namelist"
        || lower.starts_with("site_")
        || lower.starts_with("def_simulation_time%")
        || lower == "def_hist_freq"
        || lower == "def_hist_vars_out_default"
        || lower == "def_urban_run"
        || lower == "def_use_bgc"
}

fn upsert_field(fields: &mut Vec<(String, Value)>, key: &str, value: Value) {
    if let Some(slot) = fields.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
        slot.1 = value;
    } else {
        fields.push((key.to_owned(), value));
    }
}

/// Resolve a CoLM Rust sidecar binary (`mksrfdata-rs`, `mkinidata-rs`, or `colm-rs`).
pub fn resolve_sidecar_binary(tool: &str, hint_dir: Option<&Path>) -> Result<PathBuf> {
    let suffix_exe = if cfg!(windows) { ".exe" } else { "" };
    let plain = format!("{tool}{suffix_exe}");

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(dir) = hint_dir {
        search_dirs.push(dir.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            search_dirs.push(parent.to_path_buf());
            if parent.file_name().and_then(|s| s.to_str()) == Some("deps") {
                if let Some(profile_dir) = parent.parent() {
                    search_dirs.push(profile_dir.to_path_buf());
                    if let Some(target_dir) = profile_dir.parent() {
                        search_dirs.push(target_dir.join("release"));
                        search_dirs.push(target_dir.join("debug"));
                    }
                }
            }
        }
    }
    let ws_target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    search_dirs.push(ws_target.join("release"));
    search_dirs.push(ws_target.join("debug"));

    for dir in &search_dirs {
        let exact = dir.join(&plain);
        if exact.is_file() {
            return Ok(exact);
        }
        if let Ok(entries) = std::fs::read_dir(dir) {
            let prefix = format!("{tool}-");
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                        if name.starts_with(&prefix)
                            && !name.ends_with(".d")
                            && !name.ends_with(".pdb")
                        {
                            return Ok(p);
                        }
                    }
                }
            }
        }
    }

    bail!(
        "Required CoLM binary '{tool}' not found near {:?}; build with `cargo build --release -p colm-srfdata -p colm-init -p colm-runtime`",
        search_dirs
    )
}

fn run_stage(bin: &Path, args: &[&str], workdir: &Path, stage_name: &str) -> Result<()> {
    let output = Command::new(bin)
        .args(args)
        .current_dir(workdir)
        .env("HDF5_USE_FILE_LOCKING", "FALSE")
        .output()
        .with_context(|| format!("failed to launch {stage_name}: {}", bin.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        bail!(
            "{stage_name} failed (status {:?})\nstdout:\n{}\nstderr:\n{}",
            output.status.code(),
            stdout.trim(),
            stderr.trim()
        );
    }
    Ok(())
}

/// Convert CoLM history `time` value + units attribute to Unix epoch seconds.
///
/// `colm-hist` stamps `HOURLY` interval averages using interval-midpoint/start labels
/// (`minutes since 1900-1-1 0:0:0` shifted by `-30` minutes), so adding `+1800 s`
/// for `minutes since 1900-...` recovers the hour-end forecast timestamp.
fn parse_hist_epoch_seconds(time_val: f64, units: &str) -> Result<i64> {
    let lower = units.trim().to_ascii_lowercase();
    let (scale_s, rest) = if let Some(r) = lower.strip_prefix("minutes since ") {
        (60.0_f64, r.trim())
    } else if let Some(r) = lower.strip_prefix("seconds since ") {
        (1.0_f64, r.trim())
    } else if let Some(r) = lower.strip_prefix("hours since ") {
        (3600.0_f64, r.trim())
    } else {
        bail!("Unsupported CoLM history time unit '{units}'");
    };

    let date_part = rest.split_whitespace().next().unwrap_or(rest);
    let mut parts = date_part.split('-');
    let y: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1900);
    let m: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let d: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let base_epoch = days_from_civil(y, m, d) * 86_400;
    let raw_epoch = base_epoch + (time_val * scale_s).round() as i64;
    Ok(raw_epoch + 1800)
}

fn collect_nc_files_recursive(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let p = entry?.path();
        if p.is_dir() {
            collect_nc_files_recursive(&p, files)?;
        } else if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("nc") {
            files.push(p);
        }
    }
    Ok(())
}

fn find_history_files(out_dir: &Path, safe_case_name: &str) -> Result<Vec<PathBuf>> {
    let hist_dir = out_dir.join(safe_case_name).join("history");
    let mut files = Vec::new();
    collect_nc_files_recursive(&hist_dir, &mut files)?;
    files.sort();
    ensure!(
        !files.is_empty(),
        "colm-rs produced no history NetCDF files under {}",
        hist_dir.display()
    );
    Ok(files)
}

fn find_restart_files(out_dir: &Path, safe_case_name: &str) -> Result<Vec<PathBuf>> {
    let rst_dir = out_dir.join(safe_case_name).join("restart");
    let mut files = Vec::new();
    collect_nc_files_recursive(&rst_dir, &mut files)?;
    files.sort();
    Ok(files)
}

/// Derive 10-layer target soil temperature (`K`), liquid water (`kg/m^2`), and ice (`kg/m^2`).
///
/// Cold-start `mkinidata-rs` without global `SoilIni` initializes columns at 100% porosity,
/// which would trigger false flood/landslide saturation alerts on dry forecasts. Both `warm_spinup`
/// (assimilating IFS soil analysis when present) and `cold_start` (neutral 0.24 m^3/m^3 baseline)
/// clamp moisture strictly within `[theta_r + 0.015, theta_s * 0.96]`.
fn compute_initial_soil_layers(
    profile: Option<InitialSoilProfile>,
    init_mode: &str,
) -> ([f64; 10], [f64; 10], [f64; 10]) {
    const NEUTRAL_THETA: f64 = 0.24;
    let p = profile.unwrap_or_default();
    let assimilate_ifs = !init_mode.eq_ignore_ascii_case("cold_start");
    let fallback_t_c = p.t2m_c.filter(|v| v.is_finite()).unwrap_or(10.0);

    let mut t_k = [283.15; 10];
    let mut wliq = [0.0; 10];
    let mut wice = [0.0; 10];
    let mut top_depth = 0.0_f64;

    for l in 0..10 {
        let dz = DZ_SOIL_10[l];
        let z_mid = top_depth + 0.5 * dz;
        top_depth += dz;

        let (theta_raw, t_raw_c) = if !assimilate_ifs {
            (NEUTRAL_THETA, fallback_t_c)
        } else if z_mid <= 0.07 {
            (
                p.theta_0_7cm
                    .or(p.theta_7_28cm)
                    .or(p.theta_28_100cm)
                    .unwrap_or(NEUTRAL_THETA),
                p.temp_0_7cm_c.or(p.temp_7_28cm_c).unwrap_or(fallback_t_c),
            )
        } else if z_mid <= 0.28 {
            (
                p.theta_7_28cm
                    .or(p.theta_0_7cm)
                    .or(p.theta_28_100cm)
                    .unwrap_or(NEUTRAL_THETA),
                p.temp_7_28cm_c
                    .or(p.temp_0_7cm_c)
                    .or(p.temp_28_100cm_c)
                    .unwrap_or(fallback_t_c),
            )
        } else {
            (
                p.theta_28_100cm
                    .or(p.theta_7_28cm)
                    .or(p.theta_0_7cm)
                    .unwrap_or(NEUTRAL_THETA),
                p.temp_28_100cm_c
                    .or(p.temp_7_28cm_c)
                    .unwrap_or(fallback_t_c),
            )
        };

        let min_theta = f64::from(SOIL_THETA_R[l]) + 0.015;
        let max_theta = (f64::from(SOIL_THETA_S[l]) * 0.96).max(min_theta + 0.02);
        let theta = theta_raw.clamp(min_theta, max_theta);
        let temp_k = (t_raw_c + 273.15).clamp(210.0, 330.0);
        let liq_frac = if temp_k >= 273.15 {
            1.0
        } else if temp_k <= 269.15 {
            0.25
        } else {
            0.25 + 0.75 * ((temp_k - 269.15) / 4.0)
        };

        t_k[l] = temp_k;
        wliq[l] = liq_frac * theta * dz * 1000.0;
        wice[l] = (1.0 - liq_frac) * theta * dz * 917.0;
    }

    (t_k, wliq, wice)
}

struct RestartSoilState {
    t_soisno_k: [f64; 10],
    wliq_kg_m2: [f64; 10],
    wice_kg_m2: [f64; 10],
    t_grnd_k: Option<f64>,
    zwt_m: Option<f64>,
}

fn soisno_layout(file: &netcdf::File, var_name: &str) -> Result<Option<(bool, usize, usize)>> {
    let Some(v) = file.variable(var_name) else {
        return Ok(None);
    };
    let dims: Vec<(String, usize)> = v.dimensions().iter().map(|d| (d.name(), d.len())).collect();
    if dims.len() != 2 {
        return Ok(None);
    }
    let d0_is_sno = {
        let n = dims[0].0.to_ascii_lowercase();
        n.contains("soil") || n.contains("sno")
    };
    let (n_soisno, n_patch) = if d0_is_sno {
        (dims[0].1, dims[1].1)
    } else {
        (dims[1].1, dims[0].1)
    };
    if n_soisno < 10 || n_patch == 0 {
        return Ok(None);
    }
    Ok(Some((d0_is_sno, n_soisno, n_patch)))
}

fn load_external_restart_soil(restart_path: &Path) -> Result<RestartSoilState> {
    let mut candidates = Vec::new();
    if restart_path.is_file() {
        candidates.push(restart_path.to_path_buf());
    } else if restart_path.is_dir() {
        collect_nc_files_recursive(restart_path, &mut candidates)?;
        candidates.sort();
        candidates.reverse();
    } else {
        bail!(
            "Restart snapshot path '{}' does not exist",
            restart_path.display()
        );
    }

    for candidate in &candidates {
        let Ok(file) = netcdf::open(candidate) else {
            continue;
        };
        let Some((soilsnow_is_dim0, n_soisno, n_patch)) = soisno_layout(&file, "wliq_soisno")?
        else {
            continue;
        };
        let Some(t_var) = file.variable("t_soisno") else {
            continue;
        };
        let Some(wliq_var) = file.variable("wliq_soisno") else {
            continue;
        };
        let Some(wice_var) = file.variable("wice_soisno") else {
            continue;
        };
        let (Ok(t_vals), Ok(wliq_vals), Ok(wice_vals)) = (
            t_var.get_values::<f64, _>(..),
            wliq_var.get_values::<f64, _>(..),
            wice_var.get_values::<f64, _>(..),
        ) else {
            continue;
        };
        let expected_len = n_soisno * n_patch;
        if t_vals.len() != expected_len
            || wliq_vals.len() != expected_len
            || wice_vals.len() != expected_len
        {
            continue;
        }
        let snow_slots = n_soisno - 10;
        let mut t_soisno_k = [283.15; 10];
        let mut wliq_kg_m2 = [0.0; 10];
        let mut wice_kg_m2 = [0.0; 10];

        for l in 0..10 {
            let s = snow_slots + l;
            let (mut ts, mut tcnt) = (0.0, 0usize);
            let (mut ls, mut lcnt) = (0.0, 0usize);
            let (mut is_, mut icnt) = (0.0, 0usize);
            for p in 0..n_patch {
                let idx = if soilsnow_is_dim0 {
                    s * n_patch + p
                } else {
                    p * n_soisno + s
                };
                if let Some(v) = clean_scalar(t_vals[idx]) {
                    ts += v;
                    tcnt += 1;
                }
                if let Some(v) = clean_scalar(wliq_vals[idx]) {
                    ls += v.max(0.0);
                    lcnt += 1;
                }
                if let Some(v) = clean_scalar(wice_vals[idx]) {
                    is_ += v.max(0.0);
                    icnt += 1;
                }
            }
            if tcnt > 0 {
                t_soisno_k[l] = (ts / tcnt as f64).clamp(180.0, 340.0);
            }
            let max_liq = DZ_SOIL_10[l] * 1000.0;
            let max_ice = DZ_SOIL_10[l] * 917.0;
            wliq_kg_m2[l] = if lcnt > 0 {
                (ls / lcnt as f64).clamp(0.0, max_liq)
            } else {
                0.24 * DZ_SOIL_10[l] * 1000.0
            };
            wice_kg_m2[l] = if icnt > 0 {
                (is_ / icnt as f64).clamp(0.0, max_ice)
            } else {
                0.0
            };
        }

        let t_grnd_k = file
            .variable("t_grnd")
            .and_then(|v| v.get_values::<f64, _>(..).ok())
            .and_then(|vals| {
                let finite: Vec<f64> = vals.into_iter().filter_map(clean_scalar).collect();
                if finite.is_empty() {
                    None
                } else {
                    Some((finite.iter().sum::<f64>() / finite.len() as f64).clamp(180.0, 340.0))
                }
            });
        let zwt_m = file
            .variable("zwt")
            .and_then(|v| v.get_values::<f64, _>(..).ok())
            .and_then(|vals| {
                let finite: Vec<f64> = vals.into_iter().filter_map(clean_scalar).collect();
                if finite.is_empty() {
                    None
                } else {
                    Some((finite.iter().sum::<f64>() / finite.len() as f64).clamp(0.0, 80.0))
                }
            });

        return Ok(RestartSoilState {
            t_soisno_k,
            wliq_kg_m2,
            wice_kg_m2,
            t_grnd_k,
            zwt_m,
        });
    }

    bail!(
        "No readable CoLM restart NetCDF containing t_soisno/wliq_soisno/wice_soisno found under '{}'",
        restart_path.display()
    )
}

fn patch_restart_soil_state(
    out_dir: &Path,
    safe_case_name: &str,
    profile: Option<InitialSoilProfile>,
    init_mode: &str,
    external_restart: Option<&Path>,
) -> Result<()> {
    let hydrated = if init_mode.eq_ignore_ascii_case("warm_restart") {
        if let Some(rst_path) = external_restart.filter(|p| !p.as_os_str().is_empty()) {
            Some(load_external_restart_soil(rst_path)?)
        } else {
            None
        }
    } else {
        None
    };

    let (target_t_k, target_wliq, target_wice, target_tg, target_zwt) = match hydrated {
        Some(h) => (
            h.t_soisno_k,
            h.wliq_kg_m2,
            h.wice_kg_m2,
            h.t_grnd_k,
            h.zwt_m,
        ),
        None => {
            let (t_k, wliq, wice) = compute_initial_soil_layers(profile, init_mode);
            (t_k, wliq, wice, Some(t_k[0]), None)
        }
    };

    let files = find_restart_files(out_dir, safe_case_name)?;
    for path in files {
        let mut file = netcdf::append(&path)
            .with_context(|| format!("cannot open restart NetCDF {}", path.display()))?;
        let has_core_vars = file.variable("t_soisno").is_some()
            && file.variable("wliq_soisno").is_some()
            && file.variable("wice_soisno").is_some();
        if !has_core_vars {
            continue;
        }

        let Some((soilsnow_is_dim0, n_soisno, n_patch)) = soisno_layout(&file, "wliq_soisno")?
        else {
            continue;
        };
        let snow_slots = n_soisno - 10;

        for (var_name, layer_vals) in [
            ("t_soisno", &target_t_k),
            ("wliq_soisno", &target_wliq),
            ("wice_soisno", &target_wice),
        ] {
            let mut vals = file
                .variable(var_name)
                .with_context(|| format!("missing {var_name}"))?
                .get_values::<f64, _>(..)?;
            if vals.len() != n_soisno * n_patch {
                continue;
            }
            for p in 0..n_patch {
                for (l, &layer_val) in layer_vals.iter().enumerate().take(10) {
                    let s = snow_slots + l;
                    let idx = if soilsnow_is_dim0 {
                        s * n_patch + p
                    } else {
                        p * n_soisno + s
                    };
                    vals[idx] = layer_val;
                }
            }
            file.variable_mut(var_name)
                .with_context(|| format!("missing mut {var_name}"))?
                .put_values(&vals, ..)?;
        }

        if let Some(tg_target) = target_tg {
            if let Some(tg_var) = file.variable("t_grnd") {
                let len = tg_var.len();
                if len == n_patch {
                    let updated_tg = vec![tg_target; len];
                    file.variable_mut("t_grnd")
                        .context("missing mut t_grnd")?
                        .put_values(&updated_tg, ..)?;
                }
            }
        }
        if let Some(zwt_var) = file.variable("zwt") {
            if let Ok(mut zwt_vals) = zwt_var.get_values::<f64, _>(..) {
                if let Some(explicit_zwt) = target_zwt {
                    zwt_vals.fill(explicit_zwt);
                    file.variable_mut("zwt")
                        .context("missing mut zwt")?
                        .put_values(&zwt_vals, ..)?;
                } else if !zwt_vals.is_empty() && zwt_vals.iter().all(|&z| z < 0.5) {
                    zwt_vals.fill(2.5);
                    file.variable_mut("zwt")
                        .context("missing mut zwt")?
                        .put_values(&zwt_vals, ..)?;
                }
            }
        }
    }
    Ok(())
}

fn clean_scalar(v: f64) -> Option<f64> {
    if v.is_finite() && v.abs() < 1.0e20 {
        Some(v)
    } else {
        None
    }
}

struct HistSeriesAccumulator {
    times_epoch_s: Vec<i64>,
    rsur_mm_s: Vec<Option<f64>>,
    rsub_mm_s: Vec<Option<f64>>,
    rnof_mm_s: Vec<Option<f64>>,
    qinfl_mm_s: Vec<Option<f64>>,
    h2osoi_surf: Vec<Option<f64>>,
    h2osoi_root: Vec<Option<f64>>,
    h2osoi_layers: Vec<[Option<f64>; 10]>,
    t_soisno_layers: Vec<[Option<f64>; 10]>,
    scv_mm: Vec<Option<f64>>,
    snowdp_m: Vec<Option<f64>>,
    t_grnd_k: Vec<Option<f64>>,
    lfevpa: Vec<Option<f64>>,
    fsena: Vec<Option<f64>>,
    rnet: Vec<Option<f64>>,
    etr_mm_s: Vec<Option<f64>>,
}

fn read_var_timestep_means(file: &netcdf::File, name: &str, n_time: usize) -> Vec<Option<f64>> {
    let Some(var) = file.variable(name) else {
        return vec![None; n_time];
    };
    let Ok(vals) = var.get_values::<f64, _>(..) else {
        return vec![None; n_time];
    };
    if n_time == 0 || vals.is_empty() {
        return vec![None; n_time];
    }
    let stride = vals.len() / n_time;
    if stride == 0 {
        return vec![None; n_time];
    }
    (0..n_time)
        .map(|t| {
            let slice = &vals[t * stride..(t + 1) * stride];
            let mut sum = 0.0;
            let mut count = 0usize;
            for &v in slice {
                if let Some(c) = clean_scalar(v) {
                    sum += c;
                    count += 1;
                }
            }
            (count > 0).then(|| sum / count as f64)
        })
        .collect()
}

fn read_10layer_var(
    file: &netcdf::File,
    var_name: &str,
    n_time: usize,
) -> Option<Vec<[Option<f64>; 10]>> {
    let var = file.variable(var_name)?;
    let dims: Vec<(String, usize)> = var
        .dimensions()
        .iter()
        .map(|d| (d.name(), d.len()))
        .collect();
    let vals = var.get_values::<f64, _>(..).ok()?;
    if n_time == 0 || vals.is_empty() {
        return None;
    }

    let n_lev = dims
        .iter()
        .find(|(n, _)| {
            let l = n.to_ascii_lowercase();
            l.contains("soil") || l.contains("levsoi")
        })
        .map(|(_, len)| *len)
        .unwrap_or(10)
        .max(1);

    let per_time = vals.len() / n_time;
    let spatial = (per_time / n_lev).max(1);
    let soil_is_dim1 = dims
        .get(1)
        .map(|(n, _)| {
            let l = n.to_ascii_lowercase();
            l.contains("soil") || l.contains("levsoi")
        })
        .unwrap_or(true);

    // `f_t_soisno` carries `[snow_layers..., soil_layers[0..10]]` across dimension `soilsnow`
    let soil_offset = n_lev.saturating_sub(10);
    let active_layers = n_lev.min(10);

    let mut out = Vec::with_capacity(n_time);
    for t in 0..n_time {
        let block = &vals[t * per_time..(t + 1) * per_time];
        let mut layers = [None; 10];
        for (l, slot) in layers.iter_mut().enumerate().take(active_layers) {
            let k = soil_offset + l;
            let mut sum = 0.0;
            let mut count = 0usize;
            for p in 0..spatial {
                let idx = if soil_is_dim1 {
                    k * spatial + p
                } else {
                    p * n_lev + k
                };
                if let Some(c) = block.get(idx).copied().and_then(clean_scalar) {
                    sum += c;
                    count += 1;
                }
            }
            *slot = (count > 0).then(|| sum / count as f64);
        }
        out.push(layers);
    }
    Some(out)
}

type H2osoiProfiles = (Vec<Option<f64>>, Vec<Option<f64>>, Vec<[Option<f64>; 10]>);

fn read_h2osoi_profiles(file: &netcdf::File, n_time: usize) -> H2osoiProfiles {
    let Some(layers) = read_10layer_var(file, "f_h2osoi", n_time) else {
        return (
            vec![None; n_time],
            vec![None; n_time],
            vec![[None; 10]; n_time],
        );
    };

    let mut surf = Vec::with_capacity(n_time);
    let mut root = Vec::with_capacity(n_time);
    for row in &layers {
        let profile: Vec<f64> = row.iter().map(|v| v.unwrap_or(f64::NAN)).collect();
        let valid_count = profile.iter().filter(|v| v.is_finite()).count();
        if valid_count == 0 {
            surf.push(None);
            root.push(None);
        } else {
            surf.push(Some(depth_weighted_mean(&profile, 0.10)));
            root.push(Some(depth_weighted_mean(&profile, 0.60)));
        }
    }
    (surf, root, layers)
}

fn read_t_soisno_profiles(file: &netcdf::File, n_time: usize) -> Vec<[Option<f64>; 10]> {
    read_10layer_var(file, "f_t_soisno", n_time).unwrap_or_else(|| vec![[None; 10]; n_time])
}

fn read_history_series(hist_files: &[PathBuf]) -> Result<HistSeriesAccumulator> {
    let mut acc = HistSeriesAccumulator {
        times_epoch_s: Vec::new(),
        rsur_mm_s: Vec::new(),
        rsub_mm_s: Vec::new(),
        rnof_mm_s: Vec::new(),
        qinfl_mm_s: Vec::new(),
        h2osoi_surf: Vec::new(),
        h2osoi_root: Vec::new(),
        h2osoi_layers: Vec::new(),
        t_soisno_layers: Vec::new(),
        scv_mm: Vec::new(),
        snowdp_m: Vec::new(),
        t_grnd_k: Vec::new(),
        lfevpa: Vec::new(),
        fsena: Vec::new(),
        rnet: Vec::new(),
        etr_mm_s: Vec::new(),
    };

    for path in hist_files {
        let file = netcdf::open(path)
            .with_context(|| format!("failed to open history NetCDF {}", path.display()))?;
        let time_var = file
            .variable("time")
            .with_context(|| format!("history file {} lacks 'time' variable", path.display()))?;
        let time_units = time_var
            .attribute_value("units")
            .transpose()?
            .and_then(|v| match v {
                netcdf::AttributeValue::Str(s) => Some(s),
                _ => None,
            })
            .unwrap_or_else(|| "minutes since 1900-1-1 0:0:0".to_owned());
        let time_vals = time_var.get_values::<f64, _>(..)?;
        let n_time = time_vals.len();
        for tv in &time_vals {
            acc.times_epoch_s
                .push(parse_hist_epoch_seconds(*tv, &time_units)?);
        }

        acc.rsur_mm_s
            .extend(read_var_timestep_means(&file, "f_rsur", n_time));
        acc.rsub_mm_s
            .extend(read_var_timestep_means(&file, "f_rsub", n_time));
        acc.rnof_mm_s
            .extend(read_var_timestep_means(&file, "f_rnof", n_time));
        acc.qinfl_mm_s
            .extend(read_var_timestep_means(&file, "f_qinfl", n_time));
        let (surf, root, h2osoi_10) = read_h2osoi_profiles(&file, n_time);
        acc.h2osoi_surf.extend(surf);
        acc.h2osoi_root.extend(root);
        acc.h2osoi_layers.extend(h2osoi_10);
        acc.t_soisno_layers
            .extend(read_t_soisno_profiles(&file, n_time));
        acc.scv_mm
            .extend(read_var_timestep_means(&file, "f_scv", n_time));
        acc.snowdp_m
            .extend(read_var_timestep_means(&file, "f_snowdp", n_time));
        acc.t_grnd_k
            .extend(read_var_timestep_means(&file, "f_t_grnd", n_time));
        acc.lfevpa
            .extend(read_var_timestep_means(&file, "f_lfevpa", n_time));
        acc.fsena
            .extend(read_var_timestep_means(&file, "f_fsena", n_time));
        acc.rnet
            .extend(read_var_timestep_means(&file, "f_rnet", n_time));
        acc.etr_mm_s
            .extend(read_var_timestep_means(&file, "f_etr", n_time));
    }

    Ok(acc)
}

fn align_nearest(
    hist_epochs: &[i64],
    raw: &[Option<f64>],
    target_epochs: &[i64],
    scale: f64,
    offset: f64,
    default: f64,
) -> Vec<f64> {
    target_epochs
        .iter()
        .map(|&target| {
            let best = hist_epochs
                .iter()
                .enumerate()
                .min_by_key(|(_, &ep)| (ep - target).abs());
            if let Some((idx, &ep)) = best {
                if (ep - target).abs() <= 5400 {
                    if let Some(v) = raw.get(idx).and_then(|opt| *opt) {
                        return v * scale + offset;
                    }
                }
            }
            default
        })
        .collect()
}

use crate::client::HourlyData;
use crate::nc_writer::iso_to_epoch_seconds;

/// Build Unix epoch timestamps (seconds) aligned index-for-index to `HourlyData`.
pub fn epochs_from_hourly(hourly: &HourlyData) -> Vec<i64> {
    let first = hourly
        .time
        .first()
        .and_then(|s| iso_to_epoch_seconds(s))
        .unwrap_or(0);
    hourly
        .time
        .iter()
        .enumerate()
        .map(|(i, s)| iso_to_epoch_seconds(s).unwrap_or(first + (i as i64) * 3600))
        .collect()
}

fn first_finite(values: &[Option<f64>]) -> Option<f64> {
    values
        .iter()
        .take(24)
        .filter_map(|v| *v)
        .find(|v| v.is_finite())
}

/// Extract step-0 soil moisture, soil temperature, and 2m air temperature for warm restart.
pub fn initial_soil_profile(hourly: &HourlyData) -> InitialSoilProfile {
    InitialSoilProfile {
        theta_0_7cm: first_finite(&hourly.soil_moisture_0_to_7cm),
        theta_7_28cm: first_finite(&hourly.soil_moisture_7_to_28cm),
        theta_28_100cm: first_finite(&hourly.soil_moisture_28_to_100cm),
        temp_0_7cm_c: first_finite(&hourly.soil_temperature_0_to_7cm),
        temp_7_28cm_c: first_finite(&hourly.soil_temperature_7_to_28cm),
        temp_28_100cm_c: first_finite(&hourly.soil_temperature_28_to_100cm),
        t2m_c: first_finite(&hourly.temperature_2m),
    }
}

struct PreparedColmCase {
    cell_idx: usize,
    lat: f64,
    layout: Layout,
    safe_case: String,
    clamped_lt: i32,
    runoff_scheme: i32,
    initial_soil: Option<InitialSoilProfile>,
    init_mode: String,
    restart_path: Option<PathBuf>,
    mksrfdata_bin: PathBuf,
    mkinidata_bin: PathBuf,
    colm_bin: PathBuf,
    case_str: String,
    started: Instant,
}

fn prepare_colm_case(cell_idx: usize, req: &ColmRunRequest<'_>) -> Result<PreparedColmCase> {
    let started = Instant::now();
    let clamped_lt = req.landtype.clamp(1, 17);
    let safe_case = sanitize_case_name(req.site_name, clamped_lt);
    let elev = req.elevation_m.unwrap_or(50.0).max(0.0);

    let layout = Layout::new(req.case_dir);
    std::fs::create_dir_all(&layout.root).with_context(|| {
        format!(
            "cannot create forecast case directory {}",
            layout.root.display()
        )
    })?;
    if layout.out().exists() {
        let _ = std::fs::remove_dir_all(layout.out());
    }
    let raw_unused = layout.root.join("rawdata_unused");
    let run_unused = layout.root.join("runtime_unused");
    std::fs::create_dir_all(&raw_unused)?;
    std::fs::create_dir_all(&run_unused)?;

    // 1. Inspect written NetCDF forcing
    let summary = with_netcdf_lock(|| summarize(req.forcing_nc))?;
    let end = summary.end();
    let lai_years: Vec<i32> = (summary.start.year..=end.year).collect();

    // 2. Write self-contained site.nc
    with_netcdf_lock(|| {
        write_synthetic_site_nc(
            &layout.site_nc(),
            req.latitude,
            req.longitude,
            elev,
            clamped_lt,
            &lai_years,
        )
    })?;

    // 3. Write forcing.nml using repository renderer
    let forc_dir = req
        .forcing_nc
        .parent()
        .context("forcing NetCDF has no parent directory")?;
    let forc_name = req
        .forcing_nc
        .file_name()
        .context("forcing NetCDF has no file name")?
        .to_string_lossy()
        .to_string();
    let forcing_text = render_forcing_nml(&ForcingSpec {
        dir: format!("{}/", forc_dir.display()),
        file: forc_name,
        met: summary.clone(),
    });
    std::fs::write(layout.forcing_nml(), forcing_text)?;

    // 4. Write case.nml using repository builder + forecast switches + user physics overrides
    let forc_start_sec =
        summary.start.hour * 3600 + summary.start.minute * 60 + summary.start.second;
    let forc_end_sec = end.hour * 3600 + end.minute * 60 + end.second;
    let spec = CaseSpec {
        name: safe_case.clone(),
        site_file: layout.site_nc().display().to_string(),
        lon: req.longitude,
        lat: req.latitude,
        landtype: Some(clamped_lt),
        window: Window {
            start_year: summary.start.year,
            start_month: summary.start.month,
            start_day: summary.start.day,
            start_sec: forc_start_sec,
            end_year: end.year,
            end_month: end.month,
            end_day: end.day,
            end_sec: forc_end_sec,
        },
        timestep_seconds: summary.step_seconds.max(1800.0),
        greenwich: summary.is_greenwich(),
        urban: false,
        spinup: Spinup::OFF,
        dirs: Dirs {
            rawdata: format!("{}/", raw_unused.display()),
            runtime: format!("{}/", run_unused.display()),
            output: format!("{}/", layout.out().display()),
            forcing_namelist: layout.forcing_nml().display().to_string(),
        },
    };
    let mut fields = build_case_fields(&spec)?;
    upsert_field(&mut fields, "DEF_USE_LCT", Value::Bool(true));
    upsert_field(&mut fields, "DEF_USE_PFT", Value::Bool(false));
    upsert_field(&mut fields, "DEF_USE_PC", Value::Bool(false));
    upsert_field(&mut fields, "DEF_LAI_MONTHLY", Value::Bool(true));
    upsert_field(&mut fields, "DEF_LAI_CHANGE_YEARLY", Value::Bool(false));
    upsert_field(
        &mut fields,
        "DEF_LC_YEAR",
        Value::Int(summary.start.year as i64),
    );
    upsert_field(
        &mut fields,
        "DEF_LAI_START_YEAR",
        Value::Int(summary.start.year as i64),
    );
    upsert_field(&mut fields, "DEF_LAI_END_YEAR", Value::Int(end.year as i64));
    upsert_field(
        &mut fields,
        "DEF_HIST_FREQ",
        Value::Str("HOURLY".to_owned()),
    );
    upsert_field(
        &mut fields,
        "DEF_HIST_groupby",
        Value::Str("YEAR".to_owned()),
    );
    upsert_field(&mut fields, "DEF_hist_vars_out_default", Value::Bool(true));
    upsert_field(&mut fields, "USE_SITE_LAI", Value::Bool(true));
    upsert_field(&mut fields, "USE_SITE_soilparameters", Value::Bool(true));
    upsert_field(&mut fields, "USE_SITE_soilreflectance", Value::Bool(true));
    upsert_field(&mut fields, "USE_SITE_lakedepth", Value::Bool(true));
    upsert_field(&mut fields, "USE_SITE_topography", Value::Bool(true));

    let mut runoff_scheme = 3_i32;
    for (k, v) in req.physics_overrides {
        if is_protected_field(k) {
            continue;
        }
        let parsed = parse_override_value(v);
        if k.eq_ignore_ascii_case("DEF_Runoff_SCHEME") {
            if let Value::Int(scheme) = parsed {
                runoff_scheme = scheme as i32;
            }
        }
        upsert_field(&mut fields, k, parsed);
    }

    let req_fields = required(&fields);
    std::fs::write(layout.case_nml(), render_case_nml(&req_fields))?;

    // 5. Execute mksrfdata-rs -> mkinidata-rs -> colm-rs
    let mksrfdata_bin = resolve_sidecar_binary("mksrfdata-rs", req.sidecar_dir)?;
    let mkinidata_bin = resolve_sidecar_binary("mkinidata-rs", req.sidecar_dir)?;
    let colm_bin = resolve_sidecar_binary("colm-rs", req.sidecar_dir)?;
    let case_str = layout.case_nml().display().to_string();

    Ok(PreparedColmCase {
        cell_idx,
        lat: req.latitude,
        layout,
        safe_case,
        clamped_lt,
        runoff_scheme,
        initial_soil: req.initial_soil,
        init_mode: req.init_mode.to_owned(),
        restart_path: req.restart_path.map(Path::to_path_buf),
        mksrfdata_bin,
        mkinidata_bin,
        colm_bin,
        case_str,
        started,
    })
}

fn run_pre_spinup_stages(prep: &PreparedColmCase) -> Result<()> {
    run_stage(
        &prep.mksrfdata_bin,
        &[&prep.case_str, "--subgrid", "lct", "--land-cover", "igbp"],
        &prep.layout.root,
        "mksrfdata-rs",
    )?;
    run_stage(
        &prep.mkinidata_bin,
        &[&prep.case_str, "--subgrid", "lct", "--land-cover", "igbp"],
        &prep.layout.root,
        "mkinidata-rs",
    )
}

fn finalize_colm_case(
    prep: &PreparedColmCase,
    expected_epochs_s: &[i64],
) -> Result<ColmHourlyOutputs> {
    let hist_files = find_history_files(&prep.layout.out(), &prep.safe_case)?;
    let raw = with_netcdf_lock(|| read_history_series(&hist_files))?;

    let theta_s_60cm: Vec<f64> = SOIL_THETA_S.iter().map(|&v| f64::from(v)).collect();
    let theta_s_root = depth_weighted_mean(&theta_s_60cm, 0.60).max(0.1);

    let rsur_mm_h = align_nearest(
        &raw.times_epoch_s,
        &raw.rsur_mm_s,
        expected_epochs_s,
        3600.0,
        0.0,
        0.0,
    );
    let rsub_mm_h = align_nearest(
        &raw.times_epoch_s,
        &raw.rsub_mm_s,
        expected_epochs_s,
        3600.0,
        0.0,
        0.0,
    );
    let rnof_mm_h = align_nearest(
        &raw.times_epoch_s,
        &raw.rnof_mm_s,
        expected_epochs_s,
        3600.0,
        0.0,
        0.0,
    );
    let qinfl_mm_h = align_nearest(
        &raw.times_epoch_s,
        &raw.qinfl_mm_s,
        expected_epochs_s,
        3600.0,
        0.0,
        0.0,
    );
    let h2osoi_surf_m3m3 = align_nearest(
        &raw.times_epoch_s,
        &raw.h2osoi_surf,
        expected_epochs_s,
        1.0,
        0.0,
        0.25,
    );
    let h2osoi_root_m3m3 = align_nearest(
        &raw.times_epoch_s,
        &raw.h2osoi_root,
        expected_epochs_s,
        1.0,
        0.0,
        0.25,
    );
    let soil_sat_pct = h2osoi_root_m3m3
        .iter()
        .map(|&v| ((v / theta_s_root) * 100.0).clamp(0.0, 100.0))
        .collect();
    let scv_mm = align_nearest(
        &raw.times_epoch_s,
        &raw.scv_mm,
        expected_epochs_s,
        1.0,
        0.0,
        0.0,
    );
    let snowdp_m = align_nearest(
        &raw.times_epoch_s,
        &raw.snowdp_m,
        expected_epochs_s,
        1.0,
        0.0,
        0.0,
    );
    let t_grnd_c = align_nearest(
        &raw.times_epoch_s,
        &raw.t_grnd_k,
        expected_epochs_s,
        1.0,
        -273.15,
        10.0,
    );
    let lfevpa_w_m2 = align_nearest(
        &raw.times_epoch_s,
        &raw.lfevpa,
        expected_epochs_s,
        1.0,
        0.0,
        0.0,
    );
    let fsena_w_m2 = align_nearest(
        &raw.times_epoch_s,
        &raw.fsena,
        expected_epochs_s,
        1.0,
        0.0,
        0.0,
    );
    let rnet_w_m2 = align_nearest(
        &raw.times_epoch_s,
        &raw.rnet,
        expected_epochs_s,
        1.0,
        0.0,
        0.0,
    );
    let etr_mm_h = align_nearest(
        &raw.times_epoch_s,
        &raw.etr_mm_s,
        expected_epochs_s,
        3600.0,
        0.0,
        0.0,
    );

    let matched_steps = expected_epochs_s
        .iter()
        .filter(|&&target| {
            raw.times_epoch_s
                .iter()
                .any(|&ep| (ep - target).abs() <= 5400)
        })
        .count();

    let align_layer_matrix = |src: &[[Option<f64>; 10]], scale: f64, offset: f64, default: f64| {
        let has_any = src.iter().any(|row| row.iter().any(|opt| opt.is_some()));
        if !has_any {
            return Vec::new();
        }
        (0..10)
            .map(|l| {
                let col: Vec<Option<f64>> = src.iter().map(|row| row[l]).collect();
                align_nearest(
                    &raw.times_epoch_s,
                    &col,
                    expected_epochs_s,
                    scale,
                    offset,
                    default,
                )
            })
            .collect()
    };
    let soil_liq_layers_m3m3 = align_layer_matrix(&raw.h2osoi_layers, 1.0, 0.0, 0.25);
    let soil_temp_layers_c = align_layer_matrix(&raw.t_soisno_layers, 1.0, -273.15, 10.0);

    let runtime_ms = prep.started.elapsed().as_millis() as u64;
    Ok(ColmHourlyOutputs {
        metadata: ColmRunMetadata {
            case_dir: prep.layout.root.display().to_string(),
            case_name: prep.safe_case.clone(),
            runtime_ms,
            landtype: prep.clamped_lt,
            runoff_scheme: prep.runoff_scheme,
            init_mode: prep.init_mode.clone(),
            history_files: hist_files.iter().map(|p| p.display().to_string()).collect(),
            matched_steps,
        },
        rsur_mm_h,
        rsub_mm_h,
        rnof_mm_h,
        qinfl_mm_h,
        h2osoi_surf_m3m3,
        h2osoi_root_m3m3,
        soil_sat_pct,
        scv_mm,
        snowdp_m,
        t_grnd_c,
        lfevpa_w_m2,
        fsena_w_m2,
        rnet_w_m2,
        etr_mm_h,
        soil_liq_layers_m3m3,
        soil_temp_layers_c,
    })
}

/// Run `mksrfdata-rs -> mkinidata-rs -> colm-rs` for a single forecast point.
pub fn run_single_point_colm(req: &ColmRunRequest<'_>) -> Result<ColmHourlyOutputs> {
    let prep = prepare_colm_case(0, req)?;
    run_pre_spinup_stages(&prep)?;
    with_netcdf_lock(|| {
        patch_restart_soil_state(
            &prep.layout.out(),
            &prep.safe_case,
            prep.initial_soil,
            &prep.init_mode,
            prep.restart_path.as_deref(),
        )
    })?;
    run_stage(
        &prep.colm_bin,
        &[&prep.case_str, "--land-cover", "igbp", "--case-outputs"],
        &prep.layout.root,
        "colm-rs",
    )?;
    finalize_colm_case(&prep, req.expected_epochs_s)
}

fn run_parallel_cell_stages<F>(
    cases: &[PreparedColmCase],
    worker_count: usize,
    stage: F,
) -> Result<()>
where
    F: Fn(&PreparedColmCase) -> Result<()> + Sync,
{
    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let err_mu: std::sync::Mutex<Option<anyhow::Error>> = std::sync::Mutex::new(None);

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                if let Ok(guard) = err_mu.lock() {
                    if guard.is_some() {
                        break;
                    }
                }
                let i = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= cases.len() {
                    break;
                }
                let prep = &cases[i];
                if let Err(err) = stage(prep) {
                    if let Ok(mut guard) = err_mu.lock() {
                        if guard.is_none() {
                            *guard = Some(err.context(format!(
                                "CoLM-rs failed on regional cell index {}",
                                prep.cell_idx
                            )));
                        }
                    }
                    break;
                }
            });
        }
    });

    if let Some(err) = err_mu
        .into_inner()
        .map_err(|_| anyhow::anyhow!("Regional CoLM worker mutex poisoned"))?
    {
        return Err(err);
    }
    Ok(())
}

/// Aggregated physical outputs and per-cell simulations for a regional/watershed domain.
pub struct RegionalColmOutputs {
    pub domain_mean: ColmHourlyOutputs,
    /// Row-major `ny * nx` matching `grid.spec`, `Some` iff active.
    pub cell_outputs: Vec<Option<ColmHourlyOutputs>>,
}

/// Run `mksrfdata-rs -> mkinidata-rs -> colm-rs` across all active cells in `grid`:
/// all in-process NetCDF reads/writes stay on the calling thread while heavy CoLM subprocesses
/// execute in parallel across bounded OS worker threads.
#[allow(clippy::too_many_arguments)]
pub fn run_regional_colm(
    base_case_dir: &Path,
    site_name: &str,
    grid: &crate::region::RegionalHourlyGrid,
    landtype: i32,
    expected_epochs_s: &[i64],
    init_mode: &str,
    physics_overrides: &BTreeMap<String, String>,
    restart_path: Option<&Path>,
    sidecar_dir: Option<&Path>,
    source_attr: &str,
    history_attr: &str,
) -> Result<RegionalColmOutputs> {
    let started = Instant::now();
    std::fs::create_dir_all(base_case_dir)?;
    let cells_root = base_case_dir.join("cells");
    if cells_root.exists() {
        let _ = std::fs::remove_dir_all(&cells_root);
    }

    let ny = grid.ny();
    let nx = grid.nx();
    let cells = grid.spec.active_cells();
    if cells.is_empty() {
        bail!("Regional grid contains zero active cells for CoLM-rs execution");
    }

    // Phase 1 (calling thread): write cell NetCDF forcing & self-contained case inputs
    let mut prepared = Vec::with_capacity(cells.len());
    for &(iy, ix, lat, lon) in &cells {
        let cell_idx = iy * nx + ix;
        let hourly = grid.cell_data[cell_idx]
            .as_ref()
            .context("Missing forcing data for active cell")?;
        let cell_dir = base_case_dir.join("cells").join(format!("c_{iy}_{ix}"));
        let cell_forcing_nc = cell_dir.join("forcing.nc");
        crate::nc_writer::write_point_forcing_nc_with_meta(
            hourly,
            lat as f32,
            lon as f32,
            &cell_forcing_nc,
            source_attr,
            history_attr,
        )?;
        let cell_soil = initial_soil_profile(hourly);
        let cell_name = format!("{site_name}_{iy}_{ix}");
        let prep = prepare_colm_case(
            cell_idx,
            &ColmRunRequest {
                case_dir: &cell_dir,
                site_name: &cell_name,
                latitude: lat,
                longitude: lon,
                elevation_m: hourly.elevation_m,
                landtype,
                forcing_nc: &cell_forcing_nc,
                expected_epochs_s,
                init_mode,
                physics_overrides,
                initial_soil: Some(cell_soil),
                restart_path,
                sidecar_dir,
            },
        )
        .with_context(|| format!("CoLM-rs failed on regional cell index {cell_idx}"))?;
        prepared.push(prep);
    }

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 6)
        .min(prepared.len());

    // Phase 2 (parallel subprocess workers): mksrfdata-rs -> mkinidata-rs
    run_parallel_cell_stages(&prepared, worker_count, run_pre_spinup_stages)?;

    // Phase 3 (calling thread): patch initial soil state inside restart NetCDF
    for prep in &prepared {
        with_netcdf_lock(|| {
            patch_restart_soil_state(
                &prep.layout.out(),
                &prep.safe_case,
                prep.initial_soil,
                &prep.init_mode,
                prep.restart_path.as_deref(),
            )
        })
        .with_context(|| format!("CoLM-rs failed on regional cell index {}", prep.cell_idx))?;
    }

    // Phase 4 (parallel subprocess workers): colm-rs main land-surface solver
    run_parallel_cell_stages(&prepared, worker_count, |prep| {
        run_stage(
            &prep.colm_bin,
            &[&prep.case_str, "--land-cover", "igbp", "--case-outputs"],
            &prep.layout.root,
            "colm-rs",
        )
    })?;

    // Phase 5 (calling thread): read simulated NetCDF histories & compute area-weighted mean
    let mut cell_outputs: Vec<Option<ColmHourlyOutputs>> = vec![None; ny * nx];
    let mut active_weighted: Vec<(f64, usize)> = Vec::with_capacity(prepared.len());
    for prep in &prepared {
        let out = finalize_colm_case(prep, expected_epochs_s)
            .with_context(|| format!("CoLM-rs failed on regional cell index {}", prep.cell_idx))?;
        let w = prep.lat.to_radians().cos().abs().max(0.1);
        cell_outputs[prep.cell_idx] = Some(out);
        active_weighted.push((w, prep.cell_idx));
    }

    let n_steps = expected_epochs_s.len();
    let mean_vec = |get: fn(&ColmHourlyOutputs) -> &[f64]| -> Vec<f64> {
        let mut out = vec![0.0; n_steps];
        for (t, slot) in out.iter_mut().enumerate().take(n_steps) {
            let mut num = 0.0;
            let mut den = 0.0;
            for &(w, idx) in &active_weighted {
                if let Some(cell) = cell_outputs[idx].as_ref() {
                    if let Some(&v) = get(cell).get(t) {
                        if v.is_finite() {
                            num += w * v;
                            den += w;
                        }
                    }
                }
            }
            *slot = if den > 0.0 { num / den } else { 0.0 };
        }
        out
    };

    let mean_layer_mat = |get: fn(&ColmHourlyOutputs) -> &[Vec<f64>]| -> Vec<Vec<f64>> {
        let n_layers = active_weighted
            .iter()
            .filter_map(|&(_, idx)| cell_outputs[idx].as_ref())
            .map(|c| get(c).len())
            .max()
            .unwrap_or(0);
        if n_layers == 0 {
            return Vec::new();
        }
        (0..n_layers)
            .map(|l| {
                let mut out = vec![0.0; n_steps];
                for (t, slot) in out.iter_mut().enumerate().take(n_steps) {
                    let mut num = 0.0;
                    let mut den = 0.0;
                    for &(w, idx) in &active_weighted {
                        if let Some(cell) = cell_outputs[idx].as_ref() {
                            if let Some(&v) = get(cell).get(l).and_then(|row| row.get(t)) {
                                if v.is_finite() {
                                    num += w * v;
                                    den += w;
                                }
                            }
                        }
                    }
                    *slot = if den > 0.0 { num / den } else { 0.0 };
                }
                out
            })
            .collect()
    };

    let sample_meta = cell_outputs
        .iter()
        .find_map(|o| o.as_ref())
        .map(|o| &o.metadata)
        .context("Regional CoLM produced no cell outputs")?;

    let domain_mean = ColmHourlyOutputs {
        metadata: ColmRunMetadata {
            case_dir: base_case_dir.display().to_string(),
            case_name: sanitize_case_name(site_name, landtype),
            runtime_ms: started.elapsed().as_millis() as u64,
            landtype: sample_meta.landtype,
            runoff_scheme: sample_meta.runoff_scheme,
            init_mode: init_mode.to_owned(),
            history_files: vec![],
            matched_steps: sample_meta.matched_steps,
        },
        rsur_mm_h: mean_vec(|c| &c.rsur_mm_h),
        rsub_mm_h: mean_vec(|c| &c.rsub_mm_h),
        rnof_mm_h: mean_vec(|c| &c.rnof_mm_h),
        qinfl_mm_h: mean_vec(|c| &c.qinfl_mm_h),
        h2osoi_surf_m3m3: mean_vec(|c| &c.h2osoi_surf_m3m3),
        h2osoi_root_m3m3: mean_vec(|c| &c.h2osoi_root_m3m3),
        soil_sat_pct: mean_vec(|c| &c.soil_sat_pct),
        scv_mm: mean_vec(|c| &c.scv_mm),
        snowdp_m: mean_vec(|c| &c.snowdp_m),
        t_grnd_c: mean_vec(|c| &c.t_grnd_c),
        lfevpa_w_m2: mean_vec(|c| &c.lfevpa_w_m2),
        fsena_w_m2: mean_vec(|c| &c.fsena_w_m2),
        rnet_w_m2: mean_vec(|c| &c.rnet_w_m2),
        etr_mm_h: mean_vec(|c| &c.etr_mm_h),
        soil_liq_layers_m3m3: mean_layer_mat(|c| &c.soil_liq_layers_m3m3),
        soil_temp_layers_c: mean_layer_mat(|c| &c.soil_temp_layers_c),
    };

    Ok(RegionalColmOutputs {
        domain_mean,
        cell_outputs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::HourlyData;
    use crate::nc_writer::write_point_forcing_nc;

    static NETCDF_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn executes_single_point_colm_rs_pipeline_end_to_end() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Requires release or debug sidecar binaries built alongside target/
        if resolve_sidecar_binary("colm-rs", None).is_err()
            || resolve_sidecar_binary("mksrfdata-rs", None).is_err()
            || resolve_sidecar_binary("mkinidata-rs", None).is_err()
        {
            return;
        }

        let tmp = std::env::temp_dir().join(format!("colm-forecast-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut times = Vec::new();
        let mut expected_epochs = Vec::new();
        let base_epoch = days_from_civil(2026, 7, 15) * 86_400;
        let mut temps = Vec::new();
        let mut dews = Vec::new();
        let mut psurf = Vec::new();
        let mut precip = Vec::new();
        let mut wind = Vec::new();
        let mut sw = Vec::new();
        let mut cc = Vec::new();

        for h in 0..48_i64 {
            let day = 15 + (h / 24);
            let hour = h % 24;
            times.push(format!("2026-07-{day:02}T{hour:02}:00"));
            expected_epochs.push(base_epoch + h * 3600);
            let diurnal = ((hour as f64 - 6.0) / 12.0 * std::f64::consts::PI).sin();
            temps.push(Some(22.0 + 5.0 * diurnal));
            dews.push(Some(16.0));
            psurf.push(Some(998.0));
            precip.push(Some(if (18..=24).contains(&h) { 12.0 } else { 0.0 }));
            wind.push(Some(3.5));
            sw.push(Some((550.0 * diurnal).max(0.0)));
            cc.push(Some(60.0));
        }

        let hourly = HourlyData {
            time: times,
            temperature_2m: temps,
            dew_point_2m: dews,
            surface_pressure: psurf,
            precipitation: precip,
            wind_speed_10m: wind,
            shortwave_radiation: sw,
            cloud_cover: cc,
            elevation_m: Some(140.0),
            ..Default::default()
        };

        let forc_nc = tmp.join("forcing.nc");
        write_point_forcing_nc(&hourly, 44.59, 123.51, &forc_nc).expect("write forcing nc");

        let case_dir = tmp.join("case_cn_cng");
        let overrides = BTreeMap::new();
        let initial_soil = initial_soil_profile(&hourly);
        let outputs = run_single_point_colm(&ColmRunRequest {
            case_dir: &case_dir,
            site_name: "怀来测试站",
            latitude: 44.59,
            longitude: 123.51,
            elevation_m: hourly.elevation_m,
            landtype: 10,
            forcing_nc: &forc_nc,
            expected_epochs_s: &expected_epochs,
            init_mode: "warm_spinup",
            physics_overrides: &overrides,
            initial_soil: Some(initial_soil),
            restart_path: None,
            sidecar_dir: None,
        })
        .expect("single point CoLM run should succeed");

        assert_eq!(outputs.rnof_mm_h.len(), 48);
        assert!(
            outputs.metadata.matched_steps >= 46,
            "matched_steps={}, files={:?}",
            outputs.metadata.matched_steps,
            outputs.metadata.history_files
        );
        assert!(outputs.rnof_mm_h.iter().all(|v| v.is_finite()));
        assert!(outputs.soil_sat_pct.iter().any(|&v| v > 1.0 && v <= 100.0));
        assert!(outputs.t_grnd_c.iter().all(|&v| v > -80.0 && v < 70.0));
        let peak_runoff = outputs.rnof_mm_h.iter().copied().fold(0.0_f64, f64::max);
        assert!(
            peak_runoff > 0.0,
            "heavy storm must produce positive CoLM runoff, got {peak_runoff}"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn dry_ifs_soil_assimilation_avoids_false_saturated_column() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if resolve_sidecar_binary("colm-rs", None).is_err()
            || resolve_sidecar_binary("mksrfdata-rs", None).is_err()
            || resolve_sidecar_binary("mkinidata-rs", None).is_err()
        {
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "colm_forecast_dry_soil_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create tmp dir");

        let mut times = Vec::new();
        let mut expected_epochs = Vec::new();
        let base_epoch = iso_to_epoch_seconds("2026-11-10T00:00").expect("epoch");
        let hours = 24usize;
        for h in 0..hours {
            let day = 10 + (h / 24);
            let hr = h % 24;
            times.push(format!("2026-11-{day:02}T{hr:02}:00"));
            expected_epochs.push(base_epoch + (h as i64) * 3600);
        }

        let hourly = HourlyData {
            time: times,
            temperature_2m: vec![Some(-2.0); hours],
            dew_point_2m: vec![Some(-8.0); hours],
            surface_pressure: vec![Some(860.0); hours],
            precipitation: vec![Some(0.0); hours],
            wind_speed_10m: vec![Some(4.0); hours],
            shortwave_radiation: vec![Some(200.0); hours],
            cloud_cover: vec![Some(20.0); hours],
            soil_temperature_0_to_7cm: vec![Some(-3.0); hours],
            soil_temperature_7_to_28cm: vec![Some(-1.5); hours],
            soil_temperature_28_to_100cm: vec![Some(1.2); hours],
            soil_moisture_0_to_7cm: vec![Some(0.25); hours],
            soil_moisture_7_to_28cm: vec![Some(0.26); hours],
            soil_moisture_28_to_100cm: vec![Some(0.23); hours],
            elevation_m: Some(1400.0),
            ..Default::default()
        };

        let forc_nc = tmp.join("forcing.nc");
        write_point_forcing_nc(&hourly, 41.79, 115.75, &forc_nc).expect("write forcing nc");
        let case_dir = tmp.join("case_dry");
        let overrides = BTreeMap::new();
        let initial_soil = initial_soil_profile(&hourly);
        let outputs = run_single_point_colm(&ColmRunRequest {
            case_dir: &case_dir,
            site_name: "CN-Cng",
            latitude: 41.79,
            longitude: 115.75,
            elevation_m: hourly.elevation_m,
            landtype: 10,
            forcing_nc: &forc_nc,
            expected_epochs_s: &expected_epochs,
            init_mode: "warm_spinup",
            physics_overrides: &overrides,
            initial_soil: Some(initial_soil),
            restart_path: None,
            sidecar_dir: None,
        })
        .expect("dry single point CoLM run should succeed");

        let peak_sat = outputs.soil_sat_pct.iter().copied().fold(0.0_f64, f64::max);
        assert!(
            peak_sat < 72.0,
            "dry assimilated IFS column must not spike to false cold-start saturation, got peak_sat={peak_sat}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn warm_restart_hydrates_soil_state_from_external_restart_file() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if resolve_sidecar_binary("colm-rs", None).is_err()
            || resolve_sidecar_binary("mksrfdata-rs", None).is_err()
            || resolve_sidecar_binary("mkinidata-rs", None).is_err()
        {
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "colm_forecast_warm_rst_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create tmp dir");

        // Build an external CoLM restart snapshot with elevated root soil water (~0.40 m3/m3)
        let ext_nc = tmp.join("external_rst.nc");
        {
            let mut f = netcdf::create(&ext_nc).expect("create external restart nc");
            f.add_dimension("patch", 1).unwrap();
            f.add_dimension("soilsnow", 15).unwrap();
            let mut t_soisno = [285.15_f64; 15];
            let mut wliq = [0.0_f64; 15];
            let wice = [0.0_f64; 15];
            for l in 0..10 {
                t_soisno[5 + l] = 286.15;
                wliq[5 + l] = 0.40 * DZ_SOIL_10[l] * 1000.0;
            }
            f.add_variable::<f64>("t_soisno", &["patch", "soilsnow"])
                .unwrap()
                .put_values(&t_soisno, ..)
                .unwrap();
            f.add_variable::<f64>("wliq_soisno", &["patch", "soilsnow"])
                .unwrap()
                .put_values(&wliq, ..)
                .unwrap();
            f.add_variable::<f64>("wice_soisno", &["patch", "soilsnow"])
                .unwrap()
                .put_values(&wice, ..)
                .unwrap();
            f.add_variable::<f64>("t_grnd", &["patch"])
                .unwrap()
                .put_values(&[286.15], ..)
                .unwrap();
            f.add_variable::<f64>("zwt", &["patch"])
                .unwrap()
                .put_values(&[1.2], ..)
                .unwrap();
        }

        let mut times = Vec::new();
        let mut expected_epochs = Vec::new();
        let base_epoch = iso_to_epoch_seconds("2026-11-10T00:00").expect("epoch");
        let hours = 24usize;
        for h in 0..hours {
            let day = 10 + (h / 24);
            let hr = h % 24;
            times.push(format!("2026-11-{day:02}T{hr:02}:00"));
            expected_epochs.push(base_epoch + (h as i64) * 3600);
        }
        let hourly = HourlyData {
            time: times,
            temperature_2m: vec![Some(12.0); hours],
            dew_point_2m: vec![Some(8.0); hours],
            surface_pressure: vec![Some(1010.0); hours],
            precipitation: vec![Some(0.0); hours],
            wind_speed_10m: vec![Some(2.0); hours],
            shortwave_radiation: vec![Some(200.0); hours],
            cloud_cover: vec![Some(20.0); hours],
            elevation_m: Some(50.0),
            ..Default::default()
        };

        let forc_nc = tmp.join("forcing.nc");
        write_point_forcing_nc(&hourly, 29.15, 116.20, &forc_nc).expect("write forcing nc");
        let case_dir = tmp.join("case_warm");
        let overrides = BTreeMap::new();
        let outputs = run_single_point_colm(&ColmRunRequest {
            case_dir: &case_dir,
            site_name: "CN-Pyl",
            latitude: 29.15,
            longitude: 116.20,
            elevation_m: hourly.elevation_m,
            landtype: 12,
            forcing_nc: &forc_nc,
            expected_epochs_s: &expected_epochs,
            init_mode: "warm_restart",
            physics_overrides: &overrides,
            initial_soil: Some(initial_soil_profile(&hourly)),
            restart_path: Some(&ext_nc),
            sidecar_dir: None,
        })
        .expect("warm_restart CoLM run should succeed");

        let peak_sat = outputs.soil_sat_pct.iter().copied().fold(0.0_f64, f64::max);
        assert!(
            peak_sat > 78.0,
            "external wet restart hydration must carry elevated soil saturation into colm-rs, got peak_sat={peak_sat}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
