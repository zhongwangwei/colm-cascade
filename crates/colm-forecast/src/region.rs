//! Regional & watershed spatial domain modeling, adaptive grid construction,
//! point-in-polygon catchment masking, and spatial hazard aggregation.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

use crate::client::{EnsembleMemberForcing, HourlyData};
use crate::hazard::HazardAssessment;

const EARTH_RADIUS_KM: f64 = 6371.0088;
const DEFAULT_MAX_CELLS: usize = 64;
const HARD_MAX_CELLS: usize = 1024;

/// Supported spatial domain geometries for forecast execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpatialDomainKind {
    Point,
    Bbox,
    Watershed,
}

impl SpatialDomainKind {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "point" | "site" => Ok(Self::Point),
            "bbox" | "box" | "grid" | "region" => Ok(Self::Bbox),
            "watershed" | "catchment" | "basin" => Ok(Self::Watershed),
            other => {
                bail!("Invalid spatial mode '{other}'; expected 'point', 'bbox', or 'watershed'")
            }
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Point => "point",
            Self::Bbox => "bbox",
            Self::Watershed => "watershed",
        }
    }
}

/// Geographic bounding box in WGS84 degrees `[south, west, north, east]`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BoundingBox {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

impl BoundingBox {
    pub fn validated(south: f64, west: f64, north: f64, east: f64) -> Result<Self> {
        if ![south, west, north, east].into_iter().all(f64::is_finite) {
            bail!("Bounding box contains non-finite coordinates");
        }
        if south < -90.0 || north > 90.0 || south >= north {
            bail!("Invalid latitude bounds [{south}, {north}]; require -90 <= south < north <= 90");
        }
        if west < -180.0 || east > 180.0 || west >= east {
            bail!("Invalid longitude bounds [{west}, {east}]; require -180 <= west < east <= 180");
        }
        let dlat = north - south;
        let dlon = east - west;
        if dlat < 0.05 || dlon < 0.05 {
            bail!("Bounding box span ({dlat:.3} deg x {dlon:.3} deg) must be at least 0.05 deg");
        }
        Ok(Self {
            south,
            west,
            north,
            east,
        })
    }

    /// Derive a validated bounding box covering a polygon `[lat, lon][]`.
    pub fn from_polygon(poly: &[[f64; 2]]) -> Result<Self> {
        if poly.len() < 3 {
            bail!("Watershed polygon requires at least 3 vertices");
        }
        let mut south = f64::INFINITY;
        let mut north = f64::NEG_INFINITY;
        let mut west = f64::INFINITY;
        let mut east = f64::NEG_INFINITY;
        for &[lat, lon] in poly {
            if !lat.is_finite() || !lon.is_finite() {
                bail!("Watershed polygon contains non-finite coordinate");
            }
            south = south.min(lat);
            north = north.max(lat);
            west = west.min(lon);
            east = east.max(lon);
        }
        Self::validated(south, west, north, east)
    }

    pub fn center(self) -> (f64, f64) {
        (
            0.5 * (self.south + self.north),
            0.5 * (self.west + self.east),
        )
    }

    pub fn approx_area_km2(self) -> f64 {
        let dlon_rad = (self.east - self.west).to_radians();
        let sin_diff = (self.north.to_radians().sin() - self.south.to_radians().sin()).abs();
        EARTH_RADIUS_KM * EARTH_RADIUS_KM * dlon_rad * sin_diff
    }
}

fn point_on_segment(py: f64, px: f64, ay: f64, ax: f64, by: f64, bx: f64) -> bool {
    const EPS: f64 = 1e-9;
    let cross = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
    let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
    if cross.abs() > EPS * len.max(1.0) {
        return false;
    }
    py >= ay.min(by) - EPS
        && py <= ay.max(by) + EPS
        && px >= ax.min(bx) - EPS
        && px <= ax.max(bx) + EPS
}

/// Ray-casting point-in-polygon check (inclusive of boundary edges/vertices) where polygon vertices are `[lat, lon]`.
pub fn point_in_polygon(lat: f64, lon: f64, poly: &[[f64; 2]]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (yi, xi) = (poly[i][0], poly[i][1]);
        let (yj, xj) = (poly[j][0], poly[j][1]);
        if point_on_segment(lat, lon, yi, xi, yj, xj) {
            return true;
        }
        let crosses_lat = (yi > lat) != (yj > lat);
        if crosses_lat {
            let x_intersect = (xj - xi) * (lat - yi) / (yj - yi) + xi;
            if lon < x_intersect {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Decimate a polygon ring `[[lat, lon], ...]` uniformly to at most `max_vertices` (>= 3).
pub fn decimate_polygon_lat_lon(ring: &[[f64; 2]], max_vertices: usize) -> Vec<[f64; 2]> {
    let cap = max_vertices.max(3);
    if ring.len() <= cap {
        return ring.to_vec();
    }
    let mut out = Vec::with_capacity(cap);
    for i in 0..cap {
        let idx = (i * ring.len()) / cap;
        out.push(ring[idx]);
    }
    out
}

fn ring_area_deg2(poly: &[[f64; 2]]) -> f64 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let [lat_a, lon_a] = poly[i];
        let [lat_b, lon_b] = poly[(i + 1) % poly.len()];
        sum += lon_a * lat_b - lon_b * lat_a;
    }
    (sum * 0.5).abs()
}

fn parse_geojson_ring(ring_val: &Value) -> Option<Vec<[f64; 2]>> {
    let arr = ring_val.as_array()?;
    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(arr.len());
    for item in arr {
        let pair = item.as_array()?;
        let lon = pair.first()?.as_f64()?;
        let lat = pair.get(1)?.as_f64()?;
        if !lat.is_finite()
            || !lon.is_finite()
            || !(-90.0..=90.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
        {
            continue;
        }
        if let Some(prev) = pts.last() {
            if (prev[0] - lat).abs() < 1e-9 && (prev[1] - lon).abs() < 1e-9 {
                continue;
            }
        }
        pts.push([lat, lon]);
    }
    if pts.len() >= 4 {
        if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
            if (first[0] - last[0]).abs() < 1e-9 && (first[1] - last[1]).abs() < 1e-9 {
                pts.pop();
            }
        }
    }
    if pts.len() >= 3 {
        Some(pts)
    } else {
        None
    }
}

fn collect_geojson_outer_rings(node: &Value, out: &mut Vec<Vec<[f64; 2]>>) {
    let Some(kind) = node.get("type").and_then(Value::as_str) else {
        return;
    };
    match kind {
        "FeatureCollection" => {
            if let Some(features) = node.get("features").and_then(Value::as_array) {
                for feat in features {
                    collect_geojson_outer_rings(feat, out);
                }
            }
        }
        "Feature" => {
            if let Some(geom) = node.get("geometry") {
                collect_geojson_outer_rings(geom, out);
            }
        }
        "GeometryCollection" => {
            if let Some(geoms) = node.get("geometries").and_then(Value::as_array) {
                for geom in geoms {
                    collect_geojson_outer_rings(geom, out);
                }
            }
        }
        "Polygon" => {
            if let Some(outer) = node
                .get("coordinates")
                .and_then(Value::as_array)
                .and_then(|rings| rings.first())
                .and_then(parse_geojson_ring)
            {
                out.push(outer);
            }
        }
        "MultiPolygon" => {
            if let Some(polys) = node.get("coordinates").and_then(Value::as_array) {
                for poly in polys {
                    if let Some(outer) = poly
                        .as_array()
                        .and_then(|rings| rings.first())
                        .and_then(parse_geojson_ring)
                    {
                        out.push(outer);
                    }
                }
            }
        }
        _ => {}
    }
}

/// Extract the largest Polygon outer ring from a GeoJSON `Polygon`, `MultiPolygon`,
/// `Feature`, or `FeatureCollection` as `[lat, lon]` WGS84 coordinates.
pub fn parse_geojson_polygon_lat_lon(json_str: &str, max_vertices: usize) -> Result<Vec<[f64; 2]>> {
    let root: Value = serde_json::from_str(json_str).context("Invalid GeoJSON payload")?;
    let mut rings = Vec::new();
    collect_geojson_outer_rings(&root, &mut rings);
    let best = rings
        .into_iter()
        .max_by(|a, b| ring_area_deg2(a).total_cmp(&ring_area_deg2(b)))
        .context("GeoJSON contains no valid Polygon or MultiPolygon outer ring")?;
    BoundingBox::from_polygon(&best)?;
    Ok(decimate_polygon_lat_lon(&best, max_vertices))
}

/// Regular lat-lon evaluation mesh covering a regional bounding box or masked watershed.
#[derive(Debug, Clone)]
pub struct RegionalGridSpec {
    pub mode: SpatialDomainKind,
    pub bbox: BoundingBox,
    pub step_deg: f64,
    pub lats: Vec<f64>,
    pub lons: Vec<f64>,
    /// Row-major (`iy * nx + ix`) active-cell mask (`true` = simulated land/catchment cell).
    pub active_mask: Vec<bool>,
    pub polygon: Vec<[f64; 2]>,
}

fn round_grid_coord(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

fn build_axis(min_v: f64, max_v: f64, step: f64) -> Vec<f64> {
    let span = (max_v - min_v).max(0.0);
    let count = ((span / step).floor() as usize) + 1;
    let n = count.clamp(1, 64);
    if n == 1 {
        return vec![round_grid_coord(0.5 * (min_v + max_v))];
    }
    // Distribute evenly if bbox isn't an exact multiple of step, anchored inside bbox.
    let actual_step = span / ((n - 1) as f64);
    (0..n)
        .map(|i| round_grid_coord(min_v + (i as f64) * actual_step))
        .collect()
}

impl RegionalGridSpec {
    /// Construct an evaluation mesh cleanly quantized around NWP 0.25 deg grid increments.
    pub fn build(
        mode: SpatialDomainKind,
        bbox: BoundingBox,
        requested_step_deg: Option<f64>,
        polygon: Option<Vec<[f64; 2]>>,
    ) -> Result<Self> {
        if mode == SpatialDomainKind::Point {
            bail!("RegionalGridSpec::build requires bbox or watershed mode");
        }
        let poly = polygon.unwrap_or_default();
        if mode == SpatialDomainKind::Watershed && poly.len() < 3 {
            bail!("Watershed spatial mode requires a polygon with at least 3 vertices");
        }

        let candidates = [0.25_f64, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 5.0];
        let mut chosen_step = if let Some(req) = requested_step_deg {
            if !req.is_finite() || req < 0.05 {
                bail!("Requested grid step must be >= 0.05 deg");
            }
            req
        } else {
            let mut picked = *candidates.last().unwrap();
            for &c in &candidates {
                let ny = (((bbox.north - bbox.south) / c).floor() as usize) + 1;
                let nx = (((bbox.east - bbox.west) / c).floor() as usize) + 1;
                if ny * nx <= DEFAULT_MAX_CELLS {
                    picked = c;
                    break;
                }
            }
            picked
        };

        let mut lats = build_axis(bbox.south, bbox.north, chosen_step);
        let mut lons = build_axis(bbox.west, bbox.east, chosen_step);

        // Enforce hard safety cap so interactive browser/desktop runs remain bounded.
        while lats.len() * lons.len() > HARD_MAX_CELLS {
            chosen_step *= 1.5;
            lats = build_axis(bbox.south, bbox.north, chosen_step);
            lons = build_axis(bbox.west, bbox.east, chosen_step);
        }

        let ny = lats.len();
        let nx = lons.len();
        let mut active_mask = Vec::with_capacity(ny * nx);

        if mode == SpatialDomainKind::Watershed {
            for &lat in &lats {
                for &lon in &lons {
                    active_mask.push(point_in_polygon(lat, lon, &poly));
                }
            }
            // Guarantee at least one active cell inside very thin/narrow catchments
            if !active_mask.iter().any(|&v| v) {
                let (c_lat, c_lon) = if !poly.is_empty() {
                    let n = poly.len() as f64;
                    (
                        poly.iter().map(|p| p[0]).sum::<f64>() / n,
                        poly.iter().map(|p| p[1]).sum::<f64>() / n,
                    )
                } else {
                    bbox.center()
                };
                let mut best_idx = 0usize;
                let mut best_d2 = f64::INFINITY;
                for (iy, &lat) in lats.iter().enumerate() {
                    for (ix, &lon) in lons.iter().enumerate() {
                        let d2 = (lat - c_lat).powi(2) + (lon - c_lon).powi(2);
                        if d2 < best_d2 {
                            best_d2 = d2;
                            best_idx = iy * nx + ix;
                        }
                    }
                }
                if !active_mask.is_empty() {
                    active_mask[best_idx] = true;
                }
            }
        } else {
            active_mask.resize(ny * nx, true);
        }

        Ok(Self {
            mode,
            bbox,
            step_deg: round_grid_coord(chosen_step),
            lats,
            lons,
            active_mask,
            polygon: poly,
        })
    }

    pub fn ny(&self) -> usize {
        self.lats.len()
    }

    pub fn nx(&self) -> usize {
        self.lons.len()
    }

    pub fn active_count(&self) -> usize {
        self.active_mask.iter().filter(|&&v| v).count()
    }

    /// Ordered `(iy, ix, lat, lon)` tuples for all active cells.
    pub fn active_cells(&self) -> Vec<(usize, usize, f64, f64)> {
        let nx = self.nx();
        let mut out = Vec::with_capacity(self.active_count());
        for (iy, &lat) in self.lats.iter().enumerate() {
            for (ix, &lon) in self.lons.iter().enumerate() {
                if self.active_mask[iy * nx + ix] {
                    out.push((iy, ix, lat, lon));
                }
            }
        }
        out
    }

    /// Cosine-latitude weighted active domain area in km^2.
    pub fn active_area_km2(&self) -> f64 {
        let total = (self.ny() * self.nx()).max(1) as f64;
        let active = self.active_count() as f64;
        self.bbox.approx_area_km2() * (active / total)
    }
}

/// Complete NWP forcing grid across all `(iy, ix)` cells (`Some` iff `active_mask[iy*nx + ix]`).
/// Single physically coherent ensemble member gridded atmospheric forcing.
#[derive(Debug, Clone)]
pub struct RegionalEnsembleMemberGrid {
    pub member_id: String,
    pub weight: f64,
    /// Row-major `ny * nx` aligned to `RegionalHourlyGrid::spec`.
    pub cell_data: Vec<Option<HourlyData>>,
}

#[derive(Debug, Clone)]
pub struct RegionalHourlyGrid {
    pub spec: RegionalGridSpec,
    /// Row-major `ny * nx`.
    pub cell_data: Vec<Option<HourlyData>>,
    /// Coherent ensemble member grids aligned to `spec` for nonlinear ensemble propagation.
    pub ensemble_members: Vec<RegionalEnsembleMemberGrid>,
}

fn mean_opt_slice(
    series_list: &[(&HourlyData, f64)],
    get: impl Fn(&HourlyData) -> &[Option<f64>],
    t: usize,
) -> Option<f64> {
    let mut num = 0.0;
    let mut den = 0.0;
    for &(h, w) in series_list {
        if let Some(Some(v)) = get(h).get(t) {
            if v.is_finite() {
                num += w * v;
                den += w;
            }
        }
    }
    if den > 0.0 {
        Some(num / den)
    } else {
        None
    }
}

fn mean_opt_scalar(
    series_list: &[(&HourlyData, f64)],
    get: impl Fn(&HourlyData) -> Option<f64>,
) -> Option<f64> {
    let mut num = 0.0;
    let mut den = 0.0;
    for &(h, w) in series_list {
        if let Some(v) = get(h).filter(|x| x.is_finite()) {
            num += w * v;
            den += w;
        }
    }
    if den > 0.0 {
        Some((num / den * 10.0).round() / 10.0)
    } else {
        None
    }
}

impl RegionalHourlyGrid {
    pub fn from_active_series(
        spec: RegionalGridSpec,
        active_series: Vec<HourlyData>,
    ) -> Result<Self> {
        let expected = spec.active_count();
        if active_series.len() != expected {
            bail!(
                "Expected {expected} active regional cell series, got {}",
                active_series.len()
            );
        }
        let mut iter = active_series.into_iter();
        let mut cell_data = Vec::with_capacity(spec.ny() * spec.nx());
        for &active in &spec.active_mask {
            if active {
                cell_data.push(iter.next());
            } else {
                cell_data.push(None);
            }
        }
        Ok(Self {
            spec,
            cell_data,
            ensemble_members: Vec::new(),
        })
    }

    /// Build a standalone `RegionalHourlyGrid` from one coherent ensemble member without nesting.
    pub fn member_as_grid(&self, member: &RegionalEnsembleMemberGrid) -> Self {
        Self {
            spec: self.spec.clone(),
            cell_data: member.cell_data.clone(),
            ensemble_members: Vec::new(),
        }
    }

    /// Area (`cos(lat)`) weighted mean hourly series across all active cells, propagating
    /// coherent ensemble member grids through the same spatial area weighting.
    pub fn domain_mean_hourly(&self) -> Result<HourlyData> {
        let mut out = domain_mean_cells(&self.spec, &self.cell_data)?;
        if !self.ensemble_members.is_empty() {
            let mut propagated = Vec::with_capacity(self.ensemble_members.len());
            for member in &self.ensemble_members {
                if let Ok(member_mean) = domain_mean_cells(&self.spec, &member.cell_data) {
                    propagated.push(EnsembleMemberForcing {
                        member_id: member.member_id.clone(),
                        weight: member.weight,
                        hourly: member_mean,
                    });
                }
            }
            out.ensemble_members = propagated;
        }
        Ok(out)
    }
}

fn domain_mean_cells(
    spec: &RegionalGridSpec,
    cell_data: &[Option<HourlyData>],
) -> Result<HourlyData> {
    let nx = spec.nx();
    let mut weighted: Vec<(&HourlyData, f64)> = Vec::new();
    for (idx, cell) in cell_data.iter().enumerate() {
        if let Some(h) = cell.as_ref() {
            let iy = idx / nx;
            let w = spec.lats[iy].to_radians().cos().abs().max(0.1);
            weighted.push((h, w));
        }
    }
    if weighted.is_empty() {
        bail!("Cannot compute domain mean from empty active grid");
    }
    let template = weighted[0].0;
    let n_t = template.time.len();
    let mut out = HourlyData {
        time: template.time.clone(),
        elevation_m: None,
        ensemble_member_count: weighted
            .iter()
            .filter_map(|(h, _)| h.ensemble_member_count)
            .max(),
        t0_index_hint: template.t0_index_hint,
        ..Default::default()
    };

    let mut elev_num = 0.0;
    let mut elev_den = 0.0;
    for &(h, w) in &weighted {
        if let Some(el) = h.elevation_m.filter(|v| v.is_finite()) {
            elev_num += w * el;
            elev_den += w;
        }
    }
    if elev_den > 0.0 {
        out.elevation_m = Some(elev_num / elev_den);
    }

    for t in 0..n_t {
        out.temperature_2m
            .push(mean_opt_slice(&weighted, |h| &h.temperature_2m, t));
        out.dew_point_2m
            .push(mean_opt_slice(&weighted, |h| &h.dew_point_2m, t));
        out.surface_pressure
            .push(mean_opt_slice(&weighted, |h| &h.surface_pressure, t));
        out.precipitation
            .push(mean_opt_slice(&weighted, |h| &h.precipitation, t));
        out.wind_speed_10m
            .push(mean_opt_slice(&weighted, |h| &h.wind_speed_10m, t));
        let dir_samples: Vec<(f64, f64, f64)> = weighted
            .iter()
            .filter_map(|&(h, w)| {
                let dir = h.wind_direction_10m.get(t).copied().flatten()?;
                let spd = h.wind_speed_10m.get(t).copied().flatten().unwrap_or(2.0);
                Some((spd, dir, w))
            })
            .collect();
        out.wind_direction_10m
            .push(crate::client::vector_mean_wind_dir_deg(&dir_samples));
        out.shortwave_radiation
            .push(mean_opt_slice(&weighted, |h| &h.shortwave_radiation, t));
        out.cloud_cover
            .push(mean_opt_slice(&weighted, |h| &h.cloud_cover, t));
        out.longwave_radiation
            .push(mean_opt_slice(&weighted, |h| &h.longwave_radiation, t));
        out.soil_temperature_0_to_7cm.push(mean_opt_slice(
            &weighted,
            |h| &h.soil_temperature_0_to_7cm,
            t,
        ));
        out.soil_temperature_7_to_28cm.push(mean_opt_slice(
            &weighted,
            |h| &h.soil_temperature_7_to_28cm,
            t,
        ));
        out.soil_temperature_28_to_100cm.push(mean_opt_slice(
            &weighted,
            |h| &h.soil_temperature_28_to_100cm,
            t,
        ));
        out.soil_temperature_100_to_289cm.push(mean_opt_slice(
            &weighted,
            |h| &h.soil_temperature_100_to_289cm,
            t,
        ));
        out.soil_moisture_0_to_7cm.push(mean_opt_slice(
            &weighted,
            |h| &h.soil_moisture_0_to_7cm,
            t,
        ));
        out.soil_moisture_7_to_28cm.push(mean_opt_slice(
            &weighted,
            |h| &h.soil_moisture_7_to_28cm,
            t,
        ));
        out.soil_moisture_28_to_100cm.push(mean_opt_slice(
            &weighted,
            |h| &h.soil_moisture_28_to_100cm,
            t,
        ));
        out.soil_moisture_100_to_289cm.push(mean_opt_slice(
            &weighted,
            |h| &h.soil_moisture_100_to_289cm,
            t,
        ));
        out.snow_depth
            .push(mean_opt_slice(&weighted, |h| &h.snow_depth, t));
        if out.ensemble_member_count.is_some() {
            out.precip_p10
                .push(mean_opt_slice(&weighted, |h| &h.precip_p10, t));
            out.precip_p50
                .push(mean_opt_slice(&weighted, |h| &h.precip_p50, t));
            out.precip_p90
                .push(mean_opt_slice(&weighted, |h| &h.precip_p90, t));
            out.temp_p10
                .push(mean_opt_slice(&weighted, |h| &h.temp_p10, t));
            out.temp_p90
                .push(mean_opt_slice(&weighted, |h| &h.temp_p90, t));
            out.precip_prob_ge3_pct
                .push(mean_opt_slice(&weighted, |h| &h.precip_prob_ge3_pct, t));
            out.precip_prob_ge10_pct.push(mean_opt_slice(
                &weighted,
                |h| &h.precip_prob_ge10_pct,
                t,
            ));
        }
    }

    if let (Some(q10), Some(q50), Some(q90)) = (
        mean_opt_scalar(&weighted, |h| h.total_precip_quantiles_mm.map(|v| v.0)),
        mean_opt_scalar(&weighted, |h| h.total_precip_quantiles_mm.map(|v| v.1)),
        mean_opt_scalar(&weighted, |h| h.total_precip_quantiles_mm.map(|v| v.2)),
    ) {
        out.total_precip_quantiles_mm = Some((q10, q50, q90));
    }
    out.prob_24h_ge25_pct = mean_opt_scalar(&weighted, |h| h.prob_24h_ge25_pct);
    out.prob_24h_ge50_pct = mean_opt_scalar(&weighted, |h| h.prob_24h_ge50_pct);

    Ok(out)
}

impl RegionalHourlyGrid {
    pub fn ny(&self) -> usize {
        self.spec.ny()
    }

    pub fn nx(&self) -> usize {
        self.spec.nx()
    }
}

/// Apply `ForcingStressSpec` consistently to every active grid cell and coherent
/// regional ensemble member grid before CoLM-rs NetCDF output & model execution.
pub fn apply_stress_to_regional_grid(
    grid: &mut RegionalHourlyGrid,
    past_days: u32,
    spec: crate::client::ForcingStressSpec,
) {
    if !spec.is_active() {
        return;
    }
    for cell in grid.cell_data.iter_mut().flatten() {
        crate::client::apply_stress_to_hourly(cell, past_days, spec);
    }
    for mem in &mut grid.ensemble_members {
        for cell in mem.cell_data.iter_mut().flatten() {
            crate::client::apply_stress_to_hourly(cell, past_days, spec);
        }
    }
    if !grid.ensemble_members.is_empty() {
        for (cell_idx, cell_opt) in grid.cell_data.iter_mut().enumerate() {
            let Some(cell) = cell_opt.as_mut() else {
                continue;
            };
            let n = cell.time.len();
            if n == 0 {
                continue;
            }
            let t0 = cell
                .t0_index_hint
                .unwrap_or_else(|| (past_days as usize) * 24)
                .min(n - 1);
            let mem_cells: Vec<&HourlyData> = grid
                .ensemble_members
                .iter()
                .filter_map(|m| m.cell_data.get(cell_idx).and_then(|o| o.as_ref()))
                .collect();
            if !mem_cells.is_empty() {
                crate::client::recompute_ensemble_stats_with_members(cell, &mem_cells, t0);
            }
        }
    }
}

const MAX_ZIP_ENTRIES: usize = 128;
const MAX_ZIP_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

/// Safely extract spatial boundary assets (`.shp`/`.dbf`/`.shx`/`.prj`/`.cpg`/`.geojson`/`.json`)
/// from an uploaded ZIP archive into `dst_dir`, guarding against path traversal and zip bombs.
pub fn extract_zip_boundary_files(bytes: &[u8], dst_dir: &Path) -> Result<Vec<PathBuf>> {
    let reader = Cursor::new(bytes);
    let mut archive = ZipArchive::new(reader).context("Invalid ZIP boundary archive")?;
    if archive.len() > MAX_ZIP_ENTRIES {
        bail!(
            "ZIP boundary archive contains too many entries ({})",
            archive.len()
        );
    }
    fs::create_dir_all(dst_dir)
        .with_context(|| format!("Failed to create boundary directory {}", dst_dir.display()))?;

    let mut extracted = Vec::new();
    let mut total_bytes: u64 = 0;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .with_context(|| format!("Failed to read ZIP entry #{i}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel_path) = entry.enclosed_name() else {
            bail!("ZIP entry contains unsafe path traversal component");
        };
        let skip_junk = rel_path.components().any(|c| {
            let s = c.as_os_str().to_string_lossy();
            s == "__MACOSX" || s.starts_with("._")
        });
        if skip_junk {
            continue;
        }
        let ext = rel_path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "geojson" | "json" | "shp" | "dbf" | "shx" | "prj" | "cpg"
        ) {
            continue;
        }
        if entry.size() > MAX_ZIP_FILE_BYTES {
            bail!("ZIP entry '{}' exceeds 32 MiB limit", rel_path.display());
        }
        let remaining = MAX_ZIP_TOTAL_BYTES.saturating_sub(total_bytes);
        if remaining == 0 {
            bail!("Extracted ZIP boundary files exceed 64 MiB total limit");
        }

        let mut buf = Vec::with_capacity((entry.size().min(1024 * 1024)) as usize);
        let mut limited = (&mut entry).take(remaining.saturating_add(1));
        limited
            .read_to_end(&mut buf)
            .with_context(|| format!("Failed reading ZIP entry '{}'", rel_path.display()))?;
        if (buf.len() as u64) > remaining || (buf.len() as u64) > MAX_ZIP_FILE_BYTES {
            bail!("Extracted ZIP boundary files exceed size limit");
        }
        total_bytes = total_bytes.saturating_add(buf.len() as u64);

        let out_path = dst_dir.join(&rel_path);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&out_path, &buf)
            .with_context(|| format!("Failed writing extracted file {}", out_path.display()))?;
        extracted.push(out_path);
    }

    if find_primary_boundary_file(&extracted).is_none() {
        bail!("ZIP archive does not contain a .shp or .geojson/.json boundary file");
    }
    Ok(extracted)
}

/// Select the primary boundary geometry file from extracted paths, preferring `.shp` then `.geojson`/`.json`.
pub fn find_primary_boundary_file(paths: &[PathBuf]) -> Option<&Path> {
    for target_ext in ["shp", "geojson", "json"] {
        if let Some(found) = paths.iter().find(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(target_ext))
        }) {
            return Some(found.as_path());
        }
    }
    None
}

/// Compact hourly hydro-meteorological response trajectory for an individual active grid cell.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RegionalCellSeries {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colm_valid_from_epoch_s: Option<i64>,
    pub precip_mm_h: Vec<f64>,
    pub runoff_mm_h: Vec<f64>,
    pub soil_sat_pct: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routed_discharge_m3s: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temp_c: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dewpoint_c: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rh_pct: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wind_ms: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wind_dir_deg: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub psurf_hpa: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sw_down_w_m2: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lw_down_w_m2: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cloud_pct: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub api_mm: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_rsur_mm_h: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_rsub_mm_h: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_qinfl_mm_h: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_h2osoi_surf_m3m3: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_h2osoi_root_m3m3: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_scv_mm: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_snowdp_m: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_t_grnd_c: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_lfevpa_w_m2: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_fsena_w_m2: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_rnet_w_m2: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colm_etr_mm_h: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slope_fos: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub precip_p10_mm_h: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub precip_p50_mm_h: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub precip_p90_mm_h: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub precip_prob_ge3_pct: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub precip_prob_ge10_pct: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub soil_layer_depths_cm: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub soil_moisture_layers_m3m3: Vec<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub soil_temp_layers_c: Vec<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flood_depth_m: Vec<f64>,
}

/// Per-cell physical and multi-hazard diagnostic summary for spatial choropleth & hotspot tables.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionalCellSummary {
    pub iy: usize,
    pub ix: usize,
    pub lat: f64,
    pub lon: f64,
    pub elevation_m: Option<f64>,
    pub forecast_precip_total_mm: f64,
    pub max_precip_1h_mm: f64,
    pub colm_runoff_total_mm: f64,
    pub colm_runoff_peak_mm_h: f64,
    pub soil_sat_peak_pct: f64,
    pub colm_scv_peak_mm: f64,
    pub overall_level: String,
    pub overall_score: f64,
    pub flood_score: f64,
    pub landslide_score: f64,
    pub snowmelt_score: f64,
    pub drought_score: f64,
    #[serde(default)]
    pub slope_deg: f64,
    #[serde(default)]
    pub drainage_area_km2: f64,
    #[serde(default)]
    pub routed_discharge_peak_m3s: f64,
    #[serde(default)]
    pub slope_fos_min: f64,
    #[serde(default)]
    pub flow_to_iy: Option<usize>,
    #[serde(default)]
    pub flow_to_ix: Option<usize>,
    #[serde(default)]
    pub peak_flood_depth_m: f64,
    #[serde(default)]
    pub peak_stage_ratio: f64,
    #[serde(default)]
    pub flash_flood_score: f64,
    #[serde(default)]
    pub urban_waterlogging_score: f64,
    #[serde(default)]
    pub paw_fraction_min: f64,
    #[serde(default)]
    pub soil_class: String,
    #[serde(default)]
    pub ensemble_precip_p10_mm: Option<f64>,
    #[serde(default)]
    pub ensemble_precip_p50_mm: Option<f64>,
    #[serde(default)]
    pub ensemble_precip_p90_mm: Option<f64>,
    #[serde(default)]
    pub prob_24h_ge25_pct: Option<f64>,
    #[serde(default)]
    pub prob_24h_ge50_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ensemble_discharge_p10_m3s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ensemble_discharge_p90_m3s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prob_hydro_exceed_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landtype: Option<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hazards: Vec<HazardAssessment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_series: Option<RegionalCellSeries>,
}

/// Spatial domain diagnostics and cell-level hazard summary attached to regional reports.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionalSummary {
    pub spatial_mode: String,
    /// `[south, west, north, east]`
    pub bbox: [f64; 4],
    pub step_deg: f64,
    pub ny: usize,
    pub nx: usize,
    pub active_cells: usize,
    pub area_km2: f64,
    pub area_at_risk_pct: f64,
    pub hotspot_lat: f64,
    pub hotspot_lon: f64,
    pub hotspot_level: String,
    pub hotspot_score: f64,
    #[serde(default)]
    pub polygon: Vec<[f64; 2]>,
    #[serde(default)]
    pub hydro_coupled: bool,
    #[serde(default)]
    pub outlet_lat: Option<f64>,
    #[serde(default)]
    pub outlet_lon: Option<f64>,
    #[serde(default)]
    pub outlet_discharge_peak_m3s: f64,
    #[serde(default)]
    pub min_slope_fos: Option<f64>,
    #[serde(default)]
    pub max_prob_24h_ge25_pct: Option<f64>,
    #[serde(default)]
    pub max_prob_24h_ge50_pct: Option<f64>,
    #[serde(default)]
    pub outlets: Vec<crate::grid_riverlake::RiverOutletSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domain_total_outflow_m3s: Vec<f64>,
    #[serde(default)]
    pub max_inundation_depth_m: f64,
    #[serde(default, skip_serializing)]
    pub t0_channel_storage_m3: Vec<f64>,
    pub cells: Vec<RegionalCellSummary>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_adaptive_grid_for_large_bbox_and_native_025_for_basin() {
        let small = BoundingBox::validated(28.5, 115.75, 29.5, 116.75).unwrap();
        let grid_small =
            RegionalGridSpec::build(SpatialDomainKind::Bbox, small, None, None).unwrap();
        assert_eq!(grid_small.step_deg, 0.25);
        assert_eq!(grid_small.ny(), 5);
        assert_eq!(grid_small.nx(), 5);
        assert_eq!(grid_small.active_count(), 25);

        let large = BoundingBox::validated(25.0, 110.0, 31.0, 118.0).unwrap();
        let grid_large =
            RegionalGridSpec::build(SpatialDomainKind::Bbox, large, None, None).unwrap();
        assert!(grid_large.ny() * grid_large.nx() <= HARD_MAX_CELLS);
        assert!(grid_large.step_deg >= 0.75);

        let guangdong = BoundingBox::validated(20.1, 109.6, 25.5, 117.3).unwrap();
        let grid_gd =
            RegionalGridSpec::build(SpatialDomainKind::Bbox, guangdong, Some(0.25), None).unwrap();
        assert_eq!(grid_gd.step_deg, 0.25);
        assert_eq!(grid_gd.ny(), 22);
        assert_eq!(grid_gd.nx(), 31);
        assert!(grid_gd.ny() * grid_gd.nx() <= HARD_MAX_CELLS);

        let huge = BoundingBox::validated(15.0, 100.0, 38.0, 125.0).unwrap();
        let grid_huge =
            RegionalGridSpec::build(SpatialDomainKind::Bbox, huge, Some(0.25), None).unwrap();
        assert!(grid_huge.ny() * grid_huge.nx() <= HARD_MAX_CELLS);
        assert!(grid_huge.step_deg > 0.25);
    }

    #[test]
    fn masks_watershed_polygon_and_computes_area_weighted_mean() {
        let poly = vec![[29.0, 116.0], [29.0, 116.8], [29.8, 116.8], [29.8, 116.0]];
        assert!(point_in_polygon(29.0, 116.0, &poly));
        assert!(point_in_polygon(29.0, 116.4, &poly));
        assert!(point_in_polygon(29.8, 116.8, &poly));
        assert!(!point_in_polygon(28.75, 115.75, &poly));

        let bbox = BoundingBox::validated(28.75, 115.75, 30.0, 117.0).unwrap();
        let spec =
            RegionalGridSpec::build(SpatialDomainKind::Watershed, bbox, Some(0.25), Some(poly))
                .unwrap();
        assert!(spec.active_count() > 0);
        assert!(spec.active_count() < spec.ny() * spec.nx());

        let n_active = spec.active_count();
        let mut active_series = Vec::with_capacity(n_active);
        for i in 0..n_active {
            active_series.push(HourlyData {
                time: vec!["2026-11-13T00:00".to_string()],
                temperature_2m: vec![Some(10.0 + (i as f64))],
                dew_point_2m: vec![Some(5.0)],
                surface_pressure: vec![Some(1005.0)],
                precipitation: vec![Some(2.0)],
                wind_speed_10m: vec![Some(3.0)],
                shortwave_radiation: vec![Some(150.0)],
                cloud_cover: vec![Some(50.0)],
                elevation_m: Some(120.0),
                ..Default::default()
            });
        }
        let grid = RegionalHourlyGrid::from_active_series(spec, active_series).unwrap();
        let mean = grid.domain_mean_hourly().unwrap();
        assert_eq!(mean.time.len(), 1);
        assert!(mean.temperature_2m[0].unwrap() > 10.0);
        assert!((mean.precipitation[0].unwrap() - 2.0).abs() < 1e-6);
    }

    #[test]
    fn parses_geojson_feature_collection_selects_largest_polygon_and_decimates() {
        let gj = r#"{
          "type": "FeatureCollection",
          "features": [
            {
              "type": "Feature",
              "properties": { "name": "SmallIsland" },
              "geometry": {
                "type": "Polygon",
                "coordinates": [[[104.0, 33.0], [104.2, 33.0], [104.2, 33.2], [104.0, 33.2], [104.0, 33.0]]]
              }
            },
            {
              "type": "Feature",
              "properties": { "name": "MainBasin" },
              "geometry": {
                "type": "MultiPolygon",
                "coordinates": [
                  [[[104.0, 33.0], [105.0, 33.0], [105.0, 34.0], [104.5, 34.2], [104.0, 34.0], [104.0, 33.0]]]
                ]
              }
            }
          ]
        }"#;
        let ring = parse_geojson_polygon_lat_lon(gj, 16).unwrap();
        assert_eq!(ring.len(), 5);
        assert!((ring[0][0] - 33.0).abs() < 1e-9);
        assert!((ring[0][1] - 104.0).abs() < 1e-9);
        let dec = parse_geojson_polygon_lat_lon(gj, 4).unwrap();
        assert_eq!(dec.len(), 4);

        let err =
            parse_geojson_polygon_lat_lon(r#"{"type":"Point","coordinates":[104.0,33.0]}"#, 16)
                .unwrap_err()
                .to_string();
        assert!(err.contains("no valid Polygon"), "{err}");
    }

    #[test]
    fn extracts_zip_boundary_files_safely_and_rejects_traversal() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;

        let mut buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            zw.start_file("__MACOSX/._basin.geojson", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"junk").unwrap();
            zw.start_file("sub/basin.geojson", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(br#"{"type":"Polygon","coordinates":[[[104.0,33.0],[105.0,33.0],[105.0,34.0],[104.0,34.0],[104.0,33.0]]]}"#)
                .unwrap();
            zw.finish().unwrap();
        }
        let tmp = tempfile_dir("zip_ok");
        let extracted = extract_zip_boundary_files(&buf, &tmp).unwrap();
        assert_eq!(extracted.len(), 1);
        let primary = find_primary_boundary_file(&extracted).unwrap();
        assert!(primary.ends_with("sub/basin.geojson"));
        let _ = fs::remove_dir_all(&tmp);

        let mut bad_buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut bad_buf));
            zw.start_file("../escape.geojson", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"{}").unwrap();
            zw.finish().unwrap();
        }
        let tmp_bad = tempfile_dir("zip_bad");
        let err = extract_zip_boundary_files(&bad_buf, &tmp_bad)
            .unwrap_err()
            .to_string();
        assert!(err.contains("unsafe path traversal"), "{err}");
        let _ = fs::remove_dir_all(&tmp_bad);
    }

    #[test]
    fn regional_stress_does_not_restore_probabilities_from_representative_members() {
        let spec = RegionalGridSpec::build(
            SpatialDomainKind::Bbox,
            BoundingBox::validated(29.0, 116.0, 29.25, 116.25).unwrap(),
            Some(0.25),
            None,
        )
        .unwrap();
        let member = HourlyData {
            time: vec!["2026-11-12T00:00".into(), "2026-11-12T01:00".into()],
            precipitation: vec![Some(0.0), Some(20.0)],
            t0_index_hint: Some(1),
            ..Default::default()
        };
        for count in [1, 51] {
            let summary = HourlyData {
                ensemble_member_count: Some(count),
                precip_prob_ge3_pct: vec![Some(0.0), Some(100.0)],
                prob_24h_ge25_pct: Some(0.0),
                ..member.clone()
            };
            let mut grid = RegionalHourlyGrid::from_active_series(
                spec.clone(),
                vec![summary; spec.active_count()],
            )
            .unwrap();
            grid.ensemble_members.push(RegionalEnsembleMemberGrid {
                member_id: "member".into(),
                weight: 1.0,
                cell_data: grid
                    .cell_data
                    .iter()
                    .map(|cell| cell.as_ref().map(|_| member.clone()))
                    .collect(),
            });
            apply_stress_to_regional_grid(
                &mut grid,
                0,
                crate::client::ForcingStressSpec {
                    precip_multiplier: 3.0,
                    ..Default::default()
                },
            );
            for cell in grid.cell_data.iter().flatten() {
                assert_eq!(cell.precipitation[1], Some(60.0));
                assert_eq!(
                    cell.prob_24h_ge25_pct,
                    if count == 1 { Some(100.0) } else { None }
                );
                assert_eq!(
                    cell.precip_prob_ge3_pct[1],
                    if count == 1 { Some(100.0) } else { None }
                );
            }
        }
    }

    fn tempfile_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "colm_region_{label}_{}_{nanos}",
            std::process::id()
        ))
    }
}
