import { useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react';
import { Button, Card, Notice } from '../../components/ui';
import { useApp } from '../../lib/app-state';
import type { FrozenRevision } from '../../lib/types';
import { errorText } from '../../lib/utils';
import ForecastDashboard from './ForecastDashboard';
import ForecastMapCanvas, { type BasemapKind } from './ForecastMapCanvas';
import ForecastSpotDrawer from './ForecastSpotDrawer';
import ForecastWizard, { type WizardStep } from './ForecastWizard';
import {
  cancelActiveForecastSimulation,
  deletePersistedForecastRun,
  detectForecastRuntime,
  executeForecastSimulation,
  exportForecastText,
  fetchForecastModels,
  getForecastAuthToken,
  listPersistedForecastRuns,
  probeForecastWebBackend,
  setForecastAuthToken,
  triggerWebRunDownload,
  type ForecastBackendStatus,
  type ForecastProgressEvent,
} from './forecast-api';
import {
  appendWatershedVertexPatch,
  buildForecastModelCatalog,
  compareRegionalCells,
  DEFAULT_FORECAST_CONFIG,
  estimateRegionalMesh,
  expectedForcingPath,
  FORECAST_SOURCES,
  formatBriefingMarkdown,
  formatHourlyCsv,
  formatRegionalCellsCsv,
  formatRegionalGeoJson,
  hazardTitle,
  loadSavedForecastRuns,
  overallRiskLevel,
  parseImportedForecastReport,
  recenterRegionalPatch,
  removeSavedForecastRun,
  restoreConfigFromSavedRun,
  saveForecastRun,
  severityLabel,
  SITE_PRESETS,
  validateForecastTarget,
  validateRegionalBounds,
  type ComparisonAlignMode,
  type ForecastConfigState,
  type ForecastReport,
  type HazardId,
  type RegionalCellSummary,
  type RiskLevel,
  type SavedForecastRun,
  type SpatialLayerId,
  type SpatialValueMode,
} from './forecast-model';

const STAGE_LABELS_ZH = ['拉取气象强迫', '写强迫 NetCDF', 'CoLM-rs / 水文演进', '风险评估与汇流'];
const STAGE_LABELS_EN = ['Fetch Meteo', 'Build Forcing NC', 'CoLM-rs / Hydro', 'Hazard Synthesis'];

function riskToneClass(level: RiskLevel): string {
  switch (level) {
    case 'danger':
      return 'tone-danger';
    case 'warning':
      return 'tone-warning';
    case 'watch':
      return 'tone-accent';
    default:
      return 'tone-ok';
  }
}

function defaultLayerForHazard(id: HazardId, hydroCoupled: boolean): SpatialLayerId {
  switch (id) {
    case 'flood':
      return hydroCoupled ? 'discharge' : 'runoff';
    case 'landslide':
      return hydroCoupled ? 'fos' : 'soil_sat';
    case 'snowmelt':
      return 'snow';
    case 'drought':
    default:
      return 'soil_sat';
  }
}

export default function ForecastFlow({ onBackToSelect }: { onBackToSelect: () => void }) {
  const { state, update } = useApp();
  const en = state.language === 'en';
  const runtime = detectForecastRuntime();

  const [forecastTheme, setForecastTheme] = useState<'dark' | 'light'>('dark');
  const [leftDrawerOpen, setLeftDrawerOpen] = useState(true);
  const [leftTab, setLeftTab] = useState<'setup' | 'risk'>('setup');
  const [step, setStep] = useState<WizardStep>(1);
  const [watershedClickMode, setWatershedClickMode] = useState<'recenter' | 'append'>('recenter');

  const [remoteVersions, setRemoteVersions] = useState<FrozenRevision[]>([]);
  const effectiveVersions = useMemo(
    () => (state.versions.length > 0 ? state.versions : remoteVersions),
    [state.versions, remoteVersions],
  );

  const [config, setConfig] = useState<ForecastConfigState>(() => {
    const catalog = buildForecastModelCatalog(state.versions, state.version);
    const active = catalog.find((item) => item.enabled) ?? catalog[0];
    return {
      ...DEFAULT_FORECAST_CONFIG,
      modelKey: active.key,
    };
  });

  const [webBackend, setWebBackend] = useState<ForecastBackendStatus | null>(null);
  const [savedRuns, setSavedRuns] = useState<SavedForecastRun[]>(() =>
    typeof window !== 'undefined' ? loadSavedForecastRuns() : [],
  );
  const [report, setReport] = useState<ForecastReport | null>(null);
  const [activeRunId, setActiveRunId] = useState<string | null>(null);

  const [activeLayer, setActiveLayer] = useState<SpatialLayerId>('precip');
  const [valueMode, setValueMode] = useState<SpatialValueMode>('instant');
  const [basemap, setBasemap] = useState<BasemapKind>('vector');
  const [activeHourIdx, setActiveHourIdx] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [selectedCell, setSelectedCell] = useState<RegionalCellSummary | null>(null);
  const [adhocPoint, setAdhocPoint] = useState<{ lat: number; lon: number } | null>(null);
  const [spotExpanded, setSpotExpanded] = useState(false);

  const [running, setRunning] = useState(false);
  const [progressStage, setProgressStage] = useState(0);
  const [progressPct, setProgressPct] = useState(0);
  const [progressMsg, setProgressMsg] = useState('');
  const [progressLogs, setProgressLogs] = useState<string[]>([]);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [historyOpen, setHistoryOpen] = useState(false);
  const [compareOpen, setCompareOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [compareRunId, setCompareRunId] = useState<string | null>(null);
  const [compareAlignMode, setCompareAlignMode] = useState<ComparisonAlignMode>('epoch');
  const [tokenModalOpen, setTokenModalOpen] = useState(false);
  const [tokenInput, setTokenInput] = useState(() => getForecastAuthToken());
  const [fullReportOpen, setFullReportOpen] = useState(false);
  const importInputRef = useRef<HTMLInputElement | null>(null);

  const compareRun = useMemo(
    () => savedRuns.find((r) => r.runId === compareRunId && r.runId !== activeRunId) ?? null,
    [savedRuns, compareRunId, activeRunId],
  );
  const compareLabel = compareRun
    ? `${compareRun.modelName} (${compareRun.createdAtIso.slice(5, 16).replace('T', ' ')})`
    : null;

  // Hydrate server/desktop status, model revisions, and persisted run history
  useEffect(() => {
    if (typeof window === 'undefined') return;
    let cancelled = false;
    void (async () => {
      const [status, models, runs] = await Promise.all([
        probeForecastWebBackend(),
        state.versions.length === 0 ? fetchForecastModels() : Promise.resolve([]),
        listPersistedForecastRuns(),
      ]);
      if (cancelled) return;
      if (status) setWebBackend(status);
      if (models.length > 0) setRemoteVersions(models);
      if (runs.length > 0) setSavedRuns(runs);
    })();
    return () => {
      cancelled = true;
    };
  }, [state.versions.length]);

  // Animated hourly playback across forcing + simulation window
  useEffect(() => {
    if (typeof window === 'undefined' || !playing || !report) return;
    const total = report.series.time_iso.length;
    if (total <= 1) {
      setPlaying(false);
      return;
    }
    const timer = window.setInterval(() => {
      setActiveHourIdx((prev) => (prev + 1) % total);
    }, 380);
    return () => window.clearInterval(timer);
  }, [playing, report]);

  const catalog = useMemo(
    () => buildForecastModelCatalog(effectiveVersions, state.version),
    [effectiveVersions, state.version],
  );
  const selectedModel = catalog.find((m) => m.key === config.modelKey) ?? catalog[0];

  const handlePatchConfig = (patch: Partial<ForecastConfigState>) => {
    setConfig((prev) => ({ ...prev, ...patch }));
  };

  const applyReportToWorkbench = (
    nextReport: ForecastReport,
    opts?: { runId?: string | null; switchTab?: boolean },
  ) => {
    setReport(nextReport);
    setActiveRunId(opts?.runId ?? null);
    setPlaying(false);
    setAdhocPoint(null);
    const t0 = Math.max(
      0,
      Math.min(
        nextReport.summary.t0_index ?? 0,
        Math.max(0, nextReport.series.time_iso.length - 1),
      ),
    );
    setActiveHourIdx(t0);

    const reg = nextReport.regional;
    if (reg && reg.cells.length > 0) {
      const sorted = [...reg.cells].sort((a, b) => compareRegionalCells(a, b, 'overall_score'));
      setSelectedCell(sorted[0] ?? null);
      if (reg.hydro_coupled && activeLayer === 'precip') {
        setActiveLayer('discharge');
      }
    } else {
      setSelectedCell(null);
    }
    setSpotExpanded(true);
    if (opts?.switchTab !== false) {
      setLeftTab('risk');
    }
  };

  const executeWithConfig = async (runCfg: ForecastConfigState) => {
    setErrorMsg(null);
    const isRegional = runCfg.spatialMode === 'bbox' || runCfg.spatialMode === 'watershed';
    const regCheck = validateRegionalBounds(runCfg, en);
    if (!regCheck.ok) {
      setErrorMsg(regCheck.error);
      setLeftDrawerOpen(true);
      setLeftTab('setup');
      return;
    }

    const s = Number.parseFloat(runCfg.bboxSouth);
    const w = Number.parseFloat(runCfg.bboxWest);
    const n = Number.parseFloat(runCfg.bboxNorth);
    const e = Number.parseFloat(runCfg.bboxEast);

    const targetLat = isRegional ? (0.5 * (s + n)).toFixed(3) : runCfg.latitude;
    const targetLon = isRegional ? (0.5 * (w + e)).toFixed(3) : runCfg.longitude;

    const validation = validateForecastTarget(runCfg.siteName, targetLat, targetLon, en);
    if (!validation.ok) {
      setErrorMsg(validation.error);
      setLeftDrawerOpen(true);
      setLeftTab('setup');
      return;
    }

    const model = catalog.find((m) => m.key === runCfg.modelKey) ?? catalog[0];
    const source =
      FORECAST_SOURCES.find((src) => src.id === runCfg.sourceId) ?? FORECAST_SOURCES[0];
    const meshEst = estimateRegionalMesh(runCfg);
    const dst = expectedForcingPath({
      ...runCfg,
      siteName: validation.siteName,
    });

    setRunning(true);
    setProgressStage(0);
    setProgressPct(5);
    setProgressMsg(en ? 'Submitting forecast job…' : '正在提交实时起报作业…');
    setProgressLogs([]);

    const onProgress = (ev: ForecastProgressEvent) => {
      if (ev.kind === 'stage') {
        if (typeof ev.stage === 'number') setProgressStage(ev.stage);
        if (typeof ev.progress === 'number') setProgressPct(ev.progress);
        if (ev.message) setProgressMsg(ev.message);
      } else if (ev.kind === 'log' && ev.line) {
        setProgressLogs((prev) => [...prev.slice(-7), ev.line as string]);
      }
    };

    try {
      const result = await executeForecastSimulation(
        {
          config: runCfg,
          model,
          sourceLabel: en ? source.nameEn : source.nameZh,
          dstPath: dst,
          lat: validation.lat,
          lon: validation.lon,
          bbox: isRegional ? [s, w, n, e] : undefined,
          gridStepDeg: isRegional ? (meshEst?.stepDeg ?? 0.25) : undefined,
          polygon: runCfg.spatialMode === 'watershed' ? runCfg.watershedPolygon : undefined,
        },
        onProgress,
      );

      setSavedRuns(loadSavedForecastRuns());
      void listPersistedForecastRuns().then((merged) => {
        if (merged.length > 0) setSavedRuns(merged);
      });
      applyReportToWorkbench(result.report, { runId: result.persistedId ?? null });
    } catch (err) {
      const msg = errorText(err);
      setErrorMsg(en ? `Forecast pipeline failed: ${msg}` : `起报执行失败：${msg}`);
      if (msg.includes('401') || msg.toLowerCase().includes('unauthorized')) {
        setTokenModalOpen(true);
      }
    } finally {
      setRunning(false);
    }
  };

  const handleLaunchForecast = () => executeWithConfig(config);

  const handleLaunchAtPoint = (lat: number, lon: number) => {
    const nextCfg: ForecastConfigState = {
      ...config,
      spatialMode: 'point',
      latitude: lat.toFixed(4),
      longitude: lon.toFixed(4),
      siteName: `Spot_${lat.toFixed(2)}N_${lon.toFixed(2)}E`,
    };
    setConfig(nextCfg);
    setAdhocPoint(null);
    return executeWithConfig(nextCfg);
  };

  const handleCancelForecast = async () => {
    try {
      await cancelActiveForecastSimulation();
      setProgressMsg(en ? 'Cancelling forecast job…' : '正在终止当前起报作业…');
    } catch (err) {
      setErrorMsg(errorText(err));
    }
  };

  const handleOpenSavedRun = (run: SavedForecastRun) => {
    setHistoryOpen(false);
    setConfig((prev) => restoreConfigFromSavedRun(prev, run));
    applyReportToWorkbench(run.report, { runId: run.runId });
  };

  const handleDeleteRun = async (runId: string) => {
    if (runId === compareRunId) setCompareRunId(null);
    const nextLocal = removeSavedForecastRun(runId);
    setSavedRuns(nextLocal);
    await deletePersistedForecastRun(runId);
    const refreshed = await listPersistedForecastRuns();
    setSavedRuns(refreshed);
  };

  const handleImportJsonFile = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    try {
      const rawText = await file.text();
      const parsed = parseImportedForecastReport(rawText, en);
      const updated = saveForecastRun(parsed);
      setSavedRuns(updated);
      applyReportToWorkbench(parsed.report, { runId: parsed.runId });
      setHistoryOpen(false);
    } catch (err) {
      setErrorMsg(errorText(err));
    }
  };

  const handleApplyPreset = (presetId: string) => {
    const preset = SITE_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    const [s, w, n, e] = preset.defaultBbox;
    setAdhocPoint(null);
    handlePatchConfig({
      siteName: preset.name,
      latitude: preset.latitude.toFixed(2),
      longitude: preset.longitude.toFixed(2),
      bboxSouth: s.toFixed(2),
      bboxWest: w.toFixed(2),
      bboxNorth: n.toFixed(2),
      bboxEast: e.toFixed(2),
      watershedPolygon: preset.defaultPolygon.map(([la, lo]) => [la, lo]),
      landtype: preset.defaultLandtype,
    });
  };

  const handleExport = async (
    kind: 'md' | 'csv' | 'cells_csv' | 'geojson' | 'json' | 'forcing',
  ) => {
    if (!report) return;
    setExportOpen(false);
    const slug = report.site_name.replace(/[^a-zA-Z0-9._-]+/g, '_');
    if (kind === 'forcing') {
      if (activeRunId && runtime === 'web') {
        triggerWebRunDownload(activeRunId, 'forcing');
      } else {
        setErrorMsg(
          en
            ? `Forcing NetCDF path: ${report.forcing_nc_path}`
            : `强迫 NetCDF 已写入本地路径：${report.forcing_nc_path}`,
        );
      }
      return;
    }
    if (kind === 'md') {
      await exportForecastText({
        suggestedName: `${slug}_briefing.md`,
        content: formatBriefingMarkdown(report, selectedModel.name, en),
        mimeType: 'text/markdown;charset=utf-8',
        title: en ? 'Export Forecast Briefing Markdown' : '导出实时预报会商简报 Markdown',
      });
    } else if (kind === 'csv') {
      await exportForecastText({
        suggestedName: `${slug}_hourly.csv`,
        content: formatHourlyCsv(report),
        mimeType: 'text/csv;charset=utf-8',
        title: en ? 'Export Hourly CSV' : '导出逐小时预报物理过程 CSV',
      });
    } else if (kind === 'cells_csv') {
      const body = formatRegionalCellsCsv(report);
      if (body) {
        await exportForecastText({
          suggestedName: `${slug}_regional_cells.csv`,
          content: body,
          mimeType: 'text/csv;charset=utf-8',
          title: en ? 'Export Regional Cells CSV' : '导出区域网格风险表 CSV',
        });
      }
    } else if (kind === 'geojson') {
      const body = formatRegionalGeoJson(report);
      if (body) {
        await exportForecastText({
          suggestedName: `${slug}_regional.geojson`,
          content: body,
          mimeType: 'application/geo+json;charset=utf-8',
          title: en ? 'Export Regional GeoJSON' : '导出区域格点矢量 GeoJSON',
        });
      }
    } else if (kind === 'json') {
      await exportForecastText({
        suggestedName: `${slug}_report.json`,
        content: JSON.stringify(report, null, 2),
        mimeType: 'application/json;charset=utf-8',
        title: en ? 'Export Forecast Report JSON' : '导出完整预报报告 JSON',
      });
    }
  };

  const overallRisk = useMemo(
    () => (report ? overallRiskLevel(report.hazards, config.hazardsFocus) : 'normal'),
    [report, config.hazardsFocus],
  );

  const sortedHotspots = useMemo(() => {
    const cells = report?.regional?.cells ?? [];
    if (!cells.length) return [];
    return [...cells].sort((a, b) => compareRegionalCells(a, b, 'overall_score')).slice(0, 12);
  }, [report]);

  const jumpToIso = (iso: string) => {
    if (!report) return;
    const idx = report.series.time_iso.indexOf(iso);
    if (idx >= 0) {
      setPlaying(false);
      setActiveHourIdx(idx);
      setSpotExpanded(true);
    }
  };

  const activePresetId =
    SITE_PRESETS.find((p) => p.name.toLowerCase() === config.siteName.trim().toLowerCase())?.id ??
    '';

  const stageLabels = en ? STAGE_LABELS_EN : STAGE_LABELS_ZH;
  const runColmEnabled = config.runColm !== false;
  const showTokenBtn =
    runtime === 'web' && (Boolean(webBackend?.authRequired) || Boolean(getForecastAuthToken()));

  return (
    <div
      className="forecast-shell wf-shell"
      data-forecast-theme={forecastTheme}
      data-testid="forecast-workbench"
    >
      {/* Top Windy-Style Operational Command Bar */}
      <header className="wf-topbar">
        <div className="wf-topbar-left">
          <Button variant="ghost" onClick={onBackToSelect}>
            {en ? '← Modes' : '← 模式选择'}
          </Button>
          <div className="forecast-brand-badge">
            <img src="assets/colm-icon.png" alt="" />
            <span>{en ? 'CoLM-Hydro Forecast' : 'CoLM 实时灾变工作台'}</span>
          </div>
          <span
            className={`forecast-mode-pill wf-runtime-pill ${running ? 'is-running' : ''}`}
            data-testid="forecast-runtime-pill"
          >
            <span className={`forecast-pulse-dot ${running ? 'is-running' : ''}`} />
            {runtime === 'desktop'
              ? en
                ? '🖥 Desktop'
                : '🖥 Desktop 桌面端'
              : en
                ? '🌐 Server Web'
                : '🌐 Server Web 网页端'}
          </span>

          <select
            aria-label={en ? 'Site Preset' : '快速定位站点'}
            className="wf-preset-select"
            value={activePresetId}
            onChange={(ev) => {
              if (ev.target.value) handleApplyPreset(ev.target.value);
            }}
          >
            <option value="">{en ? 'Preset Stations…' : '📍 快捷示例站点…'}</option>
            {SITE_PRESETS.map((p) => (
              <option key={p.id} value={p.id}>
                {en ? p.labelEn : p.labelZh}
              </option>
            ))}
          </select>

          {report && (
            <span className={`badge ${riskToneClass(overallRisk)}`}>
              {report.site_name} · {severityLabel(overallRisk, en)}
            </span>
          )}
        </div>

        <div className="wf-topbar-right">
          <button
            type="button"
            className={`wf-pill-btn ${leftDrawerOpen ? 'is-active' : ''}`}
            onClick={() => setLeftDrawerOpen((v) => !v)}
          >
            {leftDrawerOpen
              ? en
                ? '◀ Hide Panel'
                : '◀ 收起配置栏'
              : en
                ? '▶ Setup / Risk'
                : '▶ 展开配置与研判'}
          </button>

          <button
            type="button"
            className={`wf-pill-btn ${runColmEnabled ? 'is-active' : ''}`}
            title={
              en
                ? 'Toggle full CoLM-rs physics execution vs fast hydro proxy diagnostic'
                : '切换是否执行完整纯 Rust CoLM-rs 陆面物理求解，还是只运行快速气象水文诊断'
            }
            onClick={() => handlePatchConfig({ runColm: !runColmEnabled })}
          >
            {runColmEnabled
              ? en
                ? '⚡ CoLM-rs Physics'
                : '⚡ 完整 CoLM-rs 求解'
              : en
                ? '🚀 Fast Hydro Proxy'
                : '🚀 快速水文代理'}
          </button>

          {running ? (
            <Button
              variant="danger"
              onClick={() => void handleCancelForecast()}
              data-testid="forecast-cancel-btn"
            >
              {en ? '⏹ Cancel' : '⏹ 停止起报'}
            </Button>
          ) : (
            <Button
              variant="primary"
              onClick={() => void handleLaunchForecast()}
              data-testid="forecast-launch-btn"
            >
              {en ? '🚀 Run Forecast' : '🚀 立即起报'}
            </Button>
          )}

          {/* Persisted Run History Dropdown */}
          <div className="wf-dropdown">
            <button
              type="button"
              className={`wf-pill-btn ${historyOpen ? 'is-active' : ''}`}
              data-testid="forecast-history-btn"
              onClick={() => {
                setHistoryOpen((v) => !v);
                setCompareOpen(false);
                setExportOpen(false);
              }}
            >
              {en ? `📜 History (${savedRuns.length})` : `📜 历史记录 (${savedRuns.length})`}
            </button>
            {historyOpen && (
              <div className="wf-dropdown-menu" data-testid="forecast-history-menu">
                <div className="wf-dropdown-head">
                  <strong>{en ? 'Saved Forecast Runs' : '历史起报快照（服务端 / 本地）'}</strong>
                  <button
                    type="button"
                    className="wf-btn-ghost"
                    onClick={() => importInputRef.current?.click()}
                  >
                    {en ? 'Import JSON…' : '导入 JSON…'}
                  </button>
                </div>
                {savedRuns.length === 0 ? (
                  <p className="muted" style={{ padding: '10px 8px', fontSize: '0.8rem' }}>
                    {en ? 'No saved runs yet.' : '暂无历史起报记录。'}
                  </p>
                ) : (
                  <div className="wf-dropdown-list">
                    {savedRuns.map((run) => {
                      const lvl = overallRiskLevel(run.report.hazards, run.hazardsFocus);
                      return (
                        <div key={run.runId} className="wf-history-item">
                          <button
                            type="button"
                            className="wf-history-load"
                            onClick={() => handleOpenSavedRun(run)}
                          >
                            <div className="wf-history-title">
                              <strong>{run.report.site_name}</strong>
                              <span className={`badge ${riskToneClass(lvl)}`}>
                                {severityLabel(lvl, en)}
                              </span>
                            </div>
                            <div className="wf-history-sub">
                              <span>{run.modelName}</span>
                              <span>
                                {run.report.regional
                                  ? `${run.report.regional.active_cells} cells`
                                  : 'Point'}
                              </span>
                              <span>{run.createdAtIso.slice(0, 16).replace('T', ' ')}</span>
                            </div>
                          </button>
                          <button
                            type="button"
                            className="wf-history-del"
                            title={en ? 'Delete run' : '删除记录'}
                            onClick={() => void handleDeleteRun(run.runId)}
                          >
                            ✕
                          </button>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            )}
            <input
              ref={importInputRef}
              type="file"
              accept=".json,application/json"
              style={{ display: 'none' }}
              onChange={(ev) => void handleImportJsonFile(ev)}
            />
          </div>

          {/* Batch / Run Comparison Dropdown */}
          <div className="wf-dropdown">
            <button
              type="button"
              className={`wf-pill-btn ${compareOpen || compareRun ? 'is-active' : ''}`}
              disabled={!report}
              data-testid="forecast-compare-btn"
              onClick={() => {
                setCompareOpen((v) => !v);
                setHistoryOpen(false);
                setExportOpen(false);
              }}
            >
              {compareRun
                ? en
                  ? `⚖ vs ${compareRun.modelName}`
                  : `⚖ 对比 ${compareRun.modelName}`
                : en
                  ? '⚖ Compare'
                  : '⚖ 批次对比'}
            </button>
            {compareOpen && report && (
              <div className="wf-dropdown-menu" data-testid="forecast-compare-menu">
                <div className="wf-dropdown-head">
                  <strong>{en ? 'Compare Against Baseline' : '选择对比基准批次'}</strong>
                  {compareRun && (
                    <button
                      type="button"
                      className="wf-btn-ghost"
                      data-testid="compare-clear-btn"
                      onClick={() => {
                        setCompareRunId(null);
                        setCompareOpen(false);
                      }}
                    >
                      {en ? 'Clear' : '清除对比'}
                    </button>
                  )}
                </div>
                <div className="wf-compare-align-bar">
                  <span>{en ? 'Align:' : '时间对齐:'}</span>
                  <button
                    type="button"
                    className={`wf-pill-btn ${compareAlignMode === 'epoch' ? 'is-active' : ''}`}
                    onClick={() => setCompareAlignMode('epoch')}
                  >
                    {en ? 'UTC Epoch' : 'UTC 同刻对齐'}
                  </button>
                  <button
                    type="button"
                    className={`wf-pill-btn ${compareAlignMode === 'lead_hour' ? 'is-active' : ''}`}
                    onClick={() => setCompareAlignMode('lead_hour')}
                  >
                    {en ? 'Lead T+h' : 'T+h 预报时效对齐'}
                  </button>
                </div>
                <div className="wf-dropdown-list">
                  {savedRuns.filter((r) => r.runId !== activeRunId).length === 0 ? (
                    <p className="muted" style={{ padding: '10px 8px', fontSize: '0.8rem' }}>
                      {en
                        ? 'Need another saved run to compare.'
                        : '需至少两条已保存的预报记录才可进行批次对比。'}
                    </p>
                  ) : (
                    savedRuns
                      .filter((r) => r.runId !== activeRunId)
                      .map((run) => {
                        const isSel = run.runId === compareRunId;
                        return (
                          <button
                            key={run.runId}
                            type="button"
                            className={`wf-history-load ${isSel ? 'is-selected' : ''}`}
                            data-testid={`compare-select-${run.runId}`}
                            onClick={() => {
                              setCompareRunId(run.runId);
                              setCompareOpen(false);
                            }}
                          >
                            <div className="wf-history-title">
                              <strong>{run.report.site_name}</strong>
                              <span className="badge tone-accent">{run.modelName}</span>
                            </div>
                            <div className="wf-history-sub">
                              <span>
                                {run.report.regional
                                  ? `${run.report.regional.active_cells} cells`
                                  : 'Point'}
                              </span>
                              <span>{run.createdAtIso.slice(0, 16).replace('T', ' ')}</span>
                            </div>
                          </button>
                        );
                      })
                  )}
                </div>
              </div>
            )}
          </div>

          {/* Export Dropdown */}
          <div className="wf-dropdown">
            <button
              type="button"
              className={`wf-pill-btn ${exportOpen ? 'is-active' : ''}`}
              disabled={!report}
              data-testid="forecast-export-btn"
              onClick={() => {
                setExportOpen((v) => !v);
                setHistoryOpen(false);
                setCompareOpen(false);
              }}
            >
              {en ? '📥 Export' : '📥 导出'}
            </button>
            {exportOpen && report && (
              <div className="wf-dropdown-menu wf-export-menu" data-testid="forecast-export-menu">
                <button type="button" onClick={() => void handleExport('md')}>
                  {en ? '📝 Briefing Markdown (.md)' : '📝 灾变会商简报 (.md)'}
                </button>
                <button type="button" onClick={() => void handleExport('csv')}>
                  {en ? '📈 Domain Hourly CSV (.csv)' : '📈 逐小时气象/水文 CSV (.csv)'}
                </button>
                {report.regional && (
                  <button type="button" onClick={() => void handleExport('cells_csv')}>
                    {en ? '🗺 Regional Cells CSV (.csv)' : '🗺 区域格点风险表 (.csv)'}
                  </button>
                )}
                {report.regional && (
                  <button type="button" onClick={() => void handleExport('geojson')}>
                    {en ? '🌐 Regional GeoJSON (.geojson)' : '🌐 区域空间矢量 (.geojson)'}
                  </button>
                )}
                <button type="button" onClick={() => void handleExport('json')}>
                  {en ? '🧾 Full Report JSON (.json)' : '🧾 完整诊断报告 JSON (.json)'}
                </button>
                <button type="button" onClick={() => void handleExport('forcing')}>
                  {runtime === 'web'
                    ? en
                      ? '🌡 Download Forcing NetCDF (.nc)'
                      : '🌡 下载服务端强迫 NetCDF (.nc)'
                    : en
                      ? '🌡 Show Local NetCDF Path'
                      : '🌡 查看本地强迫 NetCDF 路径'}
                </button>
              </div>
            )}
          </div>

          <button
            type="button"
            className="wf-pill-btn"
            disabled={!report}
            data-testid="forecast-full-report-btn"
            onClick={() => setFullReportOpen(true)}
          >
            {en ? '📊 Full Report' : '📊 完整报告'}
          </button>

          {showTokenBtn && (
            <button
              type="button"
              className="wf-pill-btn"
              onClick={() => {
                setTokenInput(getForecastAuthToken());
                setTokenModalOpen(true);
              }}
            >
              🔑 Token
            </button>
          )}

          <button
            type="button"
            className="wf-pill-btn"
            title={en ? 'Toggle theme' : '切换深/浅指挥台配色'}
            onClick={() => setForecastTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
          >
            {forecastTheme === 'dark' ? '☀️' : '🌙'}
          </button>

          <button
            type="button"
            className="wf-pill-btn"
            onClick={() => update({ language: en ? 'zh' : 'en' })}
          >
            {en ? '中文' : 'EN'}
          </button>
        </div>
      </header>

      {/* Main Split Stage: Left Setup/Risk Drawer + Right Map-First Windy Workbench */}
      <div className={`wf-workbench-body ${leftDrawerOpen ? '' : 'is-drawer-collapsed'}`}>
        {leftDrawerOpen && (
          <aside className="wf-left-drawer" data-testid="forecast-left-drawer">
            <div className="wf-drawer-tabs">
              <button
                type="button"
                className={`wf-drawer-tab ${leftTab === 'setup' ? 'is-active' : ''}`}
                data-testid="forecast-tab-setup"
                onClick={() => setLeftTab('setup')}
              >
                {en ? '⚙️ Setup' : '⚙️ 起报配置'}
              </button>
              <button
                type="button"
                className={`wf-drawer-tab ${leftTab === 'risk' ? 'is-active' : ''}`}
                data-testid="forecast-tab-risk"
                onClick={() => setLeftTab('risk')}
              >
                {en ? '⚠️ Risk & Hotspots' : '⚠️ 风险研判'}
                {report && (
                  <span className={`badge ${riskToneClass(overallRisk)}`}>
                    {severityLabel(overallRisk, en)}
                  </span>
                )}
              </button>
            </div>

            {(running || errorMsg) && (
              <div className="wf-status-strip">
                {running && (
                  <div className="wf-progress-box">
                    <div className="wf-progress-head">
                      <span>
                        {stageLabels[Math.max(0, Math.min(progressStage, stageLabels.length - 1))]}
                      </span>
                      <strong>{progressPct}%</strong>
                    </div>
                    <div className="wf-progress-track">
                      <div
                        className="wf-progress-fill"
                        style={{ width: `${Math.max(4, progressPct)}%` }}
                      />
                    </div>
                    {progressMsg && <div className="wf-progress-msg">{progressMsg}</div>}
                    {progressLogs.length > 0 && (
                      <pre className="wf-log-box">{progressLogs.join('\n')}</pre>
                    )}
                  </div>
                )}
                {errorMsg && <Notice tone="error">{errorMsg}</Notice>}
              </div>
            )}

            <div className="wf-drawer-scroll">
              {leftTab === 'setup' ? (
                <ForecastWizard
                  docked
                  en={en}
                  step={step}
                  onStepChange={setStep}
                  config={config}
                  onConfigChange={handlePatchConfig}
                  versions={effectiveVersions}
                  activeVersion={state.version}
                  savedRuns={savedRuns}
                  running={running}
                  progressStage={progressStage}
                  errorMsg={errorMsg}
                  onLaunch={() => void handleLaunchForecast()}
                  onOpenSavedRun={handleOpenSavedRun}
                  onSwitchMode={onBackToSelect}
                  watershedClickMode={watershedClickMode}
                  onWatershedClickModeChange={setWatershedClickMode}
                />
              ) : !report ? (
                <div className="wf-risk-empty">
                  <Card
                    title={en ? 'No Active Simulation Yet' : '尚未生成本次预报结果'}
                    description={
                      en
                        ? 'Configure model, station/watershed and horizon, or click Launch Forecast to run CoLM-rs + D8 Hydro Routing.'
                        : '请在左侧「起报配置」选择模型与区域/站点，或点击右上角「立即起报」执行物理求解。'
                    }
                  >
                    <div className="button-row" style={{ marginTop: 8 }}>
                      <Button
                        variant="primary"
                        onClick={() => void handleLaunchForecast()}
                        disabled={running}
                      >
                        {en ? '🚀 Launch Now' : '🚀 立即起报'}
                      </Button>
                      <Button variant="ghost" onClick={() => setLeftTab('setup')}>
                        {en ? 'Edit Setup' : '返回配置向导'}
                      </Button>
                    </div>
                  </Card>
                </div>
              ) : (
                <div className="wf-risk-panel">
                  {/* Domain Overview Metrics */}
                  <div className="wf-risk-summary-card">
                    <div className="wf-risk-summary-head">
                      <div>
                        <strong>{report.site_name}</strong>
                        <div className="muted" style={{ fontSize: '0.76rem' }}>
                          {report.source_label} · T₀{' '}
                          {report.summary.t0_time.slice(5, 16).replace('T', ' ')}
                        </div>
                      </div>
                      <span className={`badge ${riskToneClass(overallRisk)}`}>
                        {severityLabel(overallRisk, en)}
                      </span>
                    </div>
                    <div className="wf-risk-kpi-row">
                      <div>
                        <span>{en ? 'Cum Precip' : '累计降水'}</span>
                        <strong>{report.summary.forecast_precip_total_mm.toFixed(1)} mm</strong>
                      </div>
                      <div>
                        <span>{en ? 'Peak Runoff' : '峰值产流'}</span>
                        <strong>
                          {(report.summary.colm_runoff_peak_mm_h ?? 0).toFixed(2)} mm/h
                        </strong>
                      </div>
                      {report.summary.hydro_coupled && (
                        <>
                          <div>
                            <span>{en ? 'Routed Peak Q' : '汇流洪峰 Q'}</span>
                            <strong>
                              {(report.summary.routed_discharge_peak_m3s ?? 0).toFixed(1)} m³/s
                            </strong>
                          </div>
                          <div>
                            <span>{en ? 'Min FoS' : '最小稳定系数'}</span>
                            <strong>
                              {report.summary.min_slope_fos != null
                                ? report.summary.min_slope_fos.toFixed(2)
                                : '—'}
                            </strong>
                          </div>
                        </>
                      )}
                    </div>
                  </div>

                  {/* 4 Secondary Hazard Cards -> Clicking switches active Windy Map Layer */}
                  <div className="wf-risk-section-title">
                    {en
                      ? 'Secondary Hazards (click to switch layer)'
                      : '四大次生灾害评估（点击切换空间图层）'}
                  </div>
                  <div className="wf-hazard-grid">
                    {report.hazards.map((hz) => {
                      const targetLayer = defaultLayerForHazard(
                        hz.id,
                        Boolean(report.summary.hydro_coupled),
                      );
                      const isActive = activeLayer === targetLayer;
                      return (
                        <button
                          key={hz.id}
                          type="button"
                          className={`wf-hazard-card ${isActive ? 'is-active' : ''}`}
                          onClick={() => setActiveLayer(targetLayer)}
                        >
                          <div className="wf-hazard-top">
                            <strong>{hazardTitle(hz.id, en)}</strong>
                            <span className={`badge ${riskToneClass(hz.level)}`}>
                              {severityLabel(hz.level, en)} · {Math.round(hz.score)}
                            </span>
                          </div>
                          <p>{en ? hz.detail_en : hz.detail_zh}</p>
                        </button>
                      );
                    })}
                  </div>

                  {/* Peak Risk Windows -> Clicking jumps TimeScrubber */}
                  {report.risk_windows.length > 0 && (
                    <>
                      <div className="wf-risk-section-title">
                        {en ? 'High-Risk Time Windows' : '高风险时段窗口（点击跳转时间轴）'}
                      </div>
                      <div className="wf-window-pills">
                        {report.risk_windows.slice(0, 6).map((win, idx) => (
                          <button
                            key={`${win.hazard_id}-${idx}`}
                            type="button"
                            className={`wf-window-pill ${riskToneClass(win.level)}`}
                            onClick={() => jumpToIso(win.start_time)}
                            title={en ? win.summary_en : win.summary_zh}
                          >
                            <span>{hazardTitle(win.hazard_id, en)}</span>
                            <small>
                              {win.start_time.slice(5, 16).replace('T', ' ')} →{' '}
                              {win.end_time.slice(11, 16)}
                            </small>
                          </button>
                        ))}
                      </div>
                    </>
                  )}

                  {/* Regional Hotspot Grid Ranking -> Clicking selects grid cell on Map & opens Spot Drawer */}
                  {sortedHotspots.length > 0 && (
                    <>
                      <div className="wf-risk-section-title">
                        {en
                          ? `Top Regional Cells (${report.regional?.active_cells ?? 0} total)`
                          : `高风险仿真网格排行（共 ${report.regional?.active_cells ?? 0} 格，点击定位详情）`}
                      </div>
                      <div className="wf-hotspot-list">
                        {sortedHotspots.map((cell) => {
                          const isSel =
                            selectedCell?.iy === cell.iy && selectedCell?.ix === cell.ix;
                          return (
                            <button
                              key={`${cell.iy}-${cell.ix}`}
                              type="button"
                              className={`wf-hotspot-row ${isSel ? 'is-selected' : ''}`}
                              onClick={() => {
                                setSelectedCell(cell);
                                setAdhocPoint(null);
                                setSpotExpanded(true);
                              }}
                            >
                              <div className="wf-hotspot-left">
                                <strong>
                                  ({cell.iy}, {cell.ix})
                                </strong>
                                <span>
                                  {cell.lat.toFixed(2)}°, {cell.lon.toFixed(2)}°
                                  {cell.elevation_m != null
                                    ? ` · ${Math.round(cell.elevation_m)}m`
                                    : ''}
                                </span>
                              </div>
                              <div className="wf-hotspot-right">
                                <span className={`badge ${riskToneClass(cell.overall_level)}`}>
                                  {Math.round(cell.overall_score)}
                                </span>
                                <small>
                                  {cell.routed_discharge_peak_m3s != null
                                    ? `Q ${cell.routed_discharge_peak_m3s.toFixed(1)} m³/s`
                                    : `${cell.colm_runoff_peak_mm_h.toFixed(1)} mm/h`}
                                </small>
                              </div>
                            </button>
                          );
                        })}
                      </div>
                    </>
                  )}
                </div>
              )}
            </div>
          </aside>
        )}

        {/* Right Full-Bleed Map + Bottom Windy Spot Drawer */}
        <main className="wf-center-stage">
          <ForecastMapCanvas
            en={en}
            theme={forecastTheme}
            config={config}
            report={report}
            activeLayer={activeLayer}
            valueMode={valueMode}
            activeHourIdx={activeHourIdx}
            playing={playing}
            selectedCellKey={selectedCell ? `${selectedCell.iy},${selectedCell.ix}` : null}
            adhocPoint={adhocPoint}
            basemap={basemap}
            onBasemapChange={setBasemap}
            onLayerChange={setActiveLayer}
            onValueModeChange={setValueMode}
            onHourChange={(idx) => {
              setPlaying(false);
              setActiveHourIdx(idx);
            }}
            onTogglePlay={() => setPlaying((p) => !p)}
            onSelectCell={(cell) => {
              setSelectedCell(cell);
              setAdhocPoint(null);
              if (cell) setSpotExpanded(true);
            }}
            onPickAdhocPoint={(lat, lon) => {
              const inSetupDomainStep =
                !report || (leftDrawerOpen && leftTab === 'setup' && step === 3);
              if (inSetupDomainStep) {
                if (config.spatialMode === 'watershed' && watershedClickMode === 'append') {
                  const patch = appendWatershedVertexPatch(
                    config.watershedPolygon,
                    lat.toFixed(4),
                    lon.toFixed(4),
                  );
                  if (patch) handlePatchConfig(patch);
                  return;
                }
                handlePatchConfig(recenterRegionalPatch(config, lat.toFixed(4), lon.toFixed(4)));
                return;
              }
              setAdhocPoint({ lat, lon });
              setSelectedCell(null);
              if (!report.regional) {
                setSpotExpanded(true);
              }
            }}
            onLaunchPointAt={(lat, lon) => {
              void handleLaunchAtPoint(lat, lon);
            }}
            compareReport={compareRun?.report ?? null}
            compareLabel={compareLabel}
            compareAlignMode={compareAlignMode}
            onClearCompare={() => setCompareRunId(null)}
          />

          {report && (
            <ForecastSpotDrawer
              en={en}
              theme={forecastTheme}
              report={report}
              selectedCell={selectedCell}
              activeHourIdx={activeHourIdx}
              expanded={spotExpanded}
              onToggleExpanded={() => setSpotExpanded((v) => !v)}
              onSelectCell={(cell) => {
                setSelectedCell(cell);
                if (cell) setAdhocPoint(null);
              }}
              onHourChange={(idx) => {
                setPlaying(false);
                setActiveHourIdx(idx);
              }}
              compareReport={compareRun?.report ?? null}
              compareLabel={compareLabel}
              compareAlignMode={compareAlignMode}
            />
          )}
        </main>
      </div>

      {/* Web Server Token Modal */}
      {tokenModalOpen && (
        <div className="wf-modal-backdrop" role="dialog" aria-modal="true">
          <div className="wf-token-dialog">
            <h3>{en ? 'Web Server Auth Token' : '服务端访问鉴权 Token'}</h3>
            <p className="muted" style={{ fontSize: '0.84rem' }}>
              {en
                ? 'This forecast server requires a Bearer token configured via --token / COLM_FORECAST_TOKEN.'
                : '当前服务器启用了访问令牌校验（--token / COLM_FORECAST_TOKEN），请输入访问令牌以继续起报与读取记录。'}
            </p>
            <input
              type="password"
              className="field-input"
              placeholder="Bearer token"
              value={tokenInput}
              onChange={(ev) => setTokenInput(ev.target.value)}
            />
            <div className="button-row" style={{ marginTop: 12 }}>
              <Button
                variant="primary"
                onClick={() => {
                  setForecastAuthToken(tokenInput);
                  setTokenModalOpen(false);
                  void listPersistedForecastRuns().then(setSavedRuns);
                }}
              >
                {en ? 'Save Token' : '保存并刷新'}
              </Button>
              <Button variant="ghost" onClick={() => setTokenModalOpen(false)}>
                {en ? 'Cancel' : '取消'}
              </Button>
            </div>
          </div>
        </div>
      )}

      {/* Full Report Modal (reuses ForecastDashboard for deep multi-panel diagnostics) */}
      {fullReportOpen && report && (
        <div className="wf-modal-backdrop" role="dialog" aria-modal="true">
          <div className="wf-modal-sheet">
            <div className="wf-modal-bar">
              <strong>
                {report.site_name} · {en ? 'Full Forecast Diagnostic Report' : '完整预报诊断看板'}
              </strong>
              <Button variant="ghost" onClick={() => setFullReportOpen(false)}>
                {en ? '✕ Back to Map Workbench' : '✕ 返回 Windy 地图工作台'}
              </Button>
            </div>
            <div className="wf-modal-scroll">
              <ForecastDashboard
                en={en}
                theme={forecastTheme}
                report={report}
                modelName={selectedModel.name}
                config={config}
                savedRuns={savedRuns}
                reloading={running}
                onRerun={() => {
                  setFullReportOpen(false);
                  void handleLaunchForecast();
                }}
                onEditWizard={() => {
                  setFullReportOpen(false);
                  setLeftDrawerOpen(true);
                  setLeftTab('setup');
                }}
                onLoadRun={(r) => {
                  handleOpenSavedRun(r);
                }}
                onDeleteRun={(id) => void handleDeleteRun(id)}
                onSwitchMode={onBackToSelect}
              />
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
