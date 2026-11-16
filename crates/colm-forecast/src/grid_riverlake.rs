//! Native CoLM-rs `GridRiverLakeFlow` (`colm_runtime::river::RiverModel`) coupling
//! for real-time disaster forecasting.
//!
//! Runs the genuine `MOD_Grid_RiverLakeFlow.F90` Rust port — 1D shallow-water HLL Riemann
//! flux, hydrostatic momentum with Manning roughness, adaptive `<= 60 s` substepping, and
//! 10-layer `FloodplainCurve` stage-volume-area inundation — in both modes:
//! 1. **Regional / Watershed Mode**: Priority-Flood depression-conditioned steepest-descent
//!    unit-catchment topology mapped 1:1 into `RiverNetwork` + `RunoffRouting` + `RiverState`,
//!    preserving independent coastal/basin `RIVER_MOUTH` (`-9`) exits and warm-restart
//!    channel storage hydration;
//! 2. **Single-Point Mode**: Representative 1-unit-catchment `RiverNetwork` stepped through
//!    the same `RiverModel::step` kernel;
//! 3. **Official `DEF_UnitCatchment_file` Loader**: Direct `RiverNetwork::read` helper when
//!    an external unit-catchment NetCDF topology is configured.
//!
//! Geotechnical Infinite-Slope Factor of Safety (`FoS`) lives separately in
//! `crate::hazard` as a secondary landslide diagnostic driven by DEM slopes (`slopes_deg`)
//! and CoLM-rs 10-layer soil moisture.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::path::{Path, PathBuf};

use anyhow::Result;
use colm_runtime::river::network::{
    FloodplainCurve, RiverNetwork, RiverSystem, RunoffRouting, INLAND_DEPRESSION, RIVER_MOUTH,
};
use colm_runtime::river::{RiverModel, RiverState};
use serde::{Deserialize, Serialize};

use crate::model_run::RegionalColmOutputs;
use crate::region::RegionalHourlyGrid;

const METERS_PER_DEG_LAT: f64 = 111_194.9;
const DT_SECS: f64 = 3600.0;
const MIN_REACH_LEN_M: f64 = 2_500.0;
const MIN_POINT_REACH_LEN_M: f64 = 5_000.0;
const NLFP_LAYERS: usize = 10;

#[derive(Copy, Clone, PartialEq)]
struct HeapElev(f64, usize);

impl Eq for HeapElev {}

impl PartialOrd for HeapElev {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapElev {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .total_cmp(&other.0)
            .then_with(|| self.1.cmp(&other.1))
    }
}

/// Summary of a major terminal river mouth or coastal basin outlet solved by `GridRiverLakeFlow`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiverOutletSummary {
    pub rank: usize,
    pub cell_idx: usize,
    pub iy: usize,
    pub ix: usize,
    pub lat: f64,
    pub lon: f64,
    pub basin_name: String,
    pub drainage_area_km2: f64,
    pub peak_discharge_m3s: f64,
    pub peak_time_idx: usize,
    pub bankfull_discharge_m3s: f64,
    pub peak_stage_ratio: f64,
    pub peak_flood_depth_m: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discharge_m3s: Vec<f64>,
}

/// Hourly native `GridRiverLakeFlow` output for a single representative point catchment.
#[derive(Debug, Clone)]
pub struct PointRiverLakeOutput {
    pub discharge_m3s: Vec<f64>,
    pub flood_depth_m: Vec<f64>,
    pub stage_ratio: Vec<f64>,
    pub bankfull_discharge_m3s: f64,
    pub storage_at_t0_m3: f64,
}

/// Complete coupled regional `GridRiverLakeFlow` channel & floodplain solution.
#[derive(Debug, Clone)]
pub struct RegionalRiverLakeSolution {
    pub slopes_deg: Vec<f64>,
    pub drainage_area_km2: Vec<f64>,
    pub routed_discharge_peak_m3s: Vec<f64>,
    pub flow_to_iy: Vec<Option<usize>>,
    pub flow_to_ix: Vec<Option<usize>>,
    /// Per-cell hourly routed discharge time series (`ny * nx`, empty for inactive cells).
    pub cell_routed_discharge_m3s: Vec<Vec<f64>>,
    pub outlet_cell_idx: usize,
    pub outlet_lat: f64,
    pub outlet_lon: f64,
    pub outlet_discharge_m3s: Vec<f64>,
    pub outlet_discharge_peak_m3s: f64,
    pub outlet_discharge_peak_time_idx: Option<usize>,
    pub basin_outlet_idx: Vec<Option<usize>>,
    pub outlets: Vec<RiverOutletSummary>,
    pub domain_total_outflow_m3s: Vec<f64>,
    pub bankfull_discharge_m3s: Vec<f64>,
    pub peak_stage_ratio: Vec<f64>,
    pub cell_flood_depth_m: Vec<Vec<f64>>,
    pub peak_flood_depth_m: Vec<f64>,
    pub storage_at_t0_m3: Vec<f64>,
}

/// Alias preserved for public API compatibility across forecast crates.
pub type RegionalHydroSolution = RegionalRiverLakeSolution;

/// Load an official CoLM `DEF_UnitCatchment_file` NetCDF topology directly into `RiverNetwork`.
pub fn load_official_unitcatchment_network(path: &Path) -> Result<RiverNetwork> {
    crate::nc_writer::with_netcdf_lock(|| RiverNetwork::read(path))
}

/// Discover an official CoLM `DEF_UnitCatchment_file` (`grid_routing_data_*.nc` /
/// `unitcatchment.nc`) from `COLM_UNITCATCHMENT_FILE` or a CoLM runtime directory.
pub fn resolve_unitcatchment_file(runtime_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(env_val) = std::env::var_os("COLM_UNITCATCHMENT_FILE") {
        let s = env_val.to_string_lossy();
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    let mut search_roots = Vec::new();
    if let Some(rt) = runtime_dir {
        search_roots.push(rt.to_path_buf());
    }
    if let Some(rt) = crate::model_run::resolve_runtime_dir(runtime_dir) {
        if !search_roots.contains(&rt) {
            search_roots.push(rt);
        }
    }

    for root in search_roots {
        let uc_dir = root.join("unitcatchment");
        for candidate in [
            uc_dir.join("grid_routing_data_15min.nc"),
            uc_dir.join("unitcatchment.nc"),
            root.join("grid_routing_data_15min.nc"),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        if let Ok(entries) = std::fs::read_dir(&uc_dir) {
            let mut nc_files: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|ent| ent.path()))
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|ext| ext.to_str())
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("nc"))
                })
                .collect();
            nc_files.sort();
            if let Some(first) = nc_files.into_iter().next() {
                return Some(first);
            }
        }
    }

    None
}

fn fill_missing_elevations(grid: &RegionalHourlyGrid) -> Vec<f64> {
    let ny = grid.ny();
    let nx = grid.nx();
    let mut elev = vec![0.0_f64; ny * nx];
    let mut known: Vec<(usize, usize, f64)> = Vec::new();
    let mut missing: Vec<(usize, usize, usize)> = Vec::new();

    for iy in 0..ny {
        for ix in 0..nx {
            let idx = iy * nx + ix;
            if !grid.spec.active_mask[idx] {
                continue;
            }
            if let Some(el) = grid.cell_data[idx]
                .as_ref()
                .and_then(|h| h.elevation_m)
                .filter(|v| v.is_finite())
            {
                elev[idx] = el;
                known.push((iy, ix, el));
            } else {
                missing.push((iy, ix, idx));
            }
        }
    }

    if known.is_empty() {
        for &(_, _, idx) in &missing {
            elev[idx] = 100.0;
        }
        return elev;
    }

    for (iy, ix, idx) in missing {
        let mut best_el = known[0].2;
        let mut best_d2 = isize::MAX;
        for &(ky, kx, kel) in &known {
            let dy = iy as isize - ky as isize;
            let dx = ix as isize - kx as isize;
            let d2 = dy * dy + dx * dx;
            if d2 < best_d2 {
                best_d2 = d2;
                best_el = kel;
            }
        }
        elev[idx] = best_el;
    }
    elev
}

fn cell_spacing_m(grid: &RegionalHourlyGrid) -> (f64, Vec<f64>) {
    let ny = grid.ny();
    let nx = grid.nx();
    let dlat = if ny > 1 {
        (grid.spec.lats[ny - 1] - grid.spec.lats[0]).abs() / ((ny - 1) as f64)
    } else {
        grid.spec.step_deg.max(0.05)
    };
    let dlon = if nx > 1 {
        (grid.spec.lons[nx - 1] - grid.spec.lons[0]).abs() / ((nx - 1) as f64)
    } else {
        grid.spec.step_deg.max(0.05)
    };
    let dy_m = (dlat * METERS_PER_DEG_LAT).max(500.0);
    let dx_m: Vec<f64> = grid
        .spec
        .lats
        .iter()
        .map(|lat| (dlon * METERS_PER_DEG_LAT * lat.to_radians().cos().abs().max(0.1)).max(500.0))
        .collect();
    (dy_m, dx_m)
}

fn touches_outside_mask(ny: usize, nx: usize, active: &[bool], iy: usize, ix: usize) -> bool {
    if iy == 0 || iy + 1 == ny || ix == 0 || ix + 1 == nx {
        return true;
    }
    for dy in -1_isize..=1 {
        for dx in -1_isize..=1 {
            if dy == 0 && dx == 0 {
                continue;
            }
            let ny_i = iy as isize + dy;
            let nx_i = ix as isize + dx;
            if ny_i < 0
                || nx_i < 0
                || ny_i >= ny as isize
                || nx_i >= nx as isize
                || !active[(ny_i as usize) * nx + (nx_i as usize)]
            {
                return true;
            }
        }
    }
    false
}

/// Priority-Flood depression filling across active cells so every interior unit
/// catchment drains monotonically toward boundary/coastal mouths without cycles.
fn priority_flood_active(ny: usize, nx: usize, active: &[bool], raw_elev: &[f64]) -> Vec<f64> {
    let n = ny * nx;
    let mut cond = raw_elev.to_vec();
    let mut visited = vec![false; n];
    let mut heap: BinaryHeap<Reverse<HeapElev>> = BinaryHeap::new();

    for iy in 0..ny {
        for ix in 0..nx {
            let idx = iy * nx + ix;
            if !active[idx] {
                continue;
            }
            if touches_outside_mask(ny, nx, active, iy, ix) {
                visited[idx] = true;
                heap.push(Reverse(HeapElev(cond[idx], idx)));
            }
        }
    }

    while let Some(Reverse(HeapElev(z_curr, idx))) = heap.pop() {
        let iy = idx / nx;
        let ix = idx % nx;
        for dy in -1_isize..=1 {
            for dx in -1_isize..=1 {
                if dy == 0 && dx == 0 {
                    continue;
                }
                let ny_i = iy as isize + dy;
                let nx_i = ix as isize + dx;
                if ny_i < 0 || nx_i < 0 || ny_i >= ny as isize || nx_i >= nx as isize {
                    continue;
                }
                let nbr = (ny_i as usize) * nx + (nx_i as usize);
                if !active[nbr] || visited[nbr] {
                    continue;
                }
                visited[nbr] = true;
                if cond[nbr] <= z_curr + 1e-3 {
                    cond[nbr] = z_curr + 1e-3;
                }
                heap.push(Reverse(HeapElev(cond[nbr], nbr)));
            }
        }
    }

    cond
}

fn channel_dimensions(drainage_area_km2: f64, slope_deg: f64) -> (f64, f64, f64) {
    let area = drainage_area_km2.max(1.0);
    let w_bf = (2.6 * area.powf(0.42)).clamp(6.0, 950.0);
    let h_bf = (0.28 * area.powf(0.26)).clamp(0.8, 11.5);
    let manning = if area >= 5_000.0 {
        0.030
    } else if slope_deg >= 3.0 {
        0.040
    } else {
        0.035
    };
    (w_bf, h_bf, manning)
}

fn build_floodplain_curve(
    rivhgt: f64,
    rivstomax: f64,
    cell_area_m2: f64,
    rivlen_m: f64,
    rivwth_m: f64,
    slope_deg: f64,
) -> FloodplainCurve {
    let channel_footprint = rivlen_m * rivwth_m;
    let flp_topo_area = (cell_area_m2 - channel_footprint).max(cell_area_m2 * 0.85);
    let max_flp_hgt = (2.5 + 0.65 * slope_deg).clamp(2.5, 18.0);
    let fldhgt: Vec<f64> = (1..=NLFP_LAYERS)
        .map(|k| max_flp_hgt * ((k as f64) / (NLFP_LAYERS as f64)).powf(1.35))
        .collect();
    FloodplainCurve::new(rivhgt, rivstomax, flp_topo_area, &fldhgt)
}

fn assemble_river_systems(next: &[i32]) -> (Vec<Vec<usize>>, Vec<usize>, usize, Vec<RiverSystem>) {
    let n = next.len();
    let mut upstream = vec![Vec::new(); n];
    for (i, &j) in next.iter().enumerate() {
        if j >= 0 {
            upstream[j as usize].push(i);
        }
    }

    let mut mouth = vec![usize::MAX; n];
    for start in 0..n {
        let mut path = Vec::new();
        let mut i = start;
        let found = loop {
            if mouth[i] != usize::MAX {
                break mouth[i];
            }
            path.push(i);
            debug_assert!(path.len() <= n, "river network has a cycle");
            if path.len() > n {
                break i;
            }
            match next[i] {
                j if j >= 0 => i = j as usize,
                _ => break i,
            }
        };
        for cell in path {
            mouth[cell] = found;
        }
    }

    let mut system_of_mouth = HashMap::new();
    let river_system: Vec<usize> = mouth
        .iter()
        .map(|&m| {
            let next_id = system_of_mouth.len();
            *system_of_mouth.entry(m).or_insert(next_id)
        })
        .collect();
    let mut system_cells = vec![Vec::new(); system_of_mouth.len()];
    for (i, &sys) in river_system.iter().enumerate() {
        system_cells[sys].push(i);
    }
    let mut local = vec![usize::MAX; n];
    for cells in &system_cells {
        for (k, &i) in cells.iter().enumerate() {
            local[i] = k;
        }
    }

    let systems = system_cells
        .into_iter()
        .map(|cells| {
            let mut upstream_start = Vec::with_capacity(cells.len() + 1);
            let mut upstream_flat = Vec::new();
            for &i in &cells {
                upstream_start.push(upstream_flat.len());
                upstream_flat.extend(upstream[i].iter().map(|&u| local[u]));
            }
            upstream_start.push(upstream_flat.len());
            RiverSystem {
                next: cells
                    .iter()
                    .map(|&i| {
                        let j = next[i];
                        if j >= 0 {
                            local[j as usize] as i32
                        } else {
                            j
                        }
                    })
                    .collect(),
                upstream_start,
                upstream: upstream_flat,
                cells,
            }
        })
        .collect();

    (upstream, river_system, system_of_mouth.len(), systems)
}

fn build_one_to_one_routing(x: &[i32], y: &[i32], nlon: usize, area: &[f64]) -> RunoffRouting {
    let n = x.len();
    let grids: Vec<i64> = (0..n)
        .map(|u| (i64::from(y[u]) - 1) * nlon as i64 + i64::from(x[u]))
        .collect();
    let patch_parts: Vec<Vec<(usize, f64)>> = (0..n).map(|u| vec![(u, area[u])]).collect();
    let grid_area = area.to_vec();
    type CatchmentRunoffLinks = (usize, Vec<(Option<usize>, f64)>);
    let catchments: Vec<CatchmentRunoffLinks> =
        (0..n).map(|u| (u, vec![(Some(u), area[u])])).collect();
    let grid_catchments: Vec<Vec<(usize, f64)>> = (0..n).map(|u| vec![(u, area[u])]).collect();
    let ucat_at_grid: Vec<Option<usize>> = (0..n).map(Some).collect();
    let catchment_area = area.to_vec();

    RunoffRouting {
        grids,
        patch_parts,
        grid_area,
        catchments,
        grid_catchments,
        ucat_at_grid,
        catchment_area,
    }
}

const GLOBAL_OUTLET_BOXES: &[(f64, f64, f64, f64, &str)] = &[
    // South & East China coastal outlets
    (21.8, 23.2, 112.9, 114.2, "Pearl River Estuary (珠江口)"),
    (23.35, 24.0, 116.4, 117.3, "Hanjiang Estuary (韩江口)"),
    (22.9, 23.35, 116.1, 116.9, "Rongjiang Estuary (榕江口)"),
    (21.4, 22.2, 111.5, 112.6, "Moyangjiang Estuary (漠阳江口)"),
    (20.8, 21.6, 110.1, 111.4, "Jianjiang Estuary (鉴江口)"),
    (20.1, 20.95, 109.6, 110.6, "Leizhou Coast (雷州湾岸)"),
    (
        22.4,
        23.1,
        114.3,
        116.1,
        "Eastern Guangdong Coast (粤东海岸)",
    ),
    (25.7, 26.4, 119.3, 120.1, "Minjiang Estuary (闽江口)"),
    (
        29.8,
        30.8,
        120.5,
        122.2,
        "Qiantang / Hangzhou Bay (钱塘江口)",
    ),
    (30.8, 32.1, 121.0, 122.4, "Yangtze River Estuary (长江口)"),
    (
        33.6,
        34.8,
        119.4,
        120.8,
        "Huaihe / Subei Coast (淮河入海水道)",
    ),
    (37.3, 38.3, 118.4, 119.7, "Yellow River Delta (黄河口)"),
    (38.6, 39.4, 117.4, 118.2, "Haihe Estuary (海河口)"),
    (40.5, 41.2, 121.5, 122.4, "Liaohe Estuary (辽河口)"),
    (
        52.2,
        53.6,
        140.4,
        141.8,
        "Amur / Heilongjiang Estuary (黑龙江口)",
    ),
    // Southeast, South & West Asia
    (20.0, 21.1, 106.0, 107.0, "Red River Delta (红河口)"),
    (9.2, 10.6, 105.6, 107.0, "Mekong Delta (湄公河口)"),
    (15.5, 16.9, 94.5, 96.8, "Irrawaddy Delta (伊洛瓦底江口)"),
    (
        21.4,
        23.2,
        88.8,
        91.8,
        "Ganges-Brahmaputra Delta (恒河—布拉马普特拉河口)",
    ),
    (23.6, 24.9, 67.2, 68.5, "Indus Delta (印度河口)"),
    (29.7, 30.6, 48.0, 49.0, "Shatt al-Arab Estuary (阿拉伯河口)"),
    // Africa
    (30.8, 31.7, 29.8, 32.3, "Nile Delta (尼罗河口)"),
    (4.1, 5.8, 5.0, 7.6, "Niger Delta (尼日尔河口)"),
    (-6.5, -5.5, 11.8, 13.0, "Congo River Estuary (刚果河口)"),
    (-19.2, -18.2, 35.8, 36.8, "Zambezi Delta (赞比西河口)"),
    // Europe & Eurasia
    (44.7, 45.6, 28.8, 30.0, "Danube Delta (多瑙河口)"),
    (51.5, 52.2, 3.8, 4.9, "Rhine-Meuse Delta (莱茵—默兹河口)"),
    (53.6, 54.1, 8.4, 9.5, "Elbe Estuary (易北河口)"),
    (43.2, 43.7, 4.3, 5.1, "Rhone Delta (罗讷河口)"),
    (44.7, 45.2, 12.1, 12.7, "Po Delta (波河口)"),
    (51.3, 51.7, 0.4, 1.4, "Thames Estuary (泰晤士河口)"),
    (38.5, 38.9, -9.4, -8.8, "Tagus Estuary (塔霍河口)"),
    (45.3, 46.5, 47.4, 49.5, "Volga Delta (伏尔加河口)"),
    (66.2, 67.5, 71.0, 74.5, "Ob Gulf / Estuary (鄂毕河口)"),
    (70.8, 72.5, 81.5, 84.5, "Yenisei Estuary (叶尼塞河口)"),
    (71.8, 73.9, 123.0, 129.5, "Lena Delta (勒拿河口)"),
    // Americas & Oceania
    (
        28.8,
        29.7,
        -90.0,
        -88.8,
        "Mississippi River Delta (密西西比河口)",
    ),
    (
        47.2,
        49.3,
        -69.5,
        -66.0,
        "St. Lawrence Estuary (圣劳伦斯河口)",
    ),
    (
        46.0,
        46.5,
        -124.2,
        -123.5,
        "Columbia River Estuary (哥伦比亚河口)",
    ),
    (68.4, 69.6, -137.0, -133.5, "Mackenzie Delta (马更些河口)"),
    (8.4, 9.9, -62.2, -60.5, "Orinoco Delta (奥里诺科河口)"),
    (-1.6, 1.2, -51.2, -48.2, "Amazon River Estuary (亚马孙河口)"),
    (
        -36.0,
        -34.0,
        -58.5,
        -55.0,
        "Rio de la Plata Estuary (拉普拉塔河口)",
    ),
    (
        -10.7,
        -10.2,
        -36.6,
        -36.1,
        "Sao Francisco Estuary (圣弗朗西斯科河口)",
    ),
    (
        -35.8,
        -35.2,
        138.6,
        139.2,
        "Murray-Darling Mouth (墨累—达令河口)",
    ),
];

fn classify_outlet_basin_name(lat: f64, lon: f64, rank: usize) -> String {
    for &(lat_min, lat_max, lon_min, lon_max, label) in GLOBAL_OUTLET_BOXES {
        if (lat_min..=lat_max).contains(&lat) && (lon_min..=lon_max).contains(&lon) {
            return label.to_string();
        }
    }
    let ns = if lat >= 0.0 { "N" } else { "S" };
    let ew = if lon >= 0.0 { "E" } else { "W" };
    format!(
        "Basin Outlet #{rank} ({:.2}°{ns}, {:.2}°{ew})",
        lat.abs(),
        lon.abs()
    )
}

/// Solve single-point 1-unit-catchment river routing via native CoLM `GridRiverLakeFlow`
/// (`colm_runtime::river::RiverModel` with HLL flux and 10-layer `FloodplainCurve`).
pub fn solve_point_grid_riverlake(
    latitude: f64,
    elevation_m: f64,
    slope_deg: f64,
    runoff_mm_h: &[f64],
) -> PointRiverLakeOutput {
    solve_point_grid_riverlake_with_warm(
        latitude,
        elevation_m,
        slope_deg,
        runoff_mm_h,
        runoff_mm_h.len(),
        None,
    )
}

/// Solve single-point `GridRiverLakeFlow` with optional channel storage (`m³`) at `t0_index`.
/// Capture storage at that timestamp for subsequent warm restarts.
pub fn solve_point_grid_riverlake_with_warm(
    latitude: f64,
    elevation_m: f64,
    slope_deg: f64,
    runoff_mm_h: &[f64],
    t0_index: usize,
    warm_channel_storage_m3: Option<f64>,
) -> PointRiverLakeOutput {
    solve_point_grid_riverlake_with_warm_at(
        latitude,
        elevation_m,
        slope_deg,
        runoff_mm_h,
        t0_index,
        warm_channel_storage_m3,
        t0_index,
    )
}

/// Hour-end runoff at the snapshot index is already represented by its stored water.
pub(crate) fn solve_point_grid_riverlake_with_warm_at(
    latitude: f64,
    elevation_m: f64,
    slope_deg: f64,
    runoff_mm_h: &[f64],
    t0_index: usize,
    warm_channel_storage_m3: Option<f64>,
    warm_start_index: usize,
) -> PointRiverLakeOutput {
    let warm_storage = warm_channel_storage_m3.filter(|s| s.is_finite() && *s >= 0.0);
    let n = runoff_mm_h.len();
    let cell_area_m2 = 625.0_f64 * 1_000_000.0 * latitude.to_radians().cos().abs().max(0.2);
    let cell_area_km2 = cell_area_m2 / 1_000_000.0;
    let rivlen_m = cell_area_m2.sqrt().max(MIN_POINT_REACH_LEN_M);
    let (rivwth_m, rivhgt_m, rivman) = channel_dimensions(cell_area_km2, slope_deg);
    let bed_slope = slope_deg
        .clamp(0.05, 30.0)
        .to_radians()
        .tan()
        .clamp(2.0e-4, 0.05);
    let bankfull_q =
        ((1.0 / rivman) * rivwth_m * rivhgt_m.powf(5.0 / 3.0) * bed_slope.sqrt()).max(1.0);

    if n == 0 {
        return PointRiverLakeOutput {
            discharge_m3s: Vec::new(),
            flood_depth_m: Vec::new(),
            stage_ratio: Vec::new(),
            bankfull_discharge_m3s: bankfull_q,
            storage_at_t0_m3: warm_storage.unwrap_or(0.0),
        };
    }

    let rivelv_m = (elevation_m - rivhgt_m).max(0.5);
    let rivstomax = rivlen_m * rivwth_m * rivhgt_m;
    let curve = build_floodplain_curve(
        rivhgt_m,
        rivstomax,
        cell_area_m2,
        rivlen_m,
        rivwth_m,
        slope_deg,
    );
    let rivare = curve.rivare;
    let next = vec![RIVER_MOUTH];
    let (upstream, river_system, river_systems, systems) = assemble_river_systems(&next);
    let network = RiverNetwork {
        x: vec![1],
        y: vec![1],
        next,
        upstream,
        river_system,
        river_systems,
        systems,
        rivelv: vec![rivelv_m],
        rivhgt: vec![rivhgt_m],
        rivlen: vec![rivlen_m],
        rivman: vec![rivman],
        rivwth: vec![rivwth_m],
        rivare: vec![rivare],
        rivstomax: vec![rivstomax],
        area: vec![cell_area_m2],
        curves: vec![curve],
        bedelv_next: vec![colm_core::MISSING],
        outletwth: vec![rivwth_m],
        nlon: 1,
        nlat: 1,
        inpmat: vec![vec![(1, cell_area_m2)]],
    };
    let routing = build_one_to_one_routing(&network.x, &network.y, 1, &network.area);

    let init_rnof_m3s = runoff_mm_h[0].max(0.0) * 1.0e-3 * cell_area_m2 / DT_SECS;
    let vol0 = (init_rnof_m3s * rivlen_m / 1.5).clamp(0.0, rivstomax * 0.85);
    let w0 = network.curves[0].depth(vol0);
    let state = RiverState {
        wdsrf: vec![w0],
        veloc: vec![0.0],
        volwater: vec![vol0],
        acc_rnof: vec![0.0],
        acctime_rnof: 0.0,
        levsto: None,
        levdph: None,
        bifurcation: None,
        volresv: None,
        qresv_ups_prev: None,
    };
    let mut model = RiverModel::new(network, routing, state, DT_SECS, None, None, None)
        .expect("single-cell GridRiverLakeFlow model must construct cleanly");

    let mut discharge_m3s = vec![0.0; n];
    let mut flood_depth_m = vec![0.0; n];
    let mut stage_ratio = vec![0.0; n];
    let mut storage_at_t0_m3 = vol0;
    let included = [true];

    for (idx, &rnof_mm_h) in runoff_mm_h.iter().enumerate() {
        if let Some(warm) = warm_storage {
            if idx < warm_start_index {
                continue;
            }
            if idx == warm_start_index {
                model.state.volwater[0] = warm;
                model.state.wdsrf[0] = model.network.curves[0].depth(warm);
                model.state.veloc[0] = 0.0;
            }
        }
        if idx > 0 && !(warm_storage.is_some() && idx == warm_start_index) {
            let rnof_mm_s = [rnof_mm_h.max(0.0) / DT_SECS];
            model
                .step(&rnof_mm_s, None, None, &included, DT_SECS, 2026)
                .expect("single-cell GridRiverLakeFlow step must succeed");
            let dt_acc = model.history.acctime[0].max(1.0);
            discharge_m3s[idx] = (model.history.discharge[0] / dt_acc).max(0.0);
            flood_depth_m[idx] = (model.history.flddph[0] / dt_acc).max(0.0);
            stage_ratio[idx] = (model.history.wdsrf[0] / dt_acc / rivhgt_m.max(0.1)).max(0.0);
            model.history.reset();
        } else {
            let w = model.state.wdsrf[0];
            flood_depth_m[idx] = (w - rivhgt_m).max(0.0);
            stage_ratio[idx] = (w / rivhgt_m.max(0.1)).max(0.0);
        }
        if idx == t0_index {
            storage_at_t0_m3 = model.state.volwater[0].max(0.0);
        }
    }
    if t0_index >= n {
        storage_at_t0_m3 = model.state.volwater[0].max(0.0);
    }

    PointRiverLakeOutput {
        discharge_m3s,
        flood_depth_m,
        stage_ratio,
        bankfull_discharge_m3s: bankfull_q,
        storage_at_t0_m3,
    }
}

/// Solve coupled regional river-lake hydrodynamics via native CoLM `GridRiverLakeFlow`.
pub fn solve_regional_grid_riverlake(
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
) -> RegionalRiverLakeSolution {
    solve_regional_grid_riverlake_with_warm(grid, regional_colm, t0_index, None)
}

/// Convenience alias forwarding to [`solve_regional_grid_riverlake`].
pub fn solve_regional_hydro_coupling(
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
) -> RegionalRiverLakeSolution {
    solve_regional_grid_riverlake(grid, regional_colm, t0_index)
}

/// Convenience alias forwarding to [`solve_regional_grid_riverlake_with_warm`].
pub fn solve_regional_hydro_coupling_with_warm(
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
    warm_channel_storage_m3: Option<&[f64]>,
) -> RegionalRiverLakeSolution {
    solve_regional_grid_riverlake_with_warm(grid, regional_colm, t0_index, warm_channel_storage_m3)
}

fn empty_regional_solution(n: usize, n_steps: usize) -> RegionalRiverLakeSolution {
    RegionalRiverLakeSolution {
        slopes_deg: vec![0.0; n],
        drainage_area_km2: vec![0.0; n],
        routed_discharge_peak_m3s: vec![0.0; n],
        flow_to_iy: vec![None; n],
        flow_to_ix: vec![None; n],
        cell_routed_discharge_m3s: vec![Vec::new(); n],
        outlet_cell_idx: 0,
        outlet_lat: 0.0,
        outlet_lon: 0.0,
        outlet_discharge_m3s: vec![0.0; n_steps],
        outlet_discharge_peak_m3s: 0.0,
        outlet_discharge_peak_time_idx: None,
        basin_outlet_idx: vec![None; n],
        outlets: Vec::new(),
        domain_total_outflow_m3s: vec![0.0; n_steps],
        bankfull_discharge_m3s: vec![0.0; n],
        peak_stage_ratio: vec![0.0; n],
        cell_flood_depth_m: vec![Vec::new(); n],
        peak_flood_depth_m: vec![0.0; n],
        storage_at_t0_m3: vec![0.0; n],
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_cell_max_raw_slope_deg(
    iy: usize,
    ix: usize,
    ny: usize,
    nx: usize,
    active_mask: &[bool],
    raw_elev: &[f64],
    dy_m: f64,
    cell_dx_m: f64,
) -> f64 {
    let idx = iy * nx + ix;
    let mut max_raw_grad = 0.0_f64;
    for dy in -1_isize..=1 {
        for dx in -1_isize..=1 {
            if dy == 0 && dx == 0 {
                continue;
            }
            let ny_i = iy as isize + dy;
            let nx_i = ix as isize + dx;
            if ny_i < 0 || nx_i < 0 || ny_i >= ny as isize || nx_i >= nx as isize {
                continue;
            }
            let nbr = (ny_i as usize) * nx + (nx_i as usize);
            if !active_mask[nbr] {
                continue;
            }
            let d_y = (dy.unsigned_abs() as f64) * dy_m;
            let d_x = (dx.unsigned_abs() as f64) * cell_dx_m;
            let dist_m = (d_y * d_y + d_x * d_x).sqrt().max(500.0);
            let raw_grad = (raw_elev[idx] - raw_elev[nbr]).abs() / dist_m;
            if raw_grad > max_raw_grad {
                max_raw_grad = raw_grad;
            }
        }
    }
    max_raw_grad.atan().to_degrees()
}

fn compute_bankfull_discharge(
    rivwth: f64,
    rivhgt: f64,
    rivman: f64,
    rivlen: f64,
    rivelv_u: f64,
    dn_rivelv: Option<f64>,
    slope_deg: f64,
) -> f64 {
    let slope_eff = match dn_rivelv {
        Some(elv_dn) => ((rivelv_u - elv_dn) / rivlen.max(1.0)).clamp(1.5e-4, 0.08),
        None => slope_deg.to_radians().tan().clamp(1.5e-4, 0.05),
    };
    ((1.0 / rivman.max(0.01))
        * rivwth.max(1.0)
        * rivhgt.max(0.2).powf(5.0 / 3.0)
        * slope_eff.sqrt())
    .max(1.0)
}

#[allow(clippy::too_many_arguments)]
fn step_and_summarize_regional_river_model(
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
    warm_channel_storage_m3: Option<&[f64]>,
    active_flat: &[usize],
    topo_uc: &[usize],
    seq_next: &[i32],
    slopes_deg: Vec<f64>,
    drainage_area_km2: Vec<f64>,
    flow_to_iy: Vec<Option<usize>>,
    flow_to_ix: Vec<Option<usize>>,
    bankfull_discharge_m3s: Vec<f64>,
    network: RiverNetwork,
    routing: RunoffRouting,
) -> RegionalRiverLakeSolution {
    let ny = grid.ny();
    let nx = grid.nx();
    let n = ny * nx;
    let n_steps = grid
        .spec
        .active_cells()
        .first()
        .and_then(|&(iy, ix, _, _)| grid.cell_data[iy * nx + ix].as_ref())
        .map(|h| h.time.len())
        .unwrap_or(0);
    let eval_start = t0_index.min(n_steps);
    let warm_start_index = regional_colm
        .and_then(|rc| rc.domain_mean.metadata.simulation_start_epoch_s)
        .and_then(|start| {
            grid.cell_data.iter().flatten().next().and_then(|hourly| {
                hourly
                    .time
                    .iter()
                    .position(|time| crate::nc_writer::iso_to_epoch_seconds(time) == Some(start))
            })
        })
        .unwrap_or(t0_index);
    let n_uc = active_flat.len();
    let all_warm_matched = warm_channel_storage_m3.is_some_and(|warm| {
        active_flat
            .iter()
            .all(|&idx| warm.get(idx).is_some_and(|v| v.is_finite() && *v >= 0.0))
    });
    if n_uc == 0 {
        return empty_regional_solution(n, n_steps);
    }

    // Pre-extract hourly local runoff (mm/h) for all active unit catchments
    let mut uc_rnof_mm_h: Vec<Vec<f64>> = Vec::with_capacity(n_uc);
    for &flat_idx in active_flat {
        let hourly = grid.cell_data[flat_idx].as_ref();
        let colm_cell = regional_colm.and_then(|rc| rc.cell_outputs[flat_idx].as_ref());
        let mut rnof_vec = Vec::with_capacity(n_steps);
        let mut api_proxy = 18.0_f64;
        for t in 0..n_steps {
            let precip_mm_h = hourly
                .and_then(|h| h.precipitation.get(t).copied().flatten())
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .max(0.0);
            api_proxy = api_proxy * 0.96 + precip_mm_h;
            let rnof = if let Some(colm) = colm_cell {
                colm.rnof_mm_h.get(t).copied().unwrap_or(0.0).max(0.0)
            } else {
                let frac = (api_proxy / 110.0).clamp(0.06, 0.72);
                precip_mm_h * frac
            };
            rnof_vec.push(rnof);
        }
        uc_rnof_mm_h.push(rnof_vec);
    }

    // Antecedent equilibrium initialization before t = 0
    let spin_end_idx = eval_start.min(n_steps.saturating_sub(1));
    let spin_count = (spin_end_idx + 1).max(1) as f64;
    let mut spin_acc_m3s = vec![0.0_f64; n_uc];
    let mut wdsrf_init = vec![0.0_f64; n_uc];
    let mut vol_init = vec![0.0_f64; n_uc];

    for &u in topo_uc {
        let spin_local_m3s = if n_steps == 0 {
            0.0
        } else {
            uc_rnof_mm_h[u][..=spin_end_idx].iter().sum::<f64>() * 1.0e-3 * network.area[u]
                / DT_SECS
                / spin_count
        };
        let spin_total = spin_acc_m3s[u] + spin_local_m3s;
        if seq_next[u] >= 0 {
            spin_acc_m3s[seq_next[u] as usize] += spin_total;
        }
        let eq_vol = (spin_total * network.rivlen[u] / 1.6).clamp(0.0, network.rivstomax[u] * 0.85);
        vol_init[u] = eq_vol;
        wdsrf_init[u] = network.curves[u].depth(eq_vol);
    }

    let state = RiverState {
        wdsrf: wdsrf_init,
        veloc: vec![0.0; n_uc],
        volwater: vol_init,
        acc_rnof: vec![0.0; n_uc],
        acctime_rnof: 0.0,
        levsto: None,
        levdph: None,
        bifurcation: None,
        volresv: None,
        qresv_ups_prev: None,
    };

    let mut river_model = RiverModel::new(network, routing, state, DT_SECS, None, None, None)
        .expect("regional GridRiverLakeFlow model must construct cleanly");

    let mut cell_routed: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut cell_flood_depth_m: Vec<Vec<f64>> = vec![Vec::new(); n];
    for &flat_idx in active_flat {
        cell_routed[flat_idx] = vec![0.0; n_steps];
        cell_flood_depth_m[flat_idx] = vec![0.0; n_steps];
    }

    let mut storage_at_t0_m3 = vec![0.0_f64; n];
    let t0_record_idx = t0_index.min(n_steps.saturating_sub(1));
    let included = vec![true; n_uc];
    let mut runoff_mm_s = vec![0.0_f64; n_uc];

    for t in 0..n_steps {
        // Index zero is the initial state; every following flux ends at its timestamp.
        if t > 0 && (!all_warm_matched || t > warm_start_index) {
            for u in 0..n_uc {
                runoff_mm_s[u] = uc_rnof_mm_h[u][t].max(0.0) / DT_SECS;
            }
            river_model
                .step(&runoff_mm_s, None, None, &included, DT_SECS, 2026)
                .expect("regional GridRiverLakeFlow hourly step must succeed");

            for (u, &flat_idx) in active_flat.iter().enumerate() {
                let dt_acc = river_model.history.acctime[u].max(1.0);
                cell_routed[flat_idx][t] = (river_model.history.discharge[u] / dt_acc).max(0.0);
                cell_flood_depth_m[flat_idx][t] = (river_model.history.flddph[u] / dt_acc).max(0.0);
            }
        }
        if t == warm_start_index {
            if let Some(warm_arr) = warm_channel_storage_m3 {
                for (u, &flat_idx) in active_flat.iter().enumerate() {
                    if let Some(warm_vol) = warm_arr
                        .get(flat_idx)
                        .copied()
                        .filter(|v| v.is_finite() && *v >= 0.0)
                    {
                        river_model.state.volwater[u] = warm_vol;
                        let depth = river_model.network.curves[u].depth(warm_vol);
                        river_model.state.wdsrf[u] = depth;
                        river_model.state.veloc[u] = 0.0;
                        river_model.state.acc_rnof[u] = 0.0;
                        cell_routed[flat_idx][t] = 0.0;
                        cell_flood_depth_m[flat_idx][t] =
                            (depth - river_model.network.rivhgt[u]).max(0.0);
                    }
                }
            }
        }

        if t == t0_record_idx {
            for (u, &flat_idx) in active_flat.iter().enumerate() {
                storage_at_t0_m3[flat_idx] = river_model.state.volwater[u].max(0.0);
            }
        }
        river_model.history.reset();
    }

    let mut routed_discharge_peak_m3s = vec![0.0_f64; n];
    let mut peak_stage_ratio = vec![0.0_f64; n];
    let mut peak_flood_depth_m = vec![0.0_f64; n];

    for (u, &flat_idx) in active_flat.iter().enumerate() {
        let q_bf = bankfull_discharge_m3s[flat_idx].max(1.0);
        let h_bf = river_model.network.rivhgt[u].max(0.1);
        let mut q_pk = 0.0_f64;
        let mut fd_pk = 0.0_f64;
        let mut sr_pk = 0.0_f64;
        for t in eval_start..n_steps {
            let q = cell_routed[flat_idx][t];
            let fd = cell_flood_depth_m[flat_idx][t];
            if q > q_pk {
                q_pk = q;
            }
            if fd > fd_pk {
                fd_pk = fd;
            }
            let sr = if fd > 0.0 {
                1.0 + (fd / h_bf)
            } else {
                (q / q_bf).powf(0.60)
            };
            if sr > sr_pk {
                sr_pk = sr;
            }
        }
        routed_discharge_peak_m3s[flat_idx] = q_pk;
        peak_flood_depth_m[flat_idx] = fd_pk;
        peak_stage_ratio[flat_idx] = sr_pk;
    }

    // Propagate terminal outlet mapping (outlet -> upstream)
    let mut basin_outlet_idx = vec![None; n];
    for &u in topo_uc.iter().rev() {
        let flat_idx = active_flat[u];
        basin_outlet_idx[flat_idx] = if seq_next[u] < 0 {
            Some(flat_idx)
        } else {
            let dn_flat = active_flat[seq_next[u] as usize];
            basin_outlet_idx[dn_flat].or(Some(dn_flat))
        };
    }

    let mut terminal_sinks: Vec<usize> = topo_uc
        .iter()
        .copied()
        .filter(|&u| seq_next[u] < 0)
        .map(|u| active_flat[u])
        .collect();
    terminal_sinks.sort_by(|&a, &b| {
        drainage_area_km2[b]
            .total_cmp(&drainage_area_km2[a])
            .then_with(|| routed_discharge_peak_m3s[b].total_cmp(&routed_discharge_peak_m3s[a]))
    });

    let mut domain_total_outflow_m3s = vec![0.0_f64; n_steps];
    for &sink in &terminal_sinks {
        if sink < cell_routed.len() && !cell_routed[sink].is_empty() {
            for (t, dst) in domain_total_outflow_m3s.iter_mut().enumerate() {
                *dst += cell_routed[sink][t];
            }
        }
    }

    let mapped_area_km2: f64 = active_flat.iter().map(|&idx| drainage_area_km2[idx]).sum();
    let domain_area_ref = grid.spec.active_area_km2().max(mapped_area_km2).max(1.0);
    let mean_cell_area = grid.spec.active_area_km2().max(1.0) / (n_uc as f64);
    let min_major_area = (mean_cell_area * 1.5).min(domain_area_ref * 0.2);
    let mut major_sinks: Vec<usize> = terminal_sinks
        .iter()
        .copied()
        .filter(|&idx| drainage_area_km2[idx] >= min_major_area)
        .take(8)
        .collect();
    if major_sinks.is_empty() {
        if let Some(&primary) = terminal_sinks.first() {
            major_sinks.push(primary);
        }
    }

    let outlets: Vec<RiverOutletSummary> = major_sinks
        .iter()
        .enumerate()
        .map(|(i, &sink_idx)| {
            let rank = i + 1;
            let iy = sink_idx / nx;
            let ix = sink_idx % nx;
            let lat = grid.spec.lats.get(iy).copied().unwrap_or(0.0);
            let lon = grid.spec.lons.get(ix).copied().unwrap_or(0.0);
            let q_vec = if sink_idx < cell_routed.len() && !cell_routed[sink_idx].is_empty() {
                cell_routed[sink_idx].clone()
            } else {
                vec![0.0; n_steps]
            };
            let mut peak_q = 0.0_f64;
            let mut peak_idx = eval_start.min(n_steps.saturating_sub(1));
            for (t, &qv) in q_vec.iter().enumerate().skip(eval_start) {
                if qv > peak_q {
                    peak_q = qv;
                    peak_idx = t;
                }
            }
            RiverOutletSummary {
                rank,
                cell_idx: sink_idx,
                iy,
                ix,
                lat,
                lon,
                basin_name: classify_outlet_basin_name(lat, lon, rank),
                drainage_area_km2: drainage_area_km2[sink_idx],
                peak_discharge_m3s: peak_q,
                peak_time_idx: peak_idx,
                bankfull_discharge_m3s: bankfull_discharge_m3s[sink_idx],
                peak_stage_ratio: peak_stage_ratio[sink_idx],
                peak_flood_depth_m: peak_flood_depth_m[sink_idx],
                discharge_m3s: q_vec,
            }
        })
        .collect();

    let outlet_cell_idx = terminal_sinks
        .first()
        .copied()
        .unwrap_or_else(|| active_flat[topo_uc[topo_uc.len() - 1]]);
    let outlet_iy = outlet_cell_idx / nx;
    let outlet_ix = outlet_cell_idx % nx;
    let outlet_lat = grid.spec.lats.get(outlet_iy).copied().unwrap_or(0.0);
    let outlet_lon = grid.spec.lons.get(outlet_ix).copied().unwrap_or(0.0);
    let outlet_discharge_m3s =
        if outlet_cell_idx < cell_routed.len() && !cell_routed[outlet_cell_idx].is_empty() {
            cell_routed[outlet_cell_idx].clone()
        } else {
            vec![0.0; n_steps]
        };

    let mut outlet_discharge_peak_m3s = 0.0_f64;
    let mut outlet_discharge_peak_time_idx = None;
    for (t, &q) in outlet_discharge_m3s
        .iter()
        .enumerate()
        .take(n_steps)
        .skip(eval_start)
    {
        if q > outlet_discharge_peak_m3s {
            outlet_discharge_peak_m3s = q;
            outlet_discharge_peak_time_idx = Some(t);
        }
    }

    RegionalRiverLakeSolution {
        slopes_deg,
        drainage_area_km2,
        routed_discharge_peak_m3s,
        flow_to_iy,
        flow_to_ix,
        cell_routed_discharge_m3s: cell_routed,
        outlet_cell_idx,
        outlet_lat,
        outlet_lon,
        outlet_discharge_m3s,
        outlet_discharge_peak_m3s,
        outlet_discharge_peak_time_idx,
        basin_outlet_idx,
        outlets,
        domain_total_outflow_m3s,
        bankfull_discharge_m3s,
        peak_stage_ratio,
        cell_flood_depth_m,
        peak_flood_depth_m,
        storage_at_t0_m3,
    }
}

/// Slice a genuine global/regional `DEF_UnitCatchment_file` (`RiverNetwork::read`) onto
/// `grid`'s active domain and execute `GridRiverLakeFlow` (`RiverModel`) when at least
/// 50% of active grid cells are covered by official unit-catchment reaches.
pub fn try_solve_regional_with_unitcatchment_file(
    unitcatchment_nc: &Path,
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
    warm_channel_storage_m3: Option<&[f64]>,
) -> Result<Option<RegionalRiverLakeSolution>> {
    let ny = grid.ny();
    let nx = grid.nx();
    let n = ny * nx;
    let n_steps = grid
        .spec
        .active_cells()
        .first()
        .and_then(|&(iy, ix, _, _)| grid.cell_data[iy * nx + ix].as_ref())
        .map(|h| h.time.len())
        .unwrap_or(0);
    let active_total = grid.spec.active_count();
    if active_total == 0 {
        return Ok(Some(empty_regional_solution(n, n_steps)));
    }

    let full = load_official_unitcatchment_network(unitcatchment_nc)?;
    if full.is_empty() || full.nlon == 0 || full.nlat == 0 {
        return Ok(None);
    }

    let dlat_uc = 180.0 / (full.nlat as f64);
    let dlon_uc = 360.0 / (full.nlon as f64);
    let grid_dlat = if ny > 1 {
        (grid.spec.lats[ny - 1] - grid.spec.lats[0]).abs() / ((ny - 1) as f64)
    } else {
        grid.spec.step_deg.max(0.05)
    };
    let grid_dlon = if nx > 1 {
        (grid.spec.lons[nx - 1] - grid.spec.lons[0]).abs() / ((nx - 1) as f64)
    } else {
        grid.spec.step_deg.max(0.05)
    };
    let lat_tol = grid_dlat.max(dlat_uc) * 0.75;
    let lon_tol = grid_dlon.max(dlon_uc) * 0.75;

    let min_lat = grid.spec.lats.iter().copied().fold(f64::INFINITY, f64::min) - lat_tol;
    let max_lat = grid
        .spec
        .lats
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max)
        + lat_tol;

    let active_cells: Vec<(usize, f64, f64)> = (0..n)
        .filter(|&idx| grid.spec.active_mask[idx])
        .map(|idx| (idx, grid.spec.lats[idx / nx], grid.spec.lons[idx % nx]))
        .collect();

    let lon_delta = |a: f64, b: f64| -> f64 {
        let mut d = (a - b).abs() % 360.0;
        if d > 180.0 {
            d = 360.0 - d;
        }
        d
    };

    let mut best_for_flat: HashMap<usize, usize> = HashMap::new();
    let mut all_matched_uc: Vec<(usize, usize)> = Vec::new();

    for u_full in 0..full.len() {
        let lat_uc = 90.0 - (f64::from(full.y[u_full]) - 0.5) * dlat_uc;
        if lat_uc < min_lat || lat_uc > max_lat {
            continue;
        }
        let lon_uc = -180.0 + (f64::from(full.x[u_full]) - 0.5) * dlon_uc;

        let mut best_cell: Option<(f64, usize)> = None;
        for &(flat_idx, cell_lat, cell_lon) in &active_cells {
            let dlat = (lat_uc - cell_lat).abs();
            if dlat > lat_tol {
                continue;
            }
            let dlon = lon_delta(lon_uc, cell_lon);
            if dlon > lon_tol {
                continue;
            }
            let dist2 = dlat * dlat + dlon * dlon;
            if best_cell.is_none_or(|(bd2, _)| dist2 < bd2) {
                best_cell = Some((dist2, flat_idx));
            }
        }
        let Some((_, flat_idx)) = best_cell else {
            continue;
        };
        all_matched_uc.push((u_full, flat_idx));
        best_for_flat
            .entry(flat_idx)
            .and_modify(|prev_u| {
                let better = full.rivstomax[u_full]
                    .total_cmp(&full.rivstomax[*prev_u])
                    .then_with(|| full.area[u_full].total_cmp(&full.area[*prev_u]))
                    .is_gt();
                if better {
                    *prev_u = u_full;
                }
            })
            .or_insert(u_full);
    }

    if best_for_flat.is_empty() || best_for_flat.len() * 2 < active_total {
        return Ok(None);
    }

    let mut matched_pairs: Vec<(usize, usize)> = best_for_flat.into_iter().collect();
    matched_pairs.sort_by_key(|&(flat_idx, _)| flat_idx);
    let m = matched_pairs.len();

    let mut active_sub_flat = Vec::with_capacity(m);
    let mut sub_of_flat = vec![None; n];
    for (u_sub, &(flat_idx, _)) in matched_pairs.iter().enumerate() {
        active_sub_flat.push(flat_idx);
        sub_of_flat[flat_idx] = Some(u_sub);
    }

    let mut full_to_sub: HashMap<usize, usize> = HashMap::with_capacity(all_matched_uc.len());
    for &(u_full, flat_idx) in &all_matched_uc {
        if let Some(u_sub) = sub_of_flat[flat_idx] {
            full_to_sub.insert(u_full, u_sub);
        }
    }

    let mut seq_next = vec![RIVER_MOUTH; m];
    for (u_sub, &(_, u_full)) in matched_pairs.iter().enumerate() {
        let raw_next = full.next[u_full];
        if raw_next < 0 {
            seq_next[u_sub] = if raw_next == INLAND_DEPRESSION {
                INLAND_DEPRESSION
            } else {
                RIVER_MOUTH
            };
            continue;
        }
        let mut curr = raw_next as usize;
        let mut resolved = RIVER_MOUTH;
        for _ in 0..8 {
            if let Some(&dn_sub) = full_to_sub.get(&curr) {
                if dn_sub != u_sub {
                    resolved = dn_sub as i32;
                    break;
                }
            }
            let nxt = full.next.get(curr).copied().unwrap_or(RIVER_MOUTH);
            if nxt < 0 {
                resolved = RIVER_MOUTH;
                break;
            }
            curr = nxt as usize;
        }
        seq_next[u_sub] = resolved;
    }

    // Break any cycle created by grid aggregation
    let mut state_dfs = vec![0u8; m];
    for start in 0..m {
        if state_dfs[start] != 0 {
            continue;
        }
        let mut path = Vec::new();
        let mut curr = start;
        loop {
            state_dfs[curr] = 1;
            path.push(curr);
            let nxt = seq_next[curr];
            if nxt < 0 {
                break;
            }
            let dn = nxt as usize;
            if state_dfs[dn] == 1 {
                seq_next[curr] = RIVER_MOUTH;
                break;
            }
            if state_dfs[dn] == 2 {
                break;
            }
            curr = dn;
        }
        for node in path {
            state_dfs[node] = 2;
        }
    }

    // Kahn's topological ordering (headwaters -> downstream sinks)
    let mut in_deg = vec![0usize; m];
    for &nxt in &seq_next {
        if nxt >= 0 {
            in_deg[nxt as usize] += 1;
        }
    }
    let mut queue: VecDeque<usize> = (0..m).filter(|&u| in_deg[u] == 0).collect();
    let mut topo_uc = Vec::with_capacity(m);
    while let Some(u) = queue.pop_front() {
        topo_uc.push(u);
        if seq_next[u] >= 0 {
            let dn = seq_next[u] as usize;
            in_deg[dn] -= 1;
            if in_deg[dn] == 0 {
                queue.push_back(dn);
            }
        }
    }
    if topo_uc.len() < m {
        for u in 0..m {
            if !topo_uc.contains(&u) {
                topo_uc.push(u);
            }
        }
    }

    let (dy_m, dx_m) = cell_spacing_m(grid);
    let raw_elev = fill_missing_elevations(grid);
    let mut slopes_deg = vec![0.0_f64; n];
    let mut flow_to_iy = vec![None; n];
    let mut flow_to_ix = vec![None; n];
    let mut drainage_area_km2 = vec![0.0_f64; n];

    let mut x_coord = Vec::with_capacity(m);
    let mut y_coord = Vec::with_capacity(m);
    let mut rivelv = Vec::with_capacity(m);
    let mut rivhgt = Vec::with_capacity(m);
    let mut rivlen = Vec::with_capacity(m);
    let mut rivman = Vec::with_capacity(m);
    let mut rivwth = Vec::with_capacity(m);
    let mut rivstomax = Vec::with_capacity(m);
    let mut uc_area_m2 = Vec::with_capacity(m);
    let mut curves = Vec::with_capacity(m);

    for (u_sub, &(flat_idx, u_full)) in matched_pairs.iter().enumerate() {
        let iy = flat_idx / nx;
        let ix = flat_idx % nx;
        x_coord.push((ix + 1) as i32);
        y_coord.push((iy + 1) as i32);
        slopes_deg[flat_idx] = compute_cell_max_raw_slope_deg(
            iy,
            ix,
            ny,
            nx,
            &grid.spec.active_mask,
            &raw_elev,
            dy_m,
            dx_m[iy],
        );
        if seq_next[u_sub] >= 0 {
            let dn_flat = active_sub_flat[seq_next[u_sub] as usize];
            flow_to_iy[flat_idx] = Some(dn_flat / nx);
            flow_to_ix[flat_idx] = Some(dn_flat % nx);
        }

        let area_val = full.area[u_full].max(1.0e5);
        rivelv.push(full.rivelv[u_full]);
        rivhgt.push(full.rivhgt[u_full].max(0.2));
        rivlen.push(full.rivlen[u_full].max(250.0));
        rivman.push(full.rivman[u_full].max(0.01));
        rivwth.push(full.rivwth[u_full].max(1.0));
        rivstomax.push(full.rivstomax[u_full].max(1.0));
        uc_area_m2.push(area_val);
        curves.push(full.curves[u_full].clone());
    }

    for &u in &topo_uc {
        let flat_idx = active_sub_flat[u];
        drainage_area_km2[flat_idx] += uc_area_m2[u] / 1_000_000.0;
        if seq_next[u] >= 0 {
            let dn_flat = active_sub_flat[seq_next[u] as usize];
            drainage_area_km2[dn_flat] += drainage_area_km2[flat_idx];
        }
    }

    let mut bankfull_discharge_m3s = vec![0.0_f64; n];
    for (u, &flat_idx) in active_sub_flat.iter().enumerate() {
        let dn_elv = (seq_next[u] >= 0).then(|| rivelv[seq_next[u] as usize]);
        bankfull_discharge_m3s[flat_idx] = compute_bankfull_discharge(
            rivwth[u],
            rivhgt[u],
            rivman[u],
            rivlen[u],
            rivelv[u],
            dn_elv,
            slopes_deg[flat_idx],
        );
    }

    let bedelv_next: Vec<f64> = seq_next
        .iter()
        .map(|&j| {
            if j >= 0 {
                rivelv[j as usize]
            } else {
                colm_core::MISSING
            }
        })
        .collect();
    let outletwth = rivwth.clone();
    let rivare: Vec<f64> = curves.iter().map(|c| c.rivare).collect();
    let (upstream, river_system, river_systems, systems) = assemble_river_systems(&seq_next);
    let inpmat: Vec<Vec<(i64, f64)>> = (0..m)
        .map(|u| {
            let gid = (i64::from(y_coord[u]) - 1) * nx as i64 + i64::from(x_coord[u]);
            vec![(gid, uc_area_m2[u])]
        })
        .collect();

    let network = RiverNetwork {
        x: x_coord,
        y: y_coord,
        next: seq_next.clone(),
        upstream,
        river_system,
        river_systems,
        systems,
        rivelv,
        rivhgt,
        rivlen,
        rivman,
        rivwth,
        rivare,
        rivstomax,
        area: uc_area_m2,
        curves,
        bedelv_next,
        outletwth,
        nlon: nx,
        nlat: ny,
        inpmat,
    };
    let routing = build_one_to_one_routing(&network.x, &network.y, nx, &network.area);

    Ok(Some(step_and_summarize_regional_river_model(
        grid,
        regional_colm,
        t0_index,
        warm_channel_storage_m3,
        &active_sub_flat,
        &topo_uc,
        &seq_next,
        slopes_deg,
        drainage_area_km2,
        flow_to_iy,
        flow_to_ix,
        bankfull_discharge_m3s,
        network,
        routing,
    )))
}

/// Solve native CoLM `GridRiverLakeFlow` shallow-water river-lake routing and 10-layer
/// `FloodplainCurve` inundation across all active cells in `grid`, with optional
/// antecedent warm-restarted channel storage hydration (`m^3`) at `T0`.
///
/// Prefers an external official `DEF_UnitCatchment_file` when discovered via
/// `resolve_unitcatchment_file(None)`, and otherwise derives a Priority-Flood D8 network.
pub fn solve_regional_grid_riverlake_with_warm(
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
    warm_channel_storage_m3: Option<&[f64]>,
) -> RegionalRiverLakeSolution {
    solve_regional_grid_riverlake_with_runtime(
        grid,
        regional_colm,
        t0_index,
        warm_channel_storage_m3,
        None,
    )
}

/// Runtime-aware variant of `solve_regional_grid_riverlake_with_warm` that checks
/// `runtime_dir` (when configured) for an official `DEF_UnitCatchment_file`
/// before falling back to automated Priority-Flood D8 conditioning.
pub fn solve_regional_grid_riverlake_with_runtime(
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
    warm_channel_storage_m3: Option<&[f64]>,
    runtime_dir: Option<&Path>,
) -> RegionalRiverLakeSolution {
    if let Some(uc_path) = resolve_unitcatchment_file(runtime_dir) {
        if let Ok(Some(solution)) = try_solve_regional_with_unitcatchment_file(
            &uc_path,
            grid,
            regional_colm,
            t0_index,
            warm_channel_storage_m3,
        ) {
            return solution;
        }
    }

    let ny = grid.ny();
    let nx = grid.nx();
    let n = ny * nx;
    let n_steps = grid
        .spec
        .active_cells()
        .first()
        .and_then(|&(iy, ix, _, _)| grid.cell_data[iy * nx + ix].as_ref())
        .map(|h| h.time.len())
        .unwrap_or(0);

    let active_flat: Vec<usize> = (0..n).filter(|&idx| grid.spec.active_mask[idx]).collect();
    let n_uc = active_flat.len();
    if n_uc == 0 {
        return empty_regional_solution(n, n_steps);
    }

    let mut ucat_of_flat = vec![None; n];
    for (u, &flat_idx) in active_flat.iter().enumerate() {
        ucat_of_flat[flat_idx] = Some(u);
    }

    let (dy_m, dx_m) = cell_spacing_m(grid);
    let raw_elev = fill_missing_elevations(grid);
    let cond_elev = priority_flood_active(ny, nx, &grid.spec.active_mask, &raw_elev);

    let mut slopes_deg = vec![0.0_f64; n];
    let mut flow_to_iy = vec![None; n];
    let mut flow_to_ix = vec![None; n];
    let mut down_flat: Vec<Option<(usize, f64)>> = vec![None; n]; // (nbr_flat, dist_m)
    let mut seq_next = vec![RIVER_MOUTH; n_uc];

    for (u, &idx) in active_flat.iter().enumerate() {
        let iy = idx / nx;
        let ix = idx % nx;
        let cell_dx_m = dx_m[iy];
        let mut max_raw_grad = 0.0_f64;
        let mut best_down: Option<(usize, f64)> = None;
        let mut best_down_grad = 0.0_f64;
        let mut touches_masked_ocean = false;
        let mut has_strictly_lower_active_nbr = false;

        for dy in -1_isize..=1 {
            for dx in -1_isize..=1 {
                if dy == 0 && dx == 0 {
                    continue;
                }
                let ny_i = iy as isize + dy;
                let nx_i = ix as isize + dx;
                if ny_i < 0 || nx_i < 0 || ny_i >= ny as isize || nx_i >= nx as isize {
                    continue;
                }
                let nbr = (ny_i as usize) * nx + (nx_i as usize);
                if !grid.spec.active_mask[nbr] {
                    touches_masked_ocean = true;
                    continue;
                }
                if raw_elev[nbr] < raw_elev[idx] - 0.25 {
                    has_strictly_lower_active_nbr = true;
                }
                let d_y = (dy.unsigned_abs() as f64) * dy_m;
                let d_x = (dx.unsigned_abs() as f64) * cell_dx_m;
                let dist_m = (d_y * d_y + d_x * d_x).sqrt().max(500.0);

                let raw_grad = (raw_elev[idx] - raw_elev[nbr]).abs() / dist_m;
                if raw_grad > max_raw_grad {
                    max_raw_grad = raw_grad;
                }

                let down_drop = cond_elev[idx] - cond_elev[nbr];
                if down_drop > 0.0 {
                    let down_grad = down_drop / dist_m;
                    if down_grad > best_down_grad {
                        best_down_grad = down_grad;
                        best_down = Some((nbr, dist_m));
                    }
                }
            }
        }

        slopes_deg[idx] = max_raw_grad.atan().to_degrees();
        if touches_masked_ocean && raw_elev[idx] <= 35.0 && !has_strictly_lower_active_nbr {
            seq_next[u] = RIVER_MOUTH;
        } else if let Some((nbr_flat, dist_m)) = best_down {
            let nbr_u = ucat_of_flat[nbr_flat].expect("neighbor must be active");
            seq_next[u] = nbr_u as i32;
            down_flat[idx] = Some((nbr_flat, dist_m));
            flow_to_iy[idx] = Some(nbr_flat / nx);
            flow_to_ix[idx] = Some(nbr_flat % nx);
        } else if touches_outside_mask(ny, nx, &grid.spec.active_mask, iy, ix) {
            seq_next[u] = RIVER_MOUTH;
        } else {
            seq_next[u] = INLAND_DEPRESSION;
        }
    }

    // Topological order from uplands to terminal mouths/depressions
    let mut topo_uc: Vec<usize> = (0..n_uc).collect();
    topo_uc.sort_by(|&a, &b| {
        cond_elev[active_flat[b]]
            .total_cmp(&cond_elev[active_flat[a]])
            .then_with(|| active_flat[a].cmp(&active_flat[b]))
    });

    // Normalize cell areas so active cell areas match `grid.spec.active_area_km2()`
    let raw_total_m2: f64 = active_flat.iter().map(|&idx| dx_m[idx / nx] * dy_m).sum();
    let target_active_m2 = grid.spec.active_area_km2() * 1_000_000.0;
    let area_scale = if raw_total_m2 > 0.0 && target_active_m2 > 0.0 {
        target_active_m2 / raw_total_m2
    } else {
        1.0
    };

    let uc_area_m2: Vec<f64> = active_flat
        .iter()
        .map(|&idx| (dx_m[idx / nx] * dy_m * area_scale).max(1.0e5))
        .collect();

    let mut drainage_area_km2 = vec![0.0_f64; n];
    for &u in &topo_uc {
        let flat_idx = active_flat[u];
        drainage_area_km2[flat_idx] += uc_area_m2[u] / 1_000_000.0;
        if seq_next[u] >= 0 {
            let dn_flat = active_flat[seq_next[u] as usize];
            drainage_area_km2[dn_flat] += drainage_area_km2[flat_idx];
        }
    }

    // Build native `RiverNetwork` properties (with CFL-safe `rivlen >= 2500m` & monotonic beds)
    let mut x_coord = Vec::with_capacity(n_uc);
    let mut y_coord = Vec::with_capacity(n_uc);
    let mut rivlen = vec![0.0_f64; n_uc];
    let mut rivwth = vec![0.0_f64; n_uc];
    let mut rivhgt = vec![0.0_f64; n_uc];
    let mut rivman = vec![0.0_f64; n_uc];
    let mut rivstomax = vec![0.0_f64; n_uc];

    for (u, &flat_idx) in active_flat.iter().enumerate() {
        let iy = flat_idx / nx;
        let ix = flat_idx % nx;
        x_coord.push((ix + 1) as i32);
        y_coord.push((iy + 1) as i32);

        let len_m = down_flat[flat_idx]
            .map(|(_, d)| d)
            .unwrap_or_else(|| uc_area_m2[u].sqrt())
            .max(MIN_REACH_LEN_M);
        let (w_bf, h_bf, man) =
            channel_dimensions(drainage_area_km2[flat_idx], slopes_deg[flat_idx]);
        rivlen[u] = len_m;
        rivwth[u] = w_bf;
        rivhgt[u] = h_bf;
        rivman[u] = man;
        rivstomax[u] = len_m * w_bf * h_bf;
    }

    // Enforce monotonically decreasing bed elevation `rivelv` downstream and `rivelv >= 0.5m`
    // at mouths so `RIVER_MOUTH` (`height_dn = (-rivelv).max(0)`) acts as free outfall without
    // unphysical sub-sea backwater inflow.
    let mut rivelv = vec![0.5_f64; n_uc];
    for &u in topo_uc.iter().rev() {
        let flat_idx = active_flat[u];
        let base_bed = cond_elev[flat_idx] - rivhgt[u];
        rivelv[u] = if seq_next[u] >= 0 {
            let dn_u = seq_next[u] as usize;
            let min_drop = (0.00015 * rivlen[u]).max(0.05);
            base_bed.max(rivelv[dn_u] + min_drop)
        } else {
            base_bed.max(0.5)
        };
    }

    let bedelv_next: Vec<f64> = seq_next
        .iter()
        .map(|&j| {
            if j >= 0 {
                rivelv[j as usize]
            } else {
                colm_core::MISSING
            }
        })
        .collect();
    let outletwth = rivwth.clone();
    let curves: Vec<FloodplainCurve> = (0..n_uc)
        .map(|u| {
            let flat_idx = active_flat[u];
            build_floodplain_curve(
                rivhgt[u],
                rivstomax[u],
                uc_area_m2[u],
                rivlen[u],
                rivwth[u],
                slopes_deg[flat_idx],
            )
        })
        .collect();
    let rivare: Vec<f64> = curves.iter().map(|c| c.rivare).collect();

    let mut bankfull_discharge_m3s = vec![0.0_f64; n];
    for (u, &flat_idx) in active_flat.iter().enumerate() {
        let dn_elv = (seq_next[u] >= 0).then(|| rivelv[seq_next[u] as usize]);
        bankfull_discharge_m3s[flat_idx] = compute_bankfull_discharge(
            rivwth[u],
            rivhgt[u],
            rivman[u],
            rivlen[u],
            rivelv[u],
            dn_elv,
            slopes_deg[flat_idx],
        );
    }

    let (upstream, river_system, river_systems, systems) = assemble_river_systems(&seq_next);
    let inpmat: Vec<Vec<(i64, f64)>> = (0..n_uc)
        .map(|u| {
            let gid = (i64::from(y_coord[u]) - 1) * nx as i64 + i64::from(x_coord[u]);
            vec![(gid, uc_area_m2[u])]
        })
        .collect();

    let network = RiverNetwork {
        x: x_coord,
        y: y_coord,
        next: seq_next.clone(),
        upstream,
        river_system,
        river_systems,
        systems,
        rivelv,
        rivhgt,
        rivlen,
        rivman,
        rivwth,
        rivare,
        rivstomax,
        area: uc_area_m2,
        curves,
        bedelv_next,
        outletwth,
        nlon: nx,
        nlat: ny,
        inpmat,
    };
    let routing = build_one_to_one_routing(&network.x, &network.y, nx, &network.area);

    step_and_summarize_regional_river_model(
        grid,
        regional_colm,
        t0_index,
        warm_channel_storage_m3,
        &active_flat,
        &topo_uc,
        &seq_next,
        slopes_deg,
        drainage_area_km2,
        flow_to_iy,
        flow_to_ix,
        bankfull_discharge_m3s,
        network,
        routing,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::HourlyData;
    use crate::region::{BoundingBox, RegionalGridSpec, SpatialDomainKind};

    fn synthetic_catchment_grid(elevs: &[f64], rain_mm_h: f64, hours: usize) -> RegionalHourlyGrid {
        let bbox = BoundingBox::validated(33.25, 104.0, 33.75, 104.5).unwrap();
        let spec =
            RegionalGridSpec::build(SpatialDomainKind::Bbox, bbox, Some(0.25), None).unwrap();
        assert_eq!(spec.active_count(), elevs.len());

        let mut active_series = Vec::with_capacity(elevs.len());
        let times: Vec<String> = (0..hours)
            .map(|h| format!("2026-11-{:02}T{:02}:00", 1 + h / 24, h % 24))
            .collect();

        for &el in elevs {
            active_series.push(HourlyData {
                time: times.clone(),
                temperature_2m: vec![Some(14.0); hours],
                dew_point_2m: vec![Some(12.0); hours],
                surface_pressure: vec![Some(850.0); hours],
                precipitation: vec![Some(rain_mm_h); hours],
                wind_speed_10m: vec![Some(3.0); hours],
                shortwave_radiation: vec![Some(100.0); hours],
                cloud_cover: vec![Some(80.0); hours],
                elevation_m: Some(el),
                ..Default::default()
            });
        }
        RegionalHourlyGrid::from_active_series(spec, active_series).unwrap()
    }

    #[test]
    fn native_grid_riverlake_routes_upland_to_outlet_via_hll_shallow_water() {
        let elevs = [
            900.0, 1200.0, 1500.0, 1400.0, 1750.0, 2100.0, 2000.0, 2400.0, 2800.0,
        ];
        let grid = synthetic_catchment_grid(&elevs, 18.0, 48);
        let sol = solve_regional_grid_riverlake(&grid, None, 24);

        assert_eq!(sol.outlet_cell_idx, 0);
        assert_eq!(sol.flow_to_iy[0], None);
        assert_eq!(sol.flow_to_ix[0], None);
        assert!(sol.flow_to_iy[8].is_some() && sol.flow_to_ix[8].is_some());
        assert!((sol.drainage_area_km2[0] - grid.spec.active_area_km2()).abs() < 1e-2);
        assert!(sol.drainage_area_km2[0] > sol.drainage_area_km2[8] * 3.0);
        assert!(sol.outlet_discharge_peak_m3s > sol.routed_discharge_peak_m3s[8]);
        assert_eq!(sol.cell_routed_discharge_m3s.len(), 9);
        assert_eq!(sol.cell_routed_discharge_m3s[0], sol.outlet_discharge_m3s);
        assert_eq!(sol.cell_routed_discharge_m3s[8].len(), 48);
        assert!(sol.slopes_deg[8] > 1.0);
        assert!(sol.storage_at_t0_m3[0] > 0.0);
    }

    #[test]
    fn priority_flood_handles_closed_pit_without_substep_collapse() {
        let elevs = [
            500.0, 500.0, 500.0, 500.0, 100.0, 500.0, 500.0, 500.0, 500.0,
        ];
        let grid = synthetic_catchment_grid(&elevs, 5.0, 24);
        let sol = solve_regional_grid_riverlake(&grid, None, 0);

        assert!(sol.drainage_area_km2.iter().all(|&a| a > 0.0));
        assert!(sol.outlet_discharge_peak_m3s > 0.0);
    }

    #[test]
    fn flat_plain_short_horizon_always_selects_terminal_mouth_as_outlet() {
        let elevs = [15.0, 14.0, 13.0, 16.0, 12.0, 10.0, 18.0, 15.0, 14.0];
        let mut grid = synthetic_catchment_grid(&elevs, 0.2, 4);
        if let Some(ref mut h) = grid.cell_data[6] {
            h.precipitation = vec![Some(15.0), Some(0.1), Some(0.1), Some(0.1)];
        }
        let sol = solve_regional_grid_riverlake(&grid, None, 0);

        assert_eq!(sol.outlet_cell_idx, 5);
        assert_eq!(sol.flow_to_iy[sol.outlet_cell_idx], None);
        assert_eq!(sol.flow_to_ix[sol.outlet_cell_idx], None);
    }

    #[test]
    fn coastal_polygon_separates_estuary_mouths_and_computes_floodplain_curve_depth() {
        let bbox = BoundingBox::validated(22.0, 113.0, 22.5, 113.5).unwrap();
        let mut spec =
            RegionalGridSpec::build(SpatialDomainKind::Bbox, bbox, Some(0.25), None).unwrap();
        spec.active_mask[1] = false;
        let elevs = [12.0, 0.0, 10.0, 90.0, 220.0, 80.0, 260.0, 240.0, 280.0];
        let hours = 24usize;
        let times: Vec<String> = (0..hours)
            .map(|h| format!("2026-11-{:02}T{:02}:00", 1 + h / 24, h % 24))
            .collect();
        let mut active_series = Vec::new();
        for (i, &el) in elevs.iter().enumerate() {
            if !spec.active_mask[i] {
                continue;
            }
            active_series.push(HourlyData {
                time: times.clone(),
                temperature_2m: vec![Some(24.0); hours],
                dew_point_2m: vec![Some(22.0); hours],
                surface_pressure: vec![Some(1005.0); hours],
                precipitation: vec![Some(55.0); hours],
                wind_speed_10m: vec![Some(6.0); hours],
                shortwave_radiation: vec![Some(120.0); hours],
                cloud_cover: vec![Some(90.0); hours],
                elevation_m: Some(el),
                ..Default::default()
            });
        }
        let grid = RegionalHourlyGrid::from_active_series(spec, active_series).unwrap();
        let sol = solve_regional_grid_riverlake(&grid, None, 0);

        assert!(
            sol.outlets.len() >= 2,
            "expected at least 2 independent coastal outlets, got {}",
            sol.outlets.len()
        );
        assert!(
            sol.domain_total_outflow_m3s
                .iter()
                .copied()
                .fold(0.0, f64::max)
                > sol.outlet_discharge_peak_m3s
        );
        let max_fd = sol.peak_flood_depth_m.iter().copied().fold(0.0, f64::max);
        assert!(
            max_fd > 0.05,
            "heavy rainstorm should generate native FloodplainCurve overbank depth > 0.05 m, got {max_fd}"
        );
    }

    #[test]
    fn warm_channel_storage_hydrates_river_state_and_boosts_early_hll_outflow() {
        let elevs = [
            900.0, 1200.0, 1500.0, 1400.0, 1750.0, 2100.0, 2000.0, 2400.0, 2800.0,
        ];
        let grid = synthetic_catchment_grid(&elevs, 2.0, 36);
        let cold = solve_regional_grid_riverlake_with_warm(&grid, None, 24, None);
        let warm_storage = vec![2.5e7_f64; 9];
        let warm = solve_regional_grid_riverlake_with_warm(&grid, None, 24, Some(&warm_storage));

        assert!(
            warm.outlet_discharge_m3s[25] > cold.outlet_discharge_m3s[25],
            "warm RiverState storage at T0 ({}) must produce higher HLL discharge than dry/cold ({})",
            warm.outlet_discharge_m3s[25],
            cold.outlet_discharge_m3s[25],
        );
    }

    #[test]
    fn point_grid_riverlake_steps_single_catchment_cleanly() {
        let rnof = vec![3.5_f64; 24];
        let out = solve_point_grid_riverlake(23.13, 45.0, 2.5, &rnof);
        assert_eq!(out.discharge_m3s.len(), 24);
        assert_eq!(out.flood_depth_m.len(), 24);
        assert_eq!(out.stage_ratio.len(), 24);
        assert!(out.discharge_m3s.iter().copied().fold(0.0, f64::max) > 10.0);
        assert!(out.bankfull_discharge_m3s >= 1.0);
    }

    #[test]
    fn classify_outlet_basin_name_handles_global_mouths_and_southern_western_hemispheres() {
        assert_eq!(
            classify_outlet_basin_name(22.5, 113.6, 1),
            "Pearl River Estuary (珠江口)"
        );
        assert_eq!(
            classify_outlet_basin_name(31.4, 121.8, 1),
            "Yangtze River Estuary (长江口)"
        );
        assert_eq!(
            classify_outlet_basin_name(-0.5, -49.5, 1),
            "Amazon River Estuary (亚马孙河口)"
        );
        assert_eq!(
            classify_outlet_basin_name(29.1, -89.2, 1),
            "Mississippi River Delta (密西西比河口)"
        );
        let sh = classify_outlet_basin_name(-42.35, -73.80, 2);
        assert!(sh.contains("42.35°S") && sh.contains("73.80°W"), "got {sh}");
    }

    #[test]
    fn unitcatchment_nc_subgraph_routes_upland_to_mouth_via_real_river_network_read() {
        let elevs = [
            900.0, 1200.0, 1500.0, 1400.0, 1750.0, 2100.0, 2000.0, 2400.0, 2800.0,
        ];
        let grid = synthetic_catchment_grid(&elevs, 18.0, 48);
        let nx_global = 3600usize;
        let ny_global = 1800usize;
        let dlat_uc = 180.0 / (ny_global as f64);
        let dlon_uc = 360.0 / (nx_global as f64);
        let nlfp = 10usize;
        let inpn = 1usize;
        let nseq = elevs.len();

        let mut seq_x = Vec::with_capacity(nseq);
        let mut seq_y = Vec::with_capacity(nseq);
        for iy in 0..3 {
            for ix in 0..3 {
                let lat = grid.spec.lats[iy];
                let lon = grid.spec.lons[ix];
                let y = (((90.0 - lat) / dlat_uc) + 0.5).round() as i32;
                let x = (((lon + 180.0) / dlon_uc) + 0.5).round() as i32;
                seq_x.push(x);
                seq_y.push(y);
            }
        }
        // 1-based downstream chain converging to outlet 0 (`-9`):
        // 8 -> 5 -> 2 -> 1 -> 0, 7 -> 4 -> 1, 6 -> 3 -> 0
        let seq_next = vec![RIVER_MOUTH, 1, 2, 1, 2, 3, 4, 5, 6];
        let rivelv: Vec<f64> = elevs.iter().map(|&e| e - 3.0).collect();
        let rivhgt = vec![3.0_f64; nseq];
        let rivlen = vec![15_000.0_f64; nseq];
        let rivman = vec![0.032_f64; nseq];
        let rivwth = vec![65.0_f64; nseq];
        let rivstomax: Vec<f64> = (0..nseq)
            .map(|i| rivlen[i] * rivwth[i] * rivhgt[i])
            .collect();
        let area = vec![6.25e8_f64; nseq];
        let mut fldhgt = Vec::with_capacity(nseq * nlfp);
        for _ in 0..nseq {
            for k in 1..=nlfp {
                fldhgt.push(5.0 * (k as f64) / (nlfp as f64));
            }
        }
        let inp_area = area.clone();

        let tmp =
            std::env::temp_dir().join(format!("colm_uc_subgraph_test_{}.nc", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        crate::nc_writer::with_netcdf_lock(|| {
            let mut file = netcdf::create(&tmp)?;
            file.add_dimension("nseqmax", nseq)?;
            file.add_dimension("nx", nx_global)?;
            file.add_dimension("ny", ny_global)?;
            file.add_dimension("nlfp", nlfp)?;
            file.add_dimension("inpn", inpn)?;

            file.add_variable::<i32>("seq_x", &["nseqmax"])?
                .put_values(&seq_x, ..)?;
            file.add_variable::<i32>("seq_y", &["nseqmax"])?
                .put_values(&seq_y, ..)?;
            file.add_variable::<i32>("seq_next", &["nseqmax"])?
                .put_values(&seq_next, ..)?;
            for (name, vals) in [
                ("topo_rivelv", &rivelv),
                ("topo_rivhgt", &rivhgt),
                ("topo_rivlen", &rivlen),
                ("topo_rivman", &rivman),
                ("topo_rivwth", &rivwth),
                ("topo_rivstomax", &rivstomax),
                ("topo_area", &area),
            ] {
                file.add_variable::<f64>(name, &["nseqmax"])?
                    .put_values(vals, ..)?;
            }
            file.add_variable::<f64>("topo_fldhgt", &["nseqmax", "nlfp"])?
                .put_values(&fldhgt, ..)?;
            file.add_variable::<i32>("inpmat_x", &["nseqmax", "inpn"])?
                .put_values(&seq_x, ..)?;
            file.add_variable::<i32>("inpmat_y", &["nseqmax", "inpn"])?
                .put_values(&seq_y, ..)?;
            file.add_variable::<f64>("inpmat_area", &["nseqmax", "inpn"])?
                .put_values(&inp_area, ..)?;
            Ok::<_, netcdf::Error>(())
        })
        .expect("write synthetic unitcatchment NetCDF");

        let sol_opt = try_solve_regional_with_unitcatchment_file(&tmp, &grid, None, 24, None)
            .expect("unitcatchment solve should succeed");
        let _ = std::fs::remove_file(&tmp);

        let sol = sol_opt.expect("unitcatchment file should match 100% of synthetic cells");
        assert_eq!(sol.outlet_cell_idx, 0);
        assert_eq!(sol.flow_to_iy[0], None);
        assert!(sol.flow_to_iy[8].is_some() && sol.flow_to_ix[8].is_some());
        assert!(!sol.outlets.is_empty());
        assert!(
            sol.drainage_area_km2[0] > sol.drainage_area_km2[8] * 3.0,
            "outlet drainage area ({}) should accumulate upstream catchments (> 3x headwater {})",
            sol.drainage_area_km2[0],
            sol.drainage_area_km2[8]
        );
        assert!(
            sol.outlet_discharge_peak_m3s > sol.routed_discharge_peak_m3s[8],
            "outlet discharge ({}) should exceed headwater ({})",
            sol.outlet_discharge_peak_m3s,
            sol.routed_discharge_peak_m3s[8]
        );
    }

    #[test]
    fn point_riverlake_warm_channel_storage_hydrates_initial_discharge_and_captures_t0() {
        let runoff = vec![0.0; 12];
        let cold = solve_point_grid_riverlake_with_warm(31.1, 800.0, 5.0, &runoff, 6, None);
        let warm = solve_point_grid_riverlake_with_warm(31.1, 800.0, 5.0, &runoff, 6, Some(2.5e6));
        assert!(
            warm.discharge_m3s[7] > cold.discharge_m3s[7] + 10.0,
            "warm storage should raise discharge after its state timestamp ({} vs {})",
            warm.discharge_m3s[7],
            cold.discharge_m3s[7]
        );
        assert_eq!(warm.storage_at_t0_m3, 2.5e6);
        assert_eq!(warm.discharge_m3s[6], 0.0);
    }

    #[test]
    fn point_warm_restart_ignores_prior_runoff_and_advances_only_after_snapshot() {
        let mut prior_dry = vec![0.0; 10];
        prior_dry[5..].fill(1.5);
        let mut prior_wet = prior_dry.clone();
        prior_wet[..=4].fill(30.0);
        for storage in [0.0, 123456.0] {
            let dry = solve_point_grid_riverlake_with_warm_at(
                31.1,
                800.0,
                5.0,
                &prior_dry,
                7,
                Some(storage),
                4,
            );
            let wet = solve_point_grid_riverlake_with_warm_at(
                31.1,
                800.0,
                5.0,
                &prior_wet,
                7,
                Some(storage),
                4,
            );
            let shifted = solve_point_grid_riverlake_with_warm_at(
                31.1,
                800.0,
                5.0,
                &prior_dry[4..],
                3,
                Some(storage),
                0,
            );
            assert_eq!(dry.discharge_m3s[4..], wet.discharge_m3s[4..]);
            assert_eq!(dry.discharge_m3s[4..], shifted.discharge_m3s);
            assert_eq!(dry.storage_at_t0_m3, shifted.storage_at_t0_m3);
            let at_snapshot = solve_point_grid_riverlake_with_warm_at(
                31.1,
                800.0,
                5.0,
                &prior_wet,
                4,
                Some(storage),
                4,
            );
            assert_eq!(at_snapshot.storage_at_t0_m3, storage);
        }
    }

    #[test]
    fn regional_warm_restart_preserves_zero_and_snapshot_time_and_skips_missing_cells() {
        let elevs = [
            900.0, 1200.0, 1500.0, 1400.0, 1750.0, 2100.0, 2000.0, 2400.0, 2800.0,
        ];
        let mut dry = synthetic_catchment_grid(&elevs, 0.0, 8);
        let mut wet = dry.clone();
        for h in wet.cell_data.iter_mut().flatten() {
            h.precipitation[..=4].fill(Some(30.0));
        }
        for storage in [0.0, 123456.0] {
            let warm = vec![storage; 9];
            let a = solve_regional_grid_riverlake_with_warm(&dry, None, 4, Some(&warm));
            let b = solve_regional_grid_riverlake_with_warm(&wet, None, 4, Some(&warm));
            assert_eq!(a.storage_at_t0_m3, warm);
            assert_eq!(b.storage_at_t0_m3, warm);
            assert_eq!(a.outlet_discharge_m3s[4..], b.outlet_discharge_m3s[4..]);
            assert_eq!(a.outlet_discharge_m3s[4], 0.0);
        }
        for h in dry.cell_data.iter_mut().flatten() {
            h.precipitation.fill(Some(2.0));
        }
        let cold = solve_regional_grid_riverlake_with_warm(&dry, None, 4, None);
        let missing = solve_regional_grid_riverlake_with_warm(&dry, None, 4, Some(&[f64::NAN; 9]));
        assert_eq!(cold.outlet_discharge_m3s, missing.outlet_discharge_m3s);
        assert_eq!(cold.storage_at_t0_m3, missing.storage_at_t0_m3);
    }
    #[test]
    fn regional_warm_restart_uses_land_snapshot_before_t0() {
        use crate::model_run::{ColmHourlyOutputs, ColmRunMetadata};
        let elevs = [
            900.0, 1200.0, 1500.0, 1400.0, 1750.0, 2100.0, 2000.0, 2400.0, 2800.0,
        ];
        let grid = synthetic_catchment_grid(&elevs, 0.0, 8);
        let start =
            crate::nc_writer::iso_to_epoch_seconds(&grid.cell_data[0].as_ref().unwrap().time[4])
                .unwrap();
        let output = |runoff: Vec<f64>| ColmHourlyOutputs {
            metadata: ColmRunMetadata {
                case_dir: String::new(),
                case_name: String::new(),
                runtime_ms: 0,
                landtype: 1,
                runoff_scheme: 1,
                init_mode: "warm_restart".into(),
                history_files: Vec::new(),
                matched_steps: 3,
                simulation_start_epoch_s: Some(start),
                surface_source: String::new(),
                rawdata_path: None,
                runtime_path: None,
                model_id: None,
                model_revision: None,
                hybrid_enabled: false,
                applied_parameter_count: 0,
                t0_restart_nc: None,
            },
            soil_hydraulics: None,
            rsur_mm_h: Vec::new(),
            rsub_mm_h: Vec::new(),
            rnof_mm_h: runoff,
            qinfl_mm_h: Vec::new(),
            h2osoi_surf_m3m3: Vec::new(),
            h2osoi_root_m3m3: Vec::new(),
            soil_sat_pct: Vec::new(),
            scv_mm: Vec::new(),
            snowdp_m: Vec::new(),
            t_grnd_c: Vec::new(),
            lfevpa_w_m2: Vec::new(),
            fsena_w_m2: Vec::new(),
            rnet_w_m2: Vec::new(),
            etr_mm_h: Vec::new(),
            zwt_m: Vec::new(),
            wa_mm: Vec::new(),
            wdsrf_mm: Vec::new(),
            frcsat: Vec::new(),
            rsur_ie_mm_h: Vec::new(),
            rsur_se_mm_h: Vec::new(),
            forc_snow_mm_h: Vec::new(),
            fevpg_mm_h: Vec::new(),
            fsno: Vec::new(),
            snowmelt_mm_h: Vec::new(),
            soil_liq_layers_m3m3: Vec::new(),
            soil_temp_layers_c: Vec::new(),
        };
        let regional = |out: ColmHourlyOutputs| RegionalColmOutputs {
            domain_mean: out.clone(),
            cell_outputs: vec![Some(out); 9],
            cell_surfaces: vec![None; 9],
            init_diagnostics: Default::default(),
        };
        let mut runoff = vec![0.0; 8];
        runoff[5..].fill(1.5);
        let dry = regional(output(runoff.clone()));
        runoff[..=4].fill(30.0);
        let wet = regional(output(runoff.clone()));
        let mut shifted_grid = grid.clone();
        for h in shifted_grid.cell_data.iter_mut().flatten() {
            h.time = h.time[4..].to_vec();
            h.precipitation = h.precipitation[4..].to_vec();
        }
        let shifted = regional(output(runoff[4..].to_vec()));
        for storage in [0.0, 123456.0] {
            let warm = vec![storage; 9];
            let a = solve_regional_grid_riverlake_with_warm(&grid, Some(&dry), 6, Some(&warm));
            let b = solve_regional_grid_riverlake_with_warm(&grid, Some(&wet), 6, Some(&warm));
            let c = solve_regional_grid_riverlake_with_warm(
                &shifted_grid,
                Some(&shifted),
                2,
                Some(&warm),
            );
            assert_eq!(a.outlet_discharge_m3s[4..], b.outlet_discharge_m3s[4..]);
            assert_eq!(a.outlet_discharge_m3s[4..], c.outlet_discharge_m3s);
            assert_eq!(a.storage_at_t0_m3, c.storage_at_t0_m3);
            assert_ne!(a.storage_at_t0_m3, warm);
            let at_snapshot =
                solve_regional_grid_riverlake_with_warm(&grid, Some(&dry), 4, Some(&warm));
            assert_eq!(at_snapshot.storage_at_t0_m3, warm);
        }
    }
}
