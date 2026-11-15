//! Pure-Rust Official NOAA GFS 0.25 deg (`pgrb2.0p25`) GRIB2 client.
//!
//! Fetches public `noaa-gfs-bdp-pds.s3.amazonaws.com` (primary) and
//! `nomads.ncep.noaa.gov` (fallback) `.idx` manifests + coalesced byte-range
//! GRIB2 slices, decodes via the pure-Rust `grib` crate (`rust-aec`), resolves
//! 3h/6h GFS flux averages (`DSWRF`, `DLWRF`, `PRATE`) into hourly forcing series,
//! and extracts initial 3-layer soil temperature/moisture (`TSOIL`/`SOILW`) & elevation (`HGT`).

use std::collections::{BTreeMap, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};

use crate::client::HourlyData;
use crate::grib_http::{
    build_hourly_series, build_http_agent, coalesce_byte_requests, decode_grib2_points,
    distribute_shortwave_j, epoch_to_iso_hour, epoch_to_ymd_hh, fetch_bytes_with_retry,
    fetch_with_mirror_fallback, ByteRequest, InitialSoilState, InstSample, RANGE_WORKER_THREADS,
};
use crate::region::{RegionalGridSpec, RegionalHourlyGrid};

const NOAA_GFS_MIRRORS: [&str; 2] = [
    "https://noaa-gfs-bdp-pds.s3.amazonaws.com",
    "https://nomads.ncep.noaa.gov/pub/data/nccf/com/gfs/prod",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum GfsFieldKey {
    Tmp2m,
    Dpt2m,
    PresSfc,
    Ugrd10m,
    Vgrd10m,
    TcdcAtm,
    PrateAve(u32, u32),
    DswrfAve(u32, u32),
    DlwrfAve(u32, u32),
    HgtSfc,
    SnodSfc,
    Tsoil1,
    Tsoil2,
    Tsoil3,
    Tsoil4,
    Soilw1,
    Soilw2,
    Soilw3,
    Soilw4,
}

#[derive(Debug, Clone)]
pub(crate) struct GfsIdxEntry {
    pub offset: u64,
    pub length: u64,
    pub var: String,
    pub level: String,
    pub fcst: String,
}

#[derive(Debug, Clone, Copy)]
struct StepRequirement {
    cycle_epoch: i64,
    step_hours: u32,
    want_inst: bool,
    want_flux: bool,
    want_soil_and_elev: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct AveSample {
    pub start_h: u32,
    pub end_h: u32,
    pub val: f64,
}

#[derive(Debug, Default, Clone)]
struct DecodedGfsStep {
    t2m_c: Option<f64>,
    d2m_c: Option<f64>,
    sp_hpa: Option<f64>,
    u10_ms: Option<f64>,
    v10_ms: Option<f64>,
    tcc_pct: Option<f64>,
    prate_mm_h: Option<AveSample>,
    dswrf_w_m2: Option<AveSample>,
    dlwrf_w_m2: Option<AveSample>,
    elev_m: Option<f64>,
    sd_m: Option<f64>,
    sot1_c: Option<f64>,
    sot2_c: Option<f64>,
    sot3_c: Option<f64>,
    sot4_c: Option<f64>,
    vsw1: Option<f64>,
    vsw2: Option<f64>,
    vsw3: Option<f64>,
    vsw4: Option<f64>,
}

fn cycle_step_rel(cycle_epoch: i64, step_hours: u32) -> String {
    let (date, hh) = epoch_to_ymd_hh(cycle_epoch);
    format!("gfs.{date}/{hh}/atmos/gfs.t{hh}z.pgrb2.0p25.f{step_hours:03}")
}

fn mirror_candidates() -> Vec<String> {
    let mut mirrors = Vec::new();
    if let Ok(custom) = std::env::var("COLM_NOAA_GFS_BASE_URL") {
        let trimmed = custom.trim().trim_end_matches('/').to_string();
        if !trimmed.is_empty() {
            mirrors.push(trimmed);
        }
    }
    for default_url in NOAA_GFS_MIRRORS {
        if !mirrors.iter().any(|m| m == default_url) {
            mirrors.push(default_url.to_string());
        }
    }
    mirrors
}

/// Snap requested forecast hours to NOAA GFS 3-hourly `pgrb2.0p25` output step (`0..=384`).
pub(crate) fn snap_gfs_step(target_hours: u32) -> u32 {
    (target_hours.min(384).div_ceil(3) * 3).min(384)
}

/// Build uniform 3-hourly NOAA GFS forecast steps from `0` up to `target_hours` inclusive.
pub(crate) fn build_gfs_steps(target_hours: u32) -> Vec<u32> {
    let max_step = snap_gfs_step(target_hours);
    (0..=max_step).step_by(3).collect()
}

/// Parse `"{a}-{b} hour ave fcst"` (e.g. `"0-3 hour ave fcst"`, `"120-126 hour ave fcst"`).
pub(crate) fn parse_ave_window(fcst: &str) -> Option<(u32, u32)> {
    let trimmed = fcst.trim();
    if !trimmed.contains("ave fcst") {
        return None;
    }
    let range_tok = trimmed.split_whitespace().next()?;
    let (a, b) = range_tok.split_once('-')?;
    let start_h = a.parse::<u32>().ok()?;
    let end_h = b.parse::<u32>().ok()?;
    (end_h > start_h).then_some((start_h, end_h))
}

/// Parse wgrib2-style `.idx` lines and compute exact message byte lengths from adjacent offsets.
pub(crate) fn parse_gfs_idx(raw: &[u8]) -> Result<Vec<GfsIdxEntry>> {
    let text = std::str::from_utf8(raw).context("NOAA GFS .idx manifest is not UTF-8")?;
    let mut rows: Vec<(u64, String, String, String)> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(7, ':');
        let _msg_num = parts.next();
        let Some(off_str) = parts.next() else {
            continue;
        };
        let _ref_time = parts.next();
        let var = parts.next().unwrap_or_default().to_string();
        let level = parts.next().unwrap_or_default().to_string();
        let fcst = parts.next().unwrap_or_default().to_string();
        if let Ok(offset) = off_str.parse::<u64>() {
            rows.push((offset, var, level, fcst));
        }
    }
    rows.sort_by_key(|r| r.0);

    let mut out = Vec::with_capacity(rows.len());
    for i in 0..rows.len() {
        let (offset, ref var, ref level, ref fcst) = rows[i];
        let length = rows
            .get(i + 1)
            .map(|next| next.0.saturating_sub(offset))
            .unwrap_or(0);
        if length > 0 {
            out.push(GfsIdxEntry {
                offset,
                length,
                var: var.clone(),
                level: level.clone(),
                fcst: fcst.clone(),
            });
        }
    }
    Ok(out)
}

fn match_gfs_field(
    entry: &GfsIdxEntry,
    step_hours: u32,
    want_inst: bool,
    want_flux: bool,
    want_soil_and_elev: bool,
) -> Option<GfsFieldKey> {
    match (entry.var.as_str(), entry.level.as_str()) {
        ("TMP", "2 m above ground") if want_inst => Some(GfsFieldKey::Tmp2m),
        ("DPT", "2 m above ground") if want_inst => Some(GfsFieldKey::Dpt2m),
        ("PRES", "surface") if want_inst => Some(GfsFieldKey::PresSfc),
        ("UGRD", "10 m above ground") if want_inst => Some(GfsFieldKey::Ugrd10m),
        ("VGRD", "10 m above ground") if want_inst => Some(GfsFieldKey::Vgrd10m),
        ("TCDC", "entire atmosphere") if want_inst && !entry.fcst.contains("ave") => {
            Some(GfsFieldKey::TcdcAtm)
        }
        ("PRATE", "surface") if want_flux && step_hours > 0 => {
            let (a, b) = parse_ave_window(&entry.fcst)?;
            Some(GfsFieldKey::PrateAve(a, b))
        }
        ("DSWRF", "surface") if want_flux && step_hours > 0 => {
            let (a, b) = parse_ave_window(&entry.fcst)?;
            Some(GfsFieldKey::DswrfAve(a, b))
        }
        ("DLWRF", "surface") if want_flux && step_hours > 0 => {
            let (a, b) = parse_ave_window(&entry.fcst)?;
            Some(GfsFieldKey::DlwrfAve(a, b))
        }
        ("HGT", "surface") if want_soil_and_elev => Some(GfsFieldKey::HgtSfc),
        ("SNOD", "surface") if want_soil_and_elev => Some(GfsFieldKey::SnodSfc),
        ("TSOIL", "0-0.1 m below ground") if want_soil_and_elev => Some(GfsFieldKey::Tsoil1),
        ("TSOIL", "0.1-0.4 m below ground") if want_soil_and_elev => Some(GfsFieldKey::Tsoil2),
        ("TSOIL", "0.4-1 m below ground") if want_soil_and_elev => Some(GfsFieldKey::Tsoil3),
        ("TSOIL", "1-2 m below ground") if want_soil_and_elev => Some(GfsFieldKey::Tsoil4),
        ("SOILW", "0-0.1 m below ground") if want_soil_and_elev => Some(GfsFieldKey::Soilw1),
        ("SOILW", "0.1-0.4 m below ground") if want_soil_and_elev => Some(GfsFieldKey::Soilw2),
        ("SOILW", "0.4-1 m below ground") if want_soil_and_elev => Some(GfsFieldKey::Soilw3),
        ("SOILW", "1-2 m below ground") if want_soil_and_elev => Some(GfsFieldKey::Soilw4),
        _ => None,
    }
}

fn assign_gfs_field(step: &mut DecodedGfsStep, field: GfsFieldKey, raw_val: f64) {
    match field {
        GfsFieldKey::Tmp2m => step.t2m_c = Some(raw_val - 273.15),
        GfsFieldKey::Dpt2m => step.d2m_c = Some(raw_val - 273.15),
        GfsFieldKey::PresSfc => step.sp_hpa = Some(raw_val / 100.0),
        GfsFieldKey::Ugrd10m => step.u10_ms = Some(raw_val),
        GfsFieldKey::Vgrd10m => step.v10_ms = Some(raw_val),
        GfsFieldKey::TcdcAtm => step.tcc_pct = Some(raw_val.clamp(0.0, 100.0)),
        GfsFieldKey::PrateAve(a, b) => {
            step.prate_mm_h = Some(AveSample {
                start_h: a,
                end_h: b,
                val: (raw_val * 3600.0).max(0.0),
            });
        }
        GfsFieldKey::DswrfAve(a, b) => {
            step.dswrf_w_m2 = Some(AveSample {
                start_h: a,
                end_h: b,
                val: raw_val.max(0.0),
            });
        }
        GfsFieldKey::DlwrfAve(a, b) => {
            step.dlwrf_w_m2 = Some(AveSample {
                start_h: a,
                end_h: b,
                val: raw_val.max(0.0),
            });
        }
        GfsFieldKey::HgtSfc => step.elev_m = Some(raw_val.max(0.0)),
        GfsFieldKey::SnodSfc => step.sd_m = Some(raw_val.max(0.0)),
        GfsFieldKey::Tsoil1 => step.sot1_c = Some(raw_val - 273.15),
        GfsFieldKey::Tsoil2 => step.sot2_c = Some(raw_val - 273.15),
        GfsFieldKey::Tsoil3 => step.sot3_c = Some(raw_val - 273.15),
        GfsFieldKey::Tsoil4 => step.sot4_c = Some(raw_val - 273.15),
        GfsFieldKey::Soilw1 => step.vsw1 = Some(raw_val.clamp(0.0, 1.0)),
        GfsFieldKey::Soilw2 => step.vsw2 = Some(raw_val.clamp(0.0, 1.0)),
        GfsFieldKey::Soilw3 => step.vsw3 = Some(raw_val.clamp(0.0, 1.0)),
        GfsFieldKey::Soilw4 => step.vsw4 = Some(raw_val.clamp(0.0, 1.0)),
    }
}

/// Resolve the average flux over `(s1, s2]` from GFS 3h/6h sliding cumulative averages.
pub(crate) fn resolve_subwindow_mean(
    prev: Option<AveSample>,
    curr: Option<AveSample>,
    s1: u32,
    s2: u32,
) -> Option<f64> {
    let curr = curr?;
    if curr.start_h == s1 && curr.end_h == s2 {
        return Some(curr.val.max(0.0));
    }
    if let Some(p) = prev {
        if p.start_h == curr.start_h && p.end_h == s1 && curr.end_h == s2 && s2 > s1 {
            let full_span = (curr.end_h - curr.start_h) as f64;
            let prev_span = (p.end_h - p.start_h) as f64;
            let sub_span = (s2 - s1) as f64;
            let val = (full_span * curr.val - prev_span * p.val) / sub_span;
            return Some(val.max(0.0));
        }
    }
    Some(curr.val.max(0.0))
}

fn discover_latest_cycle(
    agent: &ureq::Agent,
    mirrors: &[String],
    now_epoch_s: i64,
    target_step: u32,
) -> Result<(i64, String)> {
    // GFS 0.25 deg runs 4x daily: 00z, 06z, 12z, 18z
    let base_cycle = now_epoch_s - now_epoch_s.rem_euclid(21_600);
    for back_idx in 0..8 {
        let candidate = base_cycle - back_idx * 21_600;
        let rel_0 = cycle_step_rel(candidate, 0);
        let rel_end = cycle_step_rel(candidate, target_step);
        for mirror in mirrors {
            let probe_0 = format!("{}/{rel_0}.idx", mirror.trim_end_matches('/'));
            let probe_end = format!("{}/{rel_end}.idx", mirror.trim_end_matches('/'));
            if matches!(fetch_bytes_with_retry(agent, &probe_end, None), Ok(Some(_)))
                && matches!(fetch_bytes_with_retry(agent, &probe_0, None), Ok(Some(_)))
            {
                return Ok((candidate, mirror.clone()));
            }
        }
    }
    bail!("Unable to locate a complete NOAA GFS 0.25 deg cycle up to f{target_step:03}")
}

fn fetch_and_decode_gfs_step_multi(
    agent: &ureq::Agent,
    mirrors: &[String],
    req: StepRequirement,
    targets: &[(f64, f64)],
) -> Result<Vec<DecodedGfsStep>> {
    let rel = cycle_step_rel(req.cycle_epoch, req.step_hours);
    let idx_bytes = fetch_with_mirror_fallback(agent, mirrors, &format!("{rel}.idx"), None)
        .with_context(|| format!("Fetching index {rel}.idx"))?;
    let entries = parse_gfs_idx(&idx_bytes)?;

    let mut byte_requests = Vec::new();
    for entry in &entries {
        if let Some(field) = match_gfs_field(
            entry,
            req.step_hours,
            req.want_inst,
            req.want_flux,
            req.want_soil_and_elev,
        ) {
            byte_requests.push(ByteRequest {
                field,
                offset: entry.offset,
                length: entry.length,
            });
        }
    }

    let mut out = vec![DecodedGfsStep::default(); targets.len()];
    let chunks = coalesce_byte_requests(byte_requests);
    for chunk in chunks {
        let buf = fetch_with_mirror_fallback(
            agent,
            mirrors,
            &rel,
            Some((chunk.start, chunk.end_inclusive)),
        )
        .with_context(|| {
            format!(
                "Fetching GRIB2 byte range {}-{} from {rel}",
                chunk.start, chunk.end_inclusive
            )
        })?;
        for item in chunk.items {
            let local_start = (item.offset - chunk.start) as usize;
            let local_end = local_start + (item.length as usize);
            let slice = &buf[local_start..local_end];
            let vals = decode_grib2_points(slice, targets)
                .with_context(|| format!("Decoding {:?} from {rel}", item.field))?;
            for (cell_idx, val_opt) in vals.into_iter().enumerate() {
                if let Some(val) = val_opt {
                    assign_gfs_field(&mut out[cell_idx], item.field, val);
                }
            }
        }
    }
    Ok(out)
}

/// Fetch official NOAA GFS 0.25 deg GRIB2 forecast + short-lead past transition in pure Rust.
pub fn fetch_noaa_gfs_025(
    lat: f64,
    lon: f64,
    past_days: u32,
    forecast_days: u32,
) -> Result<HourlyData> {
    let mut series = fetch_noaa_gfs_025_points(&[(lat, lon)], past_days, forecast_days)?;
    series.pop().context("Missing single-point NOAA GFS series")
}

/// Fetch official NOAA GFS 0.25 deg GRIB2 across every active cell in `spec` with shared GRIB2 downloads.
pub fn fetch_noaa_gfs_025_grid(
    spec: &RegionalGridSpec,
    past_days: u32,
    forecast_days: u32,
) -> Result<RegionalHourlyGrid> {
    let targets: Vec<(f64, f64)> = spec
        .active_cells()
        .into_iter()
        .map(|(_, _, lat, lon)| (lat, lon))
        .collect();
    let series = fetch_noaa_gfs_025_points(&targets, past_days, forecast_days)?;
    RegionalHourlyGrid::from_active_series(spec.clone(), series)
}

fn fetch_noaa_gfs_025_points(
    targets: &[(f64, f64)],
    past_days: u32,
    forecast_days: u32,
) -> Result<Vec<HourlyData>> {
    if targets.is_empty() {
        bail!("Target coordinate list cannot be empty");
    }
    for &(lat, lon) in targets {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            bail!("Point ({lat}, {lon}) is outside valid geographic range");
        }
    }

    let now_epoch_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let forecast_days_clamped = forecast_days.clamp(1, 16);
    let target_fc_step = snap_gfs_step(forecast_days_clamped * 24);
    let mirrors = mirror_candidates();
    let probe_agent = build_http_agent();

    let (anchor_cycle, primary_mirror) =
        discover_latest_cycle(&probe_agent, &mirrors, now_epoch_s, target_fc_step)?;

    let mut ordered_mirrors = vec![primary_mirror];
    for m in mirrors {
        if !ordered_mirrors.contains(&m) {
            ordered_mirrors.push(m);
        }
    }

    let start_epoch = anchor_cycle - (past_days as i64) * 86_400;
    let total_hours = ((past_days + forecast_days_clamped) as usize) * 24;
    let end_epoch = start_epoch + ((total_hours as i64) - 1) * 3600;

    let mut step_reqs: Vec<StepRequirement> = Vec::new();
    // Tail from pre-start 6h cycle so hour `start_epoch` gets exact `(start_epoch-1h, start_epoch]` flux
    for step_h in [3u32, 6] {
        step_reqs.push(StepRequirement {
            cycle_epoch: start_epoch - 21_600,
            step_hours: step_h,
            want_inst: false,
            want_flux: true,
            want_soil_and_elev: false,
        });
    }

    // Past 6h cycles covering [start_epoch, anchor_cycle)
    let mut past_cycle = start_epoch;
    let mut is_first_point = true;
    while past_cycle < anchor_cycle {
        for &step_h in &[0u32, 3, 6] {
            let want_inst = step_h < 6;
            let want_soil = is_first_point && step_h == 0;
            step_reqs.push(StepRequirement {
                cycle_epoch: past_cycle,
                step_hours: step_h,
                want_inst,
                want_flux: step_h > 0,
                want_soil_and_elev: want_soil,
            });
            if want_soil {
                is_first_point = false;
            }
        }
        past_cycle += 21_600;
    }

    // Anchor forecast cycle (0h..=target_fc_step step 3h)
    for step_h in build_gfs_steps(forecast_days_clamped * 24) {
        step_reqs.push(StepRequirement {
            cycle_epoch: anchor_cycle,
            step_hours: step_h,
            want_inst: true,
            want_flux: step_h > 0,
            want_soil_and_elev: step_h == 0,
        });
    }

    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let results_mu = std::sync::Mutex::new(Vec::with_capacity(step_reqs.len()));
    let agent = build_http_agent();

    std::thread::scope(|scope| {
        for _ in 0..RANGE_WORKER_THREADS {
            scope.spawn(|| loop {
                let idx = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if idx >= step_reqs.len() {
                    break;
                }
                let req = step_reqs[idx];
                let res = fetch_and_decode_gfs_step_multi(&agent, &ordered_mirrors, req, targets);
                if let Ok(mut guard) = results_mu.lock() {
                    guard.push((req, res));
                }
            });
        }
    });

    let raw_results = results_mu
        .into_inner()
        .map_err(|_| anyhow::anyhow!("NOAA GFS worker result mutex poisoned"))?;

    let mut decoded_by_key: HashMap<(i64, u32), Vec<DecodedGfsStep>> = HashMap::new();
    for (req, res) in raw_results {
        match res {
            Ok(decoded) => {
                decoded_by_key.insert((req.cycle_epoch, req.step_hours), decoded);
            }
            Err(err) => {
                if req.cycle_epoch == anchor_cycle {
                    return Err(err);
                }
                eprintln!(
                    "[!] Warning: skipped past NOAA GFS step f{:03} for cycle {}: {err}",
                    req.step_hours,
                    epoch_to_iso_hour(req.cycle_epoch)
                );
            }
        }
    }

    let mut out_series = Vec::with_capacity(targets.len());
    for (cell_idx, &(lat, lon)) in targets.iter().enumerate() {
        let mut inst_knots: BTreeMap<i64, InstSample> = BTreeMap::new();
        let mut acc_hourly: HashMap<i64, (f64, f64, f64)> = HashMap::new();

        let mut steps_by_cycle: BTreeMap<i64, Vec<(u32, &DecodedGfsStep)>> = BTreeMap::new();
        for ((cycle, step_h), decoded_vec) in &decoded_by_key {
            steps_by_cycle
                .entry(*cycle)
                .or_default()
                .push((*step_h, &decoded_vec[cell_idx]));
        }

        for (cycle, mut list) in steps_by_cycle {
            list.sort_by_key(|(s, _)| *s);
            for &(step_h, dec) in &list {
                let valid_epoch = cycle + (step_h as i64) * 3600;
                if let (Some(t2m), Some(d2m), Some(sp), Some(u10), Some(v10)) =
                    (dec.t2m_c, dec.d2m_c, dec.sp_hpa, dec.u10_ms, dec.v10_ms)
                {
                    inst_knots.insert(
                        valid_epoch,
                        InstSample {
                            t2m_c: t2m,
                            d2m_c: d2m,
                            sp_hpa: sp,
                            u10_ms: u10,
                            v10_ms: v10,
                            tcc_pct: dec.tcc_pct.unwrap_or(20.0),
                        },
                    );
                }
            }

            // Convert each stepped GFS forecast output to 3h sub-windows `(s - 3, s]`
            for idx in 0..list.len() {
                let (s2, d2) = list[idx];
                if s2 == 0 {
                    continue;
                }
                let prev_entry = idx
                    .checked_sub(1)
                    .map(|pi| list[pi])
                    .filter(|(ps, _)| *ps < s2 && s2 - *ps == 3);
                let s1 = prev_entry.map(|(ps, _)| ps).unwrap_or(s2.saturating_sub(3));
                let d1 = prev_entry.map(|(_, pd)| pd);
                let dt_h = (s2 - s1) as f64;

                let pr_mm_h =
                    resolve_subwindow_mean(d1.and_then(|d| d.prate_mm_h), d2.prate_mm_h, s1, s2)
                        .unwrap_or(0.0);
                let sw_w_m2 =
                    resolve_subwindow_mean(d1.and_then(|d| d.dswrf_w_m2), d2.dswrf_w_m2, s1, s2)
                        .unwrap_or(0.0);
                let lw_w_m2 =
                    resolve_subwindow_mean(d1.and_then(|d| d.dlwrf_w_m2), d2.dlwrf_w_m2, s1, s2)
                        .unwrap_or(f64::NAN);

                let sw_j_total = sw_w_m2 * dt_h * 3600.0;
                let mut bucket_hours = Vec::with_capacity((s2 - s1) as usize);
                for h in (s1 + 1)..=s2 {
                    let valid_epoch = cycle + (h as i64) * 3600;
                    if valid_epoch >= start_epoch && valid_epoch <= end_epoch {
                        bucket_hours.push(valid_epoch);
                    }
                }
                if !bucket_hours.is_empty() {
                    let sw_hourly = distribute_shortwave_j(
                        sw_j_total * (bucket_hours.len() as f64 / dt_h),
                        &bucket_hours,
                        lat,
                        lon,
                    );
                    for (h_epoch, sw_w) in bucket_hours.into_iter().zip(sw_hourly) {
                        acc_hourly.insert(h_epoch, (pr_mm_h, sw_w, lw_w_m2));
                    }
                }
            }
        }

        let soil_src = decoded_by_key
            .get(&(start_epoch, 0))
            .map(|v| &v[cell_idx])
            .filter(|d| d.sot1_c.is_some() || d.elev_m.is_some())
            .or_else(|| decoded_by_key.get(&(anchor_cycle, 0)).map(|v| &v[cell_idx]));

        let soil_state = soil_src
            .map(|d| InitialSoilState {
                elev_m: d.elev_m,
                sd_m: d.sd_m,
                sot1_c: d.sot1_c,
                sot2_c: d.sot2_c,
                sot3_c: d.sot3_c,
                sot4_c: d.sot4_c.or(d.sot3_c),
                vsw1: d.vsw1,
                vsw2: d.vsw2,
                vsw3: d.vsw3,
                vsw4: d.vsw4.or(d.vsw3),
            })
            .unwrap_or_default();

        out_series.push(build_hourly_series(
            start_epoch,
            total_hours,
            &inst_knots,
            &acc_hourly,
            &soil_state,
        )?);
    }

    Ok(out_series)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gfs_idx_lengths_and_ave_windows() {
        let sample_idx = b"\
561:1000:d=2026111200:PRES:surface:3 hour fcst:
562:2500:d=2026111200:TMP:2 m above ground:3 hour fcst:
563:3700:d=2026111200:DSWRF:surface:0-6 hour ave fcst:
564:5000:d=2026111200:TCDC:entire atmosphere:3 hour fcst:
565:6000:d=2026111200:VWSH:PV=-2e-06:3 hour fcst:
";
        let entries = parse_gfs_idx(sample_idx).unwrap();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].offset, 1000);
        assert_eq!(entries[0].length, 1500);
        assert_eq!(entries[2].var, "DSWRF");
        assert_eq!(parse_ave_window(&entries[2].fcst), Some((0, 6)));
        assert_eq!(
            match_gfs_field(&entries[2], 6, true, true, false),
            Some(GfsFieldKey::DswrfAve(0, 6))
        );
        assert_eq!(
            match_gfs_field(&entries[3], 3, true, true, false),
            Some(GfsFieldKey::TcdcAtm)
        );
    }

    #[test]
    fn resolves_3h_subwindow_from_6h_gfs_average() {
        let m_0_3 = Some(AveSample {
            start_h: 0,
            end_h: 3,
            val: 100.0,
        });
        let m_0_6 = Some(AveSample {
            start_h: 0,
            end_h: 6,
            val: 250.0,
        });
        let sub = resolve_subwindow_mean(m_0_3, m_0_6, 3, 6).unwrap();
        // (6 * 250 - 3 * 100) / 3 = 400.0
        assert!((sub - 400.0).abs() < 1e-6, "got {sub}");
    }

    #[test]
    fn gfs_step_schedule_is_uniform_3h_to_16_days() {
        assert_eq!(snap_gfs_step(168), 168);
        assert_eq!(snap_gfs_step(385), 384);
        let steps = build_gfs_steps(24);
        assert_eq!(steps, vec![0, 3, 6, 9, 12, 15, 18, 21, 24]);
    }

    #[test]
    #[ignore = "Requires live network access to NOAA GFS Open Data"]
    fn live_fetch_noaa_gfs_smoke() {
        let start = std::time::Instant::now();
        let data = fetch_noaa_gfs_025(41.79, 115.75, 1, 2).expect("live gfs fetch");
        let elapsed = start.elapsed();
        println!(
            "GFS fetched {} hours in {:.2}s; elev={:?}m; t0={}; t_end={}",
            data.time.len(),
            elapsed.as_secs_f64(),
            data.elevation_m,
            data.time.first().unwrap(),
            data.time.last().unwrap()
        );
        println!(
            "GFS idx 0: T2m={:?}C D2m={:?}C Sp={:?}hPa Prec={:?}mm/h Wind={:?}m/s SW={:?}W/m2 LW={:?}W/m2 TCC={:?}%",
            data.temperature_2m[0],
            data.dew_point_2m[0],
            data.surface_pressure[0],
            data.precipitation[0],
            data.wind_speed_10m[0],
            data.shortwave_radiation[0],
            data.longwave_radiation[0],
            data.cloud_cover[0],
        );
        println!(
            "GFS Soil idx 0: T=({:?}, {:?}, {:?}) SW=({:?}, {:?}, {:?}) SD={:?}",
            data.soil_temperature_0_to_7cm[0],
            data.soil_temperature_7_to_28cm[0],
            data.soil_temperature_28_to_100cm[0],
            data.soil_moisture_0_to_7cm[0],
            data.soil_moisture_7_to_28cm[0],
            data.soil_moisture_28_to_100cm[0],
            data.snow_depth[0],
        );
        assert_eq!(data.time.len(), 72);
        assert!(data.elevation_m.is_some());
        assert!(data.longwave_radiation.iter().any(|v| v.is_some()));
        assert!(data.soil_temperature_0_to_7cm[0].is_some());
        assert!(data.soil_moisture_0_to_7cm[0].is_some());
    }
}
