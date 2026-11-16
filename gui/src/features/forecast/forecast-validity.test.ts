import test from 'node:test';
import assert from 'node:assert/strict';
import {
  buildRegionalScalarField,
  formatLayerValue,
  maskInvalidColmValues,
  regionalCellValueAtHour,
  type ForecastReport,
  type RegionalCellSummary,
} from './forecast-model';

// Only the fields consumed by the map sampling path are needed for this regression.
function fixture() {
  const cell = {
    iy: 0,
    ix: 0,
    lat: 30,
    lon: 115,
    colm_runoff_peak_mm_h: 8,
    soil_sat_peak_pct: 75,
    cell_series: {
      precip_mm_h: [3, 4],
      runoff_mm_h: [0, 8],
      soil_sat_pct: [45, 75],
      temp_c: [12, 13],
      wind_ms: [2, 3],
    },
  } as RegionalCellSummary;
  const report = {
    series: { epoch_s: [100, 200], colm_valid_from_epoch_s: 200 },
    regional: {
      ny: 1,
      nx: 2,
      cells: [cell, { ...cell, ix: 1, lon: 115.1 }],
    },
  } as ForecastReport;
  return { cell, report };
}

test('warm restart map hides unavailable physics while preserving weather and peak summaries', () => {
  const { cell, report } = fixture();
  for (const layer of [
    'runoff',
    'soil_sat',
    'discharge',
    'inundation',
    'fos',
    'snow',
    'risk',
    'flash_flood',
  ] as const) {
    const value = regionalCellValueAtHour(cell, layer, 0, 'instant', report);
    assert.ok(Number.isNaN(value), layer);
    assert.equal(formatLayerValue(layer, value), '—');
  }
  assert.equal(regionalCellValueAtHour(cell, 'precip', 0, 'instant', report), 3);
  assert.equal(regionalCellValueAtHour(cell, 'temp', 0, 'instant', report), 12);
  assert.equal(regionalCellValueAtHour(cell, 'wind', 0, 'instant', report), 2);
  assert.equal(regionalCellValueAtHour(cell, 'runoff', 1, 'instant', report), 8);
  assert.equal(regionalCellValueAtHour(cell, 'runoff', 0, 'peak', report), 8);
  assert.equal(
    buildRegionalScalarField({ report, layer: 'runoff', hourIdx: 0, valueMode: 'instant' }),
    null,
  );
  assert.ok(
    buildRegionalScalarField({ report, layer: 'precip', hourIdx: 0, valueMode: 'instant' }),
  );
  assert.ok(
    buildRegionalScalarField({ report, layer: 'runoff', hourIdx: 1, valueMode: 'instant' }),
  );
});

test('chart gaps end exactly at the valid epoch and older reports keep their values', () => {
  const { cell, report } = fixture();
  assert.deepEqual(maskInvalidColmValues(report.series, [0, 8]), [null, 8]);
  delete report.series.colm_valid_from_epoch_s;
  assert.deepEqual(maskInvalidColmValues(report.series, [0, 8]), [0, 8]);
  assert.equal(regionalCellValueAtHour(cell, 'runoff', 0, 'instant', report), 0);
});

test('map uses each cell validity boundary before the regional fallback', () => {
  const { cell, report } = fixture();
  cell.cell_series!.colm_valid_from_epoch_s = 100;
  assert.equal(regionalCellValueAtHour(cell, 'runoff', 0, 'instant', report), 0);
  cell.cell_series!.colm_valid_from_epoch_s = 300;
  assert.ok(Number.isNaN(regionalCellValueAtHour(cell, 'runoff', 1, 'instant', report)));
});
