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
use std::collections::{BinaryHeap, HashMap};
use std::path::Path;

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
    RiverNetwork::read(path)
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

fn build_one_to_one_routing(
    x: &[i32],
    y: &[i32],
    nlon: usize,
    area: &[f64],
) -> RunoffRouting {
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

fn classify_outlet_basin_name(lat: f64, lon: f64, rank: usize) -> String {
    if (21.8..=23.2).contains(&lat) && (112.9..=114.2).contains(&lon) {
        "Pearl River Estuary (珠江口)".to_string()
    } else if (23.35..=24.0).contains(&lat) && (116.4..=117.3).contains(&lon) {
        "Hanjiang Estuary (韩江口)".to_string()
    } else if (22.9..=23.35).contains(&lat) && (116.1..=116.9).contains(&lon) {
        "Rongjiang Estuary (榕江口)".to_string()
    } else if (21.4..=22.2).contains(&lat) && (111.5..=112.6).contains(&lon) {
        "Moyangjiang Estuary (漠阳江口)".to_string()
    } else if (20.8..=21.6).contains(&lat) && (110.1..=111.4).contains(&lon) {
        "Jianjiang Estuary (鉴江口)".to_string()
    } else if (20.1..=20.95).contains(&lat) && (109.6..=110.6).contains(&lon) {
        "Leizhou Coast (雷州湾岸)".to_string()
    } else if (22.4..=23.1).contains(&lat) && (114.3..=116.1).contains(&lon) {
        "Eastern Guangdong Coast (粤东海岸)".to_string()
    } else {
        format!("Basin Outlet #{rank} ({lat:.2}°N, {lon:.2}°E)")
    }
}

/// Solve single-point 1-unit-catchment river routing via native CoLM `GridRiverLakeFlow`
/// (`colm_runtime::river::RiverModel` with HLL flux and 10-layer `FloodplainCurve`).
pub fn solve_point_grid_riverlake(
    latitude: f64,
    elevation_m: f64,
    slope_deg: f64,
    runoff_mm_h: &[f64],
) -> PointRiverLakeOutput {
    let n = runoff_mm_h.len();
    let cell_area_m2 =
        625.0_f64 * 1_000_000.0 * latitude.to_radians().cos().abs().max(0.2);
    let cell_area_km2 = cell_area_m2 / 1_000_000.0;
    let rivlen_m = cell_area_m2.sqrt().max(MIN_POINT_REACH_LEN_M);
    let (rivwth_m, rivhgt_m, rivman) = channel_dimensions(cell_area_km2, slope_deg);
    let bed_slope = slope_deg.clamp(0.05, 30.0).to_radians().tan().clamp(2.0e-4, 0.05);
    let bankfull_q = ((1.0 / rivman) * rivwth_m * rivhgt_m.powf(5.0 / 3.0) * bed_slope.sqrt())
        .max(1.0);

    if n == 0 {
        return PointRiverLakeOutput {
            discharge_m3s: Vec::new(),
            flood_depth_m: Vec::new(),
            stage_ratio: Vec::new(),
            bankfull_discharge_m3s: bankfull_q,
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

    let mut discharge_m3s = Vec::with_capacity(n);
    let mut flood_depth_m = Vec::with_capacity(n);
    let mut stage_ratio = Vec::with_capacity(n);
    let included = [true];

    for &rnof_mm_h in runoff_mm_h {
        let rnof_mm_s = [rnof_mm_h.max(0.0) / DT_SECS];
        model
            .step(&rnof_mm_s, None, None, &included, DT_SECS, 2026)
            .expect("single-cell GridRiverLakeFlow step must succeed");
        let dt_acc = model.history.acctime[0].max(1.0);
        let q = (model.history.discharge[0] / dt_acc).max(0.0);
        let w = (model.history.wdsrf[0] / dt_acc).max(0.0);
        let fd = (model.history.flddph[0] / dt_acc).max(0.0);
        model.history.reset();

        discharge_m3s.push(q);
        flood_depth_m.push(fd);
        stage_ratio.push((w / rivhgt_m.max(0.1)).max(0.0));
    }

    PointRiverLakeOutput {
        discharge_m3s,
        flood_depth_m,
        stage_ratio,
        bankfull_discharge_m3s: bankfull_q,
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

/// Solve native CoLM `GridRiverLakeFlow` shallow-water river-lake routing and 10-layer
/// `FloodplainCurve` inundation across all active cells in `grid`, with optional
/// antecedent warm-restarted channel storage hydration (`m^3`) at `T0`.
pub fn solve_regional_grid_riverlake_with_warm(
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
    warm_channel_storage_m3: Option<&[f64]>,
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

    let active_flat: Vec<usize> = (0..n).filter(|&idx| grid.spec.active_mask[idx]).collect();
    let n_uc = active_flat.len();
    if n_uc == 0 {
        return RegionalRiverLakeSolution {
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
        };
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
    let raw_total_m2: f64 = active_flat
        .iter()
        .map(|&idx| dx_m[idx / nx] * dy_m)
        .sum();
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
        let (w_bf, h_bf, man) = channel_dimensions(drainage_area_km2[flat_idx], slopes_deg[flat_idx]);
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
        let slope_eff = if seq_next[u] >= 0 {
            ((rivelv[u] - rivelv[seq_next[u] as usize]) / rivlen[u]).clamp(1.5e-4, 0.08)
        } else {
            slopes_deg[flat_idx]
                .to_radians()
                .tan()
                .clamp(1.5e-4, 0.05)
        };
        let q_bf = ((1.0 / rivman[u])
            * rivwth[u]
            * rivhgt[u].powf(5.0 / 3.0)
            * slope_eff.sqrt())
        .max(1.0);
        bankfull_discharge_m3s[flat_idx] = q_bf;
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
        rivhgt: rivhgt.clone(),
        rivlen: rivlen.clone(),
        rivman,
        rivwth,
        rivare,
        rivstomax: rivstomax.clone(),
        area: uc_area_m2.clone(),
        curves,
        bedelv_next,
        outletwth,
        nlon: nx,
        nlat: ny,
        inpmat,
    };
    let routing = build_one_to_one_routing(&network.x, &network.y, nx, &network.area);

    // Pre-extract hourly local runoff (mm/h) for all active unit catchments
    let mut uc_rnof_mm_h: Vec<Vec<f64>> = Vec::with_capacity(n_uc);
    for &flat_idx in &active_flat {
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

    for &u in &topo_uc {
        let spin_local_m3s = if n_steps == 0 {
            0.0
        } else {
            uc_rnof_mm_h[u][..=spin_end_idx].iter().sum::<f64>() * 1.0e-3 * uc_area_m2[u]
                / DT_SECS
                / spin_count
        };
        let spin_total = spin_acc_m3s[u] + spin_local_m3s;
        if seq_next[u] >= 0 {
            spin_acc_m3s[seq_next[u] as usize] += spin_total;
        }
        let eq_vol = (spin_total * rivlen[u] / 1.6).clamp(0.0, rivstomax[u] * 0.85);
        let init_vol = if eval_start == 0 {
            warm_channel_storage_m3
                .and_then(|arr| arr.get(active_flat[u]).copied())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(eq_vol)
        } else {
            eq_vol
        };
        vol_init[u] = init_vol;
        wdsrf_init[u] = network.curves[u].depth(init_vol);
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
    for &flat_idx in &active_flat {
        cell_routed[flat_idx] = vec![0.0; n_steps];
        cell_flood_depth_m[flat_idx] = vec![0.0; n_steps];
    }

    let mut storage_at_t0_m3 = vec![0.0_f64; n];
    let t0_record_idx = t0_index.min(n_steps.saturating_sub(1));
    let included = vec![true; n_uc];
    let mut runoff_mm_s = vec![0.0_f64; n_uc];

    for t in 0..n_steps {
        if t == eval_start && eval_start > 0 {
            if let Some(warm_arr) = warm_channel_storage_m3 {
                for (u, &flat_idx) in active_flat.iter().enumerate() {
                    if let Some(warm_vol) = warm_arr
                        .get(flat_idx)
                        .copied()
                        .filter(|v| v.is_finite() && *v > 0.0)
                    {
                        river_model.state.volwater[u] = warm_vol;
                        river_model.state.wdsrf[u] = river_model.network.curves[u].depth(warm_vol);
                        river_model.state.veloc[u] = river_model.state.veloc[u].clamp(-5.0, 5.0);
                    }
                }
            }
        }

        for u in 0..n_uc {
            runoff_mm_s[u] = uc_rnof_mm_h[u][t].max(0.0) / DT_SECS;
        }
        river_model
            .step(&runoff_mm_s, None, None, &included, DT_SECS, 2026)
            .expect("regional GridRiverLakeFlow hourly step must succeed");

        for (u, &flat_idx) in active_flat.iter().enumerate() {
            let dt_acc = river_model.history.acctime[u].max(1.0);
            let q = (river_model.history.discharge[u] / dt_acc).max(0.0);
            let fd = (river_model.history.flddph[u] / dt_acc).max(0.0);

            cell_routed[flat_idx][t] = q;
            cell_flood_depth_m[flat_idx][t] = fd;
        }
        if t == t0_record_idx {
            for (u, &flat_idx) in active_flat.iter().enumerate() {
                storage_at_t0_m3[flat_idx] = river_model.state.volwater[u].max(0.0);
            }
        }
        river_model.history.reset();
    }

    // Recompute peak discharge, peak stage ratio (using Q/Q_bf fallback at near-bankfull and
    // wdsrf/rivhgt overbank proxy via flood depth), and peak flood depth over eval_start..n_steps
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

    let mean_cell_area = grid.spec.active_area_km2() / (n_uc as f64);
    let min_major_area = (mean_cell_area * 1.5).min(grid.spec.active_area_km2() * 0.2);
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
            warm.outlet_discharge_m3s[24] > cold.outlet_discharge_m3s[24],
            "warm RiverState storage at T0 ({}) must produce higher HLL discharge than dry/cold ({})",
            warm.outlet_discharge_m3s[24],
            cold.outlet_discharge_m3s[24],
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
}
