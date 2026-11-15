//! Pure-Rust ECMWF Open Data 0.25 deg GRIB2 client (`ifs/0p25/oper` & `aifs-single/0p25/oper`).
//!
//! Fetches official 0.25 deg operational `.index` manifests
//! and byte-range GRIB2 slices directly over HTTPS (`data.ecmwf.int` primary,
//! AWS Open Data S3 mirror fallback), decodes CCSDS/Simple GRIB2 fields via the
//! pure-Rust `grib` crate (`rust-aec`), and constructs an hourly `HourlyData`
//! time series with real `strd` downward longwave radiation and initial soil
//! profile layers (`sot`/`vsw` levels 1..3 where available).

use std::collections::{BTreeMap, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::client::HourlyData;
use crate::grib_http::{
    build_hourly_series, build_http_agent, coalesce_byte_requests, decode_grib2_points,
    distribute_shortwave_j, epoch_to_iso_hour, epoch_to_ymd_hh, fetch_bytes_with_retry,
    fetch_with_mirror_fallback, ByteRequest, InitialSoilState, InstSample, GRAVITY,
    RANGE_WORKER_THREADS,
};
use crate::region::{RegionalGridSpec, RegionalHourlyGrid};

const ECMWF_MIRRORS: [&str; 2] = [
    "https://ecmwf-forecasts.s3.eu-central-1.amazonaws.com",
    "https://data.ecmwf.int/forecasts",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum FieldKey {
    T2m,
    D2m,
    Sp,
    U10,
    V10,
    Tcc,
    Tp,
    Ssrd,
    Strd,
    Sd,
    Sot1,
    Sot2,
    Sot3,
    Sot4,
    Vsw1,
    Vsw2,
    Vsw3,
    Vsw4,
    Orz,
}

#[derive(Debug, Clone, Deserialize)]
struct IndexEntry {
    param: String,
    #[serde(default)]
    levtype: String,
    #[serde(default)]
    levelist: Option<String>,
    #[serde(rename = "_offset")]
    offset: u64,
    #[serde(rename = "_length")]
    length: u64,
}

#[derive(Debug, Clone, Copy)]
struct StepRequirement {
    cycle_epoch: i64,
    step_hours: u32,
    want_inst: bool,
    want_acc: bool,
    want_soil_and_elev: bool,
}

#[derive(Debug, Default, Clone)]
struct DecodedStep {
    t2m_c: Option<f64>,
    d2m_c: Option<f64>,
    sp_hpa: Option<f64>,
    u10_ms: Option<f64>,
    v10_ms: Option<f64>,
    tcc_pct: Option<f64>,
    tp_acc_mm: Option<f64>,
    ssrd_acc_j: Option<f64>,
    strd_acc_j: Option<f64>,
    sd_m: Option<f64>,
    sot1_c: Option<f64>,
    sot2_c: Option<f64>,
    sot3_c: Option<f64>,
    sot4_c: Option<f64>,
    vsw1: Option<f64>,
    vsw2: Option<f64>,
    vsw3: Option<f64>,
    vsw4: Option<f64>,
    elev_m: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EcmwfModelStream {
    IfsOper,
    AifsSingleOper,
}

impl EcmwfModelStream {
    const fn model_path(self) -> &'static str {
        match self {
            Self::IfsOper => "ifs/0p25/oper",
            Self::AifsSingleOper => "aifs-single/0p25/oper",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::IfsOper => "ECMWF IFS 0.25 deg",
            Self::AifsSingleOper => "ECMWF AIFS 0.25 deg",
        }
    }

    fn snap_step(self, target_hours: u32) -> u32 {
        let clamped = target_hours.min(360);
        match self {
            Self::IfsOper => {
                if clamped <= 144 {
                    clamped.div_ceil(3) * 3
                } else {
                    (144 + (clamped - 144).div_ceil(6) * 6).min(360)
                }
            }
            Self::AifsSingleOper => clamped.div_ceil(6) * 6,
        }
    }

    fn steps_up_to(self, target_hours: u32) -> Vec<u32> {
        let max_step = self.snap_step(target_hours);
        let mut steps = Vec::new();
        let mut s = 0;
        while s <= max_step {
            steps.push(s);
            s += match self {
                Self::IfsOper if s < 144 => 3,
                _ => 6,
            };
        }
        steps
    }

    const fn past_bridge_steps(self) -> &'static [u32] {
        match self {
            Self::IfsOper => &[9, 12],
            Self::AifsSingleOper => &[6, 12],
        }
    }

    const fn past_cycle_steps(self) -> &'static [u32] {
        match self {
            Self::IfsOper => &[0, 3, 6, 9, 12],
            Self::AifsSingleOper => &[0, 6, 12],
        }
    }

    /// `ifs/0p25/oper` encodes `tp` in meters (`m`), whereas `aifs-single/0p25/oper`
    /// already encodes `tp` in `kg m-2` (i.e. `mm`).
    const fn tp_to_mm_scale(self) -> f64 {
        match self {
            Self::IfsOper => 1000.0,
            Self::AifsSingleOper => 1.0,
        }
    }

    /// `ifs/0p25/oper` encodes `tcc` as a dimensionless fraction (`0..1`), whereas
    /// `aifs-single/0p25/oper` encodes `tcc` directly in percent (`0..100`).
    const fn tcc_to_pct_scale(self) -> f64 {
        match self {
            Self::IfsOper => 100.0,
            Self::AifsSingleOper => 1.0,
        }
    }
}

fn cycle_step_stem(stream: EcmwfModelStream, cycle_epoch: i64, step_hours: u32) -> String {
    let (date, hh) = epoch_to_ymd_hh(cycle_epoch);
    format!(
        "{date}/{hh}z/{}/{date}{hh}0000-{step_hours}h-oper-fc",
        stream.model_path()
    )
}

fn mirror_candidates() -> Vec<String> {
    let mut mirrors = Vec::new();
    if let Ok(custom) = std::env::var("COLM_ECMWF_BASE_URL") {
        let trimmed = custom.trim().trim_end_matches('/').to_string();
        if !trimmed.is_empty() {
            mirrors.push(trimmed);
        }
    }
    for default_url in ECMWF_MIRRORS {
        if !mirrors.iter().any(|m| m == default_url) {
            mirrors.push(default_url.to_string());
        }
    }
    mirrors
}

/// Snap requested forecast lead hour to a valid ECMWF IFS 0p25 `oper` output step (`0..=360`).
#[cfg(test)]
pub(crate) fn snap_oper_step(target_hours: u32) -> u32 {
    EcmwfModelStream::IfsOper.snap_step(target_hours)
}

/// Build the ECMWF IFS `oper` step schedule from `0` up to `target_hours` inclusive.
#[cfg(test)]
pub(crate) fn build_oper_steps(target_hours: u32) -> Vec<u32> {
    EcmwfModelStream::IfsOper.steps_up_to(target_hours)
}

fn parse_index_lines(raw: &[u8]) -> Result<Vec<IndexEntry>> {
    let text = std::str::from_utf8(raw).context("ECMWF .index manifest is not UTF-8")?;
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let entry: IndexEntry = serde_json::from_str(trimmed)
            .with_context(|| format!("Invalid ECMWF .index JSON line: {trimmed}"))?;
        out.push(entry);
    }
    Ok(out)
}

fn match_field_key(
    entry: &IndexEntry,
    step_hours: u32,
    want_inst: bool,
    want_acc: bool,
    want_soil_and_elev: bool,
) -> Option<FieldKey> {
    let lvl = entry.levelist.as_deref();
    match (entry.levtype.as_str(), entry.param.as_str(), lvl) {
        ("sfc", "2t", _) if want_inst => Some(FieldKey::T2m),
        ("sfc", "2d", _) if want_inst => Some(FieldKey::D2m),
        ("sfc", "sp", _) if want_inst => Some(FieldKey::Sp),
        ("sfc", "10u", _) if want_inst => Some(FieldKey::U10),
        ("sfc", "10v", _) if want_inst => Some(FieldKey::V10),
        ("sfc", "tcc", _) if want_inst => Some(FieldKey::Tcc),
        ("sfc", "tp", _) if want_acc && step_hours > 0 => Some(FieldKey::Tp),
        ("sfc", "ssrd", _) if want_acc && step_hours > 0 => Some(FieldKey::Ssrd),
        ("sfc", "strd", _) if want_acc && step_hours > 0 => Some(FieldKey::Strd),
        ("sfc", "sd", _) if want_soil_and_elev => Some(FieldKey::Sd),
        ("sfc", "z", _) if want_soil_and_elev => Some(FieldKey::Orz),
        ("sol", "sot", Some("1")) if want_soil_and_elev => Some(FieldKey::Sot1),
        ("sol", "sot", Some("2")) if want_soil_and_elev => Some(FieldKey::Sot2),
        ("sol", "sot", Some("3")) if want_soil_and_elev => Some(FieldKey::Sot3),
        ("sol", "sot", Some("4")) if want_soil_and_elev => Some(FieldKey::Sot4),
        ("sol", "vsw", Some("1")) if want_soil_and_elev => Some(FieldKey::Vsw1),
        ("sol", "vsw", Some("2")) if want_soil_and_elev => Some(FieldKey::Vsw2),
        ("sol", "vsw", Some("3")) if want_soil_and_elev => Some(FieldKey::Vsw3),
        ("sol", "vsw", Some("4")) if want_soil_and_elev => Some(FieldKey::Vsw4),
        _ => None,
    }
}

fn assign_decoded_field(
    stream: EcmwfModelStream,
    step: &mut DecodedStep,
    field: FieldKey,
    raw_val: f64,
) {
    match field {
        FieldKey::T2m => step.t2m_c = Some(raw_val - 273.15),
        FieldKey::D2m => step.d2m_c = Some(raw_val - 273.15),
        FieldKey::Sp => step.sp_hpa = Some(raw_val / 100.0),
        FieldKey::U10 => step.u10_ms = Some(raw_val),
        FieldKey::V10 => step.v10_ms = Some(raw_val),
        FieldKey::Tcc => {
            step.tcc_pct = Some((raw_val * stream.tcc_to_pct_scale()).clamp(0.0, 100.0))
        }
        FieldKey::Tp => step.tp_acc_mm = Some((raw_val * stream.tp_to_mm_scale()).max(0.0)),
        FieldKey::Ssrd => step.ssrd_acc_j = Some(raw_val.max(0.0)),
        FieldKey::Strd => step.strd_acc_j = Some(raw_val.max(0.0)),
        FieldKey::Sd => step.sd_m = Some(raw_val.max(0.0)),
        FieldKey::Sot1 => step.sot1_c = Some(raw_val - 273.15),
        FieldKey::Sot2 => step.sot2_c = Some(raw_val - 273.15),
        FieldKey::Sot3 => step.sot3_c = Some(raw_val - 273.15),
        FieldKey::Sot4 => step.sot4_c = Some(raw_val - 273.15),
        FieldKey::Vsw1 => step.vsw1 = Some(raw_val.clamp(0.0, 1.0)),
        FieldKey::Vsw2 => step.vsw2 = Some(raw_val.clamp(0.0, 1.0)),
        FieldKey::Vsw3 => step.vsw3 = Some(raw_val.clamp(0.0, 1.0)),
        FieldKey::Vsw4 => step.vsw4 = Some(raw_val.clamp(0.0, 1.0)),
        FieldKey::Orz => step.elev_m = Some((raw_val / GRAVITY).max(0.0)),
    }
}

fn discover_latest_cycle(
    agent: &ureq::Agent,
    mirrors: &[String],
    stream: EcmwfModelStream,
    now_epoch_s: i64,
    target_step: u32,
) -> Result<(i64, String)> {
    let base_cycle = now_epoch_s - now_epoch_s.rem_euclid(43_200);
    for back_idx in 0..8 {
        let candidate = base_cycle - back_idx * 43_200;
        let stem_0 = cycle_step_stem(stream, candidate, 0);
        let stem_end = cycle_step_stem(stream, candidate, target_step);
        for mirror in mirrors {
            let probe_0 = format!("{}/{stem_0}.index", mirror.trim_end_matches('/'));
            let probe_end = format!("{}/{stem_end}.index", mirror.trim_end_matches('/'));
            if matches!(fetch_bytes_with_retry(agent, &probe_end, None), Ok(Some(_)))
                && matches!(fetch_bytes_with_retry(agent, &probe_0, None), Ok(Some(_)))
            {
                return Ok((candidate, mirror.clone()));
            }
        }
    }
    bail!(
        "Unable to locate a complete {} Open Data oper cycle for step {target_step}h",
        stream.label()
    )
}

fn fetch_and_decode_step_multi(
    agent: &ureq::Agent,
    mirrors: &[String],
    stream: EcmwfModelStream,
    req: StepRequirement,
    targets: &[(f64, f64)],
) -> Result<Vec<DecodedStep>> {
    let stem = cycle_step_stem(stream, req.cycle_epoch, req.step_hours);
    let idx_bytes = fetch_with_mirror_fallback(agent, mirrors, &format!("{stem}.index"), None)
        .with_context(|| format!("Fetching index {stem}.index"))?;
    let entries = parse_index_lines(&idx_bytes)?;

    let mut byte_requests = Vec::new();
    for entry in &entries {
        if let Some(field) = match_field_key(
            entry,
            req.step_hours,
            req.want_inst,
            req.want_acc,
            req.want_soil_and_elev,
        ) {
            byte_requests.push(ByteRequest {
                field,
                offset: entry.offset,
                length: entry.length,
            });
        }
    }

    let mut out = vec![DecodedStep::default(); targets.len()];
    if req.step_hours == 0 && req.want_acc {
        for cell in &mut out {
            cell.tp_acc_mm = Some(0.0);
            cell.ssrd_acc_j = Some(0.0);
            cell.strd_acc_j = Some(0.0);
        }
    }

    let chunks = coalesce_byte_requests(byte_requests);
    let grib_rel = format!("{stem}.grib2");
    for chunk in chunks {
        let buf = fetch_with_mirror_fallback(
            agent,
            mirrors,
            &grib_rel,
            Some((chunk.start, chunk.end_inclusive)),
        )
        .with_context(|| {
            format!(
                "Fetching GRIB2 byte range {}-{} from {grib_rel}",
                chunk.start, chunk.end_inclusive
            )
        })?;
        for item in chunk.items {
            let local_start = (item.offset - chunk.start) as usize;
            let local_end = local_start + (item.length as usize);
            let slice = &buf[local_start..local_end];
            let vals = decode_grib2_points(slice, targets)
                .with_context(|| format!("Decoding {:?} from {grib_rel}", item.field))?;
            for (cell_idx, val_opt) in vals.into_iter().enumerate() {
                if let Some(val) = val_opt {
                    assign_decoded_field(stream, &mut out[cell_idx], item.field, val);
                }
            }
        }
    }
    Ok(out)
}

/// Fetch official ECMWF IFS 0.25 deg Open Data forecast + past short-lead transition in pure Rust.
pub fn fetch_ecmwf_open_data_ifs(
    lat: f64,
    lon: f64,
    past_days: u32,
    forecast_days: u32,
) -> Result<HourlyData> {
    let mut series = fetch_ecmwf_open_data_stream_points(
        EcmwfModelStream::IfsOper,
        &[(lat, lon)],
        past_days,
        forecast_days,
    )?;
    series
        .pop()
        .context("Missing single-point ECMWF IFS series")
}

/// Fetch official ECMWF IFS 0.25 deg Open Data across every active cell in `spec` with shared GRIB2 downloads.
pub fn fetch_ecmwf_open_data_ifs_grid(
    spec: &RegionalGridSpec,
    past_days: u32,
    forecast_days: u32,
) -> Result<RegionalHourlyGrid> {
    let targets: Vec<(f64, f64)> = spec
        .active_cells()
        .into_iter()
        .map(|(_, _, lat, lon)| (lat, lon))
        .collect();
    let series = fetch_ecmwf_open_data_stream_points(
        EcmwfModelStream::IfsOper,
        &targets,
        past_days,
        forecast_days,
    )?;
    RegionalHourlyGrid::from_active_series(spec.clone(), series)
}

/// Fetch official ECMWF AIFS-Single 0.25 deg Open Data neural forecast + past transition in pure Rust.
pub fn fetch_ecmwf_aifs_025(
    lat: f64,
    lon: f64,
    past_days: u32,
    forecast_days: u32,
) -> Result<HourlyData> {
    let mut series = fetch_ecmwf_open_data_stream_points(
        EcmwfModelStream::AifsSingleOper,
        &[(lat, lon)],
        past_days,
        forecast_days,
    )?;
    series
        .pop()
        .context("Missing single-point ECMWF AIFS series")
}

/// Fetch official ECMWF AIFS-Single 0.25 deg Open Data across every active cell in `spec`.
pub fn fetch_ecmwf_aifs_025_grid(
    spec: &RegionalGridSpec,
    past_days: u32,
    forecast_days: u32,
) -> Result<RegionalHourlyGrid> {
    let targets: Vec<(f64, f64)> = spec
        .active_cells()
        .into_iter()
        .map(|(_, _, lat, lon)| (lat, lon))
        .collect();
    let series = fetch_ecmwf_open_data_stream_points(
        EcmwfModelStream::AifsSingleOper,
        &targets,
        past_days,
        forecast_days,
    )?;
    RegionalHourlyGrid::from_active_series(spec.clone(), series)
}

fn fetch_ecmwf_open_data_stream_points(
    stream: EcmwfModelStream,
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
    let forecast_days_clamped = forecast_days.clamp(1, 15);
    let target_fc_step = stream.snap_step(forecast_days_clamped * 24);
    let mirrors = mirror_candidates();
    let probe_agent = build_http_agent();

    let (anchor_cycle, primary_mirror) =
        discover_latest_cycle(&probe_agent, &mirrors, stream, now_epoch_s, target_fc_step)?;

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
    for &step_h in stream.past_bridge_steps() {
        step_reqs.push(StepRequirement {
            cycle_epoch: start_epoch - 43_200,
            step_hours: step_h,
            want_inst: false,
            want_acc: true,
            want_soil_and_elev: false,
        });
    }

    let mut past_cycle = start_epoch;
    let mut is_first_point = true;
    while past_cycle < anchor_cycle {
        for &step_h in stream.past_cycle_steps() {
            let want_inst = step_h < 12;
            let want_soil = is_first_point && step_h == 0;
            step_reqs.push(StepRequirement {
                cycle_epoch: past_cycle,
                step_hours: step_h,
                want_inst,
                want_acc: true,
                want_soil_and_elev: want_soil,
            });
            if want_soil {
                is_first_point = false;
            }
        }
        past_cycle += 43_200;
    }

    for step_h in stream.steps_up_to(forecast_days_clamped * 24) {
        step_reqs.push(StepRequirement {
            cycle_epoch: anchor_cycle,
            step_hours: step_h,
            want_inst: true,
            want_acc: true,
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
                let res =
                    fetch_and_decode_step_multi(&agent, &ordered_mirrors, stream, req, targets);
                if let Ok(mut guard) = results_mu.lock() {
                    guard.push((req, res));
                }
            });
        }
    });

    let raw_results = results_mu
        .into_inner()
        .map_err(|_| anyhow::anyhow!("ECMWF worker result mutex poisoned"))?;

    let mut decoded_by_key: HashMap<(i64, u32), Vec<DecodedStep>> = HashMap::new();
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
                    "[!] Warning: skipped past {} step {}h for cycle {}: {err}",
                    stream.label(),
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

        let mut steps_by_cycle: BTreeMap<i64, Vec<(u32, &DecodedStep)>> = BTreeMap::new();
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

            for pair in list.windows(2) {
                let (s1, d1) = pair[0];
                let (s2, d2) = pair[1];
                if s2 <= s1 {
                    continue;
                }
                let dt_h = (s2 - s1) as f64;
                let tp1 = d1.tp_acc_mm.unwrap_or(0.0);
                let tp2 = d2.tp_acc_mm.unwrap_or(tp1);
                let ssrd1 = d1.ssrd_acc_j.unwrap_or(0.0);
                let ssrd2 = d2.ssrd_acc_j.unwrap_or(ssrd1);
                let strd1 = d1.strd_acc_j.unwrap_or(0.0);
                let strd2 = d2.strd_acc_j.unwrap_or(strd1);

                let precip_mm_h = (tp2 - tp1).max(0.0) / dt_h;
                let sw_j_total = (ssrd2 - ssrd1).max(0.0);
                let lw_w_m2 = (strd2 - strd1).max(0.0) / (dt_h * 3600.0);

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
                        acc_hourly.insert(h_epoch, (precip_mm_h, sw_w, lw_w_m2));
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
                sot3_c: d.sot3_c.or(d.sot2_c),
                sot4_c: d.sot4_c.or(d.sot3_c).or(d.sot2_c),
                vsw1: d.vsw1,
                vsw2: d.vsw2,
                vsw3: d.vsw3.or(d.vsw2),
                vsw4: d.vsw4.or(d.vsw3).or(d.vsw2),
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
    use crate::grib_http::{interpolate_grid_candidates, wrap_dlon_180, GridPointSample};

    #[test]
    fn oper_step_schedule_matches_ecmwf_3h_then_6h() {
        assert_eq!(snap_oper_step(24), 24);
        assert_eq!(snap_oper_step(145), 150);
        assert_eq!(snap_oper_step(336), 336);
        let steps = build_oper_steps(168);
        assert!(steps.contains(&0));
        assert!(steps.contains(&144));
        assert!(!steps.contains(&147));
        assert!(steps.contains(&150));
        assert_eq!(*steps.last().unwrap(), 168);
    }

    #[test]
    fn aifs_step_schedule_is_strictly_6h_and_paths_match() {
        let aifs = EcmwfModelStream::AifsSingleOper;
        assert_eq!(aifs.snap_step(24), 24);
        assert_eq!(aifs.snap_step(25), 30);
        assert_eq!(aifs.snap_step(336), 336);
        let steps = aifs.steps_up_to(24);
        assert_eq!(steps, vec![0, 6, 12, 18, 24]);
        let stem = cycle_step_stem(aifs, 1_794_441_600, 6);
        assert!(stem.contains("/aifs-single/0p25/oper/"));
        assert!(stem.ends_with("-6h-oper-fc"));
    }

    #[test]
    fn ifs_and_aifs_normalize_tp_and_tcc_units_distinctly() {
        let mut ifs = DecodedStep::default();
        assign_decoded_field(EcmwfModelStream::IfsOper, &mut ifs, FieldKey::Tp, 0.0025);
        assign_decoded_field(EcmwfModelStream::IfsOper, &mut ifs, FieldKey::Tcc, 0.75);
        assert!((ifs.tp_acc_mm.unwrap() - 2.5).abs() < 1e-9);
        assert!((ifs.tcc_pct.unwrap() - 75.0).abs() < 1e-9);

        let mut aifs = DecodedStep::default();
        assign_decoded_field(
            EcmwfModelStream::AifsSingleOper,
            &mut aifs,
            FieldKey::Tp,
            2.5,
        );
        assign_decoded_field(
            EcmwfModelStream::AifsSingleOper,
            &mut aifs,
            FieldKey::Tcc,
            75.0,
        );
        assert!((aifs.tp_acc_mm.unwrap() - 2.5).abs() < 1e-9);
        assert!((aifs.tcc_pct.unwrap() - 75.0).abs() < 1e-9);
    }

    #[test]
    fn coalesce_merges_adjacent_and_nearby_ranges() {
        let reqs = vec![
            ByteRequest {
                field: FieldKey::T2m,
                offset: 1000,
                length: 500,
            },
            ByteRequest {
                field: FieldKey::Sp,
                offset: 1500,
                length: 400,
            },
            ByteRequest {
                field: FieldKey::U10,
                offset: 5_000_000,
                length: 700_000,
            },
        ];
        let chunks = coalesce_byte_requests(reqs);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].start, 1000);
        assert_eq!(chunks[0].end_inclusive, 1899);
        assert_eq!(chunks[0].items.len(), 2);
        assert_eq!(chunks[1].start, 5_000_000);
        assert_eq!(chunks[1].end_inclusive, 5_699_999);
    }

    #[test]
    fn bilinear_handles_antimeridian_wraparound() {
        let samples = vec![
            GridPointSample {
                dlat: 0.15,
                dlon: -0.10,
                val: 10.0,
            },
            GridPointSample {
                dlat: 0.15,
                dlon: 0.15,
                val: 20.0,
            },
            GridPointSample {
                dlat: -0.10,
                dlon: -0.10,
                val: 30.0,
            },
            GridPointSample {
                dlat: -0.10,
                dlon: 0.15,
                val: 40.0,
            },
        ];
        assert!((wrap_dlon_180(0.25 - 359.9) - 0.35).abs() < 1e-6);
        let val = interpolate_grid_candidates(&samples).unwrap();
        assert!((val - 26.0).abs() < 1e-6, "got {val}");
    }

    #[test]
    fn distribute_shortwave_conserves_interval_energy() {
        let hours = vec![
            1_794_441_600 + 4 * 3600,
            1_794_441_600 + 5 * 3600,
            1_794_441_600 + 6 * 3600,
        ];
        let total_j = 3_240_000.0;
        let sw = distribute_shortwave_j(total_j, &hours, 41.79, 115.75);
        let recovered_j: f64 = sw.iter().map(|w| w * 3600.0).sum();
        assert!((recovered_j - total_j).abs() < 1e-3);
    }

    #[test]
    #[ignore = "Requires live network access to ECMWF Open Data"]
    fn live_fetch_ecmwf_smoke() {
        let start = std::time::Instant::now();
        let data = fetch_ecmwf_open_data_ifs(41.79, 115.75, 1, 2).expect("live ecmwf fetch");
        let elapsed = start.elapsed();
        println!(
            "Fetched {} hours in {:.2}s; elev={:?}m; t0={}; t_end={}",
            data.time.len(),
            elapsed.as_secs_f64(),
            data.elevation_m,
            data.time.first().unwrap(),
            data.time.last().unwrap()
        );
        assert_eq!(data.time.len(), 72);
        assert!(data.elevation_m.is_some());
        assert!(data.longwave_radiation.iter().any(|v| v.is_some()));
        assert!(data.soil_temperature_0_to_7cm[0].is_some());
        assert!(data.soil_moisture_0_to_7cm[0].is_some());
    }

    #[test]
    #[ignore = "Requires live network access to ECMWF AIFS Open Data"]
    fn live_fetch_aifs_smoke() {
        let start = std::time::Instant::now();
        let data = fetch_ecmwf_aifs_025(41.79, 115.75, 1, 2).expect("live aifs fetch");
        let elapsed = start.elapsed();
        println!(
            "AIFS fetched {} hours in {:.2}s; elev={:?}m; t0={}; t_end={}; T2m[0]={:?}; LW[1]={:?}",
            data.time.len(),
            elapsed.as_secs_f64(),
            data.elevation_m,
            data.time.first().unwrap(),
            data.time.last().unwrap(),
            data.temperature_2m[0],
            data.longwave_radiation[1]
        );
        assert_eq!(data.time.len(), 72);
        assert!(data.elevation_m.is_some());
        assert!(data.longwave_radiation.iter().any(|v| v.is_some()));
        assert!(data.soil_temperature_0_to_7cm[0].is_some());
        assert!(data.soil_moisture_0_to_7cm[0].is_some());
    }
}
