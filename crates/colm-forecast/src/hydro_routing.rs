//! Pure-Rust 2D DEM D8 watershed routing and distributed infinite-slope
//! stability (`CoLM-Hydro`) coupled onto regional `CoLM-rs` runoff & soil wetness.
//!
//! Solves:
//! 1. Priority-Flood depression conditioning and D8 steepest-descent flow topology
//!    with cycle-free upland-to-outlet ordering;
//! 2. Analytical mass-conserving Muskingum-Cunge / linear-reservoir hourly routing
//!    of `CoLM-rs` surface + subsurface runoff (`rsur + rsub`, converted to m^3/s);
//! 3. Topographically downscaled Infinite-Slope Factor of Safety (`FoS`) driven by
//!    hourly root-zone pore-water saturation (`soil_sat_pct`).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::model_run::RegionalColmOutputs;
use crate::region::RegionalHourlyGrid;

const METERS_PER_DEG_LAT: f64 = 111_194.9;
const DT_SECS: f64 = 3600.0;
const FOS_CAP: f64 = 5.0;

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

/// Complete coupled 2D catchment routing & distributed slope stability solution.
#[derive(Debug, Clone)]
pub struct RegionalHydroSolution {
    pub slopes_deg: Vec<f64>,
    pub drainage_area_km2: Vec<f64>,
    pub routed_discharge_peak_m3s: Vec<f64>,
    pub slope_fos_min: Vec<f64>,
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
    pub domain_min_slope_fos: Vec<f64>,
    pub min_slope_fos: f64,
    pub min_slope_fos_time_idx: Option<usize>,
}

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

/// Hydrological Priority-Flood depression filling across active catchment cells so
/// every interior upland cell drains monotonically to the catchment boundary.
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
            let is_edge = iy == 0 || iy + 1 == ny || ix == 0 || ix + 1 == nx || {
                let mut touches_outside = false;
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
                            touches_outside = true;
                            break;
                        }
                    }
                    if touches_outside {
                        break;
                    }
                }
                touches_outside
            };
            if is_edge {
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

/// Compute 2D D8 routing, catchment outlet discharge hydrographs, and distributed
/// infinite-slope safety factors (`FoS`) for all active cells in `grid`.
pub fn solve_regional_hydro_coupling(
    grid: &RegionalHourlyGrid,
    regional_colm: Option<&RegionalColmOutputs>,
    t0_index: usize,
) -> RegionalHydroSolution {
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

    let (dy_m, dx_m) = cell_spacing_m(grid);
    let raw_elev = fill_missing_elevations(grid);
    let cond_elev = priority_flood_active(ny, nx, &grid.spec.active_mask, &raw_elev);

    let mut slopes_deg = vec![0.0_f64; n];
    let mut downstream: Vec<Option<(usize, f64, f64)>> = vec![None; n]; // (nbr_idx, reach_len_m, reach_slope)
    let mut flow_to_iy = vec![None; n];
    let mut flow_to_ix = vec![None; n];

    for (iy, &cell_dx_m) in dx_m.iter().enumerate().take(ny) {
        for ix in 0..nx {
            let idx = iy * nx + ix;
            if !grid.spec.active_mask[idx] {
                continue;
            }
            let mut max_raw_grad = 0.0_f64;
            let mut best_down: Option<(usize, f64, f64)> = None;
            let mut best_down_grad = 0.0_f64;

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
                        continue;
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
                            best_down = Some((nbr, dist_m, down_grad.max(0.0005)));
                        }
                    }
                }
            }

            slopes_deg[idx] = max_raw_grad.atan().to_degrees();
            downstream[idx] = best_down;
            if let Some((nbr, _, _)) = best_down {
                flow_to_iy[idx] = Some(nbr / nx);
                flow_to_ix[idx] = Some(nbr % nx);
            }
        }
    }

    // Topological order: strictly descending conditioned elevation guarantees upland-before-outlet
    let mut topo_order: Vec<usize> = (0..n).filter(|&idx| grid.spec.active_mask[idx]).collect();
    topo_order.sort_by(|&a, &b| {
        cond_elev[b]
            .total_cmp(&cond_elev[a])
            .then_with(|| a.cmp(&b))
    });

    // Normalize per-cell contributing area so active cell areas sum to `grid.spec.active_area_km2()`
    // while keeping center-to-center `(dy_m, dx_m)` for D8 slope gradients and Muskingum reach lengths.
    let raw_total_m2: f64 = topo_order.iter().map(|&idx| dx_m[idx / nx] * dy_m).sum();
    let target_active_m2 = grid.spec.active_area_km2() * 1_000_000.0;
    let area_scale = if raw_total_m2 > 0.0 && target_active_m2 > 0.0 {
        target_active_m2 / raw_total_m2
    } else {
        1.0
    };

    let mut drainage_area_km2 = vec![0.0_f64; n];
    for &idx in &topo_order {
        let iy = idx / nx;
        drainage_area_km2[idx] += (dx_m[iy] * dy_m * area_scale) / 1_000_000.0;
        if let Some((nbr, _, _)) = downstream[idx] {
            drainage_area_km2[nbr] += drainage_area_km2[idx];
        }
    }

    let mut cell_inflow: Vec<Vec<f64>> = vec![Vec::new(); n];
    for &idx in &topo_order {
        cell_inflow[idx] = vec![0.0; n_steps];
    }

    let mut cell_routed: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut routed_discharge_peak_m3s = vec![0.0_f64; n];
    let mut slope_fos_min = vec![FOS_CAP; n];
    let mut domain_min_slope_fos = vec![FOS_CAP; n_steps];

    for &idx in &topo_order {
        let iy = idx / nx;
        let area_m2 = dx_m[iy] * dy_m * area_scale;
        let hourly = grid.cell_data[idx].as_ref();
        let colm_cell = regional_colm.and_then(|rc| rc.cell_outputs[idx].as_ref());

        // Local runoff flux (m^3/s) + accumulated upstream inflows
        let (reach_len_m, reach_slope) = downstream[idx]
            .map(|(_, len, slp)| (len, slp))
            .unwrap_or_else(|| (area_m2.sqrt().max(500.0), 0.001));
        let celerity = (0.75 + 2.2 * reach_slope.powf(0.35)).clamp(0.5, 4.5);
        let lag_k_s = (reach_len_m / celerity).max(60.0);
        let alpha = (-DT_SECS / lag_k_s).exp();

        let mut q_out = vec![0.0_f64; n_steps];
        let mut storage_m3 = 0.0_f64;
        let mut cell_fos_min = FOS_CAP;

        // Track antecedent saturation proxy when CoLM-rs did not execute
        let mut api_proxy = 18.0_f64;
        for t in 0..n_steps {
            let precip_mm_h = hourly
                .and_then(|h| h.precipitation.get(t).copied().flatten())
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .max(0.0);
            api_proxy = api_proxy * 0.96 + precip_mm_h;

            let rnof_mm_h = if let Some(colm) = colm_cell {
                colm.rnof_mm_h.get(t).copied().unwrap_or(0.0).max(0.0)
            } else {
                // Lightweight proxy when model execution is skipped
                let frac = (api_proxy / 110.0).clamp(0.06, 0.72);
                precip_mm_h * frac
            };

            let sat_pct = if let Some(colm) = colm_cell {
                colm.soil_sat_pct.get(t).copied().unwrap_or(35.0)
            } else {
                (18.0 + api_proxy * 0.75).clamp(15.0, 95.0)
            };

            let fos = compute_infinite_slope_fos(slopes_deg[idx], sat_pct);
            if fos < domain_min_slope_fos[t] {
                domain_min_slope_fos[t] = fos;
            }
            if t >= eval_start && fos < cell_fos_min {
                cell_fos_min = fos;
            }

            let q_local_m3s = rnof_mm_h * 1e-3 * area_m2 / DT_SECS;
            let total_in_m3s = q_local_m3s + cell_inflow[idx][t];
            if t == 0 {
                storage_m3 = lag_k_s * total_in_m3s;
                q_out[t] = total_in_m3s;
            } else {
                let next_storage = alpha * storage_m3 + (1.0 - alpha) * lag_k_s * total_in_m3s;
                let routed = (total_in_m3s - (next_storage - storage_m3) / DT_SECS).max(0.0);
                storage_m3 = next_storage;
                q_out[t] = routed;
            }
        }

        slope_fos_min[idx] = cell_fos_min;
        let peak_q = q_out[eval_start..].iter().copied().fold(0.0_f64, f64::max);
        routed_discharge_peak_m3s[idx] = peak_q;

        if let Some((nbr, _, _)) = downstream[idx] {
            for t in 0..n_steps {
                cell_inflow[nbr][t] += q_out[t];
            }
        }
        cell_routed[idx] = q_out;
    }

    // Identify main hydrologic catchment outlet among terminal sinks (`downstream[idx].is_none()`).
    // Rank by largest drained catchment area first (then peak routed discharge) so short-horizon
    // travel-time lag or linear-reservoir attenuation never mislabels an upland cell as the outlet.
    let mut outlet_cell_idx = topo_order.last().copied().unwrap_or(0);
    let mut best_area = -1.0_f64;
    let mut best_q = -1.0_f64;
    for &idx in &topo_order {
        if downstream[idx].is_some() {
            continue;
        }
        let a = drainage_area_km2[idx];
        let q = routed_discharge_peak_m3s[idx];
        if a > best_area + 1e-3 || ((a - best_area).abs() <= 1e-3 && q > best_q) {
            best_area = a;
            best_q = q;
            outlet_cell_idx = idx;
        }
    }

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
    let mut min_slope_fos = FOS_CAP;
    let mut min_slope_fos_time_idx = None;

    for t in eval_start..n_steps {
        let q = outlet_discharge_m3s[t];
        if q > outlet_discharge_peak_m3s {
            outlet_discharge_peak_m3s = q;
            outlet_discharge_peak_time_idx = Some(t);
        }
        let fos = domain_min_slope_fos[t];
        if fos < min_slope_fos {
            min_slope_fos = fos;
            min_slope_fos_time_idx = Some(t);
        }
    }

    RegionalHydroSolution {
        slopes_deg,
        drainage_area_km2,
        routed_discharge_peak_m3s,
        slope_fos_min,
        flow_to_iy,
        flow_to_ix,
        cell_routed_discharge_m3s: cell_routed,
        outlet_cell_idx,
        outlet_lat,
        outlet_lon,
        outlet_discharge_m3s,
        outlet_discharge_peak_m3s,
        outlet_discharge_peak_time_idx,
        domain_min_slope_fos,
        min_slope_fos,
        min_slope_fos_time_idx,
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
    fn d8_routing_accumulates_upland_runoff_and_destabilizes_steep_saturated_slopes() {
        // 3x3 sloping mountain basin draining from NW corner (2800 m) down to SE outlet (900 m)
        let elevs = [
            900.0, 1200.0,
            1500.0, // iy=0 (south row: SE=(0,2)? Wait: higher index = north, lower = south)
            1400.0, 1750.0, 2100.0, // note (0,0)=900 is lowest SW outlet
            2000.0, 2400.0, 2800.0,
        ];
        let grid = synthetic_catchment_grid(&elevs, 18.0, 48);
        let sol = solve_regional_hydro_coupling(&grid, None, 24);

        // Lowest cell (iy=0, ix=0 -> idx 0, 900 m) accumulates upstream runoff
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

        // Steep upland slopes exhibit depressed FoS under prolonged rainfall saturation
        assert!(sol.slopes_deg[8] > 1.0);
        assert!(sol.min_slope_fos < 2.2);
        // Flat alluvial slope stays capped safe at 5.0
        assert_eq!(compute_infinite_slope_fos(0.05, 95.0), 5.0);
    }

    #[test]
    fn priority_flood_handles_closed_pit_without_infinite_loops() {
        // Center cell (idx 4) is a closed pit lower than all 8 neighbors
        let elevs = [
            500.0, 500.0, 500.0, 500.0, 100.0, 500.0, 500.0, 500.0, 500.0,
        ];
        let grid = synthetic_catchment_grid(&elevs, 5.0, 24);
        let sol = solve_regional_hydro_coupling(&grid, None, 0);

        // Should terminate cleanly with strictly positive drainage area across all cells
        assert!(sol.drainage_area_km2.iter().all(|&a| a > 0.0));
        assert!(sol.outlet_discharge_peak_m3s > 0.0);
    }

    #[test]
    fn flat_plain_short_horizon_always_selects_terminal_sink_as_outlet() {
        // Gentle alluvial plain draining monotonically toward SE-ish cell (iy=1, ix=2 => idx=5, 10.0m)
        // Over a short 4h window with upland burst, travel-time lag must not mislabel an upland cell as outlet.
        let elevs = [15.0, 14.0, 13.0, 16.0, 12.0, 10.0, 18.0, 15.0, 14.0];
        let mut grid = synthetic_catchment_grid(&elevs, 0.2, 4);
        // Inject brief headwater pulse at idx=6 while downstream cells stay dry
        if let Some(ref mut h) = grid.cell_data[6] {
            h.precipitation = vec![Some(15.0), Some(0.1), Some(0.1), Some(0.1)];
        }
        let sol = solve_regional_hydro_coupling(&grid, None, 0);

        assert_eq!(sol.outlet_cell_idx, 5);
        assert_eq!(sol.flow_to_iy[sol.outlet_cell_idx], None);
        assert_eq!(sol.flow_to_ix[sol.outlet_cell_idx], None);
    }
}
