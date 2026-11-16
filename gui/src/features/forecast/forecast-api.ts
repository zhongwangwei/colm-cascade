import { hasBackend, invoke, listen } from '../../lib/ipc';
import type { FrozenRevision } from '../../lib/types';
import {
  DEFAULT_FORECAST_CONFIG,
  DEFAULT_SCHEDULE_CONFIG,
  loadSavedForecastRuns,
  parseGeoJsonWatershed,
  saveForecastRun,
  type ForecastConfigState,
  type ForecastExposurePoint,
  type ForecastModelOption,
  type ForecastObservationRecord,
  type ForecastReport,
  type ForecastScheduleConfig,
  type ForecastScheduleJobSpec,
  type ForecastScheduleState,
  type ForecastSummary,
  type HazardId,
  type InitMode,
  type SavedForecastRun,
} from './forecast-model';

export type ForecastRuntimeKind = 'desktop' | 'web';

export type ForecastProgressEvent = {
  kind: 'stage' | 'log';
  stage?: number;
  progress?: number;
  message?: string;
  line?: string;
};

export type ForecastBackendStatus = {
  ok: boolean;
  runtime: 'web';
  version: string;
  authRequired: boolean;
  runsDir: string;
  hasWebDir: boolean;
  activeJobs: number;
  scheduleEnabled?: boolean;
  nextRunAtIso?: string | null;
  lastScheduledRunId?: string | null;
  unreadAlertCount?: number;
  rawdataAvailable?: boolean;
  rawdataDir?: string | null;
};

export type ForecastPersistedSummary = {
  id: string;
  saved_at_iso: string;
  site_name: string;
  source_id: string;
  source_label: string;
  spatial_mode: string;
  latitude: number;
  longitude: number;
  peak_level: string;
  peak_score: number;
  forecast_precip_total_mm: number;
  colm_executed: boolean;
  hydro_coupled: boolean;
  active_cells: number;
  forcing_nc_path?: string | null;
};

export type ForecastPersistedRecord = {
  summary: ForecastPersistedSummary;
  params?: Partial<ForecastConfigState> & Record<string, unknown>;
  report: ForecastReport;
};

export type WatershedBoundaryResult = {
  polygon: [number, number][];
  bbox: [number, number, number, number];
  vertex_count: number;
  source_format: string;
  file_name: string;
};

const TOKEN_STORAGE_KEY = 'colm.forecast.token';
let activeWebJobId: string | null = null;

export function detectForecastRuntime(): ForecastRuntimeKind {
  return hasBackend() ? 'desktop' : 'web';
}

export function getForecastAuthToken(): string {
  if (typeof window === 'undefined') return '';
  try {
    const params = new URLSearchParams(window.location.search);
    const urlToken = params.get('token')?.trim();
    if (urlToken) {
      window.sessionStorage?.setItem(TOKEN_STORAGE_KEY, urlToken);
      return urlToken;
    }
    return window.sessionStorage?.getItem(TOKEN_STORAGE_KEY)?.trim() ?? '';
  } catch {
    return '';
  }
}

export function setForecastAuthToken(token: string): void {
  if (typeof window === 'undefined') return;
  try {
    const trimmed = token.trim();
    if (trimmed) {
      window.sessionStorage?.setItem(TOKEN_STORAGE_KEY, trimmed);
    } else {
      window.sessionStorage?.removeItem(TOKEN_STORAGE_KEY);
    }
  } catch {
    // Ignore storage restriction
  }
}

export function buildForecastApiUrl(path: string, query?: Record<string, string>): string {
  const normalized = path.startsWith('/') ? path : `/${path}`;
  const params = new URLSearchParams(query ?? {});
  const token = getForecastAuthToken();
  if (token && !params.has('token')) {
    params.set('token', token);
  }
  const qs = params.toString();
  return qs ? `${normalized}?${qs}` : normalized;
}

async function fetchForecastApi(path: string, init: RequestInit = {}): Promise<Response> {
  const headers = new Headers(init.headers);
  const token = getForecastAuthToken();
  if (token && !headers.has('Authorization')) {
    headers.set('Authorization', `Bearer ${token}`);
  }
  const response = await fetch(path, { ...init, headers });
  if (!response.ok) {
    let message = `HTTP ${response.status}`;
    try {
      const text = await response.text();
      if (text) {
        try {
          const parsed = JSON.parse(text) as { error?: string };
          message = parsed.error || text;
        } catch {
          message = text;
        }
      }
    } catch {
      // ignore body read error
    }
    const err = new Error(message) as Error & { status?: number };
    err.status = response.status;
    throw err;
  }
  return response;
}

export async function probeForecastWebBackend(): Promise<ForecastBackendStatus | null> {
  if (hasBackend() || typeof fetch !== 'function') return null;
  try {
    const res = await fetchForecastApi('/api/forecast/status');
    return (await res.json()) as ForecastBackendStatus;
  } catch {
    return null;
  }
}

export async function fetchForecastModels(): Promise<FrozenRevision[]> {
  if (hasBackend()) {
    try {
      return await invoke<FrozenRevision[]>('model_list');
    } catch {
      return [];
    }
  }
  try {
    const res = await fetchForecastApi('/api/forecast/models');
    return (await res.json()) as FrozenRevision[];
  } catch {
    return [];
  }
}

export type ForecastStressParams = {
  precipMultiplier: number;
  satOffsetPct: number;
  stormShiftHours: number;
};

export type ExecuteForecastParams = {
  config: ForecastConfigState;
  model: ForecastModelOption;
  sourceLabel: string;
  dstPath: string;
  lat: number;
  lon: number;
  bbox?: [number, number, number, number];
  gridStepDeg?: number;
  polygon?: [number, number][];
  stressSpec?: ForecastStressParams;
  trigger?: 'manual' | 'scheduled';
};

export async function executeForecastSimulation(
  req: ExecuteForecastParams,
  onProgress?: (event: ForecastProgressEvent) => void,
): Promise<{ report: ForecastReport; persistedId?: string }> {
  const {
    config,
    model,
    sourceLabel,
    dstPath,
    lat,
    lon,
    bbox,
    gridStepDeg,
    polygon,
    stressSpec,
    trigger,
  } = req;
  const runColm = true;
  const hydroCoupled = true;
  const rawPhysics = model.raw?.overlay?.physics;
  const physicsOverrides =
    rawPhysics && Object.keys(rawPhysics).length > 0 ? rawPhysics : undefined;
  const overlayJson = model.raw?.overlay ? JSON.stringify(model.raw.overlay) : undefined;
  const modelId = model.id?.trim() || undefined;
  const modelRevision = model.revision > 0 ? model.revision : undefined;

  if (hasBackend()) {
    const unlisten = await listen<ForecastProgressEvent>('forecast://progress', (payload) => {
      if (payload && onProgress) {
        onProgress(payload);
      }
    });
    try {
      const report = await invoke<ForecastReport>('run_forecast_analysis', {
        dst: dstPath,
        siteName: config.siteName.trim() || 'Site',
        latitude: lat,
        longitude: lon,
        pastDays: config.pastDays,
        forecastDays: config.forecastDays,
        sourceId: config.sourceId,
        sourceLabel,
        landtype: config.landtype,
        rawdataPath: config.rawdataPath?.trim() || undefined,
        initMode: config.initMode,
        restartPath:
          config.initMode === 'warm_restart' && config.restartPath.trim()
            ? config.restartPath.trim()
            : undefined,
        physicsOverrides,
        modelId,
        modelRevision,
        overlayJson,
        spatialMode: config.spatialMode,
        bbox: bbox ? [...bbox] : undefined,
        polygon: polygon ? polygon.map((p) => [...p]) : undefined,
        gridStepDeg,
        hydroCoupled,
        runModel: runColm,
        precipMultiplier: stressSpec?.precipMultiplier,
        satOffsetPct: stressSpec?.satOffsetPct,
        stormShiftHours: stressSpec?.stormShiftHours,
      });
      const saved = await persistForecastRun({
        config,
        modelName: model.name,
        initMode: config.initMode,
        hazardsFocus: config.hazardsFocus,
        report,
        trigger,
      });
      return { report, persistedId: saved.id };
    } finally {
      unlisten();
    }
  }

  const jobPayload = {
    siteName: config.siteName.trim() || 'Site',
    lat,
    lon,
    sourceId: config.sourceId,
    sourceLabel,
    pastDays: config.pastDays,
    forecastDays: config.forecastDays,
    runColm,
    hydroCoupled,
    spatialMode: config.spatialMode,
    bbox,
    gridStepDeg,
    polygon,
    landtype: config.landtype,
    rawdataPath: config.rawdataPath?.trim() || undefined,
    initMode: config.initMode,
    restartPath: config.restartPath?.trim() || undefined,
    physicsJson: physicsOverrides ? JSON.stringify(physicsOverrides) : undefined,
    modelId,
    modelRevision,
    overlayJson,
    precipMultiplier: stressSpec?.precipMultiplier,
    satOffsetPct: stressSpec?.satOffsetPct,
    stormShiftHours: stressSpec?.stormShiftHours,
  };

  const startRes = await fetchForecastApi('/api/forecast/jobs', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(jobPayload),
  });
  const started = (await startRes.json()) as { jobId: string };
  activeWebJobId = started.jobId;

  try {
    const done = await waitForWebForecastJob(started.jobId, onProgress);
    const runId = done.runId ?? `fc-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    saveForecastRun({
      runId,
      createdAtIso: done.report.generated_at_iso || new Date().toISOString(),
      modelName: model.name,
      initMode: config.initMode,
      hazardsFocus: config.hazardsFocus,
      report: done.report,
    });
    return { report: done.report, persistedId: runId };
  } finally {
    if (activeWebJobId === started.jobId) {
      activeWebJobId = null;
    }
  }
}

async function waitForWebForecastJob(
  jobId: string,
  onProgress?: (event: ForecastProgressEvent) => void,
): Promise<{ report: ForecastReport; runId?: string }> {
  const sseUrl = buildForecastApiUrl(`/api/forecast/jobs/${encodeURIComponent(jobId)}/events`);
  if (typeof EventSource !== 'undefined') {
    try {
      return await new Promise<{ report: ForecastReport; runId?: string }>((resolve, reject) => {
        const es = new EventSource(sseUrl);
        let settled = false;
        const finishOk = (payload: { report: ForecastReport; runId?: string }) => {
          if (settled) return;
          settled = true;
          es.close();
          resolve(payload);
        };
        const finishErr = (msg: string) => {
          if (settled) return;
          settled = true;
          es.close();
          reject(new Error(msg));
        };

        es.addEventListener('stage', (ev) => {
          try {
            const data = JSON.parse((ev as MessageEvent).data) as {
              stage?: number;
              progress?: number;
              message?: string;
            };
            onProgress?.({
              kind: 'stage',
              stage: data.stage,
              progress: data.progress,
              message: data.message,
            });
          } catch {
            // ignore parse error
          }
        });
        es.addEventListener('log', (ev) => {
          try {
            const data = JSON.parse((ev as MessageEvent).data) as { line?: string };
            if (data.line) {
              onProgress?.({ kind: 'log', line: data.line });
            }
          } catch {
            // ignore
          }
        });
        es.addEventListener('done', (ev) => {
          try {
            const data = JSON.parse((ev as MessageEvent).data) as {
              report: ForecastReport;
              runId?: string;
            };
            finishOk(data);
          } catch (err) {
            finishErr(err instanceof Error ? err.message : String(err));
          }
        });
        es.addEventListener('cancelled', () => finishErr('已停止：实时预报任务被中断'));
        es.addEventListener('error', (ev) => {
          const msgEv = ev as MessageEvent;
          if (typeof msgEv.data === 'string' && msgEv.data) {
            try {
              const parsed = JSON.parse(msgEv.data) as { error?: string };
              if (parsed.error) {
                finishErr(parsed.error);
                return;
              }
            } catch {
              // fall through
            }
          }
          if (!settled) {
            settled = true;
            es.close();
            pollWebForecastJob(jobId, onProgress).then(resolve, reject);
          }
        });
      });
    } catch {
      return pollWebForecastJob(jobId, onProgress);
    }
  }
  return pollWebForecastJob(jobId, onProgress);
}

async function pollWebForecastJob(
  jobId: string,
  onProgress?: (event: ForecastProgressEvent) => void,
): Promise<{ report: ForecastReport; runId?: string }> {
  let seenLines = 0;
  for (;;) {
    const res = await fetchForecastApi(`/api/forecast/jobs/${encodeURIComponent(jobId)}`);
    const snap = (await res.json()) as {
      status: string;
      stage: number;
      progress: number;
      message: string;
      lines: string[];
      runId?: string;
      report?: ForecastReport;
      error?: string;
    };
    onProgress?.({
      kind: 'stage',
      stage: snap.stage,
      progress: snap.progress,
      message: snap.message,
    });
    while (seenLines < (snap.lines?.length ?? 0)) {
      onProgress?.({ kind: 'log', line: snap.lines[seenLines] });
      seenLines += 1;
    }
    if (snap.status === 'done' && snap.report) {
      return { report: snap.report, runId: snap.runId };
    }
    if (snap.status === 'cancelled') {
      throw new Error('已停止：实时预报任务被中断');
    }
    if (snap.status === 'error') {
      throw new Error(snap.error || 'Web 预报作业执行失败');
    }
    await new Promise((r) => setTimeout(r, 400));
  }
}

export async function cancelActiveForecastSimulation(): Promise<void> {
  if (hasBackend()) {
    await invoke<number>('cancel_forecast');
    return;
  }
  if (activeWebJobId) {
    const id = activeWebJobId;
    activeWebJobId = null;
    await fetchForecastApi(`/api/forecast/jobs/${encodeURIComponent(id)}/cancel`, {
      method: 'POST',
    });
  }
}

export async function pickAndImportWatershedDesktop(): Promise<WatershedBoundaryResult | null> {
  if (!hasBackend()) return null;
  const picked = await invoke<string | null>('pick_file', {
    key: 'forecast_watershed',
    filter: 'shp,geojson,json,zip',
  });
  if (!picked) return null;
  return await invoke<WatershedBoundaryResult>('import_forecast_watershed', { path: picked });
}

export async function uploadWatershedBoundaryFile(file: File): Promise<WatershedBoundaryResult> {
  const lower = file.name.toLowerCase();
  if (!hasBackend()) {
    try {
      const buf = await file.arrayBuffer();
      const res = await fetchForecastApi('/api/forecast/watershed', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/octet-stream',
          'X-File-Name': file.name,
        },
        body: buf,
      });
      return (await res.json()) as WatershedBoundaryResult;
    } catch (err) {
      if (lower.endsWith('.geojson') || lower.endsWith('.json')) {
        const text = await file.text();
        const parsed = parseGeoJsonWatershed(text, 160);
        return {
          polygon: parsed.polygon,
          bbox: parsed.bbox,
          vertex_count: parsed.polygon.length,
          source_format: 'geojson',
          file_name: file.name,
        };
      }
      throw err;
    }
  }
  if (lower.endsWith('.geojson') || lower.endsWith('.json')) {
    const text = await file.text();
    const parsed = parseGeoJsonWatershed(text, 160);
    return {
      polygon: parsed.polygon,
      bbox: parsed.bbox,
      vertex_count: parsed.polygon.length,
      source_format: 'geojson',
      file_name: file.name,
    };
  }
  throw new Error('桌面端请使用文件选择弹窗导入 .shp / .zip 流域边界。');
}

export async function pickForecastOutputFolder(): Promise<string | null> {
  if (!hasBackend()) return null;
  return await invoke<string | null>('pick_folder', { key: 'forecast_output' });
}

export async function listPersistedForecastRuns(): Promise<SavedForecastRun[]> {
  const local = loadSavedForecastRuns();
  try {
    if (hasBackend()) {
      const summaries = await invoke<ForecastPersistedSummary[]>('forecast_runs_list', {});
      const loaded = await Promise.all(
        summaries.slice(0, 24).map(async (sum) => {
          try {
            const rec = await invoke<ForecastPersistedRecord>('forecast_run_get', { id: sum.id });
            return toSavedRun(rec);
          } catch {
            return null;
          }
        }),
      );
      return mergeSavedRuns(
        loaded.filter((x): x is SavedForecastRun => x !== null),
        local,
      );
    }
    const res = await fetchForecastApi('/api/forecast/runs');
    const summaries = (await res.json()) as ForecastPersistedSummary[];
    const loaded = await Promise.all(
      summaries.slice(0, 24).map(async (sum) => {
        try {
          const recRes = await fetchForecastApi(`/api/forecast/runs/${encodeURIComponent(sum.id)}`);
          const rec = (await recRes.json()) as ForecastPersistedRecord;
          return toSavedRun(rec);
        } catch {
          return null;
        }
      }),
    );
    return mergeSavedRuns(
      loaded.filter((x): x is SavedForecastRun => x !== null),
      local,
    );
  } catch {
    return local;
  }
}

export async function persistForecastRun(input: {
  config: ForecastConfigState;
  modelName: string;
  initMode: InitMode;
  hazardsFocus: HazardId[];
  report: ForecastReport;
  trigger?: 'manual' | 'scheduled';
}): Promise<{ id: string }> {
  const randSuffix = Math.random().toString(36).slice(2, 7);
  const localRunId =
    input.trigger === 'scheduled'
      ? `job_sched_${Date.now()}_${randSuffix}`
      : `fc-${Date.now()}-${randSuffix}`;
  saveForecastRun({
    runId: localRunId,
    createdAtIso: input.report.generated_at_iso || new Date().toISOString(),
    modelName: input.modelName,
    initMode: input.initMode,
    hazardsFocus: input.hazardsFocus,
    report: input.report,
  });
  const payload = {
    id: localRunId,
    params: {
      trigger: input.trigger ?? 'manual',
      modelName: input.modelName,
      modelKey: input.config.modelKey,
      initMode: input.initMode,
      hazardsFocus: input.hazardsFocus,
      spatialMode: input.config.spatialMode,
      landtype: input.config.landtype,
      rawdataPath: input.config.rawdataPath?.trim() || undefined,
      gridStepDeg: input.config.gridStepDeg,
    },
    report: input.report,
  };
  if (hasBackend()) {
    const rec = await invoke<ForecastPersistedRecord>('forecast_run_save', {
      payloadJson: JSON.stringify(payload),
      id: payload.id,
    });
    return { id: rec.summary.id };
  }
  const res = await fetchForecastApi('/api/forecast/runs', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  const rec = (await res.json()) as ForecastPersistedRecord;
  return { id: rec.summary.id };
}

export async function deletePersistedForecastRun(runId: string): Promise<void> {
  // Missing backend records already succeed with { deleted: false }, including local-only runs.
  // Archive and storage failures must reach the caller before it removes the local recovery copy.
  if (hasBackend()) {
    await invoke<{ deleted: boolean }>('forecast_run_delete', { id: runId });
    return;
  }
  await fetchForecastApi(`/api/forecast/runs/${encodeURIComponent(runId)}`, {
    method: 'DELETE',
  });
}

export async function exportForecastText(params: {
  suggestedName: string;
  content: string;
  mimeType: string;
  title?: string;
}): Promise<boolean> {
  if (hasBackend()) {
    const saved = await invoke<boolean>('export_text_file', {
      suggestedName: params.suggestedName,
      content: params.content,
      mimeType: params.mimeType,
      title: params.title,
    });
    return saved;
  }
  if (typeof document === 'undefined' || typeof Blob === 'undefined') return false;
  const blob = new Blob([params.content], { type: params.mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = params.suggestedName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  return true;
}

export function triggerWebRunDownload(runId: string, kind: 'report' | 'forcing'): void {
  if (typeof window === 'undefined' || hasBackend()) return;
  const url = buildForecastApiUrl(
    `/api/forecast/runs/${encodeURIComponent(runId)}/download/${kind}`,
  );
  window.open(url, '_blank', 'noopener,noreferrer');
}

function toSavedRun(rec: ForecastPersistedRecord): SavedForecastRun {
  const params = rec.params ?? {};
  const initRaw = params.initMode;
  const initMode: InitMode =
    initRaw === 'warm_spinup' || initRaw === 'warm_restart' || initRaw === 'cold_demo'
      ? initRaw
      : 'warm_spinup';
  const focusRaw = Array.isArray(params.hazardsFocus)
    ? (params.hazardsFocus as HazardId[])
    : DEFAULT_FORECAST_CONFIG.hazardsFocus;
  const modelName =
    typeof params.modelName === 'string' && params.modelName
      ? params.modelName
      : rec.report.summary.hydro_coupled
        ? 'CoLM GridRiverLakeFlow'
        : 'CoLM-rs Land Surface';

  return {
    runId: rec.summary.id,
    createdAtIso: rec.summary.saved_at_iso || rec.report.generated_at_iso,
    modelName,
    initMode,
    hazardsFocus: focusRaw,
    report: rec.report,
  };
}

function mergeSavedRuns(
  primary: SavedForecastRun[],
  fallback: SavedForecastRun[],
): SavedForecastRun[] {
  const seen = new Set<string>();
  const merged: SavedForecastRun[] = [];
  for (const item of [...primary, ...fallback]) {
    const key = `${item.runId}|${item.report.generated_at_iso}|${item.report.site_name}`;
    if (seen.has(key)) continue;
    seen.add(key);
    merged.push(item);
  }
  merged.sort((a, b) => b.createdAtIso.localeCompare(a.createdAtIso));
  return merged.slice(0, 24);
}

export function summarizeRunForHistory(report: ForecastReport): ForecastSummary {
  return report.summary;
}

const EMPTY_SCHEDULE_STATE: ForecastScheduleState = {
  schedule: DEFAULT_SCHEDULE_CONFIG,
  alerts: [],
  unreadAlertCount: 0,
};

export async function fetchForecastScheduleState(): Promise<ForecastScheduleState> {
  try {
    if (hasBackend()) {
      return await invoke<ForecastScheduleState>('forecast_schedule_get', {});
    }
    if (typeof fetch !== 'function') return EMPTY_SCHEDULE_STATE;
    const res = await fetchForecastApi('/api/forecast/schedule');
    return (await res.json()) as ForecastScheduleState;
  } catch {
    return EMPTY_SCHEDULE_STATE;
  }
}

export async function saveForecastScheduleConfig(
  schedule: ForecastScheduleConfig,
): Promise<ForecastScheduleState> {
  if (hasBackend()) {
    return await invoke<ForecastScheduleState>('forecast_schedule_save', {
      payloadJson: JSON.stringify(schedule),
    });
  }
  const res = await fetchForecastApi('/api/forecast/schedule', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(schedule),
  });
  return (await res.json()) as ForecastScheduleState;
}

export async function triggerScheduledForecastNow(): Promise<{
  jobId: string;
  job?: ForecastScheduleJobSpec;
}> {
  if (hasBackend()) {
    return await invoke<{ jobId: string; job?: ForecastScheduleJobSpec }>(
      'forecast_schedule_trigger',
      {},
    );
  }
  const res = await fetchForecastApi('/api/forecast/schedule/trigger', {
    method: 'POST',
  });
  return (await res.json()) as { jobId: string; job?: ForecastScheduleJobSpec };
}

export async function acknowledgeForecastAlerts(ids?: string[]): Promise<ForecastScheduleState> {
  if (hasBackend()) {
    return await invoke<ForecastScheduleState>('forecast_alerts_ack', {
      ids: ids ?? null,
    });
  }
  const res = await fetchForecastApi('/api/forecast/alerts/ack', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(ids && ids.length > 0 ? { ids } : {}),
  });
  return (await res.json()) as ForecastScheduleState;
}

const EXPOSURES_STORAGE_KEY = 'colm_forecast_exposures_v1';

export function loadLocalExposures(): ForecastExposurePoint[] {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return [];
    const raw = window.localStorage.getItem(EXPOSURES_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as ForecastExposurePoint[]) : [];
  } catch {
    return [];
  }
}

export function saveLocalExposures(exposures: ForecastExposurePoint[]): void {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return;
    window.localStorage.setItem(EXPOSURES_STORAGE_KEY, JSON.stringify(exposures));
  } catch {
    // Ignore localStorage quota or SSR environments
  }
}

export async function fetchForecastExposures(): Promise<ForecastExposurePoint[]> {
  try {
    if (hasBackend()) {
      const items = await invoke<ForecastExposurePoint[]>('forecast_exposures_get', {
        runsDir: null,
      });
      if (Array.isArray(items) && items.length > 0) {
        saveLocalExposures(items);
        return items;
      }
      const local = loadLocalExposures();
      if (local.length > 0) return local;
      return Array.isArray(items) ? items : [];
    }
    const res = await fetchForecastApi('/api/forecast/exposures');
    const items = (await res.json()) as ForecastExposurePoint[];
    if (Array.isArray(items)) {
      if (items.length > 0) {
        saveLocalExposures(items);
        return items;
      }
      // If server store is genuinely empty, respect server state unless offline
      saveLocalExposures([]);
      return items;
    }
    return loadLocalExposures();
  } catch {
    return loadLocalExposures();
  }
}

export async function saveForecastExposures(
  exposures: ForecastExposurePoint[],
): Promise<ForecastExposurePoint[]> {
  saveLocalExposures(exposures);
  try {
    if (hasBackend()) {
      const saved = await invoke<ForecastExposurePoint[]>('forecast_exposures_save', {
        payloadJson: JSON.stringify(exposures),
        runsDir: null,
      });
      if (Array.isArray(saved)) {
        saveLocalExposures(saved);
        return saved;
      }
      return exposures;
    }
    const res = await fetchForecastApi('/api/forecast/exposures', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(exposures),
    });
    const saved = (await res.json()) as ForecastExposurePoint[];
    if (Array.isArray(saved)) {
      saveLocalExposures(saved);
      return saved;
    }
    return exposures;
  } catch {
    return exposures;
  }
}

const OBSERVATIONS_STORAGE_KEY = 'colm_forecast_observations_v1';

export function loadLocalObservations(): ForecastObservationRecord[] {
  if (typeof window === 'undefined') return [];
  try {
    const raw = window.localStorage.getItem(OBSERVATIONS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as ForecastObservationRecord[]) : [];
  } catch {
    return [];
  }
}

export function saveLocalObservations(items: ForecastObservationRecord[]): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(OBSERVATIONS_STORAGE_KEY, JSON.stringify(items.slice(0, 120)));
  } catch {
    // Ignore localStorage quota or SSR environments
  }
}

export async function fetchForecastObservations(): Promise<ForecastObservationRecord[]> {
  try {
    if (hasBackend()) {
      const items = await invoke<ForecastObservationRecord[]>('forecast_observations_get', {
        runsDir: null,
      });
      if (Array.isArray(items) && items.length > 0) {
        saveLocalObservations(items);
        return items;
      }
      const local = loadLocalObservations();
      if (local.length > 0) return local;
      return Array.isArray(items) ? items : [];
    }
    const res = await fetchForecastApi('/api/forecast/observations');
    const items = (await res.json()) as ForecastObservationRecord[];
    if (Array.isArray(items)) {
      saveLocalObservations(items);
      return items;
    }
    return loadLocalObservations();
  } catch {
    return loadLocalObservations();
  }
}

function upsertObservationCache(record: ForecastObservationRecord): ForecastObservationRecord[] {
  const prev = loadLocalObservations().filter((o) => o.stationKey !== record.stationKey);
  const next = [record, ...prev].slice(0, 120);
  saveLocalObservations(next);
  return next;
}

export async function saveForecastObservation(
  record: ForecastObservationRecord,
): Promise<ForecastObservationRecord> {
  upsertObservationCache(record);
  try {
    if (hasBackend()) {
      const saved = await invoke<ForecastObservationRecord>('forecast_observation_save', {
        payloadJson: JSON.stringify(record),
        runsDir: null,
      });
      if (saved && saved.stationKey) {
        upsertObservationCache(saved);
        return saved;
      }
      return record;
    }
    const res = await fetchForecastApi('/api/forecast/observations', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(record),
    });
    const saved = (await res.json()) as ForecastObservationRecord;
    if (saved && saved.stationKey) {
      upsertObservationCache(saved);
      return saved;
    }
    return record;
  } catch {
    return record;
  }
}

export async function deleteForecastObservation(stationKey: string): Promise<void> {
  const next = loadLocalObservations().filter((o) => o.stationKey !== stationKey);
  saveLocalObservations(next);
  try {
    if (hasBackend()) {
      await invoke<boolean>('forecast_observation_delete', {
        stationKey,
        runsDir: null,
      });
      return;
    }
    await fetchForecastApi(`/api/forecast/observations/${encodeURIComponent(stationKey)}`, {
      method: 'DELETE',
    });
  } catch {
    // Ignore offline fallback delete error
  }
}
