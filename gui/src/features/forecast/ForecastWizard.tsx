import { useMemo, useRef, useState, type ChangeEvent } from 'react';
import { Button, Card, Field, Input, Notice, Select } from '../../components/ui';
import { hasBackend } from '../../lib/ipc';
import { errorText } from '../../lib/utils';
import { pickAndImportWatershedDesktop, uploadWatershedBoundaryFile } from './forecast-api';
import GeoPreviewMap from './GeoPreviewMap';
import {
  FORECAST_SOURCES,
  SITE_PRESETS,
  appendWatershedVertexPatch,
  buildForecastModelCatalog,
  estimateRegionalMesh,
  expectedForcingFilename,
  hazardTitle,
  polygonBboxPatch,
  recenterRegionalPatch,
  resolvedForcingHostDir,
  resolvedForcingHostPath,
  validateRegionalBounds,
  type ForecastConfigState,
  type ForecastHorizonDays,
  type HazardId,
  type PastTransitionDays,
  type SavedForecastRun,
} from './forecast-model';
import type { FrozenRevision } from '../../lib/types';

export type WizardStep = 1 | 2 | 3 | 4;

const HORIZON_OPTIONS: ForecastHorizonDays[] = [3, 7, 14];
const PAST_OPTIONS: PastTransitionDays[] = [1, 3, 5];
const HAZARD_IDS: HazardId[] = ['flood', 'landslide', 'snowmelt', 'drought'];

export default function ForecastWizard({
  en,
  step,
  onStepChange,
  config,
  onConfigChange,
  versions,
  activeVersion,
  savedRuns,
  running,
  progressStage,
  errorMsg,
  onLaunch,
  onOpenSavedRun,
  onSwitchMode,
  docked = false,
  watershedClickMode: watershedClickModeProp,
  onWatershedClickModeChange,
  rawdataAvailable,
  rawdataDir,
}: {
  en: boolean;
  step: WizardStep;
  onStepChange: (next: WizardStep) => void;
  config: ForecastConfigState;
  onConfigChange: (patch: Partial<ForecastConfigState>) => void;
  versions: FrozenRevision[];
  activeVersion: FrozenRevision | null;
  savedRuns: SavedForecastRun[];
  running: boolean;
  progressStage: number;
  errorMsg: string | null;
  onLaunch: () => void;
  onOpenSavedRun: (run: SavedForecastRun) => void;
  onSwitchMode: () => void;
  docked?: boolean;
  watershedClickMode?: 'recenter' | 'append';
  onWatershedClickModeChange?: (next: 'recenter' | 'append') => void;
  rawdataAvailable?: boolean;
  rawdataDir?: string | null;
}) {
  const [inspectParamKey, setInspectParamKey] = useState<string | null>(null);
  const [polyDraft, setPolyDraft] = useState<string | null>(null);
  const [localWatershedClickMode, setLocalWatershedClickMode] = useState<'recenter' | 'append'>(
    'recenter',
  );
  const watershedClickMode = watershedClickModeProp ?? localWatershedClickMode;
  const setWatershedClickMode = (
    updater: 'recenter' | 'append' | ((prev: 'recenter' | 'append') => 'recenter' | 'append'),
  ) => {
    const next = typeof updater === 'function' ? updater(watershedClickMode) : updater;
    setLocalWatershedClickMode(next);
    onWatershedClickModeChange?.(next);
  };
  const [boundaryNotice, setBoundaryNotice] = useState<{
    tone: 'info' | 'error';
    text: string;
  } | null>(null);
  const boundaryInputRef = useRef<HTMLInputElement | null>(null);

  const applyImportedBoundary = (
    polygon: [number, number][],
    bbox: [number, number, number, number],
    label: string,
    suggestedName?: string,
  ) => {
    const [s, w, n, e] = bbox;
    setPolyDraft(null);
    onConfigChange({
      ...(suggestedName
        ? {
            siteName:
              suggestedName.replace(/[^A-Za-z0-9._-]/g, '_').slice(0, 32) || config.siteName,
          }
        : {}),
      watershedPolygon: polygon,
      bboxSouth: s.toFixed(2),
      bboxWest: w.toFixed(2),
      bboxNorth: n.toFixed(2),
      bboxEast: e.toFixed(2),
      latitude: (0.5 * (s + n)).toFixed(4),
      longitude: (0.5 * (w + e)).toFixed(4),
    });
    setBoundaryNotice({
      tone: 'info',
      text: en
        ? `Imported watershed boundary from ${label} (${polygon.length} vertices, [${s.toFixed(2)}..${n.toFixed(2)}°N]).`
        : `已导入流域边界 ${label}（${polygon.length} 个拐点，[${s.toFixed(2)}..${n.toFixed(2)}°N, ${w.toFixed(2)}..${e.toFixed(2)}°E]）。`,
    });
  };

  const handleImportBoundaryClick = async () => {
    setBoundaryNotice(null);
    if (!hasBackend()) {
      boundaryInputRef.current?.click();
      return;
    }
    try {
      const parsed = await pickAndImportWatershedDesktop();
      if (!parsed) return;
      applyImportedBoundary(parsed.polygon, parsed.bbox, parsed.file_name);
    } catch (error) {
      setBoundaryNotice({ tone: 'error', text: errorText(error) });
    }
  };

  const handleBrowserBoundaryFile = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (!file) return;
    setBoundaryNotice(null);
    try {
      const parsed = await uploadWatershedBoundaryFile(file);
      applyImportedBoundary(parsed.polygon, parsed.bbox, parsed.file_name || file.name);
    } catch (error) {
      setBoundaryNotice({ tone: 'error', text: errorText(error) });
    }
  };
  const serializedPoly = useMemo(
    () => config.watershedPolygon.map(([la, lo]) => `${la.toFixed(2)},${lo.toFixed(2)}`).join('; '),
    [config.watershedPolygon],
  );
  const catalog = buildForecastModelCatalog(versions, activeVersion);
  const selectedModel = catalog.find((item) => item.key === config.modelKey) ?? catalog[0];
  const selectedSource =
    FORECAST_SOURCES.find((src) => src.id === config.sourceId) ?? FORECAST_SOURCES[0];
  const targetValidation = validateRegionalBounds(config, en);
  const meshEst = estimateRegionalMesh(config);
  const isRegional = config.spatialMode !== 'point';
  const step3Subtitle =
    config.spatialMode === 'point'
      ? `${config.siteName || 'Site'} (${config.latitude}°, ${config.longitude}°)`
      : meshEst
        ? `${config.siteName || 'Region'} · ${meshEst.ny}×${meshEst.nx} (${meshEst.stepDeg}°)`
        : `${config.siteName || 'Region'} (${config.spatialMode})`;

  const steps: { id: WizardStep; title: string; subtitle: string }[] = [
    {
      id: 1,
      title: en ? 'Model Version' : '预报模型版本',
      subtitle: selectedModel.name,
    },
    {
      id: 2,
      title: en ? 'Forcing Data' : '驱动场预报数据',
      subtitle: `${selectedSource.provider} · ${config.forecastDays}d`,
    },
    {
      id: 3,
      title: en ? 'Region & Site' : '预报区域与站点',
      subtitle: step3Subtitle,
    },
    {
      id: 4,
      title: en ? 'Init & Launch' : '初始场与起报确认',
      subtitle:
        config.initMode === 'warm_spinup'
          ? en
            ? `${config.pastDays}d Transition Spinup`
            : `${config.pastDays}天过渡衔接`
          : config.initMode === 'warm_restart'
            ? en
              ? 'Restart + Transition'
              : '热启动 + 过渡'
            : en
              ? 'Fast Demo'
              : '快速测试',
    },
  ];

  const toggleHazard = (id: HazardId) => {
    const exists = config.hazardsFocus.includes(id);
    if (exists && config.hazardsFocus.length === 1) return;
    onConfigChange({
      hazardsFocus: exists
        ? config.hazardsFocus.filter((item) => item !== id)
        : [...config.hazardsFocus, id],
    });
  };

  const meshTag = meshEst ? `${meshEst.ny}×${meshEst.nx}` : '';
  const isHydro = true;
  const progressLabels = en
    ? [
        `Connecting ${selectedSource.nameEn} (past transition + forecast)`,
        isRegional
          ? `Synthesizing ${meshTag || 'regional'} CoLM grid surface & gridded NetCDF forcing`
          : 'Synthesizing single-point site.nc & CoLM NetCDF forcing file',
        isHydro
          ? isRegional
            ? `Running parallel CoLM-rs + GridRiverLakeFlow (1D HLL) & Slope FoS (${meshEst ? meshEst.activeCells : 'grid'} cells)`
            : 'Running CoLM-rs physics + GridRiverLakeFlow routing & Slope FoS diagnostic'
          : isRegional
            ? `Running parallel mksrfdata-rs → mkinidata-rs → colm-rs (${meshEst ? meshEst.activeCells : 'grid'} cells)`
            : 'Running mksrfdata-rs → mkinidata-rs → colm-rs physics solver',
        isHydro
          ? isRegional
            ? 'Extracting outlet flood hydrograph, minimum slope FoS & hotspot diagnostics'
            : 'Extracting runoff, slope FoS & snowmelt outputs for hazard diagnosis'
          : isRegional
            ? 'Extracting regional runoff, soil saturation & snowmelt grids for hotspot diagnosis'
            : 'Extracting soil moisture, runoff & snowmelt outputs for hazard diagnosis',
      ]
    : [
        `连接 ${selectedSource.nameZh} 拉取历史过渡 + 未来逐时预报`,
        isRegional
          ? `合成 ${meshTag || '区域'} 网格地表参数与 CoLM 区域 NetCDF 强迫场`
          : '合成单点站点参数 site.nc 与 CoLM POINT NetCDF 强迫驱动场',
        isHydro
          ? isRegional
            ? `并行执行 CoLM-rs 与原生 GridRiverLakeFlow 河湖流-边坡安全系数 FoS (${meshEst ? meshEst.activeCells : '多'}像元)`
            : '执行 CoLM-rs 陆面物理求解 + 原生 GridRiverLakeFlow 边坡安全系数 FoS 诊断'
          : isRegional
            ? `并行执行 mksrfdata-rs → mkinidata-rs → colm-rs (${meshEst ? meshEst.activeCells : '多'}像元求解)`
            : '顺序执行 mksrfdata-rs → mkinidata-rs → colm-rs 陆面物理求解',
        isHydro
          ? isRegional
            ? '提取流域出口控制断面洪峰、边坡最低 FoS 与高危像元排行并生成预警看板'
            : '提取径流、边坡安全系数 FoS 与雪融成果并生成风险预警看板'
          : isRegional
            ? '提取区域 f_rnof / f_h2osoi / f_scv 网格输出与热点排行并生成预警看板'
            : '提取 f_rnof / f_h2osoi / f_scv 等物理输出结果并生成风险预警看板',
      ];

  return (
    <div className={`forecast-wizard-wrap ${docked ? 'is-docked' : ''}`}>
      <div className="forecast-wizard-navwrap">
        <div className="forecast-wizard-navwrap-inner">
          <div
            className="forecast-stepper"
            role="tablist"
            aria-label={en ? 'Forecast setup steps' : '实时预报配置步骤'}
          >
            {steps.map((item) => {
              const isActive = item.id === step;
              const isDone = item.id < step;
              return (
                <button
                  key={item.id}
                  type="button"
                  role="tab"
                  aria-selected={isActive}
                  disabled={running}
                  className={`forecast-step-btn ${isActive ? 'is-active' : ''} ${isDone ? 'is-done' : ''}`}
                  onClick={() => onStepChange(item.id)}
                >
                  <span className="forecast-step-index">{isDone ? '✓' : item.id}</span>
                  <span className="forecast-step-label">
                    <strong>{item.title}</strong>
                    <span>{item.subtitle}</span>
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      </div>

      <div className="forecast-scroll">
        <main className="forecast-main">
          {!docked && savedRuns.length > 0 && (
            <Notice tone="info">
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  flexWrap: 'wrap',
                  gap: 8,
                }}
              >
                <span>
                  {en
                    ? `Found ${savedRuns.length} cached forecast run(s); latest: ${savedRuns[0].report.site_name} (${savedRuns[0].createdAtIso}).`
                    : `检测到本地共有 ${savedRuns.length} 条历史起报缓存；最近一次为 ${savedRuns[0].report.site_name}（${savedRuns[0].createdAtIso}）。`}
                </span>
                <Button onClick={() => onOpenSavedRun(savedRuns[0])} disabled={running}>
                  {en ? 'Open Latest Dashboard' : '直接查看最近一次预报看板'}
                </Button>
              </div>
            </Notice>
          )}

          {step === 1 && (
            <Card
              title={en ? 'Step 1 · Operational Model Version' : '第 1 步 · 选择实时预报模型版本'}
              description={
                en
                  ? 'Select an operational or hindcast-calibrated frozen version for disaster forecasting. Research editing/branching stays isolated in Historical Hindcast mode.'
                  : '面向业务起报与灾种物理能力筛选可用版本；代码修改与版本冻结保留在「历史回报」模式，本页仅作业务版本调度。'
              }
            >
              <div className="forecast-grid">
                {catalog.map((model) => {
                  const selected = model.key === selectedModel.key;
                  return (
                    <div
                      key={model.key}
                      role="button"
                      tabIndex={model.enabled ? 0 : -1}
                      aria-disabled={!model.enabled}
                      className={`forecast-option-card ${selected ? 'is-selected' : ''} ${!model.enabled ? 'is-disabled' : ''}`}
                      onClick={() => model.enabled && onConfigChange({ modelKey: model.key })}
                      onKeyDown={(e) => {
                        if (model.enabled && (e.key === 'Enter' || e.key === ' ')) {
                          e.preventDefault();
                          onConfigChange({ modelKey: model.key });
                        }
                      }}
                    >
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                        <div className="forecast-card-head">
                          <h3 className="forecast-card-title">{model.name}</h3>
                          <span
                            className={`forecast-badge ${
                              model.enabled ? (selected ? 'tone-accent' : 'tone-ok') : 'tone-muted'
                            }`}
                          >
                            {en ? model.badgeEn : model.badgeZh}
                          </span>
                        </div>
                        <p className="muted" style={{ margin: 0, fontSize: '0.84rem' }}>
                          {en ? model.summaryEn : model.summaryZh}
                        </p>
                        <div className="forecast-tag-row">
                          {(en ? model.capabilitiesEn : model.capabilitiesZh).map((cap) => (
                            <span key={cap} className="forecast-tag">
                              {cap}
                            </span>
                          ))}
                        </div>
                      </div>
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 8,
                          paddingTop: 6,
                          borderTop: '1px solid var(--border)',
                        }}
                      >
                        <span className="muted forecast-mono">
                          #{model.fingerprint} ·{' '}
                          {en
                            ? `${model.paramOverrideCount} override(s)`
                            : `${model.paramOverrideCount} 项率定参数`}
                        </span>
                        {model.raw && (
                          <Button
                            variant="ghost"
                            onClick={(e) => {
                              e.stopPropagation();
                              setInspectParamKey(inspectParamKey === model.key ? null : model.key);
                            }}
                          >
                            {inspectParamKey === model.key
                              ? en
                                ? 'Hide Details'
                                : '收起参数'
                              : en
                                ? 'Inspect Physics'
                                : '查看参数'}
                          </Button>
                        )}
                      </div>
                      {inspectParamKey === model.key && model.raw && (
                        <div
                          style={{
                            padding: 10,
                            borderRadius: 6,
                            background: 'var(--elevated)',
                            fontSize: '0.79rem',
                          }}
                        >
                          <div>
                            <strong>{en ? 'Applicable Sites:' : '适用站点：'}</strong>
                            {model.sites.length ? model.sites.join(', ') : en ? 'General' : '通用'}
                          </div>
                          <div>
                            <strong>{en ? 'Physics Schemes:' : '物理方案覆盖：'}</strong>
                            {Object.keys(model.raw.overlay.physics).length || 0}
                          </div>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
              <div style={{ marginTop: 12 }}>
                <Notice tone="info">
                  <div
                    style={{
                      display: 'flex',
                      flexWrap: 'wrap',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                    }}
                  >
                    <span>
                      {en
                        ? 'Native GridRiverLakeFlow (1D shallow-water HLL channel & 10-layer floodplain routing) and distributed infinite-slope Safety Factor (FoS) are active by default.'
                        : '内置原生 GridRiverLakeFlow 河湖流（1D 浅水 HLL 河道与 10 层漫滩演算），并同步计算分布式无限边坡安全系数（FoS）。'}
                      {config.spatialMode === 'point'
                        ? en
                          ? ' (Currently in Single-Point mode — switch to Watershed Catchment for full 2D basin routing.)'
                          : '（当前处于「单点站点」模式；切换为「流域边界」可获得完整二维河湖流汇流。）'
                        : ''}
                    </span>
                    {config.spatialMode === 'point' && (
                      <Button
                        variant="secondary"
                        style={{ padding: '4px 10px', fontSize: '0.78rem' }}
                        onClick={() => onConfigChange({ spatialMode: 'watershed' })}
                      >
                        {en ? 'Switch to Watershed Mode' : '一键切换至流域模式'}
                      </Button>
                    )}
                  </div>
                </Notice>
              </div>
              {versions.length === 0 && (
                <div style={{ marginTop: 12 }}>
                  <Notice tone="info">
                    {en
                      ? 'The isolated CoLM Disaster workspace has no custom frozen versions registered yet. You can run immediately using the Built-in Baseline, or register/freeze calibrated models in Historical Hindcast mode.'
                      : '隔离后的 CoLM Disaster 数据目录中暂未登记历史冻结版本，您可直接使用内置“水热灾害基线版”起报，也可后续在「历史回报」模式中登记并冻结率定修订。'}
                  </Notice>
                </div>
              )}
            </Card>
          )}

          {step === 2 && (
            <Card
              title={
                en ? 'Step 2 · Forecast Forcing Data Source' : '第 2 步 · 选择驱动场预报数据源'
              }
              description={
                en
                  ? 'Open-Meteo IFS, ECMWF IFS-ENS 51-Member Ensemble, Official ECMWF Open Data (GRIB2), and Official NOAA GFS 0.25° (GRIB2) run natively in pure Rust without API keys or Python. Historical ERA5-Land CDS reanalysis cache downloads use ~/.cdsapirc.'
                  : 'Open-Meteo IFS、ECMWF IFS-ENS 51-成员集合概率预报、ECMWF 官方 Open Data (GRIB2) 与 NOAA GFS 0.25° (GRIB2) 均已接入纯 Rust 免 Key 直连引擎，无需 Python 或密钥即可起报；历史 ERA5-Land CDS 缓存下载使用 ~/.cdsapirc。'
              }
            >
              <div style={{ marginBottom: 16 }}>
                <span className="field-label" style={{ display: 'block', marginBottom: 8 }}>
                  {en ? 'Forward Forecast Lead Horizon' : '前向预报时效窗口'}
                </span>
                <div className="forecast-seg-row">
                  {HORIZON_OPTIONS.map((days) => (
                    <button
                      key={days}
                      type="button"
                      className={`forecast-seg-btn ${config.forecastDays === days ? 'is-active' : ''}`}
                      onClick={() => onConfigChange({ forecastDays: days })}
                    >
                      {en ? `${days} Days (${days * 24}h)` : `未来 ${days} 天 (${days * 24}h)`}
                    </button>
                  ))}
                </div>
              </div>

              <div className="forecast-grid">
                {FORECAST_SOURCES.map((src) => {
                  const selected = src.id === config.sourceId;
                  return (
                    <button
                      key={src.id}
                      type="button"
                      disabled={!src.enabled}
                      className={`forecast-option-card ${selected ? 'is-selected' : ''} ${!src.enabled ? 'is-disabled' : ''}`}
                      onClick={() => src.enabled && onConfigChange({ sourceId: src.id })}
                    >
                      <div
                        style={{ display: 'flex', flexDirection: 'column', gap: 6, width: '100%' }}
                      >
                        <div className="forecast-card-head">
                          <h3 className="forecast-card-title">{en ? src.nameEn : src.nameZh}</h3>
                          <span
                            className={`forecast-badge ${src.enabled ? 'tone-ok' : 'tone-muted'}`}
                          >
                            {en ? src.statusEn : src.statusZh}
                          </span>
                        </div>
                        <div className="forecast-tag-row">
                          <span className="forecast-tag">{src.provider}</span>
                          <span className="forecast-tag">{src.resolution}</span>
                          <span
                            className={`forecast-badge ${src.requiresKey ? 'tone-warning' : 'tone-accent'}`}
                          >
                            {en ? src.keyBadgeEn : src.keyBadgeZh}
                          </span>
                        </div>
                        <p className="muted" style={{ margin: 0, fontSize: '0.83rem' }}>
                          {en ? src.horizonNoteEn : src.horizonNoteZh}
                        </p>
                      </div>
                      <div
                        className="forecast-mono muted"
                        style={{
                          width: '100%',
                          paddingTop: 8,
                          borderTop: '1px solid var(--border)',
                          fontSize: '0.74rem',
                        }}
                      >
                        {src.variables}
                      </div>
                    </button>
                  );
                })}
              </div>
            </Card>
          )}

          {step === 3 && (
            <Card
              title={
                en ? 'Step 3 · Forecast Region & Target Site' : '第 3 步 · 选择预报区域 / 监测站点'
              }
              description={
                en
                  ? 'Supports Single-Point Monitoring, 2D Lat-Lon Regional Bounding Grids, and Watershed Catchment Polygons — generating pure-Rust CF-compliant NetCDF forcing and distributed parallel CoLM-rs simulations.'
                  : '完整支持「单点监测站」、「矩形区域 2D 网格」与「流域多边形」三种空间域模式；区域/流域模式下直接解码 NWP 区域三维场并并行驱动多像元 CoLM-rs，识别高危空间热点。'
              }
            >
              <div style={{ marginBottom: 16 }}>
                <span className="field-label" style={{ display: 'block', marginBottom: 8 }}>
                  {en ? 'Spatial Domain Mode' : '空间域类型'}
                </span>
                <div className="forecast-seg-row">
                  <button
                    type="button"
                    className={`forecast-seg-btn ${config.spatialMode === 'point' ? 'is-active' : ''}`}
                    onClick={() => onConfigChange({ spatialMode: 'point' })}
                  >
                    {en ? 'Point / Station' : '单点 / 监测站'}
                  </button>
                  <button
                    type="button"
                    className={`forecast-seg-btn ${config.spatialMode === 'bbox' ? 'is-active' : ''}`}
                    onClick={() => onConfigChange({ spatialMode: 'bbox' })}
                  >
                    {en ? 'Lat-Lon Bounding Box' : '矩形区域网格 (Bbox)'}
                  </button>
                  <button
                    type="button"
                    className={`forecast-seg-btn ${config.spatialMode === 'watershed' ? 'is-active' : ''}`}
                    onClick={() => onConfigChange({ spatialMode: 'watershed' })}
                  >
                    {en ? 'Watershed / Catchment' : '流域边界 (Catchment)'}
                  </button>
                </div>
              </div>

              <div style={{ marginBottom: 14 }}>
                <span className="field-label" style={{ display: 'block', marginBottom: 8 }}>
                  {config.spatialMode === 'point'
                    ? en
                      ? 'Quick Reference Disaster Sites'
                      : '快捷参考站（典型灾种代表站点）'
                    : en
                      ? 'Quick Reference Disaster Basins & Regions'
                      : '快捷流域与灾害试验区预设（自动填充包络框与流域边界）'}
                </span>
                <div className="forecast-preset-strip">
                  {SITE_PRESETS.map((preset) => {
                    const active =
                      config.siteName.trim() === preset.name &&
                      Math.abs(Number(config.latitude) - preset.latitude) < 1e-4 &&
                      Math.abs(Number(config.longitude) - preset.longitude) < 1e-4;
                    return (
                      <button
                        key={preset.id}
                        type="button"
                        className={`forecast-option-card ${active ? 'is-selected' : ''}`}
                        style={{ padding: 10 }}
                        onClick={() =>
                          onConfigChange({
                            siteName: preset.name,
                            latitude: preset.latitude.toString(),
                            longitude: preset.longitude.toString(),
                            bboxSouth: preset.defaultBbox[0].toFixed(2),
                            bboxWest: preset.defaultBbox[1].toFixed(2),
                            bboxNorth: preset.defaultBbox[2].toFixed(2),
                            bboxEast: preset.defaultBbox[3].toFixed(2),
                            watershedPolygon: preset.defaultPolygon,
                            ...(preset.defaultSpatialMode
                              ? { spatialMode: preset.defaultSpatialMode }
                              : {}),
                            ...(preset.defaultSourceId ? { sourceId: preset.defaultSourceId } : {}),
                            ...(preset.defaultGridStepDeg
                              ? { gridStepDeg: preset.defaultGridStepDeg }
                              : {}),
                            ...(preset.defaultForecastDays
                              ? { forecastDays: preset.defaultForecastDays }
                              : {}),
                            ...(preset.defaultModelKey ? { modelKey: preset.defaultModelKey } : {}),
                          })
                        }
                      >
                        <div className="forecast-card-head" style={{ width: '100%' }}>
                          <strong style={{ fontSize: '0.86rem' }}>
                            {en ? preset.labelEn : preset.labelZh}
                          </strong>
                          <span className="forecast-badge tone-muted">
                            {config.spatialMode === 'point'
                              ? `${preset.latitude}°, ${preset.longitude}°`
                              : `${preset.defaultBbox[0]}..${preset.defaultBbox[2]}°N`}
                          </span>
                        </div>
                        <span className="muted" style={{ fontSize: '0.75rem' }}>
                          {en ? preset.focusEn : preset.focusZh}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className={docked ? 'forecast-docked-fields' : 'forecast-spatial-split'}>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                  <Field
                    label={
                      config.spatialMode === 'point'
                        ? en
                          ? 'Site Identifier'
                          : '站点名称 / 标识'
                        : en
                          ? 'Region / Basin Identifier'
                          : '区域 / 流域名称标识'
                    }
                    hint={
                      en
                        ? 'Alphanumeric, underscore, dot, or hyphen; defines NetCDF filename.'
                        : '用于标注预报看板并生成 NetCDF 强迫文件名（仅支持英文/数字/-/_/.)'
                    }
                  >
                    <Input
                      value={config.siteName}
                      onChange={(e) => onConfigChange({ siteName: e.currentTarget.value })}
                      placeholder="CN-Pyl"
                    />
                  </Field>

                  {config.spatialMode === 'point' ? (
                    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
                      <Field label={en ? 'Latitude' : '纬度'} unit="°N (-90 ~ 90)">
                        <Input
                          value={config.latitude}
                          onChange={(e) => onConfigChange({ latitude: e.currentTarget.value })}
                          placeholder="41.79"
                        />
                      </Field>
                      <Field label={en ? 'Longitude' : '经度'} unit="°E (-180 ~ 180)">
                        <Input
                          value={config.longitude}
                          onChange={(e) => onConfigChange({ longitude: e.currentTarget.value })}
                          placeholder="115.75"
                        />
                      </Field>
                    </div>
                  ) : (
                    <>
                      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                        <Field label={en ? 'South Lat' : '南边界纬度'} unit="°N">
                          <Input
                            value={config.bboxSouth}
                            onChange={(e) => onConfigChange({ bboxSouth: e.currentTarget.value })}
                            placeholder="28.50"
                          />
                        </Field>
                        <Field label={en ? 'North Lat' : '北边界纬度'} unit="°N">
                          <Input
                            value={config.bboxNorth}
                            onChange={(e) => onConfigChange({ bboxNorth: e.currentTarget.value })}
                            placeholder="29.80"
                          />
                        </Field>
                        <Field label={en ? 'West Lon' : '西边界经度'} unit="°E">
                          <Input
                            value={config.bboxWest}
                            onChange={(e) => onConfigChange({ bboxWest: e.currentTarget.value })}
                            placeholder="115.60"
                          />
                        </Field>
                        <Field label={en ? 'East Lon' : '东边界经度'} unit="°E">
                          <Input
                            value={config.bboxEast}
                            onChange={(e) => onConfigChange({ bboxEast: e.currentTarget.value })}
                            placeholder="116.80"
                          />
                        </Field>
                      </div>
                      <div
                        style={{
                          display: 'grid',
                          gridTemplateColumns: '1fr 1fr',
                          gap: 10,
                          alignItems: 'end',
                        }}
                      >
                        <Field label={en ? 'Grid Step' : '区域网格步长'} unit="°">
                          <Select
                            aria-label={en ? 'Grid Step' : '区域网格步长'}
                            value={config.gridStepDeg}
                            onChange={(e) => onConfigChange({ gridStepDeg: e.currentTarget.value })}
                          >
                            <option value="0.25">0.25° (~28 km · Native NWP)</option>
                            <option value="0.50">0.50° (~55 km · Broad Basin)</option>
                            <option value="1.00">1.00° (~110 km · Macro Region)</option>
                          </Select>
                        </Field>
                        {meshEst && (
                          <div
                            className="forecast-kv-row"
                            style={{
                              padding: '6px 10px',
                              borderRadius: 6,
                              background: 'var(--bg-subtle, rgba(148,163,184,0.1))',
                            }}
                          >
                            <span className="muted" style={{ fontSize: '0.73rem' }}>
                              {en ? 'Active Mesh' : '网格规模与有效像元'}
                            </span>
                            <strong style={{ fontSize: '0.82rem' }}>
                              {meshEst.ny}×{meshEst.nx} (
                              {config.spatialMode === 'watershed'
                                ? `${meshEst.activeCells}/${meshEst.totalCells} ${en ? 'active' : '有效'}`
                                : `${meshEst.totalCells} ${en ? 'cells' : '像元'}`}
                              ) · ~
                              {(config.spatialMode === 'watershed'
                                ? meshEst.activeAreaKm2
                                : meshEst.areaKm2
                              ).toLocaleString()}{' '}
                              km²
                            </strong>
                          </div>
                        )}
                      </div>
                      {config.spatialMode === 'watershed' && (
                        <Field
                          label={
                            en
                              ? `Catchment Boundary Polygon (${config.watershedPolygon.length} vertices)`
                              : `流域多边形边界 (${config.watershedPolygon.length} 个拐点)`
                          }
                          hint={
                            en
                              ? 'CoLM masks inactive grid cells outside the polygon into _FillValue and simulates only the inner watershed.'
                              : '支持格式：lat,lon; lat,lon; ...；超出流域多边形的网格自动掩膜，仅求解流域内水热过程。'
                          }
                        >
                          <Input
                            value={polyDraft ?? serializedPoly}
                            onFocus={() => setPolyDraft(serializedPoly)}
                            onBlur={() => setPolyDraft(null)}
                            onChange={(e) => {
                              const raw = e.currentTarget.value;
                              setPolyDraft(raw);
                              const pts: [number, number][] = [];
                              for (const seg of raw.split(';')) {
                                const parts = seg
                                  .split(',')
                                  .map((s) => Number.parseFloat(s.trim()));
                                if (
                                  parts.length === 2 &&
                                  parts.every(Number.isFinite) &&
                                  parts[0] >= -90 &&
                                  parts[0] <= 90 &&
                                  parts[1] >= -180 &&
                                  parts[1] <= 180
                                ) {
                                  pts.push([parts[0], parts[1]]);
                                }
                              }
                              if (pts.length >= 3) {
                                onConfigChange(polygonBboxPatch(pts));
                              }
                            }}
                          />
                          <div
                            style={{
                              display: 'flex',
                              flexWrap: 'wrap',
                              gap: 6,
                              marginTop: 6,
                            }}
                          >
                            <Button
                              type="button"
                              style={{ padding: '4px 10px', fontSize: '0.78rem' }}
                              variant={watershedClickMode === 'append' ? 'primary' : 'ghost'}
                              onClick={() =>
                                setWatershedClickMode((m) =>
                                  m === 'append' ? 'recenter' : 'append',
                                )
                              }
                            >
                              {watershedClickMode === 'append'
                                ? en
                                  ? 'Click Map to Add Vertex (On)'
                                  : '点击地图追加拐点（开启中）'
                                : en
                                  ? 'Move Basin'
                                  : '平移流域中心'}
                            </Button>
                            <Button
                              type="button"
                              style={{ padding: '4px 10px', fontSize: '0.78rem' }}
                              variant="ghost"
                              disabled={config.watershedPolygon.length <= 3}
                              onClick={() => {
                                if (config.watershedPolygon.length <= 3) return;
                                const nextPoly = config.watershedPolygon.slice(0, -1);
                                setPolyDraft(null);
                                onConfigChange(polygonBboxPatch(nextPoly));
                              }}
                            >
                              {en ? 'Undo Vertex' : '撤销拐点'}
                            </Button>
                            <Button
                              type="button"
                              style={{ padding: '4px 10px', fontSize: '0.78rem' }}
                              variant="ghost"
                              onClick={() => {
                                const s = Number.parseFloat(config.bboxSouth);
                                const w = Number.parseFloat(config.bboxWest);
                                const n = Number.parseFloat(config.bboxNorth);
                                const e = Number.parseFloat(config.bboxEast);
                                if (![s, w, n, e].every(Number.isFinite) || s >= n || w >= e) {
                                  return;
                                }
                                setPolyDraft(null);
                                onConfigChange({
                                  watershedPolygon: [
                                    [Number(s.toFixed(2)), Number(w.toFixed(2))],
                                    [Number(s.toFixed(2)), Number(e.toFixed(2))],
                                    [Number(n.toFixed(2)), Number(e.toFixed(2))],
                                    [Number(n.toFixed(2)), Number(w.toFixed(2))],
                                  ],
                                });
                              }}
                            >
                              {en ? 'Reset to Bbox' : '重置为矩形边界'}
                            </Button>
                            <Button
                              type="button"
                              style={{ padding: '4px 10px', fontSize: '0.78rem' }}
                              variant="secondary"
                              onClick={() => void handleImportBoundaryClick()}
                            >
                              {en
                                ? 'Import .geojson / .shp / .zip'
                                : '导入边界 (.geojson/.shp/.zip)'}
                            </Button>
                            <input
                              ref={boundaryInputRef}
                              type="file"
                              accept=".geojson,.json,.zip,.shp"
                              style={{ display: 'none' }}
                              onChange={(ev) => void handleBrowserBoundaryFile(ev)}
                            />
                          </div>
                          {boundaryNotice && (
                            <div style={{ marginTop: 8 }}>
                              <Notice tone={boundaryNotice.tone}>{boundaryNotice.text}</Notice>
                            </div>
                          )}
                        </Field>
                      )}
                    </>
                  )}

                  <Field
                    label={
                      en
                        ? 'Surface Parameterization (CoLM rawdata → mksrfdata-rs)'
                        : '下垫面参数制备（CoLM rawdata → mksrfdata-rs）'
                    }
                    hint={
                      en
                        ? rawdataDir
                          ? `Auto-extracting IGBP land cover, 15″ LAI/SAI & canopy height (plant_15s), 8-layer soil texture/organic matter (soil/), topography & lake depth via mksrfdata-rs from: ${rawdataDir}`
                          : 'Automatically extracts IGBP land cover, 15″ LAI/SAI & canopy height (plant_15s), 8-layer soil properties (soil/), topography & lake depth via mksrfdata-rs when DEF_dir_rawdata is mounted; falls back to terrain-climate derivation when offline.'
                        : rawdataDir
                          ? `已检测到 CoLM rawdata（${rawdataDir}），运行时将调用 mksrfdata-rs 自动提取 IGBP 地类、15″ LAI/SAI 与冠层高度（plant_15s）、8 层土壤质地与有机质（soil/）、地形高程与湖深。`
                          : '挂载 DEF_dir_rawdata 后将调用 mksrfdata-rs 自动从 rawdata（landtypes / plant_15s / soil / topography / lake_depth）制备下垫面；未挂载时自动回退到基于 DEM 与气候态的地形-水热推演。'
                    }
                  >
                    <Input
                      aria-label={
                        en
                          ? 'Optional CoLM DEF_dir_rawdata override path'
                          : '可选 CoLM DEF_dir_rawdata 目录路径'
                      }
                      value={config.rawdataPath ?? ''}
                      placeholder={
                        rawdataDir
                          ? `${en ? 'Detected' : '已检测到'}: ${rawdataDir}`
                          : en
                            ? 'Auto-detect COLM_RAWDATA_DIR / DEF_dir_rawdata (optional override)'
                            : '自动探测 COLM_RAWDATA_DIR / DEF_dir_rawdata（可选手动指定路径）'
                      }
                      onChange={(e) => onConfigChange({ rawdataPath: e.currentTarget.value })}
                    />
                    <div style={{ marginTop: 6 }}>
                      <Notice tone={rawdataAvailable ? 'success' : 'info'}>
                        {rawdataAvailable
                          ? en
                            ? `mksrfdata-rs ready · rawdata detected${rawdataDir ? `: ${rawdataDir}` : ''}`
                            : `mksrfdata-rs 就绪 · 已挂载 rawdata${rawdataDir ? `（${rawdataDir}）` : ''}`
                          : en
                            ? 'Auto-detecting CoLM rawdata at runtime; falls back to terrain-climate surface derivation when rawdata tiles are absent.'
                            : '运行时自动探测 CoLM rawdata；若当前环境未挂载 rawdata 瓦片，将自动回退到地形-水热推演。'}
                      </Notice>
                    </div>
                  </Field>
                  {docked && (
                    <Notice tone="info">
                      {config.spatialMode === 'point'
                        ? en
                          ? 'Click anywhere on the map or pick a preset station on the right to update coordinates.'
                          : '直接在右侧地图上点击任意经纬度或预设站点，即可实时同步坐标。'
                        : config.spatialMode === 'watershed'
                          ? watershedClickMode === 'append'
                            ? en
                              ? 'Append-vertex mode active: click the map to add catchment boundary corners, or click Undo to revert.'
                              : '已开启拐点绘制：点击右侧地图即可追加流域边界拐点，支持一键撤销。'
                            : en
                              ? 'Click the map to move the watershed boundary, or switch to Add Vertex to trace corners directly.'
                              : '点击右侧地图可整体平移流域边界中心，或切换为“追加多边形拐点”直接描边。'
                          : en
                            ? 'Click the map to recenter the 1°×1° regional box, or edit S/W/N/E bounds directly above.'
                            : '可在右侧地图点击以平移区域中心，或直接调整上方南/北/西/东经纬度范围。'}
                    </Notice>
                  )}
                  {!targetValidation.ok && <Notice tone="error">{targetValidation.error}</Notice>}
                </div>

                {!docked && (
                  <GeoPreviewMap
                    lat={
                      config.spatialMode === 'point'
                        ? Number(config.latitude)
                        : 0.5 * (Number(config.bboxSouth) + Number(config.bboxNorth))
                    }
                    lon={
                      config.spatialMode === 'point'
                        ? Number(config.longitude)
                        : 0.5 * (Number(config.bboxWest) + Number(config.bboxEast))
                    }
                    siteName={config.siteName}
                    en={en}
                    spatialMode={config.spatialMode}
                    bbox={[
                      Number(config.bboxSouth),
                      Number(config.bboxWest),
                      Number(config.bboxNorth),
                      Number(config.bboxEast),
                    ]}
                    polygon={config.watershedPolygon}
                    gridStepDeg={Number(config.gridStepDeg) || 0.25}
                    onPickCoords={(nextLat, nextLon) => {
                      if (config.spatialMode === 'watershed' && watershedClickMode === 'append') {
                        const patch = appendWatershedVertexPatch(
                          config.watershedPolygon,
                          nextLat,
                          nextLon,
                        );
                        if (patch) {
                          setPolyDraft(null);
                          onConfigChange(patch);
                        }
                        return;
                      }
                      setPolyDraft(null);
                      onConfigChange(recenterRegionalPatch(config, nextLat, nextLon));
                    }}
                  />
                )}
              </div>
            </Card>
          )}

          {step === 4 && (
            <Card
              title={
                en
                  ? 'Step 4 · Initialization & Launch Confirmation'
                  : '第 4 步 · 初始场衔接与起报确认'
              }
              description={
                en
                  ? 'Configure past transition bridge length up to T0, pick priority hazard indicators, verify paths, and execute live forecast & CoLM-rs simulation.'
                  : '确认 T₀ 起报前的历史强迫过渡窗口、关注灾种与输出目录，点击「开始起报」拉取气象预报并驱动纯 Rust CoLM 物理求解。'
              }
            >
              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))',
                  gap: 14,
                  marginBottom: 16,
                }}
              >
                <div
                  role="button"
                  tabIndex={0}
                  className={`forecast-option-card ${config.initMode === 'warm_spinup' ? 'is-selected' : ''}`}
                  onClick={() => onConfigChange({ initMode: 'warm_spinup', pastDays: 5 })}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      onConfigChange({ initMode: 'warm_spinup', pastDays: 5 });
                    }
                  }}
                >
                  <div className="forecast-card-head">
                    <strong style={{ fontSize: '0.94rem' }}>
                      {en
                        ? '5-Day Transition Spinup (Recommended)'
                        : '5日实况过渡衔接 Spinup（推荐）'}
                    </strong>
                    <span className="forecast-badge tone-ok">{en ? 'Warm T0' : '连续衔接'}</span>
                  </div>
                  <p className="muted" style={{ margin: 0, fontSize: '0.82rem' }}>
                    {en
                      ? 'Bridges the past 5 days of IFS analysis prior to T0 so antecedent soil wetness (API) enters the forecast smoothly.'
                      : '在起报时刻 T0 前自动回溯拉取 5 天实况强迫作为热身衔接，保障前期雨量指数与土壤湿润度连续演变。'}
                  </p>
                </div>

                <div
                  role="button"
                  tabIndex={0}
                  className={`forecast-option-card ${config.initMode === 'warm_restart' ? 'is-selected' : ''}`}
                  onClick={() => onConfigChange({ initMode: 'warm_restart' })}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      onConfigChange({ initMode: 'warm_restart' });
                    }
                  }}
                >
                  <div className="forecast-card-head">
                    <strong style={{ fontSize: '0.94rem' }}>
                      {en ? 'Mount Restart Dir + Transition' : '挂载已有 Restart 初值 + 过渡强迫'}
                    </strong>
                    <span className="forecast-badge tone-ok">{en ? 'Coupled' : '已支持'}</span>
                  </div>
                  <p className="muted" style={{ margin: 0, fontSize: '0.82rem' }}>
                    {en
                      ? 'Hydrates CoLM-rs 10-layer soil moisture, ice, and temperature directly from a prior hindcast/forecast restart directory or .nc snapshot.'
                      : '直接读取历史回报或前期预报生成的 CoLM Restart 10 层土壤温湿度状态启动求解器（留空则自动回退同化 ECMWF 初始土壤分析场）。'}
                  </p>
                </div>

                <div
                  role="button"
                  tabIndex={0}
                  className={`forecast-option-card ${config.initMode === 'cold_demo' ? 'is-selected' : ''}`}
                  onClick={() => onConfigChange({ initMode: 'cold_demo', pastDays: 1 })}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      onConfigChange({ initMode: 'cold_demo', pastDays: 1 });
                    }
                  }}
                >
                  <div className="forecast-card-head">
                    <strong style={{ fontSize: '0.94rem' }}>
                      {en ? 'Fast Cold Demo (1-Day Bridge)' : '快速验证演示（1日最短过渡）'}
                    </strong>
                    <span className="forecast-badge tone-muted">{en ? 'Fast' : '极速演示'}</span>
                  </div>
                  <p className="muted" style={{ margin: 0, fontSize: '0.82rem' }}>
                    {en
                      ? 'Minimizes past window to 24h for rapid pipeline verification when antecedent wetness inertia is not needed.'
                      : '仅回溯 24h 过渡数据以缩短载荷，适合快速检验站点气象预报响应与管线连通性。'}
                  </p>
                </div>
              </div>

              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))',
                  gap: 14,
                  marginBottom: 16,
                }}
              >
                <Field
                  label={en ? 'Past Transition Window' : 'T0 前过渡回溯天数'}
                  hint={en ? 'Feeds API & spinup continuity' : '用于平滑衔接起报时刻前期含水背景'}
                >
                  <div className="forecast-seg-row">
                    {PAST_OPTIONS.map((pDays) => (
                      <button
                        key={pDays}
                        type="button"
                        className={`forecast-seg-btn ${config.pastDays === pDays ? 'is-active' : ''}`}
                        onClick={() => onConfigChange({ pastDays: pDays })}
                      >
                        {en ? `${pDays}d (${pDays * 24}h)` : `前 ${pDays} 天 (${pDays * 24}h)`}
                      </button>
                    ))}
                  </div>
                </Field>

                <Field
                  label={en ? 'NetCDF Forcing Subdirectory' : 'NetCDF 气象强迫输出子目录'}
                  hint={
                    <span style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                      <span>
                        {en ? 'Forcing filename: ' : '输入强迫文件名：'}
                        <span className="forecast-mono" style={{ wordBreak: 'break-all' }}>
                          {expectedForcingFilename(config)}
                        </span>
                      </span>
                      <span
                        className="muted"
                        style={{ fontSize: '0.78rem', wordBreak: 'break-all' }}
                      >
                        {en ? 'Save directory: ' : '本机保存目录：'}
                        <span className="forecast-mono">{resolvedForcingHostDir(config)}</span>
                      </span>
                      <span className="muted" style={{ fontSize: '0.72rem' }}>
                        {en
                          ? '0.25deg = grid · 1h = step · init = UTC run hour · p = past days · f = forecast days'
                          : '字段说明：空间分辨率 · 时间步长 · init = UTC 起报时次 · p = 回溯天数 · f = 预报天数'}
                      </span>
                    </span>
                  }
                >
                  <Input
                    value={config.outputDir}
                    onChange={(e) => onConfigChange({ outputDir: e.currentTarget.value })}
                    placeholder="forcing"
                  />
                </Field>
              </div>

              {config.initMode === 'warm_restart' && (
                <div style={{ marginBottom: 16 }}>
                  <Field
                    label={
                      en
                        ? 'Restart Snapshot Path (Optional)'
                        : '已有 Restart 目录 / 文件路径（可选）'
                    }
                    hint={
                      en
                        ? 'Accepts a CoLM restart directory or .nc file; leaves IFS soil analysis active when empty.'
                        : '填入历史回报或前序算例的 Restart 目录或 .nc 文件路径（留空将自动使用 ECMWF 初始土壤分析场）。'
                    }
                  >
                    <Input
                      value={config.restartPath}
                      onChange={(e) => onConfigChange({ restartPath: e.currentTarget.value })}
                      placeholder="cases/CN-Cng/restart"
                    />
                  </Field>
                </div>
              )}

              <div style={{ marginBottom: 16 }}>
                <span className="field-label" style={{ display: 'block', marginBottom: 8 }}>
                  {en
                    ? 'Secondary Hazard Watch Priorities'
                    : '重点关注灾种指标（决定总览看板预警排序）'}
                </span>
                <div className="forecast-seg-row">
                  {HAZARD_IDS.map((hid) => {
                    const active = config.hazardsFocus.includes(hid);
                    return (
                      <button
                        key={hid}
                        type="button"
                        className={`forecast-seg-btn ${active ? 'is-active' : ''}`}
                        onClick={() => toggleHazard(hid)}
                      >
                        {active ? '✓ ' : ''}
                        {hazardTitle(hid, en)}
                      </button>
                    );
                  })}
                </div>
              </div>

              <div
                style={{
                  padding: 14,
                  borderRadius: 8,
                  border: '1px solid var(--border)',
                  background: 'var(--elevated)',
                  marginBottom: 14,
                }}
              >
                <strong style={{ display: 'block', marginBottom: 8, fontSize: '0.92rem' }}>
                  {en ? 'Pre-Launch Manifest Summary' : '起报配置清单确认'}
                </strong>
                <div
                  style={{
                    display: 'grid',
                    gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
                    gap: 8,
                    fontSize: '0.84rem',
                  }}
                >
                  <div>
                    <span className="muted">{en ? 'Model: ' : '模型版本：'}</span>
                    <strong>{selectedModel.name}</strong>
                  </div>
                  <div>
                    <span className="muted">{en ? 'Hydro Coupling: ' : '水文-滑坡耦合：'}</span>
                    <strong>
                      {isHydro
                        ? en
                          ? 'CoLM GridRiverLakeFlow + Slope FoS (--hydro-coupled 1)'
                          : 'CoLM 原生网格河湖流 + 边坡 FoS (--hydro-coupled 1)'
                        : en
                          ? 'Standard CoLM-rs Offline Physics'
                          : '标准 CoLM-rs 陆面离线求解'}
                    </strong>
                  </div>
                  <div>
                    <span className="muted">{en ? 'Forcing: ' : '驱动场：'}</span>
                    <strong>{en ? selectedSource.nameEn : selectedSource.nameZh}</strong>
                  </div>
                  <div>
                    <span className="muted">
                      {isRegional
                        ? en
                          ? 'Target Domain: '
                          : '目标区域：'
                        : en
                          ? 'Target: '
                          : '目标站点：'}
                    </span>
                    <strong>
                      {isRegional && meshEst
                        ? `${config.siteName} · ${
                            config.spatialMode === 'watershed'
                              ? en
                                ? `Watershed (${config.watershedPolygon.length} pts)`
                                : `流域 (${config.watershedPolygon.length} 拐点)`
                              : en
                                ? 'BBox'
                                : '区域框'
                          } ${meshEst.ny}×${meshEst.nx} (${config.bboxSouth}..${config.bboxNorth}°N, ${config.bboxWest}..${config.bboxEast}°E)`
                        : `${config.siteName} (${config.latitude}°, ${config.longitude}°)`}
                    </strong>
                  </div>
                  <div>
                    <span className="muted">{en ? 'Surface Source: ' : '下垫面制备：'}</span>
                    <strong
                      className={
                        config.rawdataPath?.trim() || rawdataDir ? 'forecast-mono' : undefined
                      }
                    >
                      {config.rawdataPath?.trim() ||
                        rawdataDir ||
                        (en
                          ? 'Auto (CoLM rawdata → mksrfdata-rs)'
                          : '自动（CoLM rawdata → mksrfdata-rs）')}
                    </strong>
                  </div>
                  <div>
                    <span className="muted">{en ? 'Window: ' : '时间跨度：'}</span>
                    <strong>
                      -{config.pastDays}d → T₀ → +{config.forecastDays}d
                    </strong>
                  </div>
                  <div style={{ gridColumn: '1 / -1' }}>
                    <span className="muted">
                      {en ? 'Forcing File Path: ' : '气象强迫保存路径：'}
                    </span>
                    <span className="forecast-mono" style={{ wordBreak: 'break-all' }}>
                      {resolvedForcingHostPath(config)}
                    </span>
                  </div>
                </div>
              </div>

              {errorMsg && (
                <div style={{ marginBottom: 12 }}>
                  <Notice tone="error">{errorMsg}</Notice>
                </div>
              )}

              {running && (
                <Notice tone="info">
                  <strong>
                    {en ? 'Executing live forecast pipeline…' : '正在执行实时起报流程…'}
                  </strong>
                  <div className="forecast-progress-list">
                    {progressLabels.map((label, idx) => {
                      const done = idx < progressStage;
                      const active = idx === progressStage;
                      return (
                        <div key={label} className="forecast-progress-row">
                          <span>{done ? '✅' : active ? '⏳' : '○'}</span>
                          <span style={{ fontWeight: active ? 600 : 400 }}>{label}</span>
                        </div>
                      );
                    })}
                  </div>
                </Notice>
              )}
            </Card>
          )}
        </main>
      </div>

      <div className="forecast-bottombar">
        <div className="forecast-bottombar-inner">
          <div className="button-row">
            <Button variant="ghost" onClick={onSwitchMode} disabled={running}>
              {en ? 'Switch Mode' : '返回模式选择'}
            </Button>
            {step > 1 && (
              <Button
                variant="secondary"
                disabled={running}
                onClick={() => onStepChange((step - 1) as WizardStep)}
              >
                {en ? 'Previous Step' : '上一步'}
              </Button>
            )}
          </div>
          <div className="button-row">
            {step < 4 ? (
              <Button
                variant="primary"
                disabled={running || (step === 3 && !targetValidation.ok)}
                onClick={() => onStepChange((step + 1) as WizardStep)}
              >
                {en ? 'Next Step' : '下一步'}
              </Button>
            ) : (
              <Button
                variant="primary"
                disabled={running || !targetValidation.ok}
                onClick={onLaunch}
              >
                {running
                  ? en
                    ? 'Fetching & Analyzing…'
                    : '正在拉取强迫并分析…'
                  : en
                    ? 'Launch Real-Time Forecast'
                    : '开始起报并生成预报看板'}
              </Button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
