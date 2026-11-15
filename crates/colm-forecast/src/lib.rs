//! colm-forecast: Real-time meteorological forecast ingestion and pipeline for CoLM.
//!
//! Provides API clients for Open-Meteo (ECMWF IFS, GFS, etc.),
//! pure-Rust radiation and humidity conversions, and NetCDF output
//! compliant with CoLM point/regional forcing specifications.

pub mod cds_era5;
pub mod client;
pub mod ecmwf_open_data;
pub mod ensemble;
pub mod grib_http;
pub mod grid_riverlake;
pub mod hazard;
pub mod ifs_ens;
pub mod model_run;
pub mod nc_writer;
pub mod noaa_gfs;
pub mod pipeline;
pub mod radiation;
pub mod region;

pub use cds_era5::{
    cds_api_config_help, default_cdsapirc_path, download_era5land_timeseries,
    load_cds_api_config_at, CdsApiConfig,
};
pub use client::{
    apply_stress_to_hourly, fetch_open_meteo_ifs, fetch_open_meteo_ifs_grid,
    parse_open_meteo_response, post_alert_webhook_json, vector_mean_wind_dir_deg,
    EnsembleMemberForcing, ForcingStressSpec, HourlyData,
};
pub use ecmwf_open_data::{
    fetch_ecmwf_aifs_025, fetch_ecmwf_aifs_025_grid, fetch_ecmwf_open_data_ifs,
    fetch_ecmwf_open_data_ifs_grid,
};
pub use ensemble::{fetch_multi_model_ensemble, fetch_multi_model_ensemble_grid};
pub use grid_riverlake::{
    load_official_unitcatchment_network, resolve_unitcatchment_file, solve_point_grid_riverlake,
    solve_point_grid_riverlake_with_warm, solve_regional_grid_riverlake,
    solve_regional_grid_riverlake_with_runtime, solve_regional_grid_riverlake_with_warm,
    solve_regional_hydro_coupling, solve_regional_hydro_coupling_with_warm,
    try_solve_regional_with_unitcatchment_file, PointRiverLakeOutput, RegionalHydroSolution,
    RegionalRiverLakeSolution, RiverOutletSummary,
};
pub use hazard::{
    apply_point_hydro_coupling, apply_point_hydro_coupling_with_soil,
    apply_point_hydro_coupling_with_state, build_forecast_report,
    build_forecast_report_with_model, build_hydro_ensemble_spread,
    build_regional_forecast_report, build_regional_forecast_report_with_chain,
    build_regional_forecast_report_with_options, compute_infinite_slope_fos,
    populate_regional_cell_ensemble_metrics, DisasterChainSummary, ForecastReport, ForecastSeries,
    ForecastSummary, HazardAssessment, HydroEnsembleMemberSummary, HydroEnsembleSpread, RiskWindow,
    SubHazardAssessment,
};
pub use ifs_ens::{
    fetch_ecmwf_ifs_ens, fetch_ecmwf_ifs_ens_grid, parse_ifs_ens_batch_response,
    parse_ifs_ens_response,
};
pub use model_run::{
    colm_layer_src_idx, derive_point_surface_spec, epochs_from_hourly, initial_soil_profile,
    load_warm_state_bundle, load_warm_state_bundle_for_domain, resolve_rawdata_dir,
    resolve_runtime_dir, resolve_sidecar_binary, run_regional_colm, run_single_point_colm,
    save_t0_warm_state_bundle, CellWarmStateSnapshot, ColmHourlyOutputs, ColmModelExecOpts,
    ColmRunMetadata, ColmRunRequest, ForecastInitDiagnostics, ForecastWarmStateBundle,
    InitialSoilProfile, MaterializedSoilHydraulics, RegionalCellSurfaceSpec, RegionalColmOutputs,
    SoilPhysiographicClass, COLM_SOIL_DEPTHS_CM,
};
pub use nc_writer::{
    write_point_forcing_nc, write_point_forcing_nc_with_meta, write_regional_forcing_nc_with_meta,
};
pub use noaa_gfs::{fetch_noaa_gfs_025, fetch_noaa_gfs_025_grid};
pub use pipeline::{
    build_forcing_filename, build_regional_forcing_filename, fetch_hourly_for_source,
    fetch_regional_for_source, run_forecast_pipeline, source_file_slug, source_spatial_slug,
    ForecastArtifacts, ForecastConfig,
};
pub use radiation::{calculate_forcing_step, ForcingStep};
pub use region::{
    apply_stress_to_regional_grid, decimate_polygon_lat_lon, extract_zip_boundary_files,
    find_primary_boundary_file, parse_geojson_polygon_lat_lon, point_in_polygon, BoundingBox,
    RegionalCellSeries, RegionalCellSummary, RegionalEnsembleMemberGrid, RegionalGridSpec,
    RegionalHourlyGrid, RegionalSummary, SpatialDomainKind,
};
