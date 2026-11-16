import test from 'node:test';
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import {
  deletePersistedForecastRun,
  executeForecastSimulation,
  listPersistedForecastRuns,
  persistForecastRun,
} from './forecast-api';
import {
  buildForecastModelCatalog,
  DEFAULT_FORECAST_CONFIG,
  loadSavedForecastRuns,
  type ForecastReport,
} from './forecast-model';

// Persistence only needs identity and the report payload; keep physical output opaque here.
const report = {
  generated_at_iso: '2026-11-16T00:00:00Z',
  site_name: 'Persistence regression',
  summary: { hydro_coupled: true },
  series: { epoch_s: [1794787200], colm_rnof_mm_h: [3.5] },
} as ForecastReport;
const input = {
  config: DEFAULT_FORECAST_CONFIG,
  modelName: 'CoLM',
  initMode: 'warm_spinup' as const,
  hazardsFocus: DEFAULT_FORECAST_CONFIG.hazardsFocus,
  report,
};

for (const runtime of ['desktop', 'web'] as const) {
  test(`${runtime} persistence rejects archive failures and retains the recovery report`, async () => {
    const originalWindow = Object.getOwnPropertyDescriptor(globalThis, 'window');
    const originalFetch = globalThis.fetch;
    const storage = new Map<string, string>();
    let fail = true;
    let unlistened = 0;
    const calls: string[] = [];
    const error = 'Unable to archive restart snapshot';
    const invoke = async (command: string, args?: Record<string, unknown>) => {
      calls.push(command);
      if (command === 'run_forecast_analysis') return report;
      if (fail) throw new Error(error);
      if (command === 'forecast_run_delete') return { deleted: false };
      if (command === 'forecast_run_save') return { summary: { id: args?.id } };
      return [];
    };
    Object.defineProperty(globalThis, 'window', {
      configurable: true,
      value: {
        location: { search: '' },
        localStorage: {
          getItem: (key: string) => storage.get(key) ?? null,
          setItem: (key: string, value: string) => storage.set(key, value),
        },
        ...(runtime === 'desktop'
          ? {
              __TAURI__: {
                core: { invoke },
                event: {
                  listen: async () => () => {
                    unlistened += 1;
                  },
                },
              },
            }
          : {}),
      },
    });
    globalThis.fetch = async (_url, init) => {
      calls.push(init?.method ?? 'GET');
      if (fail) return new Response(JSON.stringify({ error }), { status: 400 });
      const body =
        init?.method === 'POST'
          ? { summary: { id: JSON.parse(String(init.body)).id } }
          : init?.method === 'DELETE'
            ? { deleted: false }
            : [];
      return new Response(JSON.stringify(body), { status: 200 });
    };
    try {
      await assert.rejects(persistForecastRun(input), /Unable to archive restart snapshot/);
      const recovery = loadSavedForecastRuns();
      assert.equal(recovery.length, 1);
      assert.deepEqual(recovery[0].report, report);
      assert.deepEqual(await listPersistedForecastRuns(), recovery);
      await assert.rejects(
        deletePersistedForecastRun(recovery[0].runId),
        /Unable to archive restart snapshot/,
      );
      assert.deepEqual(loadSavedForecastRuns(), recovery);
      if (runtime === 'desktop') {
        await assert.rejects(
          executeForecastSimulation({
            config: DEFAULT_FORECAST_CONFIG,
            model: buildForecastModelCatalog([], null)[0],
            sourceLabel: 'IFS',
            dstPath: '/tmp/persistence.nc',
            lat: 23,
            lon: 113,
          }),
          /Unable to archive restart snapshot/,
        );
        assert.equal(unlistened, 1);
        assert(calls.includes('run_forecast_analysis'));
      }
      fail = false;
      // Backend absence is a successful delete response, not a storage failure.
      await assert.doesNotReject(deletePersistedForecastRun(recovery[0].runId));
      const saved = await persistForecastRun(input);
      assert.equal(saved.id, loadSavedForecastRuns()[0].runId);
      assert(calls.includes(runtime === 'desktop' ? 'forecast_run_save' : 'POST'));
    } finally {
      globalThis.fetch = originalFetch;
      if (originalWindow) Object.defineProperty(globalThis, 'window', originalWindow);
      else Reflect.deleteProperty(globalThis, 'window');
    }
  });
}

test('history deletion preserves the visible record and cache until backend success', async () => {
  const source = readFileSync(new URL('./ForecastFlow.tsx', import.meta.url), 'utf8');
  const handler = source
    .slice(
      source.indexOf('  const handleDeleteRun ='),
      source.indexOf('  const handleSaveSchedule ='),
    )
    .replace('(runId: string)', '(runId)');
  const calls: string[] = [];
  let fail = true;
  const env = {
    compareRunId: 'recovery',
    setErrorMsg: (message: string | null) => calls.push(`error:${message}`),
    deletePersistedForecastRun: async () => {
      calls.push('backend');
      if (fail) throw new Error('archive failed');
    },
    setCompareRunId: () => calls.push('comparison'),
    removeSavedForecastRun: () => {
      calls.push('cache');
      return [];
    },
    setSavedRuns: () => calls.push('visible'),
    listPersistedForecastRuns: async () => {
      calls.push('refresh');
      return [];
    },
    errorText: (error: Error) => error.message,
  };
  const remove = new Function(...Object.keys(env), `${handler}; return handleDeleteRun;`)(
    ...Object.values(env),
  );
  await remove('recovery');
  assert.deepEqual(calls, ['error:null', 'backend', 'error:archive failed']);
  fail = false;
  calls.length = 0;
  await remove('recovery');
  assert.deepEqual(calls, [
    'error:null',
    'backend',
    'comparison',
    'cache',
    'visible',
    'refresh',
    'visible',
  ]);
});
