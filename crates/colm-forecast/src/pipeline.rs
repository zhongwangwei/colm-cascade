//! Forecast execution pipeline coordinator.

use anyhow::{Context, Result};
use std::path::PathBuf;

use crate::client::{fetch_open_meteo_ifs, fetch_open_meteo_ifs_grid};
use crate::ecmwf_open_data::{
    fetch_ecmwf_aifs_025, fetch_ecmwf_aifs_025_grid, fetch_ecmwf_open_data_ifs,
    fetch_ecmwf_open_data_ifs_grid,
};
use crate::ensemble::{fetch_multi_model_ensemble, fetch_multi_model_ensemble_grid};
use crate::nc_writer::write_point_forcing_nc_with_meta;
use crate::noaa_gfs::{fetch_noaa_gfs_025, fetch_noaa_gfs_025_grid};
use crate::region::{BoundingBox, RegionalGridSpec, RegionalHourlyGrid, SpatialDomainKind};

/// Configuration for running a single-site forecast pipeline.
#[derive(Debug, Clone)]
pub struct ForecastConfig {
    pub site_name: String,
    pub latitude: f64,
    pub longitude: f64,
    pub source_id: String,
    pub past_days: u32,
    pub forecast_days: u32,
    pub output_dir: PathBuf,
}

impl Default for ForecastConfig {
    fn default() -> Self {
        Self {
            site_name: "CN-Cng".to_string(),
            latitude: 41.79,
            longitude: 115.75,
            source_id: "ecmwf_ifs025".to_string(),
            past_days: 5,
            forecast_days: 14,
            output_dir: PathBuf::from("forcing"),
        }
    }
}

/// Map a forecast source identifier to a compact filename-safe provider slug.
pub fn source_file_slug(source_id: &str) -> String {
    match source_id.trim() {
        "ecmwf_ifs025" => "openmeteo-ifs".to_string(),
        "ecmwf_ifs_official" => "ecmwf-ifs".to_string(),
        "ecmwf_ifs_ens" => "ecmwf-ifs-ens".to_string(),
        "noaa_gfs" => "noaa-gfs".to_string(),
        "ecmwf_aifs" | "ecmwf_aifs025" => "ecmwf-aifs".to_string(),
        "cma_gfs" => "cma-gfs".to_string(),
        "cma_cldas" => "cma-cldas".to_string(),
        "multi_model" => "multi-model".to_string(),
        other => {
            let mut slug = String::new();
            let mut prev_dash = false;
            for ch in other.chars() {
                if ch.is_ascii_alphanumeric() {
                    slug.push(ch.to_ascii_lowercase());
                    prev_dash = false;
                } else if !prev_dash && !slug.is_empty() {
                    slug.push('-');
                    prev_dash = true;
                }
            }
            let trimmed = slug.trim_matches('-');
            if trimmed.is_empty() {
                "unknown-src".to_string()
            } else {
                trimmed.to_string()
            }
        }
    }
}

/// Map a forecast source identifier to a compact spatial resolution filename token.
pub fn source_spatial_slug(source_id: &str) -> &'static str {
    match source_id.trim() {
        "cma_gfs" => "0.125deg",
        "cma_cldas" => "0.05deg",
        "multi_model" => "hybrid",
        _ => "0.25deg",
    }
}

fn format_coord_token(val: f64, pos_hemi: char, neg_hemi: char) -> String {
    if !val.is_finite() {
        return format!("0.00{pos_hemi}");
    }
    let hemi = if val < 0.0 { neg_hemi } else { pos_hemi };
    format!("{:.2}{hemi}", val.abs())
}

fn compact_utc_hour_from_iso(iso: &str) -> Option<String> {
    let mut parts = iso.split('T');
    let date_part = parts.next()?.trim();
    let date_digits: String = date_part.chars().filter(|c| c.is_ascii_digit()).collect();
    if date_digits.len() < 8 {
        return None;
    }
    let yyyymmdd = &date_digits[..8];
    let hh = parts
        .next()
        .map(|time_part| {
            time_part
                .trim()
                .chars()
                .filter(|c| c.is_ascii_digit())
                .take(2)
                .collect::<String>()
        })
        .filter(|digits| digits.len() == 2)
        .unwrap_or_else(|| "00".to_string());
    Some(format!("{yyyymmdd}T{hh}Z"))
}

/// Build an unambiguous, metadata-rich CoLM point forcing filename.
///
/// Format:
/// `{site}_{lat}{N|S}_{lon}{E|W}_{sourceSlug}_{spatialSlug}_1h_init{YYYYMMDD}T{HH}Z_p{pastDays}d_f{forecastDays}d_forcing.nc`
pub fn build_forcing_filename(
    site_name: &str,
    latitude: f64,
    longitude: f64,
    source_id: &str,
    past_days: u32,
    forecast_days: u32,
    init_iso_or_yyyymmdd: Option<&str>,
) -> String {
    let mut site_clean = String::new();
    let mut prev_under = false;
    for ch in site_name.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
            site_clean.push(ch);
            prev_under = false;
        } else if !prev_under && !site_clean.is_empty() {
            site_clean.push('_');
            prev_under = true;
        }
    }
    let site = site_clean.trim_matches('_');
    let site = if site.is_empty() { "Site" } else { site };
    let lat_tok = format_coord_token(latitude, 'N', 'S');
    let lon_tok = format_coord_token(longitude, 'E', 'W');
    let src_tok = source_file_slug(source_id);
    let res_tok = source_spatial_slug(source_id);
    let init_tag = init_iso_or_yyyymmdd
        .and_then(compact_utc_hour_from_iso)
        .unwrap_or_else(|| "unknown".to_string());

    format!(
        "{site}_{lat_tok}_{lon_tok}_{src_tok}_{res_tok}_1h_init{init_tag}_p{past_days}d_f{forecast_days}d_forcing.nc"
    )
}

/// Build an unambiguous filename for a regional bbox or watershed NetCDF forcing product.
#[allow(clippy::too_many_arguments)]
pub fn build_regional_forcing_filename(
    site_name: &str,
    mode: SpatialDomainKind,
    bbox: &BoundingBox,
    step_deg: f64,
    source_id: &str,
    past_days: u32,
    forecast_days: u32,
    init_iso_or_yyyymmdd: Option<&str>,
) -> String {
    let mut site_clean = String::new();
    let mut prev_under = false;
    for ch in site_name.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
            site_clean.push(ch);
            prev_under = false;
        } else if !prev_under && !site_clean.is_empty() {
            site_clean.push('_');
            prev_under = true;
        }
    }
    let site = site_clean.trim_matches('_');
    let site = if site.is_empty() { "Region" } else { site };
    let s_tok = format_coord_token(bbox.south, 'N', 'S');
    let n_tok = format_coord_token(bbox.north, 'N', 'S');
    let w_tok = format_coord_token(bbox.west, 'E', 'W');
    let e_tok = format_coord_token(bbox.east, 'E', 'W');
    let src_tok = source_file_slug(source_id);
    let init_tag = init_iso_or_yyyymmdd
        .and_then(compact_utc_hour_from_iso)
        .unwrap_or_else(|| "unknown".to_string());
    let res_tok = format!("{}-{:.2}deg", mode.as_str(), step_deg);

    format!(
        "{site}_{s_tok}-{n_tok}_{w_tok}-{e_tok}_{src_tok}_{res_tok}_1h_init{init_tag}_p{past_days}d_f{forecast_days}d_forcing.nc"
    )
}

/// Fetch regional hourly forcing grid across all active cells in `spec`.
pub fn fetch_regional_for_source(
    source_id: &str,
    spec: &RegionalGridSpec,
    past_days: u32,
    forecast_days: u32,
) -> Result<(RegionalHourlyGrid, &'static str, &'static str)> {
    match source_id.trim() {
        "ecmwf_ifs025" => match fetch_open_meteo_ifs_grid(spec, past_days, forecast_days) {
            Ok(grid) => Ok((
                grid,
                "Open-Meteo API ecmwf_ifs025 (Regional Grid)",
                "Generated by colm-forecast regional pipeline from Open-Meteo ECMWF IFS",
            )),
            Err(open_meteo_err) => {
                eprintln!(
                    "[warn] Open-Meteo regional fetch failed ({open_meteo_err:#}); falling back to ECMWF Official Open Data 0.25 deg GRIB2"
                );
                let grid = fetch_ecmwf_open_data_ifs_grid(spec, past_days, forecast_days)
                    .with_context(|| {
                        format!(
                            "Open-Meteo regional fetch failed ({open_meteo_err}) and ECMWF Official Open Data fallback also failed"
                        )
                    })?;
                Ok((
                    grid,
                    "ECMWF IFS Official Open Data 0.25 deg GRIB2 (Open-Meteo fallback)",
                    "Generated in pure Rust by colm-forecast regional pipeline via automatic ECMWF Open Data fallback",
                ))
            }
        },
        "ecmwf_ifs_official" => {
            let grid = fetch_ecmwf_open_data_ifs_grid(spec, past_days, forecast_days)
                .context("Failed to fetch regional forecast grid from ECMWF Official Open Data GRIB2")?;
            Ok((
                grid,
                "ECMWF IFS Official Open Data 0.25 deg GRIB2 (Regional Grid)",
                "Generated in pure Rust by colm-forecast regional pipeline from ECMWF Open Data GRIB2",
            ))
        }
        "noaa_gfs" => {
            let grid = fetch_noaa_gfs_025_grid(spec, past_days, forecast_days)
                .context("Failed to fetch regional forecast grid from NOAA GFS 0.25 deg GRIB2")?;
            Ok((
                grid,
                "NOAA NCEP GFS 0.25 deg GRIB2 (Regional Grid)",
                "Generated in pure Rust by colm-forecast regional pipeline from NOAA GFS Open Data GRIB2",
            ))
        }
        "ecmwf_aifs025" | "ecmwf_aifs" => {
            let grid = fetch_ecmwf_aifs_025_grid(spec, past_days, forecast_days)
                .context("Failed to fetch regional forecast grid from ECMWF AIFS Official Open Data GRIB2")?;
            Ok((
                grid,
                "ECMWF AIFS-Single Official Open Data 0.25 deg GRIB2 (Regional Grid)",
                "Generated in pure Rust by colm-forecast regional pipeline from ECMWF AIFS Open Data GRIB2",
            ))
        }
        "ecmwf_ifs_ens" => {
            let grid = crate::ifs_ens::fetch_ecmwf_ifs_ens_grid(spec, past_days, forecast_days)
                .context("Failed to fetch regional ECMWF IFS-ENS 51-member ensemble")?;
            Ok((
                grid,
                "ECMWF IFS-ENS 51-Member Probabilistic Ensemble (0.25 deg)",
                "Generated in pure Rust by colm-forecast regional pipeline via Open-Meteo IFS-ENS API",
            ))
        }
        "multi_model" => {
            let grid = fetch_multi_model_ensemble_grid(spec, past_days, forecast_days)
                .context("Failed to fuse regional Multi-Model Ensemble (IFS + AIFS + GFS)")?;
            Ok((
                grid,
                "CoLM-Disaster Pure-Rust Multi-Model Ensemble Regional Grid (0.45 IFS + 0.30 AIFS + 0.25 GFS)",
                "Generated in pure Rust by colm-forecast regional pipeline via multi-model GRIB2 fusion",
            ))
        }
        other => anyhow::bail!(
            "Forecast source '{other}' is not enabled yet; supported: 'ecmwf_ifs025', 'ecmwf_ifs_official', 'ecmwf_ifs_ens', 'noaa_gfs', 'ecmwf_aifs025', 'multi_model'."
        ),
    }
}

/// Resulting artifacts from the forecast pipeline.
#[derive(Debug)]
pub struct ForecastArtifacts {
    pub forcing_nc_path: PathBuf,
    pub total_hours: usize,
    pub start_time: String,
    pub end_time: String,
}

/// Fetch hourly forcing series for a supported forecast source identifier.
pub fn fetch_hourly_for_source(
    source_id: &str,
    latitude: f64,
    longitude: f64,
    past_days: u32,
    forecast_days: u32,
) -> Result<(crate::HourlyData, &'static str, &'static str)> {
    match source_id.trim() {
        "ecmwf_ifs025" => match fetch_open_meteo_ifs(latitude, longitude, past_days, forecast_days)
        {
            Ok(hourly) => Ok((
                hourly,
                "Open-Meteo API ecmwf_ifs025",
                "Generated by colm-forecast from Open-Meteo ECMWF IFS",
            )),
            Err(open_meteo_err) => {
                eprintln!(
                    "[warn] Open-Meteo fetch failed ({open_meteo_err:#}); falling back to ECMWF Official Open Data 0.25 deg GRIB2"
                );
                let hourly =
                    fetch_ecmwf_open_data_ifs(latitude, longitude, past_days, forecast_days)
                        .with_context(|| {
                            format!(
                                "Open-Meteo fetch failed ({open_meteo_err}) and ECMWF Official Open Data fallback also failed"
                            )
                        })?;
                Ok((
                    hourly,
                    "ECMWF IFS Official Open Data 0.25 deg GRIB2 (Open-Meteo fallback)",
                    "Generated in pure Rust by colm-forecast via automatic ECMWF Open Data fallback",
                ))
            }
        },
        "ecmwf_ifs_official" => {
            let hourly = fetch_ecmwf_open_data_ifs(latitude, longitude, past_days, forecast_days)
                .context("Failed to fetch forecast from ECMWF Official Open Data GRIB2")?;
            Ok((
                hourly,
                "ECMWF IFS Official Open Data 0.25 deg GRIB2 (ifs/0p25/oper)",
                "Generated in pure Rust by colm-forecast from ECMWF Open Data GRIB2",
            ))
        }
        "noaa_gfs" => {
            let hourly = fetch_noaa_gfs_025(latitude, longitude, past_days, forecast_days)
                .context("Failed to fetch forecast from NOAA GFS 0.25 deg GRIB2")?;
            Ok((
                hourly,
                "NOAA NCEP GFS 0.25 deg GRIB2 (pgrb2.0p25)",
                "Generated in pure Rust by colm-forecast from NOAA GFS Open Data GRIB2",
            ))
        }
        "ecmwf_aifs025" | "ecmwf_aifs" => {
            let hourly = fetch_ecmwf_aifs_025(latitude, longitude, past_days, forecast_days)
                .context("Failed to fetch forecast from ECMWF AIFS Official Open Data GRIB2")?;
            Ok((
                hourly,
                "ECMWF AIFS-Single Official Open Data 0.25 deg GRIB2 (aifs-single/0p25/oper)",
                "Generated in pure Rust by colm-forecast from ECMWF AIFS Open Data GRIB2",
            ))
        }
        "ecmwf_ifs_ens" => {
            let hourly =
                crate::ifs_ens::fetch_ecmwf_ifs_ens(latitude, longitude, past_days, forecast_days)
                    .context("Failed to fetch ECMWF IFS-ENS 51-member ensemble")?;
            Ok((
                hourly,
                "ECMWF IFS-ENS 51-Member Probabilistic Ensemble (0.25 deg)",
                "Generated in pure Rust by colm-forecast via Open-Meteo IFS-ENS 51-member API",
            ))
        }
        "multi_model" => {
            let hourly = fetch_multi_model_ensemble(latitude, longitude, past_days, forecast_days)
                .context("Failed to fuse Multi-Model Ensemble (IFS + AIFS + GFS)")?;
            Ok((
                hourly,
                "CoLM-Disaster Pure-Rust Multi-Model Ensemble (0.45 ECMWF IFS + 0.30 ECMWF AIFS + 0.25 NOAA GFS)",
                "Generated in pure Rust by colm-forecast via weighted multi-model GRIB2 fusion",
            ))
        }
        other => anyhow::bail!(
            "Forecast source '{other}' is not enabled yet; supported: 'ecmwf_ifs025', 'ecmwf_ifs_official', 'ecmwf_ifs_ens', 'noaa_gfs', 'ecmwf_aifs025', 'multi_model'."
        ),
    }
}

/// Execute the ingestion and conversion step of the pipeline.
pub fn run_forecast_pipeline(config: &ForecastConfig) -> Result<ForecastArtifacts> {
    println!(
        "[*] Fetching forecast ({}) for {} (lat: {}, lon: {}) [past: {}d, forward: {}d]...",
        config.source_id,
        config.site_name,
        config.latitude,
        config.longitude,
        config.past_days,
        config.forecast_days
    );

    let (hourly, source_attr, history_attr) = fetch_hourly_for_source(
        &config.source_id,
        config.latitude,
        config.longitude,
        config.past_days,
        config.forecast_days,
    )?;

    let total_hours = hourly.time.len();
    if total_hours == 0 {
        anyhow::bail!("No forecast records returned");
    }

    let start_time = hourly.time.first().cloned().unwrap_or_default();
    let end_time = hourly.time.last().cloned().unwrap_or_default();

    println!(
        "[+] Successfully received {total_hours} hourly time steps ({start_time} to {end_time})"
    );

    let t0_idx = hourly
        .t0_index_hint
        .unwrap_or_else(|| (config.past_days as usize) * 24)
        .min(total_hours.saturating_sub(1));
    let init_iso = hourly.time.get(t0_idx).map(String::as_str);
    let filename = build_forcing_filename(
        &config.site_name,
        config.latitude,
        config.longitude,
        &config.source_id,
        config.past_days,
        config.forecast_days,
        init_iso,
    );
    let forcing_nc_path = config.output_dir.join(&filename);

    println!(
        "[*] Converting variables and generating NetCDF forcing file: {}",
        forcing_nc_path.display()
    );
    write_point_forcing_nc_with_meta(
        &hourly,
        config.latitude as f32,
        config.longitude as f32,
        &forcing_nc_path,
        source_attr,
        history_attr,
    )?;

    println!("[+] NetCDF forcing file successfully written!");

    Ok(ForecastArtifacts {
        forcing_nc_path,
        total_hours,
        start_time,
        end_time,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_explicit_forcing_filename_matching_frontend_schema() {
        let name = build_forcing_filename(
            "CN-Cng",
            41.79,
            115.75,
            "ecmwf_ifs025",
            5,
            14,
            Some("2026-11-12T00:00"),
        );
        assert_eq!(
            name,
            "CN-Cng_41.79N_115.75E_openmeteo-ifs_0.25deg_1h_init20261112T00Z_p5d_f14d_forcing.nc"
        );

        let south_west = build_forcing_filename(
            "Amazon Test",
            -3.15,
            -60.02,
            "ecmwf_ifs_official",
            3,
            7,
            Some("2026-11-12T12:00"),
        );
        assert_eq!(
            south_west,
            "Amazon_Test_3.15S_60.02W_ecmwf-ifs_0.25deg_1h_init20261112T12Z_p3d_f7d_forcing.nc"
        );
    }
}
