import test from 'node:test';
import assert from 'node:assert/strict';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import ForecastWizard from './ForecastWizard';
import ForecastDashboard from './ForecastDashboard';
import ForecastStage from './ForecastStage';
import GeoPreviewMap from './GeoPreviewMap';
import {
  DEFAULT_FORECAST_CONFIG,
  FORECAST_HARD_MAX_CELLS,
  FORECAST_SOURCES,
  IGBP_LANDTYPE_OPTIONS,
  SITE_PRESETS,
  appendWatershedVertexPatch,
  buildForecastModelCatalog,
  buildRegionalScalarField,
  buildScheduleJobSpecFromConfig,
  compareRegionalCells,
  computeRegionalGridAxes,
  continuousLayerRgba,
  estimateRegionalMesh,
  expectedForcingFilename,
  expectedForcingPath,
  extractIsoContours,
  extractSpotSoilProfile,
  formatBriefingMarkdown,
  formatHourlyCsv,
  formatLayerValue,
  formatRegionalCellMetricText,
  formatRegionalCellsCsv,
  formatRegionalGeoJson,
  getIsoContourLevels,
  getLayerLegendStops,
  igbpLandtypeLabel,
  layerColorScale,
  loadSavedForecastRuns,
  overallRiskLevel,
  parseGeoJsonWatershed,
  parseImportedForecastReport,
  pointInPolygonLatLon,
  polygonBboxPatch,
  recenterRegionalPatch,
  regionalCellValueAtHour,
  regionalFlowEdges,
  regionalMetricOptions,
  resolvedForcingHostDir,
  resolvedForcingHostPath,
  restoreConfigFromSavedRun,
  saveForecastRun,
  summarizeForcingVariables,
  surfaceSourceLabel,
  traceCellHydroTopology,
  validateForecastTarget,
  validateRegionalBounds,
  type ForecastReport,
  type ForecastSeries,
  type RegionalCellSummary,
  type RegionalSummary,
  type SavedForecastRun,
} from './forecast-model';
import type { FrozenRevision } from '../../lib/types';

function sampleReport(): ForecastReport {
  return {
    site_name: 'CN-Cng',
    source_id: 'ecmwf_ifs025',
    source_label: 'ECMWF IFS 0.25° Deterministic',
    latitude: 41.79,
    longitude: 115.75,
    past_days: 5,
    forecast_days: 3,
    generated_at_iso: '2026-11-12T03:00:00Z',
    forcing_nc_path:
      'forcing/CN-Cng_41.79N_115.75E_openmeteo-ifs_0.25deg_1h_init20261112T03Z_p5d_f3d_forcing.nc',
    summary: {
      t0_index: 2,
      t0_time: '2026-11-12T00:00',
      t0_epoch_s: 1794441600,
      past_hours: 2,
      forecast_hours: 2,
      past_precip_total_mm: 2.5,
      forecast_precip_total_mm: 31.2,
      max_precip_1h_mm: 18.4,
      max_precip_1h_time: '2026-11-12T01:00',
      max_precip_24h_mm: 31.2,
      max_precip_24h_time: '2026-11-12T01:00',
      temp_min_c: -2.1,
      temp_max_c: 6.4,
      wind_max_ms: 8.5,
      api_at_t0_mm: 14.2,
      api_peak_forecast_mm: 42.6,
      saturation_peak_pct: 71.7,
      zero_crossings_forecast: 2,
      max_dry_spell_hours: 1,
      rainy_hours_forecast: 2,
      mean_sw_down_w_m2: 210.5,
      mean_lw_down_w_m2: 295.4,
      colm_executed: true,
      colm_case_dir: '/Users/demo/CoLM-disaster-runs/CN-Cng',
      colm_runtime_ms: 412,
      colm_landtype: 10,
      colm_runoff_scheme: 3,
      colm_runoff_total_mm: 8.45,
      colm_runoff_peak_mm_h: 4.12,
      colm_runoff_peak_time: '2026-11-12T01:00',
      colm_soil_surf_peak_m3m3: 0.421,
      colm_soil_sat_peak_pct: 82.4,
      colm_soil_sat_peak_time: '2026-11-12T01:00',
      colm_scv_peak_mm: 0.0,
      colm_snowmelt_max_24h_mm: 0.0,
    },
    hazards: [
      {
        id: 'flood',
        level: 'watch',
        score: 46,
        peak_value: 31.2,
        unit: 'mm/24h',
        peak_time: '2026-11-12T01:00',
        detail_zh: '未来3天累计降水 31.2 mm',
        detail_en: '3d total precipitation 31.2 mm',
      },
      {
        id: 'landslide',
        level: 'watch',
        score: 66.3,
        peak_value: 71.7,
        unit: '% API-Sat',
        peak_time: '2026-11-12T01:00',
        detail_zh: '饱和前兆 71.7%',
        detail_en: 'Peak saturation proxy 71.7%',
      },
      {
        id: 'snowmelt',
        level: 'normal',
        score: 10,
        peak_value: 2,
        unit: 'crossings',
        peak_time: null,
        detail_zh: '0℃ 穿越 2 次',
        detail_en: '2 freeze-thaw crossings',
      },
      {
        id: 'drought',
        level: 'normal',
        score: 8,
        peak_value: 0.1,
        unit: 'days dry',
        peak_time: null,
        detail_zh: '无明显连旱',
        detail_en: 'No dry spell alert',
      },
    ],
    risk_windows: [
      {
        hazard_id: 'flood',
        level: 'warning',
        start_time: '2026-11-12T00:00',
        end_time: '2026-11-12T01:00',
        peak_value: 18.4,
        unit: 'mm/h',
        summary_zh: '强降水过程 (2h)：峰值 18.4 mm/h',
        summary_en: 'Heavy rain event (2h): peak 18.4 mm/h',
      },
    ],
    series: {
      time_iso: ['2026-11-11T22:00', '2026-11-11T23:00', '2026-11-12T00:00', '2026-11-12T01:00'],
      epoch_s: [1794434400, 1794438000, 1794441600, 1794445200],
      temp_c: [-2.1, -0.5, 1.2, 6.4],
      dewpoint_c: [-4.0, -2.0, 0.2, 3.0],
      rh_pct: [85, 89, 93, 79],
      qair_g_kg: [2.8, 3.3, 3.9, 4.8],
      psurf_hpa: [870, 871, 869, 868],
      precip_mm_h: [1.0, 1.5, 12.8, 18.4],
      forecast_cum_precip_mm: [0.0, 0.0, 12.8, 31.2],
      wind_ms: [3.2, 4.1, 6.8, 8.5],
      sw_down_w_m2: [0, 0, 180, 241],
      lw_down_w_m2: [265, 280, 290, 300.8],
      cloud_pct: [60, 80, 95, 70],
      api_mm: [12.8, 14.2, 26.8, 42.6],
      saturation_proxy_pct: [34.1, 35.9, 51.8, 71.7],
      runoff_proxy_mm_h: [0.3, 0.4, 5.7, 12.2],
      colm_rsur_mm_h: [0.0, 0.01, 1.85, 3.42],
      colm_rsub_mm_h: [0.02, 0.02, 0.35, 0.7],
      colm_rnof_mm_h: [0.02, 0.03, 2.2, 4.12],
      colm_qinfl_mm_h: [0.9, 1.3, 9.2, 13.8],
      colm_h2osoi_surf_m3m3: [0.24, 0.25, 0.36, 0.421],
      colm_h2osoi_root_m3m3: [0.26, 0.27, 0.34, 0.388],
      colm_soil_sat_pct: [55.1, 57.3, 72.1, 82.4],
      colm_scv_mm: [0, 0, 0, 0],
      colm_snowdp_m: [0, 0, 0, 0],
      colm_t_grnd_c: [-1.8, -0.4, 1.1, 5.8],
      colm_lfevpa_w_m2: [4, 5, 18, 42],
      colm_fsena_w_m2: [-12, -8, 10, 35],
      colm_rnet_w_m2: [-25, -18, 85, 142],
      colm_etr_mm_h: [0.0, 0.0, 0.02, 0.05],
    },
  };
}

test('All six key-free sources (Open-Meteo IFS, Pure-Rust ECMWF IFS, IFS-ENS 51-Member Ensemble, NOAA GFS 0.25, ECMWF AIFS 0.25, Multi-Model Ensemble) are active while commercial/future drivers remain disabled', () => {
  const enabled = FORECAST_SOURCES.filter((src) => src.enabled);
  const disabled = FORECAST_SOURCES.filter((src) => !src.enabled);
  assert.deepEqual(
    enabled.map((src) => src.id),
    [
      'ecmwf_ifs025',
      'ecmwf_ifs_official',
      'ecmwf_ifs_ens',
      'noaa_gfs',
      'ecmwf_aifs025',
      'multi_model',
    ],
  );
  for (const src of enabled) {
    assert.equal(src.requiresKey, false);
  }
  assert.ok(disabled.length >= 1);
});

test('buildForecastModelCatalog works with empty versions and with frozen revisions', () => {
  const emptyCatalog = buildForecastModelCatalog([], null);
  assert.equal(emptyCatalog.length, 1);
  assert.equal(emptyCatalog[0].key, 'official-baseline');
  assert.equal(emptyCatalog[0].kind, 'official');
  assert.equal(emptyCatalog[0].enabled, true);

  const sampleRevision: FrozenRevision = {
    schema: 1,
    version: { id: 'cal-hydro', revision: 2 },
    name: '华北率定优化版',
    note: 'Calibrated soil parameters',
    parent: null,
    code: { kind: 'workspace', workspace: 'cal', commit: null, source_sha256: 'abc123' },
    overlay: { parameters: [], physics: { Soil: 'VG' }, process_files: [] },
    overlay_sha256: 'sha1',
    fingerprint: 'deadbeef12345678',
    created_unix: 1000,
    applicability: { sites: ['CN-Cng'], land_classes: [] },
    derived_from: null,
  };
  const populated = buildForecastModelCatalog([sampleRevision], sampleRevision);
  assert.equal(populated.length, 1);
  assert.equal(populated[0].id, 'cal-hydro');
  assert.equal(populated[0].enabled, true);
  assert.equal(populated[0].fingerprint, 'deadbeef1234');
});

test('validateForecastTarget and expectedForcingPath enforce safe identifiers and bounds', () => {
  assert.equal(validateForecastTarget('CN-Cng', '41.79', '115.75', false).ok, true);
  assert.equal(validateForecastTarget('CN/Bad', '41.79', '115.75', false).ok, false);
  assert.equal(validateForecastTarget('CN-Cng', '95', '115.75', false).ok, false);
  assert.equal(validateForecastTarget('CN-Cng', '41.79', '-190', false).ok, false);
  const refDate = new Date('2026-11-12T07:00:00Z');
  assert.equal(
    expectedForcingPath(
      {
        ...DEFAULT_FORECAST_CONFIG,
        outputDir: 'forcing/',
        pastDays: 5,
        forecastDays: 7,
      },
      refDate,
    ),
    'forcing/CN-Cng_41.79N_115.75E_openmeteo-ifs_0.25deg_1h_init20261112T07Z_p5d_f7d_forcing.nc',
  );
  assert.equal(
    resolvedForcingHostPath(
      {
        ...DEFAULT_FORECAST_CONFIG,
        siteName: 'Amazon-Test',
        latitude: '-3.14',
        longitude: '-60.02',
        sourceId: 'ecmwf_ifs_official',
        outputDir: 'forcing',
        pastDays: 3,
        forecastDays: 14,
      },
      refDate,
    ),
    '~/CoLM-disaster-runs/Amazon-Test/forcing/Amazon-Test_3.14S_60.02W_ecmwf-ifs_0.25deg_1h_init20261112T07Z_p3d_f14d_forcing.nc',
  );
  assert.equal(
    resolvedForcingHostPath(
      {
        ...DEFAULT_FORECAST_CONFIG,
        outputDir: '/tmp/custom-forcing',
      },
      refDate,
    ),
    '/tmp/custom-forcing/CN-Cng_41.79N_115.75E_openmeteo-ifs_0.25deg_1h_init20261112T07Z_p5d_f14d_forcing.nc',
  );
  assert.equal(
    resolvedForcingHostDir({
      ...DEFAULT_FORECAST_CONFIG,
      outputDir: 'forcing/',
    }),
    '~/CoLM-disaster-runs/CN-Cng/forcing/',
  );
  assert.equal(
    resolvedForcingHostDir({
      ...DEFAULT_FORECAST_CONFIG,
      outputDir: '/tmp/custom-forcing',
    }),
    '/tmp/custom-forcing/',
  );
});

test('diagnostics helpers summarize variables and render CSV / Markdown cleanly', () => {
  const report = sampleReport();
  assert.equal(overallRiskLevel(report.hazards, ['flood', 'landslide']), 'watch');

  const stats = summarizeForcingVariables(report);
  const rainRow = stats.find((r) => r.id === 'precip');
  assert.ok(rainRow);
  assert.equal(rainRow.forecastMax, 18.4);
  const colmRnofRow = stats.find((r) => r.id === 'colm_rnof');
  assert.ok(colmRnofRow);
  assert.equal(colmRnofRow.forecastMax, 4.12);

  assert.ok(IGBP_LANDTYPE_OPTIONS.length >= 10);
  assert.match(igbpLandtypeLabel(10, false), /草地/);

  const csv = formatHourlyCsv(report);
  assert.match(csv, /^time_utc,phase,temp_c,/);
  assert.match(csv, /colm_rnof_mm_h/);
  assert.match(csv, /2026-11-11T22:00,transition,/);
  assert.match(csv, /2026-11-12T00:00,forecast,/);

  const md = formatBriefingMarkdown(report, 'Official Baseline', false);
  assert.match(md, /CoLM Disaster 实时灾害气象预报简报/);
  assert.match(md, /CoLM 累计径流/);
  assert.match(md, /31\.2 mm/);
});

test('ForecastWizard (all 4 steps) and ForecastDashboard render cleanly via SSR', () => {
  const report = sampleReport();
  const saved: SavedForecastRun[] = [
    {
      runId: 'run-1',
      createdAtIso: report.generated_at_iso,
      modelName: 'Baseline',
      initMode: 'warm_spinup',
      hazardsFocus: ['flood', 'landslide'],
      report,
    },
  ];

  for (const step of [1, 2, 3, 4] as const) {
    const html = renderToStaticMarkup(
      createElement(ForecastWizard, {
        en: false,
        step,
        onStepChange: () => {},
        config: DEFAULT_FORECAST_CONFIG,
        onConfigChange: () => {},
        versions: [],
        activeVersion: null,
        savedRuns: saved,
        running: false,
        progressStage: 0,
        errorMsg: null,
        onLaunch: () => {},
        onOpenSavedRun: () => {},
        onSwitchMode: () => {},
      }),
    );
    assert.ok(html.length > 200, `Wizard step ${step} rendered empty output`);
    assert.match(html, /forecast-bottombar/);
    if (step === 2) {
      assert.match(html, /免 API Key/);
      assert.match(html, /~\/\.cdsapirc/);
    }
    if (step === 3) {
      assert.match(html, /forecast-geo-svg/);
      assert.match(html, /mksrfdata-rs/);
      assert.doesNotMatch(html, /下垫面 IGBP 地表植被分类/);
    }
  }

  const dashHtml = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'light',
      report,
      modelName: 'Baseline',
      config: DEFAULT_FORECAST_CONFIG,
      savedRuns: saved,
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(dashHtml, /预警总览/);
  assert.match(dashHtml, /CoLM-rs 物理求解/);
  assert.match(dashHtml, /土壤水剖面/);
  assert.match(dashHtml, /CN-Cng/);
  assert.match(dashHtml, /31\.2/);

  const stageHtml = renderToStaticMarkup(
    createElement(ForecastStage, {
      en: false,
      config: DEFAULT_FORECAST_CONFIG,
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: saved,
      running: false,
      progressStage: 0,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onJumpToStep: () => {},
    }),
  );
  assert.match(stageHtml, /实时预报配置就绪/);
  assert.match(stageHtml, /forecast-geo-svg/);
  assert.match(stageHtml, /立即起报并进入预警看板/);
});

test('Regional bounding box / watershed validation, adaptive mesh estimator, and SSR UI render cleanly', () => {
  const regConfig = {
    ...DEFAULT_FORECAST_CONFIG,
    siteName: 'CN-Pyl-Basin',
    spatialMode: 'watershed' as const,
    bboxSouth: '28.5',
    bboxWest: '115.5',
    bboxNorth: '29.5',
    bboxEast: '116.5',
    gridStepDeg: '0.25',
  };

  assert.equal(validateRegionalBounds(regConfig, false).ok, true);
  assert.equal(
    validateRegionalBounds({ ...regConfig, bboxSouth: '30.5', bboxNorth: '29.5' }, false).ok,
    false,
  );
  assert.equal(
    validateRegionalBounds({ ...regConfig, bboxWest: '117.0', bboxEast: '116.0' }, false).ok,
    false,
  );

  const mesh = estimateRegionalMesh(regConfig);
  assert.ok(mesh);
  assert.equal(mesh.ny, 5);
  assert.equal(mesh.nx, 5);
  assert.equal(mesh.totalCells, 25);
  assert.ok(mesh.areaKm2 > 9000);

  const largeMesh = estimateRegionalMesh({
    ...regConfig,
    bboxSouth: '25.0',
    bboxNorth: '35.0',
    bboxWest: '110.0',
    bboxEast: '120.0',
  });
  assert.ok(largeMesh);
  assert.ok(largeMesh.totalCells <= FORECAST_HARD_MAX_CELLS);
  assert.ok(largeMesh.stepDeg > 0.25);

  const regFilename = expectedForcingFilename(regConfig, new Date('2026-11-12T07:00:00Z'));
  assert.match(regFilename, /^CN-Pyl-Basin_28\.50N-29\.50N_115\.50E-116\.50E_/);
  assert.match(regFilename, /_watershed-0\.25deg_/);
  assert.match(regFilename, /_forcing\.nc$/);

  const wizStep3Html = renderToStaticMarkup(
    createElement(ForecastWizard, {
      en: false,
      step: 3,
      onStepChange: () => {},
      config: regConfig,
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [],
      running: false,
      progressStage: 0,
      errorMsg: null,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(wizStep3Html, /南边界纬度/);
  assert.match(wizStep3Html, /流域多边形边界/);
  assert.match(wizStep3Html, /forecast-geo-svg/);

  const regional: RegionalSummary = {
    spatial_mode: 'watershed',
    bbox: [28.75, 115.75, 29.25, 116.25],
    step_deg: 0.25,
    ny: 2,
    nx: 2,
    active_cells: 3,
    area_km2: 2040,
    area_at_risk_pct: 66.7,
    hotspot_lat: 29.0,
    hotspot_lon: 116.0,
    hotspot_level: 'warning',
    hotspot_score: 74,
    polygon: [
      [28.75, 115.75],
      [28.75, 116.25],
      [29.25, 116.25],
    ],
    cells: [
      {
        iy: 0,
        ix: 0,
        lat: 28.75,
        lon: 115.75,
        forecast_precip_total_mm: 24.5,
        max_precip_1h_mm: 8.2,
        colm_runoff_total_mm: 5.4,
        colm_runoff_peak_mm_h: 1.8,
        soil_sat_peak_pct: 68.2,
        colm_scv_peak_mm: 0,
        overall_level: 'watch',
        overall_score: 48,
        flood_score: 48,
        landslide_score: 41,
        snowmelt_score: 5,
        drought_score: 10,
      },
      {
        iy: 0,
        ix: 1,
        lat: 28.75,
        lon: 116.0,
        forecast_precip_total_mm: 46.8,
        max_precip_1h_mm: 16.5,
        colm_runoff_total_mm: 18.2,
        colm_runoff_peak_mm_h: 4.9,
        soil_sat_peak_pct: 84.1,
        colm_scv_peak_mm: 0,
        overall_level: 'warning',
        overall_score: 74,
        flood_score: 74,
        landslide_score: 69,
        snowmelt_score: 4,
        drought_score: 6,
      },
      {
        iy: 1,
        ix: 0,
        lat: 29.0,
        lon: 115.75,
        forecast_precip_total_mm: 18.0,
        max_precip_1h_mm: 5.1,
        colm_runoff_total_mm: 2.8,
        colm_runoff_peak_mm_h: 0.9,
        soil_sat_peak_pct: 52.0,
        colm_scv_peak_mm: 0,
        overall_level: 'normal',
        overall_score: 26,
        flood_score: 26,
        landslide_score: 22,
        snowmelt_score: 3,
        drought_score: 12,
      },
    ],
  };

  const regReport: ForecastReport = {
    ...sampleReport(),
    site_name: 'CN-Pyl-Basin',
    regional,
  };

  const md = formatBriefingMarkdown(regReport, 'Official Baseline', false);
  assert.match(md, /区域 \/ 流域空间风险与热点分析/);
  assert.match(md, /2040 km²/);
  assert.match(md, /74\/100/);

  const regDashHtml = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'light',
      report: regReport,
      modelName: 'Official Baseline',
      config: regConfig,
      savedRuns: [],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(regDashHtml, /空间预报模式/);
  assert.match(regDashHtml, /区域网格空间风险热力矩阵/);
  assert.match(regDashHtml, /高风险像元排行/);
  assert.match(regDashHtml, /66\.7%/);
  assert.match(regDashHtml, /区域 \/ 流域致灾风险空间地理叠加图/);
  assert.match(regDashHtml, /峰值热点/);
  assert.match(regDashHtml, /导出区域网格表 \(\.csv\)/);
  assert.match(regDashHtml, /#ea580c/);
  assert.match(regDashHtml, /#0284c7/);
  assert.match(regDashHtml, /#16a34a/);

  assert.match(wizStep3Html, /撤销拐点/);
  assert.match(wizStep3Html, /重置为矩形边界/);
  assert.match(wizStep3Html, /平移流域中心/);

  const wizStep4RegHtml = renderToStaticMarkup(
    createElement(ForecastWizard, {
      en: false,
      step: 4,
      onStepChange: () => {},
      config: regConfig,
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [],
      running: false,
      progressStage: 0,
      errorMsg: null,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(wizStep4RegHtml, /目标区域：/);
  assert.match(wizStep4RegHtml, /流域 \(6 拐点\)/);
});

test('validateRegionalBounds rejects watershed with fewer than 3 polygon vertices', () => {
  const res = validateRegionalBounds(
    {
      ...DEFAULT_FORECAST_CONFIG,
      spatialMode: 'watershed',
      bboxSouth: '28.50',
      bboxNorth: '29.50',
      bboxWest: '115.50',
      bboxEast: '116.50',
      watershedPolygon: [
        [28.5, 115.5],
        [29.5, 116.5],
      ],
    },
    true,
  );
  assert.equal(res.ok, false);
  if (!res.ok) {
    assert.match(res.error, /at least 3 polygon/i);
  }
});

test('recenterRegionalPatch translates watershed polygon vertices alongside bbox', () => {
  const patch = recenterRegionalPatch(
    {
      spatialMode: 'watershed',
      bboxSouth: '28.50',
      bboxWest: '115.50',
      bboxNorth: '29.50',
      bboxEast: '116.50',
      watershedPolygon: [
        [28.6, 115.6],
        [28.6, 116.4],
        [29.4, 116.0],
      ],
    },
    '31.00',
    '118.00',
  );
  assert.equal(patch.bboxSouth, '30.50');
  assert.equal(patch.bboxNorth, '31.50');
  assert.equal(patch.bboxWest, '117.50');
  assert.equal(patch.bboxEast, '118.50');
  assert.deepEqual(patch.watershedPolygon, [
    [30.6, 117.6],
    [30.6, 118.4],
    [31.4, 118.0],
  ]);

  const pointPatch = recenterRegionalPatch(
    {
      ...DEFAULT_FORECAST_CONFIG,
      spatialMode: 'point',
    },
    '35.10',
    '110.20',
  );
  assert.deepEqual(pointPatch, { latitude: '35.10', longitude: '110.20' });
});

test('restoreConfigFromSavedRun restores regional watershed and point snapshots cleanly', () => {
  const enabledAlt =
    FORECAST_SOURCES.find((s) => s.enabled && s.id !== DEFAULT_FORECAST_CONFIG.sourceId)?.id ??
    DEFAULT_FORECAST_CONFIG.sourceId;

  const regRun: SavedForecastRun = {
    runId: 'reg-1',
    createdAtIso: '2026-11-12T06:00:00Z',
    modelName: 'Official',
    initMode: 'warm_spinup',
    hazardsFocus: ['flood', 'landslide'],
    report: {
      ...sampleReport(),
      site_name: 'CN-Poyang',
      source_id: enabledAlt,
      latitude: 29.0,
      longitude: 116.0,
      past_days: 3,
      forecast_days: 7,
      regional: {
        spatial_mode: 'watershed',
        bbox: [28.75, 115.75, 29.25, 116.25],
        step_deg: 0.25,
        ny: 3,
        nx: 3,
        active_cells: 4,
        area_km2: 1202,
        area_at_risk_pct: 50,
        hotspot_lat: 28.75,
        hotspot_lon: 115.75,
        hotspot_level: 'danger',
        hotspot_score: 92,
        polygon: [
          [28.75, 115.75],
          [28.75, 116.25],
          [29.25, 116.25],
          [29.25, 115.75],
        ],
        cells: [],
      },
    },
  };

  const restoredReg = restoreConfigFromSavedRun(DEFAULT_FORECAST_CONFIG, regRun);
  assert.equal(restoredReg.spatialMode, 'watershed');
  assert.equal(restoredReg.siteName, 'CN-Poyang');
  assert.equal(restoredReg.sourceId, enabledAlt);
  assert.equal(restoredReg.bboxSouth, '28.75');
  assert.equal(restoredReg.bboxEast, '116.25');
  assert.equal(restoredReg.gridStepDeg, '0.25');
  assert.equal(restoredReg.watershedPolygon.length, 4);
  assert.deepEqual(restoredReg.hazardsFocus, ['flood', 'landslide']);

  const pointRun: SavedForecastRun = {
    ...regRun,
    runId: 'pt-1',
    report: { ...sampleReport(), regional: null },
  };
  const restoredPt = restoreConfigFromSavedRun(restoredReg, pointRun);
  assert.equal(restoredPt.spatialMode, 'point');
  assert.equal(restoredPt.siteName, 'CN-Cng');
});

test('formatRegionalCellsCsv returns null for point runs and sorted cell CSV for regional runs', () => {
  assert.equal(formatRegionalCellsCsv(sampleReport()), null);

  const report: ForecastReport = {
    ...sampleReport(),
    regional: {
      spatial_mode: 'bbox',
      bbox: [28.75, 115.75, 29.0, 116.0],
      step_deg: 0.25,
      ny: 2,
      nx: 2,
      active_cells: 2,
      area_km2: 600,
      area_at_risk_pct: 50,
      hotspot_lat: 29.0,
      hotspot_lon: 116.0,
      hotspot_level: 'danger',
      hotspot_score: 88,
      cells: [
        {
          iy: 0,
          ix: 0,
          lat: 28.75,
          lon: 115.75,
          forecast_precip_total_mm: 10.5,
          max_precip_1h_mm: 2.0,
          colm_runoff_total_mm: 1.5,
          colm_runoff_peak_mm_h: 0.5,
          soil_sat_peak_pct: 45,
          colm_scv_peak_mm: 0,
          overall_level: 'normal',
          overall_score: 20,
          flood_score: 20,
          landslide_score: 18,
          snowmelt_score: 0,
          drought_score: 10,
        },
        {
          iy: 1,
          ix: 1,
          lat: 29.0,
          lon: 116.0,
          elevation_m: 123.4,
          forecast_precip_total_mm: 65.2,
          max_precip_1h_mm: 19.4,
          colm_runoff_total_mm: 32.1,
          colm_runoff_peak_mm_h: 8.5,
          soil_sat_peak_pct: 91.2,
          colm_scv_peak_mm: 0,
          overall_level: 'danger',
          overall_score: 88,
          flood_score: 88,
          landslide_score: 79,
          snowmelt_score: 0,
          drought_score: 0,
        },
      ],
    },
  };
  const csv = formatRegionalCellsCsv(report);
  assert.ok(csv);
  const lines = csv.trim().split('\n');
  assert.equal(lines.length, 3);
  assert.match(lines[0], /^iy,ix,lat,lon,elevation_m,/);
  assert.match(lines[1], /^1,1,29\.0000,116\.0000,123\.4,.*danger,88\.0,/);
  assert.match(lines[2], /^0,0,28\.7500,115\.7500,,.*normal,20\.0,/);
});

test('CoLM GridRiverLakeFlow coupled model restoration, CSV routing/FoS columns, Wizard hints, and Dashboard/Map SSR', () => {
  const base = sampleReport();
  const hydroReport: ForecastReport = {
    ...base,
    site_name: 'CN-Zhouqu-Basin',
    summary: {
      ...base.summary,
      hydro_coupled: true,
      routed_discharge_peak_m3s: 42.8,
      routed_discharge_peak_time: '2026-11-12T12:00:00Z',
      min_slope_fos: 1.12,
      min_slope_fos_time: '2026-11-12T12:00:00Z',
    },
    series: {
      ...base.series,
      routed_discharge_m3s: [8.4, 24.5, 42.8],
      min_slope_fos: [1.65, 1.32, 1.12],
    },
    regional: {
      spatial_mode: 'watershed',
      bbox: [33.25, 104.0, 33.75, 104.5],
      step_deg: 0.25,
      ny: 2,
      nx: 2,
      active_cells: 4,
      area_km2: 2450,
      area_at_risk_pct: 75,
      hotspot_lat: 33.5,
      hotspot_lon: 104.25,
      hotspot_level: 'danger',
      hotspot_score: 86,
      hydro_coupled: true,
      outlet_lat: 33.25,
      outlet_lon: 104.5,
      outlet_discharge_peak_m3s: 42.8,
      min_slope_fos: 1.12,
      polygon: [
        [33.25, 104.0],
        [33.25, 104.5],
        [33.75, 104.5],
        [33.75, 104.0],
      ],
      cells: [
        {
          iy: 1,
          ix: 0,
          lat: 33.5,
          lon: 104.25,
          elevation_m: 1950,
          forecast_precip_total_mm: 52.0,
          max_precip_1h_mm: 18.2,
          colm_runoff_total_mm: 24.1,
          colm_runoff_peak_mm_h: 6.4,
          soil_sat_peak_pct: 88.5,
          colm_scv_peak_mm: 0,
          overall_level: 'danger',
          overall_score: 86,
          flood_score: 86,
          landslide_score: 82,
          snowmelt_score: 0,
          drought_score: 0,
          slope_deg: 24.6,
          drainage_area_km2: 1240,
          routed_discharge_peak_m3s: 28.4,
          slope_fos_min: 1.12,
          flow_to_iy: 0,
          flow_to_ix: 1,
        },
        {
          iy: 0,
          ix: 1,
          lat: 33.25,
          lon: 104.5,
          elevation_m: 1210,
          forecast_precip_total_mm: 40.2,
          max_precip_1h_mm: 12.1,
          colm_runoff_total_mm: 19.0,
          colm_runoff_peak_mm_h: 4.5,
          soil_sat_peak_pct: 79.0,
          colm_scv_peak_mm: 0,
          overall_level: 'warning',
          overall_score: 71,
          flood_score: 71,
          landslide_score: 64,
          snowmelt_score: 0,
          drought_score: 0,
          slope_deg: 12.3,
          drainage_area_km2: 2450,
          routed_discharge_peak_m3s: 42.8,
          slope_fos_min: 1.85,
        },
      ],
    },
  };

  const hydroRun: SavedForecastRun = {
    runId: 'hydro-1',
    createdAtIso: '2026-11-12T08:00:00Z',
    modelName: 'CoLM GridRiverLakeFlow',
    initMode: 'warm_spinup',
    hazardsFocus: ['flood', 'landslide'],
    report: hydroReport,
  };
  const restoredHydro = restoreConfigFromSavedRun(DEFAULT_FORECAST_CONFIG, hydroRun);
  assert.equal(restoredHydro.modelKey, 'official-baseline');
  assert.equal(restoredHydro.spatialMode, 'watershed');

  const uncoupledRun: SavedForecastRun = {
    ...hydroRun,
    runId: 'plain-1',
    report: sampleReport(),
  };
  const restoredPlain = restoreConfigFromSavedRun(
    { ...DEFAULT_FORECAST_CONFIG, modelKey: 'coupled-watershed-future' },
    uncoupledRun,
  );
  assert.equal(restoredPlain.modelKey, 'official-baseline');

  const hydroCsv = formatRegionalCellsCsv(hydroReport);
  assert.ok(hydroCsv);
  const csvLines = hydroCsv.trim().split('\n');
  assert.match(
    csvLines[0],
    /,slope_deg,drainage_area_km2,routed_discharge_peak_m3s,slope_fos_min,flow_to_iy,flow_to_ix,peak_flood_depth_m,peak_stage_ratio,flash_flood_score,urban_waterlogging_score,paw_fraction_min,soil_class$/,
  );
  assert.match(csvLines[1], /,24\.60,1240\.0,28\.40,1\.120,0,1,,,,,,$/);

  const zhDash = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'light',
      report: hydroReport,
      modelName: 'CoLM GridRiverLakeFlow',
      config: restoredHydro,
      savedRuns: [hydroRun],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(zhDash, /汇流峰值流量 \(m³\/s\)/);
  assert.match(zhDash, /边坡安全系数 FoS/);
  assert.match(zhDash, /汇流洪峰与 FoS/);
  assert.match(zhDash, /出口 · 42\.8 m³\/s/);
  assert.match(zhDash, /↳ \(0,1\)/);
  assert.match(zhDash, /42\.8 m³\/s/);
  assert.match(zhDash, /FoS 1\.12/);

  const wizCoupledPoint = renderToStaticMarkup(
    createElement(ForecastWizard, {
      en: false,
      step: 1,
      onStepChange: () => {},
      config: DEFAULT_FORECAST_CONFIG,
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [hydroRun],
      running: false,
      progressStage: 0,
      errorMsg: null,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(wizCoupledPoint, /一键切换至流域模式/);

  const wizCoupledStep4 = renderToStaticMarkup(
    createElement(ForecastWizard, {
      en: true,
      step: 4,
      onStepChange: () => {},
      config: restoredHydro,
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [hydroRun],
      running: false,
      progressStage: 0,
      errorMsg: null,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(wizCoupledStep4, /--hydro-coupled 1/);
});

test('ECMWF IFS-ENS probabilistic quantiles, CSV columns, briefing Markdown, and Dashboard SSR', () => {
  const base = sampleReport();
  const ensReport: ForecastReport = {
    ...base,
    site_name: 'CN-Zhouqu-Ens',
    source_id: 'ecmwf_ifs_ens',
    source_label: 'ECMWF IFS-ENS 51-Member Probabilistic Ensemble (0.25 deg)',
    summary: {
      ...base.summary,
      ensemble_member_count: 51,
      forecast_precip_p10_mm: 18.4,
      forecast_precip_p50_mm: 36.2,
      forecast_precip_p90_mm: 74.8,
      prob_24h_ge25_pct: 68.6,
      prob_24h_ge50_pct: 31.4,
    },
    series: {
      ...base.series,
      precip_p10_mm_h: [0.0, 0.2, 0.5],
      precip_p50_mm_h: [0.2, 1.5, 2.8],
      precip_p90_mm_h: [1.0, 4.8, 9.5],
      temp_p10_c: [1.0, 2.0, 3.0],
      temp_p90_c: [5.0, 6.0, 7.0],
      precip_prob_ge3_pct: [12.0, 48.0, 74.0],
      precip_prob_ge10_pct: [0.0, 14.0, 38.0],
    },
    regional: {
      spatial_mode: 'watershed',
      bbox: [33.25, 104.0, 33.75, 104.5],
      step_deg: 0.25,
      ny: 2,
      nx: 2,
      active_cells: 2,
      area_km2: 920,
      area_at_risk_pct: 100,
      hotspot_lat: 33.5,
      hotspot_lon: 104.25,
      hotspot_level: 'warning',
      hotspot_score: 72,
      max_prob_24h_ge25_pct: 82.4,
      max_prob_24h_ge50_pct: 41.2,
      cells: [
        {
          iy: 1,
          ix: 0,
          lat: 33.5,
          lon: 104.25,
          elevation_m: 1950,
          forecast_precip_total_mm: 40.5,
          max_precip_1h_mm: 10.2,
          colm_runoff_total_mm: 18.0,
          colm_runoff_peak_mm_h: 4.1,
          soil_sat_peak_pct: 81.2,
          colm_scv_peak_mm: 0,
          overall_level: 'warning',
          overall_score: 72,
          flood_score: 72,
          landslide_score: 68,
          snowmelt_score: 0,
          drought_score: 0,
          ensemble_precip_p10_mm: 21.0,
          ensemble_precip_p50_mm: 39.0,
          ensemble_precip_p90_mm: 82.0,
          prob_24h_ge25_pct: 82.4,
          prob_24h_ge50_pct: 41.2,
        },
        {
          iy: 0,
          ix: 1,
          lat: 33.25,
          lon: 104.5,
          elevation_m: 1210,
          forecast_precip_total_mm: 31.2,
          max_precip_1h_mm: 7.4,
          colm_runoff_total_mm: 11.5,
          colm_runoff_peak_mm_h: 2.3,
          soil_sat_peak_pct: 70.1,
          colm_scv_peak_mm: 0,
          overall_level: 'watch',
          overall_score: 52,
          flood_score: 52,
          landslide_score: 48,
          snowmelt_score: 0,
          drought_score: 0,
          ensemble_precip_p10_mm: 15.0,
          ensemble_precip_p50_mm: 30.5,
          ensemble_precip_p90_mm: 64.0,
          prob_24h_ge25_pct: 54.9,
          prob_24h_ge50_pct: 21.6,
        },
      ],
    },
  };

  const hourlyCsv = formatHourlyCsv(ensReport);
  assert.match(
    hourlyCsv.split('\n')[0],
    /precip_p10_mm_h,precip_p50_mm_h,precip_p90_mm_h,precip_prob_ge3_pct,precip_prob_ge10_pct$/,
  );

  const cellsCsv = formatRegionalCellsCsv(ensReport);
  assert.ok(cellsCsv);
  const cellLines = cellsCsv.trim().split('\n');
  assert.match(
    cellLines[0],
    /ensemble_precip_p10_mm,ensemble_precip_p50_mm,ensemble_precip_p90_mm,prob_24h_ge25_pct,prob_24h_ge50_pct$/,
  );
  assert.match(cellLines[1], /,21\.0,39\.0,82\.0,82\.4,41\.2$/);

  const mdZh = formatBriefingMarkdown(ensReport, '官方基线 CoLM', false);
  assert.match(mdZh, /51 成员/);
  assert.match(mdZh, /P10 18\.4 mm \/ P50 36\.2 mm \/ P90 74\.8 mm/);
  assert.match(mdZh, /P\(≥25mm\) = 68\.6%/);

  const zhDash = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'light',
      report: ensReport,
      modelName: '官方基线 CoLM',
      config: { ...DEFAULT_FORECAST_CONFIG, sourceId: 'ecmwf_ifs_ens', spatialMode: 'watershed' },
      savedRuns: [],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(zhDash, /51 成员 \(IFS-ENS\)/);
  assert.match(zhDash, /18\.4 – 74\.8 mm/);
  assert.match(zhDash, /集合 P10–P90 概率/);
  assert.match(zhDash, /24h≥25mm 概率%/);
});

test('Multi-Model Weighted Ensemble Dashboard SSR renders 3-model badge without IFS-ENS mislabeling', () => {
  const base = sampleReport();
  const multiReport: ForecastReport = {
    ...base,
    site_name: 'CN-Zhouqu-Multi',
    source_id: 'multi_model',
    source_label: 'Multi-Model Weighted Ensemble (IFS + AIFS + GFS, Pure-Rust GRIB2)',
    summary: {
      ...base.summary,
      ensemble_member_count: 3,
      forecast_precip_p10_mm: 12.5,
      forecast_precip_p50_mm: 24.0,
      forecast_precip_p90_mm: 48.2,
      prob_24h_ge25_pct: 66.7,
      prob_24h_ge50_pct: 0.0,
    },
    series: {
      ...base.series,
      precip_p10_mm_h: [0.0, 0.4, 0.8],
      precip_p50_mm_h: [0.2, 1.2, 2.0],
      precip_p90_mm_h: [0.8, 3.6, 5.4],
    },
  };

  const zhMulti = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'light',
      report: multiReport,
      modelName: '官方基线 CoLM',
      config: { ...DEFAULT_FORECAST_CONFIG, sourceId: 'multi_model', spatialMode: 'point' },
      savedRuns: [],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(zhMulti, /3 模式 \(IFS \+ AIFS \+ GFS\)/);
  assert.match(zhMulti, /12\.5 – 48\.2 mm/);
  assert.doesNotMatch(zhMulti, /IFS-ENS/);

  const enMulti = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: true,
      theme: 'light',
      report: multiReport,
      modelName: 'Official CoLM',
      config: { ...DEFAULT_FORECAST_CONFIG, sourceId: 'multi_model', spatialMode: 'point' },
      savedRuns: [],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(enMulti, /3 Models \(IFS \+ AIFS \+ GFS\)/);
  assert.doesNotMatch(enMulti, /IFS-ENS/);
});

test('parseGeoJsonWatershed, formatRegionalGeoJson, Wizard watershed import button, and GeoPreviewMap metric sync', () => {
  const gj = JSON.stringify({
    type: 'FeatureCollection',
    features: [
      {
        type: 'Feature',
        properties: { name: 'Poyang SubBasin' },
        geometry: {
          type: 'MultiPolygon',
          coordinates: [
            [
              [
                [115.5, 28.4],
                [116.5, 28.4],
                [116.5, 29.4],
                [115.5, 29.4],
                [115.5, 28.4],
              ],
            ],
          ],
        },
      },
    ],
  });
  const parsed = parseGeoJsonWatershed(gj, 3);
  assert.equal(parsed.polygon.length, 3);
  assert.equal(parsed.suggestedName, 'Poyang SubBasin');
  assert.deepEqual(parsed.bbox, [28.4, 115.5, 29.4, 116.5]);

  const base = sampleReport();
  assert.equal(formatRegionalGeoJson(base), null);

  const regionalReport: ForecastReport = {
    ...base,
    site_name: 'CN-Pyl-Basin',
    regional: {
      spatial_mode: 'watershed',
      bbox: [28.5, 115.75, 29.0, 116.25],
      step_deg: 0.25,
      ny: 2,
      nx: 2,
      active_cells: 2,
      area_km2: 1120,
      area_at_risk_pct: 50,
      hotspot_lat: 28.75,
      hotspot_lon: 116.0,
      hotspot_level: 'warning',
      hotspot_score: 71,
      polygon: [
        [28.5, 115.75],
        [28.5, 116.25],
        [29.0, 116.25],
        [29.0, 115.75],
      ],
      hydro_coupled: true,
      outlet_lat: 28.5,
      outlet_lon: 115.75,
      outlet_discharge_peak_m3s: 342.6,
      min_slope_fos: 1.18,
      cells: [
        {
          iy: 0,
          ix: 0,
          lat: 28.5,
          lon: 115.75,
          elevation_m: 85,
          forecast_precip_total_mm: 52.4,
          max_precip_1h_mm: 9.2,
          colm_runoff_total_mm: 24.5,
          colm_runoff_peak_mm_h: 3.1,
          soil_sat_peak_pct: 84.0,
          colm_scv_peak_mm: 0.0,
          overall_level: 'warning',
          overall_score: 71,
          flood_score: 71,
          landslide_score: 54,
          snowmelt_score: 0,
          drought_score: 0,
          slope_deg: 8.5,
          drainage_area_km2: 1120,
          routed_discharge_peak_m3s: 342.6,
          slope_fos_min: 1.18,
        },
        {
          iy: 1,
          ix: 1,
          lat: 28.75,
          lon: 116.0,
          elevation_m: 260,
          forecast_precip_total_mm: 61.0,
          max_precip_1h_mm: 10.5,
          colm_runoff_total_mm: 28.0,
          colm_runoff_peak_mm_h: 3.4,
          soil_sat_peak_pct: 79.0,
          colm_scv_peak_mm: 0.0,
          overall_level: 'watch',
          overall_score: 48,
          flood_score: 48,
          landslide_score: 42,
          snowmelt_score: 0,
          drought_score: 0,
          slope_deg: 14.2,
          drainage_area_km2: 560,
          routed_discharge_peak_m3s: 158.4,
          slope_fos_min: 1.44,
          flow_to_iy: 0,
          flow_to_ix: 0,
        },
      ],
    },
  };

  const flowEdges = regionalFlowEdges(regionalReport.regional!.cells);
  assert.equal(flowEdges.length, 1);
  assert.equal(flowEdges[0].from.iy, 1);
  assert.equal(flowEdges[0].to.iy, 0);

  const exportedGj = formatRegionalGeoJson(regionalReport);
  assert.ok(exportedGj);
  const fc = JSON.parse(exportedGj!) as {
    type: string;
    bbox: number[];
    features: { geometry: { type: string }; properties: Record<string, unknown> }[];
  };
  assert.equal(fc.type, 'FeatureCollection');
  assert.deepEqual(fc.bbox, [115.75, 28.5, 116.25, 29.0]);
  // 1 watershed boundary Polygon + 2 cell Polygons + 1 D8 flow_reach LineString + 1 basin_outlet Point
  assert.equal(fc.features.length, 5);
  assert.equal(fc.features[0].properties.feature_kind, 'watershed_boundary');
  assert.equal(fc.features[1].properties.routed_discharge_peak_m3s, 342.6);
  assert.equal(fc.features[3].properties.feature_kind, 'flow_reach');
  assert.equal(fc.features[3].geometry.type, 'LineString');
  assert.equal(fc.features[4].properties.feature_kind, 'basin_outlet');

  const dashHtml = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'light',
      report: regionalReport,
      modelName: 'CoLM GridRiverLakeFlow 耦合版',
      config: { ...DEFAULT_FORECAST_CONFIG, spatialMode: 'watershed' },
      savedRuns: [],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(dashHtml, /导出空间 GeoJSON/);
  assert.match(dashHtml, /网格河湖流河网/);

  const mapHtml = renderToStaticMarkup(
    createElement(GeoPreviewMap, {
      lat: 28.75,
      lon: 116.0,
      siteName: 'CN-Pyl-Basin',
      en: false,
      spatialMode: 'watershed',
      bbox: regionalReport.regional!.bbox,
      polygon: regionalReport.regional!.polygon,
      gridStepDeg: 0.25,
      regionalCells: regionalReport.regional!.cells,
      regionalMetric: 'routed_discharge_peak_m3s',
      metricMin: 158.4,
      metricMax: 342.6,
    }),
  );
  assert.match(mapHtml, /routed_discharge_peak_m3s=342\.6/);
  assert.match(mapHtml, /forecast-flow-arrow/);

  // Pre-run watershed mask: a narrow diamond polygon leaves corners masked out (activeCells < totalCells)
  const diamondPoly: [number, number][] = [
    [28.5, 116.0],
    [28.75, 116.25],
    [29.0, 116.0],
    [28.75, 115.75],
  ];
  assert.equal(pointInPolygonLatLon(28.75, 116.0, diamondPoly), true);
  assert.equal(pointInPolygonLatLon(28.5, 115.75, diamondPoly), false);
  const preRunGrid = computeRegionalGridAxes(
    [28.5, 115.75, 29.0, 116.25],
    0.25,
    'watershed',
    diamondPoly,
  );
  assert.ok(preRunGrid);
  assert.equal(preRunGrid.totalCells, 9);
  assert.equal(preRunGrid.activeCells, 5);
  const maskedEst = estimateRegionalMesh({
    spatialMode: 'watershed',
    bboxSouth: '28.50',
    bboxWest: '115.75',
    bboxNorth: '29.00',
    bboxEast: '116.25',
    gridStepDeg: '0.25',
    watershedPolygon: diamondPoly,
  });
  assert.ok(maskedEst);
  assert.equal(maskedEst.activeCells, 5);
  assert.equal(maskedEst.totalCells, 9);
  assert.ok(maskedEst.activeAreaKm2 < maskedEst.areaKm2);

  const wizStep3 = renderToStaticMarkup(
    createElement(ForecastWizard, {
      en: false,
      step: 3,
      onStepChange: () => {},
      config: { ...DEFAULT_FORECAST_CONFIG, spatialMode: 'watershed' },
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [],
      running: false,
      progressStage: 0,
      errorMsg: null,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(wizStep3, /导入边界 \(\.geojson\/\.shp\/\.zip\)/);
});

test('ForecastStage watershed header consistency and traceCellHydroTopology upstream/downstream path highlighting', () => {
  const diamondPoly: [number, number][] = [
    [28.5, 116.0],
    [28.75, 116.25],
    [29.0, 116.0],
    [28.75, 115.75],
  ];
  const stageHtml = renderToStaticMarkup(
    createElement(ForecastStage, {
      en: false,
      config: {
        ...DEFAULT_FORECAST_CONFIG,
        spatialMode: 'watershed',
        bboxSouth: '28.50',
        bboxWest: '115.75',
        bboxNorth: '29.00',
        bboxEast: '116.25',
        gridStepDeg: '0.25',
        watershedPolygon: diamondPoly,
      },
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [],
      running: false,
      progressStage: 0,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onJumpToStep: () => {},
    }),
  );
  assert.match(stageHtml, /3×3 \(5\/9 有效, 0\.25°, ~1,506 km²\)/);

  const cellHead: RegionalSummary['cells'][number] = {
    iy: 1,
    ix: 0,
    lat: 28.75,
    lon: 115.75,
    forecast_precip_total_mm: 50,
    max_precip_1h_mm: 12,
    colm_runoff_total_mm: 24,
    colm_runoff_peak_mm_h: 5,
    soil_sat_peak_pct: 80,
    colm_scv_peak_mm: 0,
    overall_level: 'watch',
    overall_score: 55,
    flood_score: 40,
    landslide_score: 55,
    snowmelt_score: 0,
    drought_score: 0,
    slope_deg: 15,
    drainage_area_km2: 677,
    routed_discharge_peak_m3s: 45,
    slope_fos_min: 1.4,
    flow_to_iy: 1,
    flow_to_ix: 1,
  };
  const cellMid: RegionalSummary['cells'][number] = {
    ...cellHead,
    iy: 1,
    ix: 1,
    lon: 116.0,
    overall_level: 'warning',
    overall_score: 76,
    drainage_area_km2: 1355,
    routed_discharge_peak_m3s: 160,
    slope_fos_min: 1.15,
    flow_to_iy: 1,
    flow_to_ix: 2,
  };
  const cellOutlet: RegionalSummary['cells'][number] = {
    ...cellHead,
    iy: 1,
    ix: 2,
    lon: 116.25,
    overall_level: 'watch',
    overall_score: 62,
    drainage_area_km2: 2032,
    routed_discharge_peak_m3s: 285,
    slope_fos_min: 3.8,
    flow_to_iy: null,
    flow_to_ix: null,
  };
  const cells = [cellHead, cellMid, cellOutlet];
  const midTopo = traceCellHydroTopology(cells, cellMid);
  assert.deepEqual(
    midTopo.downstreamPathCells.map((c) => `${c.iy},${c.ix}`),
    ['1,1', '1,2'],
  );
  assert.equal(midTopo.downstreamEdgeKeys.has('1,1->1,2'), true);
  assert.equal(midTopo.directUpstreamCells.length, 1);
  assert.equal(midTopo.directUpstreamCells[0].ix, 0);
  assert.equal(midTopo.upstreamEdgeKeys.has('1,0->1,1'), true);

  const outletTopo = traceCellHydroTopology(cells, cellOutlet);
  assert.equal(outletTopo.upstreamCellKeys.size, 2);
  assert.equal(outletTopo.upstreamEdgeKeys.has('1,0->1,1'), true);
  assert.equal(outletTopo.upstreamEdgeKeys.has('1,1->1,2'), true);

  // Sorting & option helpers
  const opts = regionalMetricOptions(true, true, true);
  assert.ok(opts.some((o) => o.id === 'routed_discharge_peak_m3s'));
  assert.ok(opts.some((o) => o.id === 'slope_fos_min'));
  const sortedByFos = [...cells].sort((a, b) => compareRegionalCells(a, b, 'slope_fos_min'));
  assert.equal(sortedByFos[0].ix, 1); // lowest FoS (1.15) first
  const sortedByQ = [...cells].sort((a, b) =>
    compareRegionalCells(a, b, 'routed_discharge_peak_m3s'),
  );
  assert.equal(sortedByQ[0].ix, 2); // highest Q (285) first

  const mapHtml = renderToStaticMarkup(
    createElement(GeoPreviewMap, {
      lat: 28.75,
      lon: 116.0,
      siteName: 'CN-Pyl-Basin',
      en: false,
      spatialMode: 'watershed',
      bbox: [28.5, 115.75, 29.0, 116.25],
      polygon: diamondPoly,
      gridStepDeg: 0.25,
      regionalCells: cells,
      selectedCellKey: '1,1',
      outletCoord: { lat: 28.75, lon: 116.25, dischargeM3s: 285 },
    }),
  );
  assert.match(mapHtml, /forecast-flow-arrow-upstream/);
  assert.match(mapHtml, /forecast-flow-arrow-downstream/);

  const base = sampleReport();
  const dashHtml = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'light',
      report: {
        ...base,
        regional: {
          spatial_mode: 'watershed',
          bbox: [28.5, 115.75, 29.0, 116.25],
          step_deg: 0.25,
          ny: 3,
          nx: 3,
          active_cells: 3,
          area_km2: 1506,
          hotspot_lat: 28.75,
          hotspot_lon: 116.0,
          hotspot_level: 'warning',
          hotspot_score: 76,
          area_at_risk_pct: 100,
          hydro_coupled: true,
          outlet_lat: 28.75,
          outlet_lon: 116.25,
          outlet_discharge_peak_m3s: 285,
          min_slope_fos: 1.15,
          polygon: diamondPoly,
          cells,
        },
      },
      modelName: 'CoLM GridRiverLakeFlow',
      config: { ...DEFAULT_FORECAST_CONFIG, spatialMode: 'watershed' },
      savedRuns: [],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(dashHtml, /聚焦峰值热点/);
  assert.match(dashHtml, /聚焦出口断面/);
  assert.match(dashHtml, /上游汇水支流/);
  assert.match(dashHtml, /下游归槽路径/);
  assert.match(dashHtml, /上游支流汇入：/);
  assert.match(dashHtml, /距出口 1 级/);

  // Shared watershed vertex-append & docked Cockpit controls
  const basePatch = polygonBboxPatch(diamondPoly);
  assert.equal(basePatch.bboxSouth, '28.50');
  assert.equal(basePatch.bboxEast, '116.25');
  const appended = appendWatershedVertexPatch(diamondPoly, '29.20', '116.40');
  assert.ok(appended && appended.watershedPolygon);
  assert.equal(appended.watershedPolygon.length, 5);
  assert.equal(appended.bboxNorth, '29.20');
  assert.equal(appended.bboxEast, '116.40');
  assert.match(stageHtml, /地图点击：追加多边形拐点 \(4\)/);
  const dockedWiz = renderToStaticMarkup(
    createElement(ForecastWizard, {
      docked: true,
      en: false,
      step: 3,
      onStepChange: () => {},
      config: { ...DEFAULT_FORECAST_CONFIG, spatialMode: 'watershed' },
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [],
      running: false,
      progressStage: 0,
      errorMsg: null,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(dockedWiz, /平移流域中心/);
  assert.match(dockedWiz, /点击右侧地图可整体平移流域边界中心/);
});

test('Per-cell hourly hydrograph drilldown, DEM elevation/drainage map metrics, localStorage compaction, and under-map undo', () => {
  const opts = regionalMetricOptions(true, true, true, true);
  assert.ok(opts.some((o) => o.id === 'elevation_m'));
  assert.ok(opts.some((o) => o.id === 'drainage_area_km2'));
  assert.equal(formatRegionalCellMetricText(1245.7, 'elevation_m'), '1246m');
  assert.equal(formatRegionalCellMetricText(1505.6, 'drainage_area_km2'), '1506');

  const base = sampleReport();
  const nSteps = base.series.epoch_s.length;
  const makeCell = (iy: number, ix: number, elev: number, da: number, peakQ: number) => ({
    iy,
    ix,
    lat: 28.75,
    lon: 115.75 + ix * 0.25,
    elevation_m: elev,
    forecast_precip_total_mm: 50,
    max_precip_1h_mm: 12,
    colm_runoff_total_mm: 24,
    colm_runoff_peak_mm_h: 5,
    soil_sat_peak_pct: 82,
    colm_scv_peak_mm: 0,
    overall_level: 'warning' as const,
    overall_score: 74,
    flood_score: 74,
    landslide_score: 52,
    snowmelt_score: 0,
    drought_score: 0,
    slope_deg: 9.5,
    drainage_area_km2: da,
    routed_discharge_peak_m3s: peakQ,
    slope_fos_min: 1.32,
    flow_to_iy: iy,
    flow_to_ix: ix === 0 ? 1 : null,
    cell_series: {
      precip_mm_h: Array.from({ length: nSteps }, (_, i) => i + 1),
      runoff_mm_h: Array.from({ length: nSteps }, (_, i) => (i + 1) * 0.4),
      soil_sat_pct: Array.from({ length: nSteps }, (_, i) => 55 + i * 5),
      routed_discharge_m3s: Array.from({ length: nSteps }, (_, i) => peakQ * ((i + 1) / nSteps)),
    },
  });

  const drillReport: ForecastReport = {
    ...base,
    summary: { ...base.summary, hydro_coupled: true },
    series: {
      ...base.series,
      routed_discharge_m3s: Array.from({ length: nSteps }, (_, i) => 120 * ((i + 1) / nSteps)),
    },
    regional: {
      spatial_mode: 'watershed',
      bbox: [28.5, 115.75, 29.0, 116.25],
      step_deg: 0.25,
      ny: 2,
      nx: 2,
      active_cells: 2,
      area_km2: 950,
      hotspot_lat: 28.75,
      hotspot_lon: 115.75,
      hotspot_level: 'warning',
      hotspot_score: 74,
      area_at_risk_pct: 100,
      hydro_coupled: true,
      outlet_lat: 28.75,
      outlet_lon: 116.0,
      outlet_discharge_peak_m3s: 120,
      min_slope_fos: 1.32,
      cells: [makeCell(0, 0, 845, 475, 58), makeCell(0, 1, 142, 950, 120)],
    },
  };

  const dashZh = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: false,
      theme: 'light',
      report: drillReport,
      modelName: 'CoLM GridRiverLakeFlow',
      config: { ...DEFAULT_FORECAST_CONFIG, spatialMode: 'watershed' },
      savedRuns: [],
      reloading: false,
      onRerun: () => {},
      onEditWizard: () => {},
      onLoadRun: () => {},
      onDeleteRun: () => {},
      onSwitchMode: () => {},
    }),
  );
  assert.match(dashZh, /当前像元逐时过程线 · \(0, 0\)/);
  assert.match(dashZh, /像元汇流 vs 出口洪峰/);
  assert.match(dashZh, /高程 DEM \(m\)/);
  assert.match(dashZh, /汇水面积 \(km²\)/);
  assert.match(dashZh, /海拔高程：/);
  assert.match(dashZh, /845 m/);

  // Verify localStorage compaction retains cell_series only on newest saved run
  const store = new Map<string, string>();
  const origWindow = (globalThis as { window?: unknown }).window;
  (globalThis as { window: unknown }).window = {
    localStorage: {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => {
        store.set(k, v);
      },
      removeItem: (k: string) => {
        store.delete(k);
      },
    },
  };
  try {
    const olderRun: SavedForecastRun = {
      runId: 'run-old',
      createdAtIso: '2026-11-12T00:00:00Z',
      modelName: 'CoLM GridRiverLakeFlow',
      initMode: 'warm_spinup',
      hazardsFocus: ['flood'],
      report: drillReport,
    };
    const newerRun: SavedForecastRun = {
      ...olderRun,
      runId: 'run-new',
      createdAtIso: '2026-11-13T00:00:00Z',
    };
    saveForecastRun(olderRun);
    saveForecastRun(newerRun);
    const loaded = loadSavedForecastRuns();
    assert.equal(loaded.length, 2);
    assert.ok(loaded[0].report.regional?.cells[0].cell_series);
    assert.equal(loaded[1].report.regional?.cells[0].cell_series, undefined);
  } finally {
    if (origWindow === undefined) {
      delete (globalThis as { window?: unknown }).window;
    } else {
      (globalThis as { window: unknown }).window = origWindow;
    }
  }

  // Verify under-map undo button & append docked notice
  const stageHtml = renderToStaticMarkup(
    createElement(ForecastStage, {
      en: false,
      config: { ...DEFAULT_FORECAST_CONFIG, spatialMode: 'watershed' },
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [],
      running: false,
      progressStage: 0,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onJumpToStep: () => {},
      watershedClickMode: 'append',
    }),
  );
  assert.match(stageHtml, /撤销拐点/);
  assert.match(stageHtml, /导入报告 \(\.json\)/);

  const importedRaw = parseImportedForecastReport(JSON.stringify(drillReport), false);
  assert.equal(importedRaw.modelName, 'CoLM GridRiverLakeFlow');
  assert.equal(importedRaw.report.regional?.cells.length, 2);
  assert.throws(() => parseImportedForecastReport('{bad', true), /not valid JSON/i);

  const dockedAppendWiz = renderToStaticMarkup(
    createElement(ForecastWizard, {
      docked: true,
      en: false,
      step: 3,
      onStepChange: () => {},
      config: { ...DEFAULT_FORECAST_CONFIG, spatialMode: 'watershed' },
      onConfigChange: () => {},
      versions: [],
      activeVersion: null,
      savedRuns: [],
      running: false,
      progressStage: 0,
      errorMsg: null,
      onLaunch: () => {},
      onOpenSavedRun: () => {},
      onSwitchMode: () => {},
      watershedClickMode: 'append',
    }),
  );
  assert.match(dockedAppendWiz, /已开启拐点绘制：点击右侧地图即可追加流域边界拐点/);
});

test('gd-025 Guangdong 0.25 deg preset ocean-masks South China Sea and supports inundation/flash_flood/nwp4/chain UI', () => {
  const gd = SITE_PRESETS.find((p) => p.id === 'gd-025');
  assert.ok(gd);
  assert.equal(gd.defaultSpatialMode, 'watershed');
  assert.equal(gd.defaultGridStepDeg, '0.25');
  assert.equal(gd.defaultSourceId, 'ecmwf_ifs_official');
  assert.equal(gd.defaultForecastDays, 3);
  assert.equal(gd.defaultModelKey, 'official-baseline');

  const mesh = estimateRegionalMesh({
    spatialMode: gd.defaultSpatialMode ?? 'watershed',
    bboxSouth: gd.defaultBbox[0].toString(),
    bboxWest: gd.defaultBbox[1].toString(),
    bboxNorth: gd.defaultBbox[2].toString(),
    bboxEast: gd.defaultBbox[3].toString(),
    gridStepDeg: gd.defaultGridStepDeg ?? '0.25',
    watershedPolygon: gd.defaultPolygon,
  });
  assert.ok(mesh);
  assert.equal(mesh.stepDeg, 0.25);
  assert.ok(mesh.totalCells <= FORECAST_HARD_MAX_CELLS);
  assert.ok(mesh.activeCells >= 330 && mesh.activeCells <= 400, `got ${mesh.activeCells}`);

  // Major Guangdong cities inside polygon; South China Sea points masked out
  assert.equal(pointInPolygonLatLon(23.13, 113.26, gd.defaultPolygon), true); // Guangzhou
  assert.equal(pointInPolygonLatLon(22.58, 114.05, gd.defaultPolygon), true); // Shenzhen
  assert.equal(pointInPolygonLatLon(24.81, 113.6, gd.defaultPolygon), true); // Shaoguan
  assert.equal(pointInPolygonLatLon(21.27, 110.36, gd.defaultPolygon), true); // Zhanjiang
  assert.equal(pointInPolygonLatLon(23.35, 116.68, gd.defaultPolygon), true); // Shantou
  assert.equal(pointInPolygonLatLon(20.35, 111.5, gd.defaultPolygon), false); // Open sea
  assert.equal(pointInPolygonLatLon(21.35, 113.0, gd.defaultPolygon), false); // Open sea

  // Layer evaluation for inundation and flash_flood
  const mkCell = (
    iy: number,
    ix: number,
    lat: number,
    lon: number,
    depth: number,
  ): RegionalCellSummary => ({
    iy,
    ix,
    lat,
    lon,
    elevation_m: 18,
    forecast_precip_total_mm: 95,
    max_precip_1h_mm: 24,
    colm_runoff_total_mm: 48,
    colm_runoff_peak_mm_h: 6.2,
    soil_sat_peak_pct: 88,
    colm_scv_peak_mm: 0,
    overall_level: 'warning',
    overall_score: 68,
    flood_score: 64,
    landslide_score: 35,
    snowmelt_score: 0,
    drought_score: 4,
    peak_flood_depth_m: depth,
    flash_flood_score: 74,
    urban_waterlogging_score: 62,
    paw_fraction_min: 0.72,
    soil_class: 'clay_loam',
    cell_series: {
      precip_mm_h: [2, 18, 24],
      runoff_mm_h: [0.5, 4.1, 6.2],
      soil_sat_pct: [70, 82, 88],
      routed_discharge_m3s: [120, 460, 720],
      flood_depth_m: [0.05, depth * 0.6, depth],
      slope_fos: [1.9, 1.5, 1.35],
    },
  });

  const c1 = mkCell(0, 0, 23.0, 113.25, 0.95);
  const c2 = mkCell(0, 1, 23.0, 113.5, 0.25);
  const c3 = mkCell(1, 0, 23.25, 113.25, 1.35);
  const c4 = mkCell(1, 1, 23.25, 113.5, 0.1);

  assert.equal(regionalCellValueAtHour(c1, 'inundation', 2, 'instant'), 0.95);
  assert.equal(regionalCellValueAtHour(c1, 'inundation', 0, 'peak'), 0.95);
  assert.equal(regionalCellValueAtHour(c1, 'flash_flood', 0, 'peak'), 74);
  assert.ok(regionalCellValueAtHour(c1, 'flash_flood', 2, 'instant') > 60);
  assert.equal(formatLayerValue('inundation', 0.95), '0.95');
  assert.equal(formatLayerValue('flash_flood', 74.2), '74');
  assert.ok(layerColorScale('inundation', 1.5).startsWith('#'));
  assert.ok(layerColorScale('flash_flood', 74).startsWith('#'));
  assert.equal(getLayerLegendStops('inundation', true).length, 5);
  assert.equal(getLayerLegendStops('flash_flood', false).length, 4);
  assert.equal(continuousLayerRgba('inundation', 1.2).length, 4);
  assert.equal(continuousLayerRgba('flash_flood', 50).length, 4);
  assert.ok(getIsoContourLevels('inundation', 'instant', false, 0, 2.0).length >= 2);
  assert.ok(getIsoContourLevels('flash_flood', 'peak', false, 10, 90).length >= 2);

  // 4-horizon NWP soil profile support (nwp4)
  const nwp4Series: ForecastSeries = {
    time_iso: ['2026-11-15T00:00Z', '2026-11-15T01:00Z'],
    epoch_s: [1000, 4600],
    temp_c: [22, 23],
    dewpoint_c: [18, 19],
    rh_pct: [80, 82],
    qair_g_kg: [13, 14],
    psurf_hpa: [1010, 1009],
    precip_mm_h: [4, 12],
    forecast_cum_precip_mm: [4, 16],
    wind_ms: [5, 7],
    sw_down_w_m2: [100, 200],
    lw_down_w_m2: [380, 390],
    cloud_pct: [85, 90],
    api_mm: [35, 42],
    saturation_proxy_pct: [70, 78],
    runoff_proxy_mm_h: [1.5, 4.0],
    soil_layer_depths_cm: [7, 28, 100, 255],
    soil_moisture_layers_m3m3: [
      [0.34, 0.37],
      [0.32, 0.35],
      [0.3, 0.32],
      [0.29, 0.3],
    ],
  };
  const prof4 = extractSpotSoilProfile(nwp4Series, false);
  assert.equal(prof4.sourceKind, 'nwp4');
  assert.deepEqual(prof4.layerLabels, ['0–7cm', '7–28cm', '28–100cm', '100–255cm']);

  const repWithChain: ForecastReport = {
    site_name: 'Guangdong-0.25°',
    source_id: 'ecmwf_ifs_official',
    source_label: 'ECMWF Open Data',
    latitude: 23.13,
    longitude: 113.26,
    past_days: 5,
    forecast_days: 3,
    generated_at_iso: '2026-11-15T00:00Z',
    forcing_nc_path: '/tmp/f.nc',
    summary: {
      t0_index: 1,
      t0_time: '2026-11-15T01:00Z',
      t0_epoch_s: 4600,
      past_hours: 1,
      forecast_hours: 2,
      past_precip_total_mm: 4,
      forecast_precip_total_mm: 95,
      max_precip_1h_mm: 24,
      max_precip_1h_time: '2026-11-15T02:00Z',
      max_precip_24h_mm: 95,
      max_precip_24h_time: '2026-11-15T02:00Z',
      temp_min_c: 21,
      temp_max_c: 26,
      wind_max_ms: 12,
      api_at_t0_mm: 35,
      api_peak_forecast_mm: 65,
      saturation_peak_pct: 88,
      zero_crossings_forecast: 0,
      max_dry_spell_hours: 0,
      rainy_hours_forecast: 2,
      mean_sw_down_w_m2: 150,
      mean_lw_down_w_m2: 385,
      colm_executed: true,
      hydro_coupled: true,
      routed_discharge_peak_m3s: 720,
      min_slope_fos: 1.35,
    },
    hazards: [
      {
        id: 'flood',
        level: 'warning',
        score: 64,
        peak_value: 720,
        unit: 'm3/s',
        peak_time: '2026-11-15T02:00Z',
        detail_zh: '洪峰超警戒',
        detail_en: 'Peak flow elevated',
      },
    ],
    risk_windows: [],
    series: nwp4Series,
    regional: {
      spatial_mode: 'watershed',
      bbox: [23.0, 113.25, 23.25, 113.5],
      step_deg: 0.25,
      ny: 2,
      nx: 2,
      active_cells: 4,
      area_km2: 2800,
      area_at_risk_pct: 50,
      hotspot_lat: 23.25,
      hotspot_lon: 113.25,
      hotspot_level: 'warning',
      hotspot_score: 68,
      hydro_coupled: true,
      max_inundation_depth_m: 1.35,
      outlets: [
        {
          rank: 1,
          cell_idx: 2,
          iy: 1,
          ix: 0,
          lat: 23.25,
          lon: 113.25,
          basin_name: 'Pearl River Mainstem',
          drainage_area_km2: 1400,
          peak_discharge_m3s: 720,
          peak_time_idx: 2,
          bankfull_discharge_m3s: 420,
          peak_stage_ratio: 1.71,
          peak_flood_depth_m: 1.35,
        },
      ],
      cells: [c1, c2, c3, c4],
    },
    disaster_chain: {
      init_diagnostics: {
        init_mode: 'warm_restart',
        source_kind: 'ecmwf_ifs_official',
        matched_warm_cells: 4,
        total_active_cells: 4,
        assimilated_4layer_soil: true,
        assimilated_snowpack: false,
        hydrated_hydraulic_equilibrium: true,
        heterogeneous_soil_classes: ['clay_loam'],
      },
      sub_hazards: [
        {
          id: 'flash_flood',
          title: '山洪 Flash Flood',
          score: 74,
          level: 'warning',
          physical_metric_label: 'Peak 1h mm/h',
          physical_metric_value: 24,
          summary: 'High 1h rainfall on steep foothills',
        },
      ],
      coupled_cascades: ['Wet soil amplified flash flood and river overbank'],
      multi_outlet_count: 1,
      domain_peak_outflow_m3s: 720,
      max_inundation_depth_m: 1.35,
      min_wetting_fos: 1.35,
      min_paw_fraction: 0.72,
    },
  };

  const field = buildRegionalScalarField({
    report: repWithChain,
    layer: 'inundation',
    hourIdx: 2,
    valueMode: 'instant',
  });
  assert.ok(field);
  assert.ok(extractIsoContours(field, 'inundation', 'instant', false).length >= 1);

  const dashHtml = renderToStaticMarkup(
    createElement(ForecastDashboard, {
      en: true,
      theme: 'dark',
      report: repWithChain,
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
  assert.match(dashHtml, /data-testid="disaster-chain-panel"/);
  assert.match(dashHtml, /data-testid="multi-outlets-panel"/);
  assert.match(dashHtml, /Pearl River Mainstem/);
  assert.match(dashHtml, /warm_restart/);
});

test('Forecast config omits manual landtype override and exposes rawdata surface provenance', () => {
  assert.equal(DEFAULT_FORECAST_CONFIG.landtype, undefined);
  const specDefault = buildScheduleJobSpecFromConfig(DEFAULT_FORECAST_CONFIG, undefined, false);
  assert.equal(specDefault.landtype, undefined);
  assert.equal(specDefault.rawdataPath, undefined);

  const specWithRawdata = buildScheduleJobSpecFromConfig(
    { ...DEFAULT_FORECAST_CONFIG, rawdataPath: ' /data/colm/rawdata ' },
    undefined,
    false,
  );
  assert.equal(specWithRawdata.rawdataPath, '/data/colm/rawdata');

  assert.equal(surfaceSourceLabel('rawdata_mksrfdata', false), 'CoLM rawdata → mksrfdata-rs 制备');
  assert.equal(surfaceSourceLabel('rawdata_mksrfdata', true), 'CoLM rawdata → mksrfdata-rs');

  const rep = sampleReport();
  rep.summary.surface_source = 'rawdata_mksrfdata';
  rep.summary.rawdata_path = '/data/colm/rawdata';
  const mdZh = formatBriefingMarkdown(rep, 'Official Baseline', false);
  assert.match(mdZh, /CoLM rawdata → mksrfdata-rs 制备/);
  const mdEn = formatBriefingMarkdown(rep, 'Official Baseline', true);
  assert.match(mdEn, /CoLM rawdata → mksrfdata-rs/);
});
