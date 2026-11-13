import { useRef, useState, type ChangeEvent } from 'react';
import { Button, Notice } from '../../components/ui';
import GeoPreviewMap from './GeoPreviewMap';
import {
  FORECAST_SOURCES,
  SITE_PRESETS,
  appendWatershedVertexPatch,
  buildForecastModelCatalog,
  estimateRegionalMesh,
  expectedForcingFilename,
  hazardTitle,
  igbpLandtypeLabel,
  overallRiskLevel,
  polygonBboxPatch,
  recenterRegionalPatch,
  resolvedForcingHostDir,
  severityLabel,
  type ForecastConfigState,
  type HazardId,
  type SavedForecastRun,
} from './forecast-model';
import type { FrozenRevision } from '../../lib/types';

const HAZARD_META: Record<
  HazardId,
  { thresholdZh: string; thresholdEn: string; tagZh: string; tagEn: string }
> = {
  flood: {
    thresholdZh: 'f_rnof 总径流 · 短历时强降水产流',
    thresholdEn: 'f_rnof Total Runoff · Flash Rainfall',
    tagZh: '产流风险',
    tagEn: 'Runoff',
  },
  landslide: {
    thresholdZh: '根区饱和度警戒 ≥ 75% / 高危 ≥ 88%',
    thresholdEn: 'Root-Zone Sat ≥ 75% Watch / ≥ 88%',
    tagZh: '土壤饱和',
    tagEn: 'Saturation',
  },
  snowmelt: {
    thresholdZh: 'f_scv 雪水当量 · 0℃ 冻融相变临界',
    thresholdEn: 'f_scv SWE · 0°C Freeze-Thaw Crossing',
    tagZh: '积雪冻融',
    tagEn: 'Cryosphere',
  },
  drought: {
    thresholdZh: '连续无雨小时数 · 表层含水率亏缺',
    thresholdEn: 'Dry Spell Hours · Soil Moisture Deficit',
    tagZh: '水分亏缺',
    tagEn: 'Deficit',
  },
};

export default function ForecastStage({
  en,
  theme = 'dark',
  config,
  onConfigChange,
  versions,
  activeVersion,
  savedRuns,
  running,
  progressStage,
  onLaunch,
  onOpenSavedRun,
  onImportReportJson,
  onJumpToStep,
  watershedClickMode: watershedClickModeProp,
  onWatershedClickModeChange,
}: {
  en: boolean;
  theme?: 'dark' | 'light';
  config: ForecastConfigState;
  onConfigChange: (patch: Partial<ForecastConfigState>) => void;
  versions: FrozenRevision[];
  activeVersion: FrozenRevision | null;
  savedRuns: SavedForecastRun[];
  running: boolean;
  progressStage: number;
  onLaunch: () => void;
  onOpenSavedRun: (run: SavedForecastRun) => void;
  onImportReportJson?: (rawText: string) => void;
  onJumpToStep: (step: 1 | 2 | 3 | 4) => void;
  watershedClickMode?: 'recenter' | 'append';
  onWatershedClickModeChange?: (next: 'recenter' | 'append') => void;
}) {
  const [localClickMode, setLocalClickMode] = useState<'recenter' | 'append'>('recenter');
  const [importError, setImportError] = useState<string | null>(null);
  const reportFileRef = useRef<HTMLInputElement>(null);
  const handleReportFileChange = async (ev: ChangeEvent<HTMLInputElement>) => {
    const file = ev.currentTarget.files?.[0];
    ev.currentTarget.value = '';
    if (!file || !onImportReportJson) return;
    try {
      setImportError(null);
      const raw = await file.text();
      onImportReportJson(raw);
    } catch (err) {
      setImportError(err instanceof Error ? err.message : String(err));
    }
  };
  const activeClickMode = watershedClickModeProp ?? localClickMode;
  const setClickMode = (next: 'recenter' | 'append') => {
    setLocalClickMode(next);
    onWatershedClickModeChange?.(next);
  };
  const catalog = buildForecastModelCatalog(versions, activeVersion);
  const selectedModel = catalog.find((item) => item.key === config.modelKey) ?? catalog[0];
  const selectedSource =
    FORECAST_SOURCES.find((src) => src.id === config.sourceId) ?? FORECAST_SOURCES[0];
  const meshEst = estimateRegionalMesh(config);
  const isRegional = config.spatialMode === 'bbox' || config.spatialMode === 'watershed';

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
  const progressSteps = en
    ? [
        `Fetch ${selectedSource.nameEn} analysis + forecast`,
        isRegional
          ? `Build ${meshTag || 'regional'} CoLM surface & NetCDF forcing`
          : 'Build single-point site.nc & NetCDF forcing',
        isRegional
          ? `Parallel mksrfdata-rs → mkinidata-rs → colm-rs (${meshEst ? meshEst.activeCells : 'grid'} cells)`
          : 'Solve mksrfdata-rs → mkinidata-rs → colm-rs',
        isRegional
          ? 'Aggregate regional grid & hazard hotspot ranking'
          : 'Compile hazard risk windows & telemetry',
      ]
    : [
        `拉取 ${selectedSource.nameZh} 历史过渡 + 未来逐时预报`,
        isRegional
          ? `合成 ${meshTag || '区域'} 网格地表参数与 CoLM 强迫场`
          : '合成 site.nc 与标准 CoLM NetCDF 强迫产物',
        isRegional
          ? `并行求解 mksrfdata-rs → mkinidata-rs → colm-rs (${meshEst ? meshEst.activeCells : '区域'} 单元)`
          : '执行 mksrfdata-rs → mkinidata-rs → colm-rs 求解',
        isRegional
          ? '聚合区域网格场、热点排行与四灾种风险看板'
          : '生成四灾种风险窗口与时空预警看板',
      ];

  return (
    <div className="forecast-stage-stack">
      <section className="forecast-mission-banner">
        <div className="forecast-mission-meta">
          <div className="forecast-mission-kicker">
            <span className={`forecast-pulse-dot ${running ? 'is-running' : ''}`} />
            <span>
              {running
                ? en
                  ? 'Running Forecast Pipeline'
                  : '正在拉取预报数据并运行 CoLM-rs'
                : en
                  ? 'Forecast Ready'
                  : '实时预报配置就绪'}
            </span>
          </div>
          <h2 className="forecast-mission-title">
            {config.siteName || 'Target Site'} ·{' '}
            {isRegional
              ? `${config.bboxSouth}..${config.bboxNorth}°N, ${config.bboxWest}..${config.bboxEast}°E`
              : `${config.latitude}°N, ${config.longitude}°E`}
          </h2>
          <p className="forecast-mission-sub">
            {selectedModel.name} · {en ? selectedSource.nameEn : selectedSource.nameZh} ·{' '}
            {isRegional && meshEst
              ? config.spatialMode === 'watershed'
                ? `${en ? 'Watershed' : '流域边界'} ${meshEst.ny}×${meshEst.nx} (${meshEst.activeCells}/${meshEst.totalCells} ${en ? 'active' : '有效'}, ${meshEst.stepDeg}°, ~${meshEst.activeAreaKm2.toLocaleString()} km²)`
                : `${en ? 'Regional Grid' : '区域网格'} ${meshEst.ny}×${meshEst.nx} (${meshEst.stepDeg}°, ~${meshEst.areaKm2.toLocaleString()} km²)`
              : igbpLandtypeLabel(config.landtype, en)}
          </p>
        </div>

        <div className="forecast-mission-actions">
          <div className="forecast-window-pill">
            <span className="muted">{en ? 'Window' : '起报窗口'}</span>
            <strong>
              -{config.pastDays}d → T₀ → +{config.forecastDays}d
            </strong>
          </div>
          <Button variant="primary" disabled={running} onClick={onLaunch}>
            {running
              ? en
                ? 'Running Pipeline…'
                : '正在执行起报…'
              : en
                ? 'Launch Forecast Now'
                : '立即起报并进入预警看板'}
          </Button>
        </div>
      </section>

      {running && (
        <section className="forecast-telemetry-panel">
          <div className="forecast-panel-head">
            <strong>{en ? 'Forecast Execution Progress' : '实时起报流程进度'}</strong>
            <span className="forecast-badge tone-accent">CoLM-rs Kernel</span>
          </div>
          <div className="forecast-pipeline-grid">
            {progressSteps.map((label, idx) => {
              const done = idx < progressStage;
              const active = idx === progressStage;
              return (
                <div
                  key={label}
                  className={`forecast-pipeline-node ${done ? 'is-done' : active ? 'is-active' : ''}`}
                >
                  <span className="forecast-pipeline-index">{done ? '✓' : idx + 1}</span>
                  <span>{label}</span>
                </div>
              );
            })}
          </div>
        </section>
      )}

      <section className="forecast-sentinel-grid">
        {(['flood', 'landslide', 'snowmelt', 'drought'] as HazardId[]).map((hid) => {
          const active = config.hazardsFocus.includes(hid);
          const meta = HAZARD_META[hid];
          return (
            <button
              key={hid}
              type="button"
              className={`forecast-sentinel-card ${active ? 'is-armed' : ''}`}
              onClick={() => toggleHazard(hid)}
            >
              <div className="forecast-card-head">
                <span className="forecast-sentinel-tag">{en ? meta.tagEn : meta.tagZh}</span>
                <span className={`forecast-badge ${active ? 'tone-accent' : 'tone-muted'}`}>
                  {active ? (en ? 'Priority' : '重点关注') : en ? 'Optional' : '未优先'}
                </span>
              </div>
              <strong className="forecast-sentinel-title">{hazardTitle(hid, en)}</strong>
              <span className="muted" style={{ fontSize: '0.78rem' }}>
                {en ? meta.thresholdEn : meta.thresholdZh}
              </span>
            </button>
          );
        })}
      </section>

      <div className="forecast-stage-grid">
        <div className="forecast-stage-map-col">
          <GeoPreviewMap
            lat={
              isRegional
                ? 0.5 * (Number(config.bboxSouth) + Number(config.bboxNorth))
                : Number(config.latitude)
            }
            lon={
              isRegional
                ? 0.5 * (Number(config.bboxWest) + Number(config.bboxEast))
                : Number(config.longitude)
            }
            siteName={config.siteName}
            en={en}
            theme={theme}
            variant="hero"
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
              if (config.spatialMode === 'watershed' && activeClickMode === 'append') {
                const patch = appendWatershedVertexPatch(config.watershedPolygon, nextLat, nextLon);
                if (patch) onConfigChange(patch);
                return;
              }
              onConfigChange(recenterRegionalPatch(config, nextLat, nextLon));
            }}
            onSelectPreset={(preset) => {
              onConfigChange({
                siteName: preset.name,
                latitude: preset.latitude.toString(),
                longitude: preset.longitude.toString(),
                bboxSouth: preset.defaultBbox[0].toFixed(2),
                bboxWest: preset.defaultBbox[1].toFixed(2),
                bboxNorth: preset.defaultBbox[2].toFixed(2),
                bboxEast: preset.defaultBbox[3].toFixed(2),
                watershedPolygon: preset.defaultPolygon,
                landtype: preset.defaultLandtype,
              });
            }}
          />

          {config.spatialMode === 'watershed' && (
            <div
              className="forecast-chart-header"
              style={{ marginTop: 8, marginBottom: 4, gap: 8, flexWrap: 'wrap' }}
            >
              <div className="forecast-seg-row">
                <button
                  type="button"
                  className={`forecast-seg-btn ${activeClickMode === 'recenter' ? 'is-active' : ''}`}
                  onClick={() => setClickMode('recenter')}
                >
                  {en ? 'Click Map: Move Basin' : '地图点击：平移流域中心'}
                </button>
                <button
                  type="button"
                  className={`forecast-seg-btn ${activeClickMode === 'append' ? 'is-active' : ''}`}
                  onClick={() => setClickMode('append')}
                >
                  {en
                    ? `Click Map: Add Vertex (${config.watershedPolygon.length})`
                    : `地图点击：追加多边形拐点 (${config.watershedPolygon.length})`}
                </button>
                <button
                  type="button"
                  className="forecast-seg-btn"
                  disabled={config.watershedPolygon.length <= 3}
                  onClick={() => {
                    if (config.watershedPolygon.length <= 3) return;
                    onConfigChange(polygonBboxPatch(config.watershedPolygon.slice(0, -1)));
                  }}
                >
                  {en ? 'Undo Vertex' : '撤销拐点'}
                </button>
              </div>
            </div>
          )}

          <div className="forecast-quick-sites">
            {SITE_PRESETS.map((preset) => {
              const selected =
                config.siteName.trim() === preset.name &&
                Math.abs(Number(config.latitude) - preset.latitude) < 1e-4;
              return (
                <button
                  key={preset.id}
                  type="button"
                  className={`forecast-preset-chip ${selected ? 'is-active' : ''}`}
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
                      landtype: preset.defaultLandtype,
                    })
                  }
                >
                  <strong>{preset.name}</strong>
                  <span>{en ? preset.labelEn : preset.labelZh}</span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="forecast-stage-info-col">
          <div className="forecast-telemetry-panel">
            <div className="forecast-panel-head">
              <strong>{en ? 'Synoptic Bridge & Output File' : 'T₀ 时间衔接与气象强迫输出'}</strong>
              <button type="button" className="forecast-link-btn" onClick={() => onJumpToStep(4)}>
                {en ? 'Edit Init →' : '调整初值 →'}
              </button>
            </div>

            <div className="forecast-timeline-bar">
              <div className="forecast-timeline-past" style={{ flex: config.pastDays }}>
                <span>-{config.pastDays}d</span>
                <small>
                  {config.initMode === 'warm_restart'
                    ? en
                      ? 'Restart + Transition'
                      : 'Restart 热启动过渡'
                    : en
                      ? 'Transition Spinup'
                      : '实况过渡衔接'}
                </small>
              </div>
              <div className="forecast-timeline-t0">
                <span>T₀</span>
              </div>
              <div className="forecast-timeline-lead" style={{ flex: config.forecastDays }}>
                <span>+{config.forecastDays}d</span>
                <small>
                  {selectedSource.provider} · {selectedSource.resolution}
                </small>
              </div>
            </div>

            <div className="forecast-kv-list">
              <div className="forecast-kv-row">
                <span className="muted">{en ? 'Driver Auth' : '数据源鉴权'}</span>
                <span
                  className={`forecast-badge ${selectedSource.requiresKey ? 'tone-warning' : 'tone-ok'}`}
                >
                  {en ? selectedSource.keyBadgeEn : selectedSource.keyBadgeZh}
                </span>
              </div>
              <div className="forecast-kv-row">
                <span className="muted">{en ? 'Forcing Filename' : '气象强迫文件名'}</span>
                <span className="forecast-mono" style={{ wordBreak: 'break-all' }}>
                  {expectedForcingFilename(config)}
                </span>
                <small className="muted" style={{ fontSize: '0.7rem' }}>
                  {en
                    ? '0.25deg = grid · 1h = step · init = UTC run hour · p = past days · f = forecast days'
                    : '字段说明：空间分辨率 · 时间步长 · init = UTC 起报时次 · p = 回溯天数 · f = 预报天数'}
                </small>
              </div>
              <div className="forecast-kv-row">
                <span className="muted">{en ? 'Save Directory' : '本机保存目录'}</span>
                <span className="forecast-mono" style={{ wordBreak: 'break-all' }}>
                  {resolvedForcingHostDir(config)}
                </span>
              </div>
            </div>
          </div>

          <div className="forecast-telemetry-panel">
            <div className="forecast-panel-head">
              <strong>
                {en ? 'Recent Forecast Runs' : `本机历史起报记录 (${savedRuns.length})`}
              </strong>
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <button
                  type="button"
                  className="forecast-link-btn"
                  disabled={running}
                  onClick={() => reportFileRef.current?.click()}
                >
                  {en ? 'Import Report (.json)' : '导入报告 (.json)'}
                </button>
                <button type="button" className="forecast-link-btn" onClick={() => onJumpToStep(2)}>
                  {en ? 'Forcing Source →' : '切换驱动 →'}
                </button>
              </div>
              <input
                ref={reportFileRef}
                type="file"
                accept=".json,application/json"
                style={{ display: 'none' }}
                onChange={(ev) => void handleReportFileChange(ev)}
              />
            </div>
            {importError && (
              <div style={{ marginBottom: 8 }}>
                <Notice tone="error">{importError}</Notice>
              </div>
            )}
            {savedRuns.length === 0 ? (
              <p className="muted" style={{ margin: 0, fontSize: '0.82rem', lineHeight: 1.55 }}>
                {en
                  ? 'No local forecast snapshot cached yet. Verify the target point on the map and click "Launch Forecast Now" to inspect hydrological, slope, snowmelt, and drought warnings.'
                  : '当前工作区暂无起报快照。可在左侧 4 步工作栏微调参数或在地图点选目标站点，点击「立即起报」即可生成完整预警看板。'}
              </p>
            ) : (
              <div className="forecast-cached-list">
                {savedRuns.slice(0, 4).map((run) => {
                  const risk = overallRiskLevel(run.report.hazards, run.hazardsFocus);
                  const reg = run.report.regional;
                  return (
                    <button
                      key={run.runId}
                      type="button"
                      className="forecast-cached-item"
                      onClick={() => onOpenSavedRun(run)}
                    >
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                        <strong>
                          {run.report.site_name} · +{run.report.forecast_days}d
                        </strong>
                        <span className="forecast-mono muted" style={{ fontSize: '0.73rem' }}>
                          {run.createdAtIso}
                          {reg
                            ? ` · ${
                                reg.spatial_mode === 'watershed'
                                  ? en
                                    ? 'Watershed'
                                    : '流域'
                                  : en
                                    ? 'Regional'
                                    : '区域'
                              } ${reg.ny}×${reg.nx}`
                            : ''}
                        </span>
                      </div>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <span
                          className={`forecast-badge ${
                            risk === 'danger'
                              ? 'tone-danger'
                              : risk === 'warning'
                                ? 'tone-warning'
                                : risk === 'watch'
                                  ? 'tone-accent'
                                  : 'tone-ok'
                          }`}
                        >
                          {severityLabel(risk, en)}
                        </span>
                        <span className="forecast-open-arrow">→</span>
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
