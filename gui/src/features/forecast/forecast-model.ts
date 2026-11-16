import type { FrozenRevision } from '../../lib/types';

export type HazardId = 'flood' | 'landslide' | 'snowmelt' | 'drought';
export type RiskLevel = 'normal' | 'watch' | 'warning' | 'danger';
export type ForecastHorizonDays = 3 | 7 | 14;
export type PastTransitionDays = 1 | 3 | 5;
export type SpatialMode = 'point' | 'bbox' | 'watershed';
export type InitMode = 'warm_spinup' | 'warm_restart' | 'cold_demo';

export type ForecastSeries = {
  colm_valid_from_epoch_s?: number;
  time_iso: string[];
  epoch_s: number[];
  temp_c: number[];
  dewpoint_c: number[];
  rh_pct: number[];
  qair_g_kg: number[];
  psurf_hpa: number[];
  precip_mm_h: number[];
  forecast_cum_precip_mm: number[];
  wind_ms: number[];
  wind_dir_deg?: number[];
  sw_down_w_m2: number[];
  lw_down_w_m2: number[];
  cloud_pct: number[];
  api_mm: number[];
  saturation_proxy_pct: number[];
  runoff_proxy_mm_h: number[];
  colm_rsur_mm_h?: number[];
  colm_rsub_mm_h?: number[];
  colm_rnof_mm_h?: number[];
  colm_qinfl_mm_h?: number[];
  colm_h2osoi_surf_m3m3?: number[];
  colm_h2osoi_root_m3m3?: number[];
  colm_soil_sat_pct?: number[];
  colm_scv_mm?: number[];
  colm_snowdp_m?: number[];
  colm_t_grnd_c?: number[];
  colm_lfevpa_w_m2?: number[];
  colm_fsena_w_m2?: number[];
  colm_rnet_w_m2?: number[];
  colm_etr_mm_h?: number[];
  colm_zwt_m?: number[];
  colm_wdsrf_mm?: number[];
  colm_frcsat?: number[];
  colm_rsur_ie_mm_h?: number[];
  colm_rsur_se_mm_h?: number[];
  colm_snowmelt_mm_h?: number[];
  routed_discharge_m3s?: number[];
  min_slope_fos?: number[];
  precip_p10_mm_h?: number[];
  precip_p50_mm_h?: number[];
  precip_p90_mm_h?: number[];
  temp_p10_c?: number[];
  temp_p90_c?: number[];
  precip_prob_ge3_pct?: number[];
  precip_prob_ge10_pct?: number[];
  soil_layer_depths_cm?: number[];
  soil_moisture_layers_m3m3?: number[][];
  soil_temp_layers_c?: number[][];
  flood_depth_m?: number[];
};

export type HazardAssessment = {
  id: HazardId;
  level: RiskLevel;
  score: number;
  peak_value: number;
  unit: string;
  peak_time: string | null;
  detail_zh: string;
  detail_en: string;
};

export type RiskWindow = {
  hazard_id: HazardId;
  level: RiskLevel;
  start_time: string;
  end_time: string;
  peak_value: number;
  unit: string;
  summary_zh: string;
  summary_en: string;
};

export type ForecastSummary = {
  t0_index: number;
  t0_time: string;
  t0_epoch_s: number;
  past_hours: number;
  forecast_hours: number;
  past_precip_total_mm: number;
  forecast_precip_total_mm: number;
  max_precip_1h_mm: number;
  max_precip_1h_time: string | null;
  max_precip_24h_mm: number;
  max_precip_24h_time: string | null;
  temp_min_c: number;
  temp_max_c: number;
  wind_max_ms: number;
  api_at_t0_mm: number;
  api_peak_forecast_mm: number;
  saturation_peak_pct: number;
  zero_crossings_forecast: number;
  max_dry_spell_hours: number;
  rainy_hours_forecast: number;
  mean_sw_down_w_m2: number;
  mean_lw_down_w_m2: number;
  colm_executed?: boolean;
  colm_case_dir?: string | null;
  colm_runtime_ms?: number | null;
  colm_landtype?: number | null;
  surface_source?: string | null;
  rawdata_path?: string | null;
  runtime_path?: string | null;
  model_id?: string | null;
  model_revision?: number | null;
  hybrid_enabled?: boolean | null;
  applied_parameter_count?: number | null;
  colm_runoff_scheme?: number | null;
  colm_runoff_total_mm?: number;
  colm_runoff_peak_mm_h?: number;
  colm_runoff_peak_time?: string | null;
  colm_soil_surf_peak_m3m3?: number;
  colm_soil_sat_peak_pct?: number;
  colm_soil_sat_peak_time?: string | null;
  colm_scv_peak_mm?: number;
  colm_snowmelt_max_24h_mm?: number;
  hydro_coupled?: boolean;
  routed_discharge_peak_m3s?: number;
  routed_discharge_peak_time?: string | null;
  min_slope_fos?: number | null;
  min_slope_fos_time?: string | null;
  ensemble_member_count?: number | null;
  forecast_precip_p10_mm?: number | null;
  forecast_precip_p50_mm?: number | null;
  forecast_precip_p90_mm?: number | null;
  prob_24h_ge25_pct?: number | null;
  prob_24h_ge50_pct?: number | null;
};

export type RegionalCellSeries = {
  colm_valid_from_epoch_s?: number;
  precip_mm_h: number[];
  runoff_mm_h: number[];
  soil_sat_pct: number[];
  routed_discharge_m3s?: number[];
  temp_c?: number[];
  dewpoint_c?: number[];
  rh_pct?: number[];
  wind_ms?: number[];
  wind_dir_deg?: number[];
  psurf_hpa?: number[];
  sw_down_w_m2?: number[];
  lw_down_w_m2?: number[];
  cloud_pct?: number[];
  api_mm?: number[];
  colm_rsur_mm_h?: number[];
  colm_rsub_mm_h?: number[];
  colm_qinfl_mm_h?: number[];
  colm_h2osoi_surf_m3m3?: number[];
  colm_h2osoi_root_m3m3?: number[];
  colm_scv_mm?: number[];
  colm_snowdp_m?: number[];
  colm_t_grnd_c?: number[];
  colm_lfevpa_w_m2?: number[];
  colm_fsena_w_m2?: number[];
  colm_rnet_w_m2?: number[];
  colm_etr_mm_h?: number[];
  slope_fos?: number[];
  precip_p10_mm_h?: number[];
  precip_p50_mm_h?: number[];
  precip_p90_mm_h?: number[];
  precip_prob_ge3_pct?: number[];
  precip_prob_ge10_pct?: number[];
  soil_layer_depths_cm?: number[];
  soil_moisture_layers_m3m3?: number[][];
  soil_temp_layers_c?: number[][];
  flood_depth_m?: number[];
};

export type ForecastInitDiagnostics = {
  init_mode: string;
  source_kind: string;
  matched_warm_cells: number;
  total_active_cells: number;
  assimilated_4layer_soil: boolean;
  assimilated_snowpack: boolean;
  hydrated_hydraulic_equilibrium: boolean;
  heterogeneous_soil_classes: string[];
  warm_snapshot_path?: string | null;
  surface_source?: string;
  rawdata_path?: string | null;
};

export type SubHazardAssessment = {
  id: string;
  title: string;
  score: number;
  level: string;
  peak_time?: string | null;
  hotspot_cell_id?: string | null;
  physical_metric_label: string;
  physical_metric_value: number;
  summary: string;
};

export type DisasterChainSummary = {
  init_diagnostics: ForecastInitDiagnostics;
  sub_hazards: SubHazardAssessment[];
  coupled_cascades: string[];
  multi_outlet_count: number;
  domain_peak_outflow_m3s: number;
  max_inundation_depth_m: number;
  min_wetting_fos: number;
  min_paw_fraction: number;
};

export type RiverOutletSummary = {
  rank: number;
  cell_idx: number;
  iy: number;
  ix: number;
  lat: number;
  lon: number;
  basin_name: string;
  drainage_area_km2: number;
  peak_discharge_m3s: number;
  peak_time_idx: number;
  bankfull_discharge_m3s: number;
  peak_stage_ratio: number;
  peak_flood_depth_m: number;
  discharge_m3s?: number[];
};

export type RegionalCellSummary = {
  iy: number;
  ix: number;
  lat: number;
  lon: number;
  elevation_m?: number | null;
  forecast_precip_total_mm: number;
  max_precip_1h_mm: number;
  colm_runoff_total_mm: number;
  colm_runoff_peak_mm_h: number;
  soil_sat_peak_pct: number;
  colm_scv_peak_mm: number;
  overall_level: RiskLevel;
  overall_score: number;
  flood_score: number;
  landslide_score: number;
  snowmelt_score: number;
  drought_score: number;
  slope_deg?: number;
  drainage_area_km2?: number;
  routed_discharge_peak_m3s?: number;
  slope_fos_min?: number;
  flow_to_iy?: number | null;
  flow_to_ix?: number | null;
  peak_flood_depth_m?: number;
  peak_stage_ratio?: number;
  flash_flood_score?: number;
  urban_waterlogging_score?: number;
  paw_fraction_min?: number;
  soil_class?: string;
  ensemble_precip_p10_mm?: number | null;
  ensemble_precip_p50_mm?: number | null;
  ensemble_precip_p90_mm?: number | null;
  ensemble_discharge_p10_m3s?: number | null;
  ensemble_discharge_p90_m3s?: number | null;
  prob_24h_ge25_pct?: number | null;
  prob_24h_ge50_pct?: number | null;
  prob_hydro_exceed_pct?: number | null;
  landtype?: number | null;
  hazards?: HazardAssessment[];
  cell_series?: RegionalCellSeries | null;
};

export type RegionalSummary = {
  spatial_mode: SpatialMode;
  bbox: [number, number, number, number];
  step_deg: number;
  ny: number;
  nx: number;
  active_cells: number;
  area_km2: number;
  area_at_risk_pct: number;
  hotspot_lat: number;
  hotspot_lon: number;
  hotspot_level: RiskLevel;
  hotspot_score: number;
  hydro_coupled?: boolean;
  outlet_lat?: number | null;
  outlet_lon?: number | null;
  outlet_discharge_peak_m3s?: number;
  min_slope_fos?: number | null;
  polygon?: [number, number][];
  max_prob_24h_ge25_pct?: number | null;
  max_prob_24h_ge50_pct?: number | null;
  outlets?: RiverOutletSummary[];
  domain_total_outflow_m3s?: number[];
  max_inundation_depth_m?: number;
  cells: RegionalCellSummary[];
};

export type HydroEnsembleMemberSummary = {
  member_id: string;
  weight: number;
  forecast_precip_total_mm: number;
  peak_runoff_mm_h: number;
  peak_discharge_m3s: number | null;
  peak_soil_sat_pct: number;
  min_slope_fos: number | null;
  overall_risk_level: string;
  overall_risk_score: number;
};

export type HydroEnsembleSpread = {
  propagation_mode: string;
  member_count: number;
  discharge_p10_m3s: Array<number | null>;
  discharge_p50_m3s: Array<number | null>;
  discharge_p90_m3s: Array<number | null>;
  runoff_p10_mm_h: Array<number | null>;
  runoff_p50_mm_h: Array<number | null>;
  runoff_p90_mm_h: Array<number | null>;
  peak_discharge_quantiles_m3s: [number, number, number] | null;
  min_fos_quantiles: [number, number, number] | null;
  prob_warning_or_higher_pct: number;
  prob_danger_pct: number;
  members: HydroEnsembleMemberSummary[];
};

export function formatDischargeM3s(val: number): string {
  if (!Number.isFinite(val)) return '—';
  const abs = Math.abs(val);
  if (abs < 1e-6) return '0';
  if (abs < 0.1) return val.toFixed(3);
  if (abs < 10) return val.toFixed(2);
  if (abs < 100) return val.toFixed(1);
  return Math.round(val).toString();
}

export function formatEnsembleMemberLabel(memberId: string, en: boolean): string {
  switch (memberId) {
    case 'ifs_ens_p10':
      return en ? 'IFS-ENS P10 (Dry/Low)' : 'IFS-ENS P10 下分位';
    case 'ifs_ens_p25':
      return en ? 'IFS-ENS P25 (Low-Mid)' : 'IFS-ENS P25 偏枯分位';
    case 'ifs_ens_p50':
      return en ? 'IFS-ENS P50 (Median)' : 'IFS-ENS P50 中位';
    case 'ifs_ens_p75':
      return en ? 'IFS-ENS P75 (Mid-High)' : 'IFS-ENS P75 偏丰分位';
    case 'ifs_ens_p90':
      return en ? 'IFS-ENS P90 (Wet/High)' : 'IFS-ENS P90 上分位';
    case 'ecmwf_ifs_official':
      return 'ECMWF IFS HRES';
    case 'ecmwf_aifs025':
      return 'ECMWF AIFS 0.25°';
    case 'noaa_gfs':
      return 'NOAA GFS';
    case 'control':
    case 'member00':
      return en ? 'Control Member' : '控制成员 (c00)';
    default: {
      const m = /^member(\d+)$/i.exec(memberId);
      if (m) return en ? `Member #${m[1]}` : `扰动成员 #${m[1]}`;
      return memberId;
    }
  }
}

export function formatHydroPropagationBadge(
  mode: string,
  en: boolean,
): { label: string; tone: 'tone-ok' | 'tone-accent' } {
  if (mode === 'colm_full_nonlinear') {
    return {
      label: en ? 'Full CoLM + RiverLake Nonlinear' : '全成员 CoLM + 河湖流非线性传播',
      tone: 'tone-ok',
    };
  }
  return {
    label: en ? 'Member Hydro + RiverLake Routing' : '多成员水文产流 + 河湖流非线性演进',
    tone: 'tone-accent',
  };
}

export type ForecastReport = {
  site_name: string;
  source_id: string;
  source_label: string;
  latitude: number;
  longitude: number;
  past_days: number;
  forecast_days: number;
  generated_at_iso: string;
  forcing_nc_path: string;
  summary: ForecastSummary;
  hazards: HazardAssessment[];
  risk_windows: RiskWindow[];
  series: ForecastSeries;
  regional?: RegionalSummary | null;
  disaster_chain?: DisasterChainSummary | null;
  hydro_ensemble?: HydroEnsembleSpread | null;
};

export type ForecastModelOption = {
  key: string;
  id: string;
  revision: number;
  name: string;
  badgeZh: string;
  badgeEn: string;
  kind: 'official' | 'calibrated';
  enabled: boolean;
  summaryZh: string;
  summaryEn: string;
  capabilitiesZh: string[];
  capabilitiesEn: string[];
  paramOverrideCount: number;
  fingerprint: string;
  sites: string[];
  raw?: FrozenRevision;
};

export type ForecastSourceOption = {
  id: string;
  nameZh: string;
  nameEn: string;
  provider: string;
  resolution: string;
  horizonNoteZh: string;
  horizonNoteEn: string;
  variables: string;
  requiresKey: boolean;
  keyBadgeZh: string;
  keyBadgeEn: string;
  enabled: boolean;
  statusZh: string;
  statusEn: string;
};

export type SitePreset = {
  id: string;
  name: string;
  labelZh: string;
  labelEn: string;
  regionZh: string;
  regionEn: string;
  latitude: number;
  longitude: number;
  defaultBbox: [number, number, number, number];
  defaultPolygon: [number, number][];
  defaultLandtype: number;
  defaultSpatialMode?: SpatialMode;
  defaultSourceId?: string;
  defaultGridStepDeg?: string;
  defaultForecastDays?: ForecastHorizonDays;
  defaultModelKey?: string;
  focusZh: string;
  focusEn: string;
};

export type IgbpOption = {
  code: number;
  labelZh: string;
  labelEn: string;
};

export const IGBP_LANDTYPE_OPTIONS: IgbpOption[] = [
  { code: 1, labelZh: '1 · 常绿针叶林', labelEn: '1 · Evergreen Needleleaf Forest' },
  { code: 2, labelZh: '2 · 常绿阔叶林', labelEn: '2 · Evergreen Broadleaf Forest' },
  { code: 4, labelZh: '4 · 落叶阔叶林', labelEn: '4 · Deciduous Broadleaf Forest' },
  { code: 5, labelZh: '5 · 针阔混交林', labelEn: '5 · Mixed Forest' },
  { code: 7, labelZh: '7 · 开阔灌丛', labelEn: '7 · Open Shrublands' },
  { code: 10, labelZh: '10 · 草地 / 草原', labelEn: '10 · Grasslands' },
  { code: 11, labelZh: '11 · 永久湿地', labelEn: '11 · Permanent Wetlands' },
  { code: 12, labelZh: '12 · 农田耕地', labelEn: '12 · Croplands' },
  { code: 14, labelZh: '14 · 农田/自然植被镶嵌', labelEn: '14 · Cropland / Natural Mosaic' },
  { code: 15, labelZh: '15 · 永久冰雪', labelEn: '15 · Permanent Snow & Ice' },
  { code: 16, labelZh: '16 · 裸地 / 稀疏植被', labelEn: '16 · Barren / Sparsely Vegetated' },
];

export function igbpLandtypeLabel(code: number | null | undefined, en: boolean): string {
  const found = IGBP_LANDTYPE_OPTIONS.find((item) => item.code === code);
  if (found) return en ? found.labelEn : found.labelZh;
  const fallback = code ?? 10;
  return en ? `IGBP Class ${fallback}` : `IGBP 第 ${fallback} 类`;
}

export type ForecastConfigState = {
  modelKey: string;
  sourceId: string;
  spatialMode: SpatialMode;
  siteName: string;
  latitude: string;
  longitude: string;
  bboxSouth: string;
  bboxWest: string;
  bboxNorth: string;
  bboxEast: string;
  gridStepDeg: string;
  watershedPolygon: [number, number][];
  landtype?: number;
  rawdataPath?: string;
  forecastDays: ForecastHorizonDays;
  pastDays: PastTransitionDays;
  initMode: InitMode;
  restartPath: string;
  hazardsFocus: HazardId[];
  outputDir: string;
  runColm?: boolean;
};

export type SavedForecastRun = {
  runId: string;
  createdAtIso: string;
  modelName: string;
  initMode: InitMode;
  hazardsFocus: HazardId[];
  report: ForecastReport;
};

export const FORECAST_SOURCES: ForecastSourceOption[] = [
  {
    id: 'ecmwf_ifs025',
    nameZh: 'ECMWF IFS 0.25° · Open-Meteo 直连源',
    nameEn: 'ECMWF IFS 0.25° (Open-Meteo API)',
    provider: 'Open-Meteo REST · ECMWF',
    resolution: '0.25° · 1h',
    horizonNoteZh:
      '非商业科研接口免 API Key 直接拉取 IFS 0.25° 预报 + 1–5 天实况过渡，无需 ~/.cdsapirc 即可快速起报',
    horizonNoteEn:
      'Key-free research REST access via Open-Meteo for IFS 0.25° + 1–5d transition bridge (rate-limited)',
    variables: 'Tair · Qair (Magnus) · Psurf · Precip · Wind · SW · LW (Brutsaert)',
    requiresKey: false,
    keyBadgeZh: '免 API Key',
    keyBadgeEn: 'No API Key',
    enabled: true,
    statusZh: '已接入 · 可起报',
    statusEn: 'Ready · Operational',
  },
  {
    id: 'ecmwf_ifs_official',
    nameZh: 'ECMWF IFS 0.25° · 官方 Open Data (纯 Rust GRIB2)',
    nameEn: 'ECMWF IFS 0.25° (Official Open Data GRIB2)',
    provider: 'ECMWF Open Data · S3 / CDN',
    resolution: '0.25° · 3h/6h → 1h',
    horizonNoteZh:
      '免 Key 直连 ECMWF 官方 Open Data GRIB2 (.index + Range 流式切片)，纯 Rust 解码并保留实测 strd 长波与土壤初值',
    horizonNoteEn:
      'Key-free pure-Rust ECMWF Open Data GRIB2 range stream with native strd LWdown & initial soil profile',
    variables: 'Native GRIB2 (2t · 2d · sp · tp · u10/v10 · ssrd · strd · sot/vsw)',
    requiresKey: false,
    keyBadgeZh: '免 Key · 纯 Rust',
    keyBadgeEn: 'No Key · Pure Rust',
    enabled: true,
    statusZh: '已接入 · 可起报',
    statusEn: 'Ready · Operational',
  },
  {
    id: 'ecmwf_ifs_ens',
    nameZh: 'ECMWF IFS-ENS 51-成员集合预报',
    nameEn: 'ECMWF IFS-ENS 51-Member Ensemble',
    provider: 'ECMWF IFS-ENS Open Data (ensemble-api)',
    resolution: '0.25° · 51 members',
    horizonNoteZh:
      '51 成员实时计算逐时 P10/P50/P90 离散带、24h≥25/50mm 致灾概率及均场 CoLM 强迫（免 Key）',
    horizonNoteEn:
      'Live 51-member P10/P50/P90 uncertainty bands, 24h>=25/50mm exceedance % & ensemble-mean CoLM forcing',
    variables:
      '51 ensemble members (control + member01..50 -> P10 / P50 / P90 spread & exceedances)',
    requiresKey: false,
    keyBadgeZh: '免 Key · 51 成员',
    keyBadgeEn: 'No Key · 51 Mbr',
    enabled: true,
    statusZh: '已接入',
    statusEn: 'Live',
  },
  {
    id: 'noaa_gfs',
    nameZh: 'NOAA GFS 0.25° · 官方 Open Data (纯 Rust GRIB2)',
    nameEn: 'NOAA GFS 0.25° (Official Open Data GRIB2)',
    provider: 'NOAA S3 / NOMADS',
    resolution: '0.25° · 3h → 1h',
    horizonNoteZh:
      '免 Key 直连 NOAA AWS S3 / NOMADS 官方 0.25° 全球预报（最长 16 天），纯 Rust .idx Range 解码并提供实测 DLWRF 与土壤初值',
    horizonNoteEn:
      'Key-free pure-Rust NOAA GFS 0.25° stream (up to 16d) with native DLWRF LWdown & initial soil profile',
    variables: 'Native GRIB2 (TMP · DPT · PRES · PRATE · U/V10 · DSWRF · DLWRF · TSOIL/SOILW)',
    requiresKey: false,
    keyBadgeZh: '免 Key · 纯 Rust',
    keyBadgeEn: 'No Key · Pure Rust',
    enabled: true,
    statusZh: '已接入 · 可起报',
    statusEn: 'Ready · Operational',
  },
  {
    id: 'ecmwf_aifs025',
    nameZh: 'ECMWF AIFS 0.25° (官方 Open Data)',
    nameEn: 'ECMWF AIFS 0.25° (Official Open Data)',
    provider: 'ECMWF Official Open Data (GRIB2 Byte-Range · Pure Rust)',
    resolution: '0.25° · 6h→1h',
    horizonNoteZh: '纯 Rust 直连 ECMWF AIFS-Single 神经气象大模型，含长波辐射与表层/次表层土壤初值',
    horizonNoteEn: 'Pure-Rust ECMWF AIFS-Single neural NWP with real LWdown & soil profile',
    variables: 'T2m · Td · Sp · TP · UV10 · SSRD · STRD · Soil L1-L2',
    requiresKey: false,
    keyBadgeZh: '免 Key · 纯 Rust',
    keyBadgeEn: 'No Key · Pure Rust',
    enabled: true,
    statusZh: '已接入',
    statusEn: 'Active',
  },
  {
    id: 'cma_cldas',
    nameZh: 'CMA-GFS / CLDAS 高分辨率融合实况与预报',
    nameEn: 'CMA-GFS / CLDAS High-Res Fusion',
    provider: '中国气象局 CMA',
    resolution: '0.05°–0.125° · 1h',
    horizonNoteZh: '区域精细化土壤墒情起步衔接与局地对流强降水强迫',
    horizonNoteEn: 'High-resolution regional transition & convective precip forcing',
    variables: 'CLDAS-2m Temp · Precip · Rad · Wind + CMA-GFS Forecast',
    requiresKey: true,
    keyBadgeZh: '需气象局接口 Key',
    keyBadgeEn: 'CMA Auth Req.',
    enabled: false,
    statusZh: '待接入 · 需授权',
    statusEn: 'Pending · Auth Req.',
  },
  {
    id: 'multi_model',
    nameZh: '多模式集合加权强迫 (IFS + AIFS + GFS)',
    nameEn: 'Multi-Model Weighted Ensemble (IFS + AIFS + GFS)',
    provider: 'Pure-Rust Multi-Source Assimilator (0.45 IFS · 0.30 AIFS · 0.25 GFS)',
    resolution: '0.25° Hybrid · 1h',
    horizonNoteZh:
      '纯 Rust 并行融合 ECMWF IFS + AIFS + NOAA GFS 官方 GRIB2，自动输出模式间 P10/P50/P90 离散带与 24h≥25/50mm 概率',
    horizonNoteEn:
      'Blends official IFS + AIFS + GFS GRIB2 in pure Rust with inter-model P10/P50/P90 spread and 24h exceedance stats',
    variables: 'Weighted 3-Model Blend · P10–P90 Spread · Real LWdown · Soil',
    requiresKey: false,
    keyBadgeZh: '免 Key · 三源融合',
    keyBadgeEn: 'No Key · 3-Model Blend',
    enabled: true,
    statusZh: '已接入 · 可起报',
    statusEn: 'Ready · Operational',
  },
];

export const SITE_PRESETS: SitePreset[] = [
  {
    id: 'cn-cng',
    name: 'CN-Cng',
    labelZh: 'CN-Cng 塞罕坝/冀北试验站',
    labelEn: 'CN-Cng Saihanba / N. Hebei',
    regionZh: '华北森林-草原过渡带',
    regionEn: 'North China Ecotone',
    latitude: 41.79,
    longitude: 115.75,
    defaultBbox: [41.3, 115.2, 42.3, 116.3],
    defaultPolygon: [
      [41.42, 115.32],
      [41.36, 115.88],
      [41.75, 116.22],
      [42.22, 116.05],
      [42.18, 115.48],
      [41.8, 115.28],
    ],
    defaultLandtype: 10,
    focusZh: '冻融 / 融雪 / 干旱过渡诊断',
    focusEn: 'Freeze-thaw, snowmelt & dry-spell diagnostics',
  },
  {
    id: 'cn-zq',
    name: 'CN-Zq',
    labelZh: 'CN-Zq 舟曲/白龙江山地参考站',
    labelEn: 'CN-Zq Zhouqu Mountain Slope',
    regionZh: '甘南高陡山谷滑坡高风险区',
    regionEn: 'Bailong River Mountain Gorge',
    latitude: 33.78,
    longitude: 104.37,
    defaultBbox: [33.3, 103.8, 34.3, 104.9],
    defaultPolygon: [
      [33.95, 103.85],
      [34.22, 104.18],
      [33.98, 104.78],
      [33.48, 104.82],
      [33.38, 104.32],
      [33.65, 103.9],
    ],
    defaultLandtype: 5,
    focusZh: '强降雨入渗与斜坡高饱和滑坡前兆',
    focusEn: 'Slope wetting & API landslide precursor',
  },
  {
    id: 'cn-pyl',
    name: 'CN-Pyl',
    labelZh: 'CN-Pyl 鄱阳湖流域参考站',
    labelEn: 'CN-Pyl Poyang Basin Station',
    regionZh: '长江中下游亚热带湿润流域',
    regionEn: 'Lower Yangtze Humid Basin',
    latitude: 29.15,
    longitude: 116.2,
    defaultBbox: [28.5, 115.6, 29.8, 116.8],
    defaultPolygon: [
      [28.62, 115.72],
      [28.58, 116.45],
      [29.1, 116.72],
      [29.68, 116.5],
      [29.65, 115.88],
      [29.15, 115.65],
    ],
    defaultLandtype: 12,
    focusZh: '连续暴雨、蓄满产流与洪涝风险',
    focusEn: 'Sustained rainfall, runoff excess & flood risk',
  },
  {
    id: 'cn-naq',
    name: 'CN-Naq',
    labelZh: 'CN-Naq 那曲高寒冻融站',
    labelEn: 'CN-Naq Nagqu Alpine Station',
    regionZh: '青藏高原高寒草甸带',
    regionEn: 'Tibetan Plateau Alpine',
    latitude: 31.37,
    longitude: 91.9,
    defaultBbox: [30.9, 91.3, 31.9, 92.5],
    defaultPolygon: [
      [31.02, 91.42],
      [30.98, 92.15],
      [31.4, 92.42],
      [31.82, 92.12],
      [31.78, 91.5],
      [31.35, 91.36],
    ],
    defaultLandtype: 10,
    focusZh: '高频 0℃ 穿越与浅层冻融滞水',
    focusEn: 'Frequent 0°C freeze-thaw & alpine snowmelt',
  },
  {
    id: 'gd-025',
    name: 'Guangdong-0.25°',
    labelZh: '广东省全域 0.25° 珠江多口门洪涝滑坡链示范域',
    labelEn: 'Guangdong 0.25° Pearl River Multi-Hazard Benchmark',
    regionZh: '华南热带/亚热带海陆边界与粤北南岭山地-珠三角低洼平原 (~369 陆面格点)',
    regionEn: 'Greater Guangdong Ocean-Masked Land Domain (~369 0.25° cells)',
    latitude: 23.13,
    longitude: 113.26,
    defaultBbox: [20.1, 109.1, 26.0, 117.35],
    defaultPolygon: [
      [20.23, 109.92],
      [20.42, 109.78],
      [20.78, 109.72],
      [21.18, 109.72],
      [21.48, 109.48],
      [21.82, 109.18],
      [22.25, 109.1],
      [22.7, 109.32],
      [23.15, 109.58],
      [23.58, 109.92],
      [23.95, 110.38],
      [24.38, 110.82],
      [24.8, 111.18],
      [25.18, 111.55],
      [25.52, 111.95],
      [25.82, 112.42],
      [25.92, 112.95],
      [25.95, 113.5],
      [25.88, 114.05],
      [25.72, 114.58],
      [25.55, 115.05],
      [25.35, 115.48],
      [25.18, 115.92],
      [24.98, 116.38],
      [24.75, 116.8],
      [24.42, 117.12],
      [24.02, 117.28],
      [23.62, 117.15],
      [23.45, 117.02],
      [23.25, 116.82],
      [23.05, 116.6],
      [22.92, 116.28],
      [22.88, 115.92],
      [22.78, 115.62],
      [22.74, 115.32],
      [22.82, 114.95],
      [22.65, 114.68],
      [22.58, 114.42],
      [22.54, 114.12],
      [22.52, 113.88],
      [22.72, 113.65],
      [22.45, 113.52],
      [22.18, 113.48],
      [22.05, 113.18],
      [21.92, 112.92],
      [21.82, 112.52],
      [21.75, 112.18],
      [21.62, 111.82],
      [21.52, 111.42],
      [21.45, 111.08],
      [21.35, 110.75],
      [21.25, 110.42],
      [21.02, 110.38],
      [20.78, 110.42],
      [20.52, 110.35],
      [20.28, 110.18],
      [20.22, 110.05],
      [20.21, 109.98],
    ],
    defaultLandtype: 2,
    defaultSpatialMode: 'watershed',
    defaultSourceId: 'ecmwf_ifs_official',
    defaultGridStepDeg: '0.25',
    defaultForecastDays: 3,
    defaultModelKey: 'official-baseline',
    focusZh: '强台风暴雨·珠江/韩江/鉴江多口门洪泛·南岭湿润锋滑坡链全流程诊断',
    focusEn:
      'Guangdong 0.25° typhoon flood inundation, multi-estuary routing & Nanling slope FoS chain',
  },
];

export const DEFAULT_FORECAST_CONFIG: ForecastConfigState = {
  modelKey: 'official-baseline',
  sourceId: 'ecmwf_ifs025',
  spatialMode: 'point',
  siteName: 'CN-Cng',
  latitude: '41.79',
  longitude: '115.75',
  bboxSouth: '41.30',
  bboxWest: '115.20',
  bboxNorth: '42.30',
  bboxEast: '116.30',
  gridStepDeg: '0.25',
  watershedPolygon: [
    [41.42, 115.32],
    [41.36, 115.88],
    [41.75, 116.22],
    [42.22, 116.05],
    [42.18, 115.48],
    [41.8, 115.28],
  ],
  rawdataPath: '',
  forecastDays: 14,
  pastDays: 5,
  initMode: 'warm_spinup',
  restartPath: '',
  hazardsFocus: ['flood', 'landslide', 'snowmelt', 'drought'],
  outputDir: 'forcing',
  runColm: true,
};

const STORAGE_KEY = 'colm-disaster:forecast-history:v1';
const MAX_STORED_RUNS = 8;

export function buildForecastModelCatalog(
  versions: FrozenRevision[],
  activeVersion: FrozenRevision | null,
): ForecastModelOption[] {
  const options: ForecastModelOption[] = [];

  for (const rev of versions) {
    const isOfficial = rev.code.kind === 'official' && rev.overlay.parameters.length === 0;
    const isActive =
      activeVersion?.version.id === rev.version.id &&
      activeVersion?.version.revision === rev.version.revision;
    options.push({
      key: `${rev.version.id}@r${rev.version.revision}`,
      id: rev.version.id,
      revision: rev.version.revision,
      name: rev.name || `${rev.version.id} r${rev.version.revision}`,
      badgeZh: isOfficial ? '官方基准内核' : isActive ? '当前运行修订 · 已率定' : '已冻结率定修订',
      badgeEn: isOfficial ? 'Official Core' : isActive ? 'Active Calibrated' : 'Frozen Revision',
      kind: isOfficial ? 'official' : 'calibrated',
      enabled: true,
      summaryZh:
        rev.note ||
        (isOfficial
          ? '完整冻结官方 CoLM-rs 陆面水热与原生 GridRiverLakeFlow 河湖流物理内核，内置多出口漫滩与边坡湿润锋 FoS 诊断。'
          : `携带 ${rev.overlay.parameters.length} 项物理参数率定，联动 CoLM-rs 陆面水热与原生 GridRiverLakeFlow 河湖流直接用于业务起报。`),
      summaryEn:
        rev.note ||
        (isOfficial
          ? 'Frozen official CoLM-rs land-surface & native GridRiverLakeFlow physics baseline with multi-outlet floodplain & slope FoS diagnostics.'
          : `Includes ${rev.overlay.parameters.length} calibrated parameter override(s) over CoLM-rs & native GridRiverLakeFlow.`),
      capabilitiesZh: isOfficial
        ? ['水热能量闭合', '原生 GridRiverLakeFlow 河湖流', '积雪冻融与边坡 FoS']
        : ['已冻结参数率定', '原生 GridRiverLakeFlow 河湖流', '洪涝/滑坡敏感度优化'],
      capabilitiesEn: isOfficial
        ? ['Hydro-Thermal Closure', 'Native GridRiverLakeFlow', 'Snow & Slope FoS']
        : ['Calibrated Overlay', 'Native GridRiverLakeFlow', 'Hazard-Tuned Physics'],
      paramOverrideCount: rev.overlay.parameters.length,
      fingerprint: rev.fingerprint.slice(0, 12),
      sites: rev.applicability.sites,
      raw: rev,
    });
  }

  if (options.length === 0) {
    options.push({
      key: 'official-baseline',
      id: 'official-baseline',
      revision: 0,
      name: 'CoLM-rs 官方基线版',
      badgeZh: '内置业务基线 · 含河湖流',
      badgeEn: 'Official Baseline · GridRiverLakeFlow',
      kind: 'official',
      enabled: true,
      summaryZh:
        '内置 mksrfdata-rs → mkinidata-rs → colm-rs 全链条物理基线：统一求解土壤层水热平衡、积雪冻融、地表/地下产流与原生 GridRiverLakeFlow（1D 浅水 HLL 河湖流与 10 层漫滩演进），同步诊断分布式边坡安全系数（FoS）。',
      summaryEn:
        'Built-in mksrfdata-rs → mkinidata-rs → colm-rs baseline: unified soil hydro-thermal balance, snow freeze-thaw, runoff, and native GridRiverLakeFlow (1D shallow-water HLL channel & 10-layer floodplain routing) with distributed slope FoS diagnostics.',
      capabilitiesZh: [
        'CoLM-rs 陆面水热与产流',
        '原生 GridRiverLakeFlow 河湖流',
        '多出口漫滩与边坡 FoS',
      ],
      capabilitiesEn: [
        'CoLM-rs Land Surface',
        'Native GridRiverLakeFlow',
        'Floodplain & Slope FoS',
      ],
      paramOverrideCount: 0,
      fingerprint: 'builtin-v1',
      sites: [],
    });
  }

  return options;
}

export function validateForecastTarget(
  siteName: string,
  latitudeRaw: string,
  longitudeRaw: string,
  en: boolean,
): { ok: true; siteName: string; lat: number; lon: number } | { ok: false; error: string } {
  const cleaned = siteName.trim();
  if (!cleaned) {
    return {
      ok: false,
      error: en ? 'Enter a site or monitoring station name.' : '请填写预报站点或区域名称。',
    };
  }
  if (!/^[A-Za-z0-9_.-]+$/.test(cleaned)) {
    return {
      ok: false,
      error: en
        ? 'Site identifier must contain only letters, digits, hyphens, underscores, or dots (used for NetCDF filenames).'
        : '站点标识仅允许字母、数字、短横线、下划线或点号（将用于生成 NetCDF 文件名）。',
    };
  }
  const lat = Number(latitudeRaw);
  const lon = Number(longitudeRaw);
  if (!Number.isFinite(lat) || lat < -90 || lat > 90) {
    return {
      ok: false,
      error: en ? 'Latitude must be between -90° and 90°.' : '纬度必须在 -90° 到 90° 之间。',
    };
  }
  if (!Number.isFinite(lon) || lon < -180 || lon > 180) {
    return {
      ok: false,
      error: en ? 'Longitude must be between -180° and 180°.' : '经度必须在 -180° 到 180° 之间。',
    };
  }
  return { ok: true, siteName: cleaned, lat, lon };
}

const SOURCE_FILE_SLUGS: Record<string, { slug: string; spatial: string }> = {
  ecmwf_ifs025: { slug: 'openmeteo-ifs', spatial: '0.25deg' },
  ecmwf_ifs_official: { slug: 'ecmwf-ifs', spatial: '0.25deg' },
  ecmwf_ifs_ens: { slug: 'ecmwf-ifs-ens', spatial: '0.25deg' },
  noaa_gfs: { slug: 'noaa-gfs', spatial: '0.25deg' },
  ecmwf_aifs: { slug: 'ecmwf-aifs', spatial: '0.25deg' },
  ecmwf_aifs025: { slug: 'ecmwf-aifs', spatial: '0.25deg' },
  cma_gfs: { slug: 'cma-gfs', spatial: '0.125deg' },
  cma_cldas: { slug: 'cma-cldas', spatial: '0.05deg' },
  multi_model: { slug: 'multi-model', spatial: 'hybrid' },
};

export function sourceFileSlug(sourceId: string): string {
  if (SOURCE_FILE_SLUGS[sourceId]) {
    return SOURCE_FILE_SLUGS[sourceId].slug;
  }
  return (
    sourceId
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9-]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'unknown-src'
  );
}

export function sourceSpatialSlug(sourceId: string): string {
  return SOURCE_FILE_SLUGS[sourceId]?.spatial ?? '0.25deg';
}

function formatCoordToken(raw: string | number, posHemi: 'N' | 'E', negHemi: 'S' | 'W'): string {
  const num = typeof raw === 'number' ? raw : Number.parseFloat(String(raw).trim());
  if (!Number.isFinite(num)) {
    return `0.00${posHemi}`;
  }
  return `${Math.abs(num).toFixed(2)}${num < 0 ? negHemi : posHemi}`;
}

function formatUtcHourCompact(date: Date): string {
  const y = date.getUTCFullYear();
  const m = String(date.getUTCMonth() + 1).padStart(2, '0');
  const d = String(date.getUTCDate()).padStart(2, '0');
  const h = String(date.getUTCHours()).padStart(2, '0');
  return `${y}${m}${d}T${h}Z`;
}

export function siteWorkspaceSlug(
  siteName: string,
  latitude: string | number,
  longitude: string | number,
): string {
  const ascii = siteName
    .replace(/[^A-Za-z0-9_-]/g, '_')
    .replace(/^_+|_+$/g, '')
    .slice(0, 48);
  if (ascii.length > 0) {
    return ascii;
  }
  const lat = Number.parseFloat(String(latitude));
  const lon = Number.parseFloat(String(longitude));
  const latAbs = Number.isFinite(lat) ? Math.abs(lat).toFixed(2) : '0.00';
  const lonAbs = Number.isFinite(lon) ? Math.abs(lon).toFixed(2) : '0.00';
  return `site_${latAbs}_${lonAbs}`.replace(/\./g, '_');
}

export function expectedForcingFilename(
  config: Pick<
    ForecastConfigState,
    'siteName' | 'latitude' | 'longitude' | 'sourceId' | 'pastDays' | 'forecastDays'
  > &
    Partial<
      Pick<
        ForecastConfigState,
        'spatialMode' | 'bboxSouth' | 'bboxWest' | 'bboxNorth' | 'bboxEast' | 'gridStepDeg'
      >
    >,
  referenceDate = new Date(),
): string {
  const site =
    config.siteName
      .trim()
      .replace(/[^A-Za-z0-9._-]+/g, '_')
      .replace(/^_+|_+$/g, '') || 'Site';
  const srcTok = sourceFileSlug(config.sourceId);
  const initStamp = formatUtcHourCompact(referenceDate);

  if (config.spatialMode === 'bbox' || config.spatialMode === 'watershed') {
    const sTok = formatCoordToken(config.bboxSouth ?? config.latitude, 'N', 'S');
    const nTok = formatCoordToken(config.bboxNorth ?? config.latitude, 'N', 'S');
    const wTok = formatCoordToken(config.bboxWest ?? config.longitude, 'E', 'W');
    const eTok = formatCoordToken(config.bboxEast ?? config.longitude, 'E', 'W');
    const step = Number.parseFloat(config.gridStepDeg || '0.25');
    const stepStr = Number.isFinite(step) ? step.toFixed(2) : '0.25';
    const modeTok = `${config.spatialMode}-${stepStr}deg`;
    return `${site}_${sTok}-${nTok}_${wTok}-${eTok}_${srcTok}_${modeTok}_1h_init${initStamp}_p${config.pastDays}d_f${config.forecastDays}d_forcing.nc`;
  }

  const latTok = formatCoordToken(config.latitude, 'N', 'S');
  const lonTok = formatCoordToken(config.longitude, 'E', 'W');
  const resTok = sourceSpatialSlug(config.sourceId);
  return `${site}_${latTok}_${lonTok}_${srcTok}_${resTok}_1h_init${initStamp}_p${config.pastDays}d_f${config.forecastDays}d_forcing.nc`;
}

function pointOnSegment(
  py: number,
  px: number,
  ay: number,
  ax: number,
  by: number,
  bx: number,
): boolean {
  const EPS = 1e-9;
  const cross = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
  const len = Math.hypot(bx - ax, by - ay);
  if (Math.abs(cross) > EPS * Math.max(len, 1.0)) {
    return false;
  }
  return (
    py >= Math.min(ay, by) - EPS &&
    py <= Math.max(ay, by) + EPS &&
    px >= Math.min(ax, bx) - EPS &&
    px <= Math.max(ax, bx) + EPS
  );
}

/** Ray-casting point-in-polygon check (inclusive of boundary edges/vertices) in `[lat, lon]` order. */
export function pointInPolygonLatLon(lat: number, lon: number, poly: [number, number][]): boolean {
  if (poly.length < 3) return false;
  let inside = false;
  let j = poly.length - 1;
  for (let i = 0; i < poly.length; i++) {
    const [yi, xi] = poly[i];
    const [yj, xj] = poly[j];
    if (pointOnSegment(lat, lon, yi, xi, yj, xj)) {
      return true;
    }
    const crossesLat = yi > lat !== yj > lat;
    if (crossesLat) {
      const xIntersect = ((xj - xi) * (lat - yi)) / (yj - yi) + xi;
      if (lon < xIntersect) {
        inside = !inside;
      }
    }
    j = i;
  }
  return inside;
}

export const FORECAST_HARD_MAX_CELLS = 1024;

function buildGridAxis(minV: number, maxV: number, step: number): number[] {
  const span = Math.max(0, maxV - minV);
  const count = Math.min(64, Math.max(1, Math.floor(span / step) + 1));
  if (count === 1) return [Number((0.5 * (minV + maxV)).toFixed(4))];
  const actual = span / (count - 1);
  return Array.from({ length: count }, (_, i) => Number((minV + i * actual).toFixed(4)));
}

/** Compute gridded regional axes and active watershed mask matching `RegionalGridSpec::build`. */
export function computeRegionalGridAxes(
  bbox: [number, number, number, number],
  requestedStepDeg: number,
  spatialMode: SpatialMode,
  polygon?: [number, number][],
): {
  ny: number;
  nx: number;
  stepDeg: number;
  lats: number[];
  lons: number[];
  activeMask: boolean[];
  activeCells: number;
  totalCells: number;
} | null {
  if (spatialMode === 'point') return null;
  const [s, w, n, e] = bbox;
  if (![s, w, n, e].every(Number.isFinite) || s >= n || w >= e) return null;
  let step =
    Number.isFinite(requestedStepDeg) && requestedStepDeg >= 0.05 ? requestedStepDeg : 0.25;
  while (
    (Math.floor((n - s) / step) + 1) * (Math.floor((e - w) / step) + 1) >
    FORECAST_HARD_MAX_CELLS
  ) {
    step *= 1.5;
  }
  let lats = buildGridAxis(s, n, step);
  let lons = buildGridAxis(w, e, step);
  while (lats.length * lons.length > FORECAST_HARD_MAX_CELLS) {
    step *= 1.5;
    lats = buildGridAxis(s, n, step);
    lons = buildGridAxis(w, e, step);
  }
  const ny = lats.length;
  const nx = lons.length;
  const totalCells = ny * nx;
  const activeMask = new Array<boolean>(totalCells).fill(true);

  if (spatialMode === 'watershed' && polygon && polygon.length >= 3) {
    let anyInside = false;
    for (let iy = 0; iy < ny; iy++) {
      for (let ix = 0; ix < nx; ix++) {
        const inside = pointInPolygonLatLon(lats[iy], lons[ix], polygon);
        activeMask[iy * nx + ix] = inside;
        if (inside) anyInside = true;
      }
    }
    if (!anyInside && totalCells > 0) {
      const cLat = polygon.reduce((acc, p) => acc + p[0], 0) / polygon.length;
      const cLon = polygon.reduce((acc, p) => acc + p[1], 0) / polygon.length;
      let bestIdx = 0;
      let bestD2 = Infinity;
      for (let iy = 0; iy < ny; iy++) {
        for (let ix = 0; ix < nx; ix++) {
          const d2 = (lats[iy] - cLat) ** 2 + (lons[ix] - cLon) ** 2;
          if (d2 < bestD2) {
            bestD2 = d2;
            bestIdx = iy * nx + ix;
          }
        }
      }
      activeMask[bestIdx] = true;
    }
  }

  const activeCells = activeMask.reduce((acc, v) => acc + (v ? 1 : 0), 0);
  return {
    ny,
    nx,
    stepDeg: Number(step.toFixed(2)),
    lats,
    lons,
    activeMask,
    activeCells,
    totalCells,
  };
}

export function estimateRegionalMesh(
  config: Pick<
    ForecastConfigState,
    'spatialMode' | 'bboxSouth' | 'bboxWest' | 'bboxNorth' | 'bboxEast' | 'gridStepDeg'
  > &
    Partial<Pick<ForecastConfigState, 'watershedPolygon'>>,
): {
  ny: number;
  nx: number;
  stepDeg: number;
  totalCells: number;
  activeCells: number;
  areaKm2: number;
  activeAreaKm2: number;
} | null {
  if (config.spatialMode === 'point') return null;
  const s = Number.parseFloat(config.bboxSouth);
  const w = Number.parseFloat(config.bboxWest);
  const n = Number.parseFloat(config.bboxNorth);
  const e = Number.parseFloat(config.bboxEast);
  const req = Number.parseFloat(config.gridStepDeg || '0.25');
  const grid = computeRegionalGridAxes(
    [s, w, n, e],
    req,
    config.spatialMode,
    config.watershedPolygon,
  );
  if (!grid) return null;
  const dlonRad = ((e - w) * Math.PI) / 180;
  const sinDiff = Math.abs(Math.sin((n * Math.PI) / 180) - Math.sin((s * Math.PI) / 180));
  const areaKm2 = Math.round(6371.0088 * 6371.0088 * dlonRad * sinDiff);
  const activeAreaKm2 = Math.round(areaKm2 * (grid.activeCells / Math.max(1, grid.totalCells)));
  return {
    ny: grid.ny,
    nx: grid.nx,
    stepDeg: grid.stepDeg,
    totalCells: grid.totalCells,
    activeCells: grid.activeCells,
    areaKm2,
    activeAreaKm2,
  };
}

export function validateRegionalBounds(
  config: Pick<
    ForecastConfigState,
    | 'spatialMode'
    | 'siteName'
    | 'latitude'
    | 'longitude'
    | 'bboxSouth'
    | 'bboxWest'
    | 'bboxNorth'
    | 'bboxEast'
  > &
    Partial<Pick<ForecastConfigState, 'watershedPolygon'>>,
  en: boolean,
): { ok: true } | { ok: false; error: string } {
  if (config.spatialMode === 'point') {
    const res = validateForecastTarget(config.siteName, config.latitude, config.longitude, en);
    return res.ok ? { ok: true } : res;
  }
  const baseCheck = validateForecastTarget(config.siteName, '0', '0', en);
  if (!baseCheck.ok) return baseCheck;
  const s = Number.parseFloat(config.bboxSouth);
  const w = Number.parseFloat(config.bboxWest);
  const n = Number.parseFloat(config.bboxNorth);
  const e = Number.parseFloat(config.bboxEast);
  if (![s, w, n, e].every(Number.isFinite)) {
    return {
      ok: false,
      error: en ? 'Enter finite S/W/N/E coordinates.' : '请填写有效的南/西/北/东边界经纬度。',
    };
  }
  if (s < -90 || n > 90 || s >= n) {
    return {
      ok: false,
      error: en
        ? 'South latitude must be less than North (-90..90).'
        : '南纬必须小于北纬，且位于 -90° ~ 90° 之间。',
    };
  }
  if (w < -180 || e > 180 || w >= e) {
    return {
      ok: false,
      error: en
        ? 'West longitude must be less than East (-180..180).'
        : '西经必须小于东经，且位于 -180° ~ 180° 之间。',
    };
  }
  if (n - s < 0.05 || e - w < 0.05) {
    return {
      ok: false,
      error: en
        ? 'Region span must be at least 0.05° in both lat & lon.'
        : '区域跨度在经纬度方向上至少需要 ≥ 0.05°。',
    };
  }
  if (
    config.spatialMode === 'watershed' &&
    config.watershedPolygon !== undefined &&
    config.watershedPolygon.length < 3
  ) {
    return {
      ok: false,
      error: en
        ? 'Watershed mode requires at least 3 polygon boundary vertices.'
        : '流域边界模式至少需要 3 个有效多边形拐点。',
    };
  }
  return { ok: true };
}

/** Recenter a bbox or watershed polygon cleanly around a picked map point. */
export function recenterRegionalPatch(
  config: Pick<
    ForecastConfigState,
    'spatialMode' | 'bboxSouth' | 'bboxWest' | 'bboxNorth' | 'bboxEast' | 'watershedPolygon'
  >,
  nextLat: string,
  nextLon: string,
): Partial<ForecastConfigState> {
  if (config.spatialMode === 'point') {
    return { latitude: nextLat, longitude: nextLon };
  }
  const cLat = Number.parseFloat(nextLat);
  const cLon = Number.parseFloat(nextLon);
  if (!Number.isFinite(cLat) || !Number.isFinite(cLon)) {
    return {};
  }
  const oldS = Number.parseFloat(config.bboxSouth);
  const oldW = Number.parseFloat(config.bboxWest);
  const oldN = Number.parseFloat(config.bboxNorth);
  const oldE = Number.parseFloat(config.bboxEast);
  const hasOld = [oldS, oldW, oldN, oldE].every(Number.isFinite) && oldS < oldN && oldW < oldE;
  const halfLat = hasOld ? Math.max(0.25, (oldN - oldS) * 0.5) : 0.5;
  const halfLon = hasOld ? Math.max(0.25, (oldE - oldW) * 0.5) : 0.5;
  const newS = Math.max(-89, cLat - halfLat);
  const newN = Math.min(89, cLat + halfLat);
  const newW = Math.max(-179, cLon - halfLon);
  const newE = Math.min(179, cLon + halfLon);
  const oldCenterLat = hasOld ? 0.5 * (oldS + oldN) : cLat;
  const oldCenterLon = hasOld ? 0.5 * (oldW + oldE) : cLon;
  const dLat = 0.5 * (newS + newN) - oldCenterLat;
  const dLon = 0.5 * (newW + newE) - oldCenterLon;

  const patch: Partial<ForecastConfigState> = {
    latitude: nextLat,
    longitude: nextLon,
    bboxSouth: newS.toFixed(2),
    bboxNorth: newN.toFixed(2),
    bboxWest: newW.toFixed(2),
    bboxEast: newE.toFixed(2),
  };
  if (config.spatialMode === 'watershed' && config.watershedPolygon.length >= 3) {
    patch.watershedPolygon = config.watershedPolygon.map(([la, lo]) => [
      Number(Math.max(-89, Math.min(89, la + dLat)).toFixed(2)),
      Number(Math.max(-179, Math.min(179, lo + dLon)).toFixed(2)),
    ]);
  }
  return patch;
}

/** Build a watershed polygon + tight bounding-box config patch from `[lat, lon]` vertices. */
export function polygonBboxPatch(polygon: [number, number][]): Partial<ForecastConfigState> {
  if (!polygon.length) return {};
  const lats = polygon.map((p) => p[0]);
  const lons = polygon.map((p) => p[1]);
  return {
    watershedPolygon: polygon,
    bboxSouth: Math.min(...lats).toFixed(2),
    bboxNorth: Math.max(...lats).toFixed(2),
    bboxWest: Math.min(...lons).toFixed(2),
    bboxEast: Math.max(...lons).toFixed(2),
  };
}

/** Append a map-picked vertex to the active watershed polygon and expand its bounding box. */
export function appendWatershedVertexPatch(
  polygon: readonly [number, number][],
  nextLat: string,
  nextLon: string,
): Partial<ForecastConfigState> | null {
  const pLat = Number(Number.parseFloat(nextLat).toFixed(2));
  const pLon = Number(Number.parseFloat(nextLon).toFixed(2));
  if (!Number.isFinite(pLat) || !Number.isFinite(pLon)) return null;
  const nextPoly: [number, number][] = [...polygon, [pLat, pLon]];
  return {
    latitude: nextLat,
    longitude: nextLon,
    ...polygonBboxPatch(nextPoly),
  };
}

/** Restore full point/regional/source configuration when opening a saved forecast snapshot. */
export function restoreConfigFromSavedRun(
  prev: ForecastConfigState,
  run: SavedForecastRun,
): ForecastConfigState {
  const r = run.report;
  const reg = r.regional;
  const validSource = FORECAST_SOURCES.some((src) => src.id === r.source_id && src.enabled)
    ? r.source_id
    : prev.sourceId;
  return {
    ...prev,
    modelKey: prev.modelKey === 'coupled-watershed-future' ? 'official-baseline' : prev.modelKey,
    siteName: r.site_name,
    latitude: String(r.latitude),
    longitude: String(r.longitude),
    sourceId: validSource,
    pastDays: (r.past_days as PastTransitionDays) || 5,
    forecastDays: (r.forecast_days as ForecastHorizonDays) || 14,
    initMode: run.initMode,
    hazardsFocus: run.hazardsFocus,
    spatialMode: reg ? reg.spatial_mode : 'point',
    bboxSouth: reg ? reg.bbox[0].toFixed(2) : prev.bboxSouth,
    bboxWest: reg ? reg.bbox[1].toFixed(2) : prev.bboxWest,
    bboxNorth: reg ? reg.bbox[2].toFixed(2) : prev.bboxNorth,
    bboxEast: reg ? reg.bbox[3].toFixed(2) : prev.bboxEast,
    gridStepDeg: reg ? reg.step_deg.toFixed(2) : prev.gridStepDeg,
    watershedPolygon:
      reg && reg.polygon && reg.polygon.length >= 3 ? reg.polygon : prev.watershedPolygon,
  };
}

export function expectedForcingPath(
  config: Pick<
    ForecastConfigState,
    'outputDir' | 'siteName' | 'latitude' | 'longitude' | 'sourceId' | 'pastDays' | 'forecastDays'
  > &
    Partial<
      Pick<
        ForecastConfigState,
        'spatialMode' | 'bboxSouth' | 'bboxWest' | 'bboxNorth' | 'bboxEast' | 'gridStepDeg'
      >
    >,
  referenceDate = new Date(),
): string {
  const dir = (config.outputDir.trim() || 'forcing').replace(/[/\\]+$/, '');
  return `${dir}/${expectedForcingFilename(config, referenceDate)}`;
}

export function resolvedForcingHostPath(
  config: Pick<
    ForecastConfigState,
    'outputDir' | 'siteName' | 'latitude' | 'longitude' | 'sourceId' | 'pastDays' | 'forecastDays'
  >,
  referenceDate = new Date(),
): string {
  const rel = expectedForcingPath(config, referenceDate);
  if (rel.startsWith('~/') || rel.startsWith('/')) {
    return rel;
  }
  const slug = siteWorkspaceSlug(config.siteName, config.latitude, config.longitude);
  return `~/CoLM-disaster-runs/${slug}/${rel}`;
}

export function resolvedForcingHostDir(
  config: Pick<ForecastConfigState, 'outputDir' | 'siteName' | 'latitude' | 'longitude'>,
): string {
  const dir = (config.outputDir.trim() || 'forcing').replace(/[/\\]+$/, '');
  if (dir.startsWith('~/') || dir.startsWith('/')) {
    return `${dir}/`;
  }
  const slug = siteWorkspaceSlug(config.siteName, config.latitude, config.longitude);
  return `~/CoLM-disaster-runs/${slug}/${dir}/`;
}

export function hazardTitle(id: HazardId, en: boolean): string {
  switch (id) {
    case 'flood':
      return en ? 'Flood & Flash Runoff' : '洪涝 / 强降水产流';
    case 'landslide':
      return en ? 'Landslide / Soil Wetness' : '滑坡 / 土壤饱和前兆';
    case 'snowmelt':
      return en ? 'Snowmelt & Freeze-Thaw' : '融雪 / 0℃ 冻融过程';
    case 'drought':
      return en ? 'Drought & Dry Spell' : '干旱 / 连续无雨过程';
  }
}

export function severityLabel(level: RiskLevel, en: boolean): string {
  switch (level) {
    case 'danger':
      return en ? 'Severe Alert' : '高危警报';
    case 'warning':
      return en ? 'Warning' : '橙色预警';
    case 'watch':
      return en ? 'Watch' : '蓝色关注';
    default:
      return en ? 'Normal' : '平稳正常';
  }
}

export function overallRiskLevel(hazards: HazardAssessment[], focus: HazardId[]): RiskLevel {
  const active = hazards.filter((h) => focus.length === 0 || focus.includes(h.id));
  const rank: Record<RiskLevel, number> = { normal: 0, watch: 1, warning: 2, danger: 3 };
  let best: RiskLevel = 'normal';
  for (const item of active) {
    if (rank[item.level] > rank[best]) best = item.level;
  }
  return best;
}

export function loadSavedForecastRuns(): SavedForecastRun[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as SavedForecastRun[]) : [];
  } catch {
    return [];
  }
}

function stripRegionalCellSeries(run: SavedForecastRun): SavedForecastRun {
  if (!run.report.regional?.cells.some((c) => c.cell_series != null)) {
    return run;
  }
  return {
    ...run,
    report: {
      ...run.report,
      regional: {
        ...run.report.regional,
        cells: run.report.regional.cells.map((c) => ({ ...c, cell_series: undefined })),
      },
    },
  };
}

export function saveForecastRun(run: SavedForecastRun): SavedForecastRun[] {
  const existing = loadSavedForecastRuns().filter((item) => item.runId !== run.runId);
  const next = [run, ...existing].slice(0, MAX_STORED_RUNS);
  // Keep per-cell hourly curves in localStorage only for the newest run (or strip if near quota).
  const compactForStorage = next.map((item, idx) =>
    idx === 0 ? item : stripRegionalCellSeries(item),
  );
  try {
    const serialized = JSON.stringify(compactForStorage);
    if (serialized.length <= 2_000_000) {
      window.localStorage.setItem(STORAGE_KEY, serialized);
    } else {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(next.map(stripRegionalCellSeries)));
    }
  } catch {
    // Ignore storage quota issues cleanly; active in-memory session remains intact.
    try {
      window.localStorage.setItem(
        STORAGE_KEY,
        JSON.stringify(next.slice(0, 2).map(stripRegionalCellSeries)),
      );
    } catch {
      /* noop */
    }
  }
  return next;
}

export function removeSavedForecastRun(runId: string): SavedForecastRun[] {
  const next = loadSavedForecastRuns().filter((item) => item.runId !== runId);
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    /* noop */
  }
  return next;
}

/**
 * Parse an exported ForecastReport JSON file (either raw `ForecastReport` from `colm-cli`
 * or a `SavedForecastRun` snapshot) into a normalized `SavedForecastRun` entry.
 */
export function parseImportedForecastReport(rawText: string, en = false): SavedForecastRun {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    throw new Error(en ? 'Selected file is not valid JSON.' : '所选文件不是有效的 JSON 格式。');
  }
  const candidate = Array.isArray(parsed) ? parsed[0] : parsed;
  if (!candidate || typeof candidate !== 'object') {
    throw new Error(
      en ? 'JSON does not contain a forecast report object.' : 'JSON 中未包含预报诊断报告对象。',
    );
  }
  const obj = candidate as Record<string, unknown>;
  const isEnvelope = Boolean(obj.report && typeof obj.report === 'object');
  const repRaw = (isEnvelope ? obj.report : obj) as Record<string, unknown>;
  if (
    typeof repRaw.site_name !== 'string' ||
    !repRaw.summary ||
    typeof repRaw.summary !== 'object' ||
    !repRaw.series ||
    typeof repRaw.series !== 'object' ||
    !Array.isArray((repRaw.series as { time_iso?: unknown }).time_iso)
  ) {
    throw new Error(
      en
        ? 'Missing required forecast report fields (site_name, summary, series.time_iso).'
        : '报告缺少关键字段（site_name、summary 或 series.time_iso）。',
    );
  }
  const report = repRaw as unknown as ForecastReport;
  const stamp = report.generated_at_iso || new Date().toISOString();
  const modelName =
    typeof obj.modelName === 'string' && obj.modelName.trim()
      ? obj.modelName
      : report.summary.hydro_coupled
        ? 'CoLM GridRiverLakeFlow'
        : report.summary.colm_executed
          ? 'CoLM-rs'
          : report.source_label || report.source_id;
  const initMode =
    obj.initMode === 'warm_spinup' ||
    obj.initMode === 'warm_restart' ||
    obj.initMode === 'cold_demo'
      ? obj.initMode
      : 'warm_spinup';
  const hazardsFocus = Array.isArray(obj.hazardsFocus)
    ? (obj.hazardsFocus as HazardId[])
    : (['flood', 'landslide', 'snowmelt', 'drought'] as HazardId[]);
  return {
    runId:
      typeof obj.runId === 'string' && obj.runId.trim()
        ? obj.runId
        : `${report.site_name}-${stamp}`,
    createdAtIso:
      typeof obj.createdAtIso === 'string' && obj.createdAtIso.trim() ? obj.createdAtIso : stamp,
    modelName,
    initMode,
    hazardsFocus,
    report,
  };
}

export function formatHourlyCsv(report: ForecastReport): string {
  const s = report.series;
  const hasColm = Boolean(report.summary.colm_executed && s.colm_rnof_mm_h?.length);
  const hasEns = Boolean(report.summary.ensemble_member_count && s.precip_p10_mm_h?.length);
  const cols = [
    'time_utc',
    'phase',
    'temp_c',
    'dewpoint_c',
    'rh_pct',
    'qair_g_kg',
    'psurf_hpa',
    'precip_mm_h',
    'forecast_cum_precip_mm',
    'wind_ms',
    'sw_down_w_m2',
    'lw_down_w_m2',
    'cloud_pct',
    'api_mm',
    'saturation_proxy_pct',
    'runoff_proxy_mm_h',
  ];
  if (hasColm) {
    cols.push(
      'colm_rsur_mm_h',
      'colm_rsub_mm_h',
      'colm_rnof_mm_h',
      'colm_qinfl_mm_h',
      'colm_h2osoi_surf_m3m3',
      'colm_h2osoi_root_m3m3',
      'colm_soil_sat_pct',
      'colm_scv_mm',
      'colm_snowdp_m',
      'colm_t_grnd_c',
      'colm_rnet_w_m2',
      'colm_lfevpa_w_m2',
      'colm_fsena_w_m2',
    );
  }
  if (hasEns) {
    cols.push(
      'precip_p10_mm_h',
      'precip_p50_mm_h',
      'precip_p90_mm_h',
      'precip_prob_ge3_pct',
      'precip_prob_ge10_pct',
    );
  }
  const rows = s.time_iso.map((time, i) => {
    const base = [
      time,
      i < report.summary.t0_index ? 'transition' : 'forecast',
      s.temp_c[i],
      s.dewpoint_c[i],
      s.rh_pct[i],
      s.qair_g_kg[i],
      s.psurf_hpa[i],
      s.precip_mm_h[i],
      s.forecast_cum_precip_mm[i],
      s.wind_ms[i],
      s.sw_down_w_m2[i],
      s.lw_down_w_m2[i],
      s.cloud_pct[i],
      s.api_mm[i],
      s.saturation_proxy_pct[i],
      s.runoff_proxy_mm_h[i],
    ];
    if (hasColm) {
      base.push(
        ...[
          s.colm_rsur_mm_h?.[i] ?? '',
          s.colm_rsub_mm_h?.[i] ?? '',
          s.colm_rnof_mm_h?.[i] ?? '',
          s.colm_qinfl_mm_h?.[i] ?? '',
          s.colm_h2osoi_surf_m3m3?.[i] ?? '',
          s.colm_h2osoi_root_m3m3?.[i] ?? '',
          s.colm_soil_sat_pct?.[i] ?? '',
          s.colm_scv_mm?.[i] ?? '',
          s.colm_snowdp_m?.[i] ?? '',
          s.colm_t_grnd_c?.[i] ?? '',
          s.colm_rnet_w_m2?.[i] ?? '',
          s.colm_lfevpa_w_m2?.[i] ?? '',
          s.colm_fsena_w_m2?.[i] ?? '',
        ].map((value) => (isColmValueValid(s, i) ? value : '')),
      );
    }
    if (hasEns) {
      base.push(
        s.precip_p10_mm_h?.[i] ?? 0,
        s.precip_p50_mm_h?.[i] ?? 0,
        s.precip_p90_mm_h?.[i] ?? 0,
        s.precip_prob_ge3_pct?.[i] ?? 0,
        s.precip_prob_ge10_pct?.[i] ?? 0,
      );
    }
    return base.join(',');
  });
  return `${cols.join(',')}\n${rows.join('\n')}\n`;
}

export function formatRegionalCellsCsv(report: ForecastReport): string | null {
  if (!report.regional || !report.regional.cells.length) return null;
  const hasEns = Boolean(
    report.summary.ensemble_member_count != null ||
    report.regional.cells.some((c) => c.prob_24h_ge25_pct != null),
  );
  const cols = [
    'iy',
    'ix',
    'lat',
    'lon',
    'elevation_m',
    'forecast_precip_total_mm',
    'max_precip_1h_mm',
    'colm_runoff_total_mm',
    'colm_runoff_peak_mm_h',
    'soil_sat_peak_pct',
    'colm_scv_peak_mm',
    'overall_level',
    'overall_score',
    'flood_score',
    'landslide_score',
    'snowmelt_score',
    'drought_score',
    'slope_deg',
    'drainage_area_km2',
    'routed_discharge_peak_m3s',
    'slope_fos_min',
    'flow_to_iy',
    'flow_to_ix',
    'peak_flood_depth_m',
    'peak_stage_ratio',
    'flash_flood_score',
    'urban_waterlogging_score',
    'paw_fraction_min',
    'soil_class',
    ...(hasEns
      ? [
          'ensemble_precip_p10_mm',
          'ensemble_precip_p50_mm',
          'ensemble_precip_p90_mm',
          'prob_24h_ge25_pct',
          'prob_24h_ge50_pct',
        ]
      : []),
  ];
  const rows = [...report.regional.cells]
    .sort((a, b) => b.overall_score - a.overall_score)
    .map((c) =>
      [
        c.iy,
        c.ix,
        c.lat.toFixed(4),
        c.lon.toFixed(4),
        c.elevation_m != null && Number.isFinite(c.elevation_m) ? c.elevation_m.toFixed(1) : '',
        c.forecast_precip_total_mm.toFixed(2),
        c.max_precip_1h_mm.toFixed(3),
        c.colm_runoff_total_mm.toFixed(3),
        c.colm_runoff_peak_mm_h.toFixed(4),
        c.soil_sat_peak_pct.toFixed(2),
        c.colm_scv_peak_mm.toFixed(2),
        c.overall_level,
        c.overall_score.toFixed(1),
        c.flood_score.toFixed(1),
        c.landslide_score.toFixed(1),
        c.snowmelt_score.toFixed(1),
        c.drought_score.toFixed(1),
        c.slope_deg != null ? c.slope_deg.toFixed(2) : '',
        c.drainage_area_km2 != null ? c.drainage_area_km2.toFixed(1) : '',
        c.routed_discharge_peak_m3s != null ? c.routed_discharge_peak_m3s.toFixed(2) : '',
        c.slope_fos_min != null ? c.slope_fos_min.toFixed(3) : '',
        c.flow_to_iy != null ? String(c.flow_to_iy) : '',
        c.flow_to_ix != null ? String(c.flow_to_ix) : '',
        c.peak_flood_depth_m != null ? c.peak_flood_depth_m.toFixed(3) : '',
        c.peak_stage_ratio != null ? c.peak_stage_ratio.toFixed(3) : '',
        c.flash_flood_score != null ? c.flash_flood_score.toFixed(1) : '',
        c.urban_waterlogging_score != null ? c.urban_waterlogging_score.toFixed(1) : '',
        c.paw_fraction_min != null ? c.paw_fraction_min.toFixed(3) : '',
        c.soil_class ?? '',
        ...(hasEns
          ? [
              c.ensemble_precip_p10_mm != null ? c.ensemble_precip_p10_mm.toFixed(1) : '',
              c.ensemble_precip_p50_mm != null ? c.ensemble_precip_p50_mm.toFixed(1) : '',
              c.ensemble_precip_p90_mm != null ? c.ensemble_precip_p90_mm.toFixed(1) : '',
              c.prob_24h_ge25_pct != null ? c.prob_24h_ge25_pct.toFixed(1) : '',
              c.prob_24h_ge50_pct != null ? c.prob_24h_ge50_pct.toFixed(1) : '',
            ]
          : []),
      ].join(','),
    );
  return `${cols.join(',')}\n${rows.join('\n')}\n`;
}

export type BriefingMarkdownExtras = {
  sandbox?: StormSandboxSpec | null;
  exposureAssessments?: ExposureImpactAssessment[] | null;
  criticalId?: CriticalRainfallIdAnalysis | null;
  verification?: {
    variable: VerifyVariableId;
    stationKey?: string;
    summary: HydroVerificationSummary;
  } | null;
};

export function surfaceSourceLabel(source: string | null | undefined, en: boolean): string {
  switch (source) {
    case 'rawdata_mksrfdata':
      return en ? 'CoLM rawdata → mksrfdata-rs' : 'CoLM rawdata → mksrfdata-rs 制备';
    case 'rawdata_partial_mksrfdata':
      return en ? 'CoLM rawdata (partial) → mksrfdata-rs' : 'CoLM rawdata（局部）→ mksrfdata-rs';
    case 'terrain_climate_derived':
      return en ? 'Terrain-Climate Auto-Derived (Fallback)' : '地形-水热自动推演（回退）';
    case 'explicit_override':
      return en ? 'CLI/API Explicit Override' : 'CLI/API 显式覆盖';
    default:
      return en ? 'Auto (CoLM rawdata → mksrfdata-rs)' : '自动（CoLM rawdata → mksrfdata-rs）';
  }
}

export function formatBriefingMarkdown(
  report: ForecastReport,
  modelName: string,
  en: boolean,
  extras?: BriefingMarkdownExtras,
): string {
  const s = report.summary;
  const ensLinesEn =
    s.ensemble_member_count != null && s.forecast_precip_p90_mm != null
      ? [
          `- **Probabilistic Ensemble Spread (${s.ensemble_member_count} members)**: Total Rain P10 ${(s.forecast_precip_p10_mm ?? 0).toFixed(1)} mm / P50 ${(s.forecast_precip_p50_mm ?? 0).toFixed(1)} mm / P90 ${s.forecast_precip_p90_mm.toFixed(1)} mm; P(24h >= 25 mm) = ${s.prob_24h_ge25_pct == null ? '—' : `${s.prob_24h_ge25_pct.toFixed(1)}%`}, P(24h >= 50 mm) = ${s.prob_24h_ge50_pct == null ? '—' : `${s.prob_24h_ge50_pct.toFixed(1)}%`}`,
        ]
      : [];
  const ensLinesZh =
    s.ensemble_member_count != null && s.forecast_precip_p90_mm != null
      ? [
          `- **集合概率离散度（${s.ensemble_member_count} 成员）**：总降水 P10 ${(s.forecast_precip_p10_mm ?? 0).toFixed(1)} mm / P50 ${(s.forecast_precip_p50_mm ?? 0).toFixed(1)} mm / P90 ${s.forecast_precip_p90_mm.toFixed(1)} mm；24h 强降水概率 P(≥25mm) = ${s.prob_24h_ge25_pct == null ? '—' : `${s.prob_24h_ge25_pct.toFixed(1)}%`}，P(≥50mm) = ${s.prob_24h_ge50_pct == null ? '—' : `${s.prob_24h_ge50_pct.toFixed(1)}%`}`,
        ]
      : [];
  const resolvedSurfaceSource =
    s.surface_source ?? report.disaster_chain?.init_diagnostics?.surface_source;
  const landcoverNoteEn =
    s.colm_landtype != null ? `${igbpLandtypeLabel(s.colm_landtype, true)} · ` : '';
  const landcoverNoteZh =
    s.colm_landtype != null ? `${igbpLandtypeLabel(s.colm_landtype, false)} · ` : '';
  const colmLinesEn = s.colm_executed
    ? [
        `- **CoLM-rs Physics Execution**: Completed in ${s.colm_runtime_ms ?? 0} ms (${landcoverNoteEn}${surfaceSourceLabel(resolvedSurfaceSource, true)}, Runoff Scheme ${s.colm_runoff_scheme ?? 3})`,
        `- **CoLM Total / Peak Runoff**: ${(s.colm_runoff_total_mm ?? 0).toFixed(2)} mm | ${(s.colm_runoff_peak_mm_h ?? 0).toFixed(3)} mm/h`,
        `- **CoLM Peak Soil Saturation (0–60 cm)**: ${(s.colm_soil_sat_peak_pct ?? 0).toFixed(1)}% (Surface peak ${(s.colm_soil_surf_peak_m3m3 ?? 0).toFixed(3)} m³/m³)`,
        `- **CoLM Peak SWE / Max 24h Melt**: ${(s.colm_scv_peak_mm ?? 0).toFixed(1)} mm / ${(s.colm_snowmelt_max_24h_mm ?? 0).toFixed(1)} mm`,
      ]
    : [];
  const colmLinesZh = s.colm_executed
    ? [
        `- **CoLM-rs 物理求解执行**：已完成（耗时 ${s.colm_runtime_ms ?? 0} ms，${landcoverNoteZh}${surfaceSourceLabel(resolvedSurfaceSource, false)}，产流方案 ${s.colm_runoff_scheme ?? 3}）`,
        `- **CoLM 累计径流 / 峰值径流**：${(s.colm_runoff_total_mm ?? 0).toFixed(2)} mm | ${(s.colm_runoff_peak_mm_h ?? 0).toFixed(3)} mm/h`,
        `- **CoLM 根区土壤饱和度峰值**：${(s.colm_soil_sat_peak_pct ?? 0).toFixed(1)}%（0–10 cm 表层峰值 ${(s.colm_soil_surf_peak_m3m3 ?? 0).toFixed(3)} m³/m³）`,
        `- **CoLM 积雪雪当量峰值 / 24h 最大消融**：${(s.colm_scv_peak_mm ?? 0).toFixed(1)} mm / ${(s.colm_snowmelt_max_24h_mm ?? 0).toFixed(1)} mm`,
      ]
    : [];
  const lines = en
    ? [
        `# CoLM Disaster Real-Time Forecast Briefing — ${report.site_name}`,
        '',
        `- **Generated (UTC)**: ${report.generated_at_iso}`,
        `- **Model Version**: ${modelName}`,
        `- **Forcing Driver**: ${report.source_label}`,
        `- **Coordinates**: ${report.latitude.toFixed(4)}°, ${report.longitude.toFixed(4)}°`,
        `- **Transition ➔ Forecast Split ($T_0$)**: ${s.t0_time} (${s.past_hours}h past + ${s.forecast_hours}h forecast)`,
        `- **CoLM NetCDF Forcing Artifact**: \`${report.forcing_nc_path}\``,
        '',
        '## Key Meteorological & CoLM Physical Metrics',
        `- **Forecast Total Precipitation**: ${s.forecast_precip_total_mm.toFixed(1)} mm (Past transition: ${s.past_precip_total_mm.toFixed(1)} mm)`,
        `- **Peak 24h / 1h Rain**: ${s.max_precip_24h_mm.toFixed(1)} mm/24h | ${s.max_precip_1h_mm.toFixed(2)} mm/h`,
        `- **Temperature Range**: ${s.temp_min_c.toFixed(1)}°C to ${s.temp_max_c.toFixed(1)}°C (${s.zero_crossings_forecast} zero-crossings)`,
        `- **Antecedent Precipitation Index ($API$)**: ${s.api_at_t0_mm.toFixed(1)} mm at $T_0$, peak ${s.api_peak_forecast_mm.toFixed(1)} mm (${s.saturation_peak_pct.toFixed(1)}% saturation proxy)`,
        `- **Max Dry Spell**: ${s.max_dry_spell_hours} hours`,
        ...ensLinesEn,
        ...colmLinesEn,
        '',
        '## Hazard Assessments',
        ...report.hazards.map(
          (h) =>
            `- **${hazardTitle(h.id, true)}** [${severityLabel(h.level, true)} · ${h.peak_value} ${h.unit}]: ${h.detail_en}`,
        ),
        '',
        '## Detected Risk Windows',
        ...(report.risk_windows.length
          ? report.risk_windows.map((w) => `- [${severityLabel(w.level, true)}] ${w.summary_en}`)
          : ['- No elevated threshold exceedance windows detected in this horizon.']),
      ]
    : [
        `# CoLM Disaster 实时灾害气象预报简报 — ${report.site_name}`,
        '',
        `- **起报生成时间 (UTC)**：${report.generated_at_iso}`,
        `- **模型版本**：${modelName}`,
        `- **预报驱动场**：${report.source_label}`,
        `- **站点经纬度**：${report.latitude.toFixed(4)}°N, ${report.longitude.toFixed(4)}°E`,
        `- **过渡期/预报期分界 ($T_0$)**：${s.t0_time}（前 ${s.past_hours}h 过渡 + 未来 ${s.forecast_hours}h 预报）`,
        `- **CoLM NetCDF 强迫文件**：\`${report.forcing_nc_path}\``,
        '',
        '## 核心气象与 CoLM 物理致灾指标',
        `- **预报期总降水量**：${s.forecast_precip_total_mm.toFixed(1)} mm（起报前过渡期：${s.past_precip_total_mm.toFixed(1)} mm）`,
        `- **最大 24h / 1h 强降水**：${s.max_precip_24h_mm.toFixed(1)} mm/24h | ${s.max_precip_1h_mm.toFixed(2)} mm/h`,
        `- **气温变化区间**：${s.temp_min_c.toFixed(1)}℃ ~ ${s.temp_max_c.toFixed(1)}℃（0℃ 冻融穿越 ${s.zero_crossings_forecast} 次）`,
        `- **前期雨量指数 ($API$)**：起报时刻 ${s.api_at_t0_mm.toFixed(1)} mm，预报峰值 ${s.api_peak_forecast_mm.toFixed(1)} mm（饱和前兆峰值 ${s.saturation_peak_pct.toFixed(1)}%）`,
        `- **最长连续无降水**：${s.max_dry_spell_hours} 小时`,
        ...ensLinesZh,
        ...colmLinesZh,
        '',
        '## 分灾种评估',
        ...report.hazards.map(
          (h) =>
            `- **${hazardTitle(h.id, false)}** [${severityLabel(h.level, false)} · ${h.peak_value} ${h.unit}]：${h.detail_zh}`,
        ),
        '',
        '## 自动识别风险时段',
        ...(report.risk_windows.length
          ? report.risk_windows.map((w) => `- [${severityLabel(w.level, false)}] ${w.summary_zh}`)
          : ['- 本预报期内未触发超阈值预警时段。']),
      ];
  if (report.regional) {
    const reg = report.regional;
    const topCells = [...reg.cells].sort((a, b) => b.overall_score - a.overall_score).slice(0, 5);
    if (en) {
      lines.push(
        '',
        '## Regional Spatial Hazard & Hotspot Analysis',
        `- **Spatial Domain**: ${reg.spatial_mode === 'watershed' ? 'Watershed / Catchment' : 'Bounding Box'} (${reg.ny}×${reg.nx}, ${reg.active_cells} active cells @ ${reg.step_deg.toFixed(2)}°)`,
        `- **Domain Area**: ${reg.area_km2.toFixed(0)} km² (${reg.area_at_risk_pct.toFixed(1)}% elevated risk)`,
        `- **Peak Hotspot**: (${reg.hotspot_lat.toFixed(3)}°, ${reg.hotspot_lon.toFixed(3)}°) [${severityLabel(reg.hotspot_level, true)} · ${reg.hotspot_score}/100]`,
        ...topCells.map(
          (c, i) =>
            `- #${i + 1} (${c.lat.toFixed(3)}°, ${c.lon.toFixed(3)}°): Score ${c.overall_score}/100 [${severityLabel(c.overall_level, true)}], Precip ${c.forecast_precip_total_mm.toFixed(1)} mm, Runoff ${c.colm_runoff_total_mm.toFixed(1)} mm, Sat ${c.soil_sat_peak_pct.toFixed(1)}%`,
        ),
      );
    } else {
      lines.push(
        '',
        '## 区域 / 流域空间风险与热点分析',
        `- **空间范围**：${reg.spatial_mode === 'watershed' ? '流域集水区' : '矩形研究框'}（${reg.ny}×${reg.nx} 网格，${reg.active_cells} 个有效像元 @ ${reg.step_deg.toFixed(2)}°）`,
        `- **有效面积 / 超阈值占比**：${reg.area_km2.toFixed(0)} km²（超关注以上风险面积占比 ${reg.area_at_risk_pct.toFixed(1)}%）`,
        `- **最高风险热点**：(${reg.hotspot_lat.toFixed(3)}°N, ${reg.hotspot_lon.toFixed(3)}°E) [${severityLabel(reg.hotspot_level, false)} · 指数 ${reg.hotspot_score}/100]`,
        ...topCells.map(
          (c, i) =>
            `- #${i + 1} (${c.lat.toFixed(3)}°N, ${c.lon.toFixed(3)}°E)：风险指数 ${c.overall_score}/100 [${severityLabel(c.overall_level, false)}]，总降水 ${c.forecast_precip_total_mm.toFixed(1)} mm，CoLM 径流 ${c.colm_runoff_total_mm.toFixed(1)} mm，饱和度 ${c.soil_sat_peak_pct.toFixed(1)}%`,
        ),
      );
    }
  }
  if (report.disaster_chain) {
    const dc = report.disaster_chain;
    const init = dc.init_diagnostics;
    if (en) {
      lines.push(
        '',
        '## Full-Chain T0 Initialization & 6-Sub-Hazard Chain',
        `- **T0 Init**: mode=${init.init_mode}, source=${init.source_kind}, warm_matched=${init.matched_warm_cells}/${init.total_active_cells}, 4L_soil=${init.assimilated_4layer_soil}, hydraulic_eq=${init.hydrated_hydraulic_equilibrium}`,
        `- **Outlets / Peak Inundation / Min FoS / Min PAW**: ${dc.multi_outlet_count} outlets, peak Q=${dc.domain_peak_outflow_m3s.toFixed(1)} m³/s, max flood depth=${dc.max_inundation_depth_m.toFixed(2)} m, min wetting FoS=${dc.min_wetting_fos.toFixed(2)}, min PAW=${dc.min_paw_fraction.toFixed(2)}`,
        ...dc.sub_hazards.map(
          (sh) =>
            `- **${sh.title}** [${severityLabel(sh.level as RiskLevel, true)} · score ${sh.score.toFixed(1)}]: ${sh.summary}`,
        ),
        ...dc.coupled_cascades.map((c) => `- **Cascade**: ${c}`),
      );
    } else {
      lines.push(
        '',
        '## 全链条 T0 初值与六亚型致灾链诊断',
        `- **T0 初值溯源**：模式=${init.init_mode}，数据源=${init.source_kind}，暖启动匹配=${init.matched_warm_cells}/${init.total_active_cells}，4层土壤同化=${init.assimilated_4layer_soil}，水力学平衡=${init.hydrated_hydraulic_equilibrium}`,
        `- **多口门总出流 / 洪泛深度 / 湿润锋FoS / PAW**：${dc.multi_outlet_count} 口门，总峰流 ${dc.domain_peak_outflow_m3s.toFixed(1)} m³/s，最大洪泛水深 ${dc.max_inundation_depth_m.toFixed(2)} m，最小湿润锋 FoS=${dc.min_wetting_fos.toFixed(2)}，最小 PAW=${dc.min_paw_fraction.toFixed(2)}`,
        ...dc.sub_hazards.map(
          (sh) =>
            `- **${sh.title}** [${severityLabel(sh.level as RiskLevel, false)} · 指数 ${sh.score.toFixed(1)}]：${sh.summary}`,
        ),
        ...dc.coupled_cascades.map((c) => `- **级联耦合**：${c}`),
      );
    }
  }
  if (report.hydro_ensemble) {
    const he = report.hydro_ensemble;
    const modeInfo = formatHydroPropagationBadge(he.propagation_mode, en);
    const qQuantiles = he.peak_discharge_quantiles_m3s;
    const fosQuantiles = he.min_fos_quantiles;
    if (en) {
      lines.push(
        '',
        '## Nonlinear Hydrological Ensemble Propagation',
        `- **Propagation Mode**: ${modeInfo.label} (${he.member_count} members)`,
        `- **Exceedance Probabilities**: P(≥Warning)=${he.prob_warning_or_higher_pct.toFixed(1)}%, P(Danger)=${he.prob_danger_pct.toFixed(1)}%`,
        ...(qQuantiles
          ? [
              `- **Peak Discharge Quantiles (P10 / P50 / P90)**: ${qQuantiles[0].toFixed(1)} / ${qQuantiles[1].toFixed(1)} / ${qQuantiles[2].toFixed(1)} m³/s`,
            ]
          : []),
        ...(fosQuantiles
          ? [
              `- **Min Slope FoS Quantiles (P10 / P50 / P90)**: ${fosQuantiles[0].toFixed(2)} / ${fosQuantiles[1].toFixed(2)} / ${fosQuantiles[2].toFixed(2)}`,
            ]
          : []),
        ...he.members.map(
          (m) =>
            `- **${formatEnsembleMemberLabel(m.member_id, true)}** (${(m.weight * 100).toFixed(0)}%): rain ${m.forecast_precip_total_mm.toFixed(1)} mm, peak runoff ${m.peak_runoff_mm_h.toFixed(2)} mm/h${
              m.peak_discharge_m3s != null ? `, peak Q ${m.peak_discharge_m3s.toFixed(1)} m³/s` : ''
            }${m.min_slope_fos != null ? `, min FoS ${m.min_slope_fos.toFixed(2)}` : ''} · [${severityLabel(m.overall_risk_level as RiskLevel, true)} · ${Math.round(m.overall_risk_score)}/100]`,
        ),
      );
    } else {
      lines.push(
        '',
        '## 集合水文非线性传播与成员离散诊断',
        `- **传播模式**：${modeInfo.label}（${he.member_count} 个物理成员）`,
        `- **风险超限概率**：P(≥预警)=${he.prob_warning_or_higher_pct.toFixed(1)}%，P(高危警报)=${he.prob_danger_pct.toFixed(1)}%`,
        ...(qQuantiles
          ? [
              `- **洪峰流量分位数 (P10 / P50 / P90)**：${qQuantiles[0].toFixed(1)} / ${qQuantiles[1].toFixed(1)} / ${qQuantiles[2].toFixed(1)} m³/s`,
            ]
          : []),
        ...(fosQuantiles
          ? [
              `- **最小边坡 FoS 分位数 (P10 / P50 / P90)**：${fosQuantiles[0].toFixed(2)} / ${fosQuantiles[1].toFixed(2)} / ${fosQuantiles[2].toFixed(2)}`,
            ]
          : []),
        ...he.members.map(
          (m) =>
            `- **${formatEnsembleMemberLabel(m.member_id, false)}**（权重 ${(m.weight * 100).toFixed(0)}%）：降水 ${m.forecast_precip_total_mm.toFixed(1)} mm，峰值产流 ${m.peak_runoff_mm_h.toFixed(2)} mm/h${
              m.peak_discharge_m3s != null ? `，峰流量 ${m.peak_discharge_m3s.toFixed(1)} m³/s` : ''
            }${m.min_slope_fos != null ? `，最小 FoS ${m.min_slope_fos.toFixed(2)}` : ''} · [${severityLabel(m.overall_risk_level as RiskLevel, false)} · 指数 ${Math.round(m.overall_risk_score)}/100]`,
        ),
      );
    }
  }
  if (extras?.sandbox && isStormSandboxModified(extras.sandbox)) {
    const sb = extras.sandbox;
    const shiftStr = `${sb.stormShiftHours >= 0 ? '+' : ''}${sb.stormShiftHours}h`;
    const satStr = `${sb.antecedentSatOffsetPct >= 0 ? '+' : ''}${sb.antecedentSatOffsetPct.toFixed(0)}%`;
    if (en) {
      lines.push(
        '',
        '## What-If Storm Stress Scenario',
        `- **Precipitation Multiplier**: ${sb.precipMultiplier.toFixed(2)}x | **Antecedent Soil Offset**: ${satStr} | **Storm Shift**: ${shiftStr}`,
      );
    } else {
      lines.push(
        '',
        '## 暴雨情景假设推演（What-If Stress Test）',
        `- **雨强倍率**：${sb.precipMultiplier.toFixed(2)}× ｜ **前期土壤饱和度偏置**：${satStr} ｜ **雨峰时移**：${shiftStr}`,
      );
    }
  }
  if (extras?.criticalId) {
    const cid = extras.criticalId;
    if (en) {
      lines.push(
        '',
        '## Critical Rainfall I-D Threshold Check',
        `- **Target**: ${cid.targetLabelEn} (slope ${cid.slopeDeg.toFixed(1)}°, T0 soil sat ${cid.antecedentSatPct.toFixed(1)}%)`,
        `- **Max Warning Exceedance Ratio**: ${cid.maxWarningRatio.toFixed(2)}x${cid.shortestExceedDurationH != null ? ` (first exceeded @ D = ${cid.shortestExceedDurationH}h)` : ' (below warning threshold)'}`,
      );
    } else {
      lines.push(
        '',
        '## 滑坡临界雨量 I–D 阈值判据',
        `- **判据对象**：${cid.targetLabelZh}（坡度 ${cid.slopeDeg.toFixed(1)}°，起报前土壤饱和度 ${cid.antecedentSatPct.toFixed(1)}%）`,
        `- **橙色阈值最大超标比**：${cid.maxWarningRatio.toFixed(2)}×${cid.shortestExceedDurationH != null ? `（最短超标历时 D = ${cid.shortestExceedDurationH}h）` : '（未超过橙色警戒包络线）'}`,
      );
    }
  }
  if (extras?.exposureAssessments && extras.exposureAssessments.length > 0) {
    lines.push(
      '',
      en ? '## Exposed Assets Arrival & Impact Assessment' : '## 重点承灾点暴露影响与风险到达时刻',
      ...extras.exposureAssessments.map((item) => {
        const meta = exposureCategoryMeta(item.exposure.category, en);
        const lead = en ? item.arrivalSummaryEn : item.arrivalSummaryZh;
        const qStr =
          item.peakDischargeM3s != null ? `, Qmax ${item.peakDischargeM3s.toFixed(1)} m³/s` : '';
        const fosStr = item.minSlopeFos != null ? `, min FoS ${item.minSlopeFos.toFixed(2)}` : '';
        return `- **${meta.icon} ${item.exposure.name}** [${meta.label} · ${severityLabel(item.peakLevel, en)}]: ${lead} (P1h ${item.peakPrecip1hMmH.toFixed(1)} mm/h${qStr}${fosStr})`;
      }),
    );
  }
  if (extras?.verification && extras.verification.summary.matchedCount > 0) {
    const ver = extras.verification.summary;
    const varMeta =
      VERIFY_VARIABLE_OPTIONS.find((v) => v.id === extras.verification?.variable) ??
      VERIFY_VARIABLE_OPTIONS[0];
    const fmtVal = (v: number | null) => {
      if (v == null || !Number.isFinite(v)) return '—';
      if (varMeta.id === 'soil_moisture') return v.toFixed(4);
      if (varMeta.id === 'temp' || varMeta.id === 'swe') return v.toFixed(2);
      return formatDischargeM3s(v);
    };
    const metricBits = [
      `NSE=${ver.nse != null ? ver.nse.toFixed(3) : '—'}`,
      `KGE=${ver.kge != null ? ver.kge.toFixed(3) : '—'}`,
      `RMSE=${fmtVal(ver.rmseM3s)} ${varMeta.unit}`,
    ];
    if (varMeta.id === 'temp') {
      metricBits.push(
        `Bias=${ver.meanBias != null ? `${ver.meanBias >= 0 ? '+' : ''}${ver.meanBias.toFixed(2)} ${varMeta.unit}` : '—'}`,
        `MAE=${fmtVal(ver.mae)} ${varMeta.unit}`,
      );
    } else {
      metricBits.push(
        `PBIAS=${ver.pbiasPct != null ? `${ver.pbiasPct >= 0 ? '+' : ''}${ver.pbiasPct.toFixed(1)}%` : '—'}`,
        `Δt Peak=${ver.peakTimingDeltaHours != null ? `${ver.peakTimingDeltaHours >= 0 ? '+' : ''}${ver.peakTimingDeltaHours.toFixed(0)}h` : '—'}`,
      );
    }
    if (ver.meanCrpsM3s != null) {
      metricBits.push(`CRPS=${fmtVal(ver.meanCrpsM3s)} ${varMeta.unit}`);
    }
    lines.push(
      '',
      en ? '## Station Observation Verification' : '## 实测站点检验评估',
      `- **${en ? 'Variable' : '检验要素'}**：${en ? varMeta.labelEn : varMeta.labelZh} (${varMeta.unit})${extras.verification.stationKey ? ` · \`${extras.verification.stationKey}\`` : ''}`,
      `- **${en ? 'Aligned Steps & Metrics' : '对齐步数与指标'}**：n=${ver.matchedCount} · ${metricBits.join(' · ')}`,
    );
  }
  return `${lines.join('\n')}\n`;
}

export type VariableStatRow = {
  id: string;
  labelZh: string;
  labelEn: string;
  unit: string;
  pastMean: number;
  forecastMin: number;
  forecastMean: number;
  forecastMax: number;
};

function statsForSlice(values: number[], start: number, end: number) {
  let min = Infinity;
  let max = -Infinity;
  let sum = 0;
  let count = 0;
  for (let i = start; i < end && i < values.length; i++) {
    const v = values[i];
    if (!Number.isFinite(v)) continue;
    if (v < min) min = v;
    if (v > max) max = v;
    sum += v;
    count++;
  }
  if (!count) return { min: 0, mean: 0, max: 0 };
  return { min, mean: sum / count, max };
}

export function summarizeForcingVariables(report: ForecastReport): VariableStatRow[] {
  const s = report.series;
  const t0 = Math.max(0, Math.min(report.summary.t0_index, s.time_iso.length));
  const defs: { id: string; labelZh: string; labelEn: string; unit: string; arr: number[] }[] = [
    {
      id: 'temp',
      labelZh: '2m 气温 (Tair)',
      labelEn: '2m Air Temperature',
      unit: '°C',
      arr: s.temp_c,
    },
    { id: 'rh', labelZh: '相对湿度 (RH)', labelEn: 'Relative Humidity', unit: '%', arr: s.rh_pct },
    {
      id: 'qair',
      labelZh: '比湿 (Qair)',
      labelEn: 'Specific Humidity',
      unit: 'g/kg',
      arr: s.qair_g_kg,
    },
    {
      id: 'psurf',
      labelZh: '地面气压 (Psurf)',
      labelEn: 'Surface Pressure',
      unit: 'hPa',
      arr: s.psurf_hpa,
    },
    {
      id: 'precip',
      labelZh: '小时降水率 (Precip)',
      labelEn: 'Precipitation Rate',
      unit: 'mm/h',
      arr: s.precip_mm_h,
    },
    {
      id: 'wind',
      labelZh: '10m 风速 (Wind)',
      labelEn: '10m Wind Speed',
      unit: 'm/s',
      arr: s.wind_ms,
    },
    {
      id: 'sw',
      labelZh: '向下短波辐射 (SWdown)',
      labelEn: 'Downward Shortwave',
      unit: 'W/m²',
      arr: s.sw_down_w_m2,
    },
    {
      id: 'lw',
      labelZh: '推算长波辐射 (LWdown)',
      labelEn: 'Brutsaert Longwave',
      unit: 'W/m²',
      arr: s.lw_down_w_m2,
    },
    {
      id: 'api',
      labelZh: '前期雨量指数 (API)',
      labelEn: 'Antecedent Precip Index',
      unit: 'mm',
      arr: s.api_mm,
    },
  ];
  if (report.summary.colm_executed && s.colm_rnof_mm_h?.length) {
    defs.push(
      {
        id: 'colm_rnof',
        labelZh: 'CoLM 总径流 (f_rnof)',
        labelEn: 'CoLM Total Runoff',
        unit: 'mm/h',
        arr: s.colm_rnof_mm_h,
      },
      {
        id: 'colm_rsur',
        labelZh: 'CoLM 地表径流 (f_rsur)',
        labelEn: 'CoLM Surface Runoff',
        unit: 'mm/h',
        arr: s.colm_rsur_mm_h ?? [],
      },
      {
        id: 'colm_h2osoi_surf',
        labelZh: 'CoLM 0–10 cm 土壤含水率',
        labelEn: 'CoLM 0–10 cm Soil Moisture',
        unit: 'm³/m³',
        arr: s.colm_h2osoi_surf_m3m3 ?? [],
      },
      {
        id: 'colm_soil_sat',
        labelZh: 'CoLM 0–60 cm 土壤饱和度',
        labelEn: 'CoLM 0–60 cm Saturation',
        unit: '%',
        arr: s.colm_soil_sat_pct ?? [],
      },
      {
        id: 'colm_scv',
        labelZh: 'CoLM 雪水当量 (f_scv)',
        labelEn: 'CoLM Snow Water Equiv',
        unit: 'mm',
        arr: s.colm_scv_mm ?? [],
      },
      {
        id: 'colm_t_grnd',
        labelZh: 'CoLM 地表温度 (f_t_grnd)',
        labelEn: 'CoLM Ground Temp',
        unit: '°C',
        arr: s.colm_t_grnd_c ?? [],
      },
      {
        id: 'colm_rnet',
        labelZh: 'CoLM 地表净辐射 (f_rnet)',
        labelEn: 'CoLM Net Radiation',
        unit: 'W/m²',
        arr: s.colm_rnet_w_m2 ?? [],
      },
    );
  }
  return defs.map((def) => {
    const past = statsForSlice(def.arr, 0, t0 || 1);
    const fwd = statsForSlice(def.arr, t0, def.arr.length);
    return {
      id: def.id,
      labelZh: def.labelZh,
      labelEn: def.labelEn,
      unit: def.unit,
      pastMean: past.mean,
      forecastMin: fwd.min,
      forecastMean: fwd.mean,
      forecastMax: fwd.max,
    };
  });
}

export type RegionalMetricKey =
  | 'overall_score'
  | 'forecast_precip_total_mm'
  | 'colm_runoff_total_mm'
  | 'soil_sat_peak_pct'
  | 'colm_scv_peak_mm'
  | 'elevation_m'
  | 'prob_24h_ge25_pct'
  | 'drainage_area_km2'
  | 'routed_discharge_peak_m3s'
  | 'peak_flood_depth_m'
  | 'flash_flood_score'
  | 'slope_fos_min';

export function regionalCellMetricValue(
  cell: RegionalCellSummary,
  metric: RegionalMetricKey,
): number {
  switch (metric) {
    case 'overall_score':
      return cell.overall_score;
    case 'forecast_precip_total_mm':
      return cell.forecast_precip_total_mm;
    case 'colm_runoff_total_mm':
      return cell.colm_runoff_total_mm;
    case 'soil_sat_peak_pct':
      return cell.soil_sat_peak_pct;
    case 'colm_scv_peak_mm':
      return cell.colm_scv_peak_mm;
    case 'elevation_m':
      return cell.elevation_m ?? 0;
    case 'prob_24h_ge25_pct':
      return cell.prob_24h_ge25_pct ?? 0;
    case 'drainage_area_km2':
      return cell.drainage_area_km2 ?? 0;
    case 'routed_discharge_peak_m3s':
      return cell.routed_discharge_peak_m3s ?? 0;
    case 'peak_flood_depth_m':
      return cell.peak_flood_depth_m ?? 0;
    case 'flash_flood_score':
      return cell.flash_flood_score ?? 0;
    case 'slope_fos_min':
      return cell.slope_fos_min ?? 9.99;
  }
}

export function formatRegionalCellMetricText(val: number, metric: RegionalMetricKey): string {
  if (metric === 'overall_score' || metric === 'flash_flood_score') return val.toFixed(0);
  if (metric === 'slope_fos_min' || metric === 'peak_flood_depth_m') return val.toFixed(2);
  if (metric === 'prob_24h_ge25_pct') return `${val.toFixed(0)}%`;
  if (metric === 'elevation_m') return `${Math.round(val)}m`;
  if (metric === 'drainage_area_km2')
    return val >= 100 ? Math.round(val).toString() : val.toFixed(1);
  return val.toFixed(1);
}

export function regionalCellBgColor(
  cell: RegionalCellSummary,
  metric: RegionalMetricKey,
  minVal: number,
  maxVal: number,
): string {
  if (metric === 'overall_score') {
    switch (cell.overall_level) {
      case 'danger':
        return 'rgba(220, 38, 38, 0.78)';
      case 'warning':
        return 'rgba(234, 88, 12, 0.72)';
      case 'watch':
        return 'rgba(2, 132, 199, 0.62)';
      default:
        return 'rgba(22, 163, 74, 0.42)';
    }
  }
  const val = regionalCellMetricValue(cell, metric);
  if (metric === 'prob_24h_ge25_pct') {
    const probRatio = Math.max(0, Math.min(1, val / 100));
    const hue = Math.round(195 - probRatio * 185);
    return `hsla(${hue}, 82%, ${Math.round(52 - probRatio * 12)}%, ${(0.36 + probRatio * 0.52).toFixed(2)})`;
  }
  const ratio =
    maxVal > minVal ? Math.max(0, Math.min(1, (val - minVal) / (maxVal - minVal))) : 0.35;
  if (metric === 'colm_scv_peak_mm') {
    const hue = Math.round(210 - ratio * 55);
    return `hsla(${hue}, 82%, ${Math.round(58 - ratio * 16)}%, ${(0.35 + ratio * 0.5).toFixed(2)})`;
  }
  if (metric === 'elevation_m') {
    const hue = Math.round(145 - ratio * 117);
    return `hsla(${hue}, 68%, ${Math.round(46 - ratio * 6)}%, ${(0.46 + ratio * 0.4).toFixed(2)})`;
  }
  if (metric === 'drainage_area_km2') {
    const hue = Math.round(192 + ratio * 24);
    return `hsla(${hue}, 82%, ${Math.round(56 - ratio * 16)}%, ${(0.38 + ratio * 0.5).toFixed(2)})`;
  }
  const hazardRatio = metric === 'slope_fos_min' ? 1 - ratio : ratio;
  const hue = Math.round(195 - hazardRatio * 185);
  return `hsla(${hue}, 78%, ${Math.round(50 - hazardRatio * 10)}%, ${(0.38 + hazardRatio * 0.48).toFixed(2)})`;
}

function ringShoelaceArea(poly: [number, number][]): number {
  let area = 0;
  for (let i = 0; i < poly.length; i++) {
    const [latA, lonA] = poly[i];
    const [latB, lonB] = poly[(i + 1) % poly.length];
    area += lonA * latB - lonB * latA;
  }
  return Math.abs(area * 0.5);
}

function normalizeGeoJsonRing(rawRing: unknown): [number, number][] | null {
  if (!Array.isArray(rawRing)) return null;
  const pts: [number, number][] = [];
  for (const pt of rawRing) {
    if (!Array.isArray(pt) || pt.length < 2) continue;
    const lon = Number(pt[0]);
    const lat = Number(pt[1]);
    if (
      !Number.isFinite(lat) ||
      !Number.isFinite(lon) ||
      lat < -90 ||
      lat > 90 ||
      lon < -180 ||
      lon > 180
    ) {
      continue;
    }
    const prev = pts[pts.length - 1];
    if (prev && Math.abs(prev[0] - lat) < 1e-9 && Math.abs(prev[1] - lon) < 1e-9) {
      continue;
    }
    pts.push([lat, lon]);
  }
  if (
    pts.length >= 4 &&
    Math.abs(pts[0][0] - pts[pts.length - 1][0]) < 1e-9 &&
    Math.abs(pts[0][1] - pts[pts.length - 1][1]) < 1e-9
  ) {
    pts.pop();
  }
  return pts.length >= 3 ? pts : null;
}

export function parseGeoJsonWatershed(
  rawText: string,
  maxVertices = 160,
): {
  polygon: [number, number][];
  bbox: [number, number, number, number];
  suggestedName?: string;
} {
  const root = JSON.parse(rawText) as Record<string, unknown>;
  const candidates: { ring: [number, number][]; area: number; name?: string }[] = [];

  const pickName = (props: unknown): string | undefined => {
    if (!props || typeof props !== 'object') return undefined;
    const rec = props as Record<string, unknown>;
    for (const key of ['name', 'NAME', 'Name', 'basin_name', 'Basin', 'site_name']) {
      const val = rec[key];
      if (typeof val === 'string' && val.trim()) return val.trim();
    }
    return undefined;
  };

  const visit = (node: unknown, inheritedName?: string) => {
    if (!node || typeof node !== 'object') return;
    const obj = node as Record<string, unknown>;
    const kind = obj.type;
    if (kind === 'FeatureCollection' && Array.isArray(obj.features)) {
      for (const feat of obj.features) visit(feat, inheritedName);
    } else if (kind === 'Feature') {
      const featName = pickName(obj.properties) ?? inheritedName;
      if (obj.geometry) visit(obj.geometry, featName);
    } else if (kind === 'GeometryCollection' && Array.isArray(obj.geometries)) {
      for (const geom of obj.geometries) visit(geom, inheritedName);
    } else if (kind === 'Polygon' && Array.isArray(obj.coordinates)) {
      const ring = normalizeGeoJsonRing(obj.coordinates[0]);
      if (ring) candidates.push({ ring, area: ringShoelaceArea(ring), name: inheritedName });
    } else if (kind === 'MultiPolygon' && Array.isArray(obj.coordinates)) {
      for (const poly of obj.coordinates) {
        if (!Array.isArray(poly)) continue;
        const ring = normalizeGeoJsonRing(poly[0]);
        if (ring) candidates.push({ ring, area: ringShoelaceArea(ring), name: inheritedName });
      }
    }
  };

  visit(root);
  if (candidates.length === 0) {
    throw new Error('GeoJSON 中未找到有效 Polygon / MultiPolygon 流域闭合边界。');
  }
  candidates.sort((a, b) => b.area - a.area);
  const best = candidates[0];
  const cap = Math.max(3, Math.floor(maxVertices));
  const polygon =
    best.ring.length <= cap
      ? best.ring
      : Array.from({ length: cap }, (_, i) => best.ring[Math.floor((i * best.ring.length) / cap)]);
  const lats = polygon.map(([la]) => la);
  const lons = polygon.map(([, lo]) => lo);
  const bbox: [number, number, number, number] = [
    Math.min(...lats),
    Math.min(...lons),
    Math.max(...lats),
    Math.max(...lons),
  ];
  return { polygon, bbox, suggestedName: best.name };
}

export type RegionalFlowEdge = {
  from: RegionalCellSummary;
  to: RegionalCellSummary;
  widthRatio: number;
};

export interface CellHydroTopology {
  downstreamEdgeKeys: Set<string>;
  downstreamPathCells: RegionalCellSummary[];
  directUpstreamCells: RegionalCellSummary[];
  upstreamCellKeys: Set<string>;
  upstreamEdgeKeys: Set<string>;
}

/** Trace both downstream routing chain (to outlet) and upstream contributing sub-catchment for `target`. */
export function traceCellHydroTopology(
  cells: readonly RegionalCellSummary[],
  target: RegionalCellSummary | null,
): CellHydroTopology {
  const downstreamEdgeKeys = new Set<string>();
  const downstreamPathCells: RegionalCellSummary[] = [];
  const directUpstreamCells: RegionalCellSummary[] = [];
  const upstreamCellKeys = new Set<string>();
  const upstreamEdgeKeys = new Set<string>();
  if (!target || !cells.length) {
    return {
      downstreamEdgeKeys,
      downstreamPathCells,
      directUpstreamCells,
      upstreamCellKeys,
      upstreamEdgeKeys,
    };
  }

  const byKey = new Map<string, RegionalCellSummary>();
  const inflows = new Map<string, RegionalCellSummary[]>();
  for (const c of cells) {
    byKey.set(`${c.iy},${c.ix}`, c);
  }
  for (const c of cells) {
    if (c.flow_to_iy == null || c.flow_to_ix == null) continue;
    const toKey = `${c.flow_to_iy},${c.flow_to_ix}`;
    if (!byKey.has(toKey)) continue;
    const list = inflows.get(toKey) ?? [];
    list.push(c);
    inflows.set(toKey, list);
  }
  for (const list of inflows.values()) {
    list.sort((a, b) => b.overall_score - a.overall_score);
  }

  // Downstream walk from target to terminal outlet
  const visitedDown = new Set<string>();
  let curr: RegionalCellSummary | undefined = target;
  while (curr) {
    const key = `${curr.iy},${curr.ix}`;
    if (visitedDown.has(key)) break;
    visitedDown.add(key);
    downstreamPathCells.push(curr);
    if (curr.flow_to_iy == null || curr.flow_to_ix == null) break;
    const nextKey = `${curr.flow_to_iy},${curr.flow_to_ix}`;
    const nextCell = byKey.get(nextKey);
    if (!nextCell || visitedDown.has(nextKey)) break;
    downstreamEdgeKeys.add(`${key}->${nextKey}`);
    curr = nextCell;
  }

  const targetKey = `${target.iy},${target.ix}`;
  const direct = inflows.get(targetKey) ?? [];
  directUpstreamCells.push(...direct);

  // Reverse BFS over contributing tributaries
  const seenUp = new Set<string>([targetKey]);
  const queue: RegionalCellSummary[] = [target];
  while (queue.length > 0) {
    const node = queue.shift()!;
    const nodeKey = `${node.iy},${node.ix}`;
    for (const up of inflows.get(nodeKey) ?? []) {
      const upKey = `${up.iy},${up.ix}`;
      upstreamEdgeKeys.add(`${upKey}->${nodeKey}`);
      if (!seenUp.has(upKey)) {
        seenUp.add(upKey);
        upstreamCellKeys.add(upKey);
        queue.push(up);
      }
    }
  }

  return {
    downstreamEdgeKeys,
    downstreamPathCells,
    directUpstreamCells,
    upstreamCellKeys,
    upstreamEdgeKeys,
  };
}

/** Return localized regional metric options ordered consistently across map & heatmap controls. */
export function regionalMetricOptions(
  hasProb: boolean,
  hydroCoupled: boolean,
  en: boolean,
  hasElevation = false,
): { id: RegionalMetricKey; label: string }[] {
  const keys: RegionalMetricKey[] = [
    'overall_score',
    'forecast_precip_total_mm',
    'colm_runoff_total_mm',
    'soil_sat_peak_pct',
    'colm_scv_peak_mm',
    ...(hasElevation ? (['elevation_m'] as RegionalMetricKey[]) : []),
    ...(hasProb ? (['prob_24h_ge25_pct'] as RegionalMetricKey[]) : []),
    ...(hydroCoupled
      ? ([
          'drainage_area_km2',
          'routed_discharge_peak_m3s',
          'peak_flood_depth_m',
          'flash_flood_score',
          'slope_fos_min',
        ] as RegionalMetricKey[])
      : []),
  ];
  return keys.map((id) => ({ id, label: regionalMetricLabel(id, en) }));
}

/** Sort comparator for regional cell tables: by severity score descending or by selected metric (FoS ascending). */
export function compareRegionalCells(
  a: RegionalCellSummary,
  b: RegionalCellSummary,
  metric: RegionalMetricKey,
): number {
  if (metric === 'overall_score') {
    return b.overall_score - a.overall_score;
  }
  const va = regionalCellMetricValue(a, metric);
  const vb = regionalCellMetricValue(b, metric);
  const diff = metric === 'slope_fos_min' ? va - vb : vb - va;
  return diff !== 0 ? diff : b.overall_score - a.overall_score;
}

/** Resolve active cell-to-downstream river network links with normalized discharge weight. */
export function regionalFlowEdges(cells: RegionalCellSummary[]): RegionalFlowEdge[] {
  if (!cells.length) return [];
  const byCoord = new Map<string, RegionalCellSummary>();
  let maxFlowQ = 0;
  for (const c of cells) {
    byCoord.set(`${c.iy},${c.ix}`, c);
    const q = c.routed_discharge_peak_m3s ?? 0;
    if (q > maxFlowQ) maxFlowQ = q;
  }
  const edges: RegionalFlowEdge[] = [];
  for (const from of cells) {
    if (from.flow_to_iy == null || from.flow_to_ix == null) continue;
    const to = byCoord.get(`${from.flow_to_iy},${from.flow_to_ix}`);
    if (!to) continue;
    const q = from.routed_discharge_peak_m3s ?? 0;
    const widthRatio = maxFlowQ > 0 ? Math.max(0.08, Math.min(1, q / maxFlowQ)) : 0.25;
    edges.push({ from, to, widthRatio });
  }
  return edges;
}

export function regionalMetricLabel(metric: RegionalMetricKey, en: boolean): string {
  switch (metric) {
    case 'overall_score':
      return en ? 'Overall Risk Score' : '综合致灾指数';
    case 'forecast_precip_total_mm':
      return en ? 'Total Precip (mm)' : '累计降水 (mm)';
    case 'colm_runoff_total_mm':
      return en ? 'CoLM Runoff (mm)' : 'CoLM 径流 (mm)';
    case 'soil_sat_peak_pct':
      return en ? 'Soil Sat Peak (%)' : '土壤饱和度 (%)';
    case 'colm_scv_peak_mm':
      return en ? 'Peak SWE (mm)' : '积雪当量 (mm)';
    case 'elevation_m':
      return en ? 'Elevation (m)' : '高程 DEM (m)';
    case 'prob_24h_ge25_pct':
      return en ? 'P(24h≥25mm)%' : '24h≥25mm 概率%';
    case 'drainage_area_km2':
      return en ? 'Drainage Area (km²)' : '汇水面积 (km²)';
    case 'routed_discharge_peak_m3s':
      return en ? 'Routed Q (m³/s)' : '汇流峰值流量 (m³/s)';
    case 'peak_flood_depth_m':
      return en ? 'Flood Depth (m)' : '洪泛水深 (m)';
    case 'flash_flood_score':
      return en ? 'Flash Flood' : '山洪指数';
    case 'slope_fos_min':
      return en ? 'Min Slope FoS' : '边坡安全系数 FoS';
  }
}

export function formatRegionalGeoJson(report: ForecastReport): string | null {
  const reg = report.regional;
  if (!reg || reg.cells.length === 0) return null;
  const half = 0.5 * reg.step_deg;
  const features: Record<string, unknown>[] = [];

  const boundaryPoly = reg.polygon;
  if (reg.spatial_mode === 'watershed' && boundaryPoly && boundaryPoly.length >= 3) {
    const ringLonLat = boundaryPoly.map(([la, lo]) => [lo, la]);
    const [lon0, lat0] = ringLonLat[0];
    const [lonLast, latLast] = ringLonLat[ringLonLat.length - 1];
    if (lon0 !== lonLast || lat0 !== latLast) {
      ringLonLat.push([lon0, lat0]);
    }
    features.push({
      type: 'Feature',
      geometry: { type: 'Polygon', coordinates: [ringLonLat] },
      properties: {
        feature_kind: 'watershed_boundary',
        site_name: report.site_name,
        source_id: report.source_id,
        spatial_mode: reg.spatial_mode,
        active_cells: reg.active_cells,
        area_km2: reg.area_km2,
        area_at_risk_pct: reg.area_at_risk_pct,
        hotspot_level: reg.hotspot_level,
        hotspot_score: reg.hotspot_score,
        outlet_discharge_peak_m3s: reg.outlet_discharge_peak_m3s,
        min_slope_fos: reg.min_slope_fos ?? null,
      },
    });
  }

  for (const c of reg.cells) {
    const w = c.lon - half;
    const e = c.lon + half;
    const s = c.lat - half;
    const n = c.lat + half;
    features.push({
      type: 'Feature',
      geometry: {
        type: 'Polygon',
        coordinates: [
          [
            [w, s],
            [e, s],
            [e, n],
            [w, n],
            [w, s],
          ],
        ],
      },
      properties: {
        feature_kind: 'grid_cell',
        iy: c.iy,
        ix: c.ix,
        lat: c.lat,
        lon: c.lon,
        elevation_m: c.elevation_m ?? null,
        forecast_precip_total_mm: c.forecast_precip_total_mm,
        max_precip_1h_mm: c.max_precip_1h_mm,
        colm_runoff_total_mm: c.colm_runoff_total_mm,
        colm_runoff_peak_mm_h: c.colm_runoff_peak_mm_h,
        soil_sat_peak_pct: c.soil_sat_peak_pct,
        colm_scv_peak_mm: c.colm_scv_peak_mm,
        overall_level: c.overall_level,
        overall_score: c.overall_score,
        flood_score: c.flood_score,
        landslide_score: c.landslide_score,
        snowmelt_score: c.snowmelt_score,
        drought_score: c.drought_score,
        slope_deg: c.slope_deg ?? null,
        drainage_area_km2: c.drainage_area_km2 ?? null,
        routed_discharge_peak_m3s: c.routed_discharge_peak_m3s ?? null,
        slope_fos_min: c.slope_fos_min ?? null,
        flow_to_iy: c.flow_to_iy ?? null,
        flow_to_ix: c.flow_to_ix ?? null,
        ensemble_precip_p10_mm: c.ensemble_precip_p10_mm ?? null,
        ensemble_precip_p50_mm: c.ensemble_precip_p50_mm ?? null,
        ensemble_precip_p90_mm: c.ensemble_precip_p90_mm ?? null,
        prob_24h_ge25_pct: c.prob_24h_ge25_pct ?? null,
        prob_24h_ge50_pct: c.prob_24h_ge50_pct ?? null,
      },
    });
  }

  for (const edge of regionalFlowEdges(reg.cells)) {
    features.push({
      type: 'Feature',
      geometry: {
        type: 'LineString',
        coordinates: [
          [edge.from.lon, edge.from.lat],
          [edge.to.lon, edge.to.lat],
        ],
      },
      properties: {
        feature_kind: 'flow_reach',
        from_iy: edge.from.iy,
        from_ix: edge.from.ix,
        to_iy: edge.to.iy,
        to_ix: edge.to.ix,
        routed_discharge_peak_m3s: edge.from.routed_discharge_peak_m3s ?? null,
        drainage_area_km2: edge.from.drainage_area_km2 ?? null,
      },
    });
  }

  if (reg.hydro_coupled && reg.outlet_lat != null && reg.outlet_lon != null) {
    features.push({
      type: 'Feature',
      geometry: { type: 'Point', coordinates: [reg.outlet_lon, reg.outlet_lat] },
      properties: {
        feature_kind: 'basin_outlet',
        site_name: report.site_name,
        outlet_discharge_peak_m3s: reg.outlet_discharge_peak_m3s,
        min_slope_fos: reg.min_slope_fos ?? null,
      },
    });
  }

  return JSON.stringify(
    {
      type: 'FeatureCollection',
      name: `${report.site_name}_regional_hazards`,
      bbox: [reg.bbox[1], reg.bbox[0], reg.bbox[3], reg.bbox[2]],
      features,
    },
    null,
    2,
  );
}

// ── Windy Spatial-Temporal Workbench Helpers ──────────────────────────────────

export type SpatialLayerId =
  | 'risk'
  | 'precip'
  | 'runoff'
  | 'soil_sat'
  | 'discharge'
  | 'inundation'
  | 'flash_flood'
  | 'fos'
  | 'temp'
  | 'wind'
  | 'snow'
  | 'ens_prob'
  | 'ens_spread';

export type SpatialValueMode = 'instant' | 'peak';

export type SpatialLayerOption = {
  id: SpatialLayerId;
  labelZh: string;
  labelEn: string;
  unit: string;
  shortUnit: string;
  requiresHydro?: boolean;
  requiresEnsemble?: boolean;
};

export const SPATIAL_LAYER_OPTIONS: SpatialLayerOption[] = [
  { id: 'risk', labelZh: '综合致灾', labelEn: 'Hazard', unit: 'score', shortUnit: '' },
  { id: 'precip', labelZh: '降水强迫', labelEn: 'Precip', unit: 'mm/h', shortUnit: 'mm/h' },
  { id: 'runoff', labelZh: 'CoLM 产流', labelEn: 'Runoff', unit: 'mm/h', shortUnit: 'mm/h' },
  { id: 'soil_sat', labelZh: '土壤饱和', labelEn: 'Soil Sat', unit: '%', shortUnit: '%' },
  {
    id: 'discharge',
    labelZh: '河湖流流量 Q',
    labelEn: 'Discharge',
    unit: 'm³/s',
    shortUnit: 'm³/s',
    requiresHydro: true,
  },
  {
    id: 'inundation',
    labelZh: '河道洪泛深',
    labelEn: 'Flood Depth',
    unit: 'm',
    shortUnit: 'm',
    requiresHydro: true,
  },
  {
    id: 'flash_flood',
    labelZh: '山洪/内涝指数',
    labelEn: 'Flash Flood',
    unit: 'score',
    shortUnit: '',
  },
  {
    id: 'fos',
    labelZh: '边坡 FoS',
    labelEn: 'Slope FoS',
    unit: 'FoS',
    shortUnit: '',
    requiresHydro: true,
  },
  { id: 'temp', labelZh: '气温 T2m', labelEn: 'Temp', unit: '°C', shortUnit: '°C' },
  { id: 'wind', labelZh: '风速 10m', labelEn: 'Wind', unit: 'm/s', shortUnit: 'm/s' },
  { id: 'snow', labelZh: '雪水当量', labelEn: 'Snow SWE', unit: 'mm', shortUnit: 'mm' },
  {
    id: 'ens_prob',
    labelZh: '集合超警概率',
    labelEn: 'Ens Prob ≥25mm',
    unit: '%',
    shortUnit: '%',
    requiresEnsemble: true,
  },
  {
    id: 'ens_spread',
    labelZh: '集合离散 P90–P10',
    labelEn: 'Ens Spread',
    unit: 'm³/s',
    shortUnit: 'ΔQ',
    requiresEnsemble: true,
  },
];

export type WindyWeatherIcon =
  'clear' | 'partly' | 'cloudy' | 'rain' | 'heavy_rain' | 'storm' | 'snow';

export type WindyStripColumn = {
  hourIndex: number;
  timeIso: string;
  dayKey: string;
  hourLabel: string;
  isT0: boolean;
  isPeak: boolean;
  icon: WindyWeatherIcon;
  tempC: number;
  precipMmH: number;
  runoffMmH: number;
  soilSatPct: number;
  windMs: number;
  windDirDeg: number | null;
  windArrow: string;
  windCardinalZh: string;
  windCardinalEn: string;
  dischargeM3s: number | null;
  slopeFos: number | null;
  riskLevel: RiskLevel;
  riskScore: number;
};

export function stepRiskFromState(
  precipMmH: number,
  runoffMmH: number,
  soilSatPct: number,
  slopeFos?: number | null,
  scvMm?: number | null,
): { score: number; level: RiskLevel } {
  const precipTerm = Math.min(48, Math.max(0, precipMmH) * 2.4);
  const runoffTerm = Math.min(35, Math.max(0, runoffMmH) * 5.0);
  const satTerm = Math.min(35, Math.max(0, soilSatPct - 45) * 0.75);
  const fosTerm =
    slopeFos != null && Number.isFinite(slopeFos) && slopeFos < 2.0
      ? Math.min(55, Math.max(0, ((2.0 - slopeFos) / 0.85) * 55))
      : 0;
  const snowTerm = scvMm != null && scvMm > 15 && precipMmH > 1.0 ? 8 : 0;
  const rawScore = Math.min(
    100,
    Math.max(precipTerm + satTerm * 0.65, runoffTerm + satTerm * 0.75, fosTerm + snowTerm),
  );
  const score = Math.round(rawScore * 10) / 10;
  const level: RiskLevel =
    score >= 70 ? 'danger' : score >= 45 ? 'warning' : score >= 22 ? 'watch' : 'normal';
  return { score, level };
}

export function buildCellSpotSeries(
  report: ForecastReport,
  cell: RegionalCellSummary,
): ForecastSeries {
  const base = report.series;
  const cs = cell.cell_series;
  if (!cs) return base;

  const n = base.time_iso.length;
  const t0 = Math.max(0, Math.min(report.summary.t0_index ?? 0, n - 1));
  const fillFrom = (cellArr: number[] | undefined, fallbackArr?: number[]): number[] => {
    const fb = fallbackArr ?? [];
    if (cellArr && cellArr.length === n) return cellArr;
    if (cellArr && cellArr.length > 0) {
      return Array.from(
        { length: n },
        (_, i) => cellArr[Math.min(i, cellArr.length - 1)] ?? fb[i] ?? 0,
      );
    }
    return fb;
  };

  const precip = fillFrom(cs.precip_mm_h, base.precip_mm_h);
  const runoff = fillFrom(
    cs.runoff_mm_h,
    report.summary.colm_executed ? base.colm_rnof_mm_h : base.runoff_proxy_mm_h,
  );
  const soilSat = fillFrom(
    cs.soil_sat_pct,
    report.summary.colm_executed ? base.colm_soil_sat_pct : base.saturation_proxy_pct,
  );

  let cum = 0;
  const forecastCumPrecip = precip.map((p, idx) => {
    if (idx < t0) return 0;
    cum += Math.max(0, p ?? 0);
    return Math.round(cum * 10) / 10;
  });

  const hasColmSurf =
    (cs.colm_rsur_mm_h?.length ?? 0) > 0 || (cs.colm_h2osoi_surf_m3m3?.length ?? 0) > 0;
  const colmActive = report.summary.colm_executed || hasColmSurf;

  return {
    ...base,
    colm_valid_from_epoch_s: cs.colm_valid_from_epoch_s ?? base.colm_valid_from_epoch_s,
    temp_c: fillFrom(cs.temp_c, base.temp_c),
    dewpoint_c: fillFrom(cs.dewpoint_c, base.dewpoint_c),
    rh_pct: fillFrom(cs.rh_pct, base.rh_pct),
    psurf_hpa: fillFrom(cs.psurf_hpa, base.psurf_hpa),
    precip_mm_h: precip,
    forecast_cum_precip_mm: forecastCumPrecip,
    wind_ms: fillFrom(cs.wind_ms, base.wind_ms),
    wind_dir_deg:
      cs.wind_dir_deg && cs.wind_dir_deg.length > 0
        ? fillFrom(cs.wind_dir_deg, base.wind_dir_deg)
        : base.wind_dir_deg,
    sw_down_w_m2: fillFrom(cs.sw_down_w_m2, base.sw_down_w_m2),
    lw_down_w_m2: fillFrom(cs.lw_down_w_m2, base.lw_down_w_m2),
    cloud_pct: fillFrom(cs.cloud_pct, base.cloud_pct),
    api_mm: fillFrom(cs.api_mm, base.api_mm),
    saturation_proxy_pct: soilSat,
    runoff_proxy_mm_h: runoff,
    colm_rsur_mm_h: colmActive
      ? fillFrom(cs.colm_rsur_mm_h, base.colm_rsur_mm_h?.length ? base.colm_rsur_mm_h : runoff)
      : [],
    colm_rsub_mm_h: colmActive ? fillFrom(cs.colm_rsub_mm_h, base.colm_rsub_mm_h) : [],
    colm_rnof_mm_h: colmActive ? runoff : [],
    colm_qinfl_mm_h: colmActive ? fillFrom(cs.colm_qinfl_mm_h, base.colm_qinfl_mm_h) : [],
    colm_h2osoi_surf_m3m3: colmActive
      ? fillFrom(cs.colm_h2osoi_surf_m3m3, base.colm_h2osoi_surf_m3m3)
      : [],
    colm_h2osoi_root_m3m3: colmActive
      ? fillFrom(cs.colm_h2osoi_root_m3m3, base.colm_h2osoi_root_m3m3)
      : [],
    colm_soil_sat_pct: colmActive ? soilSat : [],
    colm_scv_mm: colmActive ? fillFrom(cs.colm_scv_mm, base.colm_scv_mm) : [],
    colm_snowdp_m: colmActive ? fillFrom(cs.colm_snowdp_m, base.colm_snowdp_m) : [],
    colm_t_grnd_c: colmActive ? fillFrom(cs.colm_t_grnd_c, base.colm_t_grnd_c) : [],
    colm_lfevpa_w_m2: colmActive ? fillFrom(cs.colm_lfevpa_w_m2, base.colm_lfevpa_w_m2) : [],
    colm_fsena_w_m2: colmActive ? fillFrom(cs.colm_fsena_w_m2, base.colm_fsena_w_m2) : [],
    colm_rnet_w_m2: colmActive ? fillFrom(cs.colm_rnet_w_m2, base.colm_rnet_w_m2) : [],
    colm_etr_mm_h: colmActive ? fillFrom(cs.colm_etr_mm_h, base.colm_etr_mm_h) : [],
    routed_discharge_m3s:
      cs.routed_discharge_m3s && cs.routed_discharge_m3s.length > 0
        ? fillFrom(cs.routed_discharge_m3s, [])
        : [],
    min_slope_fos: cs.slope_fos && cs.slope_fos.length > 0 ? fillFrom(cs.slope_fos, []) : [],
    precip_p10_mm_h:
      cs.precip_p10_mm_h && cs.precip_p10_mm_h.length > 0
        ? fillFrom(cs.precip_p10_mm_h, base.precip_p10_mm_h)
        : base.precip_p10_mm_h,
    precip_p50_mm_h:
      cs.precip_p50_mm_h && cs.precip_p50_mm_h.length > 0
        ? fillFrom(cs.precip_p50_mm_h, base.precip_p50_mm_h)
        : base.precip_p50_mm_h,
    precip_p90_mm_h:
      cs.precip_p90_mm_h && cs.precip_p90_mm_h.length > 0
        ? fillFrom(cs.precip_p90_mm_h, base.precip_p90_mm_h)
        : base.precip_p90_mm_h,
    precip_prob_ge3_pct:
      cs.precip_prob_ge3_pct && cs.precip_prob_ge3_pct.length > 0
        ? fillFrom(cs.precip_prob_ge3_pct, base.precip_prob_ge3_pct)
        : base.precip_prob_ge3_pct,
    precip_prob_ge10_pct:
      cs.precip_prob_ge10_pct && cs.precip_prob_ge10_pct.length > 0
        ? fillFrom(cs.precip_prob_ge10_pct, base.precip_prob_ge10_pct)
        : base.precip_prob_ge10_pct,
    soil_layer_depths_cm:
      cs.soil_layer_depths_cm && cs.soil_layer_depths_cm.length > 0
        ? cs.soil_layer_depths_cm
        : base.soil_layer_depths_cm,
    soil_moisture_layers_m3m3:
      cs.soil_moisture_layers_m3m3 && cs.soil_moisture_layers_m3m3.length > 0
        ? cs.soil_moisture_layers_m3m3.map((layer, lIdx) =>
            fillFrom(layer, base.soil_moisture_layers_m3m3?.[lIdx]),
          )
        : base.soil_moisture_layers_m3m3,
    soil_temp_layers_c:
      cs.soil_temp_layers_c && cs.soil_temp_layers_c.length > 0
        ? cs.soil_temp_layers_c.map((layer, lIdx) =>
            fillFrom(layer, base.soil_temp_layers_c?.[lIdx]),
          )
        : base.soil_temp_layers_c,
    flood_depth_m:
      cs.flood_depth_m && cs.flood_depth_m.length > 0
        ? fillFrom(cs.flood_depth_m, base.flood_depth_m)
        : base.flood_depth_m,
  };
}

export function regionalCellValueAtHour(
  cell: RegionalCellSummary,
  layer: SpatialLayerId,
  hourIdx: number,
  mode: SpatialValueMode,
  report?: ForecastReport,
): number {
  const cs = cell.cell_series;
  const idx = Math.max(
    0,
    Math.min(
      Math.round(hourIdx),
      Math.max(0, (cs?.precip_mm_h.length ?? report?.series.epoch_s.length ?? 1) - 1),
    ),
  );
  if (
    mode === 'instant' &&
    report &&
    !isColmValueValid(
      {
        epoch_s: report.series.epoch_s,
        colm_valid_from_epoch_s:
          cs?.colm_valid_from_epoch_s ?? report.series.colm_valid_from_epoch_s,
      },
      idx,
    ) &&
    !['precip', 'temp', 'wind', 'ens_prob', 'ens_spread'].includes(layer)
  ) {
    return Number.NaN;
  }
  if (mode === 'peak' || !cs || !cs.precip_mm_h?.length) {
    switch (layer) {
      case 'risk':
        return cell.overall_score;
      case 'precip':
        return mode === 'peak' ? cell.forecast_precip_total_mm : cell.max_precip_1h_mm;
      case 'runoff':
        return cell.colm_runoff_peak_mm_h;
      case 'soil_sat':
        return cell.soil_sat_peak_pct;
      case 'discharge':
        return cell.routed_discharge_peak_m3s ?? 0;
      case 'inundation':
        return cell.peak_flood_depth_m ?? 0;
      case 'flash_flood':
        return Math.max(cell.flash_flood_score ?? 0, cell.urban_waterlogging_score ?? 0);
      case 'fos':
        return cell.slope_fos_min ?? 3.5;
      case 'temp':
        return cs?.temp_c?.length ? Math.max(...cs.temp_c) : (report?.summary.temp_max_c ?? 15);
      case 'wind':
        return cs?.wind_ms?.length ? Math.max(...cs.wind_ms) : (report?.summary.wind_max_ms ?? 3);
      case 'snow':
        return cell.colm_scv_peak_mm;
      case 'ens_prob':
        return cell.prob_hydro_exceed_pct ?? cell.prob_24h_ge25_pct ?? 0;
      case 'ens_spread':
        return cell.ensemble_discharge_p90_m3s != null && cell.ensemble_discharge_p10_m3s != null
          ? Math.max(0, cell.ensemble_discharge_p90_m3s - cell.ensemble_discharge_p10_m3s)
          : Math.max(0, (cell.ensemble_precip_p90_mm ?? 0) - (cell.ensemble_precip_p10_mm ?? 0));
    }
  }

  const p = cs.precip_mm_h[idx] ?? 0;
  const r = cs.runoff_mm_h[idx] ?? 0;
  const sat = cs.soil_sat_pct[idx] ?? 0;
  const fos = cs.slope_fos?.[idx] ?? cell.slope_fos_min ?? null;
  const scv = cs.colm_scv_mm?.[idx] ?? null;

  switch (layer) {
    case 'risk':
      return stepRiskFromState(p, r, sat, fos, scv).score;
    case 'precip':
      return p;
    case 'runoff':
      return r;
    case 'soil_sat':
      return sat;
    case 'discharge':
      return cs.routed_discharge_m3s?.[idx] ?? cell.routed_discharge_peak_m3s ?? 0;
    case 'inundation':
      return cs.flood_depth_m?.[idx] ?? cell.peak_flood_depth_m ?? 0;
    case 'flash_flood':
      return Math.min(
        100,
        Math.round((p * 2.2 + r * 6.5 + Math.max(0, sat - 55) * 0.65) * 10) / 10,
      );
    case 'fos':
      return fos ?? 3.5;
    case 'temp':
      return cs.temp_c?.[idx] ?? report?.series.temp_c[idx] ?? 15;
    case 'wind':
      return cs.wind_ms?.[idx] ?? report?.series.wind_ms[idx] ?? 3;
    case 'snow':
      return scv ?? cell.colm_scv_peak_mm ?? 0;
    case 'ens_prob':
      return (
        cs.precip_prob_ge3_pct?.[idx] ?? cell.prob_hydro_exceed_pct ?? cell.prob_24h_ge25_pct ?? 0
      );
    case 'ens_spread':
      return cs.precip_p90_mm_h?.[idx] != null && cs.precip_p10_mm_h?.[idx] != null
        ? Math.max(0, (cs.precip_p90_mm_h[idx] ?? 0) - (cs.precip_p10_mm_h[idx] ?? 0))
        : cell.ensemble_discharge_p90_m3s != null && cell.ensemble_discharge_p10_m3s != null
          ? Math.max(0, cell.ensemble_discharge_p90_m3s - cell.ensemble_discharge_p10_m3s)
          : Math.max(0, (cell.ensemble_precip_p90_mm ?? 0) - (cell.ensemble_precip_p10_mm ?? 0));
  }
}

export function formatLayerValue(layer: SpatialLayerId, value: number): string {
  if (!Number.isFinite(value)) return '—';
  switch (layer) {
    case 'risk':
    case 'flash_flood':
      return `${value.toFixed(0)}`;
    case 'inundation':
      return value.toFixed(2);
    case 'precip':
    case 'runoff':
    case 'fos':
    case 'wind':
      return value.toFixed(1);
    case 'discharge':
    case 'ens_spread':
      return formatDischargeM3s(value);
    case 'soil_sat':
    case 'snow':
    case 'ens_prob':
      return value.toFixed(0);
    case 'temp':
      return value.toFixed(1);
  }
}

export function layerColorScale(
  layer: SpatialLayerId,
  value: number,
  mode: SpatialValueMode = 'instant',
): string {
  const v = Number.isFinite(value) ? value : 0;
  if (layer === 'fos') {
    if (v <= 1.05) return '#ef4444';
    if (v <= 1.25) return '#f97316';
    if (v <= 1.55) return '#eab308';
    if (v <= 2.2) return '#22c55e';
    return '#14b8a6';
  }
  if (layer === 'temp') {
    if (v <= -10) return '#3b82f6';
    if (v <= 0) return '#06b6d4';
    if (v <= 12) return '#22c55e';
    if (v <= 24) return '#eab308';
    if (v <= 32) return '#f97316';
    return '#ef4444';
  }
  if (layer === 'risk' || layer === 'flash_flood') {
    if (v >= 70) return '#ef4444';
    if (v >= 45) return '#f97316';
    if (v >= 22) return '#eab308';
    return '#10b981';
  }

  let t = 0;
  switch (layer) {
    case 'precip':
      t = mode === 'peak' ? v / 120 : v / 20;
      break;
    case 'runoff':
      t = v / 10;
      break;
    case 'soil_sat':
      t = (v - 25) / 70;
      break;
    case 'discharge':
      t = Math.log10(Math.max(1, v + 1)) / 3.2;
      break;
    case 'inundation':
      t = v / 2.0;
      break;
    case 'wind':
      t = v / 18;
      break;
    case 'snow':
      t = v / 120;
      break;
    case 'ens_prob':
      t = v / 100;
      break;
    case 'ens_spread':
      t = Math.log10(Math.max(1, v + 1)) / 2.6;
      break;
  }
  const c = Math.max(0, Math.min(1, t));
  if (c < 0.16) return '#1e3a5f';
  if (c < 0.34) return '#0284c7';
  if (c < 0.52) return '#10b981';
  if (c < 0.7) return '#eab308';
  if (c < 0.86) return '#f97316';
  return '#ef4444';
}

export function getLayerLegendStops(
  layer: SpatialLayerId,
  en: boolean,
  mode: SpatialValueMode = 'instant',
): { label: string; color: string }[] {
  if (layer === 'risk' || layer === 'flash_flood') {
    return [
      { label: en ? 'Normal <22' : '低 <22', color: '#10b981' },
      { label: en ? 'Watch 22+' : '注意 22+', color: '#eab308' },
      { label: en ? 'Warn 45+' : '预警 45+', color: '#f97316' },
      { label: en ? 'Danger 70+' : '高危 70+', color: '#ef4444' },
    ];
  }
  if (layer === 'fos') {
    return [
      { label: en ? 'Safe >2.2' : '稳定 >2.2', color: '#14b8a6' },
      { label: '1.55', color: '#22c55e' },
      { label: '1.25', color: '#eab308' },
      { label: '<1.05', color: '#ef4444' },
    ];
  }
  if (layer === 'temp') {
    return [
      { label: '≤-10°C', color: '#3b82f6' },
      { label: '0°C', color: '#06b6d4' },
      { label: '12°C', color: '#22c55e' },
      { label: '24°C', color: '#eab308' },
      { label: '>32°C', color: '#ef4444' },
    ];
  }
  const presets: Record<string, string[]> = {
    precip: mode === 'peak' ? ['0', '30', '60', '100', '120+mm'] : ['0', '2', '6', '12', '20+mm/h'],
    runoff: ['0', '1', '3', '6', '10+mm/h'],
    soil_sat: ['30', '50', '68', '82', '95+%'],
    discharge: ['1', '10', '60', '300', '1500+m³/s'],
    inundation: ['0', '0.2', '0.5', '1.0', '2.0+m'],
    wind: ['0', '4', '8', '13', '18+m/s'],
    snow: ['0', '20', '50', '85', '120+mm'],
    ens_prob: ['0', '25', '50', '75', '100%'],
    ens_spread: ['0', '2', '10', '40', '150+'],
  };
  const colors = ['#1e3a5f', '#0284c7', '#10b981', '#eab308', '#ef4444'];
  const labels = presets[layer] ?? ['0', '25', '50', '75', '100'];
  return labels.map((label, i) => ({ label, color: colors[i] ?? '#ef4444' }));
}

export function buildWindyStripColumns(
  series: ForecastSeries,
  summary: ForecastSummary,
  maxCols = 42,
): WindyStripColumn[] {
  const n = series.time_iso.length;
  if (n === 0) return [];
  const t0 = Math.max(0, Math.min(summary.t0_index ?? 0, n - 1));
  const runoffArr =
    series.colm_rnof_mm_h?.length === n ? series.colm_rnof_mm_h : series.runoff_proxy_mm_h;
  const satArr =
    series.colm_soil_sat_pct?.length === n ? series.colm_soil_sat_pct : series.saturation_proxy_pct;

  let peakPrecipIdx = t0;
  let peakPrecipVal = -1;
  let peakRunoffIdx = t0;
  let peakRunoffVal = -1;
  for (let i = 0; i < n; i++) {
    const p = series.precip_mm_h[i] ?? 0;
    if (p > peakPrecipVal) {
      peakPrecipVal = p;
      peakPrecipIdx = i;
    }
    const r = runoffArr[i] ?? 0;
    if (r > peakRunoffVal) {
      peakRunoffVal = r;
      peakRunoffIdx = i;
    }
  }

  const step = Math.max(1, Math.ceil(n / Math.max(12, maxCols)));
  const idxSet = new Set<number>([0, t0, peakPrecipIdx, peakRunoffIdx, n - 1]);
  for (let i = 0; i < n; i += step) {
    idxSet.add(i);
  }
  const indices = Array.from(idxSet).sort((a, b) => a - b);

  return indices.map((i) => {
    const iso = series.time_iso[i] ?? '';
    const temp = series.temp_c[i] ?? 0;
    const p = series.precip_mm_h[i] ?? 0;
    const r = runoffArr[i] ?? 0;
    const sat = satArr[i] ?? 0;
    const w = series.wind_ms[i] ?? 0;
    const wDir = series.wind_dir_deg?.[i] ?? null;
    const compass = windCompassInfo(wDir);
    const cloud = series.cloud_pct[i] ?? 0;
    const q = series.routed_discharge_m3s?.[i];
    const fos = series.min_slope_fos?.[i];
    const scv = series.colm_scv_mm?.[i] ?? 0;

    let icon: WindyWeatherIcon = 'clear';
    if (p >= 0.4 && temp <= 1.0) icon = 'snow';
    else if (p >= 12) icon = 'storm';
    else if (p >= 4) icon = 'heavy_rain';
    else if (p >= 0.3) icon = 'rain';
    else if (cloud >= 70) icon = 'cloudy';
    else if (cloud >= 30) icon = 'partly';

    const { score, level } = stepRiskFromState(p, r, sat, Number.isFinite(fos) ? fos : null, scv);
    const dayKey = iso.slice(5, 10) || 'Day';
    const hourLabel = iso.slice(11, 16) || `${i}h`;
    return {
      hourIndex: i,
      timeIso: iso,
      dayKey,
      hourLabel,
      isT0: i === t0,
      isPeak: i === peakPrecipIdx && peakPrecipVal > 0.2,
      icon,
      tempC: Math.round(temp * 10) / 10,
      precipMmH: Math.round(p * 10) / 10,
      runoffMmH: Math.round(r * 100) / 100,
      soilSatPct: Math.round(sat),
      windMs: Math.round(w * 10) / 10,
      windDirDeg: wDir != null && Number.isFinite(wDir) ? Math.round(wDir) : null,
      windArrow: compass.arrow,
      windCardinalZh: compass.cardinalZh,
      windCardinalEn: compass.cardinalEn,
      dischargeM3s: q != null && Number.isFinite(q) ? Math.round(q * 10) / 10 : null,
      slopeFos: fos != null && Number.isFinite(fos) ? Math.round(fos * 100) / 100 : null,
      riskLevel: level,
      riskScore: score,
    };
  });
}

export function findNearestActiveCell(
  regional: RegionalSummary,
  lat: number,
  lon: number,
): { cell: RegionalCellSummary; withinCell: boolean } | null {
  if (!regional.cells.length) return null;
  let best = regional.cells[0];
  let bestDist2 = Number.POSITIVE_INFINITY;
  for (const c of regional.cells) {
    const dLat = c.lat - lat;
    const dLon = c.lon - lon;
    const d2 = dLat * dLat + dLon * dLon;
    if (d2 < bestDist2) {
      bestDist2 = d2;
      best = c;
    }
  }
  const half = Math.max(0.05, regional.step_deg * 0.58);
  const withinCell = Math.abs(best.lat - lat) <= half && Math.abs(best.lon - lon) <= half;
  return { cell: best, withinCell };
}

export function findOutletCell(regional: RegionalSummary): RegionalCellSummary | null {
  if (!regional.cells.length) return null;
  if (regional.outlet_lat != null && regional.outlet_lon != null) {
    const match = findNearestActiveCell(regional, regional.outlet_lat, regional.outlet_lon);
    if (match) return match.cell;
  }
  return [...regional.cells].sort(
    (a, b) => (b.drainage_area_km2 ?? 0) - (a.drainage_area_km2 ?? 0),
  )[0];
}

// ── Wind Particle Field, Vertical Soil Profile & Batch Comparison Helpers ─────

const CARDINAL_EN = ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'] as const;
const CARDINAL_ZH = [
  '北风',
  '东北风',
  '东风',
  '东南风',
  '南风',
  '西南风',
  '西风',
  '西北风',
] as const;
const FLOW_ARROWS = ['↑', '↗', '→', '↘', '↓', '↙', '←', '↖'] as const;

export function windComponentsFromSpeedDir(
  speedMs: number,
  dirFromDeg: number,
): { u: number; v: number } {
  const s = Math.max(0, Number.isFinite(speedMs) ? speedMs : 0);
  const rad = ((Number.isFinite(dirFromDeg) ? dirFromDeg : 0) * Math.PI) / 180;
  return {
    u: -s * Math.sin(rad),
    v: -s * Math.cos(rad),
  };
}

export function windCompassInfo(dirFromDeg: number | null | undefined): {
  arrow: string;
  cardinalZh: string;
  cardinalEn: string;
} {
  if (dirFromDeg == null || !Number.isFinite(dirFromDeg)) {
    return { arrow: '•', cardinalZh: '无风向', cardinalEn: 'Calm' };
  }
  const norm = ((dirFromDeg % 360) + 360) % 360;
  const fromIdx = Math.round(norm / 45) % 8;
  const flowIdx = Math.round(((norm + 180) % 360) / 45) % 8;
  return {
    arrow: FLOW_ARROWS[flowIdx],
    cardinalZh: CARDINAL_ZH[fromIdx],
    cardinalEn: CARDINAL_EN[fromIdx],
  };
}

function fallbackSynopticDir(
  lat: number,
  lon: number,
  precipMmH: number,
  psurfHpa: number,
  hourIdx: number,
): number {
  const latFactor = lat >= 0 ? 1 : -1;
  const pressureShift = (1012 - psurfHpa) * 2.2;
  const stormVort = Math.min(40, precipMmH * 2.5) * latFactor;
  const spatial = (lat - 30) * 4 + (lon - 110) * 2.5 + Math.sin(hourIdx * 0.14) * 14;
  return (((225 + pressureShift - stormVort + spatial) % 360) + 360) % 360;
}

export function sampleSpatialWindAt(
  report: ForecastReport,
  hourIdx: number,
  lat: number,
  lon: number,
): { u: number; v: number; speedMs: number; dirDeg: number; syntheticDir: boolean } {
  const reg = report.regional;
  const totalHours = report.series.time_iso.length;
  const idx = Math.max(0, Math.min(Math.round(hourIdx), Math.max(0, totalHours - 1)));

  if (!reg || reg.cells.length === 0) {
    const s = report.series;
    const speed = Math.max(0.2, s.wind_ms[idx] ?? 2.5);
    const rawDir = s.wind_dir_deg?.[idx];
    const syntheticDir = rawDir == null || !Number.isFinite(rawDir);
    const baseDir = syntheticDir
      ? fallbackSynopticDir(
          report.latitude,
          report.longitude,
          s.precip_mm_h[idx] ?? 0,
          s.psurf_hpa[idx] ?? 1012,
          idx,
        )
      : rawDir;
    const dLat = lat - report.latitude;
    const dLon = lon - report.longitude;
    const shearDeg = dLat * 6.5 - dLon * 4.0;
    const localDir = (((baseDir + shearDeg) % 360) + 360) % 360;
    const speedMod = Math.max(
      0.3,
      speed * (1 + 0.08 * Math.sin(dLat * 1.4 + dLon * 1.1 + idx * 0.2)),
    );
    const { u, v } = windComponentsFromSpeedDir(speedMod, localDir);
    return { u, v, speedMs: speedMod, dirDeg: localDir, syntheticDir };
  }

  let uSum = 0;
  let vSum = 0;
  let wSum = 0;
  let syntheticCount = 0;
  const idwEps = Math.max(0.012, reg.step_deg * reg.step_deg * 0.35);

  for (const cell of reg.cells) {
    const cs = cell.cell_series;
    const speed = Math.max(0.2, cs?.wind_ms?.[idx] ?? report.series.wind_ms[idx] ?? 2.5);
    const rawDir = cs?.wind_dir_deg?.[idx] ?? report.series.wind_dir_deg?.[idx];
    const hasDir = rawDir != null && Number.isFinite(rawDir);
    if (!hasDir) syntheticCount += 1;
    const dir = hasDir
      ? rawDir
      : fallbackSynopticDir(
          cell.lat,
          cell.lon,
          cs?.precip_mm_h?.[idx] ?? report.series.precip_mm_h[idx] ?? 0,
          cs?.psurf_hpa?.[idx] ?? report.series.psurf_hpa[idx] ?? 1012,
          idx,
        );
    const { u, v } = windComponentsFromSpeedDir(speed, dir);
    const dLat = lat - cell.lat;
    const dLon = lon - cell.lon;
    const w = 1 / (dLat * dLat + dLon * dLon + idwEps);
    uSum += w * u;
    vSum += w * v;
    wSum += w;
  }

  const u = wSum > 0 ? uSum / wSum : 1.5;
  const v = wSum > 0 ? vSum / wSum : 1.5;
  const speedMs = Math.hypot(u, v);
  const dirDeg = ((Math.atan2(-u, -v) * 180) / Math.PI + 360) % 360;
  return {
    u,
    v,
    speedMs,
    dirDeg,
    syntheticDir: syntheticCount === reg.cells.length,
  };
}

export type SpotSoilProfile = {
  depthsCm: number[];
  layerLabels: string[];
  moistureM3m3: number[][];
  saturationPct: number[][];
  tempC: number[][];
  sourceKind: 'colm10' | 'nwp4' | 'nwp3' | 'reconstructed5';
};

const COLM10_THETA_SAT = [0.43, 0.44, 0.44, 0.45, 0.45, 0.44, 0.43, 0.42, 0.41, 0.4];

export function extractSpotSoilProfile(
  series: ForecastSeries,
  colmExecuted?: boolean,
): SpotSoilProfile {
  const n = series.time_iso.length;
  const depths = series.soil_layer_depths_cm ?? [];
  const moistLayers = series.soil_moisture_layers_m3m3 ?? [];
  const tempLayers = series.soil_temp_layers_c ?? [];

  if (n > 0 && moistLayers.length >= 2 && moistLayers.every((row) => row.length === n)) {
    const isColm10 = moistLayers.length === 10 || (Boolean(colmExecuted) && moistLayers.length > 4);
    const isNwp4 = !isColm10 && moistLayers.length === 4;
    const nwp4Defaults = [7, 28, 100, 255];
    const effDepths =
      depths.length === moistLayers.length
        ? depths
        : isNwp4
          ? nwp4Defaults
          : moistLayers.map((_, i) => (i + 1) * (isColm10 ? 35 : 30));

    const layerLabels = effDepths.map((d, i) => {
      if ((moistLayers.length === 3 || moistLayers.length === 4) && i === 0) return '0–7cm';
      if ((moistLayers.length === 3 || moistLayers.length === 4) && i === 1) return '7–28cm';
      if ((moistLayers.length === 3 || moistLayers.length === 4) && i === 2) return '28–100cm';
      if (moistLayers.length === 4 && i === 3) {
        return d >= 270 ? '100–289cm' : '100–255cm';
      }
      return d >= 100 ? `${(d / 100).toFixed(2)}m` : `${d.toFixed(1)}cm`;
    });

    const saturationPct = moistLayers.map((row, lIdx) => {
      const thetaS = isColm10 ? (COLM10_THETA_SAT[lIdx] ?? 0.43) : 0.45;
      return row.map((v) => Math.round(Math.max(5, Math.min(100, (v / thetaS) * 100)) * 10) / 10);
    });

    const resolvedTemps =
      tempLayers.length === moistLayers.length && tempLayers.every((r) => r.length === n)
        ? tempLayers
        : moistLayers.map((_, lIdx) => {
            const damping = Math.exp(-lIdx * 0.28);
            const tMean =
              series.temp_c.reduce((acc, v) => acc + v, 0) / Math.max(1, series.temp_c.length);
            return series.temp_c.map((t, i) => {
              const surfT = series.colm_t_grnd_c?.[i] ?? t;
              return Math.round((tMean + (surfT - tMean) * damping) * 10) / 10;
            });
          });

    return {
      depthsCm: effDepths,
      layerLabels,
      moistureM3m3: moistLayers,
      saturationPct,
      tempC: resolvedTemps,
      sourceKind: isColm10 ? 'colm10' : isNwp4 ? 'nwp4' : 'nwp3',
    };
  }

  // Fallback for legacy saved runs carrying only surface/root moisture + ground/2m temperature
  const reconDepths = [5, 15, 40, 100, 200];
  const reconLabels = ['0–5cm', '5–15cm', '15–40cm', '40–100cm', '1–2m'];
  const surfMoist = series.colm_h2osoi_surf_m3m3 ?? [];
  const rootMoist = series.colm_h2osoi_root_m3m3 ?? [];
  const satProxy =
    series.colm_soil_sat_pct && series.colm_soil_sat_pct.length === n
      ? series.colm_soil_sat_pct
      : series.saturation_proxy_pct;
  const surfTemp =
    series.colm_t_grnd_c && series.colm_t_grnd_c.length === n
      ? series.colm_t_grnd_c
      : series.temp_c;
  const tMean = surfTemp.reduce((a, b) => a + b, 0) / Math.max(1, surfTemp.length);

  const moistureM3m3: number[][] = [];
  const saturationPct: number[][] = [];
  const tempC: number[][] = [];

  for (let l = 0; l < reconDepths.length; l++) {
    const depthFrac = l / (reconDepths.length - 1);
    const lag = l * 2;
    const damp = Math.exp(-l * 0.42);
    const mRow: number[] = [];
    const sRow: number[] = [];
    const tRow: number[] = [];
    for (let i = 0; i < n; i++) {
      const lagIdx = Math.max(0, i - lag);
      const satBase = satProxy[lagIdx] ?? 45;
      const mSurf = surfMoist[i] ?? (satBase / 100) * 0.43;
      const mRoot = rootMoist[lagIdx] ?? (satBase / 100) * 0.44 + 0.02 * depthFrac;
      const m = Math.max(0.06, Math.min(0.46, mSurf * (1 - depthFrac) + mRoot * depthFrac));
      const sat = Math.max(8, Math.min(100, (m / 0.44) * 100));
      const tSrc = surfTemp[Math.max(0, i - Math.round(lag * 0.8))] ?? tMean;
      const tVal = tMean + (tSrc - tMean) * damp - depthFrac * 0.6;
      mRow.push(Math.round(m * 1000) / 1000);
      sRow.push(Math.round(sat * 10) / 10);
      tRow.push(Math.round(tVal * 10) / 10);
    }
    moistureM3m3.push(mRow);
    saturationPct.push(sRow);
    tempC.push(tRow);
  }

  return {
    depthsCm: reconDepths,
    layerLabels: reconLabels,
    moistureM3m3,
    saturationPct,
    tempC,
    sourceKind: 'reconstructed5',
  };
}

export type ComparisonAlignMode = 'epoch' | 'lead_hour';

export function mapComparisonHourIndex(
  activeReport: ForecastReport,
  activeHourIdx: number,
  baselineReport: ForecastReport,
  alignMode: ComparisonAlignMode = 'epoch',
): number {
  const activeEpochs = activeReport.series.epoch_s;
  const baseEpochs = baselineReport.series.epoch_s;
  if (!activeEpochs.length || !baseEpochs.length) return 0;

  const clampedActive = Math.max(0, Math.min(Math.round(activeHourIdx), activeEpochs.length - 1));
  if (alignMode === 'epoch') {
    const targetEpoch = activeEpochs[clampedActive];
    let bestIdx = 0;
    let bestDiff = Number.POSITIVE_INFINITY;
    for (let i = 0; i < baseEpochs.length; i++) {
      const diff = Math.abs(baseEpochs[i] - targetEpoch);
      if (diff < bestDiff) {
        bestDiff = diff;
        bestIdx = i;
      }
    }
    if (bestDiff <= 5400) return bestIdx;
  }

  const activeT0 = activeReport.summary.t0_index ?? 0;
  const baseT0 = baselineReport.summary.t0_index ?? 0;
  const leadHour = clampedActive - activeT0;
  return Math.max(0, Math.min(baseT0 + leadHour, baseEpochs.length - 1));
}

export function matchComparisonCell(
  cell: RegionalCellSummary,
  baselineReport: ForecastReport | null | undefined,
): RegionalCellSummary | null {
  const baseReg = baselineReport?.regional;
  if (!baseReg || !baseReg.cells.length) return null;

  const exact = baseReg.cells.find((c) => c.iy === cell.iy && c.ix === cell.ix);
  if (exact && Math.hypot(exact.lat - cell.lat, exact.lon - cell.lon) <= 0.2) {
    return exact;
  }

  let best: RegionalCellSummary | null = null;
  let bestDist2 = Number.POSITIVE_INFINITY;
  for (const c of baseReg.cells) {
    const d2 = (c.lat - cell.lat) ** 2 + (c.lon - cell.lon) ** 2;
    if (d2 < bestDist2) {
      bestDist2 = d2;
      best = c;
    }
  }
  return best && Math.sqrt(bestDist2) <= Math.max(0.45, baseReg.step_deg * 1.4) ? best : null;
}

export function computeCellComparisonDelta(
  cell: RegionalCellSummary,
  activeReport: ForecastReport,
  baselineReport: ForecastReport,
  layer: SpatialLayerId,
  activeHourIdx: number,
  mode: SpatialValueMode,
  alignMode: ComparisonAlignMode = 'epoch',
): { current: number; baseline: number; delta: number } | null {
  const baseCell = matchComparisonCell(cell, baselineReport);
  if (!baseCell) return null;
  const current = regionalCellValueAtHour(cell, layer, activeHourIdx, mode, activeReport);
  const baseHourIdx = mapComparisonHourIndex(
    activeReport,
    activeHourIdx,
    baselineReport,
    alignMode,
  );
  const baseline = regionalCellValueAtHour(baseCell, layer, baseHourIdx, mode, baselineReport);
  if (!Number.isFinite(current) || !Number.isFinite(baseline)) return null;
  return {
    current,
    baseline,
    delta: Math.round((current - baseline) * 1000) / 1000,
  };
}

export function formatSignedDelta(layer: SpatialLayerId, delta: number): string {
  if (!Number.isFinite(delta)) return '—';
  const sign = delta > 0.0005 ? '+' : '';
  switch (layer) {
    case 'risk':
    case 'flash_flood':
    case 'soil_sat':
    case 'snow':
    case 'ens_prob':
      return `${sign}${Math.round(delta)}`;
    case 'inundation':
      return `${sign}${delta.toFixed(2)}`;
    case 'discharge':
    case 'ens_spread':
      return `${sign}${
        Math.abs(delta) < 10
          ? delta.toFixed(2)
          : Math.abs(delta) < 100
            ? delta.toFixed(1)
            : delta.toFixed(0)
      }`;
    case 'precip':
    case 'runoff':
    case 'temp':
    case 'wind':
    case 'fos':
      return `${sign}${delta.toFixed(1)}`;
  }
}

export function deltaColorScale(
  layer: SpatialLayerId,
  delta: number,
  mode: SpatialValueMode = 'instant',
): string {
  const d = Number.isFinite(delta) ? delta : 0;
  let maxSpan = 10;
  switch (layer) {
    case 'risk':
      maxSpan = 35;
      break;
    case 'flash_flood':
      maxSpan = 30;
      break;
    case 'precip':
      maxSpan = mode === 'peak' ? 40 : 8;
      break;
    case 'runoff':
      maxSpan = 4;
      break;
    case 'soil_sat':
      maxSpan = 20;
      break;
    case 'discharge':
      maxSpan = 80;
      break;
    case 'inundation':
      maxSpan = 0.8;
      break;
    case 'fos':
      maxSpan = 0.6;
      break;
    case 'temp':
      maxSpan = 6;
      break;
    case 'wind':
      maxSpan = 5;
      break;
    case 'snow':
      maxSpan = 25;
      break;
    case 'ens_prob':
      maxSpan = 40;
      break;
    case 'ens_spread':
      maxSpan = 50;
      break;
  }
  // For FoS, negative delta = MORE unstable slope -> orient red toward dangerous negative FoS change
  const oriented = layer === 'fos' ? -d : d;
  const norm = Math.max(-1, Math.min(1, oriented / maxSpan));
  if (Math.abs(norm) < 0.08) return '#334155';
  if (norm <= -0.65) return '#1d4ed8';
  if (norm <= -0.25) return '#0284c7';
  if (norm < 0) return '#38bdf8';
  if (norm < 0.25) return '#f59e0b';
  if (norm < 0.65) return '#ea580c';
  return '#dc2626';
}

export function getDeltaLegendStops(
  layer: SpatialLayerId,
  en: boolean,
): { label: string; color: string }[] {
  if (layer === 'fos') {
    return [
      { label: en ? 'Safer (+Δ)' : '更稳 (+Δ)', color: '#0284c7' },
      { label: en ? '≈ 0' : '持平', color: '#334155' },
      { label: en ? 'Riskier (-Δ)' : '更险 (-Δ)', color: '#dc2626' },
    ];
  }
  return [
    { label: en ? 'Lower (-Δ)' : '偏弱 (-Δ)', color: '#1d4ed8' },
    { label: '-Δ', color: '#38bdf8' },
    { label: '≈ 0', color: '#334155' },
    { label: '+Δ', color: '#f59e0b' },
    { label: en ? 'Higher (+Δ)' : '偏强 (+Δ)', color: '#dc2626' },
  ];
}

export function alignBaselineSeriesToTarget(
  activeReport: ForecastReport,
  targetSeries: ForecastSeries,
  baselineReport: ForecastReport,
  targetCell: RegionalCellSummary | null,
  alignMode: ComparisonAlignMode = 'epoch',
): ForecastSeries {
  const matchedCell = targetCell ? matchComparisonCell(targetCell, baselineReport) : null;
  const baseSpot = matchedCell
    ? buildCellSpotSeries(baselineReport, matchedCell)
    : baselineReport.series;

  const n = targetSeries.time_iso.length;
  const idxMap = Array.from({ length: n }, (_, i) =>
    mapComparisonHourIndex(activeReport, i, baselineReport, alignMode),
  );
  const remap = (arr: number[] | undefined): number[] => {
    if (!arr || arr.length === 0) return [];
    return idxMap.map((bi) => arr[Math.min(Math.max(0, bi), arr.length - 1)] ?? 0);
  };

  return {
    ...baseSpot,
    colm_valid_from_epoch_s:
      baseSpot.colm_valid_from_epoch_s == null
        ? undefined
        : (targetSeries.epoch_s[idxMap.findIndex((bi) => isColmValueValid(baseSpot, bi))] ??
          Infinity),
    time_iso: targetSeries.time_iso,
    epoch_s: targetSeries.epoch_s,
    temp_c: remap(baseSpot.temp_c),
    dewpoint_c: remap(baseSpot.dewpoint_c),
    rh_pct: remap(baseSpot.rh_pct),
    psurf_hpa: remap(baseSpot.psurf_hpa),
    precip_mm_h: remap(baseSpot.precip_mm_h),
    forecast_cum_precip_mm: remap(baseSpot.forecast_cum_precip_mm),
    wind_ms: remap(baseSpot.wind_ms),
    wind_dir_deg: remap(baseSpot.wind_dir_deg),
    sw_down_w_m2: remap(baseSpot.sw_down_w_m2),
    lw_down_w_m2: remap(baseSpot.lw_down_w_m2),
    cloud_pct: remap(baseSpot.cloud_pct),
    api_mm: remap(baseSpot.api_mm),
    saturation_proxy_pct: remap(baseSpot.saturation_proxy_pct),
    runoff_proxy_mm_h: remap(baseSpot.runoff_proxy_mm_h),
    colm_rsur_mm_h: remap(baseSpot.colm_rsur_mm_h),
    colm_rsub_mm_h: remap(baseSpot.colm_rsub_mm_h),
    colm_rnof_mm_h: remap(baseSpot.colm_rnof_mm_h),
    colm_qinfl_mm_h: remap(baseSpot.colm_qinfl_mm_h),
    colm_h2osoi_surf_m3m3: remap(baseSpot.colm_h2osoi_surf_m3m3),
    colm_h2osoi_root_m3m3: remap(baseSpot.colm_h2osoi_root_m3m3),
    colm_soil_sat_pct: remap(baseSpot.colm_soil_sat_pct),
    colm_scv_mm: remap(baseSpot.colm_scv_mm),
    colm_snowdp_m: remap(baseSpot.colm_snowdp_m),
    colm_t_grnd_c: remap(baseSpot.colm_t_grnd_c),
    colm_lfevpa_w_m2: remap(baseSpot.colm_lfevpa_w_m2),
    colm_fsena_w_m2: remap(baseSpot.colm_fsena_w_m2),
    colm_rnet_w_m2: remap(baseSpot.colm_rnet_w_m2),
    colm_etr_mm_h: remap(baseSpot.colm_etr_mm_h),
    routed_discharge_m3s: remap(baseSpot.routed_discharge_m3s),
    min_slope_fos: remap(baseSpot.min_slope_fos),
    flood_depth_m: remap(baseSpot.flood_depth_m),
  };
}

export type AlertThresholdLevel = 'watch' | 'warning' | 'danger';

export type ForecastScheduleJobSpec = {
  siteName: string;
  lat: number;
  lon: number;
  sourceId: string;
  sourceLabel: string;
  pastDays: number;
  forecastDays: number;
  runColm: boolean;
  hydroCoupled: boolean;
  spatialMode: SpatialMode;
  bbox?: [number, number, number, number];
  gridStepDeg?: number;
  polygon?: [number, number][];
  landtype?: number;
  rawdataPath?: string;
  initMode?: InitMode;
  physicsJson?: string;
  modelId?: string;
  modelRevision?: number;
  overlayJson?: string;
  runtimePath?: string;
};

export type ForecastScheduleConfig = {
  enabled: boolean;
  intervalMin: number;
  retentionRuns: number;
  alertMinLevel: AlertThresholdLevel;
  webhookUrl?: string | null;
  job?: ForecastScheduleJobSpec | null;
  lastRunAtIso?: string | null;
  lastRunEpochS?: number | null;
  nextRunEpochS?: number | null;
  nextRunAtIso?: string | null;
  lastJobId?: string | null;
  lastRunId?: string | null;
  lastStatus?: 'idle' | 'running' | 'ok' | 'error' | string | null;
  lastError?: string | null;
};

export type ForecastExposureAlertBreach = {
  exposureId: string;
  name: string;
  category: ExposureCategory | string;
  level: RiskLevel | string;
  leadHours?: number | null;
  peakDischargeM3s?: number | null;
  minFos?: number | null;
  maxPrecipMmH: number;
  reasonZh: string;
  reasonEn: string;
};

export type ForecastAlertRecord = {
  id: string;
  createdAtIso: string;
  runId: string;
  siteName: string;
  sourceLabel: string;
  hazardType: string;
  level: RiskLevel;
  score: number;
  title: string;
  detail: string;
  webhookAttempted: boolean;
  webhookDelivered: boolean;
  webhookError?: string | null;
  acknowledged: boolean;
  exposureBreaches?: ForecastExposureAlertBreach[];
};

export type ForecastScheduleState = {
  schedule: ForecastScheduleConfig;
  alerts: ForecastAlertRecord[];
  unreadAlertCount: number;
};

export const DEFAULT_SCHEDULE_CONFIG: ForecastScheduleConfig = {
  enabled: false,
  intervalMin: 360,
  retentionRuns: 24,
  alertMinLevel: 'warning',
  webhookUrl: null,
  job: null,
  lastStatus: 'idle',
};

export function buildScheduleJobSpecFromConfig(
  config: ForecastConfigState,
  model?: ForecastModelOption | null,
  en = false,
): ForecastScheduleJobSpec {
  const isRegional = config.spatialMode === 'bbox' || config.spatialMode === 'watershed';
  const s = Number.parseFloat(config.bboxSouth);
  const w = Number.parseFloat(config.bboxWest);
  const n = Number.parseFloat(config.bboxNorth);
  const e = Number.parseFloat(config.bboxEast);
  const hasBbox =
    isRegional &&
    Number.isFinite(s) &&
    Number.isFinite(w) &&
    Number.isFinite(n) &&
    Number.isFinite(e);

  const rawLat = Number.parseFloat(config.latitude);
  const rawLon = Number.parseFloat(config.longitude);
  const lat = hasBbox ? 0.5 * (s + n) : Number.isFinite(rawLat) ? rawLat : 31.1;
  const lon = hasBbox ? 0.5 * (w + e) : Number.isFinite(rawLon) ? rawLon : 103.6;

  const source = FORECAST_SOURCES.find((src) => src.id === config.sourceId) ?? FORECAST_SOURCES[0];
  const meshEst = estimateRegionalMesh(config);
  const stepParsed = Number.parseFloat(config.gridStepDeg);
  const rawPhysics = model?.raw?.overlay?.physics;
  const physicsJson =
    rawPhysics && Object.keys(rawPhysics).length > 0 ? JSON.stringify(rawPhysics) : undefined;

  return {
    siteName: config.siteName.trim() || 'Site',
    lat: Number(lat.toFixed(4)),
    lon: Number(lon.toFixed(4)),
    sourceId: config.sourceId,
    sourceLabel: en ? source.nameEn : source.nameZh,
    pastDays: config.pastDays,
    forecastDays: config.forecastDays,
    runColm: true,
    hydroCoupled: true,
    spatialMode: config.spatialMode,
    bbox: hasBbox ? [s, w, n, e] : undefined,
    gridStepDeg: isRegional
      ? (meshEst?.stepDeg ?? (Number.isFinite(stepParsed) ? stepParsed : 0.25))
      : undefined,
    polygon:
      config.spatialMode === 'watershed' && config.watershedPolygon.length >= 3
        ? config.watershedPolygon
        : undefined,
    landtype: config.landtype,
    rawdataPath: config.rawdataPath?.trim() || undefined,
    initMode: config.initMode,
    physicsJson,
    modelId: model?.id?.trim() || undefined,
    modelRevision: model && model.revision > 0 ? model.revision : undefined,
    overlayJson: model?.raw?.overlay ? JSON.stringify(model.raw.overlay) : undefined,
  };
}

export function applyScheduleJobSpecToConfig(
  base: ForecastConfigState,
  job?: ForecastScheduleJobSpec | null,
): ForecastConfigState {
  if (!job) return base;
  return {
    ...base,
    siteName: job.siteName || base.siteName,
    sourceId: job.sourceId || base.sourceId,
    spatialMode: job.spatialMode || base.spatialMode,
    latitude: Number.isFinite(job.lat) ? job.lat.toFixed(4) : base.latitude,
    longitude: Number.isFinite(job.lon) ? job.lon.toFixed(4) : base.longitude,
    bboxSouth: job.bbox ? job.bbox[0].toFixed(3) : base.bboxSouth,
    bboxWest: job.bbox ? job.bbox[1].toFixed(3) : base.bboxWest,
    bboxNorth: job.bbox ? job.bbox[2].toFixed(3) : base.bboxNorth,
    bboxEast: job.bbox ? job.bbox[3].toFixed(3) : base.bboxEast,
    gridStepDeg:
      typeof job.gridStepDeg === 'number' && Number.isFinite(job.gridStepDeg)
        ? String(job.gridStepDeg)
        : base.gridStepDeg,
    watershedPolygon:
      Array.isArray(job.polygon) && job.polygon.length >= 3
        ? job.polygon.map(([la, lo]) => [la, lo])
        : base.watershedPolygon,
    landtype: typeof job.landtype === 'number' ? job.landtype : base.landtype,
    rawdataPath: job.rawdataPath ?? base.rawdataPath,
    pastDays: (job.pastDays as PastTransitionDays) || base.pastDays,
    forecastDays: (job.forecastDays as ForecastHorizonDays) || base.forecastDays,
    initMode: job.initMode || base.initMode,
  };
}

export function formatScheduleCountdown(
  nextRunEpochS: number | null | undefined,
  nowEpochS: number,
  en: boolean,
): string {
  if (typeof nextRunEpochS !== 'number' || !Number.isFinite(nextRunEpochS)) {
    return en ? 'Unscheduled' : '未激活';
  }
  const diff = Math.round(nextRunEpochS - nowEpochS);
  if (diff <= 0) {
    return en ? 'Due now' : '即将起报';
  }
  const totalMin = Math.max(1, Math.ceil(diff / 60));
  if (totalMin < 60) {
    return en ? `in ${totalMin}m` : `${totalMin}m 后`;
  }
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  return en
    ? `in ${hours}h${mins > 0 ? ` ${mins}m` : ''}`
    : `${hours}h${mins > 0 ? ` ${mins}m` : ''} 后`;
}

// ── Smooth Continuous Scalar Field, Marching Squares Contours & A->B Transect ──

export type RegionalScalarField = {
  rows: number;
  cols: number;
  south: number;
  west: number;
  north: number;
  east: number;
  lats: number[];
  lons: number[];
  values: number[];
  mask: boolean[];
  minVal: number;
  maxVal: number;
};

export type IsoContourLine = {
  level: number;
  label: string;
  isZero?: boolean;
  isCritical?: boolean;
  polylines: [number, number][][];
  labelPoint: [number, number] | null;
};

export type TransectEndpoint = {
  lat: number;
  lon: number;
};

export type TransectStation = {
  index: number;
  fraction: number;
  distanceKm: number;
  lat: number;
  lon: number;
  elevationM: number;
  slopeDeg: number;
  precipMmH: number;
  cumPrecipMm: number;
  runoffMmH: number;
  soilSatPct: number;
  dischargeM3s: number | null;
  slopeFos: number | null;
  tempC: number;
  windMs: number;
  riskScore: number;
  activeLayerVal: number;
  baselineLayerVal: number | null;
  deltaLayerVal: number | null;
  nearestCellKey: string | null;
};

export type SpatialTransectProfile = {
  start: TransectEndpoint;
  end: TransectEndpoint;
  totalDistanceKm: number;
  elevMinM: number;
  elevMaxM: number;
  elevGainM: number;
  elevDropM: number;
  maxPrecipMmH: number;
  maxRunoffMmH: number;
  maxSoilSatPct: number;
  maxDischargeM3s: number | null;
  minSlopeFos: number | null;
  stations: TransectStation[];
};

function clampNumber(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

function latToMercY(lat: number): number {
  const c = clampNumber(lat, -85.0511, 85.0511);
  const rad = (c * Math.PI) / 180;
  return 0.5 - Math.log(Math.tan(Math.PI / 4 + rad / 2)) / (2 * Math.PI);
}

function mercYToLat(wy: number): number {
  const n = Math.PI - 2 * Math.PI * wy;
  return (180 / Math.PI) * Math.atan(0.5 * (Math.exp(n) - Math.exp(-n)));
}

function interpolateColorKnots(
  value: number,
  knots: [number, [number, number, number, number]][],
): [number, number, number, number] {
  if (!Number.isFinite(value)) return knots[0][1];
  if (value <= knots[0][0]) return knots[0][1];
  const last = knots[knots.length - 1];
  if (value >= last[0]) return last[1];
  for (let i = 0; i < knots.length - 1; i++) {
    const [v0, c0] = knots[i];
    const [v1, c1] = knots[i + 1];
    if (value <= v1) {
      const span = v1 - v0;
      const t = span > 1e-9 ? clampNumber((value - v0) / span, 0, 1) : 0;
      return [
        Math.round(c0[0] + (c1[0] - c0[0]) * t),
        Math.round(c0[1] + (c1[1] - c0[1]) * t),
        Math.round(c0[2] + (c1[2] - c0[2]) * t),
        Math.round(c0[3] + (c1[3] - c0[3]) * t),
      ];
    }
  }
  return last[1];
}

const DELTA_COLOR_KNOTS: [number, [number, number, number, number]][] = [
  [-1.0, [29, 78, 216, 224]],
  [-0.48, [2, 132, 199, 205]],
  [-0.12, [56, 189, 248, 175]],
  [0.0, [51, 65, 85, 110]],
  [0.12, [245, 158, 11, 175]],
  [0.48, [234, 88, 12, 205]],
  [1.0, [220, 38, 38, 228]],
];

const FOS_COLOR_KNOTS: [number, [number, number, number, number]][] = [
  [0.85, [220, 38, 38, 226]],
  [1.05, [239, 68, 68, 216]],
  [1.25, [249, 115, 22, 210]],
  [1.55, [234, 179, 8, 200]],
  [2.2, [34, 197, 94, 196]],
  [3.0, [20, 184, 166, 192]],
];

const TEMP_COLOR_KNOTS: [number, [number, number, number, number]][] = [
  [-15, [59, 130, 246, 210]],
  [0, [6, 182, 212, 202]],
  [12, [34, 197, 94, 196]],
  [24, [234, 179, 8, 202]],
  [32, [249, 115, 22, 212]],
  [38, [239, 68, 68, 224]],
];

const RISK_COLOR_KNOTS: [number, [number, number, number, number]][] = [
  [0, [16, 185, 129, 185]],
  [22, [234, 179, 8, 198]],
  [45, [249, 115, 22, 210]],
  [70, [239, 68, 68, 222]],
  [95, [190, 18, 60, 232]],
];

const NORM_COLOR_KNOTS: [number, [number, number, number, number]][] = [
  [0.0, [30, 58, 95, 175]],
  [0.18, [2, 132, 199, 192]],
  [0.42, [16, 185, 129, 202]],
  [0.65, [234, 179, 8, 210]],
  [0.84, [249, 115, 22, 218]],
  [1.0, [239, 68, 68, 228]],
];

export function continuousLayerRgba(
  layer: SpatialLayerId,
  value: number,
  mode: SpatialValueMode = 'instant',
  isDelta = false,
): [number, number, number, number] {
  const v = Number.isFinite(value) ? value : 0;
  if (isDelta) {
    let maxSpan = 10;
    switch (layer) {
      case 'risk':
        maxSpan = 35;
        break;
      case 'flash_flood':
        maxSpan = 30;
        break;
      case 'precip':
        maxSpan = mode === 'peak' ? 40 : 8;
        break;
      case 'runoff':
        maxSpan = 4;
        break;
      case 'soil_sat':
        maxSpan = 20;
        break;
      case 'discharge':
        maxSpan = 80;
        break;
      case 'inundation':
        maxSpan = 0.8;
        break;
      case 'fos':
        maxSpan = 0.6;
        break;
      case 'temp':
        maxSpan = 6;
        break;
      case 'wind':
        maxSpan = 5;
        break;
      case 'snow':
        maxSpan = 25;
        break;
      case 'ens_prob':
        maxSpan = 40;
        break;
      case 'ens_spread':
        maxSpan = 50;
        break;
    }
    const oriented = layer === 'fos' ? -v : v;
    const norm = clampNumber(oriented / maxSpan, -1, 1);
    return interpolateColorKnots(norm, DELTA_COLOR_KNOTS);
  }

  if (layer === 'fos') return interpolateColorKnots(v, FOS_COLOR_KNOTS);
  if (layer === 'temp') return interpolateColorKnots(v, TEMP_COLOR_KNOTS);
  if (layer === 'risk' || layer === 'flash_flood')
    return interpolateColorKnots(v, RISK_COLOR_KNOTS);

  let t = 0;
  switch (layer) {
    case 'precip':
      t = mode === 'peak' ? v / 120 : v / 20;
      break;
    case 'runoff':
      t = v / 10;
      break;
    case 'soil_sat':
      t = (v - 25) / 70;
      break;
    case 'discharge':
      t = Math.log10(Math.max(1, v + 1)) / 3.2;
      break;
    case 'inundation':
      t = v / 2.0;
      break;
    case 'wind':
      t = v / 18;
      break;
    case 'snow':
      t = v / 120;
      break;
    case 'ens_prob':
      t = v / 100;
      break;
    case 'ens_spread':
      t = Math.log10(Math.max(1, v + 1)) / 2.6;
      break;
  }
  return interpolateColorKnots(clampNumber(t, 0, 1), NORM_COLOR_KNOTS);
}

type RegionalSampler = {
  reg: RegionalSummary;
  cells: RegionalCellSummary[];
  south: number;
  west: number;
  north: number;
  east: number;
  isInsideDomain: (lat: number, lon: number) => boolean;
  sampleValues: (lat: number, lon: number, perCellValues: number[]) => number;
  nearestCellIndex: (lat: number, lon: number) => number;
};

function createRegionalSampler(reg: RegionalSummary): RegionalSampler | null {
  const cells = reg.cells;
  if (!cells.length) return null;

  const half = Math.max(0.02, reg.step_deg * 0.5);
  let minLat = Infinity;
  let maxLat = -Infinity;
  let minLon = Infinity;
  let maxLon = -Infinity;
  const latSet = new Set<number>();
  const lonSet = new Set<number>();

  for (const c of cells) {
    minLat = Math.min(minLat, c.lat);
    maxLat = Math.max(maxLat, c.lat);
    minLon = Math.min(minLon, c.lon);
    maxLon = Math.max(maxLon, c.lon);
    latSet.add(Number(c.lat.toFixed(5)));
    lonSet.add(Number(c.lon.toFixed(5)));
  }

  const rowLats = Array.from(latSet).sort((a, b) => a - b);
  const colLons = Array.from(lonSet).sort((a, b) => a - b);
  const gridIdx = new Map<string, number>();

  for (let i = 0; i < cells.length; i++) {
    const c = cells[i];
    const r = rowLats.indexOf(Number(c.lat.toFixed(5)));
    const col = colLons.indexOf(Number(c.lon.toFixed(5)));
    if (r >= 0 && col >= 0) {
      gridIdx.set(`${r},${col}`, i);
    }
  }

  const south = minLat - half;
  const north = maxLat + half;
  const west = minLon - half;
  const east = maxLon + half;
  const hasPolygon = Boolean(
    reg.spatial_mode === 'watershed' && reg.polygon && reg.polygon.length >= 3,
  );
  const epsIdw = Math.max(1e-7, (reg.step_deg * 0.1) ** 2);

  const isInsideDomain = (lat: number, lon: number): boolean => {
    if (lat < south - 1e-6 || lat > north + 1e-6 || lon < west - 1e-6 || lon > east + 1e-6) {
      return false;
    }
    if (hasPolygon && reg.polygon) {
      return pointInPolygonLatLon(lat, lon, reg.polygon);
    }
    const tol = half * 1.05;
    for (const c of cells) {
      if (Math.abs(lat - c.lat) <= tol && Math.abs(lon - c.lon) <= tol) {
        return true;
      }
    }
    return false;
  };

  const findBracket = (axis: number[], val: number): [number, number, number] => {
    if (axis.length <= 1) return [0, 0, 0];
    if (val <= axis[0]) return [0, 0, 0];
    const last = axis.length - 1;
    if (val >= axis[last]) return [last, last, 0];
    for (let i = 0; i < last; i++) {
      if (val <= axis[i + 1]) {
        const span = axis[i + 1] - axis[i];
        const t = span > 1e-9 ? clampNumber((val - axis[i]) / span, 0, 1) : 0;
        return [i, i + 1, t];
      }
    }
    return [last, last, 0];
  };

  const sampleValues = (lat: number, lon: number, perCellValues: number[]): number => {
    const [r0, r1, ty] = findBracket(rowLats, lat);
    const [c0, c1, tx] = findBracket(colLons, lon);
    const i00 = gridIdx.get(`${r0},${c0}`);
    const i10 = gridIdx.get(`${r0},${c1}`);
    const i01 = gridIdx.get(`${r1},${c0}`);
    const i11 = gridIdx.get(`${r1},${c1}`);

    if (i00 !== undefined && i10 !== undefined && i01 !== undefined && i11 !== undefined) {
      const v00 = perCellValues[i00] ?? 0;
      const v10 = perCellValues[i10] ?? 0;
      const v01 = perCellValues[i01] ?? 0;
      const v11 = perCellValues[i11] ?? 0;
      return v00 * (1 - tx) * (1 - ty) + v10 * tx * (1 - ty) + v01 * (1 - tx) * ty + v11 * tx * ty;
    }

    let wSum = 0;
    let vSum = 0;
    for (let i = 0; i < cells.length; i++) {
      const c = cells[i];
      const d2 = (lat - c.lat) ** 2 + (lon - c.lon) ** 2;
      const w = 1 / (d2 + epsIdw);
      wSum += w;
      vSum += w * (perCellValues[i] ?? 0);
    }
    return wSum > 0 ? vSum / wSum : (perCellValues[0] ?? 0);
  };

  const nearestCellIndex = (lat: number, lon: number): number => {
    let best = 0;
    let bestD2 = Number.POSITIVE_INFINITY;
    for (let i = 0; i < cells.length; i++) {
      const d2 = (lat - cells[i].lat) ** 2 + (lon - cells[i].lon) ** 2;
      if (d2 < bestD2) {
        bestD2 = d2;
        best = i;
      }
    }
    return best;
  };

  return {
    reg,
    cells,
    south,
    west,
    north,
    east,
    isInsideDomain,
    sampleValues,
    nearestCellIndex,
  };
}

export function buildRegionalScalarField(opts: {
  report: ForecastReport;
  layer: SpatialLayerId;
  hourIdx: number;
  valueMode: SpatialValueMode;
  compareReport?: ForecastReport | null;
  compareAlignMode?: ComparisonAlignMode;
  isDelta?: boolean;
  rows?: number;
  cols?: number;
  latDistribution?: 'linear' | 'mercator';
}): RegionalScalarField | null {
  const reg = opts.report.regional;
  if (!reg || reg.cells.length < 2) return null;
  const sampler = createRegionalSampler(reg);
  if (!sampler) return null;

  const rows = Math.max(8, opts.rows ?? 36);
  const cols = Math.max(8, opts.cols ?? 48);
  const latDist = opts.latDistribution ?? 'linear';
  const compareAlign = opts.compareAlignMode ?? 'epoch';
  const useDelta = Boolean(opts.isDelta && opts.compareReport);

  const cellVals = sampler.cells.map((cell) => {
    if (useDelta && opts.compareReport) {
      const cmp = computeCellComparisonDelta(
        cell,
        opts.report,
        opts.compareReport,
        opts.layer,
        opts.hourIdx,
        opts.valueMode,
        compareAlign,
      );
      return cmp ? cmp.delta : 0;
    }
    return regionalCellValueAtHour(cell, opts.layer, opts.hourIdx, opts.valueMode, opts.report);
  });

  if (!cellVals.some(Number.isFinite)) return null;

  const wySouth = latToMercY(sampler.south);
  const wyNorth = latToMercY(sampler.north);
  const lats = Array.from({ length: rows }, (_, r) => {
    const frac = rows > 1 ? r / (rows - 1) : 0.5;
    if (latDist === 'mercator') {
      return mercYToLat(wySouth + frac * (wyNorth - wySouth));
    }
    return sampler.south + frac * (sampler.north - sampler.south);
  });
  const lons = Array.from({ length: cols }, (_, c) => {
    const frac = cols > 1 ? c / (cols - 1) : 0.5;
    return sampler.west + frac * (sampler.east - sampler.west);
  });

  const values = new Array<number>(rows * cols);
  const mask = new Array<boolean>(rows * cols);
  let minVal = Number.POSITIVE_INFINITY;
  let maxVal = Number.NEGATIVE_INFINITY;

  for (let r = 0; r < rows; r++) {
    const lat = lats[r];
    for (let c = 0; c < cols; c++) {
      const lon = lons[c];
      const idx = r * cols + c;
      const val = sampler.sampleValues(lat, lon, cellVals);
      const inside = sampler.isInsideDomain(lat, lon);
      values[idx] = val;
      mask[idx] = inside;
      if (inside && Number.isFinite(val)) {
        if (val < minVal) minVal = val;
        if (val > maxVal) maxVal = val;
      }
    }
  }

  if (!Number.isFinite(minVal) || !Number.isFinite(maxVal)) {
    minVal = Math.min(...cellVals);
    maxVal = Math.max(...cellVals);
  }

  return {
    rows,
    cols,
    south: sampler.south,
    west: sampler.west,
    north: sampler.north,
    east: sampler.east,
    lats,
    lons,
    values,
    mask,
    minVal,
    maxVal,
  };
}

function roundContourStep(raw: number): number {
  if (raw >= 50) return Math.round(raw / 10) * 10;
  if (raw >= 10) return Math.round(raw / 2) * 2;
  if (raw >= 2) return Math.round(raw * 2) / 2;
  if (raw >= 0.4) return Math.round(raw * 5) / 5;
  return Math.round(raw * 20) / 20;
}

export function getIsoContourLevels(
  layer: SpatialLayerId,
  mode: SpatialValueMode,
  isDelta: boolean,
  minVal: number,
  maxVal: number,
): number[] {
  const span = maxVal - minVal;
  if (!Number.isFinite(span) || span <= 1e-4) return [];

  const canonical: number[] = [];
  if (isDelta) {
    switch (layer) {
      case 'risk':
      case 'flash_flood':
        canonical.push(-25, -10, 0, 10, 25);
        break;
      case 'precip':
        canonical.push(...(mode === 'peak' ? [-30, -10, 0, 10, 30] : [-6, -2, 0, 2, 6]));
        break;
      case 'runoff':
        canonical.push(-3, -1, 0, 1, 3);
        break;
      case 'soil_sat':
        canonical.push(-15, -5, 0, 5, 15);
        break;
      case 'discharge':
        canonical.push(-60, -20, 0, 20, 60);
        break;
      case 'inundation':
        canonical.push(-0.8, -0.25, 0, 0.25, 0.8);
        break;
      case 'fos':
        canonical.push(-0.4, -0.15, 0, 0.15, 0.4);
        break;
      case 'temp':
        canonical.push(-4, -1.5, 0, 1.5, 4);
        break;
      case 'wind':
        canonical.push(-4, -1.5, 0, 1.5, 4);
        break;
      case 'snow':
        canonical.push(-20, -5, 0, 5, 20);
        break;
      case 'ens_prob':
        canonical.push(-30, -10, 0, 10, 30);
        break;
      case 'ens_spread':
        canonical.push(-25, -8, 0, 8, 25);
        break;
    }
  } else {
    switch (layer) {
      case 'risk':
      case 'flash_flood':
        canonical.push(22, 45, 70, 85);
        break;
      case 'precip':
        canonical.push(...(mode === 'peak' ? [15, 30, 50, 80, 120, 180] : [1, 2.5, 6, 12, 20, 35]));
        break;
      case 'runoff':
        canonical.push(0.5, 1.5, 3, 6, 10);
        break;
      case 'soil_sat':
        canonical.push(45, 60, 75, 85, 92);
        break;
      case 'discharge':
        canonical.push(5, 15, 40, 100, 250, 600);
        break;
      case 'inundation':
        canonical.push(0.15, 0.35, 0.75, 1.25, 2.0);
        break;
      case 'fos':
        canonical.push(1.05, 1.3, 1.6, 2.2, 2.8);
        break;
      case 'temp':
        canonical.push(-10, 0, 10, 20, 28, 35);
        break;
      case 'wind':
        canonical.push(3, 6, 10, 15);
        break;
      case 'snow':
        canonical.push(10, 30, 60, 100);
        break;
      case 'ens_prob':
        canonical.push(25, 50, 75, 90);
        break;
      case 'ens_spread':
        canonical.push(2, 10, 40, 120);
        break;
    }
  }

  const lo = minVal + span * 0.03;
  const hi = maxVal - span * 0.03;
  const inside = canonical.filter((lvl) => lvl > lo && lvl < hi);
  if (inside.length >= 2) {
    return inside.slice(0, 6);
  }

  const extra = [0.25, 0.5, 0.75]
    .map((f) => roundContourStep(minVal + span * f))
    .filter((lvl) => lvl > lo && lvl < hi);
  const merged = Array.from(new Set([...inside, ...extra])).sort((a, b) => a - b);
  return merged.slice(0, 6);
}

function stitchContourSegments(segments: [number, number, number, number][]): [number, number][][] {
  if (!segments.length) return [];
  const keyOf = (lat: number, lon: number) => `${Math.round(lat * 1e5)},${Math.round(lon * 1e5)}`;

  const endpoints = new Map<string, number[]>();
  const used = new Array<boolean>(segments.length).fill(false);

  segments.forEach(([la1, lo1, la2, lo2], idx) => {
    const k1 = keyOf(la1, lo1);
    const k2 = keyOf(la2, lo2);
    const l1 = endpoints.get(k1);
    if (l1) l1.push(idx);
    else endpoints.set(k1, [idx]);
    if (k2 !== k1) {
      const l2 = endpoints.get(k2);
      if (l2) l2.push(idx);
      else endpoints.set(k2, [idx]);
    }
  });

  const polylines: [number, number][][] = [];
  for (let startIdx = 0; startIdx < segments.length; startIdx++) {
    if (used[startIdx]) continue;
    used[startIdx] = true;
    const [aLat, aLon, bLat, bLon] = segments[startIdx];
    const line: [number, number][] = [
      [aLat, aLon],
      [bLat, bLon],
    ];

    const extend = (atEnd: boolean) => {
      for (let guard = 0; guard < segments.length; guard++) {
        const tip = atEnd ? line[line.length - 1] : line[0];
        const adj = endpoints.get(keyOf(tip[0], tip[1]));
        if (!adj) break;
        const nextIdx = adj.find((idx) => !used[idx]);
        if (nextIdx === undefined) break;
        used[nextIdx] = true;
        const [sLa1, sLo1, sLa2, sLo2] = segments[nextIdx];
        const matchFirst = keyOf(sLa1, sLo1) === keyOf(tip[0], tip[1]);
        const other: [number, number] = matchFirst ? [sLa2, sLo2] : [sLa1, sLo1];
        if (atEnd) line.push(other);
        else line.unshift(other);
      }
    };

    extend(true);
    extend(false);
    if (line.length >= 2) {
      polylines.push(line);
    }
  }
  return polylines;
}

export function extractIsoContours(
  field: RegionalScalarField,
  layer: SpatialLayerId,
  mode: SpatialValueMode,
  isDelta = false,
): IsoContourLine[] {
  const levels = getIsoContourLevels(layer, mode, isDelta, field.minVal, field.maxVal);
  if (!levels.length) return [];

  const interp = (a: number, b: number, va: number, vb: number, lvl: number): number => {
    const denom = vb - va;
    if (Math.abs(denom) < 1e-9) return 0.5 * (a + b);
    const t = clampNumber((lvl - va) / denom, 0, 1);
    return a + (b - a) * t;
  };

  const out: IsoContourLine[] = [];
  for (const level of levels) {
    const rawSegs: [number, number, number, number][] = [];
    for (let r = 0; r < field.rows - 1; r++) {
      const lat0 = field.lats[r];
      const lat1 = field.lats[r + 1];
      for (let c = 0; c < field.cols - 1; c++) {
        const i0 = r * field.cols + c;
        const i1 = i0 + 1;
        const i2 = (r + 1) * field.cols + (c + 1);
        const i3 = (r + 1) * field.cols + c;
        if (!field.mask[i0] || !field.mask[i1] || !field.mask[i2] || !field.mask[i3]) continue;

        const v0 = field.values[i0];
        const v1 = field.values[i1];
        const v2 = field.values[i2];
        const v3 = field.values[i3];
        const mask =
          (v0 >= level ? 1 : 0) |
          (v1 >= level ? 2 : 0) |
          (v2 >= level ? 4 : 0) |
          (v3 >= level ? 8 : 0);
        if (mask === 0 || mask === 15) continue;

        const lon0 = field.lons[c];
        const lon1 = field.lons[c + 1];
        const bottom = (): [number, number] => [lat0, interp(lon0, lon1, v0, v1, level)];
        const right = (): [number, number] => [interp(lat0, lat1, v1, v2, level), lon1];
        const top = (): [number, number] => [lat1, interp(lon0, lon1, v3, v2, level)];
        const left = (): [number, number] => [interp(lat0, lat1, v0, v3, level), lon0];
        const pushSeg = (pA: [number, number], pB: [number, number]) => {
          rawSegs.push([pA[0], pA[1], pB[0], pB[1]]);
        };

        switch (mask) {
          case 1:
          case 14:
            pushSeg(left(), bottom());
            break;
          case 2:
          case 13:
            pushSeg(bottom(), right());
            break;
          case 3:
          case 12:
            pushSeg(left(), right());
            break;
          case 4:
          case 11:
            pushSeg(right(), top());
            break;
          case 5: {
            const center = 0.25 * (v0 + v1 + v2 + v3);
            if (center >= level) {
              pushSeg(left(), top());
              pushSeg(bottom(), right());
            } else {
              pushSeg(left(), bottom());
              pushSeg(right(), top());
            }
            break;
          }
          case 6:
          case 9:
            pushSeg(bottom(), top());
            break;
          case 7:
          case 8:
            pushSeg(left(), top());
            break;
          case 10: {
            const center = 0.25 * (v0 + v1 + v2 + v3);
            if (center >= level) {
              pushSeg(left(), bottom());
              pushSeg(right(), top());
            } else {
              pushSeg(left(), top());
              pushSeg(bottom(), right());
            }
            break;
          }
        }
      }
    }

    const polylines = stitchContourSegments(rawSegs);
    if (!polylines.length) continue;

    let longest = polylines[0];
    for (const pl of polylines) {
      if (pl.length > longest.length) longest = pl;
    }
    const midPt = longest[Math.floor(longest.length / 2)] ?? null;
    const isZero = isDelta && Math.abs(level) < 1e-6;
    const isCritical =
      !isDelta &&
      ((layer === 'fos' && level <= 1.31) ||
        ((layer === 'risk' || layer === 'flash_flood') && level >= 45) ||
        (layer === 'inundation' && level >= 0.74));
    const label = isZero
      ? '0'
      : isDelta
        ? formatSignedDelta(layer, level)
        : formatLayerValue(layer, level);

    out.push({
      level,
      label,
      isZero,
      isCritical,
      polylines,
      labelPoint: midPt,
    });
  }
  return out;
}

export function haversineDistanceKm(
  lat1: number,
  lon1: number,
  lat2: number,
  lon2: number,
): number {
  const R = 6371.0;
  const rad = Math.PI / 180;
  const dLat = (lat2 - lat1) * rad;
  const dLon = (lon2 - lon1) * rad;
  const a =
    Math.sin(dLat / 2) ** 2 + Math.cos(lat1 * rad) * Math.cos(lat2 * rad) * Math.sin(dLon / 2) ** 2;
  return 2 * R * Math.atan2(Math.sqrt(a), Math.sqrt(Math.max(0, 1 - a)));
}

export function computeDefaultTransectEndpoints(
  report: ForecastReport,
): [TransectEndpoint, TransectEndpoint] | null {
  const reg = report.regional;
  if (!reg || reg.cells.length < 2) return null;

  const endCell =
    findOutletCell(reg) ??
    [...reg.cells].sort((a, b) => (a.elevation_m ?? 500) - (b.elevation_m ?? 500))[0];

  let startCell = reg.cells.find((c) => c.iy !== endCell.iy || c.ix !== endCell.ix) ?? reg.cells[0];
  let bestScore = -Infinity;
  for (const c of reg.cells) {
    if (c.iy === endCell.iy && c.ix === endCell.ix) continue;
    const dist = haversineDistanceKm(c.lat, c.lon, endCell.lat, endCell.lon);
    const elev = c.elevation_m ?? 300;
    const sc = elev * 0.55 + c.overall_score * 6 + dist * 1.6;
    if (sc > bestScore) {
      bestScore = sc;
      startCell = c;
    }
  }

  const dLat = endCell.lat - startCell.lat;
  const dLon = endCell.lon - startCell.lon;
  const mag = Math.hypot(dLat, dLon) || 1;
  const nudge = Math.min(0.18, reg.step_deg * 0.22);
  const [sB, wB, nB, eB] = reg.bbox;

  const start: TransectEndpoint = {
    lat: Number(clampNumber(startCell.lat - (dLat / mag) * nudge, sB, nB).toFixed(4)),
    lon: Number(clampNumber(startCell.lon - (dLon / mag) * nudge, wB, eB).toFixed(4)),
  };
  const end: TransectEndpoint = {
    lat: Number(clampNumber(endCell.lat + (dLat / mag) * nudge, sB, nB).toFixed(4)),
    lon: Number(clampNumber(endCell.lon + (dLon / mag) * nudge, wB, eB).toFixed(4)),
  };
  return [start, end];
}

export function buildSpatialTransect(opts: {
  report: ForecastReport;
  start: TransectEndpoint;
  end: TransectEndpoint;
  hourIdx: number;
  activeLayer: SpatialLayerId;
  valueMode: SpatialValueMode;
  compareReport?: ForecastReport | null;
  compareAlignMode?: ComparisonAlignMode;
  sampleCount?: number;
}): SpatialTransectProfile {
  const count = Math.max(8, Math.min(72, opts.sampleCount ?? 36));
  const totalDistanceKm =
    Math.round(
      haversineDistanceKm(opts.start.lat, opts.start.lon, opts.end.lat, opts.end.lon) * 100,
    ) / 100;
  const reg = opts.report.regional;
  const sampler = reg && reg.cells.length > 0 ? createRegionalSampler(reg) : null;
  const align = opts.compareAlignMode ?? 'epoch';

  const baseIdx = Math.max(
    0,
    Math.min(Math.round(opts.hourIdx), Math.max(0, opts.report.series.time_iso.length - 1)),
  );
  const hasHydro = Boolean(opts.report.summary.hydro_coupled || reg?.hydro_coupled);

  if (!sampler) {
    const s = opts.report.series;
    const p = s.precip_mm_h[baseIdx] ?? 0;
    const r = (s.colm_rnof_mm_h?.length ? s.colm_rnof_mm_h : s.runoff_proxy_mm_h)[baseIdx] ?? 0;
    const sat =
      (s.colm_soil_sat_pct?.length ? s.colm_soil_sat_pct : s.saturation_proxy_pct)[baseIdx] ?? 45;
    const q = hasHydro ? (s.routed_discharge_m3s?.[baseIdx] ?? null) : null;
    const fos = hasHydro ? (s.min_slope_fos?.[baseIdx] ?? null) : null;
    const temp = s.temp_c[baseIdx] ?? 15;
    const wind = s.wind_ms[baseIdx] ?? 2;
    const scv = s.colm_scv_mm?.[baseIdx] ?? null;
    const riskScore = stepRiskFromState(p, r, sat, fos, scv).score;
    const cumP = s.forecast_cum_precip_mm[baseIdx] ?? opts.report.summary.forecast_precip_total_mm;
    const stations: TransectStation[] = Array.from({ length: count }, (_, idx) => {
      const f = count > 1 ? idx / (count - 1) : 0;
      const elev = Math.round((480 - f * 240 + Math.sin(f * Math.PI) * 55) * 10) / 10;
      return {
        index: idx,
        fraction: f,
        distanceKm: Math.round(totalDistanceKm * f * 100) / 100,
        lat: Number((opts.start.lat + (opts.end.lat - opts.start.lat) * f).toFixed(4)),
        lon: Number((opts.start.lon + (opts.end.lon - opts.start.lon) * f).toFixed(4)),
        elevationM: elev,
        slopeDeg: 14.5,
        precipMmH: p,
        cumPrecipMm: cumP,
        runoffMmH: r,
        soilSatPct: sat,
        dischargeM3s: q,
        slopeFos: fos,
        tempC: temp,
        windMs: wind,
        riskScore,
        activeLayerVal: p,
        baselineLayerVal: null,
        deltaLayerVal: null,
        nearestCellKey: null,
      };
    });
    const elevVals = stations.map((st) => st.elevationM);
    const elevMinM = Math.min(...elevVals);
    const elevMaxM = Math.max(...elevVals);
    return {
      start: opts.start,
      end: opts.end,
      totalDistanceKm,
      elevMinM,
      elevMaxM,
      elevGainM: Math.round((elevMaxM - stations[0].elevationM) * 10) / 10,
      elevDropM: Math.round((stations[0].elevationM - elevMinM) * 10) / 10,
      maxPrecipMmH: p,
      maxRunoffMmH: r,
      maxSoilSatPct: sat,
      maxDischargeM3s: q,
      minSlopeFos: fos,
      stations,
    };
  }

  const cells = sampler.cells;
  const elevArr = cells.map((c) => c.elevation_m ?? Math.max(80, 950 - c.iy * 85 - c.ix * 35));
  const slopeArr = cells.map((c) => c.slope_deg ?? 12);
  const precipArr = cells.map((c) =>
    regionalCellValueAtHour(c, 'precip', opts.hourIdx, opts.valueMode, opts.report),
  );
  const cumPrecipArr = cells.map((c) => c.forecast_precip_total_mm);
  const runoffArr = cells.map((c) =>
    regionalCellValueAtHour(c, 'runoff', opts.hourIdx, opts.valueMode, opts.report),
  );
  const satArr = cells.map((c) =>
    regionalCellValueAtHour(c, 'soil_sat', opts.hourIdx, opts.valueMode, opts.report),
  );
  const qArr = cells.map((c) =>
    hasHydro
      ? regionalCellValueAtHour(c, 'discharge', opts.hourIdx, opts.valueMode, opts.report)
      : 0,
  );
  const fosArr = cells.map((c) =>
    hasHydro ? regionalCellValueAtHour(c, 'fos', opts.hourIdx, opts.valueMode, opts.report) : 3.5,
  );
  const tempArr = cells.map((c) =>
    regionalCellValueAtHour(c, 'temp', opts.hourIdx, opts.valueMode, opts.report),
  );
  const windArr = cells.map((c) =>
    regionalCellValueAtHour(c, 'wind', opts.hourIdx, opts.valueMode, opts.report),
  );
  const riskArr = cells.map((c) =>
    regionalCellValueAtHour(c, 'risk', opts.hourIdx, opts.valueMode, opts.report),
  );
  const activeArr = cells.map((c) =>
    regionalCellValueAtHour(c, opts.activeLayer, opts.hourIdx, opts.valueMode, opts.report),
  );

  const hasBaseline = Boolean(opts.compareReport);
  const baseArr =
    hasBaseline && opts.compareReport
      ? cells.map((c) => {
          const cmp = computeCellComparisonDelta(
            c,
            opts.report,
            opts.compareReport!,
            opts.activeLayer,
            opts.hourIdx,
            opts.valueMode,
            align,
          );
          return cmp ? cmp.baseline : Number.NaN;
        })
      : [];

  const stations: TransectStation[] = [];
  let elevMinM = Infinity;
  let elevMaxM = -Infinity;
  let elevGainM = 0;
  let elevDropM = 0;
  let maxPrecipMmH = 0;
  let maxRunoffMmH = 0;
  let maxSoilSatPct = 0;
  let maxDischargeM3s = hasHydro ? 0 : null;
  let minSlopeFos = hasHydro ? Infinity : null;

  for (let i = 0; i < count; i++) {
    const f = count > 1 ? i / (count - 1) : 0;
    const lat = opts.start.lat + (opts.end.lat - opts.start.lat) * f;
    const lon = opts.start.lon + (opts.end.lon - opts.start.lon) * f;
    const elevationM = Math.round(sampler.sampleValues(lat, lon, elevArr) * 10) / 10;
    const slopeDeg = Math.round(sampler.sampleValues(lat, lon, slopeArr) * 10) / 10;
    const precipMmH = Math.round(Math.max(0, sampler.sampleValues(lat, lon, precipArr)) * 10) / 10;
    const cumPrecipMm =
      Math.round(Math.max(0, sampler.sampleValues(lat, lon, cumPrecipArr)) * 10) / 10;
    const runoffMmH =
      Math.round(Math.max(0, sampler.sampleValues(lat, lon, runoffArr)) * 100) / 100;
    const soilSatPct =
      Math.round(clampNumber(sampler.sampleValues(lat, lon, satArr), 0, 100) * 10) / 10;
    const dischargeM3s = hasHydro
      ? Math.round(Math.max(0, sampler.sampleValues(lat, lon, qArr)) * 10) / 10
      : null;
    const slopeFos = hasHydro
      ? Math.round(clampNumber(sampler.sampleValues(lat, lon, fosArr), 0.3, 6.0) * 100) / 100
      : null;
    const tempC = Math.round(sampler.sampleValues(lat, lon, tempArr) * 10) / 10;
    const windMs = Math.round(Math.max(0, sampler.sampleValues(lat, lon, windArr)) * 10) / 10;
    const riskScore =
      Math.round(clampNumber(sampler.sampleValues(lat, lon, riskArr), 0, 100) * 10) / 10;
    const activeLayerVal = Math.round(sampler.sampleValues(lat, lon, activeArr) * 100) / 100;

    let baselineLayerVal: number | null = null;
    let deltaLayerVal: number | null = null;
    if (hasBaseline && baseArr.every((v) => Number.isFinite(v))) {
      baselineLayerVal = Math.round(sampler.sampleValues(lat, lon, baseArr) * 100) / 100;
      deltaLayerVal = Math.round((activeLayerVal - baselineLayerVal) * 100) / 100;
    }

    const nearCell = cells[sampler.nearestCellIndex(lat, lon)];
    const nearestCellKey = nearCell ? `${nearCell.iy},${nearCell.ix}` : null;

    if (elevationM < elevMinM) elevMinM = elevationM;
    if (elevationM > elevMaxM) elevMaxM = elevationM;
    if (i > 0) {
      const diffElev = elevationM - stations[i - 1].elevationM;
      if (diffElev > 0) elevGainM += diffElev;
      else elevDropM += -diffElev;
    }
    if (precipMmH > maxPrecipMmH) maxPrecipMmH = precipMmH;
    if (runoffMmH > maxRunoffMmH) maxRunoffMmH = runoffMmH;
    if (soilSatPct > maxSoilSatPct) maxSoilSatPct = soilSatPct;
    if (dischargeM3s != null && maxDischargeM3s != null && dischargeM3s > maxDischargeM3s) {
      maxDischargeM3s = dischargeM3s;
    }
    if (slopeFos != null && minSlopeFos != null && slopeFos < minSlopeFos) {
      minSlopeFos = slopeFos;
    }

    stations.push({
      index: i,
      fraction: f,
      distanceKm: Math.round(totalDistanceKm * f * 100) / 100,
      lat: Number(lat.toFixed(4)),
      lon: Number(lon.toFixed(4)),
      elevationM,
      slopeDeg,
      precipMmH,
      cumPrecipMm,
      runoffMmH,
      soilSatPct,
      dischargeM3s,
      slopeFos,
      tempC,
      windMs,
      riskScore,
      activeLayerVal,
      baselineLayerVal,
      deltaLayerVal,
      nearestCellKey,
    });
  }

  return {
    start: opts.start,
    end: opts.end,
    totalDistanceKm,
    elevMinM: Math.round(elevMinM * 10) / 10,
    elevMaxM: Math.round(elevMaxM * 10) / 10,
    elevGainM: Math.round(elevGainM * 10) / 10,
    elevDropM: Math.round(elevDropM * 10) / 10,
    maxPrecipMmH: Math.round(maxPrecipMmH * 10) / 10,
    maxRunoffMmH: Math.round(maxRunoffMmH * 100) / 100,
    maxSoilSatPct: Math.round(maxSoilSatPct * 10) / 10,
    maxDischargeM3s: maxDischargeM3s != null ? Math.round(maxDischargeM3s * 10) / 10 : null,
    minSlopeFos:
      minSlopeFos != null && Number.isFinite(minSlopeFos)
        ? Math.round(minSlopeFos * 100) / 100
        : null,
    stations,
  };
}

// ============================================================================
// What-If Storm Sandbox, Critical I-D Curve & Exposed Assets Impact Engine
// ============================================================================

export type StormSandboxSpec = {
  /** Precipitation intensity multiplier over the forecast horizon [T0, end] (0.4 .. 3.0) */
  precipMultiplier: number;
  /** Additive offset to antecedent / initial soil saturation in percentage points (-15 .. +30) */
  antecedentSatOffsetPct: number;
  /** Time shift of forecast precipitation pulse within [T0, end] in hours (-12 .. +12) */
  stormShiftHours: number;
  /** Automatically compare against the unperturbed original forecast */
  compareWithOriginal: boolean;
};

export const DEFAULT_STORM_SANDBOX: StormSandboxSpec = {
  precipMultiplier: 1.0,
  antecedentSatOffsetPct: 0,
  stormShiftHours: 0,
  compareWithOriginal: true,
};

export function isStormSandboxModified(spec: StormSandboxSpec): boolean {
  return (
    Math.abs(spec.precipMultiplier - 1.0) > 1e-3 ||
    Math.abs(spec.antecedentSatOffsetPct) > 0.25 ||
    Math.round(spec.stormShiftHours) !== 0
  );
}

/**
 * Infinite-slope Factor of Safety matching crates/colm-forecast/src/hazard.rs.
 */
export function computeInfiniteSlopeFos(macroSlopeDeg: number, soilSatPct: number): number {
  const betaDeg = clampNumber(6.0 + 5.5 * Math.max(0, macroSlopeDeg), 6.0, 42.0);
  const betaRad = (betaDeg * Math.PI) / 180;
  const phiRad = (30.0 * Math.PI) / 180;
  const sinBeta = Math.sin(betaRad);
  const cosBeta = Math.cos(betaRad);
  const tanBeta = Math.tan(betaRad);
  const mw = clampNumber(soilSatPct / 100, 0, 1);
  const cTerm = 0.22 / Math.max(0.05, sinBeta * cosBeta);
  const fTerm = (Math.tan(phiRad) / Math.max(0.05, tanBeta)) * (1 - 0.5 * mw);
  return Math.round(clampNumber(cTerm + fTerm, 0.4, 5.0) * 100) / 100;
}

const API_DECAY_HOURLY = Math.pow(0.85, 1 / 24);

function runoffCoeffFromSat(satPct: number): number {
  return clampNumber(0.08 + 0.62 * Math.pow(clampNumber(satPct / 100, 0, 1), 1.6), 0.05, 0.88);
}

function perturbHydroVectors(opts: {
  precipOrig: number[];
  runoffOrig: number[];
  satOrig: number[];
  scvOrig?: number[];
  apiOrig?: number[];
  t0Index: number;
  slopeDeg: number;
  includeFos: boolean;
  spec: StormSandboxSpec;
}): {
  precip: number[];
  cumPrecip: number[];
  api: number[];
  soilSat: number[];
  runoff: number[];
  slopeFos: number[];
} {
  const { precipOrig, runoffOrig, satOrig, scvOrig, apiOrig, t0Index, slopeDeg, includeFos, spec } =
    opts;
  const n = precipOrig.length;
  const t0 = clampNumber(t0Index, 0, Math.max(0, n - 1));
  const mult = clampNumber(spec.precipMultiplier, 0.25, 4.0);
  const satOffset = clampNumber(spec.antecedentSatOffsetPct, -25, 40);
  const shift = Math.round(clampNumber(spec.stormShiftHours, -12, 12));

  const precip = new Array<number>(n);
  const srcIndexMap = new Array<number>(n);
  const cumPrecip = new Array<number>(n);
  let cum = 0;

  for (let i = 0; i < n; i += 1) {
    if (i < t0) {
      srcIndexMap[i] = i;
      precip[i] = Math.max(0, precipOrig[i] ?? 0);
      cumPrecip[i] = 0;
    } else {
      const src = i - shift;
      const inForecast = src >= t0 && src < n;
      srcIndexMap[i] = inForecast ? src : -1;
      const pVal = inForecast ? Math.max(0, precipOrig[src] ?? 0) * mult : 0;
      precip[i] = Math.round(pVal * 1000) / 1000;
      cum += precip[i];
      cumPrecip[i] = Math.round(cum * 10) / 10;
    }
  }

  const api = new Array<number>(n);
  const soilSat = new Array<number>(n);
  const runoff = new Array<number>(n);
  const slopeFos = new Array<number>(n);

  let runApiBase = apiOrig?.[0] ?? (precipOrig[0] ?? 0) * 10;
  let runApiPert = runApiBase;

  for (let i = 0; i < n; i += 1) {
    const pOrig = Math.max(0, precipOrig[i] ?? 0);
    const pNew = precip[i];
    if (i > 0) {
      runApiBase = runApiBase * API_DECAY_HOURLY + pOrig;
      runApiPert = runApiPert * API_DECAY_HOURLY + pNew;
    }
    const baseApiRef = apiOrig?.[i] ?? runApiBase;
    const apiDelta = runApiPert - runApiBase;
    api[i] = Math.round(Math.max(0, baseApiRef + apiDelta) * 10) / 10;

    const sOrig = clampNumber(satOrig[i] ?? 45, 5, 99.5);
    const transitionRamp =
      i < t0 ? satOffset * ((i + 1) / Math.max(1, t0)) : satOffset * Math.pow(0.92, (i - t0) / 24);
    const stormSatDelta = (apiDelta / 65) * 82 * 0.68;
    const sNew = clampNumber(sOrig + transitionRamp + stormSatDelta, 5, 99.5);
    soilSat[i] = Math.round(sNew * 10) / 10;

    const rOrig = Math.max(0, runoffOrig[i] ?? 0);
    const baseFloorOrig = Math.min(rOrig, 0.04 + 0.12 * Math.pow(sOrig / 100, 1.8));
    const phiNew = runoffCoeffFromSat(sNew);
    const baseNew =
      baseFloorOrig * Math.pow(clampNumber(sNew / Math.max(10, sOrig), 0.4, 2.2), 1.2);

    const srcIdx = srcIndexMap[i];
    let stormNew = 0;
    if (srcIdx >= 0) {
      const pSrc = Math.max(0, precipOrig[srcIdx] ?? 0);
      const rSrc = Math.max(0, runoffOrig[srcIdx] ?? 0);
      const sSrc = clampNumber(satOrig[srcIdx] ?? sOrig, 5, 99.5);
      const baseSrc = Math.min(rSrc, 0.04 + 0.12 * Math.pow(sSrc / 100, 1.8));
      const stormSrc = Math.max(0, rSrc - baseSrc);
      const phiSrc = runoffCoeffFromSat(sSrc);
      if (pSrc > 0.05) {
        stormNew = stormSrc * (pNew / pSrc) * Math.pow(phiNew / Math.max(0.05, phiSrc), 0.85);
      } else if (pNew > 0.01) {
        stormNew = pNew * phiNew;
      }
    }
    const rNew = i < t0 ? baseNew + stormNew : Math.max(0, baseNew + stormNew);
    runoff[i] = Math.round(rNew * 10000) / 10000;

    if (includeFos) {
      // Slightly scale melt/snow wetness if SCV present under warmer/heavier storm rain
      const scv = scvOrig?.[i] ?? 0;
      const effSat = scv > 10 && pNew > 1 ? Math.min(99.5, sNew + 2.5) : sNew;
      slopeFos[i] = computeInfiniteSlopeFos(slopeDeg, effSat);
    }
  }

  return { precip, cumPrecip, api, soilSat, runoff, slopeFos };
}

function buildScenarioHazardsAndWindows(opts: {
  series: ForecastSeries;
  t0: number;
  regional?: RegionalSummary | null;
  en: boolean;
}): {
  hazards: HazardAssessment[];
  riskWindows: RiskWindow[];
  max24hMm: number;
  max1hMm: number;
  totalForecastMm: number;
  satPeakPct: number;
  runoffTotalMm: number;
  runoffPeakMmH: number;
  routedPeakM3s: number;
  minSlopeFos: number | null;
  drySpellH: number;
} {
  const { series, t0, regional } = opts;
  const n = series.time_iso.length;
  const precip = series.precip_mm_h;
  const runoff = series.colm_rnof_mm_h?.length ? series.colm_rnof_mm_h : series.runoff_proxy_mm_h;
  const sat = series.colm_soil_sat_pct?.length
    ? series.colm_soil_sat_pct
    : series.saturation_proxy_pct;
  const scv = series.colm_scv_mm ?? [];
  const temp = series.temp_c;
  const times = series.time_iso;

  let totalForecastMm = 0;
  let max1hMm = 0;
  let max1hIdx = t0;
  let satPeakPct = 0;
  let satPeakIdx = t0;
  let runoffTotalMm = 0;
  let runoffPeakMmH = 0;
  let routedPeakM3s = 0;
  let routedPeakIdx = t0;
  let minSlopeFos: number | null = null;
  let minFosIdx = t0;
  let curDry = 0;
  let drySpellH = 0;
  let dryPeakIdx = t0;

  for (let i = t0; i < n; i += 1) {
    const p = Math.max(0, precip[i] ?? 0);
    const r = Math.max(0, runoff[i] ?? 0);
    const s = Math.max(0, sat[i] ?? 0);
    const q = series.routed_discharge_m3s?.[i] ?? 0;
    const fos = series.min_slope_fos?.[i];

    totalForecastMm += p;
    runoffTotalMm += r;
    if (p > max1hMm) {
      max1hMm = p;
      max1hIdx = i;
    }
    if (s > satPeakPct) {
      satPeakPct = s;
      satPeakIdx = i;
    }
    if (r > runoffPeakMmH) runoffPeakMmH = r;
    if (q > routedPeakM3s) {
      routedPeakM3s = q;
      routedPeakIdx = i;
    }
    if (fos != null && Number.isFinite(fos) && (minSlopeFos == null || fos < minSlopeFos)) {
      minSlopeFos = fos;
      minFosIdx = i;
    }
    if (p < 0.1) {
      curDry += 1;
      if (curDry > drySpellH) {
        drySpellH = curDry;
        dryPeakIdx = i;
      }
    } else {
      curDry = 0;
    }
  }

  let max24hMm = 0;
  let max24hEndIdx = t0;
  for (let end = t0; end < n; end += 1) {
    const winStart = Math.max(t0, end - 23);
    let sum24 = 0;
    for (let k = winStart; k <= end; k += 1) sum24 += Math.max(0, precip[k] ?? 0);
    if (sum24 > max24hMm) {
      max24hMm = sum24;
      max24hEndIdx = end;
    }
  }

  if (regional?.cells.length) {
    for (const c of regional.cells) {
      if ((c.routed_discharge_peak_m3s ?? 0) > routedPeakM3s) {
        routedPeakM3s = c.routed_discharge_peak_m3s ?? routedPeakM3s;
      }
      if (c.slope_fos_min != null && (minSlopeFos == null || c.slope_fos_min < minSlopeFos)) {
        minSlopeFos = c.slope_fos_min;
      }
    }
  }

  const floodScore = clampNumber(
    Math.max(
      (max24hMm / 100) * 78,
      (max1hMm / 30) * 85,
      (runoffPeakMmH / 12) * 88,
      routedPeakM3s > 0 ? Math.min(98, Math.log10(1 + routedPeakM3s) * 28) : 0,
    ),
    0,
    100,
  );
  const floodLevel: RiskLevel =
    floodScore >= 70
      ? 'danger'
      : floodScore >= 45
        ? 'warning'
        : floodScore >= 22
          ? 'watch'
          : 'normal';

  const fosStress =
    minSlopeFos != null ? clampNumber(((2.0 - minSlopeFos) / 0.85) * 85, 0, 100) : 0;
  const landslideScore = clampNumber(
    Math.max(fosStress, Math.max(0, satPeakPct - 40) * 1.45 + Math.min(25, max24hMm * 0.25)),
    0,
    100,
  );
  const landslideLevel: RiskLevel =
    landslideScore >= 70
      ? 'danger'
      : landslideScore >= 45
        ? 'warning'
        : landslideScore >= 22
          ? 'watch'
          : 'normal';

  let maxScv = 0;
  let freezeThawCount = 0;
  for (let i = Math.max(t0, 1); i < n; i += 1) {
    maxScv = Math.max(maxScv, scv[i] ?? 0);
    if ((temp[i - 1] ?? 1) * (temp[i] ?? 1) <= 0 && temp[i - 1] !== temp[i]) {
      freezeThawCount += 1;
    }
  }
  const snowScore = clampNumber(
    (maxScv > 8 ? Math.min(60, maxScv * 0.8) : 0) + Math.min(35, freezeThawCount * 6),
    0,
    100,
  );
  const snowLevel: RiskLevel =
    snowScore >= 70 ? 'danger' : snowScore >= 45 ? 'warning' : snowScore >= 22 ? 'watch' : 'normal';

  const droughtScore = clampNumber((drySpellH / 120) * 75 + Math.max(0, 35 - satPeakPct), 0, 100);
  const droughtLevel: RiskLevel =
    droughtScore >= 70
      ? 'danger'
      : droughtScore >= 45
        ? 'warning'
        : droughtScore >= 22
          ? 'watch'
          : 'normal';

  const hazards: HazardAssessment[] = [
    {
      id: 'flood',
      level: floodLevel,
      score: Math.round(floodScore * 10) / 10,
      peak_value: Math.round(max24hMm * 10) / 10,
      unit: 'mm/24h',
      peak_time: times[max24hEndIdx] ?? times[max1hIdx] ?? null,
      detail_zh: `推演 24h 最大累计降雨 ${max24hMm.toFixed(1)} mm（1h 峰值 ${max1hMm.toFixed(1)} mm/h），CoLM 峰值产流 ${runoffPeakMmH.toFixed(2)} mm/h${routedPeakM3s > 0 ? `，河网汇流峰值 ${routedPeakM3s.toFixed(1)} m³/s` : ''}。`,
      detail_en: `Scenario peak 24h rainfall ${max24hMm.toFixed(1)} mm (max 1h ${max1hMm.toFixed(1)} mm/h), peak runoff ${runoffPeakMmH.toFixed(2)} mm/h${routedPeakM3s > 0 ? `, peak routed Q ${routedPeakM3s.toFixed(1)} m³/s` : ''}.`,
    },
    {
      id: 'landslide',
      level: landslideLevel,
      score: Math.round(landslideScore * 10) / 10,
      peak_value: Math.round((minSlopeFos ?? satPeakPct) * 100) / 100,
      unit: minSlopeFos != null ? 'FoS' : '%',
      peak_time: times[minSlopeFos != null ? minFosIdx : satPeakIdx] ?? null,
      detail_zh: `根区饱和度峰值 ${satPeakPct.toFixed(1)}%${minSlopeFos != null ? `，边坡最小稳定系数 FoS = ${minSlopeFos.toFixed(2)}` : ''}。`,
      detail_en: `Peak root-zone saturation ${satPeakPct.toFixed(1)}%${minSlopeFos != null ? `, minimum slope FoS = ${minSlopeFos.toFixed(2)}` : ''}.`,
    },
    {
      id: 'snowmelt',
      level: snowLevel,
      score: Math.round(snowScore * 10) / 10,
      peak_value: Math.round(maxScv * 10) / 10,
      unit: 'mm',
      peak_time: times[routedPeakIdx] ?? null,
      detail_zh: `积雪峰值 ${maxScv.toFixed(1)} mm，预报期 0℃ 冻融穿越 ${freezeThawCount} 次。`,
      detail_en: `Peak snow SWE ${maxScv.toFixed(1)} mm with ${freezeThawCount} freeze-thaw zero crossings.`,
    },
    {
      id: 'drought',
      level: droughtLevel,
      score: Math.round(droughtScore * 10) / 10,
      peak_value: drySpellH,
      unit: 'h',
      peak_time: times[dryPeakIdx] ?? null,
      detail_zh: `最长连续无雨 ${drySpellH} 小时，过程最高土壤饱和度 ${satPeakPct.toFixed(1)}%。`,
      detail_en: `Longest dry spell ${drySpellH}h; peak soil wetness ${satPeakPct.toFixed(1)}%.`,
    },
  ];

  // Detect contiguous elevated risk windows in [t0..n-1]
  const riskWindows: RiskWindow[] = [];
  let winStart: number | null = null;
  let winPeakScore = 0;
  let winPeakLevel: RiskLevel = 'normal';
  const rankMap: Record<RiskLevel, number> = { normal: 0, watch: 1, warning: 2, danger: 3 };

  const closeWindow = (endIdx: number) => {
    if (winStart == null) return;
    const hId: HazardId = floodScore >= landslideScore ? 'flood' : 'landslide';
    riskWindows.push({
      hazard_id: hId,
      level: winPeakLevel,
      start_time: times[winStart] ?? '',
      end_time: times[endIdx] ?? '',
      peak_value: Math.round(winPeakScore * 10) / 10,
      unit: 'idx',
      summary_zh: `${(times[winStart] ?? '').slice(5, 16).replace('T', ' ')} → ${(times[endIdx] ?? '').slice(5, 16).replace('T', ' ')} 推演超阈过程（峰值风险 ${winPeakScore.toFixed(0)}/100）`,
      summary_en: `${(times[winStart] ?? '').slice(5, 16).replace('T', ' ')} -> ${(times[endIdx] ?? '').slice(5, 16).replace('T', ' ')} scenario exceedance (peak ${winPeakScore.toFixed(0)}/100)`,
    });
    winStart = null;
    winPeakScore = 0;
    winPeakLevel = 'normal';
  };

  for (let i = t0; i < n; i += 1) {
    const st = stepRiskFromState(
      precip[i] ?? 0,
      runoff[i] ?? 0,
      sat[i] ?? 0,
      series.min_slope_fos?.[i] ?? null,
      scv[i] ?? 0,
    );
    if (st.level !== 'normal') {
      if (winStart == null) winStart = i;
      if (st.score > winPeakScore) winPeakScore = st.score;
      if (rankMap[st.level] > rankMap[winPeakLevel]) winPeakLevel = st.level;
    } else if (winStart != null) {
      closeWindow(i - 1);
    }
  }
  if (winStart != null) closeWindow(n - 1);

  return {
    hazards,
    riskWindows: riskWindows.slice(0, 8),
    max24hMm: Math.round(max24hMm * 10) / 10,
    max1hMm: Math.round(max1hMm * 100) / 100,
    totalForecastMm: Math.round(totalForecastMm * 10) / 10,
    satPeakPct: Math.round(satPeakPct * 10) / 10,
    runoffTotalMm: Math.round(runoffTotalMm * 100) / 100,
    runoffPeakMmH: Math.round(runoffPeakMmH * 1000) / 1000,
    routedPeakM3s: Math.round(routedPeakM3s * 10) / 10,
    minSlopeFos: minSlopeFos != null ? Math.round(minSlopeFos * 100) / 100 : null,
    drySpellH,
  };
}

/**
 * Dynamically re-evaluate hydrology, GridRiverLakeFlow channel routing, infinite-slope FoS,
 * and hazard assessments under a user-defined What-If Storm Sandbox scenario.
 * Returns the exact original report reference when unmodified.
 */
export function applyStormSandboxScenario(
  report: ForecastReport,
  spec: StormSandboxSpec,
  en = false,
): ForecastReport {
  if (!isStormSandboxModified(spec)) return report;

  const baseSeries = report.series;
  const n = baseSeries.time_iso.length;
  const t0 = clampNumber(report.summary.t0_index ?? 0, 0, Math.max(0, n - 1));
  const baseRunoff = baseSeries.colm_rnof_mm_h?.length
    ? baseSeries.colm_rnof_mm_h
    : baseSeries.runoff_proxy_mm_h;
  const baseSat = baseSeries.colm_soil_sat_pct?.length
    ? baseSeries.colm_soil_sat_pct
    : baseSeries.saturation_proxy_pct;

  const meanSlopeDeg = report.regional?.cells.length
    ? report.regional.cells.reduce((acc, c) => acc + (c.slope_deg ?? 1.5), 0) /
      report.regional.cells.length
    : 2.2;
  const includeDomainFos =
    Boolean(baseSeries.min_slope_fos?.length) || Boolean(report.regional?.hydro_coupled);

  const dom = perturbHydroVectors({
    precipOrig: baseSeries.precip_mm_h,
    runoffOrig: baseRunoff,
    satOrig: baseSat,
    scvOrig: baseSeries.colm_scv_mm,
    apiOrig: baseSeries.api_mm,
    t0Index: t0,
    slopeDeg: meanSlopeDeg,
    includeFos: includeDomainFos,
    spec,
  });

  // Update regional cells + GridRiverLakeFlow discharge routing if present
  let nextRegional: RegionalSummary | null | undefined = report.regional;
  const domainRoutedHourly = new Array<number>(n).fill(0);
  const domainMinFosHourly = new Array<number>(n).fill(5.0);
  let hasRegionalFos = false;

  if (report.regional && report.regional.cells.length > 0) {
    const reg = report.regional;
    const cellAreaKm2 =
      reg.area_km2 > 0 && reg.active_cells > 0
        ? reg.area_km2 / reg.active_cells
        : Math.max(1, reg.step_deg * 111 * reg.step_deg * 111 * 0.85);
    const cellAreaM2 = cellAreaKm2 * 1e6;

    type CellWork = {
      orig: RegionalCellSummary;
      key: string;
      precip: number[];
      cumPrecip: number[];
      api: number[];
      soilSat: number[];
      runoff: number[];
      slopeFos: number[];
      qRouted: number[];
    };

    const byKey = new Map<string, CellWork>();
    const works: CellWork[] = reg.cells.map((cell) => {
      const cs = cell.cell_series;
      const cPrecip = cs?.precip_mm_h?.length ? cs.precip_mm_h : baseSeries.precip_mm_h;
      const cRunoff = cs?.runoff_mm_h?.length ? cs.runoff_mm_h : baseRunoff;
      const cSat = cs?.soil_sat_pct?.length ? cs.soil_sat_pct : baseSat;
      const cIncludeFos =
        Boolean(cs?.slope_fos?.length) || cell.slope_fos_min != null || Boolean(reg.hydro_coupled);
      const vec = perturbHydroVectors({
        precipOrig: cPrecip,
        runoffOrig: cRunoff,
        satOrig: cSat,
        scvOrig: cs?.colm_scv_mm ?? baseSeries.colm_scv_mm,
        apiOrig: cs?.api_mm ?? baseSeries.api_mm,
        t0Index: t0,
        slopeDeg: cell.slope_deg ?? 1.5,
        includeFos: cIncludeFos,
        spec,
      });
      if (vec.slopeFos.length > 0) hasRegionalFos = true;
      const w: CellWork = {
        orig: cell,
        key: `${cell.iy},${cell.ix}`,
        precip: vec.precip,
        cumPrecip: vec.cumPrecip,
        api: vec.api,
        soilSat: vec.soilSat,
        runoff: vec.runoff,
        slopeFos: vec.slopeFos,
        qRouted: new Array<number>(n).fill(0),
      };
      byKey.set(w.key, w);
      return w;
    });

    // Topological river network routing ordered by upstream drainage area (headwaters first)
    const topoOrder = [...works].sort(
      (a, b) => (a.orig.drainage_area_km2 ?? 0) - (b.orig.drainage_area_km2 ?? 0),
    );
    const upstreamMap = new Map<string, CellWork[]>();
    for (const w of works) {
      const dIy = w.orig.flow_to_iy;
      const dIx = w.orig.flow_to_ix;
      if (dIy != null && dIx != null) {
        const dstKey = `${dIy},${dIx}`;
        if (dstKey !== w.key && byKey.has(dstKey)) {
          const arr = upstreamMap.get(dstKey) ?? [];
          arr.push(w);
          upstreamMap.set(dstKey, arr);
        }
      }
    }

    // Calibrate gain once against existing routed Q peak so 1.0x magnitude aligns cleanly
    const routeArray = (getR: (w: CellWork, idx: number) => number): Map<string, number[]> => {
      const outMap = new Map<string, number[]>();
      const reachLenM = Math.max(800, reg.step_deg * 111000);
      for (const w of topoOrder) {
        const upstreams = upstreamMap.get(w.key) ?? [];
        const slopeDeg = w.orig.slope_deg ?? 1.5;
        const reachSlope = Math.max(0.001, Math.tan((slopeDeg * Math.PI) / 180) * 0.25);
        const celerity = clampNumber(0.75 + 2.2 * Math.pow(reachSlope, 0.35), 0.5, 4.5);
        const lagK = Math.max(180, reachLenM / celerity);
        const alpha = Math.exp(-3600 / lagK);
        const qArr = new Array<number>(n).fill(0);
        let prevQ = 0;
        for (let h = 0; h < n; h += 1) {
          const rMmH = Math.max(0, getR(w, h));
          const qLocal = (rMmH / 3600000) * cellAreaM2;
          let qUp = 0;
          for (const u of upstreams) {
            qUp += outMap.get(u.key)?.[h] ?? 0;
          }
          const qIn = qLocal + qUp;
          const qOut = h === 0 ? qIn * 0.85 : alpha * prevQ + (1 - alpha) * qIn;
          qArr[h] = qOut;
          prevQ = qOut;
        }
        outMap.set(w.key, qArr);
      }
      return outMap;
    };

    const origRoutedPeakReported = works.reduce(
      (mx, w) => Math.max(mx, w.orig.routed_discharge_peak_m3s ?? 0),
      0,
    );
    const hasRoutedField =
      Boolean(reg.hydro_coupled) ||
      origRoutedPeakReported > 0 ||
      works.some((w) => (w.orig.cell_series?.routed_discharge_m3s?.length ?? 0) > 0);

    if (hasRoutedField) {
      let domainGain = 1.0;
      if (origRoutedPeakReported > 0.5) {
        const simBase = routeArray((w, h) => {
          const cs = w.orig.cell_series;
          return (cs?.runoff_mm_h?.length ? cs.runoff_mm_h : baseRunoff)[h] ?? 0;
        });
        let simBasePeak = 0;
        for (const arr of simBase.values()) {
          for (const v of arr) if (v > simBasePeak) simBasePeak = v;
        }
        if (simBasePeak > 0.2) {
          domainGain = clampNumber(origRoutedPeakReported / simBasePeak, 0.5, 2.5);
        }
      }
      const simPert = routeArray((w, h) => w.runoff[h] ?? 0);
      for (const w of works) {
        const arr = simPert.get(w.key) ?? [];
        w.qRouted = arr.map((v) => Math.round(v * domainGain * 100) / 100);
        for (let h = 0; h < n; h += 1) {
          if (w.qRouted[h] > domainRoutedHourly[h]) domainRoutedHourly[h] = w.qRouted[h];
        }
      }
    }

    if (hasRegionalFos) {
      for (let h = 0; h < n; h += 1) {
        let minF = 5.0;
        for (const w of works) {
          const f = w.slopeFos[h];
          if (f != null && f < minF) minF = f;
        }
        domainMinFosHourly[h] = minF;
      }
    }

    let atRiskCells = 0;
    let hotspot = works[0].orig;
    let outletQPeak = 0;
    let regMinFos: number | null = null;

    const updatedCells: RegionalCellSummary[] = works.map((w) => {
      const c = w.orig;
      let cellPrecipTotal = 0;
      let cellMax1h = 0;
      let cellRunoffTotal = 0;
      let cellRunoffPeak = 0;
      let cellSatPeak = 0;
      let cellQPeak = 0;
      let cellFosMin: number | null = w.slopeFos.length ? 5.0 : null;
      let peakRiskScore = 0;

      for (let h = t0; h < n; h += 1) {
        const p = w.precip[h] ?? 0;
        const r = w.runoff[h] ?? 0;
        const s = w.soilSat[h] ?? 0;
        const q = hasRoutedField ? (w.qRouted[h] ?? 0) : 0;
        const fos = w.slopeFos[h] ?? null;
        cellPrecipTotal += p;
        cellRunoffTotal += r;
        if (p > cellMax1h) cellMax1h = p;
        if (r > cellRunoffPeak) cellRunoffPeak = r;
        if (s > cellSatPeak) cellSatPeak = s;
        if (q > cellQPeak) cellQPeak = q;
        if (fos != null && cellFosMin != null && fos < cellFosMin) cellFosMin = fos;
        const st = stepRiskFromState(p, r, s, fos, c.colm_scv_peak_mm);
        if (st.score > peakRiskScore) peakRiskScore = st.score;
      }

      const floodCellScore =
        Math.round(
          clampNumber(
            Math.max(
              (cellMax1h / 25) * 78,
              (cellRunoffPeak / 10) * 85,
              cellQPeak > 0 ? Math.min(96, Math.log10(1 + cellQPeak) * 28) : 0,
            ),
            0,
            100,
          ) * 10,
        ) / 10;
      const landCellScore =
        Math.round(
          clampNumber(
            Math.max(
              cellFosMin != null ? ((2.0 - cellFosMin) / 0.85) * 85 : 0,
              Math.max(0, cellSatPeak - 42) * 1.4,
            ),
            0,
            100,
          ) * 10,
        ) / 10;
      const overallScore =
        Math.round(
          Math.max(
            peakRiskScore,
            floodCellScore,
            landCellScore,
            c.snowmelt_score,
            c.drought_score,
          ) * 10,
        ) / 10;
      const overallLevel: RiskLevel =
        overallScore >= 70
          ? 'danger'
          : overallScore >= 45
            ? 'warning'
            : overallScore >= 22
              ? 'watch'
              : 'normal';

      if (overallLevel !== 'normal') atRiskCells += 1;
      if (cellQPeak > outletQPeak) outletQPeak = cellQPeak;
      if (cellFosMin != null && (regMinFos == null || cellFosMin < regMinFos)) {
        regMinFos = cellFosMin;
      }

      const nextCs: RegionalCellSeries | null = c.cell_series
        ? {
            ...c.cell_series,
            precip_mm_h: w.precip,
            runoff_mm_h: w.runoff,
            colm_rsur_mm_h: w.runoff.map((v) => Math.round(v * 0.72 * 10000) / 10000),
            colm_rsub_mm_h: w.runoff.map((v) => Math.round(v * 0.28 * 10000) / 10000),
            soil_sat_pct: w.soilSat,
            api_mm: w.api,
            routed_discharge_m3s: hasRoutedField ? w.qRouted : c.cell_series.routed_discharge_m3s,
            slope_fos: w.slopeFos.length ? w.slopeFos : c.cell_series.slope_fos,
          }
        : null;

      const updated: RegionalCellSummary = {
        ...c,
        forecast_precip_total_mm: Math.round(cellPrecipTotal * 10) / 10,
        max_precip_1h_mm: Math.round(cellMax1h * 100) / 100,
        colm_runoff_total_mm: Math.round(cellRunoffTotal * 100) / 100,
        colm_runoff_peak_mm_h: Math.round(cellRunoffPeak * 1000) / 1000,
        soil_sat_peak_pct: Math.round(cellSatPeak * 10) / 10,
        routed_discharge_peak_m3s: hasRoutedField
          ? Math.round(cellQPeak * 10) / 10
          : c.routed_discharge_peak_m3s,
        slope_fos_min: cellFosMin != null ? Math.round(cellFosMin * 100) / 100 : c.slope_fos_min,
        flood_score: floodCellScore,
        landslide_score: landCellScore,
        overall_score: overallScore,
        overall_level: overallLevel,
        cell_series: nextCs,
      };
      if (updated.overall_score > hotspot.overall_score || works[0].orig === hotspot) {
        if (updated.overall_score >= hotspot.overall_score) hotspot = updated;
      }
      return updated;
    });

    hotspot =
      [...updatedCells].sort((a, b) => compareRegionalCells(a, b, 'overall_score'))[0] ??
      updatedCells[0];

    nextRegional = {
      ...reg,
      area_at_risk_pct:
        updatedCells.length > 0
          ? Math.round((atRiskCells / updatedCells.length) * 1000) / 10
          : reg.area_at_risk_pct,
      hotspot_lat: hotspot.lat,
      hotspot_lon: hotspot.lon,
      hotspot_level: hotspot.overall_level,
      hotspot_score: hotspot.overall_score,
      outlet_discharge_peak_m3s: hasRoutedField
        ? Math.round(outletQPeak * 10) / 10
        : reg.outlet_discharge_peak_m3s,
      min_slope_fos: regMinFos != null ? Math.round(regMinFos * 100) / 100 : reg.min_slope_fos,
      cells: updatedCells,
    };
  }

  const nextSeries: ForecastSeries = {
    ...baseSeries,
    precip_mm_h: dom.precip,
    forecast_cum_precip_mm: dom.cumPrecip,
    api_mm: dom.api,
    saturation_proxy_pct: dom.soilSat,
    runoff_proxy_mm_h: dom.runoff,
    colm_rnof_mm_h: baseSeries.colm_rnof_mm_h?.length ? dom.runoff : [],
    colm_rsur_mm_h: baseSeries.colm_rsur_mm_h?.length
      ? dom.runoff.map((v) => Math.round(v * 0.72 * 10000) / 10000)
      : [],
    colm_soil_sat_pct: baseSeries.colm_soil_sat_pct?.length ? dom.soilSat : [],
    routed_discharge_m3s:
      nextRegional && domainRoutedHourly.some((v) => v > 0)
        ? domainRoutedHourly
        : baseSeries.routed_discharge_m3s,
    min_slope_fos: hasRegionalFos
      ? domainMinFosHourly
      : dom.slopeFos.length
        ? dom.slopeFos
        : baseSeries.min_slope_fos,
  };

  const diag = buildScenarioHazardsAndWindows({
    series: nextSeries,
    t0,
    regional: nextRegional,
    en,
  });

  const apiPeak = dom.api.slice(t0).reduce((mx, v) => Math.max(mx, v), 0);

  let nextHydroEnsemble: HydroEnsembleSpread | null | undefined = report.hydro_ensemble;
  if (report.hydro_ensemble) {
    const baseHydroEns = report.hydro_ensemble;
    const mult = clampNumber(spec.precipMultiplier, 0.25, 4.0);
    const satOffset = clampNumber(spec.antecedentSatOffsetPct, -25, 40);
    const shift = Math.round(clampNumber(spec.stormShiftHours, -12, 12));
    const baseRunoffPeak = Math.max(
      report.summary.colm_runoff_peak_mm_h ?? 0,
      baseRunoff.slice(t0).reduce((mx, v) => Math.max(mx, v ?? 0), 0),
    );
    const runoffGain =
      baseRunoffPeak > 1e-4 ? clampNumber(diag.runoffPeakMmH / baseRunoffPeak, 0.2, 6.0) : mult;
    const baseQPeak = report.summary.routed_discharge_peak_m3s ?? 0;
    const qGain =
      baseQPeak > 1e-4 && diag.routedPeakM3s > 0
        ? clampNumber(diag.routedPeakM3s / baseQPeak, 0.2, 6.0)
        : runoffGain;
    const fosDelta =
      diag.minSlopeFos != null && report.summary.min_slope_fos != null
        ? diag.minSlopeFos - report.summary.min_slope_fos
        : 0;

    const shiftScaleNullable = (
      arr: Array<number | null>,
      gain: number,
      decimals: number,
    ): Array<number | null> => {
      if (!arr.length) return [];
      const factor = 10 ** decimals;
      return arr.map((_, i) => {
        if (i < t0) return arr[i];
        const src = i - shift;
        if (src < t0 || src >= arr.length) return 0;
        const v = arr[src];
        return v == null ? null : Math.round(Math.max(0, v * gain) * factor) / factor;
      });
    };

    const nextMembers: HydroEnsembleMemberSummary[] = baseHydroEns.members.map((m) => {
      const nextScore = Math.round(
        clampNumber(
          m.overall_risk_score * clampNumber(0.55 + 0.45 * runoffGain, 0.35, 2.2),
          0,
          100,
        ),
      );
      const nextLevel: RiskLevel =
        nextScore >= 75
          ? 'danger'
          : nextScore >= 50
            ? 'warning'
            : nextScore >= 25
              ? 'watch'
              : 'normal';
      return {
        ...m,
        forecast_precip_total_mm: Math.round(m.forecast_precip_total_mm * mult * 10) / 10,
        peak_runoff_mm_h: Math.round(m.peak_runoff_mm_h * runoffGain * 1000) / 1000,
        peak_discharge_m3s:
          m.peak_discharge_m3s != null
            ? Math.round(m.peak_discharge_m3s * qGain * 100) / 100
            : null,
        peak_soil_sat_pct:
          Math.round(
            clampNumber(m.peak_soil_sat_pct + satOffset * 0.65 + (mult - 1) * 12, 0, 100) * 10,
          ) / 10,
        min_slope_fos:
          m.min_slope_fos != null
            ? Math.round(clampNumber(m.min_slope_fos + fosDelta, 0.4, 5.0) * 100) / 100
            : null,
        overall_risk_score: nextScore,
        overall_risk_level: nextLevel,
      };
    });

    const totalW = nextMembers.reduce((acc, m) => acc + Math.max(0, m.weight), 0);
    const probWarn =
      totalW > 0
        ? Math.round(
            (nextMembers.reduce(
              (acc, m) =>
                acc +
                (m.overall_risk_level === 'warning' || m.overall_risk_level === 'danger'
                  ? Math.max(0, m.weight)
                  : 0),
              0,
            ) /
              totalW) *
              1000,
          ) / 10
        : baseHydroEns.prob_warning_or_higher_pct;
    const probDanger =
      totalW > 0
        ? Math.round(
            (nextMembers.reduce(
              (acc, m) => acc + (m.overall_risk_level === 'danger' ? Math.max(0, m.weight) : 0),
              0,
            ) /
              totalW) *
              1000,
          ) / 10
        : baseHydroEns.prob_danger_pct;

    nextHydroEnsemble = {
      ...baseHydroEns,
      discharge_p10_m3s: shiftScaleNullable(baseHydroEns.discharge_p10_m3s, qGain, 3),
      discharge_p50_m3s: shiftScaleNullable(baseHydroEns.discharge_p50_m3s, qGain, 3),
      discharge_p90_m3s: shiftScaleNullable(baseHydroEns.discharge_p90_m3s, qGain, 3),
      runoff_p10_mm_h: shiftScaleNullable(baseHydroEns.runoff_p10_mm_h, runoffGain, 3),
      runoff_p50_mm_h: shiftScaleNullable(baseHydroEns.runoff_p50_mm_h, runoffGain, 3),
      runoff_p90_mm_h: shiftScaleNullable(baseHydroEns.runoff_p90_mm_h, runoffGain, 3),
      peak_discharge_quantiles_m3s: baseHydroEns.peak_discharge_quantiles_m3s
        ? ([
            Math.round(baseHydroEns.peak_discharge_quantiles_m3s[0] * qGain * 1000) / 1000,
            Math.round(baseHydroEns.peak_discharge_quantiles_m3s[1] * qGain * 1000) / 1000,
            Math.round(baseHydroEns.peak_discharge_quantiles_m3s[2] * qGain * 1000) / 1000,
          ] as [number, number, number])
        : null,
      min_fos_quantiles: baseHydroEns.min_fos_quantiles
        ? ([
            Math.round(clampNumber(baseHydroEns.min_fos_quantiles[0] + fosDelta, 0.4, 5.0) * 100) /
              100,
            Math.round(clampNumber(baseHydroEns.min_fos_quantiles[1] + fosDelta, 0.4, 5.0) * 100) /
              100,
            Math.round(clampNumber(baseHydroEns.min_fos_quantiles[2] + fosDelta, 0.4, 5.0) * 100) /
              100,
          ] as [number, number, number])
        : null,
      prob_warning_or_higher_pct: probWarn,
      prob_danger_pct: probDanger,
      members: nextMembers,
    };
  }

  return {
    ...report,
    series: nextSeries,
    regional: nextRegional,
    hydro_ensemble: nextHydroEnsemble,
    hazards: diag.hazards,
    risk_windows: diag.riskWindows,
    summary: {
      ...report.summary,
      forecast_precip_total_mm: diag.totalForecastMm,
      max_precip_24h_mm: diag.max24hMm,
      max_precip_1h_mm: diag.max1hMm,
      api_at_t0_mm: dom.api[t0] ?? report.summary.api_at_t0_mm,
      api_peak_forecast_mm: Math.round(apiPeak * 10) / 10,
      saturation_peak_pct: diag.satPeakPct,
      max_dry_spell_hours: diag.drySpellH,
      colm_runoff_total_mm: diag.runoffTotalMm,
      colm_runoff_peak_mm_h: diag.runoffPeakMmH,
      colm_soil_sat_peak_pct: diag.satPeakPct,
      routed_discharge_peak_m3s:
        diag.routedPeakM3s > 0 ? diag.routedPeakM3s : report.summary.routed_discharge_peak_m3s,
      min_slope_fos: diag.minSlopeFos ?? report.summary.min_slope_fos,
    },
  };
}

// ============================================================================
// Landslide & Flash-Flood Critical Rainfall I-D Threshold Curve
// ============================================================================

export type CriticalIdPoint = {
  durationH: number;
  maxIntensityMmH: number;
  cumRainMm: number;
  peakEndIso: string | null;
  baselineIntensityMmH: number | null;
  watchThreshMmH: number;
  warnThreshMmH: number;
  dangerThreshMmH: number;
  exceedLevel: RiskLevel;
  warnRatio: number;
};

export type CriticalRainfallIdAnalysis = {
  targetLabelZh: string;
  targetLabelEn: string;
  slopeDeg: number;
  antecedentSatPct: number;
  wetnessFactor: number;
  slopeFactor: number;
  points: CriticalIdPoint[];
  maxWarningRatio: number;
  worstLevel: RiskLevel;
  shortestExceedDurationH: number | null;
};

const ID_DURATIONS_H = [1, 2, 3, 6, 12, 24, 48, 72];

export function computeCriticalRainfallIdAnalysis(opts: {
  report: ForecastReport;
  selectedCell?: RegionalCellSummary | null;
  baselineReport?: ForecastReport | null;
  en?: boolean;
}): CriticalRainfallIdAnalysis {
  const { report, selectedCell, baselineReport } = opts;
  const spot = selectedCell ? buildCellSpotSeries(report, selectedCell) : report.series;
  const n = spot.time_iso.length;
  const t0 = clampNumber(report.summary.t0_index ?? 0, 0, Math.max(0, n - 1));
  const forecastLen = Math.max(1, n - t0);

  const satSeries = spot.colm_soil_sat_pct?.length
    ? spot.colm_soil_sat_pct
    : spot.saturation_proxy_pct;
  const satAtT0 = clampNumber(satSeries[t0] ?? report.summary.saturation_peak_pct ?? 50, 10, 99);
  const slopeDeg =
    selectedCell?.slope_deg ??
    (report.regional?.cells.length
      ? report.regional.cells.reduce((acc, c) => acc + (c.slope_deg ?? 1.8), 0) /
        report.regional.cells.length
      : 2.2);

  // Terrain- & soil-wetness-adjusted Caine / Guzzetti I-D power law envelope
  const wetnessFactor = clampNumber(1.38 - (satAtT0 / 100) * 0.72, 0.58, 1.35);
  const slopeFactor = clampNumber(1.22 - Math.min(slopeDeg, 12) * 0.045, 0.68, 1.25);
  const envScale = wetnessFactor * slopeFactor;

  let baseSpot: ForecastSeries | null = null;
  let baseT0 = 0;
  if (baselineReport) {
    const baseCell = selectedCell ? matchComparisonCell(selectedCell, baselineReport) : null;
    baseSpot = baseCell ? buildCellSpotSeries(baselineReport, baseCell) : baselineReport.series;
    baseT0 = clampNumber(
      baselineReport.summary.t0_index ?? 0,
      0,
      Math.max(0, baseSpot.time_iso.length - 1),
    );
  }

  const durations = ID_DURATIONS_H.filter((d) => d <= Math.max(24, forecastLen));
  const rankMap: Record<RiskLevel, number> = { normal: 0, watch: 1, warning: 2, danger: 3 };
  let maxWarningRatio = 0;
  let worstLevel: RiskLevel = 'normal';
  let shortestExceedDurationH: number | null = null;

  const scanMaxWindow = (arr: number[], startIdx: number, endLimit: number, d: number) => {
    const w = Math.min(d, Math.max(1, endLimit - startIdx));
    let bestSum = 0;
    let bestEnd = startIdx;
    let curSum = 0;
    for (let i = startIdx; i < endLimit; i += 1) {
      curSum += Math.max(0, arr[i] ?? 0);
      if (i - startIdx >= w) curSum -= Math.max(0, arr[i - w] ?? 0);
      if (i - startIdx + 1 >= w && curSum > bestSum) {
        bestSum = curSum;
        bestEnd = i;
      }
    }
    return {
      intensity: bestSum / d,
      cumRain: bestSum,
      endIdx: bestEnd,
    };
  };

  const points: CriticalIdPoint[] = durations.map((d) => {
    const cur = scanMaxWindow(spot.precip_mm_h, t0, n, d);
    const base = baseSpot
      ? scanMaxWindow(baseSpot.precip_mm_h, baseT0, baseSpot.time_iso.length, d)
      : null;

    const watchThresh = Math.round(8.5 * envScale * Math.pow(d, -0.52) * 100) / 100;
    const warnThresh = Math.round(14.5 * envScale * Math.pow(d, -0.54) * 100) / 100;
    const dangerThresh = Math.round(22.0 * envScale * Math.pow(d, -0.55) * 100) / 100;
    const intensity = Math.round(cur.intensity * 100) / 100;
    const warnRatio = Math.round((intensity / Math.max(0.1, warnThresh)) * 100) / 100;

    const exceedLevel: RiskLevel =
      intensity >= dangerThresh
        ? 'danger'
        : intensity >= warnThresh
          ? 'warning'
          : intensity >= watchThresh
            ? 'watch'
            : 'normal';

    if (warnRatio > maxWarningRatio) maxWarningRatio = warnRatio;
    if (rankMap[exceedLevel] > rankMap[worstLevel]) worstLevel = exceedLevel;
    if (
      shortestExceedDurationH == null &&
      (exceedLevel === 'warning' || exceedLevel === 'danger')
    ) {
      shortestExceedDurationH = d;
    }

    return {
      durationH: d,
      maxIntensityMmH: intensity,
      cumRainMm: Math.round(cur.cumRain * 10) / 10,
      peakEndIso: spot.time_iso[cur.endIdx] ?? null,
      baselineIntensityMmH: base ? Math.round(base.intensity * 100) / 100 : null,
      watchThreshMmH: watchThresh,
      warnThreshMmH: warnThresh,
      dangerThreshMmH: dangerThresh,
      exceedLevel,
      warnRatio,
    };
  });

  const targetLabelZh = selectedCell
    ? `格点 (${selectedCell.iy},${selectedCell.ix}) ${selectedCell.lat.toFixed(2)}°N, ${selectedCell.lon.toFixed(2)}°E`
    : `${report.site_name}（全域均值）`;
  const targetLabelEn = selectedCell
    ? `Cell (${selectedCell.iy},${selectedCell.ix}) ${selectedCell.lat.toFixed(2)}°, ${selectedCell.lon.toFixed(2)}°`
    : `${report.site_name} (Domain Mean)`;

  return {
    targetLabelZh,
    targetLabelEn,
    slopeDeg: Math.round(slopeDeg * 10) / 10,
    antecedentSatPct: Math.round(satAtT0 * 10) / 10,
    wetnessFactor: Math.round(wetnessFactor * 100) / 100,
    slopeFactor: Math.round(slopeFactor * 100) / 100,
    points,
    maxWarningRatio: Math.round(maxWarningRatio * 100) / 100,
    worstLevel,
    shortestExceedDurationH,
  };
}

export function formatCriticalIdCsv(analysis: CriticalRainfallIdAnalysis): string {
  const header = [
    'duration_h',
    'max_intensity_mm_h',
    'cum_rain_mm',
    'baseline_intensity_mm_h',
    'watch_thresh_mm_h',
    'warn_thresh_mm_h',
    'danger_thresh_mm_h',
    'warn_ratio',
    'exceed_level',
    'peak_end_iso',
  ].join(',');
  const rows = analysis.points.map((p) =>
    [
      p.durationH,
      p.maxIntensityMmH.toFixed(2),
      p.cumRainMm.toFixed(1),
      p.baselineIntensityMmH != null ? p.baselineIntensityMmH.toFixed(2) : '',
      p.watchThreshMmH.toFixed(2),
      p.warnThreshMmH.toFixed(2),
      p.dangerThreshMmH.toFixed(2),
      p.warnRatio.toFixed(2),
      p.exceedLevel,
      p.peakEndIso ?? '',
    ].join(','),
  );
  return `${header}\n${rows.join('\n')}\n`;
}

// ============================================================================
// Exposed Assets Inventory & Impact / Risk Arrival Lead-Time Engine
// ============================================================================

export type ExposureCategory = 'settlement' | 'reservoir' | 'bridge' | 'school' | 'hydropower';

export type ForecastExposurePoint = {
  id: string;
  name: string;
  category: ExposureCategory | string;
  lat: number;
  lon: number;
  population: number;
  warnDischargeM3s: number;
  warnFos: number;
  warnPrecipMmH: number;
  note?: string | null;
};

export type ExposureImpactAssessment = {
  exposure: ForecastExposurePoint;
  nearestCell: RegionalCellSummary | null;
  distanceKm: number;
  peakLevel: RiskLevel;
  peakScore: number;
  firstWatchLeadH: number | null;
  firstWarningLeadH: number | null;
  firstDangerLeadH: number | null;
  firstExceedIso: string | null;
  peakLeadH: number | null;
  peakTimeIso: string | null;
  peakDischargeM3s: number | null;
  minSlopeFos: number | null;
  peakPrecip1hMmH: number;
  peakSoilSatPct: number;
  triggerType: 'discharge' | 'slope' | 'precip' | 'none';
  arrivalSummaryZh: string;
  arrivalSummaryEn: string;
};

export function exposureCategoryMeta(
  category: string,
  en = false,
): {
  icon: string;
  label: string;
  defaultWarnQ: number;
  defaultWarnFos: number;
  defaultWarnP: number;
} {
  switch (category.trim().toLowerCase()) {
    case 'reservoir':
      return {
        icon: '💧',
        label: en ? 'Reservoir' : '水库大坝',
        defaultWarnQ: 240,
        defaultWarnFos: 1.38,
        defaultWarnP: 20,
      };
    case 'bridge':
      return {
        icon: '🌉',
        label: en ? 'Bridge / Road' : '桥梁干线',
        defaultWarnQ: 160,
        defaultWarnFos: 1.42,
        defaultWarnP: 18,
      };
    case 'school':
      return {
        icon: '🏫',
        label: en ? 'School / Clinic' : '学校医院',
        defaultWarnQ: 85,
        defaultWarnFos: 1.45,
        defaultWarnP: 12,
      };
    case 'hydropower':
      return {
        icon: '⚡',
        label: en ? 'Hydropower / Levee' : '电站堤防',
        defaultWarnQ: 200,
        defaultWarnFos: 1.38,
        defaultWarnP: 18,
      };
    case 'settlement':
    default:
      return {
        icon: '🏘',
        label: en ? 'Settlement' : '重点村镇',
        defaultWarnQ: 110,
        defaultWarnFos: 1.35,
        defaultWarnP: 15,
      };
  }
}

export function buildDefaultBasinExposures(
  report: ForecastReport,
  en = false,
): ForecastExposurePoint[] {
  const reg = report.regional;
  const cells = reg?.cells ?? [];
  const prefix =
    report.site_name.replace(/[^a-zA-Z0-9\u4e00-\u9fa5_-]+/g, '').slice(0, 12) || 'Site';

  if (cells.length === 0) {
    return [
      {
        id: `exp_${Date.now()}_town`,
        name: en ? `${prefix} Core Settlement` : `${prefix}核心村镇`,
        category: 'settlement',
        lat: Number(report.latitude.toFixed(4)),
        lon: Number(report.longitude.toFixed(4)),
        population: 2400,
        warnDischargeM3s: 90,
        warnFos: 1.35,
        warnPrecipMmH: 12,
        note: en ? 'Core station settlement' : '预报中心重点村镇承灾点',
      },
      {
        id: `exp_${Date.now()}_bridge`,
        name: en ? `${prefix} Valley Bridge` : `${prefix}下游干线桥`,
        category: 'bridge',
        lat: Number((report.latitude - 0.03).toFixed(4)),
        lon: Number((report.longitude + 0.03).toFixed(4)),
        population: 600,
        warnDischargeM3s: 140,
        warnFos: 1.4,
        warnPrecipMmH: 16,
        note: en ? 'Downstream crossing corridor' : '下游交通保畅节点',
      },
    ];
  }

  const cLat = cells.reduce((s, c) => s + c.lat, 0) / cells.length;
  const cLon = cells.reduce((s, c) => s + c.lon, 0) / cells.length;
  const inGuangdong =
    (cLat >= 19.5 && cLat <= 26.5 && cLon >= 108.5 && cLon <= 118.0) ||
    /guangdong|gd-025|广东|珠江/i.test(report.site_name);
  if (inGuangdong) {
    const gdSeeds: ForecastExposurePoint[] = [
      {
        id: 'gd_exp_guangzhou',
        name: en ? 'Guangzhou Pearl River Front' : '广州珠江前航道',
        category: 'settlement',
        lat: 23.1291,
        lon: 113.2644,
        population: 187000,
        warnDischargeM3s: 650,
        warnFos: 1.35,
        warnPrecipMmH: 18,
        note: en ? 'PRD core urban drainage & tidal flood zone' : '珠三角核心都市排涝与感潮防洪区',
      },
      {
        id: 'gd_exp_shenzhen',
        name: en ? 'Shenzhen Qianhai Drainage' : '深圳前海排涝区',
        category: 'settlement',
        lat: 22.5431,
        lon: 114.0579,
        population: 175000,
        warnDischargeM3s: 280,
        warnFos: 1.32,
        warnPrecipMmH: 20,
        note: en
          ? 'High-density coastal urban waterlogging belt'
          : '高密度滨海都市内涝与风暴潮复合带',
      },
      {
        id: 'gd_exp_shaoguan',
        name: en ? 'Shaoguan Beijiang Confluence' : '韶关北江武江汇口',
        category: 'bridge',
        lat: 24.8104,
        lon: 113.5972,
        population: 62000,
        warnDischargeM3s: 450,
        warnFos: 1.25,
        warnPrecipMmH: 15,
        note: en
          ? 'Northern Guangdong Nanling gorge confluence'
          : '粤北南岭山地强降水山洪与北江上游控制站',
      },
      {
        id: 'gd_exp_qingyuan',
        name: en ? 'Qingyuan Feilaixia Reservoir' : '清远飞来峡枢纽',
        category: 'reservoir',
        lat: 23.7785,
        lon: 113.218,
        population: 41000,
        warnDischargeM3s: 780,
        warnFos: 1.35,
        warnPrecipMmH: 16,
        note: en
          ? 'Key Beijiang flood-control reservoir hinge'
          : '北江干流关键防洪调度枢纽与滑坡敏感岸坡',
      },
      {
        id: 'gd_exp_zhaoqing',
        name: en ? 'Zhaoqing Xijiang Gaoyao' : '肇庆西江高要断面',
        category: 'bridge',
        lat: 23.0277,
        lon: 112.444,
        population: 52000,
        warnDischargeM3s: 950,
        warnFos: 1.38,
        warnPrecipMmH: 16,
        note: en
          ? 'Xijiang mainstem flood peak entry section'
          : '西江干流入粤首道控制断面临界洪峰监测',
      },
      {
        id: 'gd_exp_foshan',
        name: en ? 'Foshan Sanshui Sixianjiao' : '佛山三水思贤滘',
        category: 'settlement',
        lat: 23.156,
        lon: 112.897,
        population: 98000,
        warnDischargeM3s: 820,
        warnFos: 1.4,
        warnPrecipMmH: 18,
        note: en ? 'Xijiang-Beijiang delta bifurcation hub' : '西江-北江思贤滘网河分流交汇枢纽',
      },
      {
        id: 'gd_exp_huizhou',
        name: en ? 'Huizhou Dongjiang Boluo' : '惠州东江博罗站',
        category: 'reservoir',
        lat: 23.167,
        lon: 114.289,
        population: 68000,
        warnDischargeM3s: 420,
        warnFos: 1.35,
        warnPrecipMmH: 16,
        note: en
          ? 'Dongjiang lower trunk control & supply corridor'
          : '东江下游干流洪水调度与供水保障廊道',
      },
      {
        id: 'gd_exp_meizhou',
        name: en ? 'Meizhou Hanjiang Sanheba' : '梅州韩江三河坝',
        category: 'school',
        lat: 24.415,
        lon: 116.565,
        population: 34000,
        warnDischargeM3s: 360,
        warnFos: 1.24,
        warnPrecipMmH: 14,
        note: en
          ? 'Eastern Guangdong granite hillslope & Hanjiang convergence'
          : '梅江汀江交汇及粤东花岗岩风化壳滑坡高风险区',
      },
      {
        id: 'gd_exp_zhanjiang',
        name: en ? 'Zhanjiang Jianjiang Estuary' : '湛江鉴江黄坡口门',
        category: 'settlement',
        lat: 21.385,
        lon: 110.618,
        population: 74000,
        warnDischargeM3s: 320,
        warnFos: 1.4,
        warnPrecipMmH: 18,
        note: en
          ? 'Western Guangdong typhoon landfall & estuary inundation'
          : '粤西台风正面登陆暴雨鉴江口门洪泛防御点',
      },
      {
        id: 'gd_exp_yangjiang',
        name: en ? 'Yangjiang Moyang Shuangjie' : '阳江漠阳江双捷',
        category: 'bridge',
        lat: 21.925,
        lon: 111.982,
        population: 39000,
        warnDischargeM3s: 310,
        warnFos: 1.3,
        warnPrecipMmH: 17,
        note: en
          ? 'Moyang River coastal foothill flash flood bottleneck'
          : '漠阳江下游海陆风坡地特大暴雨山洪阻水断面',
      },
    ];
    const matchedGd = gdSeeds.filter((pt) =>
      cells.some((c) => Math.hypot(c.lat - pt.lat, c.lon - pt.lon) <= 1.2),
    );
    if (matchedGd.length >= 3) {
      return matchedGd;
    }
  }

  const byQ = [...cells].sort(
    (a, b) => (b.routed_discharge_peak_m3s ?? 0) - (a.routed_discharge_peak_m3s ?? 0),
  );
  const bySlope = [...cells].sort((a, b) => {
    const fA = a.slope_fos_min ?? 9;
    const fB = b.slope_fos_min ?? 9;
    if (Math.abs(fA - fB) > 1e-3) return fA - fB;
    return b.landslide_score - a.landslide_score;
  });
  const byPrecip = [...cells].sort((a, b) => b.overall_score - a.overall_score);

  const outletCell = byQ[0] ?? cells[0];
  const midQCell = byQ[Math.min(Math.floor(byQ.length * 0.2), byQ.length - 1)] ?? outletCell;
  const steepCell =
    bySlope.find((c) => c.iy !== outletCell.iy || c.ix !== outletCell.ix) ?? bySlope[0];
  const hotCell =
    byPrecip.find(
      (c) =>
        (c.iy !== outletCell.iy || c.ix !== outletCell.ix) &&
        (c.iy !== steepCell.iy || c.ix !== steepCell.ix),
    ) ?? midQCell;

  const qOutlet = outletCell.routed_discharge_peak_m3s ?? 80;
  const qMid = midQCell.routed_discharge_peak_m3s ?? 60;
  const steepFos = steepCell.slope_fos_min ?? 1.45;
  const hotP1h = Math.max(8, hotCell.max_precip_1h_mm);

  return [
    {
      id: `exp_outlet_town_${outletCell.iy}_${outletCell.ix}`,
      name: en ? `${prefix} Outlet Town` : `${prefix}出口下游镇`,
      category: 'settlement',
      lat: Number(outletCell.lat.toFixed(4)),
      lon: Number(outletCell.lon.toFixed(4)),
      population: 4800,
      warnDischargeM3s: Math.max(15, Math.round(qOutlet * 0.72)),
      warnFos: 1.35,
      warnPrecipMmH: Math.max(6, Math.round(hotP1h * 0.75)),
      note: en ? 'Auto-seeded at main outlet confluence' : '自动识别：流域主出口河谷人口聚集区',
    },
    {
      id: `exp_reservoir_${midQCell.iy}_${midQCell.ix}`,
      name: en ? `${prefix} Mid-Reach Reservoir` : `${prefix}中游调洪水库`,
      category: 'reservoir',
      lat: Number(midQCell.lat.toFixed(4)),
      lon: Number(midQCell.lon.toFixed(4)),
      population: 320,
      warnDischargeM3s: Math.max(20, Math.round(qMid * 0.8)),
      warnFos: 1.38,
      warnPrecipMmH: Math.max(8, Math.round(hotP1h * 0.85)),
      note: en ? 'Auto-seeded mid-basin storage control' : '自动识别：中上游控制性水利枢纽',
    },
    {
      id: `exp_hillside_${steepCell.iy}_${steepCell.ix}`,
      name: en ? `${prefix} Steep Slope Village` : `${prefix}陡坡山麓村`,
      category: 'school',
      lat: Number(steepCell.lat.toFixed(4)),
      lon: Number(steepCell.lon.toFixed(4)),
      population: 920,
      warnDischargeM3s: Math.max(
        15,
        Math.round((steepCell.routed_discharge_peak_m3s ?? 30) * 0.85),
      ),
      warnFos: Number(clampNumber(steepFos + 0.12, 1.15, 1.55).toFixed(2)),
      warnPrecipMmH: Math.max(5, Math.round(steepCell.max_precip_1h_mm * 0.72)),
      note: en ? 'Auto-seeded on minimum FoS hillslope' : '自动识别：最小边坡稳定系数 FoS 敏感点',
    },
    {
      id: `exp_bridge_${hotCell.iy}_${hotCell.ix}`,
      name: en ? `${prefix} Valley Lifelines Bridge` : `${prefix}干线生命线桥`,
      category: 'bridge',
      lat: Number(hotCell.lat.toFixed(4)),
      lon: Number(hotCell.lon.toFixed(4)),
      population: 1200,
      warnDischargeM3s: Math.max(15, Math.round((hotCell.routed_discharge_peak_m3s ?? 40) * 0.75)),
      warnFos: 1.4,
      warnPrecipMmH: Math.max(6, Math.round(hotP1h * 0.8)),
      note: en ? 'Auto-seeded near high-runoff hotspot' : '自动识别：强产流热点交通干线跨河桥梁',
    },
  ];
}

export function evaluateExposureImpacts(
  report: ForecastReport,
  exposures: ForecastExposurePoint[],
): ExposureImpactAssessment[] {
  if (!exposures.length) return [];
  const reg = report.regional;
  const t0Orig = clampNumber(
    report.summary.t0_index ?? 0,
    0,
    Math.max(0, report.series.time_iso.length - 1),
  );
  const rankMap: Record<RiskLevel, number> = { normal: 0, watch: 1, warning: 2, danger: 3 };

  const assessed = exposures.map((exposure): ExposureImpactAssessment => {
    let nearestCell: RegionalCellSummary | null = null;
    let bestDistKm: number;

    if (reg && reg.cells.length > 0) {
      let bestDist = Infinity;
      for (const c of reg.cells) {
        const d = haversineDistanceKm(exposure.lat, exposure.lon, c.lat, c.lon);
        if (d < bestDist) {
          bestDist = d;
          nearestCell = c;
        }
      }
      bestDistKm = Number.isFinite(bestDist) ? Math.round(bestDist * 10) / 10 : 0;
    } else {
      bestDistKm =
        Math.round(
          haversineDistanceKm(exposure.lat, exposure.lon, report.latitude, report.longitude) * 10,
        ) / 10;
    }

    const spot = nearestCell ? buildCellSpotSeries(report, nearestCell) : report.series;
    const n = spot.time_iso.length;
    const t0 = clampNumber(t0Orig, 0, Math.max(0, n - 1));
    const runoff = spot.colm_rnof_mm_h?.length ? spot.colm_rnof_mm_h : spot.runoff_proxy_mm_h;
    const sat = spot.colm_soil_sat_pct?.length ? spot.colm_soil_sat_pct : spot.saturation_proxy_pct;

    let firstWatchLeadH: number | null = null;
    let firstWarningLeadH: number | null = null;
    let firstDangerLeadH: number | null = null;
    let firstExceedIso: string | null = null;
    let peakLevel: RiskLevel = 'normal';
    let peakScore = 0;
    let peakLeadH: number | null = null;
    let peakTimeIso: string | null = null;
    let peakDischargeM3s: number | null = null;
    let minSlopeFos: number | null = null;
    let peakPrecip1hMmH = 0;
    let peakSoilSatPct = 0;
    let triggerType: 'discharge' | 'slope' | 'precip' | 'none' = 'none';

    const wQ = Math.max(1, exposure.warnDischargeM3s || 120);
    const wFos = clampNumber(exposure.warnFos || 1.35, 0.7, 2.2);
    const wP = Math.max(1, exposure.warnPrecipMmH || 15);

    for (let i = t0; i < n; i += 1) {
      const lead = i - t0;
      const p = Math.max(0, spot.precip_mm_h[i] ?? 0);
      const r = Math.max(0, runoff[i] ?? 0);
      const s = Math.max(0, sat[i] ?? 0);
      const q = spot.routed_discharge_m3s?.[i] ?? null;
      const fos = spot.min_slope_fos?.[i] ?? null;

      if (p > peakPrecip1hMmH) peakPrecip1hMmH = p;
      if (s > peakSoilSatPct) peakSoilSatPct = s;
      if (q != null && (peakDischargeM3s == null || q > peakDischargeM3s)) peakDischargeM3s = q;
      if (fos != null && Number.isFinite(fos) && (minSlopeFos == null || fos < minSlopeFos)) {
        minSlopeFos = fos;
      }

      const qLevel: RiskLevel =
        q == null
          ? 'normal'
          : q >= wQ * 1.35
            ? 'danger'
            : q >= wQ
              ? 'warning'
              : q >= wQ * 0.75
                ? 'watch'
                : 'normal';
      const fosLevel: RiskLevel =
        fos == null || !Number.isFinite(fos)
          ? 'normal'
          : fos <= Math.max(0.85, wFos - 0.16)
            ? 'danger'
            : fos <= wFos
              ? 'warning'
              : fos <= wFos + 0.15
                ? 'watch'
                : 'normal';
      const pLevel: RiskLevel =
        p >= wP * 1.5 ? 'danger' : p >= wP ? 'warning' : p >= wP * 0.72 ? 'watch' : 'normal';

      const baseStep = stepRiskFromState(p, r, s, fos, spot.colm_scv_mm?.[i] ?? null);
      let stepLvl: RiskLevel = baseStep.level;
      let stepTrig: 'discharge' | 'slope' | 'precip' | 'none' =
        baseStep.level !== 'normal' ? 'precip' : 'none';
      for (const [lvl, kind] of [
        [qLevel, 'discharge'],
        [fosLevel, 'slope'],
        [pLevel, 'precip'],
      ] as const) {
        if (rankMap[lvl] >= rankMap[stepLvl] && lvl !== 'normal') {
          stepLvl = lvl;
          stepTrig = kind;
        }
      }

      const thresholdBonus =
        qLevel === 'danger' || fosLevel === 'danger' || pLevel === 'danger'
          ? 85
          : qLevel === 'warning' || fosLevel === 'warning' || pLevel === 'warning'
            ? 62
            : qLevel === 'watch' || fosLevel === 'watch' || pLevel === 'watch'
              ? 36
              : 0;
      const stepScore = Math.max(baseStep.score, thresholdBonus);

      if (stepLvl !== 'normal') {
        if (firstWatchLeadH == null) firstWatchLeadH = lead;
        if (firstExceedIso == null) firstExceedIso = spot.time_iso[i] ?? null;
      }
      if (stepLvl === 'warning' || stepLvl === 'danger') {
        if (firstWarningLeadH == null) {
          firstWarningLeadH = lead;
          firstExceedIso = spot.time_iso[i] ?? firstExceedIso;
        }
      }
      if (stepLvl === 'danger' && firstDangerLeadH == null) {
        firstDangerLeadH = lead;
      }
      if (
        rankMap[stepLvl] > rankMap[peakLevel] ||
        (rankMap[stepLvl] === rankMap[peakLevel] && stepScore > peakScore)
      ) {
        peakLevel = stepLvl;
        peakScore = stepScore;
        peakLeadH = lead;
        peakTimeIso = spot.time_iso[i] ?? null;
        triggerType = stepTrig;
      }
    }

    const leadReach = firstDangerLeadH ?? firstWarningLeadH ?? firstWatchLeadH;
    const trigZh =
      triggerType === 'discharge'
        ? '超警戒流量'
        : triggerType === 'slope'
          ? '边坡失稳阈值'
          : triggerType === 'precip'
            ? '短历时强降水'
            : '综合水文前兆';
    const trigEn =
      triggerType === 'discharge'
        ? 'Discharge breach'
        : triggerType === 'slope'
          ? 'Slope FoS breach'
          : triggerType === 'precip'
            ? 'Intense rain breach'
            : 'Precursor signal';

    const arrivalSummaryZh =
      leadReach != null
        ? `T+${leadReach}h 首破阈值（${trigZh}），T+${peakLeadH ?? leadReach}h 达峰`
        : `预报期内未超设防阈值（峰值 T+${peakLeadH ?? 0}h）`;
    const arrivalSummaryEn =
      leadReach != null
        ? `Threshold @ T+${leadReach}h (${trigEn}), peak T+${peakLeadH ?? leadReach}h`
        : `Within threshold across horizon (peak T+${peakLeadH ?? 0}h)`;

    return {
      exposure,
      nearestCell,
      distanceKm: bestDistKm,
      peakLevel,
      peakScore: Math.round(peakScore * 10) / 10,
      firstWatchLeadH,
      firstWarningLeadH,
      firstDangerLeadH,
      firstExceedIso,
      peakLeadH,
      peakTimeIso,
      peakDischargeM3s: peakDischargeM3s != null ? Math.round(peakDischargeM3s * 10) / 10 : null,
      minSlopeFos: minSlopeFos != null ? Math.round(minSlopeFos * 100) / 100 : null,
      peakPrecip1hMmH: Math.round(peakPrecip1hMmH * 10) / 10,
      peakSoilSatPct: Math.round(peakSoilSatPct * 10) / 10,
      triggerType,
      arrivalSummaryZh,
      arrivalSummaryEn,
    };
  });

  return assessed.sort((a, b) => {
    const rDiff = rankMap[b.peakLevel] - rankMap[a.peakLevel];
    if (rDiff !== 0) return rDiff;
    const aLead = a.firstWarningLeadH ?? a.firstWatchLeadH ?? 9999;
    const bLead = b.firstWarningLeadH ?? b.firstWatchLeadH ?? 9999;
    if (aLead !== bLead) return aLead - bLead;
    return b.peakScore - a.peakScore;
  });
}

export function formatExposuresCsv(assessments: ExposureImpactAssessment[]): string {
  const header = [
    'id',
    'name',
    'category',
    'lat',
    'lon',
    'population',
    'peak_level',
    'peak_score',
    'first_watch_lead_h',
    'first_warning_lead_h',
    'first_danger_lead_h',
    'peak_lead_h',
    'peak_discharge_m3s',
    'min_slope_fos',
    'peak_precip_1h_mm_h',
    'peak_soil_sat_pct',
    'nearest_cell',
    'distance_km',
    'trigger_type',
  ].join(',');
  const rows = assessments.map((a) =>
    [
      a.exposure.id,
      `"${a.exposure.name.replace(/"/g, '""')}"`,
      a.exposure.category,
      a.exposure.lat.toFixed(4),
      a.exposure.lon.toFixed(4),
      a.exposure.population,
      a.peakLevel,
      a.peakScore.toFixed(1),
      a.firstWatchLeadH ?? '',
      a.firstWarningLeadH ?? '',
      a.firstDangerLeadH ?? '',
      a.peakLeadH ?? '',
      a.peakDischargeM3s != null ? a.peakDischargeM3s.toFixed(1) : '',
      a.minSlopeFos != null ? a.minSlopeFos.toFixed(2) : '',
      a.peakPrecip1hMmH.toFixed(1),
      a.peakSoilSatPct.toFixed(1),
      a.nearestCell ? `${a.nearestCell.iy}_${a.nearestCell.ix}` : '',
      a.distanceKm.toFixed(1),
      a.triggerType,
    ].join(','),
  );
  return `${header}\n${rows.join('\n')}\n`;
}

export type VerifyVariableId = 'discharge' | 'runoff' | 'soil_moisture' | 'swe' | 'temp';

export type ForecastObservationRecord = {
  stationKey: string;
  siteName: string;
  lat: number;
  lon: number;
  variable: VerifyVariableId;
  csvText: string;
  updatedAtIso?: string;
};

export const VERIFY_VARIABLE_OPTIONS: {
  id: VerifyVariableId;
  labelZh: string;
  labelEn: string;
  unit: string;
  csvCol: string;
}[] = [
  {
    id: 'discharge',
    labelZh: '流量 Q',
    labelEn: 'Discharge Q',
    unit: 'm³/s',
    csvCol: 'obs_discharge_m3s',
  },
  {
    id: 'runoff',
    labelZh: '产流 R',
    labelEn: 'Runoff R',
    unit: 'mm/h',
    csvCol: 'obs_runoff_mm_h',
  },
  {
    id: 'soil_moisture',
    labelZh: '表层含水率 θ',
    labelEn: 'Soil θ',
    unit: 'm³/m³',
    csvCol: 'obs_soil_moisture_m3m3',
  },
  {
    id: 'swe',
    labelZh: '雪水当量 SWE',
    labelEn: 'SWE',
    unit: 'mm',
    csvCol: 'obs_swe_mm',
  },
  {
    id: 'temp',
    labelZh: '气温 / 地温 T',
    labelEn: 'Temp T',
    unit: '°C',
    csvCol: 'obs_temp_c',
  },
];

function slugObservationToken(raw: string): string {
  let out = '';
  let prevDash = false;
  for (const ch of raw.trim()) {
    if (/^[a-zA-Z0-9]$/.test(ch)) {
      out += ch.toLowerCase();
      prevDash = false;
    } else if (!prevDash && out.length > 0) {
      out += '-';
      prevDash = true;
    }
  }
  const trimmed = out.replace(/^-+|-+$/g, '').slice(0, 32);
  return trimmed || 'site';
}

function formatCoordSlug(val: number, pos: string, neg: string): string {
  const hemi = val < 0 ? neg : pos;
  const centi = Math.round(Math.abs(val) * 100);
  return `${centi}${hemi}`;
}

function normalizeCoordForKey(val: number): number {
  return Math.abs(val) < 5e-5 ? 0 : val;
}

function fnv1a32Hex(input: string): string {
  const bytes = new TextEncoder().encode(input);
  let hash = 0x811c9dc5 >>> 0;
  for (let i = 0; i < bytes.length; i++) {
    hash ^= bytes[i];
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash.toString(16).padStart(8, '0');
}

export function buildObservationStationKey(
  siteName: string,
  lat: number,
  lon: number,
  variable: VerifyVariableId,
): string {
  const trimmed = (siteName || '').trim();
  const siteClean = trimmed
    ? Array.from(trimmed).slice(0, 80).join('')
    : `${lat.toFixed(2)},${lon.toFixed(2)}`;
  const slug = slugObservationToken(siteClean);
  const latN = normalizeCoordForKey(lat);
  const lonN = normalizeCoordForKey(lon);
  const latTok = formatCoordSlug(latN, 'N', 'S');
  const lonTok = formatCoordSlug(lonN, 'E', 'W');
  const hash8 = fnv1a32Hex(`${siteClean}|${latN.toFixed(4)}|${lonN.toFixed(4)}`);
  return `${slug}_${latTok}_${lonTok}_${hash8}__${variable}`;
}

export function isColmValueValid(
  series: Pick<ForecastSeries, 'epoch_s' | 'colm_valid_from_epoch_s'>,
  index: number,
): boolean {
  return (
    series.colm_valid_from_epoch_s == null ||
    series.epoch_s[index] >= series.colm_valid_from_epoch_s
  );
}

export function maskInvalidColmValues(
  series: Pick<ForecastSeries, 'epoch_s' | 'colm_valid_from_epoch_s'>,
  values: readonly (number | null)[],
): (number | null)[] {
  return values.map((value, index) => (isColmValueValid(series, index) ? value : null));
}

export function extractSimVerifySeries(
  series: ForecastSeries,
  variable: VerifyVariableId,
  hasColm = false,
): (number | null)[] {
  const n = series.epoch_s.length;
  switch (variable) {
    case 'discharge':
      return series.routed_discharge_m3s && series.routed_discharge_m3s.length === n
        ? maskInvalidColmValues(series, series.routed_discharge_m3s)
        : [];
    case 'runoff':
      if (hasColm && series.colm_rnof_mm_h && series.colm_rnof_mm_h.length === n) {
        return maskInvalidColmValues(series, series.colm_rnof_mm_h);
      }
      return series.runoff_proxy_mm_h ?? [];
    case 'soil_moisture':
      if (series.colm_h2osoi_surf_m3m3 && series.colm_h2osoi_surf_m3m3.length === n) {
        return maskInvalidColmValues(series, series.colm_h2osoi_surf_m3m3);
      }
      return (series.saturation_proxy_pct ?? []).map((v) =>
        Number.isFinite(v) ? Number((v * 0.0045).toFixed(4)) : null,
      );
    case 'swe':
      if (series.colm_scv_mm && series.colm_scv_mm.length === n) {
        return maskInvalidColmValues(series, series.colm_scv_mm);
      }
      return new Array<number>(n).fill(0);
    case 'temp':
      if (series.colm_t_grnd_c && series.colm_t_grnd_c.length === n) {
        return maskInvalidColmValues(series, series.colm_t_grnd_c);
      }
      return series.temp_c ?? [];
  }
}

function seriesHasSignal(arr: (number | null)[], minMax: number, minSpread: number): boolean {
  let lo = Infinity;
  let hi = -Infinity;
  let count = 0;
  for (const v of arr) {
    if (v != null && Number.isFinite(v)) {
      if (v < lo) lo = v;
      if (v > hi) hi = v;
      count += 1;
    }
  }
  return count >= 2 && hi > minMax && hi - lo > minSpread;
}

export function selectDefaultVerifyVariable(
  series: ForecastSeries,
  hasColm = false,
): VerifyVariableId {
  const discharge = extractSimVerifySeries(series, 'discharge', hasColm);
  if (discharge.length === series.epoch_s.length && seriesHasSignal(discharge, 1e-4, 1e-6)) {
    return 'discharge';
  }
  const runoff = extractSimVerifySeries(series, 'runoff', hasColm);
  if (runoff.length === series.epoch_s.length && seriesHasSignal(runoff, 1e-3, 1e-5)) {
    return 'runoff';
  }
  const swe = extractSimVerifySeries(series, 'swe', hasColm);
  if (
    series.colm_scv_mm &&
    series.colm_scv_mm.length === series.epoch_s.length &&
    seriesHasSignal(swe, 0.2, 1e-3)
  ) {
    return 'swe';
  }
  const sm = extractSimVerifySeries(series, 'soil_moisture', hasColm);
  if (
    series.colm_h2osoi_surf_m3m3 &&
    series.colm_h2osoi_surf_m3m3.length === series.epoch_s.length &&
    seriesHasSignal(sm, 1e-3, 1e-4)
  ) {
    return 'soil_moisture';
  }
  return 'temp';
}

export type ObservedHydroPoint = {
  timeLabel: string;
  epochS: number;
  dischargeM3s: number;
};

export type HydroVerificationSummary = {
  variable: VerifyVariableId;
  matchedCount: number;
  nse: number | null;
  kge: number | null;
  rmseM3s: number | null;
  mae: number | null;
  meanBias: number | null;
  pbiasPct: number | null;
  obsPeakM3s: number | null;
  simPeakM3s: number | null;
  peakRelErrorPct: number | null;
  peakTimingDeltaHours: number | null;
  meanCrpsM3s: number | null;
  alignedObsDischarge: (number | null)[];
};

function parseCsvTimestampEpochS(raw: string): number | null {
  const trimmed = raw.trim().replace(/^["']|["']$/g, '');
  if (!trimmed) return null;
  if (/^-?\d+(\.\d+)?$/.test(trimmed)) {
    const num = Number(trimmed);
    if (!Number.isFinite(num)) return null;
    return Math.abs(num) > 1e11 ? num / 1000 : num;
  }
  const normalized =
    /^\d{4}-\d{2}-\d{2}\s+\d{2}:\d{2}/.test(trimmed) && !trimmed.includes('T')
      ? trimmed.replace(/\s+/, 'T')
      : trimmed;
  const hasTz = /(?:Z|[+-]\d{2}:?\d{2})$/i.test(normalized);
  const parsed = Date.parse(hasTz ? normalized : `${normalized}Z`);
  if (!Number.isFinite(parsed)) {
    const fallback = Date.parse(normalized);
    return Number.isFinite(fallback) ? fallback / 1000 : null;
  }
  return parsed / 1000;
}

export function parseObservationCsv(
  csvText: string,
  options?: { allowNegative?: boolean },
): ObservedHydroPoint[] {
  const allowNegative = options?.allowNegative ?? false;
  const byEpoch = new Map<number, ObservedHydroPoint>();
  const lines = csvText.split(/\r?\n/);
  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#')) continue;
    const cols = line.split(/[,\t;]+/).map((c) => c.trim().replace(/^["']|["']$/g, ''));
    if (cols.length < 2) continue;
    const q = Number(cols[1]);
    if (!Number.isFinite(q)) continue;
    if (allowNegative) {
      if (q < -120 || q > 120) continue;
    } else if (q < 0) {
      continue;
    }
    const epochS = parseCsvTimestampEpochS(cols[0]);
    if (epochS == null || !Number.isFinite(epochS)) continue;
    byEpoch.set(Math.round(epochS), {
      timeLabel: cols[0],
      epochS,
      dischargeM3s: q,
    });
  }
  return Array.from(byEpoch.values()).sort((a, b) => a.epochS - b.epochS);
}

export function buildDemoObservationCsv(
  timeIso: string[],
  simDischarge: (number | null)[],
  variable: VerifyVariableId = 'discharge',
): string {
  const meta = VERIFY_VARIABLE_OPTIONS.find((v) => v.id === variable) ?? VERIFY_VARIABLE_OPTIONS[0];
  const rows: string[] = [`time_iso,${meta.csvCol}`];
  const n = Math.min(timeIso.length, simDischarge.length);
  for (let i = 0; i < n; i += 1) {
    const prev = i > 0 ? simDischarge[i - 1] : null;
    const cur = simDischarge[i];
    const base = cur != null && Number.isFinite(cur) ? cur : prev;
    if (base == null || !Number.isFinite(base)) continue;
    const lagged = prev != null && Number.isFinite(prev) ? 0.65 * base + 0.35 * prev : base;
    if (variable === 'temp') {
      const obs = lagged + 0.85 * Math.sin(i * 0.45) - 0.35 * Math.cos(i * 0.25);
      rows.push(`${timeIso[i]},${obs.toFixed(2)}`);
    } else if (variable === 'soil_moisture') {
      const obs = Math.max(
        0.01,
        Math.min(0.65, lagged * (0.96 + 0.04 * Math.sin(i * 0.45)) + 0.008 * Math.sin(i * 0.35)),
      );
      rows.push(`${timeIso[i]},${obs.toFixed(4)}`);
    } else if (variable === 'swe') {
      const obs = Math.max(
        0,
        lagged * (0.95 + 0.07 * Math.sin(i * 0.45)) + (lagged > 0.1 ? 0.2 * Math.sin(i * 0.35) : 0),
      );
      rows.push(`${timeIso[i]},${obs.toFixed(2)}`);
    } else {
      const obs = Math.max(0, lagged * (0.95 + 0.07 * Math.sin(i * 0.45)));
      rows.push(`${timeIso[i]},${formatDischargeM3s(obs)}`);
    }
  }
  return `${rows.join('\n')}\n`;
}

function empiricalWeightedCrps(samples: { value: number; weight: number }[], obs: number): number {
  let term1 = 0;
  let term2 = 0;
  for (let i = 0; i < samples.length; i += 1) {
    term1 += samples[i].weight * Math.abs(samples[i].value - obs);
    for (let j = 0; j < samples.length; j += 1) {
      term2 +=
        samples[i].weight * samples[j].weight * Math.abs(samples[i].value - samples[j].value);
    }
  }
  return Math.max(0, term1 - 0.5 * term2);
}

export function computeHydroVerification(
  epochS: number[],
  simDischarge: (number | null)[],
  obsPoints: ObservedHydroPoint[],
  ensembleQ?: {
    p10: (number | null)[];
    p50: (number | null)[];
    p90: (number | null)[];
  } | null,
  options?: { variable?: VerifyVariableId },
): HydroVerificationSummary {
  const variable: VerifyVariableId = options?.variable ?? 'discharge';
  const n = epochS.length;
  const alignedObsDischarge: (number | null)[] = new Array(n).fill(null);
  if (n === 0 || obsPoints.length === 0) {
    return {
      variable,
      matchedCount: 0,
      nse: null,
      kge: null,
      rmseM3s: null,
      mae: null,
      meanBias: null,
      pbiasPct: null,
      obsPeakM3s: null,
      simPeakM3s: null,
      peakRelErrorPct: null,
      peakTimingDeltaHours: null,
      meanCrpsM3s: null,
      alignedObsDischarge,
    };
  }

  for (const pt of obsPoints) {
    let bestIdx = -1;
    let bestDiff = 2701;
    for (let i = 0; i < n; i += 1) {
      const diff = Math.abs(epochS[i] - pt.epochS);
      if (diff < bestDiff) {
        bestDiff = diff;
        bestIdx = i;
      }
    }
    if (bestIdx >= 0) {
      alignedObsDischarge[bestIdx] = pt.dischargeM3s;
    }
  }

  const pairs: { idx: number; obs: number; sim: number }[] = [];
  for (let i = 0; i < n; i += 1) {
    const obs = alignedObsDischarge[i];
    const sim = simDischarge[i];
    if (obs != null && Number.isFinite(obs) && sim != null && Number.isFinite(sim)) {
      pairs.push({ idx: i, obs, sim });
    }
  }

  if (pairs.length === 0) {
    return {
      variable,
      matchedCount: 0,
      nse: null,
      kge: null,
      rmseM3s: null,
      mae: null,
      meanBias: null,
      pbiasPct: null,
      obsPeakM3s: null,
      simPeakM3s: null,
      peakRelErrorPct: null,
      peakTimingDeltaHours: null,
      meanCrpsM3s: null,
      alignedObsDischarge,
    };
  }

  const m = pairs.length;
  let obsSum = 0;
  let simSum = 0;
  let sse = 0;
  let absErrSum = 0;
  let signedBiasSum = 0;
  let obsPeakM3s = -Infinity;
  let obsPeakIdx = pairs[0].idx;
  let simPeakM3s = -Infinity;
  let simPeakIdx = pairs[0].idx;

  for (const p of pairs) {
    obsSum += p.obs;
    simSum += p.sim;
    const d = p.sim - p.obs;
    sse += d * d;
    absErrSum += Math.abs(d);
    signedBiasSum += d;
    if (p.obs > obsPeakM3s) {
      obsPeakM3s = p.obs;
      obsPeakIdx = p.idx;
    }
    if (p.sim > simPeakM3s) {
      simPeakM3s = p.sim;
      simPeakIdx = p.idx;
    }
  }

  const obsMean = obsSum / m;
  const simMean = simSum / m;
  const rmseM3s = Math.sqrt(sse / m);
  const mae = absErrSum / m;
  const meanBias = signedBiasSum / m;
  const isTemp = variable === 'temp';
  const pbiasPct = isTemp
    ? null
    : obsSum > 1e-12
      ? ((simSum - obsSum) / obsSum) * 100
      : simMean === 0
        ? 0
        : null;

  let denomObs = 0;
  let denomSim = 0;
  let cov = 0;
  for (const p of pairs) {
    const dobs = p.obs - obsMean;
    const dsim = p.sim - simMean;
    denomObs += dobs * dobs;
    denomSim += dsim * dsim;
    cov += dobs * dsim;
  }

  const nse = denomObs > 1e-12 ? 1 - sse / denomObs : null;
  const stdObs = Math.sqrt(denomObs / m);
  const stdSim = Math.sqrt(denomSim / m);
  let kge: number | null = null;
  if (m >= 2 && stdObs > 1e-12 && stdSim > 1e-12) {
    const r = Math.max(-1, Math.min(1, cov / Math.sqrt(denomObs * denomSim)));
    const alpha = stdSim / stdObs;
    if (isTemp) {
      const obsMeanK = obsMean + 273.15;
      const simMeanK = simMean + 273.15;
      if (Math.abs(obsMeanK) > 1e-6) {
        const beta = simMeanK / obsMeanK;
        kge = 1 - Math.sqrt((r - 1) ** 2 + (alpha - 1) ** 2 + (beta - 1) ** 2);
      }
    } else if (obsMean > 1e-12) {
      const beta = simMean / obsMean;
      kge = 1 - Math.sqrt((r - 1) ** 2 + (alpha - 1) ** 2 + (beta - 1) ** 2);
    }
  }

  const peakRelErrorPct =
    !isTemp && obsPeakM3s > 1e-9 ? ((simPeakM3s - obsPeakM3s) / obsPeakM3s) * 100 : null;
  const peakTimingDeltaHours = (epochS[simPeakIdx] - epochS[obsPeakIdx]) / 3600;

  let crpsSum = 0;
  let crpsCount = 0;
  if (ensembleQ) {
    for (const p of pairs) {
      const q10 = ensembleQ.p10[p.idx];
      const q50 = ensembleQ.p50[p.idx];
      const q90 = ensembleQ.p90[p.idx];
      if (
        q10 != null &&
        Number.isFinite(q10) &&
        q50 != null &&
        Number.isFinite(q50) &&
        q90 != null &&
        Number.isFinite(q90)
      ) {
        crpsSum += empiricalWeightedCrps(
          [
            { value: q10, weight: 0.25 },
            { value: q50, weight: 0.5 },
            { value: q90, weight: 0.25 },
          ],
          p.obs,
        );
        crpsCount += 1;
      }
    }
  }

  return {
    variable,
    matchedCount: m,
    nse,
    kge,
    rmseM3s,
    mae,
    meanBias,
    pbiasPct,
    obsPeakM3s,
    simPeakM3s,
    peakRelErrorPct,
    peakTimingDeltaHours,
    meanCrpsM3s: crpsCount > 0 ? crpsSum / crpsCount : null,
    alignedObsDischarge,
  };
}
