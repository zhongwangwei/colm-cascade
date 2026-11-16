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
  acknowledgeForecastAlerts,
  cancelActiveForecastSimulation,
  deleteForecastObservation,
  deletePersistedForecastRun,
  detectForecastRuntime,
  executeForecastSimulation,
  exportForecastText,
  fetchForecastExposures,
  fetchForecastModels,
  fetchForecastObservations,
  fetchForecastScheduleState,
  getForecastAuthToken,
  listPersistedForecastRuns,
  loadLocalExposures,
  loadLocalObservations,
  probeForecastWebBackend,
  saveForecastExposures,
  saveForecastObservation,
  saveForecastScheduleConfig,
  setForecastAuthToken,
  triggerScheduledForecastNow,
  triggerWebRunDownload,
  type ForecastBackendStatus,
  type ForecastProgressEvent,
} from './forecast-api';
import {
  appendWatershedVertexPatch,
  applyScheduleJobSpecToConfig,
  applyStormSandboxScenario,
  buildDefaultBasinExposures,
  buildForecastModelCatalog,
  buildScheduleJobSpecFromConfig,
  buildSpatialTransect,
  compareRegionalCells,
  computeCriticalRainfallIdAnalysis,
  computeDefaultTransectEndpoints,
  DEFAULT_FORECAST_CONFIG,
  DEFAULT_SCHEDULE_CONFIG,
  DEFAULT_STORM_SANDBOX,
  estimateRegionalMesh,
  evaluateExposureImpacts,
  expectedForcingPath,
  exposureCategoryMeta,
  FORECAST_SOURCES,
  formatBriefingMarkdown,
  formatDischargeM3s,
  formatEnsembleMemberLabel,
  formatExposuresCsv,
  formatHourlyCsv,
  formatHydroPropagationBadge,
  formatRegionalCellsCsv,
  formatRegionalGeoJson,
  formatScheduleCountdown,
  hazardTitle,
  isStormSandboxModified,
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
  type AlertThresholdLevel,
  type ComparisonAlignMode,
  type ExposureCategory,
  type ForecastAlertRecord,
  type ForecastConfigState,
  type ForecastExposurePoint,
  type ForecastObservationRecord,
  type ForecastReport,
  type ForecastScheduleConfig,
  type ForecastScheduleState,
  type HazardId,
  type HydroVerificationSummary,
  type RegionalCellSummary,
  type RiskLevel,
  type SavedForecastRun,
  type SpatialLayerId,
  type SpatialValueMode,
  type StormSandboxSpec,
  type TransectEndpoint,
  type VerifyVariableId,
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
  const [transectMode, setTransectMode] = useState(false);
  const [transectDraftStart, setTransectDraftStart] = useState<TransectEndpoint | null>(null);
  const [transectEndpoints, setTransectEndpoints] = useState<
    [TransectEndpoint, TransectEndpoint] | null
  >(null);
  const [hoveredTransectIdx, setHoveredTransectIdx] = useState<number | null>(null);

  const [running, setRunning] = useState(false);
  const [progressStage, setProgressStage] = useState(0);
  const [progressPct, setProgressPct] = useState(0);
  const [progressMsg, setProgressMsg] = useState('');
  const [progressLogs, setProgressLogs] = useState<string[]>([]);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [historyOpen, setHistoryOpen] = useState(false);
  const [sandboxOpen, setSandboxOpen] = useState(false);
  const [compareOpen, setCompareOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [scheduleOpen, setScheduleOpen] = useState(false);
  const [alertsOpen, setAlertsOpen] = useState(false);
  const [sandboxSpec, setSandboxSpec] = useState<StormSandboxSpec>(DEFAULT_STORM_SANDBOX);
  const [exposures, setExposures] = useState<ForecastExposurePoint[]>(() => loadLocalExposures());
  const [savedObservations, setSavedObservations] = useState<ForecastObservationRecord[]>(() =>
    loadLocalObservations(),
  );
  const [activeVerification, setActiveVerification] = useState<{
    variable: VerifyVariableId;
    stationKey: string;
    summary: HydroVerificationSummary;
  } | null>(null);
  const [exposurePinMode, setExposurePinMode] = useState(false);
  const [selectedExposureId, setSelectedExposureId] = useState<string | null>(null);
  const [exposureDraft, setExposureDraft] = useState<{
    name: string;
    category: ExposureCategory;
    lat: number;
    lon: number;
    population: number;
    warnDischargeM3s: number;
    warnFos: number;
    warnPrecipMmH: number;
    note: string;
  } | null>(null);
  const [compareRunId, setCompareRunId] = useState<string | null>(null);
  const [compareAlignMode, setCompareAlignMode] = useState<ComparisonAlignMode>('epoch');
  const [scheduleState, setScheduleState] = useState<ForecastScheduleState>({
    schedule: DEFAULT_SCHEDULE_CONFIG,
    alerts: [],
    unreadAlertCount: 0,
  });
  const [schedDraft, setSchedDraft] = useState<{
    enabled: boolean;
    intervalMin: number;
    retentionRuns: number;
    alertMinLevel: AlertThresholdLevel;
    webhookUrl: string;
  }>({
    enabled: DEFAULT_SCHEDULE_CONFIG.enabled,
    intervalMin: DEFAULT_SCHEDULE_CONFIG.intervalMin,
    retentionRuns: DEFAULT_SCHEDULE_CONFIG.retentionRuns,
    alertMinLevel: DEFAULT_SCHEDULE_CONFIG.alertMinLevel,
    webhookUrl: '',
  });
  const [schedSaving, setSchedSaving] = useState(false);
  const [nowEpochS, setNowEpochS] = useState(() => Math.floor(Date.now() / 1000));
  const [tokenModalOpen, setTokenModalOpen] = useState(false);
  const [tokenInput, setTokenInput] = useState(() => getForecastAuthToken());
  const [fullReportOpen, setFullReportOpen] = useState(false);
  const importInputRef = useRef<HTMLInputElement | null>(null);
  const lastObservedSchedRunRef = useRef<string | null | undefined>(undefined);

  const syncSchedDraftFrom = (cfg: ForecastScheduleConfig) => {
    setSchedDraft({
      enabled: cfg.enabled,
      intervalMin: cfg.intervalMin,
      retentionRuns: cfg.retentionRuns,
      alertMinLevel: (cfg.alertMinLevel || 'warning') as AlertThresholdLevel,
      webhookUrl: cfg.webhookUrl ?? '',
    });
  };

  const toggleTopMenu = (
    menu: 'history' | 'sandbox' | 'compare' | 'export' | 'schedule' | 'alerts',
  ) => {
    setHistoryOpen((prev) => (menu === 'history' ? !prev : false));
    setSandboxOpen((prev) => (menu === 'sandbox' ? !prev : false));
    setCompareOpen((prev) => (menu === 'compare' ? !prev : false));
    setExportOpen((prev) => (menu === 'export' ? !prev : false));
    setScheduleOpen((prev) => (menu === 'schedule' ? !prev : false));
    setAlertsOpen((prev) => (menu === 'alerts' ? !prev : false));
  };

  const sandboxModified = isStormSandboxModified(sandboxSpec);
  const effectiveReport = useMemo(
    () => (report ? applyStormSandboxScenario(report, sandboxSpec, en) : null),
    [report, sandboxSpec, en],
  );
  const effectiveSelectedCell = useMemo(() => {
    if (!selectedCell) return null;
    const cells = effectiveReport?.regional?.cells;
    if (!cells) return selectedCell;
    return cells.find((c) => c.iy === selectedCell.iy && c.ix === selectedCell.ix) ?? selectedCell;
  }, [selectedCell, effectiveReport]);

  const compareRun = useMemo(
    () => savedRuns.find((r) => r.runId === compareRunId && r.runId !== activeRunId) ?? null,
    [savedRuns, compareRunId, activeRunId],
  );
  const sandboxBaselineActive = Boolean(
    report && sandboxModified && sandboxSpec.compareWithOriginal && !compareRun,
  );
  const effectiveCompareReport = compareRun?.report ?? (sandboxBaselineActive ? report : null);
  const compareLabel = compareRun
    ? `${compareRun.modelName} (${compareRun.createdAtIso.slice(5, 16).replace('T', ' ')})`
    : sandboxBaselineActive
      ? en
        ? '1.0× Original'
        : '1.0× 原预报'
      : null;

  const exposureAssessments = useMemo(
    () => (effectiveReport ? evaluateExposureImpacts(effectiveReport, exposures) : []),
    [effectiveReport, exposures],
  );

  const persistExposures = (next: ForecastExposurePoint[]) => {
    setExposures(next);
    void saveForecastExposures(next);
  };

  const handleSaveObservation = async (record: ForecastObservationRecord) => {
    const saved = await saveForecastObservation(record);
    setSavedObservations((prev) => [
      saved,
      ...prev.filter((item) => item.stationKey !== saved.stationKey),
    ]);
  };

  const handleDeleteObservation = async (stationKey: string) => {
    setSavedObservations((prev) => prev.filter((item) => item.stationKey !== stationKey));
    await deleteForecastObservation(stationKey);
  };

  const transectProfile = useMemo(() => {
    if (!effectiveReport || !transectEndpoints) return null;
    return buildSpatialTransect({
      report: effectiveReport,
      start: transectEndpoints[0],
      end: transectEndpoints[1],
      hourIdx: activeHourIdx,
      activeLayer,
      valueMode,
      compareReport: effectiveCompareReport,
      compareAlignMode,
    });
  }, [
    effectiveReport,
    transectEndpoints,
    activeHourIdx,
    activeLayer,
    valueMode,
    effectiveCompareReport,
    compareAlignMode,
  ]);

  const hoveredTransectStation = useMemo(() => {
    if (!transectProfile || hoveredTransectIdx == null) return null;
    return transectProfile.stations[hoveredTransectIdx] ?? null;
  }, [transectProfile, hoveredTransectIdx]);

  const handleToggleExposurePinMode = () => {
    setExposurePinMode((prev) => {
      const next = !prev;
      if (next) setTransectMode(false);
      return next;
    });
  };

  const handlePickExposureLocation = (pt: { lat: number; lon: number }) => {
    const meta = exposureCategoryMeta('settlement', en);
    setExposurePinMode(false);
    setLeftDrawerOpen(true);
    setLeftTab('risk');
    setExposureDraft({
      name: '',
      category: 'settlement',
      lat: pt.lat,
      lon: pt.lon,
      population: 1200,
      warnDischargeM3s: meta.defaultWarnQ,
      warnFos: meta.defaultWarnFos,
      warnPrecipMmH: meta.defaultWarnP,
      note: '',
    });
  };

  const handleToggleTransectMode = () => {
    setExposurePinMode(false);
    setTransectDraftStart(null);
    setHoveredTransectIdx(null);
    setTransectMode((prev) => !prev);
  };

  const handlePickTransectPoint = (pt: TransectEndpoint) => {
    setTransectDraftStart((prev) => {
      if (!prev) {
        return pt;
      }
      setTransectEndpoints([prev, pt]);
      setTransectMode(false);
      setHoveredTransectIdx(null);
      if (effectiveReport) setSpotExpanded(true);
      return null;
    });
  };

  const handleApplyAutoTransect = () => {
    if (!effectiveReport) return;
    const auto = computeDefaultTransectEndpoints(effectiveReport);
    if (!auto) return;
    setTransectEndpoints(auto);
    setTransectDraftStart(null);
    setTransectMode(false);
    setHoveredTransectIdx(null);
    setSpotExpanded(true);
  };

  const handleClearTransect = () => {
    setTransectEndpoints(null);
    setTransectDraftStart(null);
    setTransectMode(false);
    setHoveredTransectIdx(null);
  };

  // Hydrate server/desktop status, model revisions, persisted run history, exposures, and scheduler/alerts
  useEffect(() => {
    if (typeof window === 'undefined') return;
    let cancelled = false;
    void (async () => {
      const [status, models, runs, sched, savedExp, savedObs] = await Promise.all([
        probeForecastWebBackend(),
        state.versions.length === 0 ? fetchForecastModels() : Promise.resolve([]),
        listPersistedForecastRuns(),
        fetchForecastScheduleState(),
        fetchForecastExposures(),
        fetchForecastObservations(),
      ]);
      if (cancelled) return;
      if (status) setWebBackend(status);
      if (models.length > 0) setRemoteVersions(models);
      if (runs.length > 0) setSavedRuns(runs);
      setExposures(savedExp);
      setSavedObservations(savedObs);
      setScheduleState(sched);
      syncSchedDraftFrom(sched.schedule);
      lastObservedSchedRunRef.current = sched.schedule.lastRunId ?? null;
    })();
    return () => {
      cancelled = true;
    };
  }, [state.versions.length]);

  const latestPollRef = useRef({
    activeRunId,
    running,
    config,
  });
  latestPollRef.current = {
    activeRunId,
    running,
    config,
  };
  const pollActionsRef = useRef<{
    applyReport?: (
      nextReport: ForecastReport,
      opts?: { runId?: string | null; switchTab?: boolean },
    ) => void;
    execute?: (
      runCfg: ForecastConfigState,
      opts?: {
        stressSpec?: StormSandboxSpec;
        trigger?: 'manual' | 'scheduled';
        comparePreviousRunId?: string | null;
        closeSandboxMenu?: boolean;
      },
    ) => Promise<void>;
  }>({});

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

  // 10s rolling scheduler & alert center poll + auto-refresh when a new scheduled run completes
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const timer = window.setInterval(() => {
      const nowSec = Math.floor(Date.now() / 1000);
      setNowEpochS(nowSec);
      void (async () => {
        const nextSched = await fetchForecastScheduleState();
        setScheduleState(nextSched);
        const nextRunId = nextSched.schedule.lastRunId ?? null;
        if (
          nextRunId &&
          lastObservedSchedRunRef.current !== undefined &&
          lastObservedSchedRunRef.current !== nextRunId
        ) {
          lastObservedSchedRunRef.current = nextRunId;
          const merged = await listPersistedForecastRuns();
          setSavedRuns(merged);
          const found = merged.find((r) => r.runId === nextRunId);
          if (found && !latestPollRef.current.running) {
            const prevId = latestPollRef.current.activeRunId;
            setConfig((prev) => restoreConfigFromSavedRun(prev, found));
            pollActionsRef.current.applyReport?.(found.report, {
              runId: found.runId,
              switchTab: false,
            });
            if (prevId && prevId !== found.runId) {
              setCompareRunId(prevId);
            }
          }
          return;
        }
        if (lastObservedSchedRunRef.current === undefined) {
          lastObservedSchedRunRef.current = nextRunId;
        }
        if (
          runtime === 'desktop' &&
          nextSched.schedule.enabled &&
          !latestPollRef.current.running &&
          typeof nextSched.schedule.nextRunEpochS === 'number' &&
          nowSec >= nextSched.schedule.nextRunEpochS
        ) {
          const prevId = latestPollRef.current.activeRunId;
          const triggered = await triggerScheduledForecastNow().catch(() => null);
          const targetCfg = applyScheduleJobSpecToConfig(
            latestPollRef.current.config,
            triggered?.job ?? nextSched.schedule.job,
          );
          if (!triggered) {
            await saveForecastScheduleConfig({
              ...nextSched.schedule,
              lastRunEpochS: nowSec,
              nextRunEpochS: nowSec + Math.max(15, nextSched.schedule.intervalMin) * 60,
            });
          }
          void pollActionsRef.current.execute?.(targetCfg, {
            trigger: 'scheduled',
            comparePreviousRunId: prevId,
          });
        }
      })();
    }, 10000);
    return () => window.clearInterval(timer);
  }, [runtime]);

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
    setSandboxSpec(DEFAULT_STORM_SANDBOX);
    setPlaying(false);
    setAdhocPoint(null);
    setExposurePinMode(false);
    setTransectMode(false);
    setTransectDraftStart(null);
    setTransectEndpoints(null);
    setHoveredTransectIdx(null);
    const t0 = Math.max(
      0,
      Math.min(
        nextReport.summary.t0_index ?? 0,
        Math.max(0, nextReport.series.time_iso.length - 1),
      ),
    );
    setActiveHourIdx(t0);

    const reg = nextReport.regional;
    const hasEnsembleSpatial = Boolean(
      (nextReport.summary.ensemble_member_count ?? 0) >= 2 ||
      nextReport.summary.prob_24h_ge25_pct != null ||
      reg?.cells.some(
        (c) =>
          c.prob_hydro_exceed_pct != null ||
          c.prob_24h_ge25_pct != null ||
          c.ensemble_discharge_p90_m3s != null ||
          c.ensemble_precip_p90_mm != null,
      ),
    );
    if (!hasEnsembleSpatial && (activeLayer === 'ens_prob' || activeLayer === 'ens_spread')) {
      setActiveLayer(reg?.hydro_coupled ? 'discharge' : 'precip');
    }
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

  const executeWithConfig = async (
    runCfg: ForecastConfigState,
    execOpts?: {
      stressSpec?: StormSandboxSpec;
      trigger?: 'manual' | 'scheduled';
      comparePreviousRunId?: string | null;
      closeSandboxMenu?: boolean;
    },
  ) => {
    setErrorMsg(null);
    if (execOpts?.closeSandboxMenu) {
      setSandboxOpen(false);
    }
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
      const stressPayload =
        execOpts?.stressSpec && isStormSandboxModified(execOpts.stressSpec)
          ? {
              precipMultiplier: execOpts.stressSpec.precipMultiplier,
              satOffsetPct: execOpts.stressSpec.antecedentSatOffsetPct,
              stormShiftHours: execOpts.stressSpec.stormShiftHours,
            }
          : undefined;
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
          stressSpec: stressPayload,
          trigger: execOpts?.trigger,
        },
        onProgress,
      );

      setSavedRuns(loadSavedForecastRuns());
      void listPersistedForecastRuns().then((merged) => {
        if (merged.length > 0) setSavedRuns(merged);
      });
      void fetchForecastScheduleState().then(setScheduleState);
      applyReportToWorkbench(result.report, { runId: result.persistedId ?? null });
      if (execOpts?.comparePreviousRunId && result.persistedId !== execOpts.comparePreviousRunId) {
        setCompareRunId(execOpts.comparePreviousRunId);
      }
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

  pollActionsRef.current = {
    applyReport: applyReportToWorkbench,
    execute: executeWithConfig,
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
    setErrorMsg(null);
    try {
      await deletePersistedForecastRun(runId);
      if (runId === compareRunId) setCompareRunId(null);
      const nextLocal = removeSavedForecastRun(runId);
      setSavedRuns(nextLocal);
      const refreshed = await listPersistedForecastRuns();
      setSavedRuns(refreshed);
    } catch (err) {
      setErrorMsg(errorText(err));
    }
  };

  const handleSaveSchedule = async () => {
    setSchedSaving(true);
    setErrorMsg(null);
    try {
      const payload: ForecastScheduleConfig = {
        ...scheduleState.schedule,
        enabled: schedDraft.enabled,
        intervalMin: schedDraft.intervalMin,
        retentionRuns: schedDraft.retentionRuns,
        alertMinLevel: schedDraft.alertMinLevel,
        webhookUrl: schedDraft.webhookUrl.trim() || null,
        job: buildScheduleJobSpecFromConfig(config, selectedModel, en),
      };
      const updated = await saveForecastScheduleConfig(payload);
      setScheduleState(updated);
      syncSchedDraftFrom(updated.schedule);
      setNowEpochS(Math.floor(Date.now() / 1000));
    } catch (err) {
      setErrorMsg(errorText(err));
    } finally {
      setSchedSaving(false);
    }
  };

  const handleTriggerScheduleNow = async () => {
    setScheduleOpen(false);
    setErrorMsg(null);
    try {
      let activeSched = scheduleState.schedule;
      if (!activeSched.job) {
        const saved = await saveForecastScheduleConfig({
          ...activeSched,
          enabled: schedDraft.enabled,
          intervalMin: schedDraft.intervalMin,
          retentionRuns: schedDraft.retentionRuns,
          alertMinLevel: schedDraft.alertMinLevel,
          webhookUrl: schedDraft.webhookUrl.trim() || null,
          job: buildScheduleJobSpecFromConfig(config, selectedModel, en),
        });
        setScheduleState(saved);
        activeSched = saved.schedule;
      }
      const triggered = await triggerScheduledForecastNow();
      const next = await fetchForecastScheduleState();
      setScheduleState(next);
      if (runtime === 'desktop') {
        const schedCfg = applyScheduleJobSpecToConfig(
          config,
          triggered.job ?? next.schedule.job ?? activeSched.job,
        );
        void executeWithConfig(schedCfg, {
          trigger: 'scheduled',
          comparePreviousRunId: activeRunId,
        });
      }
    } catch (err) {
      if (runtime === 'desktop') {
        void executeWithConfig(config, {
          trigger: 'scheduled',
          comparePreviousRunId: activeRunId,
        });
      } else {
        setErrorMsg(errorText(err));
      }
    }
  };

  const handleAckAlerts = async (ids?: string[]) => {
    try {
      const updated = await acknowledgeForecastAlerts(ids);
      setScheduleState(updated);
    } catch (err) {
      setErrorMsg(errorText(err));
    }
  };

  const handleInspectAlert = async (alert: ForecastAlertRecord) => {
    setAlertsOpen(false);
    let target = savedRuns.find((r) => r.runId === alert.runId);
    if (!target) {
      const refreshed = await listPersistedForecastRuns();
      setSavedRuns(refreshed);
      target = refreshed.find((r) => r.runId === alert.runId);
    }
    if (target) {
      handleOpenSavedRun(target);
    }
    if (!alert.acknowledged) {
      await handleAckAlerts([alert.id]);
    }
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
      ...(preset.defaultSpatialMode ? { spatialMode: preset.defaultSpatialMode } : {}),
      ...(preset.defaultSourceId ? { sourceId: preset.defaultSourceId } : {}),
      ...(preset.defaultGridStepDeg ? { gridStepDeg: preset.defaultGridStepDeg } : {}),
      ...(preset.defaultForecastDays ? { forecastDays: preset.defaultForecastDays } : {}),
      ...(preset.defaultModelKey ? { modelKey: preset.defaultModelKey } : {}),
    });
  };

  const handleExport = async (
    kind: 'md' | 'csv' | 'cells_csv' | 'geojson' | 'json' | 'forcing',
  ) => {
    const activeRep = effectiveReport;
    if (!activeRep) return;
    setExportOpen(false);
    const slug = activeRep.site_name.replace(/[^a-zA-Z0-9._-]+/g, '_');
    if (kind === 'forcing') {
      if (activeRunId && runtime === 'web') {
        triggerWebRunDownload(activeRunId, 'forcing');
      } else {
        setErrorMsg(
          en
            ? `Forcing NetCDF path: ${activeRep.forcing_nc_path}`
            : `强迫 NetCDF 已写入本地路径：${activeRep.forcing_nc_path}`,
        );
      }
      return;
    }
    if (kind === 'md') {
      const criticalId = computeCriticalRainfallIdAnalysis({
        report: activeRep,
        selectedCell: effectiveSelectedCell,
        baselineReport: effectiveCompareReport,
        en,
      });
      await exportForecastText({
        suggestedName: `${slug}_briefing.md`,
        content: formatBriefingMarkdown(activeRep, selectedModel.name, en, {
          sandbox: sandboxSpec,
          exposureAssessments,
          criticalId,
          verification: activeVerification,
        }),
        mimeType: 'text/markdown;charset=utf-8',
        title: en ? 'Export Forecast Briefing Markdown' : '导出实时预报会商简报 Markdown',
      });
    } else if (kind === 'csv') {
      await exportForecastText({
        suggestedName: `${slug}_hourly.csv`,
        content: formatHourlyCsv(activeRep),
        mimeType: 'text/csv;charset=utf-8',
        title: en ? 'Export Hourly CSV' : '导出逐小时预报物理过程 CSV',
      });
    } else if (kind === 'cells_csv') {
      const body = formatRegionalCellsCsv(activeRep);
      if (body) {
        await exportForecastText({
          suggestedName: `${slug}_regional_cells.csv`,
          content: body,
          mimeType: 'text/csv;charset=utf-8',
          title: en ? 'Export Regional Cells CSV' : '导出区域网格风险表 CSV',
        });
      }
    } else if (kind === 'geojson') {
      const body = formatRegionalGeoJson(activeRep);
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
        content: JSON.stringify(activeRep, null, 2),
        mimeType: 'application/json;charset=utf-8',
        title: en ? 'Export Forecast Report JSON' : '导出完整预报报告 JSON',
      });
    }
  };

  const overallRisk = useMemo(
    () =>
      effectiveReport ? overallRiskLevel(effectiveReport.hazards, config.hazardsFocus) : 'normal',
    [effectiveReport, config.hazardsFocus],
  );

  const sortedHotspots = useMemo(() => {
    const cells = effectiveReport?.regional?.cells ?? [];
    if (!cells.length) return [];
    return [...cells].sort((a, b) => compareRegionalCells(a, b, 'overall_score')).slice(0, 12);
  }, [effectiveReport]);

  const jumpToIso = (iso: string) => {
    if (!effectiveReport) return;
    const idx = effectiveReport.series.time_iso.indexOf(iso);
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
            <span>{en ? 'CoLM GridRiverLakeFlow' : 'CoLM 实时灾变工作台'}</span>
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

          <button
            type="button"
            className={`wf-pill-btn ${activePresetId === 'gd-025' ? 'is-active' : ''}`}
            data-testid="quick-preset-gd025"
            title={
              en
                ? 'Load Guangdong 0.25° Pearl River Multi-Hazard Benchmark (ocean-masked ~369 cells)'
                : '一键切换广东省全域 0.25° 海陆掩膜示范域（约369个陆面格点）'
            }
            onClick={() => handleApplyPreset('gd-025')}
          >
            {en ? '🌊 Guangdong 0.25°' : '🌊 广东 0.25°'}
          </button>

          {effectiveReport && (
            <span className={`badge ${riskToneClass(overallRisk)}`}>
              {effectiveReport.site_name} · {severityLabel(overallRisk, en)}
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

          <span
            className="wf-pill-btn is-active"
            data-testid="forecast-physics-engine-pill"
            title={
              en
                ? 'Full pure-Rust CoLM-rs physics coupled with native GridRiverLakeFlow'
                : '全流程执行纯 Rust CoLM-rs 陆面物理求解并联动原生 GridRiverLakeFlow 河湖汇流'
            }
          >
            {en ? '⚡ CoLM-rs Physics' : '⚡ 原生 CoLM-rs 求解'}
          </span>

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
              onClick={() => toggleTopMenu('history')}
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
              onClick={() => toggleTopMenu('compare')}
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

          {/* What-If Storm Sandbox Dropdown */}
          <div className="wf-dropdown">
            <button
              type="button"
              className={`wf-pill-btn ${sandboxOpen || sandboxModified ? 'is-active' : ''}`}
              disabled={!report}
              data-testid="forecast-sandbox-btn"
              onClick={() => toggleTopMenu('sandbox')}
            >
              {sandboxModified
                ? en
                  ? `🧪 Stress ×${sandboxSpec.precipMultiplier.toFixed(1)}`
                  : `🧪 推演 ×${sandboxSpec.precipMultiplier.toFixed(1)}`
                : en
                  ? '🧪 What-If Storm'
                  : '🧪 情景推演'}
            </button>
            {sandboxOpen && report && (
              <div className="wf-dropdown-menu wf-sandbox-menu" data-testid="forecast-sandbox-menu">
                <div className="wf-dropdown-head">
                  <strong>
                    {en ? 'What-If Storm Stress Sandbox' : '暴雨情景压力测试 / What-If 推演'}
                  </strong>
                  {sandboxModified && (
                    <button
                      type="button"
                      className="wf-btn-ghost"
                      onClick={() => setSandboxSpec(DEFAULT_STORM_SANDBOX)}
                    >
                      {en ? 'Reset' : '重置'}
                    </button>
                  )}
                </div>
                <div className="wf-sandbox-presets">
                  <button
                    type="button"
                    className={`wf-pill-btn ${!sandboxModified ? 'is-active' : ''}`}
                    data-testid="sandbox-preset-1x"
                    onClick={() => setSandboxSpec(DEFAULT_STORM_SANDBOX)}
                  >
                    {en ? '1.0× Orig' : '1.0× 原预报'}
                  </button>
                  <button
                    type="button"
                    className={`wf-pill-btn ${Math.abs(sandboxSpec.precipMultiplier - 1.5) < 0.05 && sandboxSpec.antecedentSatOffsetPct === 0 ? 'is-active' : ''}`}
                    data-testid="sandbox-preset-15x"
                    onClick={() =>
                      setSandboxSpec((prev) => ({
                        ...prev,
                        precipMultiplier: 1.5,
                      }))
                    }
                  >
                    {en ? '🌧 ×1.5 Storm' : '🌧 ×1.5 强降雨'}
                  </button>
                  <button
                    type="button"
                    className={`wf-pill-btn ${Math.abs(sandboxSpec.precipMultiplier - 2.0) < 0.05 && sandboxSpec.antecedentSatOffsetPct === 10 ? 'is-active' : ''}`}
                    data-testid="sandbox-preset-20x"
                    onClick={() =>
                      setSandboxSpec((prev) => ({
                        ...prev,
                        precipMultiplier: 2.0,
                        antecedentSatOffsetPct: 10,
                      }))
                    }
                  >
                    {en ? '⛈ ×2.0 Extreme' : '⛈ ×2.0 极值暴雨'}
                  </button>
                  <button
                    type="button"
                    className={`wf-pill-btn ${sandboxSpec.antecedentSatOffsetPct === 20 && Math.abs(sandboxSpec.precipMultiplier - 1.0) < 0.05 ? 'is-active' : ''}`}
                    data-testid="sandbox-preset-sat"
                    onClick={() =>
                      setSandboxSpec((prev) => ({
                        ...prev,
                        precipMultiplier: 1.0,
                        antecedentSatOffsetPct: 20,
                      }))
                    }
                  >
                    {en ? '💧 Antecedent +20%' : '💧 前期饱和 +20%'}
                  </button>
                </div>

                <label className="wf-sandbox-row">
                  <span>
                    {en ? 'Precipitation Multiplier' : '降水强度倍率'} ·{' '}
                    <strong>×{sandboxSpec.precipMultiplier.toFixed(2)}</strong>
                  </span>
                  <input
                    type="range"
                    min={0.4}
                    max={3.0}
                    step={0.05}
                    value={sandboxSpec.precipMultiplier}
                    data-testid="sandbox-rain-slider"
                    onChange={(ev) =>
                      setSandboxSpec((prev) => ({
                        ...prev,
                        precipMultiplier: Number(ev.target.value),
                      }))
                    }
                  />
                </label>

                <label className="wf-sandbox-row">
                  <span>
                    {en ? 'Antecedent Soil Sat Offset' : '前期土壤饱和度偏置'} ·{' '}
                    <strong>
                      {sandboxSpec.antecedentSatOffsetPct >= 0 ? '+' : ''}
                      {sandboxSpec.antecedentSatOffsetPct}%
                    </strong>
                  </span>
                  <input
                    type="range"
                    min={-15}
                    max={30}
                    step={5}
                    value={sandboxSpec.antecedentSatOffsetPct}
                    data-testid="sandbox-sat-slider"
                    onChange={(ev) =>
                      setSandboxSpec((prev) => ({
                        ...prev,
                        antecedentSatOffsetPct: Number(ev.target.value),
                      }))
                    }
                  />
                </label>

                <label className="wf-sandbox-row">
                  <span>
                    {en ? 'Storm Arrival Shift' : '主雨峰到达时间平移'} ·{' '}
                    <strong>
                      {sandboxSpec.stormShiftHours >= 0 ? '+' : ''}
                      {sandboxSpec.stormShiftHours}h
                    </strong>
                  </span>
                  <input
                    type="range"
                    min={-12}
                    max={12}
                    step={1}
                    value={sandboxSpec.stormShiftHours}
                    data-testid="sandbox-shift-slider"
                    onChange={(ev) =>
                      setSandboxSpec((prev) => ({
                        ...prev,
                        stormShiftHours: Number(ev.target.value),
                      }))
                    }
                  />
                </label>

                <label className="wf-sandbox-check">
                  <input
                    type="checkbox"
                    checked={sandboxSpec.compareWithOriginal}
                    data-testid="sandbox-compare-toggle"
                    onChange={(ev) =>
                      setSandboxSpec((prev) => ({
                        ...prev,
                        compareWithOriginal: ev.target.checked,
                      }))
                    }
                  />
                  <span>
                    {en
                      ? 'Overlay 1.0× original baseline curves & I–D'
                      : '在图表与 I–D 曲线叠加 1.0× 原预报虚线对比'}
                  </span>
                </label>

                <div className="wf-sandbox-exact-box">
                  <button
                    type="button"
                    className="wf-sandbox-run-btn"
                    data-testid="sandbox-run-colm-btn"
                    disabled={running || !sandboxModified}
                    onClick={() =>
                      void executeWithConfig(config, {
                        stressSpec: sandboxSpec,
                        trigger: 'manual',
                        comparePreviousRunId: activeRunId,
                        closeSandboxMenu: true,
                      })
                    }
                  >
                    {en ? '🚀 Run Exact CoLM-rs Re-Simulation' : '🚀 提交 CoLM-rs 物理精算'}
                  </button>
                  <p className="wf-sandbox-hint">
                    {en
                      ? 'Sliders above preview instant response scaling; click to re-solve full CoLM-rs + GridRiverLakeFlow on perturbed forcing and auto-diff against current run.'
                      : '上方滑块为即时响应面快览；点击按钮将按扰动降水、土壤饱和度与雨峰平移重构强迫，重跑完整 CoLM-rs 与河湖流物理求解并自动叠加对比。'}
                  </p>
                </div>
              </div>
            )}
          </div>

          {/* Rolling Scheduler Popover */}
          <div className="wf-dropdown">
            <button
              type="button"
              className={`wf-pill-btn ${scheduleOpen || scheduleState.schedule.enabled ? 'is-active' : ''}`}
              data-testid="forecast-schedule-btn"
              onClick={() => toggleTopMenu('schedule')}
            >
              {scheduleState.schedule.enabled && scheduleState.schedule.nextRunEpochS
                ? en
                  ? `⏱ Auto · ${formatScheduleCountdown(scheduleState.schedule.nextRunEpochS, nowEpochS, true)}`
                  : `⏱ 自动起报 · ${formatScheduleCountdown(scheduleState.schedule.nextRunEpochS, nowEpochS, false)}`
                : en
                  ? '⏱ Auto Schedule'
                  : '⏱ 自动起报'}
            </button>
            {scheduleOpen && (
              <div
                className="wf-dropdown-menu wf-schedule-menu"
                data-testid="forecast-schedule-menu"
              >
                <div className="wf-dropdown-head">
                  <strong>{en ? 'Rolling Auto-Forecast' : '定时滚动起报调度'}</strong>
                  <span
                    className={`badge ${
                      scheduleState.schedule.lastStatus === 'error'
                        ? 'tone-danger'
                        : scheduleState.schedule.enabled
                          ? 'tone-accent'
                          : 'tone-ok'
                    }`}
                  >
                    {scheduleState.schedule.lastStatus ?? 'idle'}
                  </span>
                </div>
                <div className="wf-sched-form">
                  <label className="wf-sched-toggle">
                    <input
                      type="checkbox"
                      checked={schedDraft.enabled}
                      onChange={(ev) =>
                        setSchedDraft((prev) => ({ ...prev, enabled: ev.target.checked }))
                      }
                    />
                    <span>
                      {en ? 'Enable background rolling forecast' : '开启服务端后台周期滚动起报'}
                    </span>
                  </label>

                  <div className="wf-sched-grid">
                    <label className="wf-sched-row">
                      <span>{en ? 'Interval' : '滚动周期'}</span>
                      <select
                        value={schedDraft.intervalMin}
                        onChange={(ev) =>
                          setSchedDraft((prev) => ({
                            ...prev,
                            intervalMin: Number(ev.target.value),
                          }))
                        }
                      >
                        <option value={15}>15 min</option>
                        <option value={30}>30 min</option>
                        <option value={60}>{en ? '1 hour' : '1 小时'}</option>
                        <option value={180}>{en ? '3 hours' : '3 小时'}</option>
                        <option value={360}>{en ? '6 hours' : '6 小时'}</option>
                        <option value={720}>{en ? '12 hours' : '12 小时'}</option>
                        <option value={1440}>{en ? '24 hours' : '24 小时'}</option>
                      </select>
                    </label>

                    <label className="wf-sched-row">
                      <span>{en ? 'Retention' : '滚动保留'}</span>
                      <select
                        value={schedDraft.retentionRuns}
                        onChange={(ev) =>
                          setSchedDraft((prev) => ({
                            ...prev,
                            retentionRuns: Number(ev.target.value),
                          }))
                        }
                      >
                        <option value={6}>{en ? '6 runs' : '6 批'}</option>
                        <option value={12}>{en ? '12 runs' : '12 批'}</option>
                        <option value={24}>{en ? '24 runs' : '24 批'}</option>
                        <option value={48}>{en ? '48 runs' : '48 批'}</option>
                      </select>
                    </label>
                  </div>

                  <label className="wf-sched-row">
                    <span>{en ? 'Alert Threshold' : '预警推送阈值'}</span>
                    <select
                      value={schedDraft.alertMinLevel}
                      onChange={(ev) =>
                        setSchedDraft((prev) => ({
                          ...prev,
                          alertMinLevel: ev.target.value as AlertThresholdLevel,
                        }))
                      }
                    >
                      <option value="watch">{en ? 'Watch+' : '关注 (Watch)+ '}</option>
                      <option value="warning">{en ? 'Warning+' : '警戒 (Warning)+'}</option>
                      <option value="danger">{en ? 'Danger Only' : '高危 (Danger)'}</option>
                    </select>
                  </label>

                  <label className="wf-sched-row">
                    <span>{en ? 'Webhook URL (optional)' : 'Webhook 回调地址（可选）'}</span>
                    <input
                      type="url"
                      className="field-input"
                      placeholder="https://example.com/webhook"
                      value={schedDraft.webhookUrl}
                      onChange={(ev) =>
                        setSchedDraft((prev) => ({ ...prev, webhookUrl: ev.target.value }))
                      }
                    />
                  </label>

                  <div className="wf-sched-meta">
                    <div>
                      <strong>{en ? 'Bound Target:' : '绑定目标：'}</strong>
                      <span>
                        {scheduleState.schedule.job
                          ? `${scheduleState.schedule.job.siteName} · ${scheduleState.schedule.job.sourceId} (${scheduleState.schedule.job.spatialMode})`
                          : `${config.siteName} · ${config.sourceId} (${config.spatialMode})`}
                      </span>
                    </div>
                    {scheduleState.schedule.lastRunAtIso && (
                      <div>
                        <strong>{en ? 'Last Run:' : '最近起报：'}</strong>
                        <span>
                          {scheduleState.schedule.lastRunAtIso.slice(0, 16).replace('T', ' ')} UTC
                        </span>
                      </div>
                    )}
                    {scheduleState.schedule.lastError && (
                      <div className="wf-sched-error">{scheduleState.schedule.lastError}</div>
                    )}
                  </div>

                  <div className="wf-sched-actions">
                    <Button
                      variant="primary"
                      disabled={schedSaving}
                      onClick={() => void handleSaveSchedule()}
                      data-testid="schedule-save-btn"
                    >
                      {schedSaving
                        ? en
                          ? 'Saving…'
                          : '保存中…'
                        : en
                          ? '💾 Save & Bind Target'
                          : '💾 保存并绑定当前目标'}
                    </Button>
                    <Button
                      variant="ghost"
                      disabled={running}
                      onClick={() => void handleTriggerScheduleNow()}
                      data-testid="schedule-trigger-btn"
                    >
                      {en ? '⚡ Trigger Now' : '⚡ 立即触发一批'}
                    </Button>
                  </div>
                </div>
              </div>
            )}
          </div>

          {/* Persistent Alert Center Popover */}
          <div className="wf-dropdown">
            <button
              type="button"
              className={`wf-pill-btn ${
                alertsOpen || scheduleState.unreadAlertCount > 0 ? 'is-active' : ''
              }`}
              data-testid="forecast-alerts-btn"
              onClick={() => toggleTopMenu('alerts')}
            >
              <span>{en ? '🔔 Alerts' : '🔔 预警'}</span>
              {scheduleState.unreadAlertCount > 0 && (
                <span className="wf-alert-unread-badge">{scheduleState.unreadAlertCount}</span>
              )}
            </button>
            {alertsOpen && (
              <div className="wf-dropdown-menu wf-alerts-menu" data-testid="forecast-alerts-menu">
                <div className="wf-dropdown-head">
                  <strong>
                    {en
                      ? `Hazard Alerts (${scheduleState.alerts.length})`
                      : `灾害阈值预警中心 (${scheduleState.alerts.length})`}
                  </strong>
                  {scheduleState.unreadAlertCount > 0 && (
                    <button
                      type="button"
                      className="wf-btn-ghost"
                      data-testid="alerts-ack-all-btn"
                      onClick={() => void handleAckAlerts()}
                    >
                      {en ? 'Mark All Read' : '全部已读'}
                    </button>
                  )}
                </div>
                {scheduleState.alerts.length === 0 ? (
                  <p className="muted" style={{ padding: '12px 8px', fontSize: '0.8rem' }}>
                    {en
                      ? 'No hazard threshold alerts recorded yet.'
                      : '暂无触发阈值的风险预警记录。'}
                  </p>
                ) : (
                  <div className="wf-dropdown-list">
                    {scheduleState.alerts.map((al) => (
                      <button
                        key={al.id}
                        type="button"
                        className={`wf-alert-item ${al.acknowledged ? 'is-ack' : 'is-unread'}`}
                        data-testid={`alert-item-${al.id}`}
                        onClick={() => void handleInspectAlert(al)}
                      >
                        <div className="wf-history-title">
                          <strong>{al.title}</strong>
                          <span className={`badge ${riskToneClass(al.level)}`}>
                            {severityLabel(al.level, en)}
                          </span>
                        </div>
                        <p className="wf-alert-detail">{al.detail}</p>
                        {al.exposureBreaches && al.exposureBreaches.length > 0 && (
                          <div className="wf-alert-exposures">
                            {al.exposureBreaches.map((b) => (
                              <span
                                key={b.exposureId}
                                className={`wf-exposure-breach-chip is-${b.level}`}
                                data-testid="alert-exposure-chip"
                              >
                                📍 {b.name}
                                {b.leadHours != null ? ` · T+${b.leadHours}h` : ''} ·{' '}
                                {en ? b.reasonEn : b.reasonZh}
                              </span>
                            ))}
                          </div>
                        )}
                        <div className="wf-history-sub">
                          <span>{al.sourceLabel}</span>
                          <span>{al.createdAtIso.slice(0, 16).replace('T', ' ')}</span>
                          {al.webhookAttempted && (
                            <span
                              className={`wf-webhook-pill ${
                                al.webhookDelivered ? 'is-ok' : 'is-err'
                              }`}
                            >
                              {al.webhookDelivered ? 'Webhook ✓' : 'Webhook ✕'}
                            </span>
                          )}
                          <span>{en ? 'Open Batch →' : '查看批次 →'}</span>
                        </div>
                      </button>
                    ))}
                  </div>
                )}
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
              onClick={() => toggleTopMenu('export')}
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
                  rawdataAvailable={webBackend?.rawdataAvailable}
                  rawdataDir={webBackend?.rawdataDir ?? null}
                />
              ) : !effectiveReport ? (
                <div className="wf-risk-empty">
                  <Card
                    title={en ? 'No Active Simulation Yet' : '尚未生成本次预报结果'}
                    description={
                      en
                        ? 'Configure model, station/watershed and horizon, or click Launch Forecast to run CoLM-rs + native GridRiverLakeFlow.'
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
                        <strong>{effectiveReport.site_name}</strong>
                        <div className="muted" style={{ fontSize: '0.76rem' }}>
                          {effectiveReport.source_label} · T₀{' '}
                          {effectiveReport.summary.t0_time.slice(5, 16).replace('T', ' ')}
                          {sandboxModified
                            ? en
                              ? ` · Stress ×${sandboxSpec.precipMultiplier.toFixed(2)}`
                              : ` · 情景 ×${sandboxSpec.precipMultiplier.toFixed(2)}`
                            : ''}
                        </div>
                      </div>
                      <span className={`badge ${riskToneClass(overallRisk)}`}>
                        {severityLabel(overallRisk, en)}
                      </span>
                    </div>
                    <div className="wf-risk-kpi-row">
                      <div>
                        <span>{en ? 'Cum Precip' : '累计降水'}</span>
                        <strong>
                          {effectiveReport.summary.forecast_precip_total_mm.toFixed(1)} mm
                        </strong>
                      </div>
                      <div>
                        <span>{en ? 'Peak Runoff' : '峰值产流'}</span>
                        <strong>
                          {(effectiveReport.summary.colm_runoff_peak_mm_h ?? 0).toFixed(2)} mm/h
                        </strong>
                      </div>
                      {effectiveReport.summary.hydro_coupled && (
                        <>
                          <div>
                            <span>{en ? 'Routed Peak Q' : '汇流洪峰 Q'}</span>
                            <strong>
                              {formatDischargeM3s(
                                effectiveReport.summary.routed_discharge_peak_m3s ?? 0,
                              )}{' '}
                              m³/s
                            </strong>
                          </div>
                          <div>
                            <span>{en ? 'Min FoS' : '最小稳定系数'}</span>
                            <strong>
                              {effectiveReport.summary.min_slope_fos != null
                                ? effectiveReport.summary.min_slope_fos.toFixed(2)
                                : '—'}
                            </strong>
                          </div>
                        </>
                      )}
                    </div>
                  </div>

                  {/* Full-Chain T0 Init Provenance + 6-Sub-Hazard Chain */}
                  {effectiveReport.disaster_chain && (
                    <div
                      className="wf-risk-summary-card wf-chain-panel"
                      data-testid="risk-disaster-chain-panel"
                    >
                      <div className="wf-chain-head">
                        <strong>
                          {en
                            ? 'Full-Chain T₀ Initialization & Multi-Hazard Cascade'
                            : '全链条 T₀ 初值溯源与六亚型致灾链'}
                        </strong>
                        <span className="forecast-badge tone-accent">
                          {effectiveReport.disaster_chain.init_diagnostics.init_mode} ·{' '}
                          {effectiveReport.disaster_chain.init_diagnostics.matched_warm_cells}/
                          {effectiveReport.disaster_chain.init_diagnostics.total_active_cells}{' '}
                          {en ? 'warm' : '暖启动'}
                        </span>
                      </div>
                      <div className="wf-chain-pills">
                        <span
                          className={`wf-chain-pill ${effectiveReport.disaster_chain.init_diagnostics.assimilated_4layer_soil ? 'is-on' : ''}`}
                        >
                          {effectiveReport.disaster_chain.init_diagnostics.assimilated_4layer_soil
                            ? en
                              ? '✓ 4L NWP Soil'
                              : '✓ 4层土壤同化'
                            : en
                              ? 'Clim Soil'
                              : '默认土壤'}
                        </span>
                        <span
                          className={`wf-chain-pill ${effectiveReport.disaster_chain.init_diagnostics.hydrated_hydraulic_equilibrium ? 'is-on' : ''}`}
                        >
                          {effectiveReport.disaster_chain.init_diagnostics
                            .hydrated_hydraulic_equilibrium
                            ? en
                              ? '✓ Hydro Eq (wa/zwt/smp)'
                              : '✓ 水力学平衡(wa/zwt)'
                            : en
                              ? 'Spin-up Eq'
                              : '平衡态初始化'}
                        </span>
                        <span className="wf-chain-pill">
                          {en ? 'Outlets' : '独立口门'}:{' '}
                          {effectiveReport.disaster_chain.multi_outlet_count}
                        </span>
                        <span className="wf-chain-pill">
                          {en ? 'Max Depth' : '最大洪泛'}:{' '}
                          {effectiveReport.disaster_chain.max_inundation_depth_m.toFixed(2)}m
                        </span>
                        <span className="wf-chain-pill">
                          PAW {Math.round(effectiveReport.disaster_chain.min_paw_fraction * 100)}%
                        </span>
                      </div>
                      <div className="wf-subhazard-grid">
                        {effectiveReport.disaster_chain.sub_hazards.map((sh) => {
                          const targetLayer: SpatialLayerId =
                            sh.id === 'flash_flood' || sh.id === 'urban_waterlogging'
                              ? 'flash_flood'
                              : sh.id === 'river_flood'
                                ? effectiveReport.summary.hydro_coupled
                                  ? 'inundation'
                                  : 'runoff'
                                : sh.id === 'landslide'
                                  ? effectiveReport.summary.hydro_coupled
                                    ? 'fos'
                                    : 'soil_sat'
                                  : sh.id === 'snowmelt'
                                    ? 'snow'
                                    : 'soil_sat';
                          return (
                            <button
                              key={sh.id}
                              type="button"
                              className="wf-subhazard-item"
                              onClick={() => setActiveLayer(targetLayer)}
                              title={sh.summary}
                            >
                              <div className="wf-subhazard-row">
                                <span>{sh.title}</span>
                                <span
                                  className={`badge ${riskToneClass((sh.level as RiskLevel) || 'normal')}`}
                                >
                                  {Math.round(sh.score)}
                                </span>
                              </div>
                              <div className="wf-subhazard-metric">
                                {sh.physical_metric_label}:{' '}
                                <strong>{sh.physical_metric_value.toFixed(2)}</strong>
                              </div>
                            </button>
                          );
                        })}
                      </div>
                      {effectiveReport.disaster_chain.coupled_cascades.length > 0 && (
                        <div className="wf-cascade-list">
                          {effectiveReport.disaster_chain.coupled_cascades.map((c, idx) => (
                            <div key={idx} className="wf-cascade-item">
                              ⛓ {c}
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}

                  {/* Nonlinear Hydrological Ensemble Propagation */}
                  {effectiveReport.hydro_ensemble &&
                    (() => {
                      const he = effectiveReport.hydro_ensemble;
                      const propBadge = formatHydroPropagationBadge(he.propagation_mode, en);
                      const qSpan = he.peak_discharge_quantiles_m3s;
                      const fosSpan = he.min_fos_quantiles;
                      return (
                        <div
                          className="wf-risk-summary-card wf-hydro-ens-panel"
                          data-testid="risk-hydro-ensemble-panel"
                        >
                          <div className="wf-chain-head">
                            <span className="wf-risk-section-title" style={{ marginTop: 0 }}>
                              {en
                                ? 'Nonlinear Hydro Ensemble Spread'
                                : '集合水文非线性传播与洪峰离散'}
                            </span>
                            <span className={`badge ${propBadge.tone}`}>{propBadge.label}</span>
                          </div>
                          <div className="wf-hydro-ens-kpis">
                            <div className="wf-hydro-ens-kpi">
                              <span className="wf-hydro-ens-kpi-label">
                                {en ? 'P(≥ Warning)' : '超预警概率 P(≥预警)'}
                              </span>
                              <strong className="wf-hydro-ens-kpi-val">
                                {he.prob_warning_or_higher_pct.toFixed(0)}%
                              </strong>
                            </div>
                            <div className="wf-hydro-ens-kpi">
                              <span className="wf-hydro-ens-kpi-label">
                                {en ? 'P(Danger)' : '高危警报概率 P(警报)'}
                              </span>
                              <strong className="wf-hydro-ens-kpi-val">
                                {he.prob_danger_pct.toFixed(0)}%
                              </strong>
                            </div>
                            <div className="wf-hydro-ens-kpi">
                              <span className="wf-hydro-ens-kpi-label">
                                {en ? 'Peak Q P10–P90' : '洪峰流量 P10–P90'}
                              </span>
                              <strong className="wf-hydro-ens-kpi-val">
                                {qSpan
                                  ? `${formatDischargeM3s(qSpan[0])}–${formatDischargeM3s(qSpan[2])} m³/s`
                                  : '—'}
                              </strong>
                              {qSpan && (
                                <span className="wf-hydro-ens-kpi-sub">
                                  P50: {formatDischargeM3s(qSpan[1])} m³/s
                                </span>
                              )}
                            </div>
                            <div className="wf-hydro-ens-kpi">
                              <span className="wf-hydro-ens-kpi-label">
                                {en ? 'Min FoS P10–P90' : '边坡 FoS P10–P90'}
                              </span>
                              <strong className="wf-hydro-ens-kpi-val">
                                {fosSpan
                                  ? `${fosSpan[0].toFixed(2)}–${fosSpan[2].toFixed(2)}`
                                  : '—'}
                              </strong>
                              {fosSpan && (
                                <span className="wf-hydro-ens-kpi-sub">
                                  P50: {fosSpan[1].toFixed(2)}
                                </span>
                              )}
                            </div>
                          </div>
                          <table
                            className="wf-hydro-ens-table"
                            data-testid="risk-hydro-ensemble-members"
                          >
                            <thead>
                              <tr>
                                <th>{en ? 'Member' : '物理成员'}</th>
                                <th>{en ? 'Rain' : '降水'}</th>
                                <th>{en ? 'Peak R / Q' : '峰值 R / Q'}</th>
                                <th>{en ? 'Risk' : '等级'}</th>
                              </tr>
                            </thead>
                            <tbody>
                              {he.members.map((m) => (
                                <tr key={m.member_id}>
                                  <td>
                                    <div className="wf-hydro-ens-member-name">
                                      {formatEnsembleMemberLabel(m.member_id, en)}
                                    </div>
                                    <div className="wf-hydro-ens-member-w">
                                      {Math.round(m.weight * 100)}%
                                    </div>
                                  </td>
                                  <td className="forecast-mono">
                                    {m.forecast_precip_total_mm.toFixed(1)}mm
                                  </td>
                                  <td className="forecast-mono">
                                    {m.peak_discharge_m3s != null
                                      ? `${formatDischargeM3s(m.peak_discharge_m3s)} m³/s`
                                      : `${m.peak_runoff_mm_h.toFixed(2)} mm/h`}
                                  </td>
                                  <td>
                                    <span
                                      className={`badge ${riskToneClass((m.overall_risk_level as RiskLevel) || 'normal')}`}
                                    >
                                      {severityLabel(m.overall_risk_level as RiskLevel, en)}{' '}
                                      {Math.round(m.overall_risk_score)}
                                    </span>
                                  </td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                          {!spotExpanded && (
                            <button
                              type="button"
                              className="wf-hydro-ens-open-btn"
                              onClick={() => setSpotExpanded(true)}
                            >
                              {en
                                ? 'Open P10–P90 Hydro Plume Drawer ▸'
                                : '展开底栏查看集合洪峰包络曲线 ▸'}
                            </button>
                          )}
                        </div>
                      );
                    })()}

                  {/* Multi-Estuary Outlets Ranked List */}
                  {effectiveReport.regional?.outlets &&
                    effectiveReport.regional.outlets.length > 0 && (
                      <div className="wf-risk-summary-card" data-testid="risk-multi-outlets-panel">
                        <div className="wf-risk-section-title" style={{ marginTop: 0 }}>
                          {en
                            ? `Coastal & River Outlets (${effectiveReport.regional.outlets.length})`
                            : `独立入海口门 / 控制断面 (${effectiveReport.regional.outlets.length})`}
                        </div>
                        <div className="wf-outlet-list">
                          {effectiveReport.regional.outlets.slice(0, 6).map((o) => {
                            const matched = effectiveReport.regional?.cells.find(
                              (c) => c.iy === o.iy && c.ix === o.ix,
                            );
                            return (
                              <button
                                key={`ro-${o.rank}-${o.iy}-${o.ix}`}
                                type="button"
                                className="wf-outlet-row"
                                onClick={() => {
                                  if (matched) {
                                    setSelectedCell(matched);
                                    setSpotExpanded(true);
                                    setActiveLayer('inundation');
                                  }
                                }}
                              >
                                <span className="wf-outlet-rank">O{o.rank}</span>
                                <span className="wf-outlet-name">{o.basin_name}</span>
                                <span className="wf-outlet-metrics">
                                  {formatDischargeM3s(o.peak_discharge_m3s)} m³/s ·{' '}
                                  {o.peak_flood_depth_m.toFixed(2)}m
                                </span>
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    )}

                  {/* 4 Secondary Hazard Cards -> Clicking switches active Windy Map Layer */}
                  <div className="wf-risk-section-title">
                    {en
                      ? 'Secondary Hazards (click to switch layer)'
                      : '四大次生灾害评估（点击切换空间图层）'}
                  </div>
                  <div className="wf-hazard-grid">
                    {effectiveReport.hazards.map((hz) => {
                      const targetLayer = defaultLayerForHazard(
                        hz.id,
                        Boolean(effectiveReport.summary.hydro_coupled),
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
                  {effectiveReport.risk_windows.length > 0 && (
                    <>
                      <div className="wf-risk-section-title">
                        {en ? 'High-Risk Time Windows' : '高风险时段窗口（点击跳转时间轴）'}
                      </div>
                      <div className="wf-window-pills">
                        {effectiveReport.risk_windows.slice(0, 6).map((win, idx) => (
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

                  {/* Exposed Assets Inventory & Risk Arrival Lead-Time */}
                  <div className="wf-exposure-section" data-testid="exposure-impact-section">
                    <div className="wf-exposure-head">
                      <span className="wf-risk-section-title" style={{ margin: 0 }}>
                        {en
                          ? `Exposed Assets Impact (${exposureAssessments.length})`
                          : `🏘 重点承灾点暴露研判（${exposureAssessments.length} 处）`}
                      </span>
                      <div className="wf-exposure-actions">
                        <button
                          type="button"
                          className={`wf-pill-btn ${exposurePinMode ? 'is-active' : ''}`}
                          data-testid="left-pin-exposure-btn"
                          onClick={handleToggleExposurePinMode}
                        >
                          {en ? '📍 Drop Pin' : '📍 地图取点'}
                        </button>
                        <button
                          type="button"
                          className="wf-pill-btn"
                          data-testid="seed-basin-exposures-btn"
                          onClick={() => {
                            const seeded = buildDefaultBasinExposures(effectiveReport, en);
                            persistExposures(seeded);
                            if (seeded[0]) setSelectedExposureId(seeded[0].id);
                          }}
                        >
                          {en ? '⚡ Smart Seed' : '⚡ 智能布点'}
                        </button>
                        {exposureAssessments.length > 0 && (
                          <>
                            <button
                              type="button"
                              className="wf-pill-btn"
                              data-testid="export-exposures-csv-btn"
                              onClick={() =>
                                void exportForecastText({
                                  suggestedName: `${effectiveReport.site_name}_exposures_impact.csv`,
                                  content: formatExposuresCsv(exposureAssessments),
                                  mimeType: 'text/csv;charset=utf-8',
                                  title: en
                                    ? 'Export Exposed Assets Impact CSV'
                                    : '导出重点承灾点暴露影响与到达时刻表 CSV',
                                })
                              }
                            >
                              {en ? '⬇ CSV' : '⬇ CSV'}
                            </button>
                            <button
                              type="button"
                              className="wf-btn-ghost"
                              data-testid="clear-exposures-btn"
                              onClick={() => {
                                persistExposures([]);
                                setSelectedExposureId(null);
                              }}
                            >
                              {en ? 'Clear' : '清空'}
                            </button>
                          </>
                        )}
                      </div>
                    </div>

                    {exposureDraft && (
                      <form
                        className="wf-exposure-draft"
                        data-testid="exposure-draft-form"
                        onSubmit={(ev) => {
                          ev.preventDefault();
                          const meta = exposureCategoryMeta(exposureDraft.category, en);
                          const created: ForecastExposurePoint = {
                            id: `exp_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
                            name:
                              exposureDraft.name.trim() ||
                              `${meta.label} (${exposureDraft.lat.toFixed(2)}, ${exposureDraft.lon.toFixed(2)})`,
                            category: exposureDraft.category,
                            lat: exposureDraft.lat,
                            lon: exposureDraft.lon,
                            population: Math.max(0, Math.round(exposureDraft.population)),
                            warnDischargeM3s: Math.max(1, exposureDraft.warnDischargeM3s),
                            warnFos: exposureDraft.warnFos,
                            warnPrecipMmH: Math.max(1, exposureDraft.warnPrecipMmH),
                            note: exposureDraft.note.trim() || undefined,
                          };
                          persistExposures([created, ...exposures]);
                          setSelectedExposureId(created.id);
                          setExposureDraft(null);
                        }}
                      >
                        <div className="wf-exposure-draft-coords">
                          📍 {exposureDraft.lat.toFixed(4)}°N, {exposureDraft.lon.toFixed(4)}°E
                        </div>
                        <div className="wf-exposure-draft-grid">
                          <input
                            type="text"
                            placeholder={
                              en
                                ? 'Asset name (e.g. Xishan Town)'
                                : '承灾点名称（如 溪山镇/下游大桥）'
                            }
                            value={exposureDraft.name}
                            onChange={(ev) =>
                              setExposureDraft((d) => (d ? { ...d, name: ev.target.value } : d))
                            }
                          />
                          <select
                            value={exposureDraft.category}
                            onChange={(ev) => {
                              const cat = ev.target.value as ExposureCategory;
                              const meta = exposureCategoryMeta(cat, en);
                              setExposureDraft((d) =>
                                d
                                  ? {
                                      ...d,
                                      category: cat,
                                      warnDischargeM3s: meta.defaultWarnQ,
                                      warnFos: meta.defaultWarnFos,
                                      warnPrecipMmH: meta.defaultWarnP,
                                    }
                                  : d,
                              );
                            }}
                          >
                            <option value="settlement">{en ? '🏘 Settlement' : '🏘 重点村镇'}</option>
                            <option value="reservoir">{en ? '💧 Reservoir' : '💧 水库大坝'}</option>
                            <option value="bridge">{en ? '🌉 Bridge/Road' : '🌉 桥梁干线'}</option>
                            <option value="school">
                              {en ? '🏫 School/Clinic' : '🏫 学校医院'}
                            </option>
                            <option value="hydropower">
                              {en ? '⚡ Hydro/Levee' : '⚡ 电站堤防'}
                            </option>
                          </select>
                          <label>
                            <span>{en ? 'Warn Q (m³/s)' : '警戒流量 Q (m³/s)'}</span>
                            <input
                              type="number"
                              min={1}
                              value={exposureDraft.warnDischargeM3s}
                              onChange={(ev) =>
                                setExposureDraft((d) =>
                                  d
                                    ? {
                                        ...d,
                                        warnDischargeM3s: Number(ev.target.value) || 100,
                                      }
                                    : d,
                                )
                              }
                            />
                          </label>
                          <label>
                            <span>{en ? 'Warn FoS' : '临界边坡 FoS'}</span>
                            <input
                              type="number"
                              min={0.8}
                              max={2.0}
                              step={0.05}
                              value={exposureDraft.warnFos}
                              onChange={(ev) =>
                                setExposureDraft((d) =>
                                  d ? { ...d, warnFos: Number(ev.target.value) || 1.35 } : d,
                                )
                              }
                            />
                          </label>
                          <label>
                            <span>{en ? 'Warn Rain (mm/h)' : '强雨阈值 (mm/h)'}</span>
                            <input
                              type="number"
                              min={1}
                              value={exposureDraft.warnPrecipMmH}
                              onChange={(ev) =>
                                setExposureDraft((d) =>
                                  d ? { ...d, warnPrecipMmH: Number(ev.target.value) || 15 } : d,
                                )
                              }
                            />
                          </label>
                          <label>
                            <span>{en ? 'Pop.' : '涉险人口'}</span>
                            <input
                              type="number"
                              min={0}
                              value={exposureDraft.population}
                              onChange={(ev) =>
                                setExposureDraft((d) =>
                                  d ? { ...d, population: Number(ev.target.value) || 0 } : d,
                                )
                              }
                            />
                          </label>
                        </div>
                        <div className="wf-exposure-draft-btns">
                          <Button type="submit" variant="primary">
                            {en ? '✓ Save Asset' : '✓ 保存承灾点'}
                          </Button>
                          <Button
                            type="button"
                            variant="ghost"
                            onClick={() => setExposureDraft(null)}
                          >
                            {en ? 'Cancel' : '取消'}
                          </Button>
                        </div>
                      </form>
                    )}

                    {exposureAssessments.length === 0 ? (
                      <p className="muted" style={{ fontSize: '0.76rem', margin: '4px 0 0' }}>
                        {en
                          ? 'Click "Drop Pin" to mark a settlement/bridge on the map or "Smart Seed" to auto-generate key basin targets and compute risk arrival T+h.'
                          : '点击「地图取点」在流域内标注村镇/水库/桥梁，或点「智能布点」自动识别关键承灾目标并计算风险到达时刻 T+h。'}
                      </p>
                    ) : (
                      <div className="wf-exposure-list">
                        {exposureAssessments.map((item) => {
                          const meta = exposureCategoryMeta(item.exposure.category, en);
                          const isSel = item.exposure.id === selectedExposureId;
                          return (
                            <div
                              key={item.exposure.id}
                              className={`wf-exposure-card ${isSel ? 'is-selected' : ''}`}
                              data-testid={`exposure-row-${item.exposure.id}`}
                              onClick={() => {
                                setSelectedExposureId(item.exposure.id);
                                if (item.nearestCell) {
                                  setSelectedCell(item.nearestCell);
                                  setAdhocPoint(null);
                                  setSpotExpanded(true);
                                }
                                const jumpIso = item.firstExceedIso ?? item.peakTimeIso;
                                if (jumpIso) jumpToIso(jumpIso);
                              }}
                            >
                              <div className="wf-exposure-card-top">
                                <strong>
                                  {meta.icon} {item.exposure.name}
                                </strong>
                                <div className="wf-exposure-card-right">
                                  <span className={`badge ${riskToneClass(item.peakLevel)}`}>
                                    {severityLabel(item.peakLevel, en)}
                                  </span>
                                  <button
                                    type="button"
                                    className="wf-history-del"
                                    data-testid={`delete-exposure-${item.exposure.id}`}
                                    title={en ? 'Delete asset' : '删除承灾点'}
                                    onClick={(ev) => {
                                      ev.stopPropagation();
                                      persistExposures(
                                        exposures.filter((e) => e.id !== item.exposure.id),
                                      );
                                      if (selectedExposureId === item.exposure.id) {
                                        setSelectedExposureId(null);
                                      }
                                    }}
                                  >
                                    ✕
                                  </button>
                                </div>
                              </div>
                              <div className="wf-exposure-arrival">
                                {en ? item.arrivalSummaryEn : item.arrivalSummaryZh}
                              </div>
                              <div className="wf-exposure-metrics">
                                {item.peakDischargeM3s != null && (
                                  <span>Qmax {item.peakDischargeM3s.toFixed(1)} m³/s</span>
                                )}
                                {item.minSlopeFos != null && (
                                  <span>min FoS {item.minSlopeFos.toFixed(2)}</span>
                                )}
                                <span>P1h {item.peakPrecip1hMmH.toFixed(1)} mm/h</span>
                                <span>Sat {item.peakSoilSatPct.toFixed(0)}%</span>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  {/* Regional Hotspot Grid Ranking -> Clicking selects grid cell on Map & opens Spot Drawer */}
                  {sortedHotspots.length > 0 && (
                    <>
                      <div className="wf-risk-section-title">
                        {en
                          ? `Top Regional Cells (${effectiveReport.regional?.active_cells ?? 0} total)`
                          : `高风险仿真网格排行（共 ${effectiveReport.regional?.active_cells ?? 0} 格，点击定位详情）`}
                      </div>
                      <div className="wf-hotspot-list">
                        {sortedHotspots.map((cell) => {
                          const isSel =
                            effectiveSelectedCell?.iy === cell.iy &&
                            effectiveSelectedCell?.ix === cell.ix;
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
                                    ? `Q ${formatDischargeM3s(cell.routed_discharge_peak_m3s)} m³/s`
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
            report={effectiveReport}
            activeLayer={activeLayer}
            valueMode={valueMode}
            activeHourIdx={activeHourIdx}
            playing={playing}
            selectedCellKey={
              effectiveSelectedCell
                ? `${effectiveSelectedCell.iy},${effectiveSelectedCell.ix}`
                : null
            }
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
            compareReport={effectiveCompareReport}
            compareLabel={compareLabel}
            compareAlignMode={compareAlignMode}
            compareIsSandboxBaseline={sandboxBaselineActive}
            onClearCompare={() => {
              if (compareRun) {
                setCompareRunId(null);
              } else if (sandboxBaselineActive) {
                setSandboxSpec((prev) => ({ ...prev, compareWithOriginal: false }));
              }
            }}
            sandboxSpec={sandboxSpec}
            onResetSandbox={() => setSandboxSpec(DEFAULT_STORM_SANDBOX)}
            exposures={exposureAssessments}
            selectedExposureId={selectedExposureId}
            exposurePinMode={exposurePinMode}
            onToggleExposurePinMode={handleToggleExposurePinMode}
            onPickExposureLocation={handlePickExposureLocation}
            onSelectExposure={(id) => {
              setSelectedExposureId(id);
              const hit = exposureAssessments.find((a) => a.exposure.id === id);
              const jumpIso = hit?.firstExceedIso ?? hit?.peakTimeIso;
              if (jumpIso) jumpToIso(jumpIso);
              setLeftDrawerOpen(true);
              setLeftTab('risk');
            }}
            transectMode={transectMode}
            transectDraftStart={transectDraftStart}
            transectEndpoints={transectEndpoints}
            hoveredTransectStation={hoveredTransectStation}
            onToggleTransectMode={handleToggleTransectMode}
            onPickTransectPoint={handlePickTransectPoint}
            onApplyAutoTransect={handleApplyAutoTransect}
            onClearTransect={handleClearTransect}
          />

          {effectiveReport && (
            <ForecastSpotDrawer
              en={en}
              theme={forecastTheme}
              report={effectiveReport}
              selectedCell={effectiveSelectedCell}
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
              compareReport={effectiveCompareReport}
              compareLabel={compareLabel}
              compareAlignMode={compareAlignMode}
              activeLayer={activeLayer}
              valueMode={valueMode}
              transectProfile={transectProfile}
              hoveredTransectIdx={hoveredTransectIdx}
              onHoverTransectIdx={setHoveredTransectIdx}
              onRequestAutoTransect={handleApplyAutoTransect}
              onStartDrawTransect={() => {
                setTransectDraftStart(null);
                setTransectMode(true);
              }}
              onClearTransect={handleClearTransect}
              savedObservations={savedObservations}
              onSaveObservation={handleSaveObservation}
              onDeleteObservation={handleDeleteObservation}
              onVerificationChange={setActiveVerification}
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
                  void fetchForecastScheduleState().then((sched) => {
                    setScheduleState(sched);
                    syncSchedDraftFrom(sched.schedule);
                  });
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
      {fullReportOpen && effectiveReport && (
        <div className="wf-modal-backdrop" role="dialog" aria-modal="true">
          <div className="wf-modal-sheet">
            <div className="wf-modal-bar">
              <strong>
                {effectiveReport.site_name} ·{' '}
                {en ? 'Full Forecast Diagnostic Report' : '完整预报诊断看板'}
              </strong>
              <Button variant="ghost" onClick={() => setFullReportOpen(false)}>
                {en ? '✕ Back to Map Workbench' : '✕ 返回 Windy 地图工作台'}
              </Button>
            </div>
            <div className="wf-modal-scroll">
              <ForecastDashboard
                en={en}
                theme={forecastTheme}
                report={effectiveReport}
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
