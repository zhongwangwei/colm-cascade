import { useEffect, useState } from 'react';
import { Button } from '../../components/ui';
import { useApp } from '../../lib/app-state';
import { hasBackend, invoke } from '../../lib/ipc';
import { errorText } from '../../lib/utils';
import ForecastDashboard from './ForecastDashboard';
import ForecastStage from './ForecastStage';
import ForecastWizard, { type WizardStep } from './ForecastWizard';
import {
  DEFAULT_FORECAST_CONFIG,
  FORECAST_SOURCES,
  buildForecastModelCatalog,
  estimateRegionalMesh,
  expectedForcingPath,
  loadSavedForecastRuns,
  parseImportedForecastReport,
  removeSavedForecastRun,
  restoreConfigFromSavedRun,
  saveForecastRun,
  validateForecastTarget,
  validateRegionalBounds,
  type ForecastConfigState,
  type ForecastReport,
  type SavedForecastRun,
} from './forecast-model';

export default function ForecastFlow({ onBackToSelect }: { onBackToSelect: () => void }) {
  const { state, update } = useApp();
  const en = state.language === 'en';

  const [view, setView] = useState<'wizard' | 'dashboard'>('wizard');
  const [forecastTheme, setForecastTheme] = useState<'dark' | 'light'>('dark');
  const [railOpen, setRailOpen] = useState(true);
  const [step, setStep] = useState<WizardStep>(1);
  const [config, setConfig] = useState<ForecastConfigState>(() => {
    const catalog = buildForecastModelCatalog(state.versions, state.version);
    const active = catalog.find((item) => item.enabled) ?? catalog[0];
    return {
      ...DEFAULT_FORECAST_CONFIG,
      modelKey: active.key,
    };
  });

  const [savedRuns, setSavedRuns] = useState<SavedForecastRun[]>(() =>
    typeof window !== 'undefined' ? loadSavedForecastRuns() : [],
  );
  const [report, setReport] = useState<ForecastReport | null>(null);
  const [running, setRunning] = useState(false);
  const [progressStage, setProgressStage] = useState(0);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [watershedClickMode, setWatershedClickMode] = useState<'recenter' | 'append'>('recenter');

  useEffect(() => {
    if (!running) {
      setProgressStage(0);
      return;
    }
    const t1 = window.setTimeout(() => setProgressStage(1), 650);
    const t2 = window.setTimeout(() => setProgressStage(2), 1450);
    const t3 = window.setTimeout(() => setProgressStage(3), 2400);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      window.clearTimeout(t3);
    };
  }, [running]);

  const catalog = buildForecastModelCatalog(state.versions, state.version);
  const selectedModel = catalog.find((m) => m.key === config.modelKey) ?? catalog[0];
  const selectedSource =
    FORECAST_SOURCES.find((src) => src.id === config.sourceId) ?? FORECAST_SOURCES[0];

  const handlePatchConfig = (patch: Partial<ForecastConfigState>) => {
    setConfig((prev) => ({ ...prev, ...patch }));
  };

  const handleLaunchForecast = async () => {
    setErrorMsg(null);
    const isRegional = config.spatialMode === 'bbox' || config.spatialMode === 'watershed';
    const regCheck = validateRegionalBounds(config, en);
    if (!regCheck.ok) {
      setErrorMsg(regCheck.error);
      return;
    }

    const s = Number.parseFloat(config.bboxSouth);
    const w = Number.parseFloat(config.bboxWest);
    const n = Number.parseFloat(config.bboxNorth);
    const e = Number.parseFloat(config.bboxEast);

    const targetLat = isRegional ? (0.5 * (s + n)).toFixed(3) : config.latitude;
    const targetLon = isRegional ? (0.5 * (w + e)).toFixed(3) : config.longitude;

    const validation = validateForecastTarget(config.siteName, targetLat, targetLon, en);
    if (!validation.ok) {
      setErrorMsg(validation.error);
      return;
    }

    if (!hasBackend()) {
      setErrorMsg(
        en
          ? 'Please execute live forecast NetCDF generation inside the CoLM Disaster desktop application window.'
          : '请在 CoLM Disaster 桌面软件窗口内点击起报，以便调用纯 Rust 内核写入本地 NetCDF 强迫并生成诊断。',
      );
      return;
    }

    setRunning(true);
    setProgressStage(0);
    const timer = window.setInterval(() => {
      setProgressStage((prev) => (prev < 3 ? prev + 1 : prev));
    }, 900);
    const dst = expectedForcingPath({
      ...config,
      siteName: validation.siteName,
    });

    try {
      const physicsOverrides = selectedModel.raw?.overlay.physics;
      const meshEst = estimateRegionalMesh(config);
      const nextReport = await invoke<ForecastReport>('run_forecast_analysis', {
        dst,
        siteName: validation.siteName,
        latitude: validation.lat,
        longitude: validation.lon,
        pastDays: config.pastDays,
        forecastDays: config.forecastDays,
        sourceId: selectedSource.id,
        sourceLabel: en ? selectedSource.nameEn : selectedSource.nameZh,
        landtype: config.landtype,
        initMode: config.initMode,
        restartPath:
          config.initMode === 'warm_restart' && config.restartPath.trim()
            ? config.restartPath.trim()
            : undefined,
        physicsOverrides:
          physicsOverrides && Object.keys(physicsOverrides).length > 0
            ? physicsOverrides
            : undefined,
        spatialMode: config.spatialMode,
        bbox: isRegional ? [s, w, n, e] : undefined,
        polygon: config.spatialMode === 'watershed' ? config.watershedPolygon : undefined,
        gridStepDeg: isRegional ? (meshEst?.stepDeg ?? 0.25) : undefined,
        hydroCoupled: selectedModel.kind === 'coupled',
      });

      const runEntry: SavedForecastRun = {
        runId: `${nextReport.site_name}-${nextReport.generated_at_iso}`,
        createdAtIso: nextReport.generated_at_iso,
        modelName: selectedModel.name,
        initMode: config.initMode,
        hazardsFocus: config.hazardsFocus,
        report: nextReport,
      };
      const updatedHistory = saveForecastRun(runEntry);
      setSavedRuns(updatedHistory);
      setReport(nextReport);
      setView('dashboard');
    } catch (err) {
      setErrorMsg(
        en ? `Forecast pipeline failed: ${errorText(err)}` : `起报执行失败：${errorText(err)}`,
      );
    } finally {
      window.clearInterval(timer);
      setRunning(false);
    }
  };

  const handleOpenSavedRun = (run: SavedForecastRun) => {
    setReport(run.report);
    setConfig((prev) => restoreConfigFromSavedRun(prev, run));
    setView('dashboard');
  };

  const handleDeleteRun = (runId: string) => {
    const next = removeSavedForecastRun(runId);
    setSavedRuns(next);
  };

  const handleImportReportJson = (rawText: string) => {
    const runEntry = parseImportedForecastReport(rawText, en);
    const updated = saveForecastRun(runEntry);
    setSavedRuns(updated);
    handleOpenSavedRun(runEntry);
  };

  const activeDashboard = view === 'dashboard' && report !== null;
  const showRail = !activeDashboard || railOpen;

  return (
    <div className="forecast-shell" data-forecast-theme={forecastTheme}>
      <header className="forecast-topbar">
        <div className="forecast-brand-group">
          <div className="forecast-brand-badge">
            <img src="assets/colm-icon.png" alt="" />
            <span>CoLM Disaster</span>
          </div>
          <span className="forecast-mode-pill">
            <span className={`forecast-pulse-dot ${running ? 'is-running' : ''}`} />
            {en ? 'Real-Time Forecast' : '实时灾害预报'}
          </span>
          <div className="forecast-context-chips">
            <span className="forecast-chip">
              {en ? 'Model:' : '模型:'} <strong>{selectedModel.name}</strong>
            </span>
            <span className="forecast-chip">
              {en ? 'Driver:' : '驱动:'}{' '}
              <strong>{en ? selectedSource.nameEn : selectedSource.nameZh}</strong>
            </span>
            <span className="forecast-chip">
              {en ? 'Target:' : '目标:'}{' '}
              <strong>
                {config.spatialMode === 'point'
                  ? `${config.siteName} (${config.latitude}°, ${config.longitude}°)`
                  : config.spatialMode === 'bbox'
                    ? `${config.siteName} · [${config.bboxSouth}..${config.bboxNorth}°N, ${config.bboxWest}..${config.bboxEast}°E]`
                    : `${config.siteName} · ${en ? 'Catchment' : '流域多边形'} (${config.watershedPolygon.length} pts)`}
              </strong>
            </span>
            {report && (
              <span className="forecast-chip">
                T₀: <strong>{report.summary.t0_time}</strong>
              </span>
            )}
          </div>
        </div>

        <div className="forecast-topbar-actions">
          <Button variant="ghost" onClick={() => update({ language: en ? 'zh' : 'en' })}>
            {en ? '中文' : 'EN'}
          </Button>
          <Button
            variant="ghost"
            onClick={() => setForecastTheme((prev) => (prev === 'dark' ? 'light' : 'dark'))}
          >
            {forecastTheme === 'dark' ? (en ? 'Light' : '浅色') : en ? 'Dark' : '深色'}
          </Button>
          {activeDashboard && (
            <Button
              variant="secondary"
              onClick={() => setRailOpen((prev) => !prev)}
              disabled={running}
            >
              {railOpen
                ? en
                  ? 'Full-Width Charts'
                  : '收起起报栏'
                : en
                  ? 'Show Setup Rail'
                  : '展开起报栏'}
            </Button>
          )}
          {activeDashboard && (
            <Button variant="secondary" onClick={() => setView('wizard')} disabled={running}>
              {en ? 'Spatial Map Stage' : '地图选点视图'}
            </Button>
          )}
          {!activeDashboard && report && (
            <Button variant="secondary" onClick={() => setView('dashboard')} disabled={running}>
              {en ? 'Back to Dashboard' : '回到预警看板'}
            </Button>
          )}
          <Button variant="secondary" onClick={onBackToSelect} disabled={running}>
            {en ? 'Switch Mode' : '切换模式'}
          </Button>
        </div>
      </header>

      <div className={`forecast-cockpit-body ${showRail ? '' : 'is-rail-collapsed'}`}>
        {showRail && (
          <aside className="forecast-launch-rail" aria-label={en ? 'Launch Setup' : '起报配置栏'}>
            <ForecastWizard
              docked
              en={en}
              step={step}
              onStepChange={setStep}
              config={config}
              onConfigChange={handlePatchConfig}
              versions={state.versions}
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
          </aside>
        )}

        <div className="forecast-scroll forecast-stage-pane">
          <main className="forecast-main">
            {activeDashboard && report ? (
              <ForecastDashboard
                en={en}
                theme={forecastTheme}
                report={report}
                modelName={selectedModel.name}
                config={config}
                savedRuns={savedRuns}
                reloading={running}
                onRerun={() => void handleLaunchForecast()}
                onEditWizard={() => {
                  setRailOpen(true);
                  setView('wizard');
                }}
                onLoadRun={handleOpenSavedRun}
                onDeleteRun={handleDeleteRun}
                onSwitchMode={onBackToSelect}
              />
            ) : (
              <ForecastStage
                en={en}
                theme={forecastTheme}
                config={config}
                onConfigChange={handlePatchConfig}
                versions={state.versions}
                activeVersion={state.version}
                savedRuns={savedRuns}
                running={running}
                progressStage={progressStage}
                onLaunch={() => void handleLaunchForecast()}
                onOpenSavedRun={handleOpenSavedRun}
                onImportReportJson={handleImportReportJson}
                onJumpToStep={(nextStep) => setStep(nextStep)}
                watershedClickMode={watershedClickMode}
                onWatershedClickModeChange={setWatershedClickMode}
              />
            )}
          </main>
        </div>
      </div>
    </div>
  );
}
