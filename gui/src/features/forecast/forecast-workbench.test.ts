import test from 'node:test';
import { readFileSync } from 'node:fs';
import ts from 'typescript';
import * as forecastModel from './forecast-model';
import assert from 'node:assert/strict';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { AppProvider } from '../../lib/app-state';
import ForecastDashboard from './ForecastDashboard';
import ForecastFlow from './ForecastFlow';
import ForecastMapCanvas from './ForecastMapCanvas';
import ForecastSpotDrawer from './ForecastSpotDrawer';
import {
  buildForecastApiUrl,
  detectForecastRuntime,
  executeForecastSimulation,
} from './forecast-api';
import {
  alignBaselineSeriesToTarget,
  applyScheduleJobSpecToConfig,
  applyStormSandboxScenario,
  buildCellSpotSeries,
  buildDefaultBasinExposures,
  buildDemoObservationCsv,
  buildForecastModelCatalog,
  buildObservationStationKey,
  buildRegionalScalarField,
  buildScheduleJobSpecFromConfig,
  buildSpatialTransect,
  buildWindyStripColumns,
  computeCellComparisonDelta,
  computeCriticalRainfallIdAnalysis,
  computeDefaultTransectEndpoints,
  computeHydroVerification,
  computeInfiniteSlopeFos,
  continuousLayerRgba,
  DEFAULT_FORECAST_CONFIG,
  DEFAULT_STORM_SANDBOX,
  deltaColorScale,
  evaluateExposureImpacts,
  extractIsoContours,
  extractSimVerifySeries,
  extractSpotSoilProfile,
  findNearestActiveCell,
  findOutletCell,
  formatBriefingMarkdown,
  formatHourlyCsv,
  maskInvalidColmValues,
  isColmValueValid,
  formatCriticalIdCsv,
  formatDischargeM3s,
  formatEnsembleMemberLabel,
  formatExposuresCsv,
  formatHydroPropagationBadge,
  formatLayerValue,
  formatScheduleCountdown,
  formatSignedDelta,
  getIsoContourLevels,
  isStormSandboxModified,
  layerColorScale,
  parseObservationCsv,
  regionalCellValueAtHour,
  sampleSpatialWindAt,
  selectDefaultVerifyVariable,
  SPATIAL_LAYER_OPTIONS,
  windCompassInfo,
  type ForecastAlertRecord,
  type ForecastExposurePoint,
  type ForecastObservationRecord,
  type ForecastReport,
  type HydroEnsembleSpread,
  type RegionalCellSummary,
} from './forecast-model';

function makeSyntheticRegionalReport(): {
  report: ForecastReport;
  upstreamCell: RegionalCellSummary;
  outletCell: RegionalCellSummary;
} {
  const hours = 10;
  const t0Index = 3;
  const baseEpoch = 1794614400; // 2026-11-14T00:00:00Z
  const timeIso = Array.from({ length: hours }, (_, i) => {
    const dt = new Date((baseEpoch + i * 3600) * 1000);
    return dt.toISOString().slice(0, 19) + 'Z';
  });
  const epochS = timeIso.map((_, i) => baseEpoch + i * 3600);

  const upstreamCell: RegionalCellSummary = {
    iy: 0,
    ix: 0,
    lat: 29.25,
    lon: 115.75,
    elevation_m: 840,
    slope_deg: 24.5,
    landtype: 4,
    forecast_precip_total_mm: 52.4,
    max_precip_1h_mm: 16.2,
    colm_runoff_total_mm: 30.6,
    soil_sat_peak_pct: 91.5,
    colm_runoff_peak_mm_h: 9.4,
    colm_scv_peak_mm: 12,
    routed_discharge_peak_m3s: 42.0,
    slope_fos_min: 1.18,
    flow_to_iy: 0,
    flow_to_ix: 1,
    drainage_area_km2: 600,
    overall_level: 'danger',
    overall_score: 88,
    flood_score: 68,
    landslide_score: 88,
    snowmelt_score: 18,
    drought_score: 5,
    cell_series: {
      precip_mm_h: [0.5, 1.0, 2.0, 6.0, 16.2, 12.0, 8.0, 4.2, 2.0, 0.5],
      temp_c: [11, 10.5, 10, 9.8, 9.5, 9.2, 9.4, 9.9, 10.4, 10.8],
      dewpoint_c: [9, 9, 9.2, 9.1, 9.0, 8.9, 8.9, 8.8, 8.7, 8.6],
      rh_pct: [88, 90, 94, 96, 98, 97, 96, 92, 88, 85],
      psurf_hpa: Array(hours).fill(920),
      wind_ms: [2.1, 2.5, 3.0, 4.2, 6.8, 5.4, 4.0, 3.1, 2.5, 2.0],
      sw_down_w_m2: Array(hours).fill(110),
      lw_down_w_m2: Array(hours).fill(310),
      cloud_pct: Array(hours).fill(92),
      api_mm: [18, 19, 21, 27, 43, 52, 56, 54, 49, 44],
      runoff_mm_h: [0.4, 0.5, 1.1, 3.2, 9.4, 7.6, 4.5, 2.1, 1.0, 0.6],
      soil_sat_pct: [65, 67, 70, 78, 91.5, 90.2, 86.0, 81.0, 77.0, 74.0],
      colm_rsur_mm_h: [0.3, 0.4, 0.9, 2.7, 8.1, 6.4, 3.6, 1.5, 0.7, 0.4],
      colm_rsub_mm_h: [0.1, 0.1, 0.2, 0.5, 1.3, 1.2, 0.9, 0.6, 0.3, 0.2],
      colm_qinfl_mm_h: [0.2, 0.6, 1.1, 3.3, 8.1, 5.6, 4.4, 2.7, 1.3, 0.1],
      colm_h2osoi_surf_m3m3: [0.28, 0.29, 0.31, 0.36, 0.43, 0.42, 0.39, 0.35, 0.33, 0.31],
      colm_h2osoi_root_m3m3: Array(hours).fill(0.32),
      colm_scv_mm: [12, 12, 11, 10, 6, 3, 1, 0, 0, 0],
      colm_snowdp_m: [0.05, 0.05, 0.04, 0.04, 0.02, 0.01, 0.005, 0, 0, 0],
      colm_t_grnd_c: [10.5, 10.2, 9.8, 9.5, 9.1, 9.0, 9.2, 9.6, 10.0, 10.4],
      colm_lfevpa_w_m2: Array(hours).fill(18),
      colm_fsena_w_m2: Array(hours).fill(-12),
      colm_rnet_w_m2: Array(hours).fill(45),
      colm_etr_mm_h: Array(hours).fill(0.03),
      routed_discharge_m3s: [3.2, 3.8, 5.5, 12.0, 42.0, 38.5, 24.0, 14.2, 8.1, 5.3],
      slope_fos: [1.65, 1.61, 1.54, 1.36, 1.18, 1.21, 1.29, 1.39, 1.46, 1.52],
      precip_p10_mm_h: [0.2, 0.5, 1.1, 3.5, 11.0, 8.5, 5.1, 2.1, 1.0, 0.2],
      precip_p50_mm_h: [0.5, 1.0, 2.0, 6.0, 16.0, 12.0, 8.0, 4.0, 2.0, 0.5],
      precip_p90_mm_h: [0.9, 1.8, 3.2, 9.5, 22.4, 17.8, 12.2, 7.1, 3.5, 1.0],
      precip_prob_ge3_pct: [10, 15, 25, 65, 95, 88, 70, 40, 20, 10],
      precip_prob_ge10_pct: [0, 0, 5, 25, 78, 58, 32, 10, 0, 0],
    },
  };

  const outletCell: RegionalCellSummary = {
    iy: 0,
    ix: 1,
    lat: 29.25,
    lon: 116.0,
    elevation_m: 145,
    slope_deg: 6.0,
    landtype: 12,
    forecast_precip_total_mm: 39.5,
    max_precip_1h_mm: 11.4,
    colm_runoff_total_mm: 21.1,
    soil_sat_peak_pct: 84.0,
    colm_runoff_peak_mm_h: 6.1,
    colm_scv_peak_mm: 0,
    routed_discharge_peak_m3s: 165.0,
    slope_fos_min: 1.72,
    flow_to_iy: null,
    flow_to_ix: null,
    drainage_area_km2: 1200,
    overall_level: 'warning',
    overall_score: 72,
    flood_score: 76,
    landslide_score: 38,
    snowmelt_score: 0,
    drought_score: 5,
    cell_series: {
      precip_mm_h: [0.2, 0.8, 1.5, 4.5, 11.4, 9.2, 6.1, 3.5, 1.8, 0.5],
      temp_c: [14, 13.8, 13.5, 13.2, 13.0, 12.8, 12.9, 13.3, 13.7, 14.0],
      dewpoint_c: [],
      rh_pct: [],
      psurf_hpa: [],
      wind_ms: [],
      sw_down_w_m2: [],
      lw_down_w_m2: [],
      cloud_pct: [],
      api_mm: [],
      runoff_mm_h: [0.2, 0.3, 0.8, 2.0, 6.1, 5.2, 3.4, 1.8, 0.9, 0.4],
      soil_sat_pct: [60, 62, 66, 74, 84, 82, 79, 75, 72, 70],
      routed_discharge_m3s: [18.0, 21.0, 29.0, 65.0, 140.0, 165.0, 120.0, 82.0, 48.0, 31.0],
      slope_fos: [2.1, 2.05, 1.98, 1.85, 1.72, 1.74, 1.8, 1.88, 1.94, 2.0],
    },
  };

  const report: ForecastReport = {
    site_name: 'CN-Pyl-Basin',
    source_id: 'open_meteo_gfs_ifs',
    source_label: 'Open-Meteo GFS/IFS',
    latitude: 29.25,
    longitude: 115.875,
    past_days: 1,
    forecast_days: 3,
    generated_at_iso: '2026-11-14T03:00:00Z',
    forcing_nc_path: '/tmp/CN-Pyl-Basin_forcing.nc',
    summary: {
      t0_index: t0Index,
      t0_time: timeIso[t0Index],
      t0_epoch_s: epochS[t0Index],
      past_hours: 3,
      forecast_hours: 7,
      past_precip_total_mm: 3.5,
      forecast_precip_total_mm: 52.4,
      max_precip_1h_mm: 16.2,
      max_precip_1h_time: timeIso[4],
      max_precip_24h_mm: 48.0,
      max_precip_24h_time: timeIso[6],
      temp_min_c: 9.2,
      temp_max_c: 14.0,
      wind_max_ms: 6.8,
      api_at_t0_mm: 24.0,
      api_peak_forecast_mm: 56.0,
      saturation_peak_pct: 91.5,
      zero_crossings_forecast: 0,
      max_dry_spell_hours: 0,
      rainy_hours_forecast: 7,
      mean_sw_down_w_m2: 110,
      mean_lw_down_w_m2: 310,
      colm_executed: true,
      colm_case_dir: '/tmp/colm_case',
      colm_runtime_ms: 420,
      colm_landtype: 4,
      colm_runoff_total_mm: 28.1,
      colm_runoff_peak_mm_h: 9.4,
      colm_soil_sat_peak_pct: 91.5,
      colm_scv_peak_mm: 12,
      hydro_coupled: true,
      routed_discharge_peak_m3s: 165.0,
      min_slope_fos: 1.18,
    },
    hazards: [
      {
        id: 'flood',
        level: 'warning',
        score: 76,
        peak_value: 165.0,
        unit: 'm³/s',
        peak_time: timeIso[5],
        detail_zh: '流域出口峰值流量 165.0 m³/s',
        detail_en: 'Outlet peak routed discharge 165.0 m³/s',
      },
      {
        id: 'landslide',
        level: 'danger',
        score: 88,
        peak_value: 1.18,
        unit: 'FoS',
        peak_time: timeIso[4],
        detail_zh: '上游陡坡最小稳定系数 1.18',
        detail_en: 'Minimum slope FoS 1.18',
      },
      {
        id: 'snowmelt',
        level: 'normal',
        score: 18,
        peak_value: 12,
        unit: 'mm',
        peak_time: timeIso[0],
        detail_zh: '高海拔微量积雪融化',
        detail_en: 'Minor high-elevation snowmelt',
      },
      {
        id: 'drought',
        level: 'normal',
        score: 5,
        peak_value: 91.5,
        unit: '%',
        peak_time: timeIso[4],
        detail_zh: '墒情充足，无干旱风险',
        detail_en: 'No drought risk',
      },
    ],
    risk_windows: [
      {
        hazard_id: 'landslide',
        level: 'danger',
        start_time: timeIso[4],
        end_time: timeIso[6],
        peak_value: 1.18,
        unit: 'FoS',
        summary_zh: '强降水期边坡失稳高风险',
        summary_en: 'Peak landslide instability window',
      },
    ],
    series: {
      time_iso: timeIso,
      epoch_s: epochS,
      temp_c: [12, 11.8, 11.5, 11.2, 11.0, 10.9, 11.1, 11.5, 12.0, 12.3],
      dewpoint_c: Array(hours).fill(10),
      rh_pct: Array(hours).fill(90),
      qair_g_kg: Array(hours).fill(7.5),
      psurf_hpa: Array(hours).fill(960),
      precip_mm_h: [0.4, 0.9, 1.8, 5.2, 13.8, 10.6, 7.0, 3.8, 1.9, 0.5],
      forecast_cum_precip_mm: [0, 0, 0, 5.2, 19.0, 29.6, 36.6, 40.4, 42.3, 42.8],
      wind_ms: [2, 2.2, 2.5, 3.5, 5.2, 4.4, 3.5, 2.8, 2.2, 1.9],
      sw_down_w_m2: Array(hours).fill(120),
      lw_down_w_m2: Array(hours).fill(315),
      cloud_pct: Array(hours).fill(88),
      api_mm: [15, 16, 18, 23, 36, 44, 48, 45, 41, 37],
      saturation_proxy_pct: [62, 64, 68, 76, 88, 86, 82, 78, 74, 72],
      runoff_proxy_mm_h: [0.3, 0.4, 0.9, 2.6, 7.8, 6.4, 4.0, 1.9, 1.0, 0.5],
      colm_rsur_mm_h: [0.2, 0.3, 0.7, 2.1, 6.6, 5.3, 3.2, 1.4, 0.7, 0.3],
      colm_rsub_mm_h: [0.1, 0.1, 0.2, 0.5, 1.2, 1.1, 0.8, 0.5, 0.3, 0.2],
      colm_rnof_mm_h: [0.3, 0.4, 0.9, 2.6, 7.8, 6.4, 4.0, 1.9, 1.0, 0.5],
      colm_qinfl_mm_h: Array(hours).fill(2.5),
      colm_h2osoi_surf_m3m3: Array(hours).fill(0.35),
      colm_h2osoi_root_m3m3: Array(hours).fill(0.33),
      colm_soil_sat_pct: [62, 64, 68, 76, 88, 86, 82, 78, 74, 72],
      colm_scv_mm: [8, 8, 7, 6, 4, 2, 1, 0, 0, 0],
      colm_snowdp_m: Array(hours).fill(0.02),
      colm_t_grnd_c: Array(hours).fill(11),
      colm_lfevpa_w_m2: Array(hours).fill(20),
      colm_fsena_w_m2: Array(hours).fill(-10),
      colm_rnet_w_m2: Array(hours).fill(50),
      colm_etr_mm_h: Array(hours).fill(0.04),
      routed_discharge_m3s: [18, 21, 29, 65, 140, 165, 120, 82, 48, 31],
      min_slope_fos: [1.65, 1.61, 1.54, 1.36, 1.18, 1.21, 1.29, 1.39, 1.46, 1.52],
    },
    regional: {
      spatial_mode: 'watershed',
      bbox: [29.0, 115.6, 29.5, 116.2],
      step_deg: 0.25,
      ny: 1,
      nx: 2,
      active_cells: 2,
      area_km2: 1200,
      area_at_risk_pct: 100,
      hotspot_lat: 29.25,
      hotspot_lon: 115.75,
      hotspot_level: 'danger',
      hotspot_score: 88,
      polygon: [
        [29.05, 115.65],
        [29.05, 116.15],
        [29.45, 116.15],
        [29.45, 115.65],
      ],
      hydro_coupled: true,
      outlet_lat: 29.25,
      outlet_lon: 116.0,
      outlet_discharge_peak_m3s: 165.0,
      min_slope_fos: 1.18,
      cells: [upstreamCell, outletCell],
    },
  };

  return { report, upstreamCell, outletCell };
}

test('buildCellSpotSeries maps CoLM-rs, GridRiverLakeFlow and ensemble fields with clean fallbacks', () => {
  const { report, upstreamCell, outletCell } = makeSyntheticRegionalReport();

  const fullSpot = buildCellSpotSeries(report, upstreamCell);
  assert.equal(fullSpot.precip_mm_h[4], 16.2);
  assert.equal(fullSpot.colm_rnof_mm_h?.[4], 9.4);
  assert.equal(fullSpot.colm_rsur_mm_h?.[4], 8.1);
  assert.equal(fullSpot.colm_soil_sat_pct?.[4], 91.5);
  assert.equal(fullSpot.routed_discharge_m3s?.[4], 42.0);
  assert.equal(fullSpot.min_slope_fos?.[4], 1.18);
  assert.equal(fullSpot.precip_p90_mm_h?.[4], 22.4);
  assert.equal(fullSpot.precip_prob_ge10_pct?.[4], 78);

  // Outlet cell leaves meteo optionals empty — should cleanly inherit domain meteo fallback
  const fallbackSpot = buildCellSpotSeries(report, outletCell);
  assert.equal(fallbackSpot.precip_mm_h[4], 11.4);
  assert.equal(fallbackSpot.routed_discharge_m3s?.[5], 165.0);
  assert.equal(fallbackSpot.rh_pct.length, report.series.time_iso.length);
  assert.equal(fallbackSpot.wind_ms[4], report.series.wind_ms[4]);
});

test('regionalCellValueAtHour handles instant vs peak across all physical layers', () => {
  const { report, upstreamCell } = makeSyntheticRegionalReport();

  assert.equal(regionalCellValueAtHour(upstreamCell, 'precip', 4, 'instant', report), 16.2);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'precip', 0, 'peak', report), 52.4);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'runoff', 4, 'instant', report), 9.4);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'runoff', 0, 'peak', report), 9.4);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'discharge', 4, 'instant', report), 42.0);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'soil_sat', 4, 'instant', report), 91.5);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'fos', 0, 'instant', report), 1.65);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'fos', 0, 'peak', report), 1.18);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'snow', 4, 'instant', report), 6);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'wind', 4, 'instant', report), 6.8);
  assert.equal(regionalCellValueAtHour(upstreamCell, 'temp', 4, 'instant', report), 9.5);
});

test('buildWindyStripColumns includes T0 and peak precipitation columns with state flags', () => {
  const { report, upstreamCell } = makeSyntheticRegionalReport();
  const series = buildCellSpotSeries(report, upstreamCell);
  const cols = buildWindyStripColumns(series, report.summary, 14);

  assert.ok(cols.length > 0 && cols.length <= 14);
  const t0Col = cols.find((c) => c.hourIndex === report.summary.t0_index);
  assert.ok(t0Col?.isT0);
  const peakPrecipCol = cols.find((c) => c.hourIndex === 4);
  assert.ok(peakPrecipCol?.isPeak);
  assert.equal(peakPrecipCol?.precipMmH, 16.2);
  assert.equal(peakPrecipCol?.riskLevel, 'warning');
  assert.ok(cols.some((c) => c.hourIndex < report.summary.t0_index));
});

test('findNearestActiveCell distinguishes inside grid clicks vs outside ad-hoc clicks, and findOutletCell resolves max Q', () => {
  const { report, outletCell } = makeSyntheticRegionalReport();
  const reg = report.regional!;

  const hit = findNearestActiveCell(reg, 29.26, 115.76);
  assert.ok(hit && hit.withinCell);
  assert.equal(hit.cell.ix, 0);

  const outside = findNearestActiveCell(reg, 35.0, 120.0);
  assert.ok(outside && !outside.withinCell);

  const outlet = findOutletCell(reg);
  assert.ok(outlet);
  assert.equal(outlet.ix, outletCell.ix);
  assert.equal(outlet.routed_discharge_peak_m3s, 165.0);
});

test('forecast-api detects web runtime in Node and constructs query URLs', () => {
  assert.equal(detectForecastRuntime(), 'web');
  assert.equal(
    buildForecastApiUrl('/api/forecast/runs/r1/download/forcing', { v: '1' }),
    '/api/forecast/runs/r1/download/forcing?v=1',
  );
});

test('Node SSR renders ForecastMapCanvas, ForecastSpotDrawer, and ForecastFlow without browser globals', () => {
  const { report, upstreamCell } = makeSyntheticRegionalReport();

  const mapHtml = renderToStaticMarkup(
    createElement(ForecastMapCanvas, {
      en: false,
      config: DEFAULT_FORECAST_CONFIG,
      report,
      activeLayer: 'discharge',
      valueMode: 'instant',
      activeHourIdx: 4,
      playing: false,
      selectedCellKey: '0,0',
      adhocPoint: null,
      basemap: 'dark',
      onBasemapChange: () => {},
      onLayerChange: () => {},
      onValueModeChange: () => {},
      onHourChange: () => {},
      onTogglePlay: () => {},
      onSelectCell: () => {},
      onPickAdhocPoint: () => {},
    }),
  );
  assert.match(mapHtml, /data-testid="map-cell-0-0"/);
  assert.match(mapHtml, /data-testid="map-cell-0-1"/);
  assert.match(mapHtml, /wf-spot-callout/);
  assert.match(mapHtml, /wf-time-scrubber/);

  const drawerHtml = renderToStaticMarkup(
    createElement(ForecastSpotDrawer, {
      en: false,
      theme: 'dark',
      report,
      selectedCell: upstreamCell,
      activeHourIdx: 4,
      expanded: true,
      onToggleExpanded: () => {},
      onSelectCell: () => {},
      onHourChange: () => {},
    }),
  );
  assert.match(drawerHtml, /data-testid="forecast-spot-drawer"/);
  assert.match(drawerHtml, /wf-windy-strip/);
  assert.match(drawerHtml, /is-active">42<\/td>/);
  assert.match(drawerHtml, /1\.18/);
  assert.match(drawerHtml, /is-danger/);

  const flowHtml = renderToStaticMarkup(
    createElement(AppProvider, null, createElement(ForecastFlow, { onBackToSelect: () => {} })),
  );
  assert.match(flowHtml, /data-testid="forecast-workbench"/);
  assert.match(flowHtml, /data-testid="forecast-runtime-pill"/);
  assert.match(flowHtml, /data-testid="forecast-compare-btn"/);
  assert.match(flowHtml, /Server Web/);

  // Compare-mode SSR assertions (delta choropleth banner, callout delta, wind canvas, compare badge & soil profile tab)
  const baselineReport: ForecastReport = {
    ...report,
    source_id: 'ecmwf_ifs',
    source_label: 'ECMWF IFS',
    regional: {
      ...report.regional!,
      cells: report.regional!.cells.map((c) => ({
        ...c,
        cell_series: c.cell_series
          ? {
              ...c.cell_series,
              precip_mm_h: c.cell_series.precip_mm_h.map((v) => Math.max(0, v - 4.0)),
              routed_discharge_m3s: c.cell_series.routed_discharge_m3s?.map((v) =>
                Math.max(0, v - 10),
              ),
            }
          : undefined,
      })),
    },
  };

  const compareMapHtml = renderToStaticMarkup(
    createElement(ForecastMapCanvas, {
      en: false,
      config: DEFAULT_FORECAST_CONFIG,
      report,
      activeLayer: 'precip',
      valueMode: 'instant',
      activeHourIdx: 4,
      playing: false,
      selectedCellKey: '0,0',
      adhocPoint: null,
      basemap: 'vector',
      compareReport: baselineReport,
      compareLabel: 'ECMWF IFS',
      compareAlignMode: 'epoch',
      onBasemapChange: () => {},
      onLayerChange: () => {},
      onValueModeChange: () => {},
      onHourChange: () => {},
      onTogglePlay: () => {},
      onSelectCell: () => {},
      onPickAdhocPoint: () => {},
    }),
  );
  assert.match(compareMapHtml, /data-testid="wind-particle-canvas"/);
  assert.match(compareMapHtml, /data-testid="toggle-wind-particles"/);
  assert.match(compareMapHtml, /data-testid="map-compare-banner"/);
  assert.match(compareMapHtml, /data-testid="callout-delta"/);

  const compareDrawerHtml = renderToStaticMarkup(
    createElement(ForecastSpotDrawer, {
      en: false,
      theme: 'dark',
      report: {
        ...report,
        series: {
          ...report.series,
          wind_dir_deg: report.series.time_iso.map(() => 225),
        },
      },
      selectedCell: upstreamCell,
      activeHourIdx: 4,
      expanded: true,
      compareReport: baselineReport,
      compareLabel: 'ECMWF IFS',
      compareAlignMode: 'epoch',
      onToggleExpanded: () => {},
      onSelectCell: () => {},
      onHourChange: () => {},
    }),
  );
  assert.match(compareDrawerHtml, /data-testid="spot-chart-tab-soil_profile"/);
  assert.match(compareDrawerHtml, /data-testid="spot-compare-badge"/);
  assert.match(compareDrawerHtml, /↗/);
});

test('windCompassInfo and sampleSpatialWindAt compute physical wind vectors with legacy fallback', () => {
  const south = windCompassInfo(180);
  assert.equal(south.arrow, '↑');
  assert.equal(south.cardinalEn, 'S');
  assert.equal(south.cardinalZh, '南风');

  const north = windCompassInfo(0);
  assert.equal(north.arrow, '↓');
  assert.equal(north.cardinalEn, 'N');

  const { report } = makeSyntheticRegionalReport();
  const legacySample = sampleSpatialWindAt(report, 4, 29.25, 115.8);
  assert.equal(legacySample.syntheticDir, true);
  assert.ok(legacySample.speedMs > 0);
  assert.ok(Number.isFinite(legacySample.u) && Number.isFinite(legacySample.v));

  const explicitReport: ForecastReport = {
    ...report,
    regional: {
      ...report.regional!,
      cells: report.regional!.cells.map((c) => ({
        ...c,
        cell_series: c.cell_series
          ? {
              ...c.cell_series,
              wind_dir_deg: report.series.time_iso.map(() => 270),
              wind_ms: report.series.time_iso.map(() => 8.0),
            }
          : undefined,
      })),
    },
  };
  const explicitSample = sampleSpatialWindAt(explicitReport, 4, 29.25, 115.75);
  assert.equal(explicitSample.syntheticDir, false);
  assert.ok(explicitSample.u > 7.5 && Math.abs(explicitSample.v) < 0.5);
});

test('extractSpotSoilProfile handles colm10, nwp3, and legacy reconstructed5 profiles', () => {
  const { report } = makeSyntheticRegionalReport();
  const n = report.series.time_iso.length;

  const recon = extractSpotSoilProfile(report.series, false);
  assert.equal(recon.sourceKind, 'reconstructed5');
  assert.equal(recon.depthsCm.length, 5);
  assert.equal(recon.moistureM3m3[0].length, n);

  const nwp3Series = {
    ...report.series,
    soil_layer_depths_cm: [7, 28, 100],
    soil_moisture_layers_m3m3: [
      Array.from({ length: n }, () => 0.31),
      Array.from({ length: n }, () => 0.34),
      Array.from({ length: n }, () => 0.37),
    ],
    soil_temp_layers_c: [
      Array.from({ length: n }, () => 16.0),
      Array.from({ length: n }, () => 14.5),
      Array.from({ length: n }, () => 13.0),
    ],
  };
  const nwp3 = extractSpotSoilProfile(nwp3Series, false);
  assert.equal(nwp3.sourceKind, 'nwp3');
  assert.deepEqual(nwp3.layerLabels, ['0–7cm', '7–28cm', '28–100cm']);

  const colm10Depths = [1.75, 4.51, 9.06, 16.55, 28.91, 49.29, 82.89, 138.28, 229.61, 380.19];
  const colm10Series = {
    ...report.series,
    soil_layer_depths_cm: colm10Depths,
    soil_moisture_layers_m3m3: colm10Depths.map((_, l) =>
      Array.from({ length: n }, () => 0.25 + l * 0.01),
    ),
    soil_temp_layers_c: colm10Depths.map((_, l) => Array.from({ length: n }, () => 18.0 - l * 0.5)),
  };
  const colm10 = extractSpotSoilProfile(colm10Series, true);
  assert.equal(colm10.sourceKind, 'colm10');
  assert.equal(colm10.layerLabels.length, 10);
  assert.equal(colm10.layerLabels[9], '3.80m');
});

test('batch comparison computes cell deltas, FoS risk polarity colors, and epoch vs lead alignment', () => {
  const { report, upstreamCell } = makeSyntheticRegionalReport();
  const shiftedBaseline: ForecastReport = {
    ...report,
    summary: { ...report.summary, t0_index: 2 },
    series: {
      ...report.series,
      epoch_s: report.series.epoch_s.map((e) => e - 3600),
      precip_mm_h: report.series.precip_mm_h.map((_, idx) => idx * 2),
    },
    regional: {
      ...report.regional!,
      cells: report.regional!.cells.map((c) => ({
        ...c,
        cell_series: c.cell_series
          ? {
              ...c.cell_series,
              precip_mm_h: c.cell_series.precip_mm_h.map((_, idx) => idx * 2),
            }
          : undefined,
      })),
    },
  };

  // At activeHourIdx = 4 (epoch +4h), shiftedBaseline matching epoch (+4h) sits at index 5 (val = 10)
  const epochCmp = computeCellComparisonDelta(
    upstreamCell,
    report,
    shiftedBaseline,
    'precip',
    4,
    'instant',
    'epoch',
  );
  assert.ok(epochCmp);
  assert.equal(epochCmp.baseline, 10);
  assert.equal(epochCmp.delta, 6.2);
  assert.equal(formatSignedDelta('precip', epochCmp.delta), '+6.2');

  // Lead T+h alignment: activeT0=3 -> lead=+1 -> baseT0=2 -> idx=3 (val = 6)
  const leadAligned = alignBaselineSeriesToTarget(
    report,
    buildCellSpotSeries(report, upstreamCell),
    shiftedBaseline,
    upstreamCell,
    'lead_hour',
  );
  assert.equal(leadAligned.precip_mm_h[4], 6);

  // FoS negative delta means MORE dangerous stability drop -> danger red; positive delta -> safe blue
  assert.equal(deltaColorScale('fos', -0.45, 'instant'), '#dc2626');
  assert.equal(deltaColorScale('fos', 0.35, 'instant'), '#0284c7');
});

test('schedule spec builder maps point/watershed configs and formats countdowns', () => {
  const catalog = buildForecastModelCatalog([], null);
  const baselineModel = catalog[0];

  const pointSpec = buildScheduleJobSpecFromConfig(
    {
      ...DEFAULT_FORECAST_CONFIG,
      siteName: 'Wenchuan_Station',
      latitude: '31.48',
      longitude: '103.59',
      spatialMode: 'point',
    },
    baselineModel,
    true,
  );
  assert.equal(pointSpec.siteName, 'Wenchuan_Station');
  assert.equal(pointSpec.lat, 31.48);
  assert.equal(pointSpec.lon, 103.59);
  assert.equal(pointSpec.spatialMode, 'point');
  assert.equal(pointSpec.bbox, undefined);
  assert.equal(pointSpec.hydroCoupled, true);

  const basinSpec = buildScheduleJobSpecFromConfig(
    {
      ...DEFAULT_FORECAST_CONFIG,
      siteName: 'Poyang_Basin',
      spatialMode: 'watershed',
      bboxSouth: '28.0',
      bboxWest: '115.0',
      bboxNorth: '30.0',
      bboxEast: '117.0',
      watershedPolygon: [
        [28.2, 115.2],
        [28.2, 116.8],
        [29.8, 116.8],
        [29.8, 115.2],
      ],
    },
    baselineModel,
    false,
  );
  assert.equal(basinSpec.hydroCoupled, true);
  assert.deepEqual(basinSpec.bbox, [28, 115, 30, 117]);
  assert.equal(basinSpec.polygon?.length, 4);
  assert.equal(basinSpec.lat, 29);
  assert.equal(basinSpec.lon, 116);

  assert.equal(formatScheduleCountdown(null, 1000, false), '未激活');
  assert.equal(formatScheduleCountdown(900, 1000, false), '即将起报');
  assert.equal(formatScheduleCountdown(1000 + 45 * 60, 1000, false), '45m 后');
  assert.equal(formatScheduleCountdown(1000 + 135 * 60, 1000, true), 'in 2h 15m');
});

test('ForecastFlow SSR markup renders rolling scheduler and alert center controls', () => {
  const html = renderToStaticMarkup(
    createElement(AppProvider, null, createElement(ForecastFlow, { onBackToSelect: () => {} })),
  );
  assert.match(html, /data-testid="forecast-schedule-btn"/);
  assert.match(html, /data-testid="forecast-alerts-btn"/);
});

test('bilinear scalar field and Marching Squares iso-contours handle absolute and delta fields', () => {
  const { report, upstreamCell, outletCell } = makeSyntheticRegionalReport();
  const northCell: RegionalCellSummary = {
    ...outletCell,
    iy: 1,
    ix: 0,
    lat: 29.5,
    lon: 115.75,
    elevation_m: 620,
    slope_fos_min: 1.55,
    routed_discharge_peak_m3s: 28,
    cell_series: {
      ...outletCell.cell_series!,
      precip_mm_h: [0.2, 0.5, 1.0, 3.0, 7.0, 5.0, 3.0, 1.5, 0.5, 0.2],
      slope_fos: [2.4, 2.3, 2.2, 1.9, 1.55, 1.6, 1.7, 1.8, 1.9, 2.0],
    },
  };
  const neCell: RegionalCellSummary = {
    ...outletCell,
    iy: 1,
    ix: 1,
    lat: 29.5,
    lon: 116.0,
    elevation_m: 260,
    slope_fos_min: 2.35,
    routed_discharge_peak_m3s: 95,
    cell_series: {
      ...outletCell.cell_series!,
      precip_mm_h: [0.1, 0.3, 0.8, 2.0, 4.0, 3.0, 2.0, 1.0, 0.3, 0.1],
      slope_fos: [2.9, 2.85, 2.8, 2.65, 2.35, 2.4, 2.5, 2.6, 2.7, 2.8],
    },
  };
  const richReport: ForecastReport = {
    ...report,
    regional: {
      ...report.regional!,
      ny: 2,
      nx: 2,
      bbox: [29.1, 115.6, 29.65, 116.15],
      polygon: [
        [29.1, 115.6],
        [29.1, 116.15],
        [29.65, 116.15],
        [29.65, 115.6],
      ],
      active_cells: 4,
      cells: [upstreamCell, outletCell, northCell, neCell],
    },
  };

  const fosField = buildRegionalScalarField({
    report: richReport,
    layer: 'fos',
    hourIdx: 4,
    valueMode: 'peak',
    rows: 24,
    cols: 28,
    latDistribution: 'linear',
  });
  assert.ok(fosField);
  assert.equal(fosField.rows, 24);
  assert.equal(fosField.cols, 28);
  assert.ok(fosField.minVal <= 1.25);
  assert.ok(fosField.maxVal >= 2.3);

  const mercField = buildRegionalScalarField({
    report: richReport,
    layer: 'precip',
    hourIdx: 4,
    valueMode: 'instant',
    rows: 16,
    cols: 16,
    latDistribution: 'mercator',
  });
  assert.ok(mercField);
  assert.ok(mercField.lats[15] > mercField.lats[0]);

  const contours = extractIsoContours(fosField, 'fos', 'peak', false);
  assert.ok(contours.length >= 2);
  assert.ok(contours.some((c) => c.isCritical && c.polylines.length > 0 && c.labelPoint != null));

  const shiftedBase: ForecastReport = {
    ...richReport,
    regional: {
      ...richReport.regional!,
      cells: richReport.regional!.cells.map((c) => ({
        ...c,
        slope_fos_min: (c.slope_fos_min ?? 1.5) + (c.iy === 0 ? -0.35 : 0.35),
      })),
    },
  };
  const deltaField = buildRegionalScalarField({
    report: richReport,
    layer: 'fos',
    hourIdx: 4,
    valueMode: 'peak',
    compareReport: shiftedBase,
    compareAlignMode: 'epoch',
    isDelta: true,
    rows: 20,
    cols: 20,
  });
  assert.ok(deltaField);
  const deltaLevels = getIsoContourLevels(
    'fos',
    'peak',
    true,
    deltaField.minVal,
    deltaField.maxVal,
  );
  assert.ok(deltaLevels.includes(0));
  const deltaContours = extractIsoContours(deltaField, 'fos', 'peak', true);
  assert.ok(deltaContours.some((c) => c.isZero));

  const redFos = continuousLayerRgba('fos', -0.55, 'instant', true);
  const blueFos = continuousLayerRgba('fos', 0.55, 'instant', true);
  assert.ok(redFos[0] > redFos[2]);
  assert.ok(blueFos[2] > blueFos[0]);
});

test('A->B spatial transect profiler builds upland-to-outlet cross-section and renders in SSR', () => {
  const { report } = makeSyntheticRegionalReport();
  const autoEndpoints = computeDefaultTransectEndpoints(report);
  assert.ok(autoEndpoints);
  const [ptA, ptB] = autoEndpoints;

  const baselineReport: ForecastReport = {
    ...report,
    regional: {
      ...report.regional!,
      cells: report.regional!.cells.map((c) => ({
        ...c,
        routed_discharge_peak_m3s: (c.routed_discharge_peak_m3s ?? 10) * 0.7,
      })),
    },
  };

  const profile = buildSpatialTransect({
    report,
    start: ptA,
    end: ptB,
    hourIdx: 4,
    activeLayer: 'discharge',
    valueMode: 'peak',
    compareReport: baselineReport,
    compareAlignMode: 'epoch',
    sampleCount: 32,
  });

  assert.equal(profile.stations.length, 32);
  assert.equal(profile.stations[0].distanceKm, 0);
  assert.equal(profile.stations[31].distanceKm, profile.totalDistanceKm);
  assert.ok(profile.totalDistanceKm > 20);
  assert.ok(profile.elevMaxM > profile.elevMinM);
  assert.ok((profile.maxDischargeM3s ?? 0) >= 80);
  assert.ok(
    profile.stations.every((st) => st.baselineLayerVal != null && st.deltaLayerVal != null),
  );

  const mapHtml = renderToStaticMarkup(
    createElement(ForecastMapCanvas, {
      en: false,
      theme: 'dark',
      config: DEFAULT_FORECAST_CONFIG,
      report,
      activeLayer: 'discharge',
      valueMode: 'peak',
      activeHourIdx: 4,
      playing: false,
      selectedCellKey: null,
      adhocPoint: null,
      basemap: 'vector',
      onBasemapChange: () => {},
      onLayerChange: () => {},
      onValueModeChange: () => {},
      onHourChange: () => {},
      onTogglePlay: () => {},
      onSelectCell: () => {},
      onPickAdhocPoint: () => {},
      transectMode: false,
      transectEndpoints: autoEndpoints,
      hoveredTransectStation: profile.stations[10],
      onToggleTransectMode: () => {},
      onPickTransectPoint: () => {},
      onApplyAutoTransect: () => {},
      onClearTransect: () => {},
    }),
  );
  assert.match(mapHtml, /data-testid="toggle-smooth-field"/);
  assert.match(mapHtml, /data-testid="toggle-iso-contours"/);
  assert.match(mapHtml, /data-testid="toggle-transect-tool"/);
  assert.match(mapHtml, /data-testid="map-transect-overlay"/);
  assert.match(mapHtml, /data-testid="map-transect-banner"/);
  assert.match(mapHtml, /data-testid="map-transect-hover-pin"/);

  const drawerHtml = renderToStaticMarkup(
    createElement(ForecastSpotDrawer, {
      en: false,
      theme: 'dark',
      report,
      selectedCell: null,
      activeHourIdx: 4,
      expanded: true,
      onToggleExpanded: () => {},
      onSelectCell: () => {},
      onHourChange: () => {},
      compareReport: baselineReport,
      compareLabel: 'Baseline',
      activeLayer: 'discharge',
      valueMode: 'peak',
      transectProfile: profile,
      hoveredTransectIdx: 10,
      onHoverTransectIdx: () => {},
      onRequestAutoTransect: () => {},
      onStartDrawTransect: () => {},
      onClearTransect: () => {},
    }),
  );
  assert.match(drawerHtml, /data-testid="spot-chart-tab-transect"/);
  assert.match(drawerHtml, /data-testid="spatial-transect-panel"/);
  assert.match(drawerHtml, /data-testid="spatial-transect-svg"/);
  assert.match(drawerHtml, /data-testid="transect-station-readout"/);
});

test('applyStormSandboxScenario preserves default identity and amplifies flood/FoS stress monotonically', () => {
  const { report } = makeSyntheticRegionalReport();
  assert.equal(isStormSandboxModified(DEFAULT_STORM_SANDBOX), false);
  assert.equal(applyStormSandboxScenario(report, DEFAULT_STORM_SANDBOX, false), report);

  const stressedSpec = {
    precipMultiplier: 2.0,
    antecedentSatOffsetPct: 15,
    stormShiftHours: 2,
    compareWithOriginal: true,
  };
  assert.equal(isStormSandboxModified(stressedSpec), true);

  const stressed = applyStormSandboxScenario(report, stressedSpec, false);
  assert.ok(
    stressed.summary.forecast_precip_total_mm > report.summary.forecast_precip_total_mm * 1.4,
    'expected stressed forecast precip total to increase substantially',
  );
  assert.ok(
    (stressed.summary.colm_runoff_peak_mm_h ?? 0) > (report.summary.colm_runoff_peak_mm_h ?? 0),
    'expected stressed peak runoff to exceed baseline',
  );
  assert.ok(
    (stressed.summary.routed_discharge_peak_m3s ?? 0) >
      (report.summary.routed_discharge_peak_m3s ?? 0),
    'expected GridRiverLakeFlow routed peak discharge to increase under stressed rainfall',
  );

  // Check timing shift moves peak hour later by ~2 hours
  const origPeakIdx = report.series.precip_mm_h.indexOf(Math.max(...report.series.precip_mm_h));
  const newPeakIdx = stressed.series.precip_mm_h.indexOf(Math.max(...stressed.series.precip_mm_h));
  assert.ok(
    newPeakIdx >= origPeakIdx + 1,
    `expected shifted peak >= ${origPeakIdx + 1}, got ${newPeakIdx}`,
  );

  // Check infinite-slope FoS drops cleanly with rising saturation
  const fosDry = computeInfiniteSlopeFos(4.0, 35);
  const fosWet = computeInfiniteSlopeFos(4.0, 92);
  assert.ok(fosWet < fosDry && fosWet >= 0.4 && fosDry <= 5.0);
});

test('computeCriticalRainfallIdAnalysis builds ordered I-D envelopes, detects exceedances, and formats CSV', () => {
  const { report, upstreamCell } = makeSyntheticRegionalReport();
  const stressed = applyStormSandboxScenario(
    report,
    {
      precipMultiplier: 2.2,
      antecedentSatOffsetPct: 15,
      stormShiftHours: 0,
      compareWithOriginal: true,
    },
    false,
  );
  const analysis = computeCriticalRainfallIdAnalysis({
    report: stressed,
    selectedCell:
      stressed.regional?.cells.find((c) => c.iy === upstreamCell.iy && c.ix === upstreamCell.ix) ??
      upstreamCell,
    baselineReport: report,
    en: false,
  });

  assert.ok(analysis.points.length >= 6);
  for (const pt of analysis.points) {
    assert.ok(pt.watchThreshMmH < pt.warnThreshMmH);
    assert.ok(pt.warnThreshMmH < pt.dangerThreshMmH);
    assert.ok(pt.baselineIntensityMmH != null);
    assert.ok(pt.maxIntensityMmH >= (pt.baselineIntensityMmH ?? 0));
  }
  assert.ok(analysis.maxWarningRatio > 0);
  const csv = formatCriticalIdCsv(analysis);
  assert.match(csv, /^duration_h,max_intensity_mm_h,/);
  assert.match(csv, /\n1,/);
});

test('buildDefaultBasinExposures, evaluateExposureImpacts, formatExposuresCsv & briefing markdown extras work end-to-end', () => {
  const { report } = makeSyntheticRegionalReport();
  const stressed = applyStormSandboxScenario(
    report,
    {
      precipMultiplier: 1.8,
      antecedentSatOffsetPct: 15,
      stormShiftHours: 0,
      compareWithOriginal: true,
    },
    false,
  );
  const seeded = buildDefaultBasinExposures(stressed, false);
  assert.ok(seeded.length >= 3);

  const customBridge: ForecastExposurePoint = {
    id: 'exp_test_bridge',
    name: '下游警戒桥',
    category: 'bridge',
    lat: 29.0,
    lon: 116.0,
    population: 500,
    warnDischargeM3s: 40,
    warnFos: 1.45,
    warnPrecipMmH: 8,
  };
  const assessments = evaluateExposureImpacts(stressed, [customBridge, ...seeded]);
  assert.equal(assessments.length, seeded.length + 1);
  const bridgeHit = assessments.find((a) => a.exposure.id === 'exp_test_bridge');
  assert.ok(bridgeHit);
  assert.ok(bridgeHit.peakLevel !== 'normal');
  assert.ok(bridgeHit.firstWatchLeadH != null);
  assert.match(bridgeHit.arrivalSummaryZh, /T\+\d+h/);

  const csv = formatExposuresCsv(assessments);
  assert.match(csv, /^id,name,category,lat,lon,population,peak_level,/);
  assert.match(csv, /exp_test_bridge/);

  const md = formatBriefingMarkdown(stressed, 'GridRiverLakeFlow Test', false, {
    sandbox: {
      precipMultiplier: 1.8,
      antecedentSatOffsetPct: 15,
      stormShiftHours: 0,
      compareWithOriginal: true,
    },
    exposureAssessments: assessments,
    criticalId: computeCriticalRainfallIdAnalysis({ report: stressed, baselineReport: report }),
  });
  assert.match(md, /暴雨情景假设推演/);
  assert.match(md, /滑坡临界雨量 I–D 阈值判据/);
  assert.match(md, /重点承灾点暴露影响与风险到达时刻/);
  assert.match(md, /下游警戒桥/);
});

test('SSR renders ForecastMapCanvas exposure pins/banners and ForecastSpotDrawer Critical I-D subtab', () => {
  const { report, outletCell } = makeSyntheticRegionalReport();
  const sandboxSpec = {
    precipMultiplier: 1.75,
    antecedentSatOffsetPct: 10,
    stormShiftHours: 0,
    compareWithOriginal: true,
  };
  const stressed = applyStormSandboxScenario(report, sandboxSpec, false);
  const seeded = buildDefaultBasinExposures(stressed, false);
  const assessments = evaluateExposureImpacts(stressed, seeded);

  const mapHtml = renderToStaticMarkup(
    createElement(ForecastMapCanvas, {
      en: false,
      theme: 'dark',
      config: { ...DEFAULT_FORECAST_CONFIG, spatialMode: 'watershed' },
      report: stressed,
      activeLayer: 'discharge',
      valueMode: 'peak',
      activeHourIdx: 4,
      playing: false,
      selectedCellKey: `${outletCell.iy},${outletCell.ix}`,
      adhocPoint: null,
      basemap: 'vector',
      onBasemapChange: () => {},
      onLayerChange: () => {},
      onValueModeChange: () => {},
      onHourChange: () => {},
      onTogglePlay: () => {},
      onSelectCell: () => {},
      onPickAdhocPoint: () => {},
      onLaunchPointAt: () => {},
      compareReport: report,
      compareLabel: '1.0× 原预报',
      compareIsSandboxBaseline: true,
      sandboxSpec,
      onResetSandbox: () => {},
      exposures: assessments,
      selectedExposureId: assessments[0]?.exposure.id ?? null,
      exposurePinMode: true,
      onToggleExposurePinMode: () => {},
      onPickExposureLocation: () => {},
      onSelectExposure: () => {},
    }),
  );
  assert.match(mapHtml, /data-testid="map-exposure-pins"/);
  assert.match(mapHtml, /data-testid="map-sandbox-banner"/);
  assert.match(mapHtml, /data-testid="map-exposure-banner"/);
  assert.match(mapHtml, /data-testid="toggle-exposure-pin-mode"/);

  const drawerHtml = renderToStaticMarkup(
    createElement(ForecastSpotDrawer, {
      en: false,
      theme: 'dark',
      report: stressed,
      selectedCell:
        stressed.regional?.cells.find((c) => c.iy === outletCell.iy && c.ix === outletCell.ix) ??
        outletCell,
      activeHourIdx: 4,
      expanded: true,
      onToggleExpanded: () => {},
      onSelectCell: () => {},
      onHourChange: () => {},
      compareReport: report,
      compareLabel: '1.0× 原预报',
      activeLayer: 'discharge',
      valueMode: 'peak',
    }),
  );
  assert.match(drawerHtml, /data-testid="spot-chart-tab-id_curve"/);
});

test('hydro_ensemble formatters, sandbox propagation, briefing export, and SSR views work end-to-end', () => {
  const { report } = makeSyntheticRegionalReport();
  const hydroEnsemble: HydroEnsembleSpread = {
    propagation_mode: 'colm_full_nonlinear',
    member_count: 3,
    discharge_p10_m3s: [null, 18, 22, 50, 95, 112, 84, 58, 35, 22],
    discharge_p50_m3s: [null, 21, 29, 65, 140, 165, 120, 82, 48, 31],
    discharge_p90_m3s: [null, 26, 36, 88, 196, 228, 164, 112, 65, 42],
    runoff_p10_mm_h: [0.1, 0.2, 0.5, 1.4, 4.1, 3.6, 2.2, 1.1, 0.5, 0.2],
    runoff_p50_mm_h: [0.2, 0.3, 0.8, 2.0, 6.1, 5.2, 3.4, 1.8, 0.9, 0.4],
    runoff_p90_mm_h: [0.3, 0.4, 1.2, 3.0, 8.8, 7.6, 5.0, 2.7, 1.3, 0.6],
    peak_discharge_quantiles_m3s: [112.0, 165.0, 228.0],
    min_fos_quantiles: [1.05, 1.18, 1.32],
    prob_warning_or_higher_pct: 66.7,
    prob_danger_pct: 33.3,
    members: [
      {
        member_id: 'ifs_ens_p10',
        weight: 0.25,
        forecast_precip_total_mm: 34.0,
        peak_runoff_mm_h: 4.1,
        peak_discharge_m3s: 112.0,
        peak_soil_sat_pct: 80.5,
        min_slope_fos: 1.32,
        overall_risk_level: 'watch',
        overall_risk_score: 42,
      },
      {
        member_id: 'ifs_ens_p50',
        weight: 0.5,
        forecast_precip_total_mm: 52.4,
        peak_runoff_mm_h: 6.1,
        peak_discharge_m3s: 165.0,
        peak_soil_sat_pct: 88.2,
        min_slope_fos: 1.18,
        overall_risk_level: 'warning',
        overall_risk_score: 64,
      },
      {
        member_id: 'ifs_ens_p90',
        weight: 0.25,
        forecast_precip_total_mm: 76.5,
        peak_runoff_mm_h: 8.8,
        peak_discharge_m3s: 228.0,
        peak_soil_sat_pct: 94.0,
        min_slope_fos: 1.05,
        overall_risk_level: 'danger',
        overall_risk_score: 86,
      },
    ],
  };

  assert.equal(formatEnsembleMemberLabel('ifs_ens_p90', false), 'IFS-ENS P90 上分位');
  assert.equal(formatEnsembleMemberLabel('ifs_ens_p90', true), 'IFS-ENS P90 (Wet/High)');
  assert.equal(formatHydroPropagationBadge('colm_full_nonlinear', false).tone, 'tone-ok');
  assert.equal(formatHydroPropagationBadge('grid_riverlake_nonlinear', true).tone, 'tone-accent');

  const ensReport: ForecastReport = {
    ...report,
    source_id: 'ecmwf_ifs_ens',
    source_label: 'ECMWF IFS-ENS',
    summary: {
      ...report.summary,
      ensemble_member_count: 51,
      forecast_precip_p10_mm: 34.0,
      forecast_precip_p50_mm: 52.4,
      forecast_precip_p90_mm: 76.5,
      prob_24h_ge25_pct: 72,
      prob_24h_ge50_pct: 36,
    },
    hydro_ensemble: hydroEnsemble,
  };

  const mdZh = formatBriefingMarkdown(ensReport, 'CoLM-rs', false);
  assert.match(mdZh, /集合水文非线性传播与成员离散诊断/);
  assert.match(mdZh, /IFS-ENS P90 上分位/);
  assert.match(mdZh, /112\.0 \/ 165\.0 \/ 228\.0 m³\/s/);

  const mdEn = formatBriefingMarkdown(ensReport, 'CoLM-rs', true);
  assert.match(mdEn, /Nonlinear Hydrological Ensemble Propagation/);
  assert.match(mdEn, /IFS-ENS P10 \(Dry\/Low\)/);

  const stressed = applyStormSandboxScenario(
    ensReport,
    {
      precipMultiplier: 1.8,
      antecedentSatOffsetPct: 0,
      stormShiftHours: 0,
      compareWithOriginal: true,
    },
    false,
  );
  assert.ok(stressed.hydro_ensemble);
  assert.equal(stressed.hydro_ensemble.discharge_p10_m3s[0], null);
  assert.ok(
    (stressed.hydro_ensemble.discharge_p90_m3s[5] ?? 0) >
      (ensReport.hydro_ensemble?.discharge_p90_m3s[5] ?? 0),
  );
  assert.ok(
    (stressed.hydro_ensemble.peak_discharge_quantiles_m3s?.[2] ?? 0) >
      (ensReport.hydro_ensemble?.peak_discharge_quantiles_m3s?.[2] ?? 0),
  );
  assert.ok(
    stressed.hydro_ensemble.members[2].forecast_precip_total_mm >
      ensReport.hydro_ensemble!.members[2].forecast_precip_total_mm,
  );

  const drawerHtml = renderToStaticMarkup(
    createElement(ForecastSpotDrawer, {
      en: false,
      theme: 'dark',
      report: ensReport,
      selectedCell: null,
      activeHourIdx: 4,
      expanded: true,
      onToggleExpanded: () => {},
      onSelectCell: () => {},
      onHourChange: () => {},
    }),
  );
  assert.match(drawerHtml, /data-testid="spot-chart-tab-hydro_ens"/);
  assert.match(drawerHtml, /集合洪峰包络/);

  const dashHtml = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'dark',
      report: ensReport,
      modelName: 'CoLM-rs',
      config: DEFAULT_FORECAST_CONFIG,
      savedRuns: [],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(dashHtml, /data-testid="dashboard-hydro-ensemble-panel"/);
  assert.match(dashHtml, /IFS-ENS P90 上分位/);
  assert.match(dashHtml, /全成员 CoLM \+ 河湖流非线性传播/);
});

test('discharge adaptive precision, 5-member ensemble labels, spatial ensemble layers, and gauge verification', () => {
  assert.equal(formatDischargeM3s(0), '0');
  assert.equal(formatDischargeM3s(0.03), '0.030');
  assert.equal(formatDischargeM3s(2.456), '2.46');
  assert.equal(formatDischargeM3s(45.67), '45.7');
  assert.equal(formatDischargeM3s(235.4), '235');

  assert.equal(formatEnsembleMemberLabel('ifs_ens_p25', false), 'IFS-ENS P25 偏枯分位');
  assert.equal(formatEnsembleMemberLabel('ifs_ens_p25', true), 'IFS-ENS P25 (Low-Mid)');
  assert.equal(formatEnsembleMemberLabel('ifs_ens_p75', false), 'IFS-ENS P75 偏丰分位');
  assert.equal(formatEnsembleMemberLabel('ifs_ens_p75', true), 'IFS-ENS P75 (Mid-High)');

  const probOpt = SPATIAL_LAYER_OPTIONS.find((o) => o.id === 'ens_prob');
  const spreadOpt = SPATIAL_LAYER_OPTIONS.find((o) => o.id === 'ens_spread');
  assert.equal(probOpt?.requiresEnsemble, true);
  assert.equal(spreadOpt?.requiresEnsemble, true);

  const { report, outletCell } = makeSyntheticRegionalReport();
  const ensCell: RegionalCellSummary = {
    ...outletCell,
    prob_24h_ge25_pct: 64,
    prob_hydro_exceed_pct: 75,
    ensemble_discharge_p10_m3s: 120.5,
    ensemble_discharge_p90_m3s: 210.5,
  };
  assert.equal(regionalCellValueAtHour(ensCell, 'ens_prob', 5, 'peak', report), 75);
  assert.equal(regionalCellValueAtHour(ensCell, 'ens_spread', 5, 'peak', report), 90);
  assert.equal(formatLayerValue('ens_prob', 75), '75');
  assert.equal(formatLayerValue('ens_spread', 0.045), '0.045');
  assert.ok(layerColorScale('ens_prob', 75, 'peak').startsWith('#'));
  assert.ok(layerColorScale('ens_spread', 90, 'peak').startsWith('#'));
  assert.equal(continuousLayerRgba('ens_prob', 75, 'peak', false).length, 4);
  assert.equal(continuousLayerRgba('ens_spread', 90, 'peak', true).length, 4);
  assert.ok(getIsoContourLevels('ens_prob', 'peak', false, 10, 95).length >= 2);
  assert.ok(getIsoContourLevels('ens_spread', 'peak', false, 0, 100).length >= 2);

  const schedJob = buildScheduleJobSpecFromConfig(DEFAULT_FORECAST_CONFIG, null, false);
  const restoredCfg = applyScheduleJobSpecToConfig(
    { ...DEFAULT_FORECAST_CONFIG, siteName: 'Temp', forecastDays: 14 },
    { ...schedJob, siteName: 'SchedBasin', forecastDays: 7 },
  );
  assert.equal(restoredCfg.siteName, 'SchedBasin');
  assert.equal(restoredCfg.forecastDays, 7);

  const simQ = report.series.routed_discharge_m3s ?? [];
  const demoCsv = buildDemoObservationCsv(report.series.time_iso, simQ);
  const obsPoints = parseObservationCsv(demoCsv);
  assert.equal(obsPoints.length, report.series.time_iso.length);

  const ver = computeHydroVerification(report.series.epoch_s, simQ, obsPoints, {
    p10: simQ.map((v) => v * 0.8),
    p50: simQ,
    p90: simQ.map((v) => v * 1.25),
  });
  assert.equal(ver.matchedCount, report.series.time_iso.length);
  assert.ok((ver.nse ?? 0) > 0.8, `expected NSE > 0.8, got ${ver.nse}`);
  assert.ok((ver.kge ?? 0) > 0.8, `expected KGE > 0.8, got ${ver.kge}`);
  assert.ok(Number.isFinite(ver.rmseM3s));
  assert.ok(Number.isFinite(ver.peakTimingDeltaHours));
  assert.ok((ver.meanCrpsM3s ?? -1) >= 0);

  const drawerHtml = renderToStaticMarkup(
    createElement(ForecastSpotDrawer, {
      en: false,
      theme: 'dark',
      report,
      selectedCell: null,
      activeHourIdx: 4,
      expanded: true,
      onToggleExpanded: () => {},
      onSelectCell: () => {},
      onHourChange: () => {},
    }),
  );
  assert.match(drawerHtml, /data-testid="spot-chart-tab-verify"/);
  assert.match(drawerHtml, /实测水文检验/);
});

test('multi-variable station verification auto-selects non-zero winter signal, handles negative temps, and persists in drawer/briefing', () => {
  const { report } = makeSyntheticRegionalReport();
  const n = report.series.epoch_s.length;
  const winterReport: ForecastReport = {
    ...report,
    site_name: 'CN-Cng Dry Winter',
    series: {
      ...report.series,
      routed_discharge_m3s: new Array(n).fill(0),
      runoff_proxy_mm_h: new Array(n).fill(0),
      colm_rnof_mm_h: new Array(n).fill(0),
      colm_scv_mm: new Array(n).fill(0),
      colm_h2osoi_surf_m3m3: new Array(n).fill(0.14),
      colm_t_grnd_c: Array.from({ length: n }, (_, i) => -8.5 + 4.2 * Math.sin(i * 0.5)),
    },
  };

  const expectedStationKey = buildObservationStationKey('CN-Cng Dry Winter', 44.59, 123.51, 'temp');
  assert.match(expectedStationKey, /^cn-cng-dry-winter_4459N_12351E_[0-9a-f]{8}__temp$/);
  const gzKey = buildObservationStationKey('广州站', 23.13, 113.26, 'discharge');
  const bjKey = buildObservationStationKey('北京站', 39.9, 116.4, 'discharge');
  assert.notEqual(gzKey, bjKey);
  assert.match(gzKey, /^site_2313N_11326E_[0-9a-f]{8}__discharge$/);
  assert.match(bjKey, /^site_3990N_11640E_[0-9a-f]{8}__discharge$/);

  const simTemp = extractSimVerifySeries(winterReport.series, 'temp', true);
  const tempCsv = buildDemoObservationCsv(winterReport.series.time_iso, simTemp, 'temp');
  assert.match(tempCsv, /^time_iso,obs_temp_c/);
  assert.equal(parseObservationCsv(tempCsv, { allowNegative: false }).length, 0);
  const tempObs = parseObservationCsv(tempCsv, { allowNegative: true });
  assert.equal(tempObs.length, n);

  const tempVer = computeHydroVerification(winterReport.series.epoch_s, simTemp, tempObs, null, {
    variable: 'temp',
  });
  assert.equal(tempVer.matchedCount, n);
  assert.ok((tempVer.nse ?? 0) > 0.7, `expected finite temp NSE > 0.7, got ${tempVer.nse}`);
  assert.ok((tempVer.kge ?? 0) > 0.7, `expected Kelvin-beta KGE > 0.7, got ${tempVer.kge}`);
  assert.ok(tempVer.mae != null && Number.isFinite(tempVer.mae));
  assert.ok(tempVer.meanBias != null && Number.isFinite(tempVer.meanBias));
  assert.equal(tempVer.pbiasPct, null);
  assert.equal(tempVer.peakRelErrorPct, null);

  const smReport: ForecastReport = {
    ...winterReport,
    series: {
      ...winterReport.series,
      colm_h2osoi_surf_m3m3: Array.from({ length: n }, (_, i) => 0.16 + 0.015 * Math.sin(i * 0.4)),
    },
  };
  assert.equal(selectDefaultVerifyVariable(smReport.series, true), 'soil_moisture');

  const md = formatBriefingMarkdown(winterReport, 'CoLM-rs', false, {
    verification: {
      variable: 'temp',
      stationKey: expectedStationKey,
      summary: tempVer,
    },
  });
  assert.match(md, /## 实测站点检验评估/);
  assert.ok(md.includes(expectedStationKey));

  const savedRec: ForecastObservationRecord = {
    stationKey: expectedStationKey,
    siteName: 'CN-Cng Dry Winter',
    lat: winterReport.latitude,
    lon: winterReport.longitude,
    variable: 'temp',
    csvText: tempCsv,
    updatedAtIso: '2026-11-15T12:00:00Z',
  };
  const bjCrossObs: ForecastObservationRecord = {
    stationKey: bjKey,
    siteName: '北京站',
    lat: 39.9,
    lon: 116.4,
    variable: 'discharge',
    csvText: 'time_iso,obs_discharge_m3s\n2026-11-15T00:00,99.0\n',
    updatedAtIso: '2026-11-15T12:00:00Z',
  };
  const gzReport: ForecastReport = {
    ...winterReport,
    site_name: '广州站',
    latitude: 23.13,
    longitude: 113.26,
  };
  const gzDrawerHtml = renderToStaticMarkup(
    createElement(ForecastSpotDrawer, {
      en: false,
      theme: 'dark',
      report: gzReport,
      selectedCell: null,
      activeHourIdx: 3,
      expanded: true,
      initialChartTab: 'verify',
      savedObservations: [bjCrossObs],
      onToggleExpanded: () => {},
      onSelectCell: () => {},
      onHourChange: () => {},
    }),
  );
  assert.doesNotMatch(gzDrawerHtml, /北京站/);
  const verifyHtml = renderToStaticMarkup(
    createElement(ForecastSpotDrawer, {
      en: false,
      theme: 'dark',
      report: winterReport,
      selectedCell: null,
      activeHourIdx: 3,
      expanded: true,
      initialChartTab: 'verify',
      savedObservations: [savedRec],
      onToggleExpanded: () => {},
      onSelectCell: () => {},
      onHourChange: () => {},
    }),
  );
  assert.match(verifyHtml, /data-testid="verify-var-discharge"/);
  assert.match(verifyHtml, /data-testid="verify-var-soil_moisture"/);
  assert.match(verifyHtml, /data-testid="verify-var-temp"/);
  assert.match(verifyHtml, /data-testid="verify-save-obs-btn"/);
  assert.match(verifyHtml, /data-testid="verify-saved-badge"/);
  assert.match(verifyHtml, /MAE \(°C\)/);

  const sampleAlert: ForecastAlertRecord = {
    id: 'al-exp-1',
    createdAtIso: '2026-11-15T12:00:00Z',
    runId: 'run-1',
    siteName: winterReport.site_name,
    sourceLabel: 'ECMWF',
    hazardType: 'flood',
    level: 'danger',
    score: 82,
    title: 'Exposure Breach',
    detail: 'Dam breached threshold',
    webhookAttempted: false,
    webhookDelivered: false,
    acknowledged: false,
    exposureBreaches: [
      {
        exposureId: 'exp-1',
        name: 'Zipingpu Dam',
        category: 'reservoir',
        level: 'danger',
        leadHours: 4,
        peakDischargeM3s: 420,
        maxPrecipMmH: 28,
        reasonZh: '流量超阈值',
        reasonEn: 'Q exceeds threshold',
      },
    ],
  };
  assert.equal(sampleAlert.exposureBreaches?.[0].leadHours, 4);
});

test('verification respects explicit time zones and rejects observations outside the window', () => {
  const times = ['2026-11-16T08:00:00Z', '2026-11-16T09:00:00Z'];
  const epochs = times.map((time) => Date.parse(time) / 1000);
  const outside = parseObservationCsv(
    'time_iso,discharge_m3s\n2026-11-16T08:00:00+08:00,10\n2026-11-16T09:00:00+08:00,20\n',
  );
  const rejected = computeHydroVerification(epochs, [10, 20], outside);
  assert.equal(rejected.matchedCount, 0);
  assert.equal(rejected.nse, null);
  for (const labels of [
    ['2026-11-16T16:00:00+08:00', '2026-11-16T17:00:00+08:00'],
    ['2026-11-16T08:00:00Z', '2026-11-16T09:00:00Z'],
    ['2026-11-16 08:00:00', '2026-11-16 09:00:00'],
  ]) {
    const obs = parseObservationCsv(`time_iso,discharge_m3s\n${labels[0]},10\n${labels[1]},20\n`);
    const matched = computeHydroVerification(epochs, [10, 20], obs);
    assert.equal(matched.matchedCount, 2);
    assert.equal(matched.nse, 1);
  }
});

test('cell verification does not score observations against the domain ensemble', () => {
  const { report, upstreamCell } = makeSyntheticRegionalReport();
  const values = Array(report.series.epoch_s.length).fill(1000);
  report.hydro_ensemble = {
    propagation_mode: 'colm_full_nonlinear',
    member_count: 3,
    discharge_p10_m3s: values,
    discharge_p50_m3s: values,
    discharge_p90_m3s: values,
    runoff_p10_mm_h: values,
    runoff_p50_mm_h: values,
    runoff_p90_mm_h: values,
    peak_discharge_quantiles_m3s: [1000, 1000, 1000],
    min_fos_quantiles: [1, 1, 1],
    prob_warning_or_higher_pct: 100,
    prob_danger_pct: 100,
    members: [],
  };
  for (const selectedCell of [null, upstreamCell]) {
    const name = selectedCell ? `${report.site_name}_cell_0_0` : report.site_name;
    const lat = selectedCell?.lat ?? report.latitude;
    const lon = selectedCell?.lon ?? report.longitude;
    const series = selectedCell ? buildCellSpotSeries(report, selectedCell) : report.series;
    const html = renderToStaticMarkup(
      createElement(ForecastSpotDrawer, {
        en: true,
        theme: 'dark',
        report,
        selectedCell,
        activeHourIdx: 4,
        expanded: true,
        initialChartTab: 'verify',
        onToggleExpanded: () => {},
        onSelectCell: () => {},
        onHourChange: () => {},
        savedObservations: [
          {
            stationKey: buildObservationStationKey(name, lat, lon, 'discharge'),
            siteName: name,
            lat,
            lon,
            variable: 'discharge',
            csvText: buildDemoObservationCsv(series.time_iso, series.routed_discharge_m3s ?? []),
          },
        ],
      }),
    );
    assert.match(html, /Matched 10 hourly steps/);
    if (selectedCell) assert.doesNotMatch(html, /CRPS \(m³\/s\)/);
    else assert.match(html, /CRPS \(m³\/s\)/);
  }
});

test('legacy observations restore only for the same named station and coordinates', () => {
  const { report } = makeSyntheticRegionalReport();
  report.site_name = '广州站';
  report.latitude = 23.13;
  report.longitude = 113.26;
  const csvText = buildDemoObservationCsv(
    report.series.time_iso,
    report.series.routed_discharge_m3s ?? [],
  );
  for (const [siteName, lat, shouldMatch] of [
    ['广州站', 23.13, true],
    ['广州站', 23.14, false],
    ['邻近站', 23.131, false],
    ['北京站', 39.9, false],
  ] as const) {
    const html = renderToStaticMarkup(
      createElement(ForecastSpotDrawer, {
        en: true,
        theme: 'dark',
        report,
        selectedCell: null,
        activeHourIdx: 4,
        expanded: true,
        initialChartTab: 'verify',
        onToggleExpanded: () => {},
        onSelectCell: () => {},
        onHourChange: () => {},
        savedObservations: [
          {
            stationKey: 'site__discharge',
            siteName,
            lat,
            lon: 113.26,
            variable: 'discharge',
            csvText,
          },
        ],
      }),
    );
    if (shouldMatch) assert.match(html, /Matched 10 hourly steps/);
    else assert.doesNotMatch(html, /Matched 10 hourly steps/);
  }
  assert.notEqual(
    buildObservationStationKey('同名站', 23.13, 113.26, 'discharge'),
    buildObservationStationKey('同名站', 39.9, 116.4, 'discharge'),
  );
});

test('desktop forecast sends the explicit rawdata override through the checked IPC contract', async () => {
  const originalWindow = (globalThis as { window?: unknown }).window;
  const calls: Record<string, unknown>[] = [];
  let unlistened = 0;
  (globalThis as { window?: unknown }).window = {
    __TAURI__: {
      core: {
        invoke: async (command: string, args: Record<string, unknown>) => {
          assert.equal(command, 'run_forecast_analysis');
          calls.push(args);
          throw new Error('stop before starting a model');
        },
      },
      event: {
        listen: async () => () => {
          unlistened += 1;
        },
      },
    },
  };
  try {
    for (const rawdataPath of [' /specific/dataset ', '']) {
      await assert.rejects(
        executeForecastSimulation({
          config: { ...DEFAULT_FORECAST_CONFIG, rawdataPath },
          model: buildForecastModelCatalog([], null)[0],
          sourceLabel: 'IFS',
          dstPath: '/tmp/forecast-regression.nc',
          lat: 23.13,
          lon: 113.26,
        }),
        /stop before starting a model/,
      );
    }
    assert.equal(calls[0].rawdataPath, '/specific/dataset');
    assert.equal(calls[1].rawdataPath, undefined);
    assert.equal(unlistened, 2);
  } finally {
    if (originalWindow === undefined) delete (globalThis as { window?: unknown }).window;
    else (globalThis as { window?: unknown }).window = originalWindow;
  }
});

test('warm restart placeholders stay absent from verification and CSV while weather remains available', () => {
  const { report, upstreamCell } = makeSyntheticRegionalReport();
  const series = { ...report.series, colm_valid_from_epoch_s: report.series.epoch_s[3] };
  assert.equal(isColmValueValid(series, 2), false);
  assert.equal(isColmValueValid(series, 3), true);
  assert.deepEqual(maskInvalidColmValues(series, [0, 0, 0, 4]), [null, null, null, 4]);
  for (const variable of ['discharge', 'runoff', 'soil_moisture', 'swe', 'temp'] as const) {
    const values = extractSimVerifySeries(series, variable, true);
    assert.deepEqual(values.slice(0, 3), [null, null, null]);
  }
  assert.deepEqual(
    extractSimVerifySeries({ ...series, colm_t_grnd_c: undefined }, 'temp', true),
    series.temp_c,
  );
  assert.equal(
    extractSimVerifySeries(report.series, 'runoff', true)[0],
    report.series.colm_rnof_mm_h?.[0],
  );
  const rows = formatHourlyCsv({ ...report, series })
    .trim()
    .split('\n')
    .map((row) => row.split(','));
  const runoffColumn = rows[0].indexOf('colm_rnof_mm_h');
  assert.notEqual(runoffColumn, -1);
  assert.equal(rows[1][runoffColumn], '');
  assert.equal(rows[4][runoffColumn], String(series.colm_rnof_mm_h?.[3]));
  assert.equal(rows[1][rows[0].indexOf('temp_c')], String(series.temp_c[0]));
  const cell = {
    ...upstreamCell,
    cell_series: { ...upstreamCell.cell_series!, colm_valid_from_epoch_s: series.epoch_s[5] },
  };
  assert.equal(
    buildCellSpotSeries({ ...report, series }, cell).colm_valid_from_epoch_s,
    series.epoch_s[5],
  );
});

test('saving and deleting restored legacy observations sends their original storage key', () => {
  const { report } = makeSyntheticRegionalReport();
  const legacyKey = 'site__discharge';
  const saved: string[] = [];
  const deleted: string[] = [];
  const source = readFileSync(new URL('./ForecastSpotDrawer.tsx', import.meta.url), 'utf8')
    .replace(/^import\b[\s\S]*?;\n/gm, '')
    .replace('export default function', 'function');
  const code = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.React },
  }).outputText;
  type Tree = { props: Record<string, unknown>; children: unknown[] };
  const env = {
    ...forecastModel,
    React: {
      createElement: (_type: unknown, props: Tree['props'], ...children: unknown[]): Tree => ({
        props: props ?? {},
        children,
      }),
    },
    ForecastLineChart: 'chart',
    useState: (value: unknown) => [typeof value === 'function' ? value() : value, () => {}],
    useMemo: (fn: () => unknown) => fn(),
    useEffect: () => {},
    useRef: (current: unknown) => ({ current }),
  };
  const Drawer = new Function(
    ...Object.keys(env),
    `${code.replace(/export \{\};?/g, '')}; return ForecastSpotDrawer;`,
  )(...Object.values(env));
  const tree = Drawer({
    en: true,
    theme: 'dark',
    report,
    selectedCell: null,
    activeHourIdx: 4,
    expanded: true,
    initialChartTab: 'verify',
    onToggleExpanded: () => {},
    onSelectCell: () => {},
    onHourChange: () => {},
    savedObservations: [
      {
        stationKey: legacyKey,
        siteName: report.site_name,
        lat: report.latitude,
        lon: report.longitude,
        variable: 'discharge',
        csvText: buildDemoObservationCsv(
          report.series.time_iso,
          report.series.routed_discharge_m3s!,
        ),
      },
    ],
    onSaveObservation: (record: { stationKey: string }) => saved.push(record.stationKey),
    onDeleteObservation: (key: string) => deleted.push(key),
  });
  const buttons = new Map<string, () => void>();
  const visit = (node: unknown): void => {
    if (Array.isArray(node)) {
      node.forEach(visit);
      return;
    }
    if (node == null || typeof node !== 'object') return;
    const item = node as Tree;
    if (item.props?.['data-testid'])
      buttons.set(String(item.props['data-testid']), item.props.onClick as () => void);
    item.children?.forEach(visit);
  };
  visit(tree);
  buttons.get('verify-save-obs-btn')!();
  buttons.get('verify-clear-obs-btn')!();
  assert.deepEqual(saved, [legacyKey]);
  assert.deepEqual(deleted, [legacyKey]);
});
