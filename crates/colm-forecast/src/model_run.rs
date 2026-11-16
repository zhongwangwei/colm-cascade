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
    fields as build_case_fields, render as render_case_nml, required, spatial_fields, CaseSpec,
    Dirs, Layout, SpatialBounds, SpatialCaseSpec, SpatialGrid, Spinup, Window,
};
use colm_forcing::{
    civil::{civil_from_days, days_from_civil},
    render as render_forcing_nml, summarize, ForcingSpec,
};
use colm_namelist::Value;
use serde::{Deserialize, Serialize};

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

/// Physiographic soil texture & hydraulic class for regional heterogeneous surface parameterization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SoilPhysiographicClass {
    /// Verified CN-Cng USDA Silty-Loam baseline (preserves bit-exact single-point behavior).
    #[default]
    TemperateSiltyLoam,
    /// Subtropical weathered red ultisol clay-loam (South China / Guangdong hills).
    SubtropicalRedClayLoam,
    /// Low-lying fine alluvial delta clay-loam (Pearl River Delta / Chaoshan / plains).
    AlluvialDeltaClayLoam,
    /// Steep mountain gravelly sandy loam (high-slope hillslope / gorge terrain).
    MountainGravellySandyLoam,
    /// High-elevation alpine coarse loam.
    AlpineCoarseLoam,
}

impl SoilPhysiographicClass {
    pub fn label(self) -> &'static str {
        match self {
            Self::TemperateSiltyLoam => "temperate_silty_loam",
            Self::SubtropicalRedClayLoam => "subtropical_red_clay_loam",
            Self::AlluvialDeltaClayLoam => "alluvial_delta_clay_loam",
            Self::MountainGravellySandyLoam => "mountain_gravelly_sandy_loam",
            Self::AlpineCoarseLoam => "alpine_coarse_loam",
        }
    }

    /// Effective Mohr-Coulomb cohesion (kPa) and friction angle (deg) for slope stability.
    pub fn cohesion_kpa_and_phi_deg(self) -> (f64, f64) {
        match self {
            Self::TemperateSiltyLoam => (8.0, 28.0),
            Self::SubtropicalRedClayLoam => (11.5, 25.0),
            Self::AlluvialDeltaClayLoam => (7.0, 22.0),
            Self::MountainGravellySandyLoam => (5.5, 33.0),
            Self::AlpineCoarseLoam => (6.5, 31.0),
        }
    }

    pub fn bulk_density_kg_m3(self) -> f64 {
        match self {
            Self::TemperateSiltyLoam => 1420.0,
            Self::SubtropicalRedClayLoam => 1480.0,
            Self::AlluvialDeltaClayLoam => 1390.0,
            Self::MountainGravellySandyLoam => 1580.0,
            Self::AlpineCoarseLoam => 1520.0,
        }
    }

    /// Representative root-zone (0-60 cm) porosity `theta_s` and wilting point `theta_wp` [m3/m3].
    pub fn root_zone_theta_s_and_wp(self) -> (f64, f64) {
        let tbl = self.soil_table();
        let theta_s = depth_weighted_mean(&tbl.theta_s, 0.60).max(0.25);
        let theta_r = depth_weighted_mean(&tbl.theta_r, 0.60);
        let wp = (theta_r + 0.14 * (theta_s - theta_r)).clamp(0.06, theta_s * 0.55);
        (theta_s, wp)
    }

    /// Map a CoLM 12-class USDA soil texture index (`soil_texture` in `srfdata.nc`)
    /// to the closest physiographic soil class used for runoff & slope stability.
    pub fn from_usda_texture(code: i32) -> Option<Self> {
        match code {
            1..=3 => Some(Self::MountainGravellySandyLoam),
            4..=7 => Some(Self::TemperateSiltyLoam),
            8..=10 => Some(Self::SubtropicalRedClayLoam),
            11..=12 => Some(Self::AlluvialDeltaClayLoam),
            _ => None,
        }
    }

    fn soil_texture_code(self) -> i32 {
        match self {
            Self::TemperateSiltyLoam => 8,
            Self::SubtropicalRedClayLoam => 9,
            Self::AlluvialDeltaClayLoam => 11,
            Self::MountainGravellySandyLoam => 3,
            Self::AlpineCoarseLoam => 4,
        }
    }

    fn soil_albedos(self) -> (f64, f64, f64, f64) {
        match self {
            Self::TemperateSiltyLoam => (0.14, 0.25, 0.28, 0.39),
            Self::SubtropicalRedClayLoam => (0.12, 0.22, 0.26, 0.36),
            Self::AlluvialDeltaClayLoam => (0.11, 0.21, 0.24, 0.34),
            Self::MountainGravellySandyLoam => (0.15, 0.27, 0.30, 0.41),
            Self::AlpineCoarseLoam => (0.16, 0.28, 0.31, 0.42),
        }
    }

    fn soil_table(self) -> SoilTableProfile {
        match self {
            Self::TemperateSiltyLoam => SoilTableProfile {
                texture: 8,
                alpha_vgm_cm: SOIL_ALPHA_VGM,
                ba_alpha: SOIL_BA_ALPHA,
                ba_beta: SOIL_BA_BETA,
                bd_all: SOIL_BD_ALL,
                csol: SOIL_CSOL,
                k_s_cm_day: SOIL_K_S,
                k_solids: SOIL_K_SOLIDS,
                l_vgm: SOIL_L_VGM,
                lambda: SOIL_LAMBDA,
                n_vgm: SOIL_N_VGM,
                om_density: SOIL_OM_DENSITY,
                psi_s_cm: SOIL_PSI_S,
                theta_r: SOIL_THETA_R.map(f64::from),
                theta_s: SOIL_THETA_S.map(f64::from),
                tkdry: SOIL_TKDRY,
                tksatf: SOIL_TKSATF,
                tksatu: SOIL_TKSATU,
                vf_gravels: SOIL_VF_GRAVELS,
                vf_om: SOIL_VF_OM,
                vf_quartz: SOIL_VF_QUARTZ,
                vf_sand: SOIL_VF_SAND,
                wf_gravels: SOIL_WF_GRAVELS,
                wf_sand: SOIL_WF_SAND,
                vf_clay: SOIL_VF_CLAY,
                wf_clay: SOIL_WF_CLAY,
                wf_om: SOIL_WF_OM,
            },
            Self::SubtropicalRedClayLoam => build_scaled_soil_table(
                9,
                (0.145, 0.125),
                (0.468, 0.432),
                0.0072,
                1.21,
                -46.0,
                7.6,
                0.31,
                0.24,
                0.05,
                0.15,
                2.58,
                1.33,
            ),
            Self::AlluvialDeltaClayLoam => build_scaled_soil_table(
                11,
                (0.132, 0.118),
                (0.495, 0.452),
                0.0064,
                1.18,
                -52.0,
                4.8,
                0.35,
                0.18,
                0.02,
                0.14,
                2.54,
                1.28,
            ),
            Self::MountainGravellySandyLoam => build_scaled_soil_table(
                3,
                (0.075, 0.068),
                (0.422, 0.392),
                0.0210,
                1.46,
                -24.0,
                38.0,
                0.12,
                0.50,
                0.22,
                0.21,
                2.88,
                1.56,
            ),
            Self::AlpineCoarseLoam => build_scaled_soil_table(
                4,
                (0.082, 0.074),
                (0.435, 0.402),
                0.0165,
                1.41,
                -29.0,
                26.0,
                0.14,
                0.44,
                0.16,
                0.20,
                2.82,
                1.51,
            ),
        }
    }
}

struct SoilTableProfile {
    texture: i32,
    alpha_vgm_cm: [f64; 10],
    ba_alpha: [f64; 10],
    ba_beta: [f64; 10],
    bd_all: [f64; 10],
    csol: [f64; 10],
    k_s_cm_day: [f32; 10],
    k_solids: [f32; 10],
    l_vgm: [f32; 10],
    lambda: [f32; 10],
    n_vgm: [f32; 10],
    om_density: [f32; 10],
    psi_s_cm: [f32; 10],
    theta_r: [f64; 10],
    theta_s: [f64; 10],
    tkdry: [f32; 10],
    tksatf: [f32; 10],
    tksatu: [f32; 10],
    vf_gravels: [f32; 10],
    vf_om: [f32; 10],
    vf_quartz: [f32; 10],
    vf_sand: [f32; 10],
    wf_gravels: [f32; 10],
    wf_sand: [f32; 10],
    vf_clay: [f64; 10],
    wf_clay: [f64; 10],
    wf_om: [f64; 10],
}

#[allow(clippy::too_many_arguments)]
fn build_scaled_soil_table(
    texture: i32,
    theta_r_top_bot: (f64, f64),
    theta_s_top_bot: (f64, f64),
    alpha_vgm_cm: f64,
    n_vgm: f64,
    psi_s_cm: f32,
    k_s_cm_day: f32,
    clay_frac: f64,
    sand_frac: f64,
    gravel_frac: f32,
    tkdry: f32,
    tksatf: f32,
    tksatu: f32,
) -> SoilTableProfile {
    let mut theta_r = [0.0_f64; 10];
    let mut theta_s = [0.0_f64; 10];
    let mut alpha_arr = [alpha_vgm_cm; 10];
    let mut bd_all = [1420.0_f64; 10];
    let mut csol = [1220000.0_f64; 10];
    let mut k_s = [k_s_cm_day; 10];
    let mut n_arr = [n_vgm as f32; 10];
    let mut psi_arr = [psi_s_cm; 10];
    let mut tkd_arr = [tkdry; 10];
    let mut tksf_arr = [tksatf; 10];
    let mut tksu_arr = [tksatu; 10];
    let mut vf_om = [0.0_f32; 10];
    let mut wf_om = [0.0_f64; 10];
    let mut om_density = [0.0_f32; 10];

    for l in 0..10 {
        let f = (l as f64) / 9.0;
        let f_phys = if l == 0 { 0.0 } else { ((l - 1) as f64) / 7.0 }.clamp(0.0, 1.0);
        theta_r[l] = theta_r_top_bot.0 + (theta_r_top_bot.1 - theta_r_top_bot.0) * f_phys;
        theta_s[l] = theta_s_top_bot.0 + (theta_s_top_bot.1 - theta_s_top_bot.0) * f_phys;
        alpha_arr[l] = alpha_vgm_cm * (1.0 - 0.12 * f_phys);
        n_arr[l] = (n_vgm * (1.0 - 0.05 * f_phys)) as f32;
        psi_arr[l] = psi_s_cm * (1.0 + 0.15 * f_phys) as f32;
        k_s[l] = (f64::from(k_s_cm_day) * (1.0 - 0.35 * f_phys)).max(1.2) as f32;
        bd_all[l] = (1330.0 + 210.0 * f).clamp(1240.0, 1680.0);
        csol[l] = 1_160_000.0 + 180_000.0 * f;
        tkd_arr[l] = (f64::from(tkdry) * (1.0 + 0.18 * f)).clamp(0.10, 0.35) as f32;
        tksf_arr[l] = (f64::from(tksatf) * (1.0 + 0.06 * f)) as f32;
        tksu_arr[l] = (f64::from(tksatu) * (1.0 + 0.08 * f)) as f32;
        let om_v = (0.032 - 0.022 * f_phys).max(0.008);
        vf_om[l] = om_v as f32;
        wf_om[l] = om_v * 0.48;
        om_density[l] = (20.0 - 12.0 * f_phys).max(6.0) as f32;
    }

    let vf_clay_v = (clay_frac * 0.85).clamp(0.05, 0.48);
    let wf_clay_v = clay_frac.clamp(0.06, 0.55);
    let vf_sand_v = (sand_frac * 0.90).clamp(0.06, 0.65) as f32;
    let wf_sand_v = sand_frac.clamp(0.08, 0.72) as f32;
    let wf_grav_v = (gravel_frac * 1.04).clamp(0.0, 0.40);

    SoilTableProfile {
        texture,
        alpha_vgm_cm: alpha_arr,
        ba_alpha: [0.22; 10],
        ba_beta: [14.0; 10],
        bd_all,
        csol,
        k_s_cm_day: k_s,
        k_solids: [1.82; 10],
        l_vgm: SOIL_L_VGM,
        lambda: [(n_vgm - 1.0).clamp(0.08, 0.35) as f32; 10],
        n_vgm: n_arr,
        om_density,
        psi_s_cm: psi_arr,
        theta_r,
        theta_s,
        tkdry: tkd_arr,
        tksatf: tksf_arr,
        tksatu: tksu_arr,
        vf_gravels: [gravel_frac; 10],
        vf_om,
        vf_quartz: [(sand_frac as f32 * 0.65).clamp(0.10, 0.55); 10],
        vf_sand: [vf_sand_v; 10],
        wf_gravels: [wf_grav_v; 10],
        wf_sand: [wf_sand_v; 10],
        vf_clay: [vf_clay_v; 10],
        wf_clay: [wf_clay_v; 10],
        wf_om,
    }
}

/// Map CoLM 10-layer soil index (`0..10`) to `srfdata.nc`'s 8-layer source soil index
/// (`0, 0, 1, 2, 3, 4, 5, 6, 7, 7`).
pub const fn colm_layer_src_idx(layer: usize) -> usize {
    let dec = layer.saturating_sub(1);
    if dec < 7 {
        dec
    } else {
        7
    }
}

/// Real 8-layer soil hydraulics & surface morphology materialized by `mksrfdata-rs` into `srfdata.nc`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct MaterializedSoilHydraulics {
    pub theta_s: [f64; 8],
    pub theta_r: [f64; 8],
    pub alpha_vgm_cm: [f64; 8],
    pub n_vgm: [f64; 8],
    pub l_vgm: [f64; 8],
    pub psi_s_cm: [f64; 8],
    pub lambda: [f64; 8],
    pub k_s_cm_day: [f64; 8],
    pub bd_all_kg_m3: [f64; 8],
    pub elevation_m: Option<f64>,
    pub elvstd_m: Option<f64>,
    pub sloperatio: Option<f64>,
    pub urban_fraction: f64,
}

impl MaterializedSoilHydraulics {
    /// Construct fallback 8-layer hydraulics from a lookup [`SoilPhysiographicClass`].
    pub fn from_soil_class(
        soil_class: SoilPhysiographicClass,
        elevation_m: Option<f64>,
        elvstd_m: Option<f64>,
        sloperatio: Option<f64>,
        urban_fraction: f64,
    ) -> Self {
        let tbl = soil_class.soil_table();
        let mut theta_s = [0.0; 8];
        let mut theta_r = [0.0; 8];
        let mut alpha_vgm_cm = [0.0; 8];
        let mut n_vgm = [0.0; 8];
        let mut l_vgm = [0.0; 8];
        let mut psi_s_cm = [0.0; 8];
        let mut lambda = [0.0; 8];
        let mut k_s_cm_day = [0.0; 8];
        let mut bd_all_kg_m3 = [0.0; 8];
        for s in 0..8_usize {
            // In 10-layer `SoilTableProfile`, indices `0` and `1` duplicate source layer `0`,
            // while indices `2..9` correspond to source layers `1..8`.
            let i10 = if s == 0 { 0 } else { s + 1 };
            theta_s[s] = tbl.theta_s[i10];
            theta_r[s] = tbl.theta_r[i10];
            alpha_vgm_cm[s] = tbl.alpha_vgm_cm[i10];
            n_vgm[s] = f64::from(tbl.n_vgm[i10]);
            l_vgm[s] = f64::from(tbl.l_vgm[i10]);
            psi_s_cm[s] = f64::from(tbl.psi_s_cm[i10]);
            lambda[s] = f64::from(tbl.lambda[i10]);
            k_s_cm_day[s] = f64::from(tbl.k_s_cm_day[i10]);
            bd_all_kg_m3[s] = tbl.bd_all[i10];
        }
        Self {
            theta_s,
            theta_r,
            alpha_vgm_cm,
            n_vgm,
            l_vgm,
            psi_s_cm,
            lambda,
            k_s_cm_day,
            bd_all_kg_m3,
            elevation_m,
            elvstd_m,
            sloperatio,
            urban_fraction: urban_fraction.clamp(0.0, 1.0),
        }
    }

    /// Compute VGM volumetric water content at matric head `psi_mm` (`< 0`, e.g. `-3300.0` mm for
    /// field capacity or `-150_000.0` mm for wilting point), falling back to Campbell retention
    /// when VGM parameters are degenerate.
    pub fn layer_vgm_theta_at_psi_mm(&self, src_idx: usize, psi_mm: f64) -> f64 {
        let s = src_idx.min(7);
        let tr = self.theta_r[s].clamp(0.0, 0.35);
        let ts = self.theta_s[s].max(tr + 0.05);
        let h_mm = (-psi_mm).max(1.0);
        let alpha_mm = self.alpha_vgm_cm[s] * 0.1;
        let n_v = self.n_vgm[s];
        if alpha_mm > 1.0e-6 && n_v > 1.02 {
            let m_v = 1.0 - 1.0 / n_v;
            let se = (1.0 + (alpha_mm * h_mm).powf(n_v)).powf(-m_v);
            (tr + (ts - tr) * se).clamp(tr, ts)
        } else {
            let psi_s_mm = (self.psi_s_cm[s].abs() * 10.0).max(10.0);
            let lam = self.lambda[s].clamp(0.05, 0.8);
            let se = if h_mm <= psi_s_mm {
                1.0
            } else {
                (psi_s_mm / h_mm).powf(lam)
            };
            (tr + (ts - tr) * se).clamp(tr, ts)
        }
    }

    /// Depth-weighted 0–60 cm root-zone `(theta_s, theta_fc[-33 kPa], theta_wp[-1500 kPa])` [m3/m3].
    pub fn root_zone_theta_s_fc_wp(&self) -> (f64, f64, f64) {
        let mut ts_layers = [0.0; 10];
        let mut fc_layers = [0.0; 10];
        let mut wp_layers = [0.0; 10];
        for l in 0..10_usize {
            let s = colm_layer_src_idx(l);
            ts_layers[l] = self.theta_s[s].max(0.15);
            wp_layers[l] = self.layer_vgm_theta_at_psi_mm(s, -150_000.0);
            fc_layers[l] = self
                .layer_vgm_theta_at_psi_mm(s, -3_300.0)
                .clamp(wp_layers[l] + 0.03, ts_layers[l] * 0.96);
        }
        let ts = depth_weighted_mean(&ts_layers, 0.60).max(0.25);
        let wp = depth_weighted_mean(&wp_layers, 0.60).clamp(0.04, ts * 0.60);
        let fc = depth_weighted_mean(&fc_layers, 0.60).clamp(wp + 0.04, ts * 0.95);
        (ts, fc, wp)
    }

    /// Derive physically consistent `(cohesion_kpa, phi_deg, gamma_sat_kN_m3)` from real soil
    /// bulk density `soil_BD_all` and VGM pore structure, anchored around `fallback_class`.
    pub fn effective_cohesion_kpa_and_phi_deg(
        &self,
        fallback_class: SoilPhysiographicClass,
    ) -> (f64, f64, f64) {
        let (base_c, base_phi) = fallback_class.cohesion_kpa_and_phi_deg();
        let bd_root = self.bd_all_kg_m3[..6].iter().sum::<f64>() / 6.0;
        let ts_root = self.theta_s[..6].iter().sum::<f64>() / 6.0;
        let n_root = self.n_vgm[..6].iter().sum::<f64>() / 6.0;
        let alpha_root = self.alpha_vgm_cm[..6].iter().sum::<f64>() / 6.0;

        let gamma_sat = ((bd_root.clamp(900.0, 2100.0) + ts_root.clamp(0.25, 0.65) * 1000.0)
            * 9.80616
            / 1000.0)
            .clamp(16.0, 22.5);
        // Fine-textured soils (smaller alpha / smaller n) exhibit higher effective cohesion & lower phi;
        // coarse-grained soils (higher alpha / higher n / higher BD) exhibit higher friction angle.
        let alpha_norm = ((alpha_root / 0.025) - 1.0).clamp(-0.6, 1.2);
        let bd_norm = ((bd_root - 1400.0) / 300.0).clamp(-1.0, 1.0);
        let n_norm = ((n_root - 1.28) / 0.25).clamp(-0.6, 1.0);
        let cohesion_kpa = (base_c * (1.0 - 0.18 * alpha_norm + 0.10 * bd_norm)).clamp(4.0, 18.0);
        let phi_deg = (base_phi + 2.5 * n_norm + 1.5 * bd_norm).clamp(20.0, 38.0);
        (cohesion_kpa, phi_deg, gamma_sat)
    }
}

/// Spatially varying cell land-surface, terrain, and soil specification for regional runs.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RegionalCellSurfaceSpec {
    pub landtype: i32,
    pub sloperatio: f64,
    pub elvstd_m: f64,
    pub soil_class: SoilPhysiographicClass,
    pub impervious_frac: f64,
    #[serde(default)]
    pub soil_hydraulics: Option<MaterializedSoilHydraulics>,
}

impl Default for RegionalCellSurfaceSpec {
    fn default() -> Self {
        Self {
            landtype: 1,
            sloperatio: 0.005,
            elvstd_m: 15.0,
            soil_class: SoilPhysiographicClass::default(),
            impervious_frac: 0.0,
            soil_hydraulics: None,
        }
    }
}

fn classify_terrain_climate_surface(
    lat: f64,
    lon: f64,
    elev: f64,
    macro_slope: f64,
    elvstd_m: f64,
    initial_soil: Option<InitialSoilProfile>,
    override_landtype: Option<i32>,
) -> (i32, f64, SoilPhysiographicClass) {
    let clamped_override = override_landtype.map(|lt| lt.clamp(1, 17));
    let sloperatio = (macro_slope * 1.4).clamp(0.002, 0.25);

    // Urban agglomeration delta footprints (Pearl River Delta core, Chaoshan, Zhanjiang)
    let in_prd_core = (22.45..=23.35).contains(&lat) && (112.90..=114.35).contains(&lon);
    let in_chaoshan_core = (23.20..=23.65).contains(&lat) && (116.40..=116.90).contains(&lon);
    let in_zhanjiang_core = (21.05..=21.40).contains(&lat) && (110.20..=110.55).contains(&lon);
    let is_urban_core = elev < 65.0 && (in_prd_core || in_chaoshan_core || in_zhanjiang_core);

    let (landtype, impervious_frac) = if let Some(ov) = clamped_override {
        if is_urban_core || (ov == 13 && elev < 120.0) {
            (
                13,
                if in_prd_core && elev < 45.0 {
                    0.68
                } else {
                    0.52
                },
            )
        } else if elev >= 220.0 || macro_slope >= 0.014 {
            let forest_lt = if lat < 26.5 {
                if matches!(ov, 1..=5) {
                    ov
                } else {
                    2
                }
            } else if matches!(ov, 1..=8) {
                ov
            } else {
                5
            };
            (forest_lt, 0.03)
        } else if elev < 55.0 && macro_slope < 0.008 {
            let delta_lt = if ov == 13 || (matches!(ov, 1..=5) && elev < 25.0) {
                12
            } else {
                ov
            };
            (delta_lt, 0.10)
        } else {
            let imp = match ov {
                13 => 0.60,
                12 | 14 => 0.08,
                _ => 0.04,
            };
            (ov, imp)
        }
    } else if is_urban_core {
        (
            13,
            if in_prd_core && elev < 45.0 {
                0.68
            } else {
                0.52
            },
        )
    } else if elev >= 4500.0 || (lat.abs() >= 70.0 && elev >= 1200.0) {
        (15, 0.0)
    } else if elev >= 3200.0 {
        (16, 0.01)
    } else if elev >= 220.0 || macro_slope >= 0.014 {
        let forest_lt = if lat.abs() < 26.5 {
            2 // Evergreen Broadleaf Forest
        } else if lat.abs() >= 52.0 {
            1 // Evergreen Needleleaf Forest
        } else {
            5 // Mixed Forest
        };
        (forest_lt, 0.03)
    } else if elev < 55.0 && macro_slope < 0.008 {
        if lat.abs() < 40.0 {
            (12, 0.10) // Croplands in fertile lowland / delta
        } else {
            (10, 0.06) // Temperate / boreal grasslands
        }
    } else {
        let moist_hint = initial_soil
            .and_then(|s| s.theta_0_7cm.or(s.theta_7_28cm))
            .unwrap_or(0.24);
        if lat.abs() < 32.0 && moist_hint >= 0.20 {
            (14, 0.08) // Cropland / Natural Vegetation Mosaic
        } else {
            (10, 0.04) // Grasslands
        }
    };

    let _ = sloperatio;
    let soil_class = if elev >= 1800.0 || (lat.abs() >= 36.0 && elev >= 900.0) {
        SoilPhysiographicClass::AlpineCoarseLoam
    } else if macro_slope >= 0.025 || elev >= 420.0 || elvstd_m >= 120.0 {
        SoilPhysiographicClass::MountainGravellySandyLoam
    } else if elev < 45.0 && macro_slope < 0.009 {
        SoilPhysiographicClass::AlluvialDeltaClayLoam
    } else if lat.abs() < 27.5 {
        SoilPhysiographicClass::SubtropicalRedClayLoam
    } else {
        SoilPhysiographicClass::TemperateSiltyLoam
    };

    (landtype, impervious_frac, soil_class)
}

/// Derive a fallback single-point land-surface, terrain, and soil specification purely from
/// location, elevation/slope, and optional antecedent soil moisture (or explicit override).
pub fn derive_point_surface_spec(
    lat: f64,
    lon: f64,
    elevation_m: Option<f64>,
    slope: Option<f64>,
    initial_soil: Option<InitialSoilProfile>,
    override_landtype: Option<i32>,
) -> RegionalCellSurfaceSpec {
    let elev = elevation_m
        .filter(|v| v.is_finite())
        .unwrap_or(50.0)
        .max(0.0);
    let macro_slope = slope
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(if elev >= 600.0 {
            0.035
        } else if elev >= 200.0 {
            0.016
        } else {
            0.004
        });
    let sloperatio = (macro_slope * 1.4).clamp(0.002, 0.25);
    let elvstd_m = (1.0 + 0.04 * elev.min(800.0)).clamp(0.8, 450.0);
    let (landtype, impervious_frac, soil_class) = classify_terrain_climate_surface(
        lat,
        lon,
        elev,
        macro_slope,
        elvstd_m,
        initial_soil,
        override_landtype,
    );
    RegionalCellSurfaceSpec {
        landtype,
        sloperatio,
        elvstd_m,
        soil_class,
        impervious_frac,
        soil_hydraulics: None,
    }
}

/// Derive heterogeneous per-cell `IGBP` landtype, `sloperatio`, `elvstd`, and soil class
/// from active grid topography, coordinates, and optional baseline land cover override.
pub fn derive_regional_cell_surface_specs(
    grid: &crate::region::RegionalHourlyGrid,
    base_landtype: Option<i32>,
) -> Vec<Option<RegionalCellSurfaceSpec>> {
    let ny = grid.ny();
    let nx = grid.nx();
    let step_deg = grid.spec.step_deg.max(0.05);
    let dy_m = step_deg * 111_320.0;

    let elev_at = |iy: usize, ix: usize| -> Option<f64> {
        let idx = iy * nx + ix;
        if !grid.spec.active_mask[idx] {
            return None;
        }
        grid.cell_data[idx]
            .as_ref()
            .and_then(|h| h.elevation_m)
            .filter(|v| v.is_finite())
            .map(|v| v.max(0.0))
    };

    let mut out = vec![None; ny * nx];
    for iy in 0..ny {
        let lat = grid.spec.lats[iy];
        let dx_m = (step_deg * 111_320.0 * lat.to_radians().cos().abs()).max(1_500.0);
        for ix in 0..nx {
            let idx = iy * nx + ix;
            if !grid.spec.active_mask[idx] {
                continue;
            }
            let lon = grid.spec.lons[ix];
            let elev = elev_at(iy, ix).unwrap_or(50.0);

            let e_w = ix.checked_sub(1).and_then(|jx| elev_at(iy, jx));
            let e_e = if ix + 1 < nx {
                elev_at(iy, ix + 1)
            } else {
                None
            };
            let dz_dx = match (e_w, e_e) {
                (Some(w), Some(e)) => (e - w) / (2.0 * dx_m),
                (Some(w), None) => (elev - w) / dx_m,
                (None, Some(e)) => (e - elev) / dx_m,
                (None, None) => 0.0,
            };

            let e_s = iy.checked_sub(1).and_then(|jy| elev_at(jy, ix));
            let e_n = if iy + 1 < ny {
                elev_at(iy + 1, ix)
            } else {
                None
            };
            let dz_dy = match (e_s, e_n) {
                (Some(s), Some(n)) => (n - s) / (2.0 * dy_m),
                (Some(s), None) => (elev - s) / dy_m,
                (None, Some(n)) => (n - elev) / dy_m,
                (None, None) => 0.0,
            };

            let macro_slope = dz_dx.hypot(dz_dy);
            let sloperatio = (macro_slope * 1.4).clamp(0.002, 0.25);

            let mut patch_elevs = Vec::with_capacity(9);
            for dy in -1_isize..=1 {
                for dx in -1_isize..=1 {
                    let ny_i = iy as isize + dy;
                    let nx_i = ix as isize + dx;
                    if ny_i >= 0 && ny_i < ny as isize && nx_i >= 0 && nx_i < nx as isize {
                        if let Some(ev) = elev_at(ny_i as usize, nx_i as usize) {
                            patch_elevs.push(ev);
                        }
                    }
                }
            }
            let elvstd_m = if patch_elevs.len() >= 2 {
                let mean = patch_elevs.iter().sum::<f64>() / (patch_elevs.len() as f64);
                let var = patch_elevs.iter().map(|v| (v - mean).powi(2)).sum::<f64>()
                    / (patch_elevs.len() as f64);
                var.sqrt()
                    .max(1.0 + 0.04 * elev.min(800.0))
                    .clamp(0.8, 450.0)
            } else {
                (1.0 + 0.04 * elev.min(800.0)).clamp(0.8, 450.0)
            };

            let init_soil = grid.cell_data[idx].as_ref().map(initial_soil_profile);
            let (landtype, impervious_frac, soil_class) = classify_terrain_climate_surface(
                lat,
                lon,
                elev,
                macro_slope,
                elvstd_m,
                init_soil,
                base_landtype,
            );

            out[idx] = Some(RegionalCellSurfaceSpec {
                landtype,
                sloperatio,
                elvstd_m,
                soil_class,
                impervious_frac,
                soil_hydraulics: None,
            });
        }
    }
    out
}

/// Persistent per-cell physical state snapshot at `T0` for rolling `warm_restart` cycles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellWarmStateSnapshot {
    pub cell_idx: usize,
    pub lat: f64,
    pub lon: f64,
    pub soil_liq_m3m3: [f64; 10],
    pub soil_temp_c: [f64; 10],
    pub t_grnd_k: f64,
    pub zwt_m: f64,
    pub wa_mm: f64,
    pub snowdp_m: f64,
    pub scv_mm: f64,
    #[serde(default)]
    pub channel_storage_m3: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t0_restart_nc: Option<String>,
}

/// Complete domain-wide forecast state bundle persisted at `T0` (`t0_state_snapshot.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastWarmStateBundle {
    pub saved_at_utc: String,
    pub valid_t0_iso: String,
    pub valid_t0_epoch_s: i64,
    pub spatial_mode: String,
    pub source_id: String,
    pub cells: Vec<CellWarmStateSnapshot>,
}

/// Transparent provenance diagnostics of how `T0` land-surface & river states were initialized.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ForecastInitDiagnostics {
    pub init_mode: String,
    pub source_kind: String,
    pub matched_warm_cells: usize,
    pub total_active_cells: usize,
    pub assimilated_4layer_soil: bool,
    pub assimilated_snowpack: bool,
    pub hydrated_hydraulic_equilibrium: bool,
    pub heterogeneous_soil_classes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warm_snapshot_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rawdata_path: Option<String>,
}

/// Initial soil, snow, and surface state for step-0 restart assimilation.
#[derive(Debug, Clone, Copy, Default)]
pub struct InitialSoilProfile {
    pub theta_0_7cm: Option<f64>,
    pub theta_7_28cm: Option<f64>,
    pub theta_28_100cm: Option<f64>,
    pub theta_100_289cm: Option<f64>,
    pub temp_0_7cm_c: Option<f64>,
    pub temp_7_28cm_c: Option<f64>,
    pub temp_28_100cm_c: Option<f64>,
    pub temp_100_289cm_c: Option<f64>,
    pub t2m_c: Option<f64>,
    pub snow_depth_m: Option<f64>,
    pub precip_0_mm_h: Option<f64>,
    pub rh_0_pct: Option<f64>,
}

/// Optional frozen-model execution context (`DEF_dir_runtime`, `colm-model`
/// overlay parameters/physics/hybrid bundle, and provenance metadata).
#[derive(Debug, Clone, Copy, Default)]
pub struct ColmModelExecOpts<'a> {
    pub runtime_dir: Option<&'a Path>,
    pub model_overlay: Option<&'a colm_model::Overlay>,
    pub hybrid_assets_root: Option<&'a Path>,
    pub model_id: Option<&'a str>,
    pub model_revision: Option<u64>,
}

/// Input parameters for running a single-point pure-Rust CoLM forecast case.
pub struct ColmRunRequest<'a> {
    pub case_dir: &'a Path,
    pub site_name: &'a str,
    pub latitude: f64,
    pub longitude: f64,
    pub elevation_m: Option<f64>,
    pub landtype: Option<i32>,
    pub forcing_nc: &'a Path,
    pub expected_epochs_s: &'a [i64],
    pub target_t0_epoch_s: Option<i64>,
    pub init_mode: &'a str,
    pub physics_overrides: &'a BTreeMap<String, String>,
    pub initial_soil: Option<InitialSoilProfile>,
    pub restart_path: Option<&'a Path>,
    pub sidecar_dir: Option<&'a Path>,
    pub rawdata_dir: Option<&'a Path>,
    pub model_exec: ColmModelExecOpts<'a>,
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
    /// Continuation boundary; earlier aligned values are placeholders, not simulated history.
    pub simulation_start_epoch_s: Option<i64>,
    pub surface_source: String,
    pub rawdata_path: Option<String>,
    pub runtime_path: Option<String>,
    pub model_id: Option<String>,
    pub model_revision: Option<u64>,
    pub hybrid_enabled: bool,
    pub applied_parameter_count: usize,
    pub t0_restart_nc: Option<String>,
}

/// Hourly simulated outputs aligned index-for-index to `HourlyData` / `ForecastSeries`.
#[derive(Debug, Clone)]
pub struct ColmHourlyOutputs {
    pub metadata: ColmRunMetadata,
    pub soil_hydraulics: Option<MaterializedSoilHydraulics>,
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
    pub zwt_m: Vec<f64>,
    pub wa_mm: Vec<f64>,
    pub wdsrf_mm: Vec<f64>,
    pub frcsat: Vec<f64>,
    pub rsur_ie_mm_h: Vec<f64>,
    pub rsur_se_mm_h: Vec<f64>,
    pub forc_snow_mm_h: Vec<f64>,
    pub fevpg_mm_h: Vec<f64>,
    pub fsno: Vec<f64>,
    pub snowmelt_mm_h: Vec<f64>,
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

/// Write a self-contained single-point or cell `site.nc` satisfying all CoLM `USE_SITE_*` checks.
fn write_synthetic_site_nc(
    path: &Path,
    latitude: f64,
    longitude: f64,
    elevation_m: f64,
    landtype: i32,
    lai_years: &[i32],
    surface: Option<&RegionalCellSurfaceSpec>,
) -> Result<()> {
    let soil_class = surface.map(|s| s.soil_class).unwrap_or_default();
    let soil_tbl = soil_class.soil_table();
    let sloperatio = surface.map(|s| s.sloperatio).unwrap_or(0.005);
    let elvstd = surface.map(|s| s.elvstd_m).unwrap_or(0.5);
    let (alb_sv, alb_dv, alb_sn, alb_dn) = soil_class.soil_albedos();
    let effective_lt = surface.map(|s| s.landtype).unwrap_or(landtype);
    let clamped_lt = effective_lt.clamp(1, 17);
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
        .put_value(elvstd, ())?;
    file.add_variable::<f64>("sloperatio", &[])?
        .put_value(sloperatio, ())?;
    file.add_variable::<i32>("soil_texture", &[])?
        .put_value(soil_class.soil_texture_code(), ())?;
    file.add_variable::<f64>("soil_s_v_alb", &[])?
        .put_value(alb_sv, ())?;
    file.add_variable::<f64>("soil_d_v_alb", &[])?
        .put_value(alb_dv, ())?;
    file.add_variable::<f64>("soil_s_n_alb", &[])?
        .put_value(alb_sn, ())?;
    file.add_variable::<f64>("soil_d_n_alb", &[])?
        .put_value(alb_dn, ())?;

    let theta_r_f32: [f32; 10] = soil_tbl.theta_r.map(|v| v as f32);
    let theta_s_f32: [f32; 10] = soil_tbl.theta_s.map(|v| v as f32);

    // 10-layer soil profile arrays
    file.add_variable::<f64>("soil_alpha_vgm", &["soil"])?
        .put_values(&soil_tbl.alpha_vgm_cm, ..)?;
    file.add_variable::<f64>("soil_BA_alpha", &["soil"])?
        .put_values(&soil_tbl.ba_alpha, ..)?;
    file.add_variable::<f64>("soil_BA_beta", &["soil"])?
        .put_values(&soil_tbl.ba_beta, ..)?;
    file.add_variable::<f64>("soil_BD_all", &["soil"])?
        .put_values(&soil_tbl.bd_all, ..)?;
    file.add_variable::<f64>("soil_csol", &["soil"])?
        .put_values(&soil_tbl.csol, ..)?;
    file.add_variable::<f32>("soil_k_s", &["soil"])?
        .put_values(&soil_tbl.k_s_cm_day, ..)?;
    file.add_variable::<f32>("soil_k_solids", &["soil"])?
        .put_values(&soil_tbl.k_solids, ..)?;
    file.add_variable::<f32>("soil_L_vgm", &["soil"])?
        .put_values(&soil_tbl.l_vgm, ..)?;
    file.add_variable::<f32>("soil_lambda", &["soil"])?
        .put_values(&soil_tbl.lambda, ..)?;
    file.add_variable::<f32>("soil_n_vgm", &["soil"])?
        .put_values(&soil_tbl.n_vgm, ..)?;
    file.add_variable::<f32>("soil_OM_density", &["soil"])?
        .put_values(&soil_tbl.om_density, ..)?;
    file.add_variable::<f32>("soil_psi_s", &["soil"])?
        .put_values(&soil_tbl.psi_s_cm, ..)?;
    file.add_variable::<f32>("soil_theta_r", &["soil"])?
        .put_values(&theta_r_f32, ..)?;
    file.add_variable::<f32>("soil_theta_s", &["soil"])?
        .put_values(&theta_s_f32, ..)?;
    file.add_variable::<f32>("soil_tkdry", &["soil"])?
        .put_values(&soil_tbl.tkdry, ..)?;
    file.add_variable::<f32>("soil_tksatf", &["soil"])?
        .put_values(&soil_tbl.tksatf, ..)?;
    file.add_variable::<f32>("soil_tksatu", &["soil"])?
        .put_values(&soil_tbl.tksatu, ..)?;
    file.add_variable::<f32>("soil_vf_gravels", &["soil"])?
        .put_values(&soil_tbl.vf_gravels, ..)?;
    file.add_variable::<f32>("soil_vf_om", &["soil"])?
        .put_values(&soil_tbl.vf_om, ..)?;
    file.add_variable::<f32>("soil_vf_quartz_mineral", &["soil"])?
        .put_values(&soil_tbl.vf_quartz, ..)?;
    file.add_variable::<f32>("soil_vf_sand", &["soil"])?
        .put_values(&soil_tbl.vf_sand, ..)?;
    file.add_variable::<f32>("soil_wf_gravels", &["soil"])?
        .put_values(&soil_tbl.wf_gravels, ..)?;
    file.add_variable::<f32>("soil_wf_sand", &["soil"])?
        .put_values(&soil_tbl.wf_sand, ..)?;
    file.add_variable::<f64>("soil_vf_clay", &["soil"])?
        .put_values(&soil_tbl.vf_clay, ..)?;
    file.add_variable::<f64>("soil_wf_clay", &["soil"])?
        .put_values(&soil_tbl.wf_clay, ..)?;
    file.add_variable::<f64>("soil_wf_om", &["soil"])?
        .put_values(&soil_tbl.wf_om, ..)?;
    let _ = soil_tbl.texture;

    file.add_attribute(
        "source",
        "Generated by colm-forecast for real-time CoLM-rs hazard execution",
    )?;
    file.close()?;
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
        || lower == "def_file_mesh"
        || lower.starts_with("def_domain%")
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
    files.retain(|p| {
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        !name.contains("_hist_unitcat_") && !name.contains("_hist_basin_")
    });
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

fn effective_hydraulics(
    hydraulics: Option<&MaterializedSoilHydraulics>,
    soil_class: SoilPhysiographicClass,
) -> MaterializedSoilHydraulics {
    hydraulics.copied().unwrap_or_else(|| {
        MaterializedSoilHydraulics::from_soil_class(soil_class, None, None, None, 0.0)
    })
}

/// Derive 10-layer target soil temperature (`K`), liquid water (`kg/m^2`), and ice (`kg/m^2`)
/// across all 4 NWP soil depths (0-7, 7-28, 28-100, 100-289 cm), strictly bounded by real
/// 8-layer `srfdata.nc` hydraulics (when present) or the fallback class `[theta_r + 0.015, theta_s * 0.96]`.
fn compute_initial_soil_layers_for_hydraulics(
    profile: Option<InitialSoilProfile>,
    init_mode: &str,
    hyd: &MaterializedSoilHydraulics,
) -> ([f64; 10], [f64; 10], [f64; 10]) {
    const NEUTRAL_THETA: f64 = 0.24;
    let p = profile.unwrap_or_default();
    let assimilate_ifs = !init_mode.eq_ignore_ascii_case("cold_start");
    let fallback_t_c = p.t2m_c.filter(|v| v.is_finite()).unwrap_or(10.0);

    let mut t_k = [283.15; 10];
    let mut wliq = [0.0; 10];
    let mut wice = [0.0; 10];
    let mut top_depth = 0.0_f64;

    let th1 = p
        .theta_0_7cm
        .or(p.theta_7_28cm)
        .or(p.theta_28_100cm)
        .or(p.theta_100_289cm);
    let th2 = p
        .theta_7_28cm
        .or(p.theta_0_7cm)
        .or(p.theta_28_100cm)
        .or(p.theta_100_289cm);
    let th3 = p
        .theta_28_100cm
        .or(p.theta_7_28cm)
        .or(p.theta_100_289cm)
        .or(p.theta_0_7cm);
    let th4 = p
        .theta_100_289cm
        .or(p.theta_28_100cm)
        .or(p.theta_7_28cm)
        .or(p.theta_0_7cm);

    let tp1 = p
        .temp_0_7cm_c
        .or(p.temp_7_28cm_c)
        .or(p.temp_28_100cm_c)
        .unwrap_or(fallback_t_c);
    let tp2 = p
        .temp_7_28cm_c
        .or(p.temp_0_7cm_c)
        .or(p.temp_28_100cm_c)
        .unwrap_or(fallback_t_c);
    let tp3 = p
        .temp_28_100cm_c
        .or(p.temp_7_28cm_c)
        .or(p.temp_100_289cm_c)
        .unwrap_or(fallback_t_c);
    let tp4 = p
        .temp_100_289cm_c
        .or(p.temp_28_100cm_c)
        .or(p.temp_7_28cm_c)
        .unwrap_or(fallback_t_c);

    for l in 0..10 {
        let dz = DZ_SOIL_10[l];
        let z_mid = top_depth + 0.5 * dz;
        top_depth += dz;

        let (theta_raw, t_raw_c) = if !assimilate_ifs {
            (NEUTRAL_THETA, fallback_t_c)
        } else if z_mid <= 0.07 {
            (th1.unwrap_or(NEUTRAL_THETA), tp1)
        } else if z_mid <= 0.28 {
            (th2.unwrap_or(NEUTRAL_THETA), tp2)
        } else if z_mid <= 1.00 {
            (th3.unwrap_or(NEUTRAL_THETA), tp3)
        } else if z_mid <= 2.89 {
            (th4.unwrap_or(NEUTRAL_THETA), tp4)
        } else {
            let deep_t = 0.80 * tp4 + 0.20 * fallback_t_c;
            (th4.unwrap_or(NEUTRAL_THETA), deep_t)
        };

        let src_idx = colm_layer_src_idx(l);
        let min_theta = hyd.theta_r[src_idx] + 0.015;
        let max_theta = (hyd.theta_s[src_idx] * 0.96).max(min_theta + 0.02);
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

#[cfg(test)]
fn compute_initial_soil_layers_for_class(
    profile: Option<InitialSoilProfile>,
    init_mode: &str,
    soil_class: SoilPhysiographicClass,
) -> ([f64; 10], [f64; 10], [f64; 10]) {
    let hyd = MaterializedSoilHydraulics::from_soil_class(soil_class, None, None, None, 0.0);
    compute_initial_soil_layers_for_hydraulics(profile, init_mode, &hyd)
}

#[derive(Debug, Clone, Copy)]
struct RestartSoilState {
    t_soisno_k: [f64; 10],
    wliq_kg_m2: [f64; 10],
    wice_kg_m2: [f64; 10],
    t_grnd_k: Option<f64>,
    zwt_m: Option<f64>,
    wa_mm: Option<f64>,
    snowdp_m: Option<f64>,
    scv_mm: Option<f64>,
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
        let wa_mm = file
            .variable("wa")
            .and_then(|v| v.get_values::<f64, _>(..).ok())
            .and_then(|vals| {
                let finite: Vec<f64> = vals.into_iter().filter_map(clean_scalar).collect();
                if finite.is_empty() {
                    None
                } else {
                    Some((finite.iter().sum::<f64>() / finite.len() as f64).clamp(-5000.0, 10000.0))
                }
            });
        let snowdp_m = file
            .variable("snowdp")
            .and_then(|v| v.get_values::<f64, _>(..).ok())
            .and_then(|vals| {
                let finite: Vec<f64> = vals.into_iter().filter_map(clean_scalar).collect();
                finite
                    .first()
                    .map(|_| (finite.iter().sum::<f64>() / finite.len() as f64).clamp(0.0, 10.0))
            });
        let scv_mm = file
            .variable("scv")
            .and_then(|v| v.get_values::<f64, _>(..).ok())
            .and_then(|vals| {
                let finite: Vec<f64> = vals.into_iter().filter_map(clean_scalar).collect();
                finite
                    .first()
                    .map(|_| (finite.iter().sum::<f64>() / finite.len() as f64).clamp(0.0, 3000.0))
            });

        return Ok(RestartSoilState {
            t_soisno_k,
            wliq_kg_m2,
            wice_kg_m2,
            t_grnd_k,
            zwt_m,
            wa_mm,
            snowdp_m,
            scv_mm,
        });
    }

    bail!(
        "No readable CoLM restart NetCDF containing t_soisno/wliq_soisno/wice_soisno found under '{}'",
        restart_path.display()
    )
}

fn layer_patch_layout(file: &netcdf::File, var_name: &str) -> Result<Option<(bool, usize, usize)>> {
    let Some(v) = file.variable(var_name) else {
        return Ok(None);
    };
    let dims: Vec<(String, usize)> = v.dimensions().iter().map(|d| (d.name(), d.len())).collect();
    if dims.len() != 2 {
        return Ok(None);
    }
    let d0_is_layer = {
        let n = dims[0].0.to_ascii_lowercase();
        n.contains("soil") || n.contains("sno")
    };
    let (n_layers, n_patch) = if d0_is_layer {
        (dims[0].1, dims[1].1)
    } else {
        (dims[1].1, dims[0].1)
    };
    Ok(Some((d0_is_layer, n_layers, n_patch)))
}

fn derive_vgm_smp_and_hk(
    t_soisno_k: &[f64; 10],
    wliq_kg_m2: &[f64; 10],
    hyd: &MaterializedSoilHydraulics,
) -> ([f64; 10], [f64; 10]) {
    let mut smp = [-100.0_f64; 10];
    let mut hk = [1.0e-5_f64; 10];
    const PSI0_MM: f64 = -10.0;
    const MIN_PSI_MM: f64 = -1.0e8;

    for l in 0..10 {
        if t_soisno_k[l] < 273.16 {
            smp[l] = (1.0e3 * 0.3336e6 / 9.80616 * (t_soisno_k[l] - 273.16) / t_soisno_k[l])
                .clamp(MIN_PSI_MM, PSI0_MM);
            hk[l] = 0.0;
            continue;
        }
        let src_idx = colm_layer_src_idx(l);
        let theta_r = hyd.theta_r[src_idx];
        let theta_s = hyd.theta_s[src_idx].max(theta_r + 0.05);
        let vliq = (wliq_kg_m2[l] / (DZ_SOIL_10[l] * 1000.0)).clamp(theta_r + 1.0e-5, theta_s);
        let alpha_mm = (hyd.alpha_vgm_cm[src_idx] * 0.1).max(1.0e-5);
        let n_vgm = hyd.n_vgm[src_idx].max(1.05);
        let m_vgm = 1.0 - 1.0 / n_vgm;
        let l_vgm = hyd.l_vgm[src_idx];
        let sc_vgm = (1.0 + (-alpha_mm * PSI0_MM).powf(n_vgm)).powf(-m_vgm);
        let fc_vgm = (1.0 - (1.0 - sc_vgm.powf(1.0 / m_vgm)).powf(m_vgm)).max(1.0e-6);
        let k_sat_mm_s = (hyd.k_s_cm_day[src_idx] * 10.0 / 86400.0).max(1.0e-9);

        if vliq >= theta_s - 1.0e-6 {
            smp[l] = PSI0_MM;
            hk[l] = k_sat_mm_s;
        } else {
            let esat = ((vliq - theta_r) / (theta_s - theta_r)).clamp(1.0e-5, 1.0);
            let psi = (-((esat * sc_vgm).powf(-1.0 / m_vgm) - 1.0).powf(1.0 / n_vgm) / alpha_mm)
                .clamp(MIN_PSI_MM, PSI0_MM);
            let e_psi = (1.0 + (-alpha_mm * psi).powf(n_vgm)).powf(-m_vgm) / sc_vgm;
            let k_unsat = k_sat_mm_s
                * e_psi.clamp(1.0e-8, 1.0).powf(l_vgm)
                * ((1.0 - (1.0 - (e_psi * sc_vgm).clamp(0.0, 1.0).powf(1.0 / m_vgm)).powf(m_vgm))
                    / fc_vgm)
                    .powi(2);
            smp[l] = psi;
            hk[l] = k_unsat.clamp(0.0, k_sat_mm_s);
        }
    }
    (smp, hk)
}

/// Derive CoLM equilibrium aquifer storage `wa` [mm] consistent with `zwt_m` and the bottom layer's
/// van Genuchten parameters. In CoLM VSF mode, `wa` is signed relative to column saturation
/// (`0.0` when `zwt <= 3.8019 m`, negative deficit below `3.8019 m`), while non-VSF Campbell mode
/// carries a `+5000.0 mm` datum offset.
fn derive_equilibrium_aquifer_wa_mm(
    zwt_m: f64,
    hyd: &MaterializedSoilHydraulics,
    vsf_mode: bool,
) -> f64 {
    const Z_COL_MM: f64 = 3801.9;
    const PSI0_MM: f64 = -10.0;
    let zwt_mm = (zwt_m * 1000.0).clamp(0.0, 25_000.0);
    let eq_deficit_mm = if zwt_mm > Z_COL_MM {
        let src = 7_usize;
        let theta_r = hyd.theta_r[src];
        let theta_s = hyd.theta_s[src].max(theta_r + 0.05);
        let alpha_mm = (hyd.alpha_vgm_cm[src] * 0.1).max(1.0e-5);
        let n_vgm = hyd.n_vgm[src].max(1.05);
        let m_vgm = 1.0 - 1.0 / n_vgm;
        let sc_vgm = (1.0 + (-alpha_mm * PSI0_MM).powf(n_vgm))
            .powf(-m_vgm)
            .max(1.0e-6);
        let psi = PSI0_MM - 0.5 * (zwt_mm - Z_COL_MM);
        let e_sat = ((1.0 + (-alpha_mm * psi).powf(n_vgm)).powf(-m_vgm) / sc_vgm).clamp(0.0, 1.0);
        let vliq = theta_r + (theta_s - theta_r) * e_sat;
        -((zwt_mm - Z_COL_MM) * (theta_s - vliq).max(0.0)).clamp(0.0, 5000.0)
    } else {
        0.0
    };
    if vsf_mode {
        eq_deficit_mm
    } else {
        eq_deficit_mm + 5000.0
    }
}

fn compute_snow_5layer_profile(snow_depth_m: f64, scv_mm: f64) -> (isize, [f64; 5], [f64; 5], f64) {
    let mut dz = [0.0_f64; 5];
    let mut z = [0.0_f64; 5];
    if snow_depth_m < 0.01 || scv_mm < 0.1 {
        return (0, dz, z, 0.0);
    }
    let idx = |layer: isize| -> usize { (4 + layer).clamp(0, 4) as usize };
    let layer_count = if snow_depth_m <= 0.03 {
        dz[idx(0)] = snow_depth_m;
        -1
    } else if snow_depth_m <= 0.04 {
        dz[idx(-1)] = snow_depth_m * 0.5;
        dz[idx(0)] = dz[idx(-1)];
        -2
    } else if snow_depth_m <= 0.07 {
        dz[idx(-1)] = 0.02;
        dz[idx(0)] = snow_depth_m - 0.02;
        -2
    } else if snow_depth_m <= 0.12 {
        dz[idx(-2)] = 0.02;
        dz[idx(-1)] = (snow_depth_m - 0.02) * 0.5;
        dz[idx(0)] = dz[idx(-1)];
        -3
    } else if snow_depth_m <= 0.18 {
        dz[idx(-2)] = 0.02;
        dz[idx(-1)] = 0.05;
        dz[idx(0)] = snow_depth_m - 0.07;
        -3
    } else if snow_depth_m <= 0.29 {
        dz[idx(-3)] = 0.02;
        dz[idx(-2)] = 0.05;
        dz[idx(-1)] = (snow_depth_m - 0.07) * 0.5;
        dz[idx(0)] = dz[idx(-1)];
        -4
    } else if snow_depth_m <= 0.41 {
        dz[idx(-3)] = 0.02;
        dz[idx(-2)] = 0.05;
        dz[idx(-1)] = 0.11;
        dz[idx(0)] = snow_depth_m - 0.18;
        -4
    } else if snow_depth_m <= 0.64 {
        dz[idx(-4)] = 0.02;
        dz[idx(-3)] = 0.05;
        dz[idx(-2)] = 0.11;
        dz[idx(-1)] = (snow_depth_m - 0.18) * 0.5;
        dz[idx(0)] = dz[idx(-1)];
        -5
    } else {
        dz[idx(-4)] = 0.02;
        dz[idx(-3)] = 0.05;
        dz[idx(-2)] = 0.11;
        dz[idx(-1)] = 0.23;
        dz[idx(0)] = snow_depth_m - 0.41;
        -5
    };

    let mut zi = 0.0_f64;
    for layer in (layer_count + 1..=0).rev() {
        let s = idx(layer);
        z[s] = zi - dz[s] * 0.5;
        zi -= dz[s];
    }
    let bulk_rho = (scv_mm / snow_depth_m).clamp(80.0, 500.0);
    let melt_factor = (bulk_rho / 100.0).max(0.5);
    let fsno = (snow_depth_m / (2.5 * 0.01 * melt_factor))
        .tanh()
        .clamp(0.0, 1.0);
    (layer_count, dz, z, fsno)
}

fn is_forecast_runs_archive_dir(p: &Path) -> bool {
    p.is_dir() && (p.join(".store").is_dir() || p.join("jobs").is_dir())
}

fn resolve_external_colm_restart_file(
    warm_cell: Option<&CellWarmStateSnapshot>,
    external_restart: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(nc) = warm_cell
        .and_then(|c| c.t0_restart_nc.as_deref())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(nc);
    }
    let rst_path = external_restart.filter(|p| !p.as_os_str().is_empty())?;
    let ext_lower = rst_path.to_string_lossy().to_ascii_lowercase();
    if ext_lower.ends_with(".json") || is_forecast_runs_archive_dir(rst_path) {
        return None;
    }
    if rst_path.is_file() {
        return ext_lower.ends_with(".nc").then(|| rst_path.to_path_buf());
    }
    if rst_path.is_dir() {
        let point_nc = rst_path.join("colm_t0_restart").join("point_t0_restart.nc");
        if point_nc.is_file() {
            return Some(point_nc);
        }
        let direct_nc = rst_path.join("colm_t0_restart").join("t0_restart.nc");
        if direct_nc.is_file() {
            return Some(direct_nc);
        }
        let mut candidates = Vec::new();
        if collect_nc_files_recursive(rst_path, &mut candidates).is_ok() {
            candidates.sort();
            for cand in candidates {
                let fname = cand
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if fname.contains("_const_")
                    || fname.contains("_urb_const_")
                    || fname.contains("_basin_")
                    || fname.contains("_gridriver_")
                {
                    continue;
                }
                if let Ok(f) = netcdf::open(&cand) {
                    if f.variable("t_soisno").is_some()
                        && f.variable("wliq_soisno").is_some()
                        && f.variable("wa").is_some()
                        && f.variable("tleaf").is_some()
                    {
                        return Some(cand);
                    }
                }
            }
        }
    }
    None
}

/// Losslessly transfer all dimension- and type-compatible CoLM time-restart variables from an
/// archived genuine `colm-rs` `T0` restart NetCDF into `mkinidata-rs`'s target restart NetCDF.
/// Returns `Ok(true)` when `src_nc` is a full native CoLM restart file whose `patch` dimension
/// matches `dst_nc` and core prognostic arrays were copied.
fn try_copy_compatible_colm_restart_vars(src_nc: &Path, dst_nc: &Path) -> Result<bool> {
    if src_nc == dst_nc || !src_nc.is_file() {
        return Ok(false);
    }
    let src = netcdf::open(src_nc)
        .with_context(|| format!("cannot open source restart NetCDF {}", src_nc.display()))?;
    for req in [
        "t_soisno",
        "wliq_soisno",
        "wice_soisno",
        "zwt",
        "wa",
        "smp",
        "hk",
        "tleaf",
    ] {
        if src.variable(req).is_none() {
            return Ok(false);
        }
    }
    let src_patch = src.dimension("patch").map(|d| d.len()).unwrap_or(0);
    if src_patch == 0 {
        return Ok(false);
    }

    let mut dst = netcdf::append(dst_nc)
        .with_context(|| format!("cannot open target restart NetCDF {}", dst_nc.display()))?;
    let dst_patch = dst.dimension("patch").map(|d| d.len()).unwrap_or(0);
    if dst_patch != src_patch {
        return Ok(false);
    }

    #[derive(Clone, Copy)]
    enum CopyKind {
        F64,
        F32,
        I32,
    }
    let mut plan: Vec<(String, CopyKind)> = Vec::new();
    for dst_var in dst.variables() {
        let name = dst_var.name();
        let Some(src_var) = src.variable(&name) else {
            continue;
        };
        if dst_var.dimensions().len() != src_var.dimensions().len()
            || !dst_var
                .dimensions()
                .iter()
                .zip(src_var.dimensions().iter())
                .all(|(a, b)| a.len() == b.len())
        {
            continue;
        }
        let kind = match (dst_var.vartype(), src_var.vartype()) {
            (
                netcdf::types::NcVariableType::Float(netcdf::types::FloatType::F64),
                netcdf::types::NcVariableType::Float(netcdf::types::FloatType::F64),
            ) => CopyKind::F64,
            (
                netcdf::types::NcVariableType::Float(netcdf::types::FloatType::F32),
                netcdf::types::NcVariableType::Float(netcdf::types::FloatType::F32),
            ) => CopyKind::F32,
            (
                netcdf::types::NcVariableType::Int(netcdf::types::IntType::I32),
                netcdf::types::NcVariableType::Int(netcdf::types::IntType::I32),
            ) => CopyKind::I32,
            _ => continue,
        };
        plan.push((name, kind));
    }

    let mut copied_core = 0usize;
    for (name, kind) in plan {
        match kind {
            CopyKind::F64 => {
                let vals = src
                    .variable(&name)
                    .expect("checked in src")
                    .get_values::<f64, _>(..)?;
                dst.variable_mut(&name)
                    .expect("checked in dst")
                    .put_values(&vals, ..)?;
            }
            CopyKind::F32 => {
                let vals = src
                    .variable(&name)
                    .expect("checked in src")
                    .get_values::<f32, _>(..)?;
                dst.variable_mut(&name)
                    .expect("checked in dst")
                    .put_values(&vals, ..)?;
            }
            CopyKind::I32 => {
                let vals = src
                    .variable(&name)
                    .expect("checked in src")
                    .get_values::<i32, _>(..)?;
                dst.variable_mut(&name)
                    .expect("checked in dst")
                    .put_values(&vals, ..)?;
            }
        }
        if matches!(
            name.as_str(),
            "t_soisno" | "wliq_soisno" | "wice_soisno" | "zwt" | "wa"
        ) {
            copied_core += 1;
        }
    }
    dst.close()?;
    Ok(copied_core >= 5)
}

#[derive(Clone, Copy)]
struct HydratedPatchTarget {
    t_soisno_k: [f64; 10],
    wliq_kg_m2: [f64; 10],
    wice_kg_m2: [f64; 10],
    target_smp: [f64; 10],
    target_hk: [f64; 10],
    dz_sno_5: [f64; 5],
    z_sno_5: [f64; 5],
    target_tg: f64,
    target_zwt: f64,
    explicit_wa_opt: Option<f64>,
    target_sdp: f64,
    target_scv: f64,
    target_fsno: f64,
    tleaf_k: f64,
    ldew_total: f64,
    ldew_rain: f64,
    ldew_snow: f64,
}

fn warm_cell_to_restart_soil(
    cell: &CellWarmStateSnapshot,
    hyd: &MaterializedSoilHydraulics,
) -> RestartSoilState {
    let mut t_soisno_k = [283.15_f64; 10];
    let mut wliq_kg_m2 = [0.0_f64; 10];
    let mut wice_kg_m2 = [0.0_f64; 10];
    for l in 0..10_usize {
        let src_idx = colm_layer_src_idx(l);
        let min_th = hyd.theta_r[src_idx] + 0.01;
        let max_th = (hyd.theta_s[src_idx] * 0.98).max(min_th + 0.02);
        let theta = cell.soil_liq_m3m3[l].clamp(min_th, max_th);
        let tk = (cell.soil_temp_c[l] + 273.15).clamp(210.0, 330.0);
        let liq_frac = if tk >= 273.15 {
            1.0
        } else if tk <= 269.15 {
            0.25
        } else {
            0.25 + 0.75 * ((tk - 269.15) / 4.0)
        };
        t_soisno_k[l] = tk;
        wliq_kg_m2[l] = liq_frac * theta * DZ_SOIL_10[l] * 1000.0;
        wice_kg_m2[l] = (1.0 - liq_frac) * theta * DZ_SOIL_10[l] * 917.0;
    }
    RestartSoilState {
        t_soisno_k,
        wliq_kg_m2,
        wice_kg_m2,
        t_grnd_k: Some(cell.t_grnd_k.clamp(210.0, 335.0)),
        zwt_m: Some(cell.zwt_m.clamp(0.4, 25.0)),
        wa_mm: Some(cell.wa_mm.clamp(-5000.0, 7500.0)),
        snowdp_m: Some(cell.snowdp_m.max(0.0)),
        scv_mm: Some(cell.scv_mm.max(0.0)),
    }
}

fn derive_hydrated_patch_target(
    hydrated: Option<RestartSoilState>,
    profile: Option<InitialSoilProfile>,
    init_mode: &str,
    hyd: &MaterializedSoilHydraulics,
    sloperatio: f64,
    lai_0: f64,
) -> HydratedPatchTarget {
    let p_prof = profile.unwrap_or_default();
    let (
        target_t_k,
        target_wliq,
        target_wice,
        target_tg,
        target_zwt,
        explicit_wa_opt,
        target_sdp,
        target_scv,
    ) = match hydrated {
        Some(h) => {
            let zwt = h.zwt_m.unwrap_or(2.2);
            (
                h.t_soisno_k,
                h.wliq_kg_m2,
                h.wice_kg_m2,
                h.t_grnd_k.unwrap_or(h.t_soisno_k[0]),
                zwt,
                h.wa_mm,
                h.snowdp_m.unwrap_or(0.0),
                h.scv_mm.unwrap_or(0.0),
            )
        }
        None => {
            let (t_k, wliq, wice) =
                compute_initial_soil_layers_for_hydraulics(profile, init_mode, hyd);
            let mut sat_sum = 0.0_f64;
            for l in 0..6_usize {
                let src_idx = colm_layer_src_idx(l);
                let theta = wliq[l] / (DZ_SOIL_10[l] * 1000.0);
                sat_sum += (theta / hyd.theta_s[src_idx].max(0.1)).clamp(0.1, 1.0);
            }
            let root_sat = sat_sum / 6.0;
            let slope_bonus = if sloperatio < 0.015 { -0.5 } else { 0.0 };
            let zwt = (5.2 - 3.6 * root_sat + slope_bonus).clamp(0.65, 7.8);
            let sdp = p_prof.snow_depth_m.unwrap_or(0.0).clamp(0.0, 4.0);
            let scv = sdp * 210.0;
            (t_k, wliq, wice, t_k[0], zwt, None, sdp, scv)
        }
    };

    let (target_smp, target_hk) = derive_vgm_smp_and_hk(&target_t_k, &target_wliq, hyd);
    let (_snow_n_layers, dz_sno_5, z_sno_5, target_fsno) =
        compute_snow_5layer_profile(target_sdp, target_scv);

    let tleaf_k = p_prof
        .t2m_c
        .map(|t| (t + 273.15).clamp(215.0, 330.0))
        .unwrap_or(target_tg);
    let canopy_cap = (0.12 * lai_0.max(0.0)).clamp(0.0, 0.8);
    let p0 = p_prof.precip_0_mm_h.unwrap_or(0.0).max(0.0);
    let rh0 = p_prof.rh_0_pct.unwrap_or(65.0).clamp(0.0, 100.0);
    let ldew_total = if p0 > 0.1 {
        (canopy_cap * (0.4 + 0.6 * (p0 / 3.0).min(1.0))).clamp(0.0, canopy_cap)
    } else if rh0 >= 88.0 {
        0.15 * canopy_cap
    } else {
        0.0
    };
    let (ldew_rain, ldew_snow) = if tleaf_k < 273.15 {
        (0.0, ldew_total)
    } else {
        (ldew_total, 0.0)
    };

    HydratedPatchTarget {
        t_soisno_k: target_t_k,
        wliq_kg_m2: target_wliq,
        wice_kg_m2: target_wice,
        target_smp,
        target_hk,
        dz_sno_5,
        z_sno_5,
        target_tg,
        target_zwt,
        explicit_wa_opt,
        target_sdp,
        target_scv,
        target_fsno,
        tleaf_k,
        ldew_total,
        ldew_rain,
        ldew_snow,
    }
}

fn write_hydrated_targets_to_restart_nc(
    path: &Path,
    patch_targets: &[Option<(HydratedPatchTarget, MaterializedSoilHydraulics)>],
) -> Result<()> {
    let mut file = netcdf::append(path)
        .with_context(|| format!("cannot open restart NetCDF {}", path.display()))?;
    let has_core_vars = file.variable("t_soisno").is_some()
        && file.variable("wliq_soisno").is_some()
        && file.variable("wice_soisno").is_some();
    if !has_core_vars {
        file.close()
            .with_context(|| format!("cannot close restart NetCDF {}", path.display()))?;
        return Ok(());
    }

    let Some((soilsnow_is_dim0, n_soisno, n_patch)) = soisno_layout(&file, "wliq_soisno")? else {
        file.close()
            .with_context(|| format!("cannot close restart NetCDF {}", path.display()))?;
        return Ok(());
    };
    if patch_targets.len() != n_patch {
        file.close()
            .with_context(|| format!("cannot close restart NetCDF {}", path.display()))?;
        return Ok(());
    }
    let snow_slots = n_soisno.saturating_sub(10);

    for (var_name, snow_mode) in [
        ("t_soisno", 0_u8),
        ("wliq_soisno", 1_u8),
        ("wice_soisno", 2_u8),
    ] {
        let mut vals = file
            .variable(var_name)
            .with_context(|| format!("missing {var_name}"))?
            .get_values::<f64, _>(..)?;
        if vals.len() != n_soisno * n_patch {
            continue;
        }
        for (p, target_opt) in patch_targets.iter().enumerate() {
            let Some((tgt, _)) = target_opt else {
                continue;
            };
            let layer_vals = match snow_mode {
                0 => &tgt.t_soisno_k,
                1 => &tgt.wliq_kg_m2,
                _ => &tgt.wice_kg_m2,
            };
            if snow_slots == 5 {
                for (s, &dz_s) in tgt.dz_sno_5.iter().enumerate() {
                    let idx = if soilsnow_is_dim0 {
                        s * n_patch + p
                    } else {
                        p * n_soisno + s
                    };
                    vals[idx] = match snow_mode {
                        0 => tgt.tleaf_k.min(273.15),
                        1 => 0.0,
                        _ => {
                            if dz_s > 0.0 && tgt.target_sdp > 0.0 {
                                tgt.target_scv * (dz_s / tgt.target_sdp)
                            } else {
                                0.0
                            }
                        }
                    };
                }
            }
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

    // Hydrate 10-layer soil matric potential (smp) and hydraulic conductivity (hk)
    for (var_name, is_smp) in [("smp", true), ("hk", false)] {
        if let Some((dim0_layer, n_layers, n_p)) = layer_patch_layout(&file, var_name)? {
            if n_layers == 10 && n_p == n_patch {
                if let Ok(mut vals) = file
                    .variable(var_name)
                    .expect("var checked")
                    .get_values::<f64, _>(..)
                {
                    if vals.len() == n_layers * n_p {
                        for (p, target_opt) in patch_targets.iter().enumerate() {
                            let Some((tgt, _)) = target_opt else {
                                continue;
                            };
                            let arr10 = if is_smp {
                                &tgt.target_smp
                            } else {
                                &tgt.target_hk
                            };
                            for (l, &v) in arr10.iter().enumerate() {
                                let idx = if dim0_layer {
                                    l * n_p + p
                                } else {
                                    p * n_layers + l
                                };
                                vals[idx] = v;
                            }
                        }
                        if let Some(mut var_mut) = file.variable_mut(var_name) {
                            let _ = var_mut.put_values(&vals, ..);
                        }
                    }
                }
            }
        }
    }

    // Hydrate 5-layer snow geometry (z_sno, dz_sno)
    for (var_name, is_z) in [("z_sno", true), ("dz_sno", false)] {
        if let Some((dim0_layer, n_layers, n_p)) = layer_patch_layout(&file, var_name)? {
            if n_layers == 5 && n_p == n_patch {
                if let Ok(mut vals) = file
                    .variable(var_name)
                    .expect("var checked")
                    .get_values::<f64, _>(..)
                {
                    if vals.len() == n_layers * n_p {
                        for (p, target_opt) in patch_targets.iter().enumerate() {
                            let Some((tgt, _)) = target_opt else {
                                continue;
                            };
                            let arr5 = if is_z { &tgt.z_sno_5 } else { &tgt.dz_sno_5 };
                            for (s, &v) in arr5.iter().enumerate() {
                                let idx = if dim0_layer {
                                    s * n_p + p
                                } else {
                                    p * n_layers + s
                                };
                                vals[idx] = v;
                            }
                        }
                        if let Some(mut var_mut) = file.variable_mut(var_name) {
                            let _ = var_mut.put_values(&vals, ..);
                        }
                    }
                }
            }
        }
    }

    // Hydrate aquifer storage (`wa`) respecting VSF signed deficit (`<= 0`) vs Campbell `+5000`
    if let Some(wa_var) = file.variable("wa") {
        if wa_var.len() == n_patch {
            let mut updated = wa_var.get_values::<f64, _>(..).unwrap_or_default();
            if updated.len() == n_patch {
                let vsf_mode = updated.first().copied().unwrap_or(0.0) <= 2000.0;
                for (p, target_opt) in patch_targets.iter().enumerate() {
                    let Some((tgt, hyd)) = target_opt else {
                        continue;
                    };
                    updated[p] = match tgt.explicit_wa_opt {
                        Some(raw_wa) => {
                            let deficit = (if raw_wa > 2000.0 {
                                raw_wa - 5000.0
                            } else {
                                raw_wa
                            })
                            .clamp(-5000.0, 0.0);
                            if vsf_mode {
                                deficit
                            } else {
                                deficit + 5000.0
                            }
                        }
                        None => derive_equilibrium_aquifer_wa_mm(tgt.target_zwt, hyd, vsf_mode),
                    };
                }
                if let Some(mut var_mut) = file.variable_mut("wa") {
                    let _ = var_mut.put_values(&updated, ..);
                }
            }
        }
    }

    // Hydrate scalar patch-level ground, water table, snow, and canopy state
    for (var_name, pick) in [
        (
            "t_grnd",
            (|t: &HydratedPatchTarget| t.target_tg) as fn(&HydratedPatchTarget) -> f64,
        ),
        ("zwt", |t| t.target_zwt),
        ("snowdp", |t| t.target_sdp),
        ("scv", |t| t.target_scv),
        ("fsno", |t| t.target_fsno),
        ("tleaf", |t| t.tleaf_k),
        ("ldew", |t| t.ldew_total),
        ("ldew_rain", |t| t.ldew_rain),
        ("ldew_snow", |t| t.ldew_snow),
    ] {
        if let Some(var) = file.variable(var_name) {
            if var.len() == n_patch {
                if let Ok(mut updated) = var.get_values::<f64, _>(..) {
                    if updated.len() == n_patch {
                        for (p, target_opt) in patch_targets.iter().enumerate() {
                            if let Some((tgt, _)) = target_opt {
                                updated[p] = pick(tgt);
                            }
                        }
                        if let Some(mut var_mut) = file.variable_mut(var_name) {
                            var_mut.put_values(&updated, ..)?;
                        }
                    }
                }
            }
        }
    }

    file.close()
        .with_context(|| format!("cannot close restart NetCDF {}", path.display()))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn patch_restart_soil_state(
    out_dir: &Path,
    safe_case_name: &str,
    resolved_landtype: i32,
    profile: Option<InitialSoilProfile>,
    init_mode: &str,
    external_restart: Option<&Path>,
    surface: Option<&RegionalCellSurfaceSpec>,
    warm_cell: Option<&CellWarmStateSnapshot>,
    lai_0: f64,
) -> Result<()> {
    // True CoLM `cold_start`: preserve `mkinidata-rs` native cold initial state untouched.
    if init_mode.eq_ignore_ascii_case("cold_start") {
        return Ok(());
    }
    if matches!(resolved_landtype, 15 | 17) {
        return Ok(());
    }

    let files = find_restart_files(out_dir, safe_case_name)?;
    if init_mode.eq_ignore_ascii_case("warm_restart") {
        if let Some(src_nc) = resolve_external_colm_restart_file(warm_cell, external_restart) {
            let mut lossless_ok = false;
            for dst_nc in &files {
                let dst_has_core = netcdf::open(dst_nc)
                    .map(|f| {
                        f.variable("t_soisno").is_some()
                            && f.variable("wliq_soisno").is_some()
                            && f.variable("wice_soisno").is_some()
                    })
                    .unwrap_or(false);
                if dst_has_core && try_copy_compatible_colm_restart_vars(&src_nc, dst_nc)? {
                    lossless_ok = true;
                }
            }
            if lossless_ok {
                return Ok(());
            }
        }
    }

    let soil_class = surface.map(|s| s.soil_class).unwrap_or_default();
    let sloperatio = surface
        .and_then(|s| s.soil_hydraulics.and_then(|h| h.sloperatio))
        .unwrap_or_else(|| surface.map(|s| s.sloperatio).unwrap_or(0.005));
    let hyd = effective_hydraulics(surface.and_then(|s| s.soil_hydraulics.as_ref()), soil_class);

    let hydrated = if init_mode.eq_ignore_ascii_case("warm_restart") {
        if let Some(cell) = warm_cell {
            Some(warm_cell_to_restart_soil(cell, &hyd))
        } else if let Some(rst_path) = external_restart.filter(|p| !p.as_os_str().is_empty()) {
            let ext_lower = rst_path.to_string_lossy().to_ascii_lowercase();
            if ext_lower.ends_with(".json") || is_forecast_runs_archive_dir(rst_path) {
                None
            } else {
                Some(load_external_restart_soil(rst_path)?)
            }
        } else {
            None
        }
    } else {
        None
    };

    let target =
        derive_hydrated_patch_target(hydrated, profile, init_mode, &hyd, sloperatio, lai_0);
    for path in files {
        let n_patch = {
            let f = netcdf::open(&path)
                .with_context(|| format!("cannot inspect restart NetCDF {}", path.display()))?;
            soisno_layout(&f, "wliq_soisno")?
                .map(|(_, _, np)| np)
                .unwrap_or(0)
        };
        if n_patch == 0 {
            continue;
        }
        let targets = vec![Some((target, hyd)); n_patch];
        write_hydrated_targets_to_restart_nc(&path, &targets)?;
    }
    Ok(())
}

fn find_matching_const_restart_for_time_nc(
    const_dir: &Path,
    time_nc: &Path,
    expected_n_patch: usize,
) -> Option<PathBuf> {
    let fname = time_nc.file_name().and_then(|s| s.to_str())?;
    if let Some((prefix, tail)) = fname.split_once("_restart_") {
        if let Some((_, lc_suffix)) = tail.split_once("_lc") {
            let exact = const_dir.join(format!("{prefix}_restart_const_lc{lc_suffix}"));
            if exact.is_file() {
                return Some(exact);
            }
        }
    }
    let entries = std::fs::read_dir(const_dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if p.is_file()
            && name.ends_with(".nc")
            && name.contains("_restart_const_")
            && !name.contains("_urb_const_")
            && netcdf::open(&p)
                .ok()
                .and_then(|f| f.dimension("patch").map(|d| d.len()))
                == Some(expected_n_patch)
        {
            return Some(p);
        }
    }
    None
}

struct Spatial2dInitResult {
    matched_warm_cells: usize,
    assimilated_4layer_soil: bool,
    assimilated_snowpack: bool,
    hydrated_hydraulic_equilibrium: bool,
    source_kind: String,
    warm_snapshot_path: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn patch_spatial_2d_restart_files(
    out_dir: &Path,
    safe_case_name: &str,
    grid: &crate::region::RegionalHourlyGrid,
    cell_surfaces: &[Option<RegionalCellSurfaceSpec>],
    init_mode: &str,
    external_restart: Option<&Path>,
    warm_bundle: Option<&(ForecastWarmStateBundle, PathBuf)>,
    nwp_step_idx: usize,
    month: u32,
) -> Result<Spatial2dInitResult> {
    if init_mode.eq_ignore_ascii_case("cold_start") {
        return Ok(Spatial2dInitResult {
            matched_warm_cells: 0,
            assimilated_4layer_soil: false,
            assimilated_snowpack: false,
            hydrated_hydraulic_equilibrium: false,
            source_kind: "cold_start_neutral".to_string(),
            warm_snapshot_path: None,
        });
    }

    let ext_state = if init_mode.eq_ignore_ascii_case("warm_restart") && warm_bundle.is_none() {
        if let Some(rst_path) = external_restart.filter(|p| !p.as_os_str().is_empty()) {
            let ext_lower = rst_path.to_string_lossy().to_ascii_lowercase();
            if ext_lower.ends_with(".json") || is_forecast_runs_archive_dir(rst_path) {
                None
            } else {
                Some((
                    load_external_restart_soil(rst_path)?,
                    rst_path.display().to_string(),
                ))
            }
        } else {
            None
        }
    } else {
        None
    };

    let active_cells = grid.spec.active_cells();
    let nx = grid.nx();
    let mut cell_profiles: Vec<Option<InitialSoilProfile>> = vec![None; grid.cell_data.len()];
    let mut assimilated_4layer_soil = false;
    let mut assimilated_snowpack = false;
    for &(iy, ix, _, _) in &active_cells {
        let cell_idx = iy * nx + ix;
        if let Some(h) = grid.cell_data[cell_idx].as_ref() {
            let prof = initial_soil_profile_at(h, nwp_step_idx);
            if prof.theta_100_289cm.is_some() || prof.theta_0_7cm.is_some() {
                assimilated_4layer_soil = true;
            }
            if prof.snow_depth_m.unwrap_or(0.0) >= 0.01 {
                assimilated_snowpack = true;
            }
            cell_profiles[cell_idx] = Some(prof);
        }
    }
    if ext_state
        .as_ref()
        .is_some_and(|(s, _)| s.snowdp_m.unwrap_or(0.0) >= 0.01)
    {
        assimilated_snowpack = true;
    }

    let files = find_restart_files(out_dir, safe_case_name)?;
    let const_dir = out_dir.join(safe_case_name).join("restart").join("const");
    let lon_dist = |a: f64, b: f64| -> f64 {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    let mut matched_cell_indices = std::collections::BTreeSet::new();

    for path in files {
        let n_patch = {
            let f = netcdf::open(&path)
                .with_context(|| format!("cannot inspect 2D restart {}", path.display()))?;
            soisno_layout(&f, "wliq_soisno")?
                .map(|(_, _, np)| np)
                .unwrap_or(0)
        };
        if n_patch == 0 {
            continue;
        }
        let const_nc = find_matching_const_restart_for_time_nc(&const_dir, &path, n_patch);
        let (patch_lats, patch_lons, patch_types) = if let Some(ref cp) = const_nc {
            let cf = netcdf::open(cp)?;
            let lats = cf
                .variable("patchlatr")
                .and_then(|v| v.get_values::<f64, _>(..).ok())
                .unwrap_or_default()
                .into_iter()
                .map(f64::to_degrees)
                .collect::<Vec<_>>();
            let lons = cf
                .variable("patchlonr")
                .and_then(|v| v.get_values::<f64, _>(..).ok())
                .unwrap_or_default()
                .into_iter()
                .map(f64::to_degrees)
                .collect::<Vec<_>>();
            let ptypes = cf
                .variable("patchtype")
                .and_then(|v| v.get_values::<i32, _>(..).ok())
                .unwrap_or_default();
            (lats, lons, ptypes)
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };

        let mut targets: Vec<Option<(HydratedPatchTarget, MaterializedSoilHydraulics)>> =
            Vec::with_capacity(n_patch);
        for p in 0..n_patch {
            let ptype = patch_types.get(p).copied().unwrap_or(0);
            if ptype >= 2 {
                targets.push(None);
                continue;
            }
            let (plat, plon) = match (patch_lats.get(p), patch_lons.get(p)) {
                (Some(&la), Some(&lo)) if la.is_finite() && lo.is_finite() => (la, lo),
                _ => {
                    let first = active_cells[0];
                    (first.2, first.3)
                }
            };
            let nearest_active = active_cells
                .iter()
                .min_by(|a, b| {
                    let da = (a.2 - plat).hypot(lon_dist(a.3, plon));
                    let db = (b.2 - plat).hypot(lon_dist(b.3, plon));
                    da.total_cmp(&db)
                })
                .copied()
                .unwrap_or(active_cells[0]);
            let cell_idx = nearest_active.0 * nx + nearest_active.1;
            let spec = cell_surfaces[cell_idx].unwrap_or_default();
            let hyd = effective_hydraulics(spec.soil_hydraulics.as_ref(), spec.soil_class);
            let prof = cell_profiles[cell_idx];
            let (lai_12, _) = seasonal_lai_sai(spec.landtype, plat);
            let lai_0 = f64::from(lai_12[(month as usize).saturating_sub(1).min(11)]);

            let warm_cell = if init_mode.eq_ignore_ascii_case("warm_restart") {
                warm_bundle
                    .and_then(|(b, _)| find_nearest_warm_cell(b, plat, plon))
                    .or_else(|| {
                        warm_bundle.and_then(|(b, _)| {
                            find_nearest_warm_cell(b, nearest_active.2, nearest_active.3)
                        })
                    })
            } else {
                None
            };
            if let Some(ref wc) = warm_cell {
                matched_cell_indices.insert(cell_idx);
                if wc.snowdp_m >= 0.01 {
                    assimilated_snowpack = true;
                }
            }

            let hydrated = if let Some(ref wc) = warm_cell {
                Some(warm_cell_to_restart_soil(wc, &hyd))
            } else if let Some((ref es, _)) = ext_state {
                Some(*es)
            } else {
                None
            };
            let tgt = derive_hydrated_patch_target(
                hydrated,
                prof,
                init_mode,
                &hyd,
                spec.sloperatio,
                lai_0,
            );
            targets.push(Some((tgt, hyd)));
        }

        write_hydrated_targets_to_restart_nc(&path, &targets)?;
    }

    let matched_warm_cells = matched_cell_indices.len();
    let (source_kind, warm_snapshot_path) = if matched_warm_cells > 0 {
        (
            "warm_bundle_json".to_string(),
            warm_bundle.map(|(_, p)| p.display().to_string()),
        )
    } else if let Some((_, ref ext_p)) = ext_state {
        ("external_colm_restart_nc".to_string(), Some(ext_p.clone()))
    } else {
        ("spatial_2d_nwp_assimilated".to_string(), None)
    };

    Ok(Spatial2dInitResult {
        matched_warm_cells,
        assimilated_4layer_soil: assimilated_4layer_soil
            || matched_warm_cells > 0
            || ext_state.is_some(),
        assimilated_snowpack,
        hydrated_hydraulic_equilibrium: true,
        source_kind,
        warm_snapshot_path,
    })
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
    zwt_m: Vec<Option<f64>>,
    wa_mm: Vec<Option<f64>>,
    wdsrf_mm: Vec<Option<f64>>,
    frcsat: Vec<Option<f64>>,
    rsur_ie_mm_s: Vec<Option<f64>>,
    rsur_se_mm_s: Vec<Option<f64>>,
    xy_snow_mm_s: Vec<Option<f64>>,
    fevpg_mm_s: Vec<Option<f64>>,
    fsno: Vec<Option<f64>>,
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

impl HistSeriesAccumulator {
    fn new() -> Self {
        Self {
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
            zwt_m: Vec::new(),
            wa_mm: Vec::new(),
            wdsrf_mm: Vec::new(),
            frcsat: Vec::new(),
            rsur_ie_mm_s: Vec::new(),
            rsur_se_mm_s: Vec::new(),
            xy_snow_mm_s: Vec::new(),
            fevpg_mm_s: Vec::new(),
            fsno: Vec::new(),
        }
    }
}

fn h2osoi_surf_and_root_from_layers(
    layers: &[[Option<f64>; 10]],
) -> (Vec<Option<f64>>, Vec<Option<f64>>) {
    let mut surf = Vec::with_capacity(layers.len());
    let mut root = Vec::with_capacity(layers.len());
    for row in layers {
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
    (surf, root)
}

fn read_h2osoi_profiles(file: &netcdf::File, n_time: usize) -> H2osoiProfiles {
    let Some(layers) = read_10layer_var(file, "f_h2osoi", n_time) else {
        return (
            vec![None; n_time],
            vec![None; n_time],
            vec![[None; 10]; n_time],
        );
    };

    let (surf, root) = h2osoi_surf_and_root_from_layers(&layers);
    (surf, root, layers)
}

fn read_t_soisno_profiles(file: &netcdf::File, n_time: usize) -> Vec<[Option<f64>; 10]> {
    read_10layer_var(file, "f_t_soisno", n_time).unwrap_or_else(|| vec![[None; 10]; n_time])
}

fn read_history_series(hist_files: &[PathBuf]) -> Result<HistSeriesAccumulator> {
    let mut acc = HistSeriesAccumulator::new();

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
        acc.zwt_m
            .extend(read_var_timestep_means(&file, "f_zwt", n_time));
        acc.wa_mm
            .extend(read_var_timestep_means(&file, "f_wa", n_time));
        acc.wdsrf_mm
            .extend(read_var_timestep_means(&file, "f_wdsrf", n_time));
        acc.frcsat
            .extend(read_var_timestep_means(&file, "f_frcsat", n_time));
        acc.rsur_ie_mm_s
            .extend(read_var_timestep_means(&file, "f_rsur_ie", n_time));
        acc.rsur_se_mm_s
            .extend(read_var_timestep_means(&file, "f_rsur_se", n_time));
        acc.xy_snow_mm_s
            .extend(read_var_timestep_means(&file, "f_xy_snow", n_time));
        acc.fevpg_mm_s
            .extend(read_var_timestep_means(&file, "f_fevpg", n_time));
        acc.fsno
            .extend(read_var_timestep_means(&file, "f_fsno", n_time));
    }

    Ok(acc)
}

#[allow(clippy::too_many_arguments)]
fn align_nearest_window(
    hist_epochs: &[i64],
    raw: &[Option<f64>],
    target_epochs: &[i64],
    sim_start_epoch_s: Option<i64>,
    freeze_pre_start: bool,
    pre_start_override: Option<f64>,
    scale: f64,
    offset: f64,
    default: f64,
) -> Vec<f64> {
    let first_sim_val = || {
        hist_epochs
            .iter()
            .enumerate()
            .find(|(_, &ep)| sim_start_epoch_s.is_none_or(|s| ep + 1800 >= s))
            .and_then(|(idx, _)| raw.get(idx).and_then(|opt| *opt))
            .map(|v| v * scale + offset)
            .unwrap_or(default)
    };
    target_epochs
        .iter()
        .map(|&target| {
            if let Some(sim_start) = sim_start_epoch_s {
                if target <= sim_start {
                    if freeze_pre_start {
                        return pre_start_override.unwrap_or_else(first_sim_val);
                    }
                    return default;
                }
            }
            let best = hist_epochs
                .iter()
                .enumerate()
                .filter(|(_, &ep)| sim_start_epoch_s.is_none_or(|s| ep + 1800 >= s))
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

fn first_finite_from(values: &[Option<f64>], start_idx: usize) -> Option<f64> {
    values
        .iter()
        .skip(start_idx.min(values.len()))
        .take(24)
        .filter_map(|v| *v)
        .find(|v| v.is_finite())
}

/// Extract soil moisture, soil temperature, snow depth, precip, RH, and 2m temperature at `start_idx`.
pub fn initial_soil_profile_at(hourly: &HourlyData, start_idx: usize) -> InitialSoilProfile {
    let idx = start_idx.min(hourly.time.len().saturating_sub(1));
    let t2m_c = first_finite_from(&hourly.temperature_2m, idx);
    let d2m_c = first_finite_from(&hourly.dew_point_2m, idx);
    let rh_0_pct = match (t2m_c, d2m_c) {
        (Some(t), Some(td)) => {
            let es = (17.625 * t / (243.04 + t)).exp();
            let ea = (17.625 * td / (243.04 + td)).exp();
            Some((100.0 * ea / es.max(1.0e-6)).clamp(5.0, 100.0))
        }
        _ => None,
    };
    InitialSoilProfile {
        theta_0_7cm: first_finite_from(&hourly.soil_moisture_0_to_7cm, idx),
        theta_7_28cm: first_finite_from(&hourly.soil_moisture_7_to_28cm, idx),
        theta_28_100cm: first_finite_from(&hourly.soil_moisture_28_to_100cm, idx),
        theta_100_289cm: first_finite_from(&hourly.soil_moisture_100_to_289cm, idx),
        temp_0_7cm_c: first_finite_from(&hourly.soil_temperature_0_to_7cm, idx),
        temp_7_28cm_c: first_finite_from(&hourly.soil_temperature_7_to_28cm, idx),
        temp_28_100cm_c: first_finite_from(&hourly.soil_temperature_28_to_100cm, idx),
        temp_100_289cm_c: first_finite_from(&hourly.soil_temperature_100_to_289cm, idx),
        t2m_c,
        snow_depth_m: first_finite_from(&hourly.snow_depth, idx),
        precip_0_mm_h: hourly
            .precipitation
            .get(idx)
            .copied()
            .flatten()
            .filter(|v| v.is_finite()),
        rh_0_pct,
    }
}

/// Extract step-0 soil moisture, soil temperature, snow depth, precip, RH, and 2m temperature.
pub fn initial_soil_profile(hourly: &HourlyData) -> InitialSoilProfile {
    initial_soil_profile_at(hourly, 0)
}

const SOIL_RAWDATA_FILENAMES: [&str; 24] = [
    "vf_quartz_mineral_s.nc",
    "vf_gravels_s.nc",
    "vf_sand_s.nc",
    "vf_clay_s.nc",
    "vf_om_s.nc",
    "wf_gravels_s.nc",
    "wf_sand_s.nc",
    "wf_clay_s.nc",
    "wf_om_s.nc",
    "OM_density_s.nc",
    "BD_all_s.nc",
    "theta_s.nc",
    "k_s.nc",
    "csol.nc",
    "tksatu.nc",
    "tksatf.nc",
    "tkdry.nc",
    "k_solids.nc",
    "psi_s.nc",
    "lambda.nc",
    "VGM_theta_r.nc",
    "VGM_alpha.nc",
    "VGM_L.nc",
    "VGM_n.nc",
];

fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(trimmed)
}

fn desktop_app_support_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for app_id in ["edu.sysu.colm.disaster", "edu.sysu.colm.desktop"] {
        if let Some(home) = std::env::var_os("HOME") {
            let h = PathBuf::from(home);
            dirs.push(h.join("Library").join("Application Support").join(app_id));
            dirs.push(h.join(".config").join(app_id));
        }
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            dirs.push(PathBuf::from(xdg).join(app_id));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join(app_id));
        }
    }
    dirs
}

fn desktop_remote_json_candidates() -> Vec<PathBuf> {
    desktop_app_support_dirs()
        .into_iter()
        .map(|d| d.join("remote.json"))
        .collect()
}

fn read_remote_json_path_field(path: &Path, key: &str) -> Option<PathBuf> {
    if !path.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let doc: serde_json::Value = serde_json::from_str(&text).ok()?;
    let raw = doc
        .get("local")
        .and_then(|l| l.get(key))
        .and_then(|v| v.as_str())?
        .trim();
    if raw.is_empty() {
        return None;
    }
    let expanded = expand_tilde_path(raw);
    expanded.is_dir().then_some(expanded)
}

fn read_remote_json_rawdata_dir(path: &Path) -> Option<PathBuf> {
    read_remote_json_path_field(path, "rawdata_dir")
}

fn is_runtime_dir_usable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    if dir.join("Watertable").is_dir() || dir.join("soil").is_dir() {
        return true;
    }
    std::fs::read_dir(dir)
        .ok()
        .is_some_and(|mut it| it.next().is_some())
}

/// Auto-discover an existing CoLM `Runtime` directory across explicit overrides,
/// `COLM_RUNTIME_DIR`, desktop Tauri `remote.json` (`local.runtime_dir`),
/// bundled desktop `examples/Runtime`, and standard local runtime paths.
pub fn resolve_runtime_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if !p.as_os_str().is_empty() && is_runtime_dir_usable(p) {
            return Some(p.to_path_buf());
        }
    }
    if let Some(env_val) = std::env::var_os("COLM_RUNTIME_DIR") {
        let s = env_val.to_string_lossy();
        if !s.trim().is_empty() {
            let candidate = expand_tilde_path(&s);
            if is_runtime_dir_usable(&candidate) {
                return Some(candidate);
            }
        }
    }
    for cfg_path in desktop_remote_json_candidates() {
        if let Some(dir) = read_remote_json_path_field(&cfg_path, "runtime_dir") {
            if is_runtime_dir_usable(&dir) {
                return Some(dir);
            }
        }
    }
    for support_dir in desktop_app_support_dirs() {
        let candidate = support_dir.join("examples").join("Runtime");
        if is_runtime_dir_usable(&candidate) {
            return Some(candidate);
        }
    }
    let mut std_dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let h = PathBuf::from(home);
        std_dirs.push(h.join("CoLMruntime"));
        std_dirs.push(h.join("CoLM").join("Runtime"));
        std_dirs.push(h.join("Runtime"));
    }
    std_dirs.push(PathBuf::from("/Volumes/Data01/CoLMruntime"));
    std_dirs.push(PathBuf::from("/Volumes/Data01/Runtime"));
    std_dirs.push(PathBuf::from("/data/CoLMruntime"));
    std_dirs.into_iter().find(|d| is_runtime_dir_usable(d))
}

/// Auto-discover an existing CoLM `rawdata` root directory across explicit overrides,
/// `COLM_RAWDATA_DIR`, desktop Tauri `remote.json`, and standard local rawdata locations.
pub fn resolve_rawdata_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if !p.as_os_str().is_empty() && p.is_dir() {
            return Some(p.to_path_buf());
        }
    }
    if let Some(env_val) = std::env::var_os("COLM_RAWDATA_DIR") {
        let s = env_val.to_string_lossy();
        if !s.trim().is_empty() {
            let candidate = expand_tilde_path(&s);
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    for cfg_path in desktop_remote_json_candidates() {
        if let Some(dir) = read_remote_json_rawdata_dir(&cfg_path) {
            return Some(dir);
        }
    }
    let mut std_dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let h = PathBuf::from(home);
        std_dirs.push(h.join("CoLMrawdata"));
        std_dirs.push(h.join("CoLM_rawdata"));
        std_dirs.push(h.join("data").join("CoLMrawdata"));
    }
    std_dirs.push(PathBuf::from("/data/CoLMrawdata"));
    std_dirs.into_iter().find(|d| d.is_dir())
}

/// Resolve the 5°×5° `COLM_500M` MODIS vegetation tile filename for `(lc_year, lat, lon)`.
fn tile_5x5_mod_path(plant_15s_dir: &Path, lc_year: i32, lat: f64, lon: f64) -> PathBuf {
    const NLON: usize = 86_400;
    const NLAT: usize = 43_200;
    const NXBOX: usize = 1_200;
    const NYBOX: usize = 1_200;
    let dlon = 360.0 / NLON as f64;
    let dlat = 180.0 / NLAT as f64;
    let lon_norm = if lon == 180.0 {
        -180.0
    } else {
        lon.clamp(-180.0, 180.0)
    };
    let lat_clamped = lat.clamp(-90.0, 90.0);

    let lon_w = |i: usize| -> f64 { dlon * ((i - 1) as f64) - 180.0 };
    let lat_s = |j: usize| -> f64 { 90.0 - dlat * (j as f64) };

    let ilon = if lon_norm >= lon_w(NLON) {
        NLON
    } else if lon_norm < lon_w(1) {
        1
    } else {
        let mut i = (((lon_norm + 180.0) / dlon).floor() as i64 + 1).clamp(1, NLON as i64) as usize;
        while i < NLON && lon_w(i + 1) <= lon_norm {
            i += 1;
        }
        while i > 1 && lon_w(i) > lon_norm {
            i -= 1;
        }
        i
    };

    let ilat = if lat_clamped >= lat_s(1) {
        1
    } else if lat_clamped <= lat_s(NLAT) {
        NLAT
    } else {
        let mut j = (((90.0 - lat_clamped) / dlat).ceil() as i64).clamp(1, NLAT as i64) as usize;
        while j > 1 && lat_s(j - 1) <= lat_clamped {
            j -= 1;
        }
        while j < NLAT && lat_s(j) > lat_clamped {
            j += 1;
        }
        j
    };

    let ibox = (ilon - 1) / NXBOX + 1;
    let jbox = (ilat - 1) / NYBOX + 1;
    let north = (19 - jbox as i64) * 5;
    let west = (ibox as i64 - 37) * 5;
    let south = (18 - jbox as i64) * 5;
    let east = (ibox as i64 - 36) * 5;
    plant_15s_dir.join(format!(
        "RG_{north}_{west}_{south}_{east}.MOD{lc_year:04}.nc"
    ))
}

#[derive(Debug, Clone, Default)]
struct RawdataCapabilities {
    lc_year: Option<i32>,
    has_landtype: bool,
    has_plant_15s: bool,
    has_soil: bool,
    has_topography: bool,
    has_lakedepth: bool,
    has_soilreflectance: bool,
}

impl RawdataCapabilities {
    fn is_usable(&self) -> bool {
        self.has_landtype
            || self.has_plant_15s
            || self.has_soil
            || self.has_topography
            || self.has_lakedepth
            || self.has_soilreflectance
    }

    fn use_flags_mask(&self, use_site_landtype: bool) -> u8 {
        let use_lt = u8::from(use_site_landtype);
        let use_lai = u8::from(!self.has_plant_15s);
        let use_soil = u8::from(!self.has_soil);
        let use_refl = u8::from(!self.has_soilreflectance);
        let use_lake = u8::from(!self.has_lakedepth);
        let use_topo = u8::from(!self.has_topography);
        use_lt
            | (use_lai << 1)
            | (use_soil << 2)
            | (use_refl << 3)
            | (use_lake << 4)
            | (use_topo << 5)
    }
}

fn collect_igbp_lc_year(rawdata: &Path, sim_year: i32) -> Option<i32> {
    let mut years = Vec::new();
    if let Ok(entries) = std::fs::read_dir(rawdata.join("landtypes")) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if let Some(stem) = s
                .strip_prefix("landtype-igbp-modis-")
                .and_then(|rest| rest.strip_suffix(".nc"))
            {
                if let Ok(y) = stem.parse::<i32>() {
                    if entry.path().is_file() {
                        years.push(y);
                    }
                }
            }
        }
    }
    years.sort_unstable();
    years
        .iter()
        .copied()
        .filter(|&y| y <= sim_year)
        .max()
        .or_else(|| years.first().copied())
}

fn has_full_spatial_rawdata(
    rawdata: &Path,
    spec: &crate::region::RegionalGridSpec,
    sim_year: i32,
    runoff_scheme: i32,
) -> Option<i32> {
    let lc_year = collect_igbp_lc_year(rawdata, sim_year)?;
    let soil_dir = rawdata.join("soil");
    let plant_15s_dir = rawdata.join("plant_15s");
    if !plant_15s_dir.is_dir()
        || !rawdata.join("lake_depth.nc").is_file()
        || !soil_dir.join("soiltexture_0cm-60cm_mean.nc").is_file()
        || !rawdata.join("soil_brightness.nc").is_file()
        || !rawdata.join("topography.nc").is_file()
        || (runoff_scheme == 0 && !rawdata.join("TWI.nc").is_file())
        || !SOIL_RAWDATA_FILENAMES
            .iter()
            .all(|fname| soil_dir.join(fname).is_file())
    {
        return None;
    }
    let all_tiles_present = spec
        .active_cells()
        .into_iter()
        .all(|(_, _, lat, lon)| tile_5x5_mod_path(&plant_15s_dir, lc_year, lat, lon).is_file());
    all_tiles_present.then_some(lc_year)
}

fn inspect_rawdata_capabilities(
    rawdata: &Path,
    sim_year: i32,
    lat: f64,
    lon: f64,
    runoff_scheme: i32,
) -> RawdataCapabilities {
    let lc_year = collect_igbp_lc_year(rawdata, sim_year);
    let has_landtype = lc_year.is_some();
    let has_plant_15s = lc_year
        .is_some_and(|y| tile_5x5_mod_path(&rawdata.join("plant_15s"), y, lat, lon).is_file());
    let soil_dir = rawdata.join("soil");
    let has_soil = SOIL_RAWDATA_FILENAMES
        .iter()
        .all(|fname| soil_dir.join(fname).is_file())
        && (runoff_scheme != 3 || soil_dir.join("soiltexture_0cm-60cm_mean.nc").is_file());
    let has_topography = rawdata.join("topography.nc").is_file();
    let has_lakedepth = rawdata.join("lake_depth.nc").is_file();
    let has_soilreflectance = rawdata.join("soil_brightness.nc").is_file();

    RawdataCapabilities {
        lc_year,
        has_landtype,
        has_plant_15s,
        has_soil,
        has_topography,
        has_lakedepth,
        has_soilreflectance,
    }
}

#[derive(Debug, Clone)]
struct PreparedSurfaceContext {
    case_dir: PathBuf,
    lat: f64,
    lon: f64,
    elev_m: f64,
    safe_case: String,
    site_nc: PathBuf,
    case_nml: PathBuf,
    forcing_nml: PathBuf,
    out_dir: PathBuf,
    raw_unused: PathBuf,
    run_unused: PathBuf,
    runtime_root: Option<PathBuf>,
    model_overlay: Option<colm_model::Overlay>,
    hybrid_assets_root: Option<PathBuf>,
    start_year: i32,
    start_month: u32,
    start_day: u32,
    start_sec: u32,
    end_year: i32,
    end_month: u32,
    end_day: u32,
    end_sec: u32,
    step_seconds: f64,
    greenwich: bool,
    fallback_spec: RegionalCellSurfaceSpec,
    explicit_landtype: Option<i32>,
    rawdata_root: Option<PathBuf>,
    caps: RawdataCapabilities,
    physics_overrides: BTreeMap<String, String>,
    write_wrst: bool,
}

#[derive(Debug, Clone)]
struct AppliedOverlaySummary {
    runtime_path: Option<String>,
    hybrid_enabled: bool,
    applied_parameter_count: usize,
}

#[derive(Debug, Clone)]
struct ResolvedSurfaceRuntime {
    landtype: i32,
    lai_0: f64,
    theta_s_root: f64,
    surface_spec: RegionalCellSurfaceSpec,
    soil_hydraulics: Option<MaterializedSoilHydraulics>,
    surface_source: String,
    rawdata_path: Option<String>,
}

struct PreparedColmCase {
    cell_idx: usize,
    lat: f64,
    layout: Layout,
    safe_case: String,
    runoff_scheme: i32,
    initial_soil: Option<InitialSoilProfile>,
    init_mode: String,
    restart_path: Option<PathBuf>,
    warm_cell: Option<CellWarmStateSnapshot>,
    mksrfdata_bin: PathBuf,
    mkinidata_bin: PathBuf,
    colm_bin: PathBuf,
    case_str: String,
    surface_ctx: PreparedSurfaceContext,
    rawdata_mode: bool,
    srfdata_cache_path: Option<PathBuf>,
    resolved: std::sync::Mutex<ResolvedSurfaceRuntime>,
    runtime_path: Option<String>,
    model_id: Option<String>,
    model_revision: Option<u64>,
    hybrid_enabled: bool,
    applied_parameter_count: usize,
    target_t0_epoch_s: Option<i64>,
    simulation_start_epoch_s: Option<i64>,
    greenwich: bool,
    started: Instant,
}

fn cache_base_for_case_dir(case_dir: &Path) -> PathBuf {
    if let Some(parent) = case_dir.parent() {
        if let Some(grand) = parent.parent() {
            if is_forecast_runs_archive_dir(grand) {
                return grand.to_path_buf();
            }
        }
        return parent.to_path_buf();
    }
    case_dir.to_path_buf()
}

fn fnv1a_64_bytes(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[allow(clippy::too_many_arguments)]
fn srfdata_cache_file_path(
    cache_base: &Path,
    rawdata_root: &Path,
    caps: &RawdataCapabilities,
    runoff_scheme: i32,
    use_site_landtype: bool,
    fallback_lt: i32,
    lat: f64,
    lon: f64,
) -> PathBuf {
    let canon = std::fs::canonicalize(rawdata_root).unwrap_or_else(|_| rawdata_root.to_path_buf());
    let path_hash = fnv1a_64_bytes(canon.to_string_lossy().as_bytes());
    let (lt_len, lt_mtime_ns) = caps
        .lc_year
        .and_then(|y| {
            std::fs::metadata(
                rawdata_root
                    .join("landtypes")
                    .join(format!("landtype-igbp-modis-{y:04}.nc")),
            )
            .ok()
        })
        .map(|m| {
            let ns = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            (m.len(), ns)
        })
        .unwrap_or((0, 0));
    let meta_hash = fnv1a_64_bytes(format!("{lt_len}:{lt_mtime_ns}").as_bytes());
    let lc_y = caps.lc_year.unwrap_or(0);
    let mask = caps.use_flags_mask(use_site_landtype);
    let lt_key = if use_site_landtype { fallback_lt } else { 0 };
    let lat_e4 = (lat * 10_000.0).round() as i64;
    let lon_e4 = (lon * 10_000.0).round() as i64;
    cache_base.join("srfdata_cache").join(format!(
        "srf_{path_hash:016x}_{meta_hash:016x}_{lc_y}_r{runoff_scheme}_m{mask:02x}_lt{lt_key}_{lat_e4}_{lon_e4}.nc"
    ))
}

fn safe_overlay_path(base: &Path, relative: &str) -> Result<PathBuf> {
    let rel = Path::new(relative);
    anyhow::ensure!(
        !relative.trim().is_empty() && !rel.is_absolute(),
        "overlay asset path must be non-empty relative path: {relative}"
    );
    let mut out = base.to_path_buf();
    for comp in rel.components() {
        match comp {
            std::path::Component::Normal(part) => out.push(part),
            std::path::Component::CurDir => {}
            _ => bail!("invalid component in overlay asset path: {relative}"),
        }
    }
    Ok(out)
}

fn link_or_copy_entry(src: &Path, dst: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        if std::os::unix::fs::symlink(src, dst).is_ok() {
            return Ok(());
        }
    }
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            link_or_copy_entry(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else if src.is_file() {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(src, dst)?;
    }
    Ok(())
}

/// Mirror `base_runtime` into `overlay_dir` without mutating any shared files
/// behind directory symlinks: any top-level entry whose subtree contains a
/// target path in `protected_rel_paths` is materialized as real directories +
/// copied/linked leaf entries, leaving untouched siblings zero-copy.
fn mirror_runtime_tree_excluding(
    src_root: &Path,
    dst_root: &Path,
    rel_prefix: &Path,
    mutated_rel_paths: &std::collections::BTreeSet<PathBuf>,
) -> Result<()> {
    if !src_root.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dst_root)?;
    for entry in std::fs::read_dir(src_root)? {
        let entry = entry?;
        let name = entry.file_name();
        let src_path = entry.path();
        let dst_path = dst_root.join(&name);
        let entry_rel = if rel_prefix.as_os_str().is_empty() {
            PathBuf::from(&name)
        } else {
            rel_prefix.join(&name)
        };
        let contains_mutated = mutated_rel_paths
            .iter()
            .any(|p| p == &entry_rel || p.starts_with(&entry_rel));
        if src_path.is_dir() && contains_mutated {
            mirror_runtime_tree_excluding(&src_path, &dst_path, &entry_rel, mutated_rel_paths)?;
        } else if contains_mutated && src_path.is_file() {
            if let Some(parent) = dst_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&src_path, &dst_path)?;
        } else {
            link_or_copy_entry(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn stage_runtime_and_hybrid_overlay(
    ctx: &PreparedSurfaceContext,
    norm_overlay: Option<&colm_model::Overlay>,
) -> Result<(PathBuf, Option<String>, bool, usize)> {
    stage_runtime_and_hybrid_paths(
        &ctx.case_dir,
        ctx.runtime_root.as_deref(),
        ctx.hybrid_assets_root.as_deref(),
        &ctx.run_unused,
        norm_overlay,
    )
}

fn stage_runtime_and_hybrid_paths(
    case_dir: &Path,
    runtime_root: Option<&Path>,
    hybrid_assets_root: Option<&Path>,
    run_unused: &Path,
    norm_overlay: Option<&colm_model::Overlay>,
) -> Result<(PathBuf, Option<String>, bool, usize)> {
    let mut process_targets = std::collections::BTreeSet::new();
    let mut has_process_overrides = false;
    if let Some(ov) = norm_overlay {
        for pf in &ov.process_files {
            process_targets.insert(PathBuf::from(&pf.relative_path));
            has_process_overrides = true;
        }
        for rec in &ov.parameters {
            if rec.scope_instance.kind == "process-file" {
                if let Some(file) = rec.scope_instance.process_file.as_deref() {
                    process_targets.insert(PathBuf::from(file));
                    has_process_overrides = true;
                }
            }
        }
    }

    let mut applied_process_count = 0usize;
    let effective_runtime = if has_process_overrides {
        let overlay_dir = case_dir.join("runtime_overlay");
        if overlay_dir.exists() {
            let _ = std::fs::remove_dir_all(&overlay_dir);
        }
        std::fs::create_dir_all(&overlay_dir)?;
        if let Some(rt) = runtime_root {
            mirror_runtime_tree_excluding(rt, &overlay_dir, Path::new(""), &process_targets)?;
        }
        if let Some(ov) = norm_overlay {
            if let Some(assets_root) = hybrid_assets_root {
                for pf in &ov.process_files {
                    let src = safe_overlay_path(assets_root, &pf.relative_path)?;
                    if src.is_file() {
                        let dst = safe_overlay_path(&overlay_dir, &pf.relative_path)?;
                        if let Some(parent) = dst.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        if dst.symlink_metadata().is_ok() {
                            let _ = std::fs::remove_file(&dst);
                        }
                        std::fs::copy(&src, &dst)?;
                    }
                }
            }
            let defaults = colm_case::parameters::process::code_defaults();
            for rec in &ov.parameters {
                if rec.scope_instance.kind != "process-file" {
                    continue;
                }
                let Some(file) = rec.scope_instance.process_file.as_deref() else {
                    continue;
                };
                let target = safe_overlay_path(&overlay_dir, file)?;
                if !target.is_file() {
                    if let Some(rt) = runtime_root {
                        let fallback = safe_overlay_path(rt, file)?;
                        if fallback.is_file() {
                            if let Some(parent) = target.parent() {
                                std::fs::create_dir_all(parent)?;
                            }
                            std::fs::copy(&fallback, &target)?;
                        }
                    }
                }
                if target.is_file() {
                    let mut doc = colm_namelist::parse(&std::fs::read_to_string(&target)?)?;
                    let parsed_val = parse_override_value(&rec.value);
                    if doc.get(&rec.raw_key).is_some() {
                        doc.set(&rec.raw_key, parsed_val)?;
                    } else {
                        let group = defaults
                            .iter()
                            .find(|p| p.path.eq_ignore_ascii_case(&rec.raw_key))
                            .map(|p| p.group)
                            .unwrap_or("nl_colm");
                        doc.insert(&rec.raw_key, parsed_val, group)?;
                    }
                    std::fs::write(&target, doc.to_string())?;
                    applied_process_count += 1;
                }
            }
        }
        overlay_dir
    } else {
        runtime_root
            .map(Path::to_path_buf)
            .unwrap_or_else(|| run_unused.to_path_buf())
    };

    let recorded_runtime_path = if has_process_overrides || runtime_root.is_some() {
        Some(effective_runtime.display().to_string())
    } else {
        None
    };

    let hybrid_toml = case_dir.join("hybrid.toml");
    if hybrid_toml.exists() {
        let _ = std::fs::remove_file(&hybrid_toml);
    }
    let mut hybrid_enabled = false;
    if let Some(hybrid) = norm_overlay.and_then(|ov| ov.hybrid.as_ref()) {
        if !hybrid.config.trim().is_empty() {
            if let Some(assets_root) = hybrid_assets_root {
                for asset in &hybrid.assets {
                    let src = safe_overlay_path(assets_root, &asset.relative_path)?;
                    if src.is_file() {
                        let dst = safe_overlay_path(case_dir, &asset.relative_path)?;
                        if let Some(parent) = dst.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        std::fs::copy(&src, &dst)?;
                    }
                }
            }
            std::fs::write(&hybrid_toml, &hybrid.config)?;
            hybrid_enabled = true;
        }
    }

    Ok((
        effective_runtime,
        recorded_runtime_path,
        hybrid_enabled,
        applied_process_count,
    ))
}

fn write_case_surface_inputs(
    ctx: &PreparedSurfaceContext,
    use_rawdata: bool,
) -> Result<AppliedOverlaySummary> {
    let active_caps = if use_rawdata {
        &ctx.caps
    } else {
        &RawdataCapabilities::default()
    };
    let fallback_lt = ctx
        .explicit_landtype
        .unwrap_or(ctx.fallback_spec.landtype)
        .clamp(1, 17);
    let use_site_landtype =
        !use_rawdata || ctx.explicit_landtype.is_some() || !active_caps.has_landtype;
    let case_landtype = if use_site_landtype {
        Some(fallback_lt)
    } else {
        None
    };

    let lc_year = active_caps.lc_year.unwrap_or(ctx.start_year);
    let lai_end_year = if active_caps.lc_year.is_some() {
        lc_year
    } else {
        ctx.end_year
    };
    let lai_years: Vec<i32> = (lc_year..=lai_end_year).collect();

    with_netcdf_lock(|| {
        write_synthetic_site_nc(
            &ctx.site_nc,
            ctx.lat,
            ctx.lon,
            ctx.elev_m,
            fallback_lt,
            &lai_years,
            Some(&ctx.fallback_spec),
        )
    })?;

    let rawdata_str = match ctx.rawdata_root.as_ref().filter(|_| use_rawdata) {
        Some(root) => format!("{}/", root.display()),
        None => format!("{}/", ctx.raw_unused.display()),
    };

    let norm_overlay = ctx.model_overlay.as_ref().map(colm_model::model_overlay);
    let (effective_runtime_dir, runtime_path, hybrid_enabled, process_count) =
        stage_runtime_and_hybrid_overlay(ctx, norm_overlay.as_ref())?;

    let spec = CaseSpec {
        name: ctx.safe_case.clone(),
        site_file: ctx.site_nc.display().to_string(),
        lon: ctx.lon,
        lat: ctx.lat,
        landtype: case_landtype,
        window: Window {
            start_year: ctx.start_year,
            start_month: ctx.start_month,
            start_day: ctx.start_day,
            start_sec: ctx.start_sec,
            end_year: ctx.end_year,
            end_month: ctx.end_month,
            end_day: ctx.end_day,
            end_sec: ctx.end_sec,
        },
        timestep_seconds: ctx.step_seconds.max(1800.0),
        greenwich: ctx.greenwich,
        urban: false,
        spinup: Spinup::OFF,
        dirs: Dirs {
            rawdata: rawdata_str,
            runtime: format!("{}/", effective_runtime_dir.display()),
            output: format!("{}/", ctx.out_dir.display()),
            forcing_namelist: ctx.forcing_nml.display().to_string(),
        },
    };
    let mut fields = build_case_fields(&spec)?;
    upsert_field(&mut fields, "DEF_USE_LCT", Value::Bool(true));
    upsert_field(&mut fields, "DEF_USE_PFT", Value::Bool(false));
    upsert_field(&mut fields, "DEF_USE_PC", Value::Bool(false));
    upsert_field(&mut fields, "DEF_LAI_MONTHLY", Value::Bool(true));
    upsert_field(&mut fields, "DEF_LAI_CHANGE_YEARLY", Value::Bool(false));
    upsert_field(&mut fields, "DEF_LC_YEAR", Value::Int(i64::from(lc_year)));
    upsert_field(
        &mut fields,
        "DEF_LAI_START_YEAR",
        Value::Int(i64::from(lc_year)),
    );
    upsert_field(
        &mut fields,
        "DEF_LAI_END_YEAR",
        Value::Int(i64::from(lai_end_year)),
    );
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
    upsert_field(
        &mut fields,
        "DEF_WRST_FREQ",
        Value::Str(if ctx.write_wrst { "HOURLY" } else { "NONE" }.to_owned()),
    );
    upsert_field(&mut fields, "DEF_hist_vars_out_default", Value::Bool(true));
    upsert_field(
        &mut fields,
        "USE_SITE_landtype",
        Value::Bool(use_site_landtype),
    );
    upsert_field(
        &mut fields,
        "USE_SITE_LAI",
        Value::Bool(!active_caps.has_plant_15s),
    );
    upsert_field(
        &mut fields,
        "USE_SITE_htop",
        Value::Bool(!active_caps.has_plant_15s),
    );
    upsert_field(
        &mut fields,
        "USE_SITE_soilparameters",
        Value::Bool(!active_caps.has_soil),
    );
    upsert_field(
        &mut fields,
        "USE_SITE_soilreflectance",
        Value::Bool(!active_caps.has_soilreflectance),
    );
    upsert_field(
        &mut fields,
        "USE_SITE_lakedepth",
        Value::Bool(!active_caps.has_lakedepth),
    );
    upsert_field(
        &mut fields,
        "USE_SITE_topography",
        Value::Bool(!active_caps.has_topography),
    );

    let applied_parameter_count = apply_case_nml_overrides(
        &mut fields,
        norm_overlay.as_ref(),
        &ctx.physics_overrides,
        process_count,
    );

    let req_fields = required(&fields);
    std::fs::write(&ctx.case_nml, render_case_nml(&req_fields))?;
    Ok(AppliedOverlaySummary {
        runtime_path,
        hybrid_enabled,
        applied_parameter_count,
    })
}

fn apply_case_nml_overrides(
    fields: &mut Vec<(String, Value)>,
    norm_overlay: Option<&colm_model::Overlay>,
    physics_overrides: &BTreeMap<String, String>,
    initial_count: usize,
) -> usize {
    let mut applied_parameter_count = initial_count;
    if let Some(ov) = norm_overlay {
        for (k, v) in &ov.physics {
            if is_protected_field(k) {
                continue;
            }
            upsert_field(fields, k, parse_override_value(v));
        }
        for rec in &ov.parameters {
            match rec.scope_instance.kind.as_str() {
                "case-scalar" => {
                    if !is_protected_field(&rec.raw_key) {
                        upsert_field(fields, &rec.raw_key, parse_override_value(&rec.value));
                        applied_parameter_count += 1;
                    }
                }
                "land-cover-class" => {
                    let scheme_ok = rec
                        .scope_instance
                        .scheme
                        .as_deref()
                        .is_none_or(|s| s.eq_ignore_ascii_case("igbp"));
                    if scheme_ok && colm_case::land_cover::is_class_array(&rec.raw_key) {
                        if let Some(idx) = rec.scope_instance.index {
                            let path = colm_case::land_cover::override_path(&rec.raw_key, idx);
                            upsert_field(fields, &path, parse_override_value(&rec.value));
                            applied_parameter_count += 1;
                        }
                    }
                }
                "pft" | "pc-pft" => {
                    let req_flag = if rec.scope_instance.kind == "pc-pft" {
                        "DEF_USE_PC"
                    } else {
                        "DEF_USE_PFT"
                    };
                    let active = fields.iter().any(|(k, v)| {
                        k.eq_ignore_ascii_case(req_flag) && matches!(v, Value::Bool(true))
                    });
                    if active {
                        if let Some(idx) = rec.scope_instance.index {
                            upsert_field(
                                fields,
                                &format!("{}({})", rec.raw_key, u16::from(idx) + 1),
                                parse_override_value(&rec.value),
                            );
                            applied_parameter_count += 1;
                        }
                    }
                }
                "process-file" => {}
                _ => {}
            }
        }
        for (k, v) in &ov.legacy_case_overrides {
            if !is_protected_field(k) {
                upsert_field(fields, k, parse_override_value(v));
            }
        }
    }

    for (k, v) in physics_overrides {
        if is_protected_field(k) {
            continue;
        }
        upsert_field(fields, k, parse_override_value(v));
    }

    applied_parameter_count
}

fn resolve_runoff_scheme(
    model_overlay: Option<&colm_model::Overlay>,
    physics_overrides: &BTreeMap<String, String>,
) -> i32 {
    let mut runoff_scheme = 3_i32;
    if let Some(ov) = model_overlay {
        if let Some(v) = ov.physics.get("DEF_Runoff_SCHEME") {
            if let Value::Int(scheme) = parse_override_value(v) {
                runoff_scheme = scheme as i32;
            }
        }
        for rec in &ov.parameters {
            if rec.scope_instance.kind == "case-scalar"
                && rec.raw_key.eq_ignore_ascii_case("DEF_Runoff_SCHEME")
            {
                if let Value::Int(scheme) = parse_override_value(&rec.value) {
                    runoff_scheme = scheme as i32;
                }
            }
        }
    }
    for (k, v) in physics_overrides {
        if k.eq_ignore_ascii_case("DEF_Runoff_SCHEME") {
            if let Value::Int(scheme) = parse_override_value(v) {
                runoff_scheme = scheme as i32;
            }
        }
    }
    runoff_scheme
}

struct MaterializedSurfaceInfo {
    landtype: Option<i32>,
    lai_0: Option<f64>,
    theta_s_root: Option<f64>,
    soil_class: Option<SoilPhysiographicClass>,
    soil_hydraulics: Option<MaterializedSoilHydraulics>,
}

fn read_srf_patch_weights(file: &netcdf::File) -> Vec<f64> {
    let Some(var) = file.variable("patchfrac") else {
        return Vec::new();
    };
    let Ok(vals) = var.get_values::<f64, _>(..) else {
        return Vec::new();
    };
    let cleaned: Vec<f64> = vals
        .into_iter()
        .map(|v| {
            if v.is_finite() && v > 0.0 && v < 1.0e20 {
                v
            } else {
                0.0
            }
        })
        .collect();
    let sum: f64 = cleaned.iter().sum();
    if sum > 0.0 {
        cleaned.into_iter().map(|v| v / sum).collect()
    } else {
        Vec::new()
    }
}

fn read_srf_patch_scalar(file: &netcdf::File, name: &str, weights: &[f64]) -> Option<f64> {
    let var = file.variable(name)?;
    let vals = var.get_values::<f64, _>(..).ok()?;
    if vals.is_empty() {
        return None;
    }
    if !weights.is_empty() && vals.len() == weights.len() {
        let mut wsum = 0.0;
        let mut wacc = 0.0;
        for (&v, &w) in vals.iter().zip(weights.iter()) {
            if let Some(c) = clean_scalar(v) {
                if w > 0.0 {
                    wacc += c * w;
                    wsum += w;
                }
            }
        }
        if wsum > 0.0 {
            return Some(wacc / wsum);
        }
    }
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for v in vals {
        if let Some(c) = clean_scalar(v) {
            sum += c;
            cnt += 1;
        }
    }
    (cnt > 0).then(|| sum / cnt as f64)
}

fn read_srf_8layer_field(
    file: &netcdf::File,
    name: &str,
    weights: &[f64],
    fallback: &[f64; 8],
) -> Option<[f64; 8]> {
    let var = file.variable(name)?;
    let dims: Vec<(String, usize)> = var
        .dimensions()
        .iter()
        .map(|d| (d.name(), d.len()))
        .collect();
    let vals = var.get_values::<f64, _>(..).ok()?;
    if vals.is_empty() {
        return None;
    }
    let mut out = *fallback;
    let mut any_valid = false;
    if dims.len() <= 1 {
        if vals.len() < 8 {
            return None;
        }
        for s in 0..8 {
            if let Some(c) = clean_scalar(vals[s]) {
                out[s] = c;
                any_valid = true;
            }
        }
        return any_valid.then_some(out);
    }
    let d0_is_soil = {
        let n = dims[0].0.to_ascii_lowercase();
        n.contains("soil") || dims[0].1 == 8
    };
    let (n_soil, n_patch) = if d0_is_soil {
        (dims[0].1, dims[1].1)
    } else {
        (dims[1].1, dims[0].1)
    };
    if n_soil < 8 || n_patch == 0 {
        return None;
    }
    let use_weights = !weights.is_empty() && weights.len() == n_patch;
    for (s, slot) in out.iter_mut().enumerate() {
        let mut num = 0.0;
        let mut den = 0.0;
        let mut u_sum = 0.0;
        let mut u_cnt = 0usize;
        for p in 0..n_patch {
            let idx = if d0_is_soil {
                s * n_patch + p
            } else {
                p * n_soil + s
            };
            if let Some(c) = vals.get(idx).copied().and_then(clean_scalar) {
                u_sum += c;
                u_cnt += 1;
                if let Some(&wp) = weights.get(p).filter(|&&wp| use_weights && wp > 0.0) {
                    num += c * wp;
                    den += wp;
                }
            }
        }
        if den > 0.0 {
            *slot = num / den;
            any_valid = true;
        } else if u_cnt > 0 {
            *slot = u_sum / u_cnt as f64;
            any_valid = true;
        }
    }
    any_valid.then_some(out)
}

fn detect_srf_urban_fraction(file: &netcdf::File, landtype: Option<i32>, weights: &[f64]) -> f64 {
    if landtype == Some(13) {
        return 1.0;
    }
    if let Some(urb) = file
        .variable("URBAN_TYPE")
        .and_then(|v| v.get_values::<f64, _>(..).ok())
    {
        if urb
            .iter()
            .filter_map(|&v| clean_scalar(v))
            .any(|v| v >= 1.0)
        {
            return 1.0;
        }
    }
    let patchclass = file
        .variable("patchclass")
        .and_then(|v| v.get_values::<f64, _>(..).ok())
        .unwrap_or_default();
    let patchtype = file
        .variable("patchtype")
        .and_then(|v| v.get_values::<f64, _>(..).ok())
        .unwrap_or_default();
    let n = weights.len().max(patchclass.len()).max(patchtype.len());
    if n == 0 {
        return 0.0;
    }
    let mut urb_frac = 0.0;
    for p in 0..n {
        let is_urb_class = patchclass
            .get(p)
            .copied()
            .and_then(clean_scalar)
            .is_some_and(|v| v.round() as i32 == 13);
        let is_urb_type = patchtype
            .get(p)
            .copied()
            .and_then(clean_scalar)
            .is_some_and(|v| matches!(v.round() as i32, 1 | 3));
        if is_urb_class || is_urb_type {
            let w = weights.get(p).copied().unwrap_or(1.0 / n as f64);
            urb_frac += w.max(0.0);
        }
    }
    urb_frac.clamp(0.0, 1.0)
}

fn read_materialized_srfdata_info(
    srfdata_nc: &Path,
    start_month: u32,
) -> Result<MaterializedSurfaceInfo> {
    let file = netcdf::open(srfdata_nc)
        .with_context(|| format!("cannot open materialized {}", srfdata_nc.display()))?;
    let weights = read_srf_patch_weights(&file);
    let landtype = file
        .variable("IGBP_classification")
        .and_then(|v| v.get_values::<f64, _>(..).ok())
        .and_then(|vals| vals.first().copied())
        .filter(|v| v.is_finite())
        .map(|v| (v.round() as i32).clamp(1, 17));
    let m_idx = (start_month as usize).saturating_sub(1).min(11);
    let lai_0 = file
        .variable("LAI_monthly")
        .and_then(|v| v.get_values::<f64, _>(..).ok())
        .and_then(|vals| vals.get(m_idx).copied())
        .filter(|v| v.is_finite() && *v >= 0.0);
    let soil_class = file
        .variable("soil_texture")
        .and_then(|v| v.get_values::<f64, _>(..).ok())
        .and_then(|vals| vals.first().copied())
        .filter(|v| v.is_finite())
        .and_then(|v| SoilPhysiographicClass::from_usda_texture(v.round() as i32));
    let elevation_m = read_srf_patch_scalar(&file, "elevation", &weights);
    let elvstd_m = read_srf_patch_scalar(&file, "elvstd", &weights);
    let sloperatio = read_srf_patch_scalar(&file, "sloperatio", &weights);
    let urban_fraction = detect_srf_urban_fraction(&file, landtype, &weights);

    let fallback_hyd = MaterializedSoilHydraulics::from_soil_class(
        soil_class.unwrap_or_default(),
        elevation_m,
        elvstd_m,
        sloperatio,
        urban_fraction,
    );
    let soil_hydraulics = read_srf_8layer_field(
        &file,
        "soil_theta_s",
        &weights,
        &fallback_hyd.theta_s,
    )
    .map(|theta_s| MaterializedSoilHydraulics {
        theta_s,
        theta_r: read_srf_8layer_field(&file, "soil_theta_r", &weights, &fallback_hyd.theta_r)
            .unwrap_or(fallback_hyd.theta_r),
        alpha_vgm_cm: read_srf_8layer_field(
            &file,
            "soil_alpha_vgm",
            &weights,
            &fallback_hyd.alpha_vgm_cm,
        )
        .unwrap_or(fallback_hyd.alpha_vgm_cm),
        n_vgm: read_srf_8layer_field(&file, "soil_n_vgm", &weights, &fallback_hyd.n_vgm)
            .unwrap_or(fallback_hyd.n_vgm),
        l_vgm: read_srf_8layer_field(&file, "soil_L_vgm", &weights, &fallback_hyd.l_vgm)
            .unwrap_or(fallback_hyd.l_vgm),
        psi_s_cm: read_srf_8layer_field(&file, "soil_psi_s", &weights, &fallback_hyd.psi_s_cm)
            .unwrap_or(fallback_hyd.psi_s_cm),
        lambda: read_srf_8layer_field(&file, "soil_lambda", &weights, &fallback_hyd.lambda)
            .unwrap_or(fallback_hyd.lambda),
        k_s_cm_day: read_srf_8layer_field(&file, "soil_k_s", &weights, &fallback_hyd.k_s_cm_day)
            .unwrap_or(fallback_hyd.k_s_cm_day),
        bd_all_kg_m3: read_srf_8layer_field(
            &file,
            "soil_BD_all",
            &weights,
            &fallback_hyd.bd_all_kg_m3,
        )
        .unwrap_or(fallback_hyd.bd_all_kg_m3),
        elevation_m,
        elvstd_m,
        sloperatio,
        urban_fraction,
    });

    let theta_s_root = soil_hydraulics
        .as_ref()
        .map(|hyd| {
            let prof: Vec<f64> = (0..10)
                .map(|l| hyd.theta_s[colm_layer_src_idx(l)])
                .collect();
            depth_weighted_mean(&prof, 0.60).max(0.1)
        })
        .filter(|v| v.is_finite() && *v > 0.1)
        .or_else(|| {
            file.variable("soil_theta_s")
                .and_then(|v| v.get_values::<f64, _>(..).ok())
                .filter(|vals| vals.len() >= 6 && vals.iter().all(|v| v.is_finite() && *v > 0.0))
                .map(|vals| depth_weighted_mean(&vals, 0.60).max(0.1))
                .filter(|v| v.is_finite() && *v > 0.1)
        });

    Ok(MaterializedSurfaceInfo {
        landtype,
        lai_0,
        theta_s_root,
        soil_class,
        soil_hydraulics,
    })
}

fn atomic_copy_to_cache(src: &Path, dst: &Path) {
    if let Some(parent) = dst.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = dst.with_extension(format!(
        "nc.tmp.{}.{:x}",
        std::process::id(),
        fnv1a_64_bytes(src.to_string_lossy().as_bytes())
    ));
    if std::fs::copy(src, &tmp).is_ok() && std::fs::rename(&tmp, dst).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn resolve_continuation_start_epoch(
    expected_epochs_s: &[i64],
    bundle_epoch_s: Option<i64>,
) -> Result<Option<i64>> {
    let Some(snap_ep) = bundle_epoch_s else {
        return Ok(None);
    };
    let first = expected_epochs_s
        .first()
        .context("Empty warm-restart forcing window")?;
    let last = expected_epochs_s
        .last()
        .context("Empty warm-restart forcing window")?;
    ensure!(
        snap_ep >= *first && snap_ep < *last && expected_epochs_s.contains(&snap_ep),
        "Warm-restart state time {snap_ep} must match a forcing timestamp before the end of [{first}, {last}]; extend the forcing window or choose a matching snapshot"
    );
    Ok(Some(snap_ep))
}

fn validate_explicit_restart_path(
    init_mode: &str,
    restart_path: Option<&Path>,
    target_t0_epoch_s: Option<i64>,
    target_coords: &[(f64, f64)],
) -> Result<()> {
    if !init_mode.eq_ignore_ascii_case("warm_restart") {
        return Ok(());
    }
    let Some(rst) = restart_path.filter(|p| !p.as_os_str().is_empty()) else {
        return Ok(());
    };
    let direct_manifest = rst.join("t0_state_snapshot.json");
    if rst.is_dir() && direct_manifest.exists() {
        ensure!(
            load_warm_state_bundle_for_domain(&direct_manifest, target_t0_epoch_s, target_coords)
                .is_some(),
            "Warm-restart manifest {} is invalid or incompatible with target time/location",
            direct_manifest.display()
        );
        return Ok(());
    }
    if is_forecast_runs_archive_dir(rst) {
        return Ok(());
    }
    let lower = rst.to_string_lossy().to_ascii_lowercase();
    if lower.ends_with(".json") {
        ensure!(
            rst.is_file(),
            "Explicit warm-restart bundle {} does not exist",
            rst.display()
        );
        ensure!(
            load_warm_state_bundle_for_domain(rst, target_t0_epoch_s, target_coords).is_some(),
            "Warm-restart bundle {} is invalid or incompatible with target time/location",
            rst.display()
        );
        return Ok(());
    }
    ensure!(
        rst.exists(),
        "Explicit restart path {} does not exist",
        rst.display()
    );
    let has_bundle =
        load_warm_state_bundle_for_domain(rst, target_t0_epoch_s, target_coords).is_some();
    let has_nc = resolve_external_colm_restart_file(None, Some(rst)).is_some();
    ensure!(
        has_bundle || has_nc,
        "Explicit restart path {} contains no valid CoLM restart file or warm bundle",
        rst.display()
    );
    Ok(())
}

fn prepare_colm_case_with_surface(
    cell_idx: usize,
    req: &ColmRunRequest<'_>,
    surface_spec: Option<RegionalCellSurfaceSpec>,
    warm_cell: Option<CellWarmStateSnapshot>,
    continuation_start_epoch_s: Option<i64>,
    cache_base: Option<&Path>,
) -> Result<PreparedColmCase> {
    let started = Instant::now();
    let fallback_spec = surface_spec.unwrap_or_else(|| {
        derive_point_surface_spec(
            req.latitude,
            req.longitude,
            req.elevation_m,
            None,
            req.initial_soil,
            req.landtype,
        )
    });
    let fallback_lt = req.landtype.unwrap_or(fallback_spec.landtype).clamp(1, 17);
    let safe_case = sanitize_case_name(req.site_name, fallback_lt);
    let elev_m = req.elevation_m.unwrap_or(50.0).max(0.0);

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

    let runoff_scheme = resolve_runoff_scheme(req.model_exec.model_overlay, req.physics_overrides);

    // 1. Inspect written NetCDF forcing
    let summary = with_netcdf_lock(|| summarize(req.forcing_nc))?;
    let end = summary.end();
    let (lai_12, _) = seasonal_lai_sai(fallback_lt, req.latitude);
    let fallback_lai_0 =
        f64::from(lai_12[(summary.start.month as usize).saturating_sub(1).min(11)]);
    let fallback_theta_s_root =
        depth_weighted_mean(&fallback_spec.soil_class.soil_table().theta_s, 0.60).max(0.1);

    // 2. Write forcing.nml using repository renderer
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
    let forcing_text = patch_nwp_forcing_height_mode_relative(&render_forcing_nml(&ForcingSpec {
        dir: format!("{}/", forc_dir.display()),
        file: forc_name,
        met: summary.clone(),
    }));
    std::fs::write(layout.forcing_nml(), forcing_text)?;

    // 3. Auto-discover CoLM rawdata capabilities & prepare site.nc + case.nml
    let rawdata_root = resolve_rawdata_dir(req.rawdata_dir);
    let caps = rawdata_root
        .as_deref()
        .map(|r| {
            inspect_rawdata_capabilities(
                r,
                summary.start.year,
                req.latitude,
                req.longitude,
                runoff_scheme,
            )
        })
        .unwrap_or_default();
    let rawdata_mode = rawdata_root.is_some() && caps.is_usable();
    let use_site_landtype = !rawdata_mode || req.landtype.is_some() || !caps.has_landtype;
    let srfdata_cache_path = rawdata_root
        .as_deref()
        .filter(|_| rawdata_mode)
        .map(|root| {
            let owned_base = cache_base_for_case_dir(req.case_dir);
            let base = cache_base.unwrap_or(&owned_base);
            srfdata_cache_file_path(
                base,
                root,
                &caps,
                runoff_scheme,
                use_site_landtype,
                fallback_lt,
                req.latitude,
                req.longitude,
            )
        });

    let runtime_root = resolve_runtime_dir(req.model_exec.runtime_dir);
    let summary_start_ep =
        days_from_civil(summary.start.year, summary.start.month, summary.start.day) * 86_400
            + i64::from(
                summary.start.hour * 3600 + summary.start.minute * 60 + summary.start.second,
            );
    let summary_end_ep = days_from_civil(end.year, end.month, end.day) * 86_400
        + i64::from(end.hour * 3600 + end.minute * 60 + end.second);
    let (start_year, start_month, start_day, start_sec, sim_start_ep) =
        if let Some(cont_ep) = continuation_start_epoch_s {
            if cont_ep > summary_start_ep && cont_ep < summary_end_ep {
                let (cy, cm, cd) = civil_from_days(cont_ep.div_euclid(86_400));
                let csec = cont_ep.rem_euclid(86_400) as u32;
                (cy, cm, cd, csec, cont_ep)
            } else {
                (
                    summary.start.year,
                    summary.start.month,
                    summary.start.day,
                    summary.start.hour * 3600 + summary.start.minute * 60 + summary.start.second,
                    summary_start_ep,
                )
            }
        } else {
            (
                summary.start.year,
                summary.start.month,
                summary.start.day,
                summary.start.hour * 3600 + summary.start.minute * 60 + summary.start.second,
                summary_start_ep,
            )
        };
    let surface_ctx = PreparedSurfaceContext {
        case_dir: layout.root.clone(),
        lat: req.latitude,
        lon: req.longitude,
        elev_m,
        safe_case: safe_case.clone(),
        site_nc: layout.site_nc(),
        case_nml: layout.case_nml(),
        forcing_nml: layout.forcing_nml(),
        out_dir: layout.out(),
        raw_unused,
        run_unused,
        runtime_root,
        model_overlay: req.model_exec.model_overlay.cloned(),
        hybrid_assets_root: req.model_exec.hybrid_assets_root.map(Path::to_path_buf),
        start_year,
        start_month,
        start_day,
        start_sec,
        end_year: end.year,
        end_month: end.month,
        end_day: end.day,
        end_sec: end.hour * 3600 + end.minute * 60 + end.second,
        step_seconds: summary.step_seconds,
        greenwich: summary.is_greenwich(),
        fallback_spec,
        explicit_landtype: req.landtype.map(|lt| lt.clamp(1, 17)),
        rawdata_root: rawdata_root.clone(),
        caps,
        physics_overrides: req.physics_overrides.clone(),
        write_wrst: req.target_t0_epoch_s.is_some(),
    };

    let overlay_summary = write_case_surface_inputs(&surface_ctx, rawdata_mode)?;

    // 4. Locate pure-Rust CoLM sidecar executables
    let mksrfdata_bin = resolve_sidecar_binary("mksrfdata-rs", req.sidecar_dir)?;
    let mkinidata_bin = resolve_sidecar_binary("mkinidata-rs", req.sidecar_dir)?;
    let colm_bin = resolve_sidecar_binary("colm-rs", req.sidecar_dir)?;
    let case_str = layout.case_nml().display().to_string();

    let resolved = ResolvedSurfaceRuntime {
        landtype: fallback_lt,
        lai_0: fallback_lai_0,
        theta_s_root: fallback_theta_s_root,
        surface_spec: fallback_spec,
        soil_hydraulics: None,
        surface_source: if rawdata_mode {
            "rawdata_mksrfdata".to_string()
        } else {
            "terrain_climate_fallback".to_string()
        },
        rawdata_path: rawdata_root
            .filter(|_| rawdata_mode)
            .map(|p| p.display().to_string()),
    };

    Ok(PreparedColmCase {
        cell_idx,
        lat: req.latitude,
        layout,
        safe_case,
        runoff_scheme,
        initial_soil: req.initial_soil,
        init_mode: req.init_mode.to_owned(),
        restart_path: req.restart_path.map(Path::to_path_buf),
        warm_cell,
        mksrfdata_bin,
        mkinidata_bin,
        colm_bin,
        case_str,
        surface_ctx,
        rawdata_mode,
        srfdata_cache_path,
        resolved: std::sync::Mutex::new(resolved),
        runtime_path: overlay_summary.runtime_path,
        model_id: req.model_exec.model_id.map(str::to_owned),
        model_revision: req.model_exec.model_revision,
        hybrid_enabled: overlay_summary.hybrid_enabled,
        applied_parameter_count: overlay_summary.applied_parameter_count,
        target_t0_epoch_s: req.target_t0_epoch_s,
        simulation_start_epoch_s: continuation_start_epoch_s.filter(|&c| c == sim_start_ep),
        greenwich: summary.is_greenwich(),
        started,
    })
}

fn run_pre_spinup_stages(prep: &PreparedColmCase) -> Result<()> {
    let landdata_dir = prep.layout.out().join(&prep.safe_case).join("landdata");
    let srfdata_nc = landdata_dir.join("srfdata.nc");
    let mut used_rawdata = prep.rawdata_mode;
    let mut cache_hit = false;

    if used_rawdata {
        if let Some(ref cache_file) = prep.srfdata_cache_path {
            if cache_file.is_file() {
                std::fs::create_dir_all(&landdata_dir)?;
                if std::fs::copy(cache_file, &srfdata_nc).is_ok() {
                    cache_hit = true;
                }
            }
        }
    }

    if !cache_hit {
        let srf_res = run_stage(
            &prep.mksrfdata_bin,
            &[&prep.case_str, "--subgrid", "lct", "--land-cover", "igbp"],
            &prep.layout.root,
            "mksrfdata-rs",
        );
        if let Err(raw_err) = srf_res {
            if used_rawdata {
                used_rawdata = false;
                let _ = write_case_surface_inputs(&prep.surface_ctx, false).with_context(|| {
                    format!("rawdata surface failed ({raw_err:#}) and fallback setup failed")
                })?;
                run_stage(
                    &prep.mksrfdata_bin,
                    &[&prep.case_str, "--subgrid", "lct", "--land-cover", "igbp"],
                    &prep.layout.root,
                    "mksrfdata-rs",
                )?;
            } else {
                return Err(raw_err);
            }
        } else if used_rawdata && srfdata_nc.is_file() {
            if let Some(ref cache_file) = prep.srfdata_cache_path {
                atomic_copy_to_cache(&srfdata_nc, cache_file);
            }
        }
    }

    if srfdata_nc.is_file() {
        if let Ok(info) = with_netcdf_lock(|| {
            read_materialized_srfdata_info(&srfdata_nc, prep.surface_ctx.start_month)
        }) {
            if let Ok(mut guard) = prep.resolved.lock() {
                if let Some(lt) = info.landtype {
                    guard.landtype = lt;
                    guard.surface_spec.landtype = lt;
                }
                if let Some(lai) = info.lai_0 {
                    guard.lai_0 = lai;
                }
                if let Some(th_s) = info.theta_s_root {
                    guard.theta_s_root = th_s;
                }
                if let Some(sc) = info.soil_class {
                    guard.surface_spec.soil_class = sc;
                }
                if let Some(hyd) = info.soil_hydraulics {
                    guard.soil_hydraulics = Some(hyd);
                    guard.surface_spec.soil_hydraulics = Some(hyd);
                    if let Some(sr) = hyd.sloperatio.filter(|v| v.is_finite() && *v > 0.0) {
                        guard.surface_spec.sloperatio = sr;
                    }
                    if let Some(es) = hyd.elvstd_m.filter(|v| v.is_finite() && *v > 0.0) {
                        guard.surface_spec.elvstd_m = es;
                    }
                    if hyd.urban_fraction > 0.0 {
                        guard.surface_spec.impervious_frac =
                            (0.15 + 0.77 * hyd.urban_fraction).clamp(0.0, 0.92);
                    }
                }
                guard.surface_source = if used_rawdata {
                    "rawdata_mksrfdata".to_string()
                } else {
                    "terrain_climate_fallback".to_string()
                };
                if !used_rawdata {
                    guard.rawdata_path = None;
                }
            }
        }
    } else if !used_rawdata {
        if let Ok(mut guard) = prep.resolved.lock() {
            guard.surface_source = "terrain_climate_fallback".to_string();
            guard.rawdata_path = None;
        }
    }

    run_stage(
        &prep.mkinidata_bin,
        &[&prep.case_str, "--subgrid", "lct", "--land-cover", "igbp"],
        &prep.layout.root,
        "mkinidata-rs",
    )
}

fn parse_restart_cdate_epoch_s(cdate: &str) -> Option<i64> {
    let mut parts = cdate.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let doy: i64 = parts.next()?.parse().ok()?;
    let sec: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=366).contains(&doy) || !(0..=86_400).contains(&sec) {
        return None;
    }
    Some(days_from_civil(year, 1, 1) * 86_400 + (doy - 1) * 86_400 + sec)
}

fn is_primary_land_time_restart_filename(name: &str) -> bool {
    name.ends_with(".nc")
        && name.contains("_restart_")
        && !name.contains("_restart_const_")
        && !name.contains("_restart_hist_")
        && !name.contains("_restart_gridriver_")
        && !name.contains("_restart_urban_")
        && !name.contains("_restart_urb_const_")
        && !name.contains("_restart_pft_")
}

fn archive_t0_restart_nc(prep: &PreparedColmCase) -> Option<PathBuf> {
    let target_ep = prep.target_t0_epoch_s?;
    let target_model_ep = if prep.greenwich {
        target_ep
    } else {
        target_ep + (prep.surface_ctx.lon * 240.0).round() as i64
    };
    let start_doy = days_from_civil(
        prep.surface_ctx.start_year,
        prep.surface_ctx.start_month,
        prep.surface_ctx.start_day,
    ) - days_from_civil(prep.surface_ctx.start_year, 1, 1)
        + 1;
    let start_cdate = format!(
        "{:04}-{:03}-{:05}",
        prep.surface_ctx.start_year, start_doy, prep.surface_ctx.start_sec
    );

    let restart_root = prep.layout.out().join(&prep.safe_case).join("restart");
    archive_restart_at_epoch(
        &restart_root,
        &start_cdate,
        target_model_ep,
        &prep.layout.root.join("colm_t0_restart"),
    )
}

fn archive_restart_at_epoch(
    restart_root: &Path,
    start_cdate: &str,
    target_model_ep: i64,
    archive_dir: &Path,
) -> Option<PathBuf> {
    let entries = std::fs::read_dir(restart_root).ok()?;
    let mut periodic_dirs = Vec::new();
    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(name) = dir.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(epoch) = parse_restart_cdate_epoch_s(name) else {
            continue;
        };
        if name != start_cdate {
            periodic_dirs.push(dir.clone());
        }
        // The bundle labels this state as T0: neither past nor future neighbors are valid.
        if epoch != target_model_ep {
            continue;
        }
        if let Ok(files) = std::fs::read_dir(&dir) {
            candidates.extend(files.flatten().map(|f| f.path()).filter(|fp| {
                fp.is_file()
                    && fp
                        .file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(is_primary_land_time_restart_filename)
            }));
        }
    }
    candidates.sort();
    let archived = candidates.first().and_then(|src| {
        std::fs::create_dir_all(archive_dir).ok()?;
        let dst = archive_dir.join("t0_restart.nc");
        std::fs::copy(src, &dst).ok()?;
        Some(dst)
    });
    for dir in periodic_dirs {
        let _ = std::fs::remove_dir_all(dir);
    }
    archived
}

struct ColmOutputsMetaInput {
    case_dir: String,
    case_name: String,
    runtime_ms: u64,
    landtype: i32,
    runoff_scheme: i32,
    init_mode: String,
    history_files: Vec<String>,
    surface_source: String,
    rawdata_path: Option<String>,
    runtime_path: Option<String>,
    model_id: Option<String>,
    model_revision: Option<u64>,
    hybrid_enabled: bool,
    applied_parameter_count: usize,
    t0_restart_nc: Option<String>,
    theta_s_root: f64,
    soil_hydraulics: Option<MaterializedSoilHydraulics>,
    sim_start_epoch_s: Option<i64>,
    warm_cell: Option<CellWarmStateSnapshot>,
}

fn finalize_colm_case(
    prep: &PreparedColmCase,
    expected_epochs_s: &[i64],
) -> Result<ColmHourlyOutputs> {
    let hist_files = find_history_files(&prep.layout.out(), &prep.safe_case)?;
    let raw = with_netcdf_lock(|| read_history_series(&hist_files))?;

    let resolved = prep
        .resolved
        .lock()
        .map_err(|_| anyhow::anyhow!("Resolved surface mutex poisoned"))?
        .clone();
    let t0_restart_nc = archive_t0_restart_nc(prep).map(|p| p.display().to_string());
    let runtime_ms = prep.started.elapsed().as_millis() as u64;

    Ok(build_colm_outputs_from_acc(
        &raw,
        expected_epochs_s,
        ColmOutputsMetaInput {
            case_dir: prep.layout.root.display().to_string(),
            case_name: prep.safe_case.clone(),
            runtime_ms,
            landtype: resolved.landtype,
            runoff_scheme: prep.runoff_scheme,
            init_mode: prep.init_mode.clone(),
            history_files: hist_files.iter().map(|p| p.display().to_string()).collect(),
            surface_source: resolved.surface_source,
            rawdata_path: resolved.rawdata_path,
            runtime_path: prep.runtime_path.clone(),
            model_id: prep.model_id.clone(),
            model_revision: prep.model_revision,
            hybrid_enabled: prep.hybrid_enabled,
            applied_parameter_count: prep.applied_parameter_count,
            t0_restart_nc,
            theta_s_root: resolved.theta_s_root.max(0.1),
            soil_hydraulics: resolved.soil_hydraulics,
            sim_start_epoch_s: prep.simulation_start_epoch_s,
            warm_cell: prep.warm_cell.clone(),
        },
    ))
}

fn build_colm_outputs_from_acc(
    raw: &HistSeriesAccumulator,
    expected_epochs_s: &[i64],
    meta: ColmOutputsMetaInput,
) -> ColmHourlyOutputs {
    let theta_s_root = meta.theta_s_root.max(0.1);
    let sim_start = meta.sim_start_epoch_s;
    let warm_surf_pre = meta
        .warm_cell
        .as_ref()
        .map(|w| depth_weighted_mean(&w.soil_liq_m3m3, 0.10));
    let warm_root_pre = meta
        .warm_cell
        .as_ref()
        .map(|w| depth_weighted_mean(&w.soil_liq_m3m3, 0.60));
    let warm_tgrnd_pre = meta.warm_cell.as_ref().map(|w| w.t_grnd_k - 273.15);
    let warm_zwt_pre = meta.warm_cell.as_ref().map(|w| w.zwt_m);
    let warm_wa_pre = meta.warm_cell.as_ref().map(|w| w.wa_mm);
    let warm_scv_pre = meta.warm_cell.as_ref().map(|w| w.scv_mm);
    let warm_snowdp_pre = meta.warm_cell.as_ref().map(|w| w.snowdp_m);

    let rsur_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.rsur_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let rsub_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.rsub_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let rnof_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.rnof_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let qinfl_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.qinfl_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let h2osoi_surf_m3m3 = align_nearest_window(
        &raw.times_epoch_s,
        &raw.h2osoi_surf,
        expected_epochs_s,
        sim_start,
        true,
        warm_surf_pre,
        1.0,
        0.0,
        0.25,
    );
    let h2osoi_root_m3m3 = align_nearest_window(
        &raw.times_epoch_s,
        &raw.h2osoi_root,
        expected_epochs_s,
        sim_start,
        true,
        warm_root_pre,
        1.0,
        0.0,
        0.25,
    );
    let soil_sat_pct = h2osoi_root_m3m3
        .iter()
        .map(|&v| ((v / theta_s_root) * 100.0).clamp(0.0, 100.0))
        .collect();
    let scv_mm = align_nearest_window(
        &raw.times_epoch_s,
        &raw.scv_mm,
        expected_epochs_s,
        sim_start,
        true,
        warm_scv_pre,
        1.0,
        0.0,
        0.0,
    );
    let snowdp_m = align_nearest_window(
        &raw.times_epoch_s,
        &raw.snowdp_m,
        expected_epochs_s,
        sim_start,
        true,
        warm_snowdp_pre,
        1.0,
        0.0,
        0.0,
    );
    let t_grnd_c = align_nearest_window(
        &raw.times_epoch_s,
        &raw.t_grnd_k,
        expected_epochs_s,
        sim_start,
        true,
        warm_tgrnd_pre,
        1.0,
        -273.15,
        10.0,
    );
    let lfevpa_w_m2 = align_nearest_window(
        &raw.times_epoch_s,
        &raw.lfevpa,
        expected_epochs_s,
        sim_start,
        false,
        None,
        1.0,
        0.0,
        0.0,
    );
    let fsena_w_m2 = align_nearest_window(
        &raw.times_epoch_s,
        &raw.fsena,
        expected_epochs_s,
        sim_start,
        false,
        None,
        1.0,
        0.0,
        0.0,
    );
    let rnet_w_m2 = align_nearest_window(
        &raw.times_epoch_s,
        &raw.rnet,
        expected_epochs_s,
        sim_start,
        false,
        None,
        1.0,
        0.0,
        0.0,
    );
    let etr_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.etr_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let zwt_m = align_nearest_window(
        &raw.times_epoch_s,
        &raw.zwt_m,
        expected_epochs_s,
        sim_start,
        true,
        warm_zwt_pre,
        1.0,
        0.0,
        2.5,
    );
    let wa_mm = align_nearest_window(
        &raw.times_epoch_s,
        &raw.wa_mm,
        expected_epochs_s,
        sim_start,
        true,
        warm_wa_pre,
        1.0,
        0.0,
        4800.0,
    );
    let wdsrf_mm = align_nearest_window(
        &raw.times_epoch_s,
        &raw.wdsrf_mm,
        expected_epochs_s,
        sim_start,
        true,
        Some(0.0),
        1.0,
        0.0,
        0.0,
    );
    let frcsat = align_nearest_window(
        &raw.times_epoch_s,
        &raw.frcsat,
        expected_epochs_s,
        sim_start,
        true,
        None,
        1.0,
        0.0,
        0.0,
    );
    let rsur_ie_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.rsur_ie_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let rsur_se_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.rsur_se_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let forc_snow_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.xy_snow_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let fevpg_mm_h = align_nearest_window(
        &raw.times_epoch_s,
        &raw.fevpg_mm_s,
        expected_epochs_s,
        sim_start,
        false,
        None,
        3600.0,
        0.0,
        0.0,
    );
    let fsno = align_nearest_window(
        &raw.times_epoch_s,
        &raw.fsno,
        expected_epochs_s,
        sim_start,
        true,
        None,
        1.0,
        0.0,
        0.0,
    );

    let mut snowmelt_mm_h = vec![0.0; expected_epochs_s.len()];
    for i in 0..expected_epochs_s.len() {
        if let Some(sim_s) = sim_start {
            if expected_epochs_s[i] <= sim_s {
                continue;
            }
        }
        let prev_scv = if i == 0 { scv_mm[0] } else { scv_mm[i - 1] };
        let curr_scv = scv_mm[i];
        let snow_in = forc_snow_mm_h[i].max(0.0);
        if prev_scv <= 1.0e-3 && curr_scv <= 1.0e-3 && snow_in <= 1.0e-3 {
            snowmelt_mm_h[i] = 0.0;
        } else {
            let sublim = if fsno[i] > 0.01 || prev_scv > 0.05 || curr_scv > 0.05 {
                fevpg_mm_h[i].max(0.0) * fsno[i].clamp(0.0, 1.0)
            } else {
                0.0
            };
            snowmelt_mm_h[i] = (prev_scv - curr_scv + snow_in - sublim).max(0.0);
        }
    }

    let matched_steps = expected_epochs_s
        .iter()
        .filter(|&&target| {
            sim_start.is_none_or(|s| target > s)
                && raw.times_epoch_s.iter().any(|&ep| {
                    sim_start.is_none_or(|s| ep + 1800 >= s) && (ep - target).abs() <= 5400
                })
        })
        .count();

    let align_layer_matrix = |src: &[[Option<f64>; 10]],
                              warm_pre: Option<[f64; 10]>,
                              scale: f64,
                              offset: f64,
                              default: f64| {
        let has_any = src.iter().any(|row| row.iter().any(|opt| opt.is_some()));
        if !has_any {
            return Vec::new();
        }
        (0..10)
            .map(|l| {
                let col: Vec<Option<f64>> = src.iter().map(|row| row[l]).collect();
                align_nearest_window(
                    &raw.times_epoch_s,
                    &col,
                    expected_epochs_s,
                    sim_start,
                    true,
                    warm_pre.map(|arr| arr[l]),
                    scale,
                    offset,
                    default,
                )
            })
            .collect()
    };
    let soil_liq_layers_m3m3 = align_layer_matrix(
        &raw.h2osoi_layers,
        meta.warm_cell.as_ref().map(|w| w.soil_liq_m3m3),
        1.0,
        0.0,
        0.25,
    );
    let soil_temp_layers_c = align_layer_matrix(
        &raw.t_soisno_layers,
        meta.warm_cell.as_ref().map(|w| w.soil_temp_c),
        1.0,
        -273.15,
        10.0,
    );

    ColmHourlyOutputs {
        metadata: ColmRunMetadata {
            case_dir: meta.case_dir,
            case_name: meta.case_name,
            runtime_ms: meta.runtime_ms,
            landtype: meta.landtype,
            runoff_scheme: meta.runoff_scheme,
            init_mode: meta.init_mode,
            history_files: meta.history_files,
            matched_steps,
            simulation_start_epoch_s: sim_start,
            surface_source: meta.surface_source,
            rawdata_path: meta.rawdata_path,
            runtime_path: meta.runtime_path,
            model_id: meta.model_id,
            model_revision: meta.model_revision,
            hybrid_enabled: meta.hybrid_enabled,
            applied_parameter_count: meta.applied_parameter_count,
            t0_restart_nc: meta.t0_restart_nc,
        },
        soil_hydraulics: meta.soil_hydraulics,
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
        zwt_m,
        wa_mm,
        wdsrf_mm,
        frcsat,
        rsur_ie_mm_h,
        rsur_se_mm_h,
        forc_snow_mm_h,
        fevpg_mm_h,
        fsno,
        snowmelt_mm_h,
        soil_liq_layers_m3m3,
        soil_temp_layers_c,
    }
}

/// Switch `USE_SITE_LAI = .true.` in `case.nml` before `colm-rs` execution because `colm-runtime`
/// reads monthly canopy phenology (`LAI_monthly`/`SAI_monthly`) directly from the materialized
/// `srfdata.nc` (whether copied from site inputs or populated by `mksrfdata-rs` from `plant_15s`).
fn enable_site_lai_for_colm_runtime(case_nml: &Path) -> Result<()> {
    let text = std::fs::read_to_string(case_nml)
        .with_context(|| format!("cannot read {} before colm-rs", case_nml.display()))?;
    let updated = if text.contains("USE_SITE_LAI = .false.") {
        text.replace("USE_SITE_LAI = .false.", "USE_SITE_LAI = .true.")
    } else if text.contains("USE_SITE_LAI=.false.") {
        text.replace("USE_SITE_LAI=.false.", "USE_SITE_LAI=.true.")
    } else {
        return Ok(());
    };
    std::fs::write(case_nml, updated)?;
    Ok(())
}

fn run_colm_stage(prep: &PreparedColmCase) -> Result<()> {
    enable_site_lai_for_colm_runtime(prep.layout.case_nml().as_path())?;
    let hybrid_toml = prep.layout.root.join("hybrid.toml");
    let hybrid_str = hybrid_toml.display().to_string();
    let mut args = vec![
        prep.case_str.as_str(),
        "--land-cover",
        "igbp",
        "--case-outputs",
    ];
    if hybrid_toml.is_file() {
        args.push("--hybrid");
        args.push(hybrid_str.as_str());
    }
    run_stage(&prep.colm_bin, &args, &prep.layout.root, "colm-rs")
}

/// Run `mksrfdata-rs -> mkinidata-rs -> colm-rs` for a single forecast point.
pub fn run_single_point_colm(req: &ColmRunRequest<'_>) -> Result<ColmHourlyOutputs> {
    let target_coords = [(req.latitude, req.longitude)];
    let target_ep = req
        .target_t0_epoch_s
        .or_else(|| req.expected_epochs_s.first().copied());
    validate_explicit_restart_path(req.init_mode, req.restart_path, target_ep, &target_coords)?;
    let (warm_cell, cont_start_ep) = if req.init_mode.eq_ignore_ascii_case("warm_restart") {
        let loaded = req
            .restart_path
            .and_then(|p| load_warm_state_bundle_for_domain(p, target_ep, &target_coords))
            .or_else(|| {
                req.case_dir
                    .parent()
                    .and_then(|p| load_warm_state_bundle_for_domain(p, target_ep, &target_coords))
                    .filter(|(bundle, _)| {
                        resolve_continuation_start_epoch(
                            req.expected_epochs_s,
                            Some(bundle.valid_t0_epoch_s),
                        )
                        .is_ok()
                    })
            });
        let cont = resolve_continuation_start_epoch(
            req.expected_epochs_s,
            loaded.as_ref().map(|(b, _)| b.valid_t0_epoch_s),
        )?;
        let cell = loaded
            .and_then(|(bundle, _)| find_nearest_warm_cell(&bundle, req.latitude, req.longitude));
        (cell, cont)
    } else {
        (None, None)
    };
    let prep = prepare_colm_case_with_surface(0, req, None, warm_cell, cont_start_ep, None)?;
    run_pre_spinup_stages(&prep)?;
    let resolved = prep
        .resolved
        .lock()
        .map_err(|_| anyhow::anyhow!("Resolved surface mutex poisoned"))?
        .clone();
    with_netcdf_lock(|| {
        patch_restart_soil_state(
            &prep.layout.out(),
            &prep.safe_case,
            resolved.landtype,
            prep.initial_soil,
            &prep.init_mode,
            prep.restart_path.as_deref(),
            Some(&resolved.surface_spec),
            prep.warm_cell.as_ref(),
            resolved.lai_0,
        )
    })?;
    run_colm_stage(&prep)?;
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
    /// Row-major heterogeneous terrain/soil/landtype surface specs matching `grid.spec`.
    pub cell_surfaces: Vec<Option<RegionalCellSurfaceSpec>>,
    /// Provenance of step-0 soil/snow/hydraulic initialization across the domain.
    pub init_diagnostics: ForecastInitDiagnostics,
}

fn find_nearest_warm_cell(
    bundle: &ForecastWarmStateBundle,
    lat: f64,
    lon: f64,
) -> Option<CellWarmStateSnapshot> {
    let mut best: Option<(f64, &CellWarmStateSnapshot)> = None;
    for cell in &bundle.cells {
        let d = (cell.lat - lat).hypot(cell.lon - lon);
        if d <= 0.35 && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, cell));
        }
    }
    best.map(|(_, c)| c.clone())
}

/// Load a rolling `t0_state_snapshot.json` bundle from an explicit file, a run directory,
/// or a parent `runs_dir` archive (selecting the closest prior `T0` within 72 hours).
pub fn load_warm_state_bundle(
    path_or_runs_root: &Path,
    target_t0_epoch_s: Option<i64>,
) -> Option<(ForecastWarmStateBundle, PathBuf)> {
    load_warm_state_bundle_for_domain(path_or_runs_root, target_t0_epoch_s, &[])
}

/// Domain-filtered rolling `t0_state_snapshot.json` loader.
///
/// Scans `<root>/t0_state_snapshot.json`, direct subdirectories (`<root>/*/t0_state_snapshot.json`),
/// and `.warm_states/<domain>/t0_state_snapshot.json`. When `target_coords` is non-empty,
/// candidates with zero cells within `0.35°` of any target coordinate are skipped so a newer run
/// from an unrelated site cannot shadow the matching basin/site warm state.
pub fn load_warm_state_bundle_for_domain(
    path_or_runs_root: &Path,
    target_t0_epoch_s: Option<i64>,
    target_coords: &[(f64, f64)],
) -> Option<(ForecastWarmStateBundle, PathBuf)> {
    let try_read = |p: &Path| -> Option<(ForecastWarmStateBundle, PathBuf)> {
        if !p.is_file() {
            return None;
        }
        let text = std::fs::read_to_string(p).ok()?;
        let parsed: ForecastWarmStateBundle = serde_json::from_str(&text).ok()?;
        if parsed.cells.is_empty()
            || target_t0_epoch_s.is_some_and(|target| {
                !(0..=72 * 3600).contains(&target.saturating_sub(parsed.valid_t0_epoch_s))
            })
            || (!target_coords.is_empty()
                && !target_coords
                    .iter()
                    .any(|&(lat, lon)| find_nearest_warm_cell(&parsed, lat, lon).is_some()))
        {
            return None;
        }
        Some((parsed, p.to_path_buf()))
    };

    if path_or_runs_root.is_file() {
        if path_or_runs_root
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            return try_read(path_or_runs_root);
        }
        return None;
    }

    if path_or_runs_root.is_dir() {
        let mut candidate_paths: Vec<PathBuf> = Vec::new();
        let direct = path_or_runs_root.join("t0_state_snapshot.json");
        if direct.exists() {
            return try_read(&direct);
        }
        if let Ok(entries) = std::fs::read_dir(path_or_runs_root) {
            for entry in entries.flatten() {
                let dir_path = entry.path();
                if !dir_path.is_dir() {
                    continue;
                }
                let name = dir_path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name == ".store" {
                    continue;
                }
                if name == ".warm_states" {
                    if let Ok(sub_entries) = std::fs::read_dir(&dir_path) {
                        for sub in sub_entries.flatten() {
                            let snap = sub.path().join("t0_state_snapshot.json");
                            if snap.is_file() {
                                candidate_paths.push(snap);
                            }
                        }
                    }
                    continue;
                }
                let snap = dir_path.join("t0_state_snapshot.json");
                if snap.is_file() {
                    candidate_paths.push(snap);
                }
            }
        }

        let mut best: Option<((i64, usize, usize), ForecastWarmStateBundle, PathBuf)> = None;
        for candidate in candidate_paths {
            let Some((bundle, path)) = try_read(&candidate) else {
                continue;
            };
            let matched_targets = if target_coords.is_empty() {
                bundle.cells.len()
            } else {
                let m = target_coords
                    .iter()
                    .filter(|&&(tlat, tlon)| {
                        bundle
                            .cells
                            .iter()
                            .any(|cell| (cell.lat - tlat).hypot(cell.lon - tlon) <= 0.35)
                    })
                    .count();
                if m == 0 {
                    continue;
                }
                m
            };
            let rank = (bundle.valid_t0_epoch_s, matched_targets, bundle.cells.len());
            let take = match &best {
                None => true,
                Some((best_rank, _, _)) => rank > *best_rank,
            };
            if take {
                best = Some((rank, bundle, path));
            }
        }
        return best.map(|(_, b, p)| (b, p));
    }
    None
}

fn utc_now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = colm_forcing::civil::civil_from_days(days);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Persist the domain-wide or single-point `T0` land-surface and river storage state
/// into `<run_dir>/t0_state_snapshot.json` for rolling `warm_restart` assimilation.
#[allow(clippy::too_many_arguments)]
pub fn save_t0_warm_state_bundle(
    run_dir: &Path,
    valid_t0_iso: &str,
    valid_t0_epoch_s: i64,
    spatial_mode: &str,
    source_id: &str,
    grid: Option<&crate::region::RegionalHourlyGrid>,
    regional: Option<&RegionalColmOutputs>,
    point_colm: Option<&ColmHourlyOutputs>,
    point_lat_lon: (f64, f64),
    t0_index: usize,
    channel_storage_at_t0: Option<&[f64]>,
) -> Result<PathBuf> {
    std::fs::create_dir_all(run_dir)?;
    let extract_cell = |cell_idx: usize,
                        lat: f64,
                        lon: f64,
                        colm: &ColmHourlyOutputs,
                        soil_class: SoilPhysiographicClass,
                        ch_stor: f64,
                        is_regional: bool|
     -> CellWarmStateSnapshot {
        let len = colm.soil_sat_pct.len().max(1);
        let idx = t0_index.min(len.saturating_sub(1));
        let hyd = colm.soil_hydraulics.unwrap_or_else(|| {
            MaterializedSoilHydraulics::from_soil_class(soil_class, None, None, None, 0.0)
        });
        let mut soil_liq_m3m3 = [0.24_f64; 10];
        let mut soil_temp_c = [15.0_f64; 10];
        for l in 0..10_usize {
            let src_idx = colm_layer_src_idx(l);
            if let Some(v) = colm
                .soil_liq_layers_m3m3
                .get(l)
                .and_then(|row| row.get(idx))
                .copied()
                .filter(|v| v.is_finite())
            {
                soil_liq_m3m3[l] =
                    v.clamp(hyd.theta_r[src_idx] + 0.01, hyd.theta_s[src_idx] * 0.98);
            }
            if let Some(v) = colm
                .soil_temp_layers_c
                .get(l)
                .and_then(|row| row.get(idx))
                .copied()
                .filter(|v| v.is_finite())
            {
                soil_temp_c[l] = v.clamp(-55.0, 55.0);
            }
        }
        let sat_root = colm
            .soil_sat_pct
            .get(idx)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(50.0)
            / 100.0;
        let zwt_m = colm
            .zwt_m
            .get(idx)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or_else(|| (5.0 - 3.6 * sat_root.clamp(0.1, 1.0)).clamp(0.65, 7.5));
        let wa_mm = colm
            .wa_mm
            .get(idx)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or_else(|| derive_equilibrium_aquifer_wa_mm(zwt_m, &hyd, true));
        let t0_restart_nc = colm.metadata.t0_restart_nc.as_deref().and_then(|src_str| {
            let src = Path::new(src_str);
            if !src.is_file() {
                return None;
            }
            let t0_dir = run_dir.join("colm_t0_restart");
            std::fs::create_dir_all(&t0_dir).ok()?;
            let fname = if is_regional {
                format!("cell_{cell_idx:04}_t0_restart.nc")
            } else {
                "point_t0_restart.nc".to_owned()
            };
            let dst = t0_dir.join(fname);
            if src != dst {
                std::fs::copy(src, &dst).ok()?;
            }
            Some(dst.display().to_string())
        });
        CellWarmStateSnapshot {
            cell_idx,
            lat,
            lon,
            soil_liq_m3m3,
            soil_temp_c,
            t_grnd_k: (colm
                .t_grnd_c
                .get(idx)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(soil_temp_c[0])
                + 273.15)
                .clamp(210.0, 335.0),
            zwt_m,
            wa_mm,
            snowdp_m: colm.snowdp_m.get(idx).copied().unwrap_or(0.0).max(0.0),
            scv_mm: colm.scv_mm.get(idx).copied().unwrap_or(0.0).max(0.0),
            channel_storage_m3: ch_stor.max(0.0),
            t0_restart_nc,
        }
    };

    let mut cells = Vec::new();
    if let (Some(g), Some(reg)) = (grid, regional) {
        let nx = g.nx();
        for (cell_idx, out_opt) in reg.cell_outputs.iter().enumerate() {
            if let Some(colm) = out_opt.as_ref() {
                let iy = cell_idx / nx;
                let ix = cell_idx % nx;
                let lat = g.spec.lats[iy];
                let lon = g.spec.lons[ix];
                let soil_class = reg
                    .cell_surfaces
                    .get(cell_idx)
                    .and_then(|s| *s)
                    .map(|s| s.soil_class)
                    .unwrap_or_default();
                let ch_stor = channel_storage_at_t0
                    .and_then(|arr| arr.get(cell_idx).copied())
                    .unwrap_or(0.0);
                cells.push(extract_cell(
                    cell_idx, lat, lon, colm, soil_class, ch_stor, true,
                ));
            }
        }
    } else if let Some(colm) = point_colm {
        let ch_stor = channel_storage_at_t0
            .and_then(|arr| arr.first().copied())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        cells.push(extract_cell(
            0,
            point_lat_lon.0,
            point_lat_lon.1,
            colm,
            SoilPhysiographicClass::TemperateSiltyLoam,
            ch_stor,
            false,
        ));
    }

    let bundle = ForecastWarmStateBundle {
        saved_at_utc: utc_now_iso(),
        valid_t0_iso: valid_t0_iso.to_owned(),
        valid_t0_epoch_s,
        spatial_mode: spatial_mode.to_owned(),
        source_id: source_id.to_owned(),
        cells,
    };
    let out_path = run_dir.join("t0_state_snapshot.json");
    std::fs::write(&out_path, serde_json::to_string_pretty(&bundle)?)?;
    Ok(out_path)
}

#[allow(clippy::too_many_arguments)]
fn aggregate_regional_colm_domain_mean(
    base_case_dir: &Path,
    site_name: &str,
    init_mode: &str,
    surface_source: String,
    resolved_rawdata_path: Option<String>,
    cell_outputs: &[Option<ColmHourlyOutputs>],
    active_weighted: &[(f64, usize)],
    n_steps: usize,
    runtime_ms: u64,
) -> Result<ColmHourlyOutputs> {
    let mean_vec = |get: fn(&ColmHourlyOutputs) -> &[f64]| -> Vec<f64> {
        let mut out = vec![0.0; n_steps];
        for (t, slot) in out.iter_mut().enumerate().take(n_steps) {
            let mut num = 0.0;
            let mut den = 0.0;
            for &(w, idx) in active_weighted {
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
                    for &(w, idx) in active_weighted {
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

    let domain_hydraulics = cell_outputs
        .iter()
        .find_map(|o| o.as_ref().and_then(|c| c.soil_hydraulics));

    Ok(ColmHourlyOutputs {
        metadata: ColmRunMetadata {
            case_dir: base_case_dir.display().to_string(),
            case_name: sanitize_case_name(site_name, sample_meta.landtype),
            runtime_ms,
            landtype: sample_meta.landtype,
            runoff_scheme: sample_meta.runoff_scheme,
            init_mode: init_mode.to_owned(),
            history_files: vec![],
            matched_steps: sample_meta.matched_steps,
            simulation_start_epoch_s: active_weighted
                .iter()
                .filter_map(|&(_, idx)| cell_outputs[idx].as_ref())
                .filter_map(|cell| cell.metadata.simulation_start_epoch_s)
                .max(),
            surface_source,
            rawdata_path: resolved_rawdata_path,
            runtime_path: sample_meta.runtime_path.clone(),
            model_id: sample_meta.model_id.clone(),
            model_revision: sample_meta.model_revision,
            hybrid_enabled: sample_meta.hybrid_enabled,
            applied_parameter_count: sample_meta.applied_parameter_count,
            t0_restart_nc: None,
        },
        soil_hydraulics: domain_hydraulics,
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
        zwt_m: mean_vec(|c| &c.zwt_m),
        wa_mm: mean_vec(|c| &c.wa_mm),
        wdsrf_mm: mean_vec(|c| &c.wdsrf_mm),
        frcsat: mean_vec(|c| &c.frcsat),
        rsur_ie_mm_h: mean_vec(|c| &c.rsur_ie_mm_h),
        rsur_se_mm_h: mean_vec(|c| &c.rsur_se_mm_h),
        forc_snow_mm_h: mean_vec(|c| &c.forc_snow_mm_h),
        fevpg_mm_h: mean_vec(|c| &c.fevpg_mm_h),
        fsno: mean_vec(|c| &c.fsno),
        snowmelt_mm_h: mean_vec(|c| &c.snowmelt_mm_h),
        soil_liq_layers_m3m3: mean_layer_mat(|c| &c.soil_liq_layers_m3m3),
        soil_temp_layers_c: mean_layer_mat(|c| &c.soil_temp_layers_c),
    })
}

fn compute_contiguous_cell_edges(
    centers: &[f64],
    default_step: f64,
    min_bound: f64,
    max_bound: f64,
) -> Result<(Vec<f64>, Vec<f64>)> {
    let n = centers.len();
    ensure!(n > 0, "Regional grid axis cannot be empty");
    let mut edges = Vec::with_capacity(n + 1);
    if n == 1 {
        let half = 0.5 * default_step.max(0.05);
        edges.push((centers[0] - half).clamp(min_bound, max_bound));
        edges.push((centers[0] + half).clamp(min_bound, max_bound));
    } else {
        let first_half = 0.5 * (centers[1] - centers[0]).abs().max(0.01);
        let last_half = 0.5 * (centers[n - 1] - centers[n - 2]).abs().max(0.01);
        edges.push((centers[0] - first_half).clamp(min_bound, max_bound));
        for k in 1..n {
            edges.push((0.5 * (centers[k - 1] + centers[k])).clamp(min_bound, max_bound));
        }
        edges.push((centers[n - 1] + last_half).clamp(min_bound, max_bound));
    }
    for k in 0..n {
        ensure!(
            edges[k + 1] > edges[k],
            "Regional mesh edges must be strictly increasing at index {k} ({} vs {})",
            edges[k],
            edges[k + 1]
        );
    }
    let lows = edges[..n].to_vec();
    let highs = edges[1..].to_vec();
    Ok((lows, highs))
}

fn write_regional_latlon_mesh_nc(
    spec: &crate::region::RegionalGridSpec,
    mesh_nc: &Path,
) -> Result<SpatialBounds> {
    let ny = spec.ny();
    let nx = spec.nx();
    ensure!(
        ny > 0 && nx > 0,
        "Regional grid dimensions must be non-empty"
    );
    let (lat_s, lat_n) = compute_contiguous_cell_edges(&spec.lats, spec.step_deg, -90.0, 90.0)?;
    let (lon_w, lon_e) = compute_contiguous_cell_edges(&spec.lons, spec.step_deg, -180.0, 180.0)?;

    let mut landmask = Vec::with_capacity(ny * nx);
    for iy in 0..ny {
        for ix in 0..nx {
            let active = spec.active_mask.get(iy * nx + ix).copied().unwrap_or(false);
            landmask.push(i32::from(active));
        }
    }

    if let Some(parent) = mesh_nc.parent() {
        std::fs::create_dir_all(parent)?;
    }

    with_netcdf_lock(|| -> Result<()> {
        let mut file = netcdf::create(mesh_nc)
            .with_context(|| format!("cannot create regional mesh NetCDF {}", mesh_nc.display()))?;
        file.add_dimension("nlon", nx)?;
        file.add_dimension("nlat", ny)?;

        for (name, dim, vals) in [
            ("lon_w", "nlon", &lon_w),
            ("lon_e", "nlon", &lon_e),
            ("lat_s", "nlat", &lat_s),
            ("lat_n", "nlat", &lat_n),
        ] {
            let mut v = file.add_variable::<f64>(name, &[dim])?;
            v.put_values(vals, ..)?;
        }

        let mut lm = file.add_variable::<i32>("landmask", &["nlat", "nlon"])?;
        lm.put_values(&landmask, ..)?;
        file.close()?;
        Ok(())
    })?;

    Ok(SpatialBounds {
        south: lat_s[0],
        north: lat_n[ny - 1],
        west: lon_w[0],
        east: lon_e[nx - 1],
    })
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 30,
    }
}

fn next_year_month(year: i32, month: u32) -> (i32, u32) {
    if month >= 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

fn write_regional_gswp3_forcing(
    grid: &crate::region::RegionalHourlyGrid,
    bounds: &SpatialBounds,
    forcing_dir: &Path,
    forcing_nml: &Path,
) -> Result<(Window, f64)> {
    let ny = grid.ny();
    let nx = grid.nx();
    let cells = grid.spec.active_cells();
    ensure!(
        !cells.is_empty(),
        "Regional forcing grid has zero active cells"
    );

    let template_hourly = cells
        .iter()
        .find_map(|&(iy, ix, _, _)| grid.cell_data.get(iy * nx + ix).and_then(|o| o.as_ref()))
        .context("Missing template active cell in RegionalHourlyGrid")?;
    let n_grid = template_hourly.time.len();
    ensure!(
        n_grid >= 2,
        "Regional 2D CoLM forcing requires at least 2 hourly steps, got {n_grid}"
    );

    let first_ep = crate::nc_writer::iso_to_epoch_seconds(&template_hourly.time[0])
        .context("Invalid start timestamp in RegionalHourlyGrid")?;
    let mut grid_epochs = Vec::with_capacity(n_grid);
    for (i, ts) in template_hourly.time.iter().enumerate() {
        grid_epochs.push(
            crate::nc_writer::iso_to_epoch_seconds(ts).unwrap_or(first_ep + (i as i64) * 3600),
        );
    }
    let dt_s = ((grid_epochs[1] - grid_epochs[0]).abs() as f64).clamp(1800.0, 3600.0);

    // Map every (iy, ix) cell (inactive cells mirror nearest active cell to keep 2D grids finite).
    let mut cell_src: Vec<(usize, usize)> = Vec::with_capacity(ny * nx);
    for iy in 0..ny {
        for ix in 0..nx {
            let idx = iy * nx + ix;
            if grid.spec.active_mask[idx] && grid.cell_data[idx].is_some() {
                cell_src.push((iy, ix));
            } else {
                let lat = grid.spec.lats[iy];
                let lon = grid.spec.lons[ix];
                let best = cells
                    .iter()
                    .min_by(|a, b| {
                        let da = (a.2 - lat).hypot(a.3 - lon);
                        let db = (b.2 - lat).hypot(b.3 - lon);
                        da.total_cmp(&db)
                    })
                    .expect("cells validated non-empty");
                cell_src.push((best.0, best.1));
            }
        }
    }

    // Precompute the 8 physical GSWP3 forcing tensors shaped `[t][iy * nx + ix]`.
    let total_pts = n_grid * ny * nx;
    let mut tbot = vec![0.0_f32; total_pts];
    let mut qbot = vec![0.0_f32; total_pts];
    let mut psrf = vec![0.0_f32; total_pts];
    let mut prectmms = vec![0.0_f32; total_pts];
    let mut uwind = vec![0.0_f32; total_pts];
    let mut vwind = vec![0.0_f32; total_pts];
    let mut fsds = vec![0.0_f32; total_pts];
    let mut flds = vec![0.0_f32; total_pts];

    for t in 0..n_grid {
        let base_t = t * ny * nx;
        for iy in 0..ny {
            for ix in 0..nx {
                let dst = base_t + iy * nx + ix;
                let (sy, sx) = cell_src[iy * nx + ix];
                let h = grid.cell_data[sy * nx + sx]
                    .as_ref()
                    .expect("source cell verified present");

                let t_c = h.temperature_2m.get(t).copied().flatten().unwrap_or(15.0);
                let t_dew = h
                    .dew_point_2m
                    .get(t)
                    .copied()
                    .flatten()
                    .unwrap_or(t_c - 5.0);
                let p_hpa = h
                    .surface_pressure
                    .get(t)
                    .copied()
                    .flatten()
                    .unwrap_or(1013.25);
                let pr_mm = h.precipitation.get(t).copied().flatten().unwrap_or(0.0);
                let w_ms = h.wind_speed_10m.get(t).copied().flatten().unwrap_or(2.0);
                let sw = h
                    .shortwave_radiation
                    .get(t)
                    .copied()
                    .flatten()
                    .unwrap_or(0.0);
                let cloud = h.cloud_cover.get(t).copied().flatten().unwrap_or(20.0);

                let step = crate::radiation::calculate_forcing_step(
                    t_c, t_dew, p_hpa, pr_mm, w_ms, sw, cloud,
                );
                let lw = h
                    .longwave_radiation
                    .get(t)
                    .copied()
                    .flatten()
                    .filter(|v| v.is_finite() && *v > 10.0)
                    .map(|v| (v as f32).max(50.0))
                    .unwrap_or(step.lw_down);
                let dir = h.wind_direction_10m.get(t).copied().flatten();
                let (u, v) = crate::nc_writer::decompose_vector_wind(step.wind, dir);

                tbot[dst] = step.t_air;
                qbot[dst] = step.q_air;
                psrf[dst] = step.p_surf;
                prectmms[dst] = step.precip;
                uwind[dst] = u;
                vwind[dst] = v;
                fsds[dst] = step.sw_down;
                flds[dst] = lw;
            }
        }
    }

    let (first_y, first_m, first_d) = civil_from_days(first_ep.div_euclid(86_400));
    let first_sec = first_ep.rem_euclid(86_400) as u32;
    let last_ep = *grid_epochs.last().expect("n_grid >= 2");
    let (last_y, last_m, last_d) = civil_from_days(last_ep.div_euclid(86_400));
    let last_sec = last_ep.rem_euclid(86_400) as u32;
    let (trail_y, trail_m) = next_year_month(last_y, last_m);

    // Build contiguous list of active months plus one trailing month for `upper_record_for` wrap.
    let mut months: Vec<(i32, u32, bool)> = Vec::new();
    let (mut cur_y, mut cur_m) = (first_y, first_m);
    while (cur_y, cur_m) <= (last_y, last_m) {
        months.push((cur_y, cur_m, false));
        (cur_y, cur_m) = next_year_month(cur_y, cur_m);
    }
    months.push((trail_y, trail_m, true));

    const VARS: [(&str, &str, &[f32]); 0] = [];
    let _ = VARS;
    let var_specs: [(&str, &str, &str, &[f32]); 8] = [
        ("TPHWL/GSWP3.TBOT.", "TBOT", "K", &tbot),
        ("TPHWL/GSWP3.QBOT.", "QBOT", "kg/kg", &qbot),
        ("TPHWL/GSWP3.PSRF.", "PSRF", "Pa", &psrf),
        ("Precip/GSWP3.PRECTmms.", "PRECTmms", "kg/m2/s", &prectmms),
        ("Wind/GSWP3.UWIND.", "UWIND", "m/s", &uwind),
        ("Wind/GSWP3.VWIND.", "VWIND", "m/s", &vwind),
        ("Solar/GSWP3.FSDS.", "FSDS", "W/m2", &fsds),
        ("Longwave/GSWP3.FLDS.", "FLDS", "W/m2", &flds),
    ];

    for subdir in ["TPHWL", "Precip", "Wind", "Solar", "Longwave"] {
        std::fs::create_dir_all(forcing_dir.join(subdir))?;
    }

    let nearest_grid_idx = |ep: i64| -> usize {
        let pos = grid_epochs.partition_point(|&g| g <= ep);
        if pos == 0 {
            0
        } else if pos >= n_grid {
            n_grid - 1
        } else if (grid_epochs[pos] - ep).abs() < (ep - grid_epochs[pos - 1]).abs() {
            pos
        } else {
            pos - 1
        }
    };

    for &(my, mm, is_trailing) in &months {
        let n_hours = if is_trailing {
            24usize
        } else {
            days_in_month(my, mm) as usize * 24
        };
        let month_start_ep = days_from_civil(my, mm, 1) * 86_400;
        let time_vals: Vec<f64> = (0..n_hours).map(|h| h as f64).collect();
        let time_units = format!("hours since {my:04}-{mm:02}-01 00:00:00");
        let src_steps: Vec<usize> = (0..n_hours)
            .map(|h| nearest_grid_idx(month_start_ep + (h as i64) * 3600))
            .collect();

        for &(prefix, var_name, units, src_buf) in &var_specs {
            let fname = format!("{prefix}{my:04}-{mm:02}.nc");
            let nc_path = forcing_dir.join(&fname);
            let mut out_buf = Vec::with_capacity(n_hours * ny * nx);
            for &src_t in &src_steps {
                let s = src_t * ny * nx;
                out_buf.extend_from_slice(&src_buf[s..s + ny * nx]);
            }

            with_netcdf_lock(|| -> Result<()> {
                let mut file = netcdf::create(&nc_path).with_context(|| {
                    format!("cannot create GSWP3 forcing NetCDF {}", nc_path.display())
                })?;
                file.add_dimension("time", n_hours)?;
                file.add_dimension("lat", ny)?;
                file.add_dimension("lon", nx)?;

                let mut tvar = file.add_variable::<f64>("time", &["time"])?;
                tvar.put_attribute("units", time_units.as_str())?;
                tvar.put_values(&time_vals, ..)?;

                let mut latv = file.add_variable::<f64>("lat", &["lat"])?;
                latv.put_attribute("units", "degrees_north")?;
                latv.put_values(&grid.spec.lats, ..)?;

                let mut lonv = file.add_variable::<f64>("lon", &["lon"])?;
                lonv.put_attribute("units", "degrees_east")?;
                lonv.put_values(&grid.spec.lons, ..)?;

                let mut v = file.add_variable::<f32>(var_name, &["time", "lat", "lon"])?;
                v.put_attribute("units", units)?;
                v.put_values(&out_buf, ..)?;
                file.close()?;
                Ok(())
            })?;
        }
    }

    if let Some(parent) = forcing_nml.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let fprefix_lines: String = var_specs
        .iter()
        .enumerate()
        .map(|(i, (prefix, _, _, _))| format!("   DEF_forcing%fprefix({}) = '{prefix}'\n", i + 1))
        .collect();
    let forcing_text = format!(
        "&nl_colm_forcing\n\
         \x20  DEF_dir_forcing  = '{}/'\n\
         \x20  DEF_forcing%dataset          = 'GSWP3'\n\
         \x20  DEF_forcing%solarin_all_band = .true.\n\
         \x20  DEF_forcing%HEIGHT_V         = 10.0\n\
         \x20  DEF_forcing%HEIGHT_T         = 2.0\n\
         \x20  DEF_forcing%HEIGHT_Q         = 2.0\n\
         \x20  DEF_forcing%HEIGHT_mode      = 'relative'\n\
         \x20  DEF_forcing%NVAR             = 8\n\
         \x20  DEF_forcing%startyr          = {first_y}\n\
         \x20  DEF_forcing%startmo          = {first_m}\n\
         \x20  DEF_forcing%endyr            = {trail_y}\n\
         \x20  DEF_forcing%endmo            = {trail_m}\n\
         \x20  DEF_forcing%dtime            = 3600 3600 3600 3600 3600 3600 3600 3600\n\
         \x20  DEF_forcing%offset           = 0 0 0 0 0 0 0 0\n\
         \x20  DEF_forcing%nlands           = 1\n\
         \x20  DEF_forcing%leapyear         = .true.\n\
         \x20  DEF_forcing%data2d           = .true.\n\
         \x20  DEF_forcing%hightdim         = .false.\n\
         \x20  DEF_forcing%dim2d            = .false.\n\
         \x20  DEF_forcing%latname          = 'lat'\n\
         \x20  DEF_forcing%lonname          = 'lon'\n\
         \x20  DEF_forcing%groupby          = 'month'\n\
         \x20  DEF_forcing%regional         = .true.\n\
         \x20  DEF_forcing%regbnd           = {:.8} {:.8} {:.8} {:.8}\n\
         \x20  DEF_forcing%has_missing_value = .false.\n\
         {fprefix_lines}\
         \x20  DEF_forcing%vname            = 'TBOT' 'QBOT' 'PSRF' 'PRECTmms' 'UWIND' 'VWIND' 'FSDS' 'FLDS'\n\
         \x20  DEF_forcing%timelog          = 'instant' 'instant' 'instant' 'forward' 'instant' 'instant' 'forward' 'forward'\n\
         \x20  DEF_forcing%tintalgo         = 'linear' 'linear' 'linear' 'nearest' 'linear' 'linear' 'coszen' 'linear'\n\
         /\n",
        forcing_dir.display(),
        bounds.south,
        bounds.north,
        bounds.west,
        bounds.east,
    );
    std::fs::write(forcing_nml, forcing_text)?;

    Ok((
        Window {
            start_year: first_y,
            start_month: first_m,
            start_day: first_d,
            start_sec: first_sec,
            end_year: last_y,
            end_month: last_m,
            end_day: last_d,
            end_sec: last_sec,
        },
        dt_s,
    ))
}

fn read_spatial_history_cells(
    hist_files: &[PathBuf],
    spec: &crate::region::RegionalGridSpec,
) -> Result<Vec<HistSeriesAccumulator>> {
    let active_cells = spec.active_cells();
    let n_active = active_cells.len();
    let mut accs: Vec<HistSeriesAccumulator> = (0..n_active)
        .map(|_| HistSeriesAccumulator::new())
        .collect();

    for path in hist_files {
        let file = netcdf::open(path)
            .with_context(|| format!("failed to open spatial history NetCDF {}", path.display()))?;
        let time_var = file
            .variable("time")
            .with_context(|| format!("spatial history {} lacks 'time'", path.display()))?;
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
        if n_time == 0 {
            continue;
        }
        let mut epochs = Vec::with_capacity(n_time);
        for tv in &time_vals {
            epochs.push(parse_hist_epoch_seconds(*tv, &time_units)?);
        }

        let hist_lats = file
            .variable("lat")
            .with_context(|| format!("spatial history {} lacks 'lat'", path.display()))?
            .get_values::<f64, _>(..)?;
        let hist_lons = file
            .variable("lon")
            .with_context(|| format!("spatial history {} lacks 'lon'", path.display()))?
            .get_values::<f64, _>(..)?;
        let hist_ny = hist_lats.len();
        let hist_nx = hist_lons.len();
        let hist_stride = hist_ny * hist_nx;
        let max_tol = spec.step_deg.max(0.5) * 1.5;

        let mut cell_offsets: Vec<Option<usize>> = Vec::with_capacity(n_active);
        for &(_, _, lat, lon) in &active_cells {
            let hy = hist_lats
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| (*a - lat).abs().total_cmp(&(*b - lat).abs()))
                .filter(|(_, &v)| (v - lat).abs() <= max_tol)
                .map(|(i, _)| i);
            let lon_dist = |a: f64, b: f64| -> f64 {
                let d = (a - b).rem_euclid(360.0);
                d.min(360.0 - d)
            };
            let hx = hist_lons
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| lon_dist(**a, lon).total_cmp(&lon_dist(**b, lon)))
                .filter(|(_, &v)| lon_dist(v, lon) <= max_tol)
                .map(|(i, _)| i);
            cell_offsets.push(match (hy, hx) {
                (Some(y), Some(x)) => Some(y * hist_nx + x),
                _ => None,
            });
        }

        for acc in &mut accs {
            acc.times_epoch_s.extend_from_slice(&epochs);
        }

        let read_scalar = |var_name: &str| -> Vec<Vec<Option<f64>>> {
            let Some(var) = file.variable(var_name) else {
                return vec![vec![None; n_time]; n_active];
            };
            let Ok(vals) = var.get_values::<f64, _>(..) else {
                return vec![vec![None; n_time]; n_active];
            };
            if hist_stride == 0 || vals.len() < n_time * hist_stride {
                return vec![vec![None; n_time]; n_active];
            }
            cell_offsets
                .iter()
                .map(|opt_off| {
                    let Some(off) = *opt_off else {
                        return vec![None; n_time];
                    };
                    (0..n_time)
                        .map(|t| clean_scalar(vals[t * hist_stride + off]))
                        .collect()
                })
                .collect()
        };

        let read_layers = |var_name: &str| -> Vec<Vec<[Option<f64>; 10]>> {
            let Some(var) = file.variable(var_name) else {
                return vec![vec![[None; 10]; n_time]; n_active];
            };
            let dims: Vec<(String, usize)> = var
                .dimensions()
                .iter()
                .map(|d| (d.name(), d.len()))
                .collect();
            let Ok(vals) = var.get_values::<f64, _>(..) else {
                return vec![vec![[None; 10]; n_time]; n_active];
            };
            let n_lev = dims
                .iter()
                .find(|(n, _)| {
                    let l = n.to_ascii_lowercase();
                    l.contains("soil") || l.contains("levsoi")
                })
                .map(|(_, len)| *len)
                .unwrap_or(10)
                .max(1);
            if hist_stride == 0 || vals.len() < n_time * n_lev * hist_stride {
                return vec![vec![[None; 10]; n_time]; n_active];
            }
            let soil_offset = n_lev.saturating_sub(10);
            let active_layers = n_lev.min(10);
            cell_offsets
                .iter()
                .map(|opt_off| {
                    let Some(off) = *opt_off else {
                        return vec![[None; 10]; n_time];
                    };
                    (0..n_time)
                        .map(|t| {
                            let mut layers = [None; 10];
                            for (l, slot) in layers.iter_mut().enumerate().take(active_layers) {
                                let k = soil_offset + l;
                                *slot = clean_scalar(vals[(t * n_lev + k) * hist_stride + off]);
                            }
                            layers
                        })
                        .collect()
                })
                .collect()
        };

        let rsur = read_scalar("f_rsur");
        let rsub = read_scalar("f_rsub");
        let rnof = read_scalar("f_rnof");
        let qinfl = read_scalar("f_qinfl");
        let scv = read_scalar("f_scv");
        let snowdp = read_scalar("f_snowdp");
        let t_grnd = read_scalar("f_t_grnd");
        let lfevpa = read_scalar("f_lfevpa");
        let fsena = read_scalar("f_fsena");
        let rnet = read_scalar("f_rnet");
        let etr = read_scalar("f_etr");
        let zwt = read_scalar("f_zwt");
        let wa = read_scalar("f_wa");
        let wdsrf = read_scalar("f_wdsrf");
        let frcsat = read_scalar("f_frcsat");
        let rsur_ie = read_scalar("f_rsur_ie");
        let rsur_se = read_scalar("f_rsur_se");
        let xy_snow = read_scalar("f_xy_snow");
        let fevpg = read_scalar("f_fevpg");
        let fsno = read_scalar("f_fsno");
        let h2osoi = read_layers("f_h2osoi");
        let t_soisno = read_layers("f_t_soisno");

        for (c, acc) in accs.iter_mut().enumerate() {
            acc.rsur_mm_s.extend_from_slice(&rsur[c]);
            acc.rsub_mm_s.extend_from_slice(&rsub[c]);
            acc.rnof_mm_s.extend_from_slice(&rnof[c]);
            acc.qinfl_mm_s.extend_from_slice(&qinfl[c]);
            acc.scv_mm.extend_from_slice(&scv[c]);
            acc.snowdp_m.extend_from_slice(&snowdp[c]);
            acc.t_grnd_k.extend_from_slice(&t_grnd[c]);
            acc.lfevpa.extend_from_slice(&lfevpa[c]);
            acc.fsena.extend_from_slice(&fsena[c]);
            acc.rnet.extend_from_slice(&rnet[c]);
            acc.etr_mm_s.extend_from_slice(&etr[c]);
            acc.zwt_m.extend_from_slice(&zwt[c]);
            acc.wa_mm.extend_from_slice(&wa[c]);
            acc.wdsrf_mm.extend_from_slice(&wdsrf[c]);
            acc.frcsat.extend_from_slice(&frcsat[c]);
            acc.rsur_ie_mm_s.extend_from_slice(&rsur_ie[c]);
            acc.rsur_se_mm_s.extend_from_slice(&rsur_se[c]);
            acc.xy_snow_mm_s.extend_from_slice(&xy_snow[c]);
            acc.fevpg_mm_s.extend_from_slice(&fevpg[c]);
            acc.fsno.extend_from_slice(&fsno[c]);
            let (surf, root) = h2osoi_surf_and_root_from_layers(&h2osoi[c]);
            acc.h2osoi_surf.extend(surf);
            acc.h2osoi_root.extend(root);
            acc.h2osoi_layers.extend_from_slice(&h2osoi[c]);
            acc.t_soisno_layers.extend_from_slice(&t_soisno[c]);
        }
    }

    Ok(accs)
}

#[allow(clippy::too_many_arguments)]
fn try_run_spatial_colm_2d(
    base_case_dir: &Path,
    site_name: &str,
    grid: &crate::region::RegionalHourlyGrid,
    raw_root: &Path,
    lc_year: i32,
    runoff_scheme: i32,
    expected_epochs_s: &[i64],
    target_t0_epoch_s: Option<i64>,
    cont_start_ep: Option<i64>,
    cont_nwp_idx: usize,
    init_mode: &str,
    physics_overrides: &BTreeMap<String, String>,
    restart_path: Option<&Path>,
    warm_bundle: Option<&(ForecastWarmStateBundle, PathBuf)>,
    sidecar_dir: Option<&Path>,
    model_exec: ColmModelExecOpts<'_>,
    cell_surfaces: &[Option<RegionalCellSurfaceSpec>],
) -> Result<RegionalColmOutputs> {
    let started = Instant::now();
    let ny = grid.ny();
    let nx = grid.nx();
    let active_cells = grid.spec.active_cells();
    let spatial_dir = base_case_dir.join("spatial_2d");
    if spatial_dir.exists() {
        let _ = std::fs::remove_dir_all(&spatial_dir);
    }
    std::fs::create_dir_all(&spatial_dir)?;

    let layout = Layout::new(&spatial_dir);
    std::fs::create_dir_all(layout.out())?;
    let safe_case = sanitize_case_name(&format!("{site_name}_2d"), 1);

    let mesh_nc = spatial_dir.join("mesh.nc");
    let bounds = write_regional_latlon_mesh_nc(&grid.spec, &mesh_nc)?;
    let forcing_dir = spatial_dir.join("forcing");
    let (mut window, dt_s) =
        write_regional_gswp3_forcing(grid, &bounds, &forcing_dir, &layout.forcing_nml())?;

    // Use the same validated boundary as point runs, including a snapshot at the first hour.
    let sim_start_ep = resolve_continuation_start_epoch(expected_epochs_s, cont_start_ep)?;
    if let Some(ce) = sim_start_ep {
        let (cy, cm, cd) = civil_from_days(ce.div_euclid(86_400));
        window.start_year = cy;
        window.start_month = cm;
        window.start_day = cd;
        window.start_sec = ce.rem_euclid(86_400) as u32;
    }

    let run_unused = spatial_dir.join("runtime_unused");
    std::fs::create_dir_all(&run_unused)?;
    let runtime_root = resolve_runtime_dir(model_exec.runtime_dir);
    let norm_overlay = model_exec.model_overlay.map(colm_model::model_overlay);
    let (effective_runtime_dir, runtime_path, hybrid_enabled, process_count) =
        stage_runtime_and_hybrid_paths(
            &spatial_dir,
            runtime_root.as_deref(),
            model_exec.hybrid_assets_root,
            &run_unused,
            norm_overlay.as_ref(),
        )?;

    let dlon = ((bounds.east - bounds.west) / (nx as f64)).max(1.0e-4);
    let dlat = ((bounds.north - bounds.south) / (ny as f64)).max(1.0e-4);
    let start_month_for_patch = window.start_month;
    let spec = SpatialCaseSpec {
        name: safe_case.clone(),
        grid: SpatialGrid::LatLon {
            mesh_file: mesh_nc.display().to_string(),
            dlon,
            dlat,
        },
        window,
        timestep_seconds: dt_s.max(1800.0),
        dirs: Dirs {
            rawdata: format!("{}/", raw_root.display()),
            runtime: format!("{}/", effective_runtime_dir.display()),
            output: format!("{}/", layout.out().display()),
            forcing_namelist: layout.forcing_nml().display().to_string(),
        },
        domain: bounds,
    };

    let mut fields = spatial_fields(&spec);
    upsert_field(&mut fields, "DEF_USE_LCT", Value::Bool(true));
    upsert_field(&mut fields, "DEF_USE_PFT", Value::Bool(false));
    upsert_field(&mut fields, "DEF_USE_PC", Value::Bool(false));
    upsert_field(&mut fields, "DEF_LAI_MONTHLY", Value::Bool(true));
    upsert_field(&mut fields, "DEF_LAI_CHANGE_YEARLY", Value::Bool(false));
    upsert_field(&mut fields, "DEF_LC_YEAR", Value::Int(i64::from(lc_year)));
    upsert_field(
        &mut fields,
        "DEF_LAI_START_YEAR",
        Value::Int(i64::from(lc_year)),
    );
    upsert_field(
        &mut fields,
        "DEF_LAI_END_YEAR",
        Value::Int(i64::from(lc_year)),
    );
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
    upsert_field(
        &mut fields,
        "DEF_WRST_FREQ",
        Value::Str(
            if target_t0_epoch_s.is_some() {
                "HOURLY"
            } else {
                "NONE"
            }
            .to_owned(),
        ),
    );
    upsert_field(&mut fields, "DEF_hist_vars_out_default", Value::Bool(true));
    upsert_field(&mut fields, "DEF_USE_GridRiverLakeFlow", Value::Bool(false));
    upsert_field(&mut fields, "DEF_USE_NITRIF", Value::Bool(false));
    upsert_field(&mut fields, "DEF_USE_FERT", Value::Bool(false));
    upsert_field(&mut fields, "DEF_USE_CNSOYFIXN", Value::Bool(false));
    upsert_field(&mut fields, "DEF_Aerosol_Readin", Value::Bool(false));

    let applied_parameter_count = apply_case_nml_overrides(
        &mut fields,
        norm_overlay.as_ref(),
        physics_overrides,
        process_count,
    );
    upsert_field(&mut fields, "DEF_USE_GridRiverLakeFlow", Value::Bool(false));
    upsert_field(
        &mut fields,
        "DEF_HIST_FREQ",
        Value::Str("HOURLY".to_owned()),
    );

    let req_fields = required(&fields);
    std::fs::write(layout.case_nml(), render_case_nml(&req_fields))?;

    let mksrfdata_bin = resolve_sidecar_binary("mksrfdata-rs", sidecar_dir)?;
    let mkinidata_bin = resolve_sidecar_binary("mkinidata-rs", sidecar_dir)?;
    let colm_bin = resolve_sidecar_binary("colm-rs", sidecar_dir)?;
    let case_str = layout.case_nml().display().to_string();

    run_stage(
        &mksrfdata_bin,
        &[
            &case_str,
            "--grid-kind",
            "latlon",
            "--subgrid",
            "lct",
            "--land-cover",
            "igbp",
        ],
        &spatial_dir,
        "mksrfdata-rs (spatial 2D)",
    )?;
    run_stage(
        &mkinidata_bin,
        &[&case_str, "--subgrid", "lct", "--land-cover", "igbp"],
        &spatial_dir,
        "mkinidata-rs (spatial 2D)",
    )?;

    let init_res = with_netcdf_lock(|| {
        patch_spatial_2d_restart_files(
            &layout.out(),
            &safe_case,
            grid,
            cell_surfaces,
            init_mode,
            restart_path,
            warm_bundle,
            cont_nwp_idx,
            start_month_for_patch,
        )
    })?;

    let hybrid_toml = spatial_dir.join("hybrid.toml");
    let hybrid_str = hybrid_toml.display().to_string();
    let mut colm_args = vec![case_str.as_str(), "--land-cover", "igbp", "--case-outputs"];
    if hybrid_toml.is_file() {
        colm_args.push("--hybrid");
        colm_args.push(hybrid_str.as_str());
    }
    run_stage(&colm_bin, &colm_args, &spatial_dir, "colm-rs (spatial 2D)")?;

    let hist_files = find_history_files(&layout.out(), &safe_case)?;
    let accs = with_netcdf_lock(|| read_spatial_history_cells(&hist_files, &grid.spec))?;
    let hist_file_strings: Vec<String> =
        hist_files.iter().map(|p| p.display().to_string()).collect();
    let rawdata_path = Some(raw_root.display().to_string());
    let runtime_ms = started.elapsed().as_millis() as u64;

    let mut cell_outputs: Vec<Option<ColmHourlyOutputs>> = vec![None; ny * nx];
    let mut active_weighted: Vec<(f64, usize)> = Vec::with_capacity(active_cells.len());
    let mut soil_class_set = std::collections::BTreeSet::new();

    for (&(iy, ix, lat, lon), acc) in active_cells.iter().zip(accs.iter()) {
        let cell_idx = iy * nx + ix;
        let spec_opt = cell_surfaces[cell_idx].as_ref();
        let cell_lt = spec_opt.map(|s| s.landtype).unwrap_or(1);
        let theta_s_root = spec_opt
            .map(|s| depth_weighted_mean(&s.soil_class.soil_table().theta_s, 0.60).max(0.1))
            .unwrap_or(0.45);
        if let Some(s) = spec_opt {
            soil_class_set.insert(s.soil_class.label().to_string());
        }
        let warm_cell = if init_mode.eq_ignore_ascii_case("warm_restart") {
            warm_bundle.and_then(|(b, _)| find_nearest_warm_cell(b, lat, lon))
        } else {
            None
        };
        let out = build_colm_outputs_from_acc(
            acc,
            expected_epochs_s,
            ColmOutputsMetaInput {
                case_dir: spatial_dir.display().to_string(),
                case_name: format!("{safe_case}_{iy}_{ix}"),
                runtime_ms,
                landtype: cell_lt,
                runoff_scheme,
                init_mode: init_mode.to_owned(),
                history_files: hist_file_strings.clone(),
                surface_source: "rawdata_mksrfdata_spatial2d".to_string(),
                rawdata_path: rawdata_path.clone(),
                runtime_path: runtime_path.clone(),
                model_id: model_exec.model_id.map(str::to_owned),
                model_revision: model_exec.model_revision,
                hybrid_enabled,
                applied_parameter_count,
                t0_restart_nc: None,
                theta_s_root,
                soil_hydraulics: spec_opt.and_then(|s| s.soil_hydraulics),
                sim_start_epoch_s: sim_start_ep,
                warm_cell,
            },
        );
        let w = lat.to_radians().cos().abs().max(0.1);
        cell_outputs[cell_idx] = Some(out);
        active_weighted.push((w, cell_idx));
    }

    let domain_mean = aggregate_regional_colm_domain_mean(
        base_case_dir,
        site_name,
        init_mode,
        "rawdata_mksrfdata_spatial2d".to_string(),
        rawdata_path.clone(),
        &cell_outputs,
        &active_weighted,
        expected_epochs_s.len(),
        runtime_ms,
    )?;

    let init_diagnostics = ForecastInitDiagnostics {
        init_mode: init_mode.to_owned(),
        source_kind: init_res.source_kind,
        matched_warm_cells: init_res.matched_warm_cells,
        total_active_cells: active_cells.len(),
        assimilated_4layer_soil: init_res.assimilated_4layer_soil,
        assimilated_snowpack: init_res.assimilated_snowpack,
        hydrated_hydraulic_equilibrium: init_res.hydrated_hydraulic_equilibrium,
        heterogeneous_soil_classes: soil_class_set.into_iter().collect(),
        warm_snapshot_path: init_res.warm_snapshot_path,
        surface_source: Some("rawdata_mksrfdata_spatial2d".to_string()),
        rawdata_path,
    };

    Ok(RegionalColmOutputs {
        domain_mean,
        cell_outputs,
        cell_surfaces: cell_surfaces.to_vec(),
        init_diagnostics,
    })
}

/// Run `mksrfdata-rs -> mkinidata-rs -> colm-rs` across all active cells in `grid`:
/// prefers native 2D spatial `latlon` execution when full CoLM rawdata is present,
/// and automatically falls back to parallel single-column workers otherwise.
#[allow(clippy::too_many_arguments)]
pub fn run_regional_colm(
    base_case_dir: &Path,
    site_name: &str,
    grid: &crate::region::RegionalHourlyGrid,
    landtype: Option<i32>,
    expected_epochs_s: &[i64],
    target_t0_epoch_s: Option<i64>,
    init_mode: &str,
    physics_overrides: &BTreeMap<String, String>,
    restart_path: Option<&Path>,
    sidecar_dir: Option<&Path>,
    rawdata_dir: Option<&Path>,
    model_exec: ColmModelExecOpts<'_>,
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

    let target_t0_epoch = target_t0_epoch_s.or_else(|| {
        let hint = grid
            .cell_data
            .iter()
            .flatten()
            .next()
            .and_then(|h| h.t0_index_hint)
            .unwrap_or(0)
            .min(expected_epochs_s.len().saturating_sub(1));
        expected_epochs_s.get(hint).copied()
    });
    let target_coords: Vec<(f64, f64)> = cells.iter().map(|&(_, _, lat, lon)| (lat, lon)).collect();
    validate_explicit_restart_path(init_mode, restart_path, target_t0_epoch, &target_coords)?;
    let warm_bundle = if init_mode.eq_ignore_ascii_case("warm_restart") {
        restart_path
            .and_then(|p| load_warm_state_bundle_for_domain(p, target_t0_epoch, &target_coords))
            .or_else(|| {
                base_case_dir.parent().and_then(|p| {
                    load_warm_state_bundle_for_domain(p, target_t0_epoch, &target_coords).filter(
                        |(bundle, _)| {
                            resolve_continuation_start_epoch(
                                expected_epochs_s,
                                Some(bundle.valid_t0_epoch_s),
                            )
                            .is_ok()
                        },
                    )
                })
            })
    } else {
        None
    };
    let cont_start_ep = if init_mode.eq_ignore_ascii_case("warm_restart") {
        resolve_continuation_start_epoch(
            expected_epochs_s,
            warm_bundle.as_ref().map(|(b, _)| b.valid_t0_epoch_s),
        )?
    } else {
        None
    };
    let cont_nwp_idx = cont_start_ep
        .and_then(|ce| expected_epochs_s.iter().position(|&ep| ep >= ce - 900))
        .unwrap_or(0);

    let cache_base = cache_base_for_case_dir(base_case_dir);
    let mut cell_surfaces = derive_regional_cell_surface_specs(grid, landtype);

    if landtype.is_none() {
        if let Some(raw_root) = resolve_rawdata_dir(rawdata_dir) {
            let sim_year = expected_epochs_s
                .first()
                .map(|&ep| civil_from_days(ep.div_euclid(86_400)).0)
                .unwrap_or(2026);
            let runoff_scheme = resolve_runoff_scheme(model_exec.model_overlay, physics_overrides);
            if let Some(lc_year) =
                has_full_spatial_rawdata(&raw_root, &grid.spec, sim_year, runoff_scheme)
            {
                match try_run_spatial_colm_2d(
                    base_case_dir,
                    site_name,
                    grid,
                    &raw_root,
                    lc_year,
                    runoff_scheme,
                    expected_epochs_s,
                    target_t0_epoch,
                    cont_start_ep,
                    cont_nwp_idx,
                    init_mode,
                    physics_overrides,
                    restart_path,
                    warm_bundle.as_ref(),
                    sidecar_dir,
                    model_exec,
                    &cell_surfaces,
                ) {
                    Ok(out) => return Ok(out),
                    Err(err) => {
                        eprintln!(
                            "[!] Spatial 2D CoLM-rs fallback to parallel cell solver: {err:#}"
                        );
                    }
                }
            }
        }
    }

    let mut matched_warm_cells = 0usize;
    let mut assimilated_4layer_soil = false;
    let mut assimilated_snowpack = false;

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
        let cell_soil = initial_soil_profile_at(hourly, cont_nwp_idx);
        if cell_soil.theta_100_289cm.is_some() || cell_soil.theta_0_7cm.is_some() {
            assimilated_4layer_soil = !init_mode.eq_ignore_ascii_case("cold_start");
        }
        if cell_soil.snow_depth_m.unwrap_or(0.0) >= 0.01 {
            assimilated_snowpack = true;
        }
        let surface_spec = cell_surfaces[cell_idx];
        let warm_cell = warm_bundle
            .as_ref()
            .and_then(|(b, _)| find_nearest_warm_cell(b, lat, lon));
        if warm_cell.is_some() {
            matched_warm_cells += 1;
        }
        let cell_name = format!("{site_name}_{iy}_{ix}");
        let prep = prepare_colm_case_with_surface(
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
                target_t0_epoch_s: target_t0_epoch,
                init_mode,
                physics_overrides,
                initial_soil: Some(cell_soil),
                restart_path,
                sidecar_dir,
                rawdata_dir,
                model_exec,
            },
            surface_spec,
            warm_cell,
            cont_start_ep,
            Some(&cache_base),
        )
        .with_context(|| format!("CoLM-rs failed on regional cell index {cell_idx}"))?;
        prepared.push(prep);
    }

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(6)
        .clamp(4, 12)
        .min(prepared.len());

    // Phase 2 (parallel subprocess workers): mksrfdata-rs -> mkinidata-rs
    run_parallel_cell_stages(&prepared, worker_count, run_pre_spinup_stages)?;

    // Phase 3 (calling thread): read back resolved srfdata metadata & patch initial state
    let mut soil_class_set = std::collections::BTreeSet::new();
    let mut any_rawdata_surface = false;
    let mut resolved_rawdata_path: Option<String> = None;
    for prep in &prepared {
        let resolved = prep
            .resolved
            .lock()
            .map_err(|_| anyhow::anyhow!("Resolved surface mutex poisoned"))?
            .clone();
        cell_surfaces[prep.cell_idx] = Some(resolved.surface_spec);
        soil_class_set.insert(resolved.surface_spec.soil_class.label().to_string());
        if resolved.surface_source == "rawdata_mksrfdata" {
            any_rawdata_surface = true;
            if resolved_rawdata_path.is_none() {
                resolved_rawdata_path = resolved.rawdata_path.clone();
            }
        }
        with_netcdf_lock(|| {
            patch_restart_soil_state(
                &prep.layout.out(),
                &prep.safe_case,
                resolved.landtype,
                prep.initial_soil,
                &prep.init_mode,
                prep.restart_path.as_deref(),
                Some(&resolved.surface_spec),
                prep.warm_cell.as_ref(),
                resolved.lai_0,
            )
        })
        .with_context(|| format!("CoLM-rs failed on regional cell index {}", prep.cell_idx))?;
    }

    let surface_source = if any_rawdata_surface {
        "rawdata_mksrfdata".to_string()
    } else {
        "terrain_climate_fallback".to_string()
    };

    let has_explicit_nc_restart = restart_path.is_some_and(|p| {
        !p.as_os_str().is_empty()
            && !is_forecast_runs_archive_dir(p)
            && !p.to_string_lossy().to_ascii_lowercase().ends_with(".json")
    });
    let source_kind = if matched_warm_cells > 0 {
        "warm_bundle_json".to_string()
    } else if init_mode.eq_ignore_ascii_case("warm_restart") && has_explicit_nc_restart {
        "external_colm_restart_nc".to_string()
    } else if !init_mode.eq_ignore_ascii_case("cold_start") {
        "nwp_4layer_equilibrium".to_string()
    } else {
        "cold_start_neutral".to_string()
    };

    let init_diagnostics = ForecastInitDiagnostics {
        init_mode: init_mode.to_owned(),
        source_kind,
        matched_warm_cells,
        total_active_cells: cells.len(),
        assimilated_4layer_soil,
        assimilated_snowpack,
        hydrated_hydraulic_equilibrium: !init_mode.eq_ignore_ascii_case("cold_start"),
        heterogeneous_soil_classes: soil_class_set.into_iter().collect(),
        warm_snapshot_path: warm_bundle.map(|(_, p)| p.display().to_string()),
        surface_source: Some(surface_source.clone()),
        rawdata_path: resolved_rawdata_path.clone(),
    };

    // Phase 4 (parallel subprocess workers): colm-rs main land-surface solver
    run_parallel_cell_stages(&prepared, worker_count, run_colm_stage)?;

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

    let domain_mean = aggregate_regional_colm_domain_mean(
        base_case_dir,
        site_name,
        init_mode,
        surface_source,
        resolved_rawdata_path,
        &cell_outputs,
        &active_weighted,
        expected_epochs_s.len(),
        started.elapsed().as_millis() as u64,
    )?;

    Ok(RegionalColmOutputs {
        domain_mean,
        cell_outputs,
        cell_surfaces,
        init_diagnostics,
    })
}

/// Forecast forcing uses 2m/10m NWP screen-level meteorology, which CoLM treats
/// as relative above displacement height / roughness rather than fixed FLUXNET
/// tower absolute height. Kept local to `colm-forecast` so `colm-forcing`'s
/// FLUXNET/PLUMBER2 defaults remain untouched.
pub(crate) fn patch_nwp_forcing_height_mode_relative(forcing_nml_text: &str) -> String {
    let replacement = "   DEF_forcing%HEIGHT_mode      = 'relative'";
    let mut lines: Vec<String> = Vec::new();
    let mut replaced = false;
    for line in forcing_nml_text.lines() {
        let trimmed = line.trim();
        let is_height_mode = trimmed
            .to_ascii_lowercase()
            .starts_with("def_forcing%height_mode")
            && trimmed
                .as_bytes()
                .get("def_forcing%height_mode".len())
                .is_none_or(|b| b.is_ascii_whitespace() || *b == b'=');
        if is_height_mode {
            if !replaced {
                lines.push(replacement.to_string());
                replaced = true;
            }
            continue;
        }
        if !replaced && trimmed == "/" {
            lines.push(replacement.to_string());
            replaced = true;
        }
        lines.push(line.to_string());
    }
    if !replaced {
        lines.push(replacement.to_string());
    }
    let mut out = lines.join("\n");
    if forcing_nml_text.ends_with('\n') || !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::HourlyData;
    use crate::nc_writer::write_point_forcing_nc;

    static NETCDF_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn explicit_restart_directory_cannot_bypass_rejected_manifest() {
        let tmp =
            std::env::temp_dir().join(format!("colm_manifest_authority_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("colm_t0_restart")).unwrap();
        let native = tmp.join("colm_t0_restart/t0_restart.nc");
        std::fs::write(&native, b"native candidate").unwrap();
        let manifest = tmp.join("t0_state_snapshot.json");
        let bundle = ForecastWarmStateBundle {
            saved_at_utc: String::new(),
            valid_t0_iso: String::new(),
            valid_t0_epoch_s: 1000000,
            spatial_mode: "point".into(),
            source_id: "test".into(),
            cells: vec![CellWarmStateSnapshot {
                cell_idx: 0,
                lat: 23.0,
                lon: 113.0,
                soil_liq_m3m3: [0.3; 10],
                soil_temp_c: [20.0; 10],
                t_grnd_k: 293.15,
                zwt_m: 1.0,
                wa_mm: 100.0,
                snowdp_m: 0.0,
                scv_mm: 0.0,
                channel_storage_m3: 0.0,
                t0_restart_nc: Some(native.display().to_string()),
            }],
        };
        std::fs::write(&manifest, serde_json::to_vec(&bundle).unwrap()).unwrap();
        for (target, coords) in [
            (999999, [(23.0, 113.0)]),
            (1000000 + 73 * 3600, [(23.0, 113.0)]),
            (1000000, [(40.0, 116.0)]),
        ] {
            for path in [&manifest, &tmp] {
                assert!(
                    validate_explicit_restart_path(
                        "warm_restart",
                        Some(path),
                        Some(target),
                        &coords
                    )
                    .is_err(),
                    "invalid manifest must reject {}",
                    path.display()
                );
            }
        }
        assert!(validate_explicit_restart_path(
            "warm_restart",
            Some(&tmp),
            Some(1000000),
            &[(23.0, 113.0)]
        )
        .is_ok());
        std::fs::remove_file(manifest).unwrap();
        assert!(validate_explicit_restart_path(
            "warm_restart",
            Some(&tmp),
            Some(999999),
            &[(40.0, 116.0)]
        )
        .is_ok());
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn warm_continuation_preserves_state_time_and_rejects_uncovered_snapshots() {
        let epochs = [0, 3600, 7200, 10800];
        assert_eq!(
            resolve_continuation_start_epoch(&epochs, None).unwrap(),
            None
        );
        assert_eq!(
            resolve_continuation_start_epoch(&epochs, Some(0)).unwrap(),
            Some(0)
        );
        assert_eq!(
            resolve_continuation_start_epoch(&epochs, Some(7200)).unwrap(),
            Some(7200)
        );
        for invalid in [-3600, 3599, 10800, 14400] {
            assert!(resolve_continuation_start_epoch(&epochs, Some(invalid)).is_err());
        }
        assert!(resolve_continuation_start_epoch(&[], Some(0)).is_err());
        assert!(resolve_continuation_start_epoch(&[0], Some(0)).is_err());
    }

    #[test]
    fn warm_continuation_does_not_assign_future_flux_to_its_initial_state() {
        assert_eq!(
            align_nearest_window(
                &[7200, 10800],
                &[Some(2.0), Some(3.0)],
                &[0, 3600, 7200, 10800],
                Some(3600),
                false,
                None,
                1.0,
                0.0,
                0.0,
            ),
            vec![0.0, 0.0, 2.0, 3.0],
        );
        assert_eq!(
            align_nearest_window(
                &[7200, 10800],
                &[Some(0.3), Some(0.4)],
                &[3600, 7200, 10800],
                Some(3600),
                true,
                Some(0.2),
                1.0,
                0.0,
                0.0,
            ),
            vec![0.2, 0.3, 0.4],
        );
    }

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
            landtype: Some(10),
            forcing_nc: &forc_nc,
            expected_epochs_s: &expected_epochs,
            target_t0_epoch_s: None,
            init_mode: "warm_spinup",
            physics_overrides: &overrides,
            initial_soil: Some(initial_soil),
            restart_path: None,
            sidecar_dir: None,
            rawdata_dir: None,
            model_exec: ColmModelExecOpts::default(),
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
            landtype: Some(10),
            forcing_nc: &forc_nc,
            expected_epochs_s: &expected_epochs,
            target_t0_epoch_s: None,
            init_mode: "warm_spinup",
            physics_overrides: &overrides,
            initial_soil: Some(initial_soil),
            restart_path: None,
            sidecar_dir: None,
            rawdata_dir: None,
            model_exec: ColmModelExecOpts::default(),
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
            landtype: Some(12),
            forcing_nc: &forc_nc,
            expected_epochs_s: &expected_epochs,
            target_t0_epoch_s: None,
            init_mode: "warm_restart",
            physics_overrides: &overrides,
            initial_soil: Some(initial_soil_profile(&hourly)),
            restart_path: Some(&ext_nc),
            sidecar_dir: None,
            rawdata_dir: None,
            model_exec: ColmModelExecOpts::default(),
        })
        .expect("warm_restart CoLM run should succeed");

        let peak_sat = outputs.soil_sat_pct.iter().copied().fold(0.0_f64, f64::max);
        assert!(
            peak_sat > 78.0,
            "external wet restart hydration must carry elevated soil saturation into colm-rs, got peak_sat={peak_sat}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn warm_state_bundle_roundtrips_and_hydrates_4_soil_layers_and_hydraulics() {
        let prof = InitialSoilProfile {
            theta_0_7cm: Some(0.32),
            theta_7_28cm: Some(0.30),
            theta_28_100cm: Some(0.28),
            theta_100_289cm: Some(0.35),
            temp_0_7cm_c: Some(21.0),
            temp_7_28cm_c: Some(20.5),
            temp_28_100cm_c: Some(19.0),
            temp_100_289cm_c: Some(17.5),
            t2m_c: Some(22.0),
            snow_depth_m: Some(0.08),
            precip_0_mm_h: Some(1.5),
            rh_0_pct: Some(85.0),
        };
        let (t_k, wliq, _wice) = compute_initial_soil_layers_for_class(
            Some(prof),
            "warm_spinup",
            SoilPhysiographicClass::SubtropicalRedClayLoam,
        );
        assert!((t_k[8] - (17.5 + 273.15)).abs() < 0.01);
        let test_hyd = MaterializedSoilHydraulics::from_soil_class(
            SoilPhysiographicClass::SubtropicalRedClayLoam,
            None,
            None,
            None,
            0.0,
        );
        let (smp, hk) = derive_vgm_smp_and_hk(&t_k, &wliq, &test_hyd);
        assert!(smp.iter().all(|v| v.is_finite() && *v <= -10.0));
        assert!(hk.iter().all(|v| v.is_finite() && *v > 0.0));

        let (nl, dz5, z5, fsno) = compute_snow_5layer_profile(0.08, 16.8);
        assert_eq!(nl, -3);
        assert!((dz5.iter().sum::<f64>() - 0.08).abs() < 1e-6);
        assert!(z5[4] < 0.0 && z5[3] < z5[4] && z5[2] < z5[3]);
        assert!(fsno > 0.5 && fsno <= 1.0);

        let tmp = std::env::temp_dir().join(format!("colm_warm_bundle_rt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let p = tmp.join("run_001");
        let colm = ColmHourlyOutputs {
            metadata: ColmRunMetadata {
                case_dir: p.display().to_string(),
                case_name: "test".to_owned(),
                runtime_ms: 10,
                landtype: 2,
                runoff_scheme: 3,
                init_mode: "warm_spinup".to_owned(),
                history_files: vec![],
                matched_steps: 2,
                simulation_start_epoch_s: None,
                surface_source: "terrain_climate_fallback".to_owned(),
                rawdata_path: None,
                runtime_path: None,
                model_id: None,
                model_revision: None,
                hybrid_enabled: false,
                applied_parameter_count: 0,
                t0_restart_nc: None,
            },
            soil_hydraulics: Some(test_hyd),
            rsur_mm_h: vec![0.1, 0.2],
            rsub_mm_h: vec![0.05, 0.05],
            rnof_mm_h: vec![0.15, 0.25],
            qinfl_mm_h: vec![0.2, 0.2],
            h2osoi_surf_m3m3: vec![0.32, 0.33],
            h2osoi_root_m3m3: vec![0.30, 0.31],
            soil_sat_pct: vec![65.0, 66.0],
            scv_mm: vec![0.0, 0.0],
            snowdp_m: vec![0.0, 0.0],
            t_grnd_c: vec![21.0, 21.5],
            lfevpa_w_m2: vec![50.0, 60.0],
            fsena_w_m2: vec![10.0, 12.0],
            rnet_w_m2: vec![200.0, 220.0],
            etr_mm_h: vec![0.05, 0.06],
            zwt_m: vec![1.6, 1.55],
            wa_mm: vec![4900.0, 4920.0],
            wdsrf_mm: vec![0.0, 0.0],
            frcsat: vec![0.12, 0.14],
            rsur_ie_mm_h: vec![0.02, 0.04],
            rsur_se_mm_h: vec![0.08, 0.16],
            forc_snow_mm_h: vec![0.0, 0.0],
            fevpg_mm_h: vec![0.01, 0.01],
            fsno: vec![0.0, 0.0],
            snowmelt_mm_h: vec![0.0, 0.0],
            soil_liq_layers_m3m3: vec![vec![0.31, 0.32]; 10],
            soil_temp_layers_c: vec![vec![20.0, 20.2]; 10],
        };
        let saved = save_t0_warm_state_bundle(
            &p,
            "2026-11-15T00:00",
            1794700800,
            "watershed",
            "ecmwf_ifs_official",
            None,
            None,
            Some(&colm),
            (23.13, 113.26),
            0,
            Some(&[123456.0]),
        )
        .unwrap();
        assert!(saved.is_file());
        let (loaded, loaded_path) = load_warm_state_bundle(&tmp, Some(1794704400)).unwrap();
        assert_eq!(loaded_path, saved);
        assert_eq!(loaded.cells.len(), 1);
        assert_eq!(loaded.cells[0].channel_storage_m3, 123456.0);
        assert!((loaded.cells[0].soil_liq_m3m3[0] - 0.31).abs() < 1e-6);
        assert!(
            load_warm_state_bundle_for_domain(&saved, Some(1794704400), &[(39.9, 116.4)]).is_none()
        );
        assert!(load_warm_state_bundle_for_domain(
            &saved,
            Some(1794700800 - 1),
            &[(23.13, 113.26)]
        )
        .is_none());
        assert!(load_warm_state_bundle_for_domain(
            &saved,
            Some(1794700800 + 73 * 3600),
            &[(23.13, 113.26)]
        )
        .is_none());

        // Newer snapshot from an unrelated site (Sichuan 30.5N, 103.5E) plus .warm_states entry
        // must not shadow an earlier snapshot matching (23.13N, 113.26E) or target coordinate filtering.
        let other_dir = tmp.join("other_site");
        save_t0_warm_state_bundle(
            &other_dir,
            "2026-11-15T06:00",
            1794722400,
            "point",
            "ecmwf_ifs_official",
            None,
            None,
            Some(&colm),
            (30.50, 103.50),
            0,
            None,
        )
        .unwrap();
        let warm_states_site = tmp.join(".warm_states").join("site_gz");
        let saved_gz_ws = save_t0_warm_state_bundle(
            &warm_states_site,
            "2026-11-15T05:00",
            1794718800,
            "point",
            "ecmwf_ifs_official",
            None,
            None,
            Some(&colm),
            (23.13, 113.26),
            0,
            None,
        )
        .unwrap();
        let (domain_loaded, domain_path) =
            load_warm_state_bundle_for_domain(&tmp, Some(1794726000), &[(23.13, 113.26)])
                .expect("domain-filtered warm bundle should ignore newer unrelated site");
        assert_eq!(domain_path, saved_gz_ws);
        assert_eq!(domain_loaded.valid_t0_epoch_s, 1794718800);
        assert!(
            load_warm_state_bundle_for_domain(&tmp, Some(1794726000), &[(-10.0, 45.0)]).is_none()
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn write_nc_1x1_i32(path: &Path, var_name: &str, value: i32) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        let mut f = netcdf::create(path).expect("create nc");
        f.add_dimension("lat", 1).expect("lat dim");
        f.add_dimension("lon", 1).expect("lon dim");
        f.add_variable::<i32>(var_name, &["lat", "lon"])
            .expect("add var")
            .put_values(&[value], ..)
            .expect("put val");
    }

    fn write_nc_1x1_f64_multi(path: &Path, vars: &[(&str, f64)]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        let mut f = netcdf::create(path).expect("create nc");
        f.add_dimension("lat", 1).expect("lat dim");
        f.add_dimension("lon", 1).expect("lon dim");
        for &(name, val) in vars {
            f.add_variable::<f64>(name, &["lat", "lon"])
                .expect("add var")
                .put_values(&[val], ..)
                .expect("put val");
        }
    }

    #[test]
    fn single_point_colm_reads_igbp_and_soil_from_real_rawdata_directory() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if resolve_sidecar_binary("colm-rs", None).is_err()
            || resolve_sidecar_binary("mksrfdata-rs", None).is_err()
            || resolve_sidecar_binary("mkinidata-rs", None).is_err()
        {
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "colm_forecast_real_rawdata_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let raw = tmp.join("rawdata");
        std::fs::create_dir_all(&raw).expect("create rawdata");

        let lat = 89.998_f64;
        let lon = -179.998_f64;

        // 1. MODIS landtypes (2020) -> IGBP 4 (Deciduous Broadleaf Forest)
        write_nc_1x1_i32(
            &raw.join("landtypes/landtype-igbp-modis-2020.nc"),
            "landtype",
            4,
        );

        // 2. 5x5 plant_15s tile at RG_90_-180_85_-175.MOD2020.nc
        let plant_tile = tile_5x5_mod_path(&raw.join("plant_15s"), 2020, lat, lon);
        assert_eq!(
            plant_tile.file_name().and_then(|s| s.to_str()),
            Some("RG_90_-180_85_-175.MOD2020.nc")
        );
        if let Some(parent) = plant_tile.parent() {
            std::fs::create_dir_all(parent).expect("mkdir plant_15s");
        }
        {
            let mut f = netcdf::create(&plant_tile).expect("create plant_15s");
            f.add_dimension("time", 12).expect("time");
            f.add_dimension("lat", 1).expect("lat");
            f.add_dimension("lon", 1).expect("lon");
            let lai = [0.4, 0.4, 0.8, 1.8, 3.0, 4.1, 4.5, 4.0, 2.9, 1.5, 0.7, 0.4];
            let sai = [0.6_f64; 12];
            f.add_variable::<f64>("MONTHLY_LC_LAI", &["time", "lat", "lon"])
                .expect("lai var")
                .put_values(&lai, ..)
                .expect("put lai");
            f.add_variable::<f64>("MONTHLY_LC_SAI", &["time", "lat", "lon"])
                .expect("sai var")
                .put_values(&sai, ..)
                .expect("put sai");
            f.add_variable::<f64>("HTOP", &["lat", "lon"])
                .expect("htop var")
                .put_values(&[21.5_f64], ..)
                .expect("put htop");
        }

        // 3. 24 8-layer soil parameter files + soiltexture
        let tbl = SoilPhysiographicClass::SubtropicalRedClayLoam.soil_table();
        let soil_specs: Vec<(&str, &str, Vec<f64>)> = vec![
            (
                "vf_quartz_mineral_s.nc",
                "vf_quartz_mineral_s_l",
                tbl.vf_quartz[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "vf_gravels_s.nc",
                "vf_gravels_s_l",
                tbl.vf_gravels[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "vf_sand_s.nc",
                "vf_sand_s_l",
                tbl.vf_sand[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            ("vf_clay_s.nc", "vf_clay_s_l", tbl.vf_clay[..8].to_vec()),
            (
                "vf_om_s.nc",
                "vf_om_s_l",
                tbl.vf_om[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "wf_gravels_s.nc",
                "wf_gravels_s_l",
                tbl.wf_gravels[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "wf_sand_s.nc",
                "wf_sand_s_l",
                tbl.wf_sand[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            ("wf_clay_s.nc", "wf_clay_s_l", tbl.wf_clay[..8].to_vec()),
            ("wf_om_s.nc", "wf_om_s_l", tbl.wf_om[..8].to_vec()),
            (
                "OM_density_s.nc",
                "OM_density_s_l",
                tbl.om_density[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            ("BD_all_s.nc", "BD_all_s_l", tbl.bd_all[..8].to_vec()),
            ("theta_s.nc", "theta_s_l", tbl.theta_s[..8].to_vec()),
            (
                "k_s.nc",
                "k_s_l",
                tbl.k_s_cm_day[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            ("csol.nc", "csol_l", tbl.csol[..8].to_vec()),
            (
                "tksatu.nc",
                "tksatu_l",
                tbl.tksatu[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "tksatf.nc",
                "tksatf_l",
                tbl.tksatf[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "tkdry.nc",
                "tkdry_l",
                tbl.tkdry[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "k_solids.nc",
                "k_solids_l",
                tbl.k_solids[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "psi_s.nc",
                "psi_s_l",
                tbl.psi_s_cm[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "lambda.nc",
                "lambda_l",
                tbl.lambda[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            ("VGM_theta_r.nc", "VGM_theta_r_l", tbl.theta_r[..8].to_vec()),
            (
                "VGM_alpha.nc",
                "VGM_alpha_l",
                tbl.alpha_vgm_cm[..8].to_vec(),
            ),
            (
                "VGM_L.nc",
                "VGM_L_l",
                tbl.l_vgm[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
            (
                "VGM_n.nc",
                "VGM_n_l",
                tbl.n_vgm[..8].iter().map(|&v| f64::from(v)).collect(),
            ),
        ];
        for (fname, prefix, vals) in soil_specs {
            let owned: Vec<(String, f64)> = (1..=8)
                .map(|l| (format!("{prefix}{l}"), vals[l - 1]))
                .collect();
            let refs: Vec<(&str, f64)> = owned.iter().map(|(k, v)| (k.as_str(), *v)).collect();
            write_nc_1x1_f64_multi(&raw.join("soil").join(fname), &refs);
        }
        write_nc_1x1_i32(
            &raw.join("soil/soiltexture_0cm-60cm_mean.nc"),
            "soiltexture",
            9,
        );

        // 4. Topography, lake depth, soil brightness
        write_nc_1x1_f64_multi(
            &raw.join("topography.nc"),
            &[("elevation", 280.0), ("elvstd", 18.0), ("slope", 0.02)],
        );
        write_nc_1x1_f64_multi(&raw.join("lake_depth.nc"), &[("lake_depth", 2.0)]);
        write_nc_1x1_i32(&raw.join("soil_brightness.nc"), "soil_brightness", 4);

        // 5. Run a 2026 storm simulation with landtype: None against 2020 rawdata
        let mut times = Vec::new();
        let mut expected_epochs = Vec::new();
        let base_epoch = iso_to_epoch_seconds("2026-07-10T00:00").expect("epoch");
        let hours = 24usize;
        for h in 0..hours {
            times.push(format!("2026-07-10T{:02}:00", h % 24));
            expected_epochs.push(base_epoch + (h as i64) * 3600);
        }
        let precip: Vec<Option<f64>> = (0..hours)
            .map(|h| Some(if (8..=13).contains(&h) { 12.0 } else { 0.0 }))
            .collect();
        let hourly = HourlyData {
            time: times,
            temperature_2m: vec![Some(14.0); hours],
            dew_point_2m: vec![Some(12.0); hours],
            surface_pressure: vec![Some(980.0); hours],
            precipitation: precip,
            wind_speed_10m: vec![Some(3.5); hours],
            shortwave_radiation: vec![Some(320.0); hours],
            cloud_cover: vec![Some(55.0); hours],
            soil_moisture_0_to_7cm: vec![Some(0.30); hours],
            soil_temperature_0_to_7cm: vec![Some(13.0); hours],
            elevation_m: Some(280.0),
            ..Default::default()
        };

        let forc_nc = tmp.join("forcing.nc");
        write_point_forcing_nc(&hourly, lat as f32, lon as f32, &forc_nc).expect("write forcing");
        let case_dir = tmp.join("case_rawdata");
        let overrides = BTreeMap::new();
        let outputs = run_single_point_colm(&ColmRunRequest {
            case_dir: &case_dir,
            site_name: "TestRawdata",
            latitude: lat,
            longitude: lon,
            elevation_m: hourly.elevation_m,
            landtype: None,
            forcing_nc: &forc_nc,
            expected_epochs_s: &expected_epochs,
            target_t0_epoch_s: None,
            init_mode: "warm_spinup",
            physics_overrides: &overrides,
            initial_soil: Some(initial_soil_profile(&hourly)),
            restart_path: None,
            sidecar_dir: None,
            rawdata_dir: Some(&raw),
            model_exec: ColmModelExecOpts::default(),
        })
        .expect("single point CoLM run with real rawdata must succeed");

        assert_eq!(outputs.metadata.landtype, 4);
        assert_eq!(outputs.metadata.surface_source, "rawdata_mksrfdata");
        assert_eq!(
            outputs.metadata.rawdata_path.as_deref(),
            Some(raw.to_string_lossy().as_ref())
        );
        assert!(outputs.metadata.matched_steps >= 22);
        let cache_dir = tmp.join("srfdata_cache");
        assert!(
            std::fs::read_dir(&cache_dir)
                .map(|rd| rd
                    .flatten()
                    .any(|e| e.path().extension().and_then(|s| s.to_str()) == Some("nc")))
                .unwrap_or(false),
            "expected cached srfdata .nc inside {}",
            cache_dir.display()
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn patch_nwp_forcing_height_mode_relative_sets_relative_and_supports_vector_wind() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("colm-forecast-hmode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let hourly = HourlyData {
            time: vec![
                "2026-07-15T00:00".to_string(),
                "2026-07-15T01:00".to_string(),
                "2026-07-15T02:00".to_string(),
            ],
            temperature_2m: vec![Some(25.0); 3],
            dew_point_2m: vec![Some(20.0); 3],
            surface_pressure: vec![Some(1010.0); 3],
            precipitation: vec![Some(1.0); 3],
            wind_speed_10m: vec![Some(4.0); 3],
            wind_direction_10m: vec![Some(90.0), Some(180.0), Some(270.0)],
            shortwave_radiation: vec![Some(300.0); 3],
            cloud_cover: vec![Some(40.0); 3],
            ..Default::default()
        };
        let nc_path = tmp.join("vec_forcing.nc");
        write_point_forcing_nc(&hourly, 23.1, 113.2, &nc_path).unwrap();
        let met = summarize(&nc_path).unwrap();
        let rendered = render_forcing_nml(&ForcingSpec {
            dir: format!("{}/", tmp.display()),
            file: "vec_forcing.nc".to_string(),
            met,
        });
        assert!(!rendered.contains("DEF_forcing%HEIGHT_mode"));
        assert!(rendered.contains("'Wind_E' 'Wind_N'"));

        let patched = patch_nwp_forcing_height_mode_relative(&rendered);
        let parsed = colm_namelist::parse(&patched).expect("patched forcing.nml parses");
        assert_eq!(
            colm_runtime::physics::observation_height_mode(&parsed).unwrap(),
            colm_core::ObservationHeightMode::RelativeToCanopy
        );
        // Idempotent when HEIGHT_mode is already present as 'absolute'
        let abs_case = patched.replace("'relative'", "'absolute'");
        let repatched = patch_nwp_forcing_height_mode_relative(&abs_case);
        let reparsed = colm_namelist::parse(&repatched).expect("repatched forcing.nml parses");
        assert_eq!(
            colm_runtime::physics::observation_height_mode(&reparsed).unwrap(),
            colm_core::ObservationHeightMode::RelativeToCanopy
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn frozen_revision_overlay_and_runtime_dir_materialize_end_to_end() {
        let tmp =
            std::env::temp_dir().join(format!("colm-forecast-overlay-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let rt_dir = tmp.join("Runtime");
        let assets_dir = tmp.join("rev_assets");
        let case_dir = tmp.join("case_overlay");
        std::fs::create_dir_all(rt_dir.join("soil")).unwrap();
        std::fs::create_dir_all(rt_dir.join("Watertable")).unwrap();
        std::fs::create_dir_all(assets_dir.join("hybrid")).unwrap();
        std::fs::create_dir_all(&case_dir).unwrap();

        let original_soil_nml = "&nl_soil\n   DEF_SOIL_PARAMS_SCALE = 1.0\n/\n";
        std::fs::write(rt_dir.join("soil/soil_params.nml"), original_soil_nml).unwrap();
        std::fs::write(assets_dir.join("hybrid/model.onnx"), b"fake-onnx").unwrap();

        let mut overlay = colm_model::Overlay::default();
        overlay
            .physics
            .insert("DEF_Runoff_SCHEME".to_string(), "3".to_string());
        overlay
            .parameters
            .push(colm_model::ParameterOverrideRecord {
                parameter_id: "p_lcc_htop0".to_string(),
                raw_key: "DEF_LC_HTOP0".to_string(),
                scope_instance: colm_model::ParameterScopeInstance {
                    kind: "land-cover-class".to_string(),
                    scheme: Some("IGBP".to_string()),
                    index: Some(4),
                    type_name: None,
                    process_file: None,
                },
                value: "18.5".to_string(),
                expected_old_value: None,
                unit: Some("m".to_string()),
            });
        overlay
            .parameters
            .push(colm_model::ParameterOverrideRecord {
                parameter_id: "p_proc".to_string(),
                raw_key: "DEF_SOIL_PARAMS_SCALE".to_string(),
                scope_instance: colm_model::ParameterScopeInstance {
                    kind: "process-file".to_string(),
                    scheme: None,
                    index: None,
                    type_name: None,
                    process_file: Some("soil/soil_params.nml".to_string()),
                },
                value: "1.45".to_string(),
                expected_old_value: None,
                unit: None,
            });
        overlay.hybrid = Some(colm_model::HybridBundle {
            config: "[models.test_slot]\npath = \"hybrid/model.onnx\"\n".to_string(),
            assets: vec![colm_model::Asset {
                relative_path: "hybrid/model.onnx".to_string(),
                sha256: "0".repeat(64),
            }],
        });

        let resolved_rt = resolve_runtime_dir(Some(&rt_dir)).expect("runtime dir resolves");
        let layout = Layout::new(&case_dir);
        let ctx = PreparedSurfaceContext {
            case_dir: case_dir.clone(),
            lat: 23.1,
            lon: 113.2,
            elev_m: 30.0,
            safe_case: "OverlayTest".to_string(),
            site_nc: layout.site_nc(),
            case_nml: layout.case_nml(),
            forcing_nml: layout.forcing_nml(),
            out_dir: layout.out(),
            raw_unused: case_dir.join("raw_unused"),
            run_unused: case_dir.join("run_unused"),
            runtime_root: Some(resolved_rt),
            model_overlay: Some(overlay),
            hybrid_assets_root: Some(assets_dir),
            start_year: 2026,
            start_month: 7,
            start_day: 15,
            start_sec: 0,
            end_year: 2026,
            end_month: 7,
            end_day: 16,
            end_sec: 0,
            step_seconds: 3600.0,
            greenwich: true,
            fallback_spec: derive_point_surface_spec(23.1, 113.2, Some(30.0), None, None, Some(12)),
            explicit_landtype: Some(12),
            rawdata_root: None,
            caps: RawdataCapabilities::default(),
            physics_overrides: BTreeMap::new(),
            write_wrst: false,
        };
        std::fs::create_dir_all(&ctx.raw_unused).unwrap();
        std::fs::create_dir_all(&ctx.run_unused).unwrap();
        std::fs::write(&ctx.forcing_nml, "&nl_colm_forcing\n/\n").unwrap();

        let summary = write_case_surface_inputs(&ctx, false).expect("materialize overlay");
        assert!(summary.hybrid_enabled);
        assert_eq!(summary.applied_parameter_count, 2);
        let case_nml_text = std::fs::read_to_string(&ctx.case_nml).unwrap();
        assert!(case_nml_text.contains("DEF_dir_runtime"));
        assert!(case_nml_text.contains("runtime_overlay"));
        assert!(case_nml_text.contains(&colm_case::land_cover::override_path("DEF_LC_HTOP0", 4)));
        assert!(case_nml_text.contains("18.5"));
        assert!(case_dir.join("hybrid.toml").is_file());
        assert!(case_dir.join("hybrid/model.onnx").is_file());
        // Source Runtime must remain untouched while overlay copy has new value
        assert_eq!(
            std::fs::read_to_string(rt_dir.join("soil/soil_params.nml")).unwrap(),
            original_soil_nml
        );
        let mutated_proc =
            std::fs::read_to_string(case_dir.join("runtime_overlay/soil/soil_params.nml")).unwrap();
        assert!(mutated_proc.contains("1.45"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn read_materialized_srfdata_info_extracts_8layer_hydraulics_and_patch_weighted_morph() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("colm_srf_8lay_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let srf = tmp.join("srfdata.nc");
        {
            let mut f = netcdf::create(&srf).unwrap();
            f.add_dimension("soil_layers", 8).unwrap();
            f.add_dimension("patch", 2).unwrap();
            f.add_dimension("month", 12).unwrap();
            f.add_dimension("single", 1).unwrap();
            f.add_variable::<i32>("IGBP_classification", &["single"])
                .unwrap()
                .put_values(&[4], ..)
                .unwrap();
            f.add_variable::<f64>("LAI_monthly", &["month"])
                .unwrap()
                .put_values(&[2.2_f64; 12], ..)
                .unwrap();
            f.add_variable::<i32>("soil_texture", &["single"])
                .unwrap()
                .put_values(&[6], ..)
                .unwrap();
            f.add_variable::<f64>("patchfrac", &["patch"])
                .unwrap()
                .put_values(&[0.75, 0.25], ..)
                .unwrap();
            f.add_variable::<i32>("patchclass", &["patch"])
                .unwrap()
                .put_values(&[4, 13], ..)
                .unwrap();
            f.add_variable::<i32>("patchtype", &["patch"])
                .unwrap()
                .put_values(&[0, 1], ..)
                .unwrap();
            f.add_variable::<f64>("elevation", &["patch"])
                .unwrap()
                .put_values(&[120.0, 80.0], ..)
                .unwrap();
            f.add_variable::<f64>("elvstd", &["patch"])
                .unwrap()
                .put_values(&[20.0, 10.0], ..)
                .unwrap();
            f.add_variable::<f64>("sloperatio", &["patch"])
                .unwrap()
                .put_values(&[0.08, 0.04], ..)
                .unwrap();

            let fill_2d = |f: &mut netcdf::FileMut, name: &str, p0: f64, p1: f64| {
                let mut vals = Vec::with_capacity(16);
                for s in 0..8 {
                    vals.push(p0 + 0.001 * s as f64);
                    vals.push(p1 + 0.001 * s as f64);
                }
                f.add_variable::<f64>(name, &["soil_layers", "patch"])
                    .unwrap()
                    .put_values(&vals, ..)
                    .unwrap();
            };
            fill_2d(&mut f, "soil_theta_s", 0.46, 0.42);
            fill_2d(&mut f, "soil_theta_r", 0.08, 0.06);
            fill_2d(&mut f, "soil_alpha_vgm", 0.020, 0.030);
            fill_2d(&mut f, "soil_n_vgm", 1.35, 1.45);
            fill_2d(&mut f, "soil_L_vgm", -0.5, -0.5);
            fill_2d(&mut f, "soil_psi_s", -25.0, -18.0);
            fill_2d(&mut f, "soil_lambda", 0.25, 0.30);
            fill_2d(&mut f, "soil_k_s", 40.0, 80.0);
            fill_2d(&mut f, "soil_BD_all", 1320.0, 1400.0);
        }

        let info = read_materialized_srfdata_info(&srf, 7).unwrap();
        let hyd = info.soil_hydraulics.expect("8-layer hydraulics");
        assert!((hyd.theta_s[0] - 0.45).abs() < 1e-6);
        assert!((hyd.theta_s[1] - 0.451).abs() < 1e-6);
        assert!((hyd.bd_all_kg_m3[0] - 1340.0).abs() < 1e-6);
        assert!((hyd.urban_fraction - 0.25).abs() < 1e-6);
        assert!((hyd.sloperatio.unwrap() - 0.07).abs() < 1e-6);
        assert!((hyd.elvstd_m.unwrap() - 17.5).abs() < 1e-6);
        assert!(info.theta_s_root.unwrap() > 0.44);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn cold_start_leaves_mkinidata_restart_unpatched() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("colm_cold_noop_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let case = "ColdCase";
        let rst_dir = tmp.join(case).join("restart").join("2026-196-00000");
        std::fs::create_dir_all(&rst_dir).unwrap();
        let rst = rst_dir.join(format!("{case}_restart_2026-196-00000_lc2020_p1.nc"));
        {
            let mut f = netcdf::create(&rst).unwrap();
            f.add_dimension("soilsno", 10).unwrap();
            f.add_dimension("patch", 1).unwrap();
            f.add_variable::<f64>("t_soisno", &["soilsno", "patch"])
                .unwrap()
                .put_values(&[285.0; 10], ..)
                .unwrap();
            f.add_variable::<f64>("wliq_soisno", &["soilsno", "patch"])
                .unwrap()
                .put_values(&[12.34; 10], ..)
                .unwrap();
            f.add_variable::<f64>("wice_soisno", &["soilsno", "patch"])
                .unwrap()
                .put_values(&[0.0; 10], ..)
                .unwrap();
        }
        let prof = InitialSoilProfile {
            theta_0_7cm: Some(0.48),
            theta_7_28cm: Some(0.46),
            theta_28_100cm: Some(0.44),
            theta_100_289cm: Some(0.42),
            temp_0_7cm_c: Some(25.0),
            temp_7_28cm_c: Some(24.0),
            temp_28_100cm_c: Some(22.0),
            temp_100_289cm_c: Some(20.0),
            t2m_c: Some(26.0),
            snow_depth_m: Some(0.0),
            precip_0_mm_h: Some(0.0),
            rh_0_pct: Some(70.0),
        };
        patch_restart_soil_state(
            &tmp,
            case,
            4,
            Some(prof),
            "cold_start",
            None,
            None,
            None,
            2.0,
        )
        .unwrap();

        let f = netcdf::open(&rst).unwrap();
        let t_vals = f
            .variable("t_soisno")
            .unwrap()
            .get_values::<f64, _>(..)
            .unwrap();
        let w_vals = f
            .variable("wliq_soisno")
            .unwrap()
            .get_values::<f64, _>(..)
            .unwrap();
        assert!((t_vals[0] - 285.0).abs() < 1e-9);
        assert!((w_vals[0] - 12.34).abs() < 1e-9);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn restart_archive_keeps_exact_start_when_future_periodic_exists() {
        let tmp = std::env::temp_dir().join(format!("colm_exact_restart_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("restart");
        let start = "2026-196-10800";
        let future = "2026-196-14400";
        for (date, bytes) in [
            (start, b"exact T0".as_slice()),
            (future, b"future T0+1h".as_slice()),
        ] {
            std::fs::create_dir_all(root.join(date)).unwrap();
            std::fs::write(root.join(date).join("case_restart_2026.nc"), bytes).unwrap();
        }
        let epoch = parse_restart_cdate_epoch_s(start).unwrap();
        let archived = archive_restart_at_epoch(&root, start, epoch, &tmp.join("archive")).unwrap();
        assert_eq!(std::fs::read(archived).unwrap(), b"exact T0");
        assert!(root.join(start).is_dir());
        // A nearby state cannot be archived under an exact T0 label.
        std::fs::create_dir_all(root.join(future)).unwrap();
        std::fs::write(root.join(future).join("case_restart_2026.nc"), b"future").unwrap();
        assert!(
            archive_restart_at_epoch(&root, start, epoch + 1800, &tmp.join("absent")).is_none()
        );
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn target_t0_archives_native_restart_and_warm_restart_copies_losslessly() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if resolve_sidecar_binary("colm-rs", None).is_err()
            || resolve_sidecar_binary("mksrfdata-rs", None).is_err()
            || resolve_sidecar_binary("mkinidata-rs", None).is_err()
        {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("colm_t0_arch_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let hourly = HourlyData {
            time: vec![
                "2026-07-15T00:00".into(),
                "2026-07-15T01:00".into(),
                "2026-07-15T02:00".into(),
                "2026-07-15T03:00".into(),
                "2026-07-15T04:00".into(),
                "2026-07-15T05:00".into(),
                "2026-07-15T06:00".into(),
            ],
            temperature_2m: vec![Some(24.0); 7],
            dew_point_2m: vec![Some(19.0); 7],
            precipitation: vec![
                Some(0.0),
                Some(1.0),
                Some(3.0),
                Some(2.0),
                Some(0.0),
                Some(0.0),
                Some(0.0),
            ],
            shortwave_radiation: vec![Some(200.0); 7],
            wind_speed_10m: vec![Some(8.0); 7],
            wind_direction_10m: vec![Some(180.0); 7],
            surface_pressure: vec![Some(1012.0); 7],
            soil_moisture_0_to_7cm: vec![Some(0.32); 7],
            soil_moisture_7_to_28cm: vec![Some(0.31); 7],
            soil_moisture_28_to_100cm: vec![Some(0.30); 7],
            soil_moisture_100_to_289cm: vec![Some(0.29); 7],
            soil_temperature_0_to_7cm: vec![Some(23.0); 7],
            soil_temperature_7_to_28cm: vec![Some(22.0); 7],
            soil_temperature_28_to_100cm: vec![Some(20.5); 7],
            soil_temperature_100_to_289cm: vec![Some(19.0); 7],
            snow_depth: vec![Some(0.0); 7],
            t0_index_hint: Some(3),
            elevation_m: Some(25.0),
            ..Default::default()
        };
        let epochs = epochs_from_hourly(&hourly);
        let forc_nc = tmp.join("forc1.nc");
        write_point_forcing_nc(&hourly, 23.1, 113.3, &forc_nc).unwrap();

        let case1 = tmp.join("case1");
        let out1 = run_single_point_colm(&ColmRunRequest {
            case_dir: &case1,
            site_name: "T0Arch1",
            latitude: 23.1,
            longitude: 113.3,
            elevation_m: Some(25.0),
            landtype: Some(2),
            forcing_nc: &forc_nc,
            expected_epochs_s: &epochs,
            target_t0_epoch_s: Some(epochs[3]),
            init_mode: "warm_spinup",
            physics_overrides: &BTreeMap::new(),
            initial_soil: Some(initial_soil_profile(&hourly)),
            restart_path: None,
            sidecar_dir: None,
            rawdata_dir: Some(Path::new("/__nonexistent_rawdata__")),
            model_exec: ColmModelExecOpts::default(),
        })
        .unwrap();

        let archived = out1
            .metadata
            .t0_restart_nc
            .as_deref()
            .expect("t0_restart.nc should be archived");
        assert!(Path::new(archived).is_file());
        assert_eq!(out1.zwt_m.len(), 7);
        assert_eq!(out1.wdsrf_mm.len(), 7);
        assert_eq!(out1.frcsat.len(), 7);
        assert_eq!(out1.snowmelt_mm_h.len(), 7);

        // Ensure bundle saving copies t0_restart_nc, point channel storage (#7), and rejects future lookup
        let bundle_dir = tmp.join("bundle1");
        save_t0_warm_state_bundle(
            &bundle_dir,
            &hourly.time[3],
            epochs[3],
            "point",
            "test",
            None,
            None,
            Some(&out1),
            (23.1, 113.3),
            3,
            Some(&[456.7]),
        )
        .unwrap();
        assert!(
            load_warm_state_bundle_for_domain(&tmp, Some(epochs[2]), &[(23.1, 113.3)]).is_none(),
            "future warm snapshot at epochs[3] must not match earlier target epochs[2]"
        );
        let (loaded_bundle, _) =
            load_warm_state_bundle(&tmp, Some(epochs[4])).expect("reload bundle");
        assert!((loaded_bundle.cells[0].channel_storage_m3 - 456.7).abs() < 1e-6);
        assert!(loaded_bundle.cells[0]
            .t0_restart_nc
            .as_deref()
            .is_some_and(|p| Path::new(p).is_file()));

        let case2 = tmp.join("case2");
        let out2 = run_single_point_colm(&ColmRunRequest {
            case_dir: &case2,
            site_name: "T0Arch2",
            latitude: 23.1,
            longitude: 113.3,
            elevation_m: Some(25.0),
            landtype: Some(2),
            forcing_nc: &forc_nc,
            expected_epochs_s: &epochs,
            target_t0_epoch_s: Some(epochs[3]),
            init_mode: "warm_restart",
            physics_overrides: &BTreeMap::new(),
            initial_soil: Some(initial_soil_profile(&hourly)),
            restart_path: Some(&bundle_dir),
            sidecar_dir: None,
            rawdata_dir: Some(Path::new("/__nonexistent_rawdata__")),
            model_exec: ColmModelExecOpts::default(),
        })
        .unwrap();
        // Continuation starts at epochs[3] (03:00..06:00) so earlier history steps 00:00..02:00 are not re-run.
        assert!(
            out2.metadata.matched_steps > 0 && out2.metadata.matched_steps <= 4,
            "expected continuation matched_steps in 1..=4, got {}",
            out2.metadata.matched_steps
        );
        assert_eq!(out2.metadata.simulation_start_epoch_s, Some(epochs[3]));
        assert!(out2.rnof_mm_h[..=3].iter().all(|&v| v == 0.0));
        assert!(out2
            .metadata
            .t0_restart_nc
            .as_deref()
            .is_some_and(|p| Path::new(p).is_file()));
        {
            let original = netcdf::open(archived).unwrap();
            let repeated = netcdf::open(out2.metadata.t0_restart_nc.as_ref().unwrap()).unwrap();
            for name in ["t_soisno", "wliq_soisno", "wa", "zwt", "tleaf", "scv"] {
                let before = original
                    .variable(name)
                    .unwrap()
                    .get_values::<f64, _>(..)
                    .unwrap();
                let after = repeated
                    .variable(name)
                    .unwrap()
                    .get_values::<f64, _>(..)
                    .unwrap();
                assert_eq!(
                    before, after,
                    "same T0 must preserve native state variable {name}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn spatial_2d_restart_patching_honors_warm_restart_and_cold_start() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp =
            std::env::temp_dir().join(format!("colm-forecast-2d-patch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let bbox = crate::region::BoundingBox::validated(23.0, 113.0, 23.5, 113.5).unwrap();
        let spec = crate::region::RegionalGridSpec::build(
            crate::region::SpatialDomainKind::Bbox,
            bbox,
            Some(0.25),
            None,
        )
        .unwrap();
        let ny = spec.ny();
        let nx = spec.nx();
        let n_cells = ny * nx;
        let times = vec![
            "2026-07-15T00:00".to_string(),
            "2026-07-15T01:00".to_string(),
            "2026-07-15T02:00".to_string(),
            "2026-07-15T03:00".to_string(),
        ];
        let mut cell_data = Vec::with_capacity(n_cells);
        for _ in 0..n_cells {
            cell_data.push(Some(HourlyData {
                time: times.clone(),
                temperature_2m: vec![Some(25.0); 4],
                dew_point_2m: vec![Some(20.0); 4],
                precipitation: vec![Some(0.0); 4],
                surface_pressure: vec![Some(1010.0); 4],
                wind_speed_10m: vec![Some(2.0); 4],
                shortwave_radiation: vec![Some(100.0); 4],
                soil_moisture_0_to_7cm: vec![Some(0.28); 4],
                soil_moisture_7_to_28cm: vec![Some(0.28); 4],
                soil_moisture_28_to_100cm: vec![Some(0.28); 4],
                soil_moisture_100_to_289cm: vec![Some(0.28); 4],
                soil_temperature_0_to_7cm: vec![Some(24.0); 4],
                soil_temperature_7_to_28cm: vec![Some(23.0); 4],
                soil_temperature_28_to_100cm: vec![Some(22.0); 4],
                soil_temperature_100_to_289cm: vec![Some(21.0); 4],
                snow_depth: vec![Some(0.0); 4],
                ..Default::default()
            }));
        }
        let grid = crate::region::RegionalHourlyGrid {
            spec: spec.clone(),
            cell_data,
            ensemble_members: Vec::new(),
        };
        let cell_surfaces = derive_regional_cell_surface_specs(&grid, None);

        let safe_case = "SpatialPatchTest_2d";
        let out_dir = tmp.join("out");
        let const_dir = out_dir.join(safe_case).join("restart").join("const");
        let t_dir = out_dir
            .join(safe_case)
            .join("restart")
            .join("2026-196-00000");
        std::fs::create_dir_all(&const_dir).unwrap();
        std::fs::create_dir_all(&t_dir).unwrap();

        let const_nc = const_dir.join(format!("{safe_case}_restart_const_lc2020.nc"));
        {
            let mut f = netcdf::create(&const_nc).unwrap();
            f.add_dimension("patch", 2).unwrap();
            f.add_variable::<f64>("patchlatr", &["patch"])
                .unwrap()
                .put_values(&[23.0_f64.to_radians(), 23.25_f64.to_radians()], ..)
                .unwrap();
            f.add_variable::<f64>("patchlonr", &["patch"])
                .unwrap()
                .put_values(&[113.0_f64.to_radians(), 113.25_f64.to_radians()], ..)
                .unwrap();
            f.add_variable::<i32>("patchtype", &["patch"])
                .unwrap()
                .put_values(&[0_i32, 0_i32], ..)
                .unwrap();
            f.close().unwrap();
        }
        let time_nc = t_dir.join(format!("{safe_case}_restart_2026-196-00000_lc2020.nc"));
        let create_dummy_time_nc = || {
            let mut f = netcdf::create(&time_nc).unwrap();
            f.add_dimension("soilsno", 10).unwrap();
            f.add_dimension("patch", 2).unwrap();
            f.add_variable::<f64>("t_soisno", &["soilsno", "patch"])
                .unwrap()
                .put_values(&[275.0_f64; 20], ..)
                .unwrap();
            f.add_variable::<f64>("wliq_soisno", &["soilsno", "patch"])
                .unwrap()
                .put_values(&[1.0_f64; 20], ..)
                .unwrap();
            f.add_variable::<f64>("wice_soisno", &["soilsno", "patch"])
                .unwrap()
                .put_values(&[0.0_f64; 20], ..)
                .unwrap();
            f.add_variable::<f64>("zwt", &["patch"])
                .unwrap()
                .put_values(&[4.0_f64; 2], ..)
                .unwrap();
            f.add_variable::<f64>("wa", &["patch"])
                .unwrap()
                .put_values(&[-500.0_f64; 2], ..)
                .unwrap();
            f.add_variable::<f64>("t_grnd", &["patch"])
                .unwrap()
                .put_values(&[275.0_f64; 2], ..)
                .unwrap();
            f.close().unwrap();
        };
        create_dummy_time_nc();

        // 1. cold_start leaves 2D restart untouched
        let cold_res = patch_spatial_2d_restart_files(
            &out_dir,
            safe_case,
            &grid,
            &cell_surfaces,
            "cold_start",
            None,
            None,
            0,
            7,
        )
        .unwrap();
        assert_eq!(cold_res.source_kind, "cold_start_neutral");
        {
            let f = netcdf::open(&time_nc).unwrap();
            let zwt = f.variable("zwt").unwrap().get_values::<f64, _>(..).unwrap();
            assert!((zwt[0] - 4.0).abs() < 1e-6);
        }

        let spinup_res = patch_spatial_2d_restart_files(
            &out_dir,
            safe_case,
            &grid,
            &cell_surfaces,
            "warm_spinup",
            None,
            None,
            0,
            7,
        )
        .unwrap();
        assert_eq!(spinup_res.source_kind, "spatial_2d_nwp_assimilated");
        assert!(spinup_res.assimilated_4layer_soil);
        {
            let f = netcdf::open(&time_nc).unwrap();
            let temperatures = f
                .variable("t_soisno")
                .unwrap()
                .get_values::<f64, _>(..)
                .unwrap();
            assert!(temperatures.iter().all(|&t| t > 290.0));
            let water = f
                .variable("wliq_soisno")
                .unwrap()
                .get_values::<f64, _>(..)
                .unwrap();
            assert!((water[0] / (DZ_SOIL_10[0] * 1000.0) - 0.28).abs() < 1e-6);
        }
        create_dummy_time_nc();

        // 2. warm_restart with bundle hydrates patches per coordinate
        let warm_bundle = ForecastWarmStateBundle {
            saved_at_utc: "2026-07-15T01:00:00Z".to_string(),
            valid_t0_iso: "2026-07-15T01:00".to_string(),
            valid_t0_epoch_s: 1784077200,
            spatial_mode: "region".to_string(),
            source_id: "ecmwf_ifs025".to_string(),
            cells: vec![CellWarmStateSnapshot {
                cell_idx: 0,
                lat: 23.0,
                lon: 113.0,
                soil_liq_m3m3: [0.36; 10],
                soil_temp_c: [26.0; 10],
                t_grnd_k: 299.15,
                zwt_m: 0.95,
                wa_mm: -120.0,
                snowdp_m: 0.0,
                scv_mm: 0.0,
                channel_storage_m3: 100.0,
                t0_restart_nc: None,
            }],
        };
        let warm_snap_path = tmp.join("snap.json");
        let warm_res = patch_spatial_2d_restart_files(
            &out_dir,
            safe_case,
            &grid,
            &cell_surfaces,
            "warm_restart",
            None,
            Some(&(warm_bundle, warm_snap_path)),
            0,
            7,
        )
        .unwrap();
        assert_eq!(warm_res.source_kind, "warm_bundle_json");
        assert!(warm_res.matched_warm_cells >= 1);
        {
            let f = netcdf::open(&time_nc).unwrap();
            let zwt = f.variable("zwt").unwrap().get_values::<f64, _>(..).unwrap();
            assert!((zwt[0] - 0.95).abs() < 1e-6);
        }

        // 3. Explicit missing restart_path fails validation rather than silent fallback
        let err = validate_explicit_restart_path(
            "warm_restart",
            Some(&tmp.join("does_not_exist.nc")),
            Some(1784077200),
            &[(23.0, 113.0)],
        );
        assert!(err.is_err());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn spatial_2d_mesh_and_gswp3_forcing_pass_colm_srfdata_and_forcing_validators() {
        let _nc_guard = NETCDF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "colm-forecast-spatial2d-val-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let bbox = crate::region::BoundingBox::validated(23.0, 113.0, 23.5, 113.5).unwrap();
        let polygon = vec![[23.0, 113.0], [23.5, 113.0], [23.5, 113.5], [23.0, 113.35]];
        let spec = crate::region::RegionalGridSpec::build(
            crate::region::SpatialDomainKind::Watershed,
            bbox,
            Some(0.25),
            Some(polygon),
        )
        .unwrap();
        let ny = spec.ny();
        let nx = spec.nx();
        assert!(ny >= 2 && nx >= 2);
        assert!(spec.active_mask.iter().any(|&a| a));

        let times = vec![
            "2026-10-31T21:00".to_string(),
            "2026-10-31T22:00".to_string(),
            "2026-10-31T23:00".to_string(),
            "2026-11-01T00:00".to_string(),
            "2026-11-01T01:00".to_string(),
            "2026-11-01T02:00".to_string(),
            "2026-11-01T03:00".to_string(),
        ];
        let n_t = times.len();
        let base_hourly = crate::client::HourlyData {
            time: times,
            temperature_2m: vec![Some(22.0); n_t],
            dew_point_2m: vec![Some(16.0); n_t],
            surface_pressure: vec![Some(1010.0); n_t],
            precipitation: vec![Some(12.0); n_t],
            wind_speed_10m: vec![Some(5.0); n_t],
            wind_direction_10m: vec![Some(135.0); n_t],
            shortwave_radiation: vec![Some(200.0); n_t],
            cloud_cover: vec![Some(50.0); n_t],
            ..Default::default()
        };
        let active_series = vec![base_hourly; spec.active_count()];
        let grid =
            crate::region::RegionalHourlyGrid::from_active_series(spec.clone(), active_series)
                .unwrap();

        let mesh_nc = tmp.join("mesh.nc");
        let bounds = write_regional_latlon_mesh_nc(&spec, &mesh_nc).unwrap();
        {
            let mf = netcdf::open(&mesh_nc).unwrap();
            assert_eq!(mf.dimension("nlon").unwrap().len(), nx);
            assert_eq!(mf.dimension("nlat").unwrap().len(), ny);
            let lon_w = mf
                .variable("lon_w")
                .unwrap()
                .get_values::<f64, _>(..)
                .unwrap();
            let lon_e = mf
                .variable("lon_e")
                .unwrap()
                .get_values::<f64, _>(..)
                .unwrap();
            let lat_s = mf
                .variable("lat_s")
                .unwrap()
                .get_values::<f64, _>(..)
                .unwrap();
            let lat_n = mf
                .variable("lat_n")
                .unwrap()
                .get_values::<f64, _>(..)
                .unwrap();
            let landmask = mf
                .variable("landmask")
                .unwrap()
                .get_values::<i32, _>(..)
                .unwrap();
            assert_eq!(landmask.len(), ny * nx);
            for i in 0..nx.saturating_sub(1) {
                assert_eq!(lon_e[i], lon_w[i + 1]);
            }
            for i in 0..ny.saturating_sub(1) {
                assert_eq!(lat_n[i], lat_s[i + 1]);
            }
            let expected_mask: Vec<i32> = spec.active_mask.iter().map(|&b| i32::from(b)).collect();
            assert_eq!(landmask, expected_mask);
        }

        let forcing_dir = tmp.join("forcing");
        let forcing_nml = tmp.join("forcing.nml");
        let (window, dt_s) =
            write_regional_gswp3_forcing(&grid, &bounds, &forcing_dir, &forcing_nml).unwrap();
        assert!((dt_s - 3600.0).abs() < 1e-6);
        assert_eq!(window.start_year, 2026);
        assert_eq!(window.start_month, 10);
        assert_eq!(window.end_month, 11);

        let nml_text = std::fs::read_to_string(&forcing_nml).unwrap();
        let doc = colm_namelist::parse(&nml_text).unwrap();
        let parsed = colm_runtime::spatial::forcing::GriddedForcingConfig::from_document(&doc)
            .expect("forcing.nml must pass GriddedForcingConfig validation");
        assert_eq!(parsed.dataset, "GSWP3");

        for ym in ["2026-10", "2026-11", "2026-12"] {
            for rel in [
                format!("TPHWL/GSWP3.TBOT.{ym}.nc"),
                format!("TPHWL/GSWP3.QBOT.{ym}.nc"),
                format!("TPHWL/GSWP3.PSRF.{ym}.nc"),
                format!("Precip/GSWP3.PRECTmms.{ym}.nc"),
                format!("Wind/GSWP3.UWIND.{ym}.nc"),
                format!("Wind/GSWP3.VWIND.{ym}.nc"),
                format!("Solar/GSWP3.FSDS.{ym}.nc"),
                format!("Longwave/GSWP3.FLDS.{ym}.nc"),
            ] {
                assert!(
                    forcing_dir.join(&rel).is_file(),
                    "missing monthly forcing NetCDF {}",
                    forcing_dir.join(&rel).display()
                );
            }
        }

        {
            let f_t = netcdf::open(forcing_dir.join("TPHWL/GSWP3.TBOT.2026-10.nc")).unwrap();
            let v_t = f_t.variable("TBOT").unwrap();
            let dims: Vec<String> = v_t.dimensions().iter().map(|d| d.name()).collect();
            assert_eq!(dims, vec!["time", "lat", "lon"]);
            let vals_t = v_t.get_values::<f32, _>(..).unwrap();
            assert!(vals_t.iter().all(|&x| x > 200.0 && x.is_finite()));

            let f_u = netcdf::open(forcing_dir.join("Wind/GSWP3.UWIND.2026-10.nc")).unwrap();
            let f_v = netcdf::open(forcing_dir.join("Wind/GSWP3.VWIND.2026-10.nc")).unwrap();
            let (exp_u, exp_v) = crate::nc_writer::decompose_vector_wind(5.0, Some(135.0));
            let u0 = f_u
                .variable("UWIND")
                .unwrap()
                .get_values::<f32, _>(..)
                .unwrap()[0];
            let v0 = f_v
                .variable("VWIND")
                .unwrap()
                .get_values::<f32, _>(..)
                .unwrap()[0];
            assert!((u0 - exp_u).abs() < 1e-3);
            assert!((v0 - exp_v).abs() < 1e-3);

            let f_p = netcdf::open(forcing_dir.join("Precip/GSWP3.PRECTmms.2026-10.nc")).unwrap();
            let p0 = f_p
                .variable("PRECTmms")
                .unwrap()
                .get_values::<f32, _>(..)
                .unwrap()[0];
            assert!(p0 > 0.0);
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
