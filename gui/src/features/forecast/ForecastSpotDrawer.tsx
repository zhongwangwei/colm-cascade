import { useMemo, useState } from 'react';
import type uPlot from 'uplot';
import { ForecastLineChart, type ForecastSeriesSpec, type ThresholdLine } from './ForecastCharts';
import {
  alignBaselineSeriesToTarget,
  buildCellSpotSeries,
  buildWindyStripColumns,
  extractSpotSoilProfile,
  findOutletCell,
  formatSignedDelta,
  igbpLandtypeLabel,
  severityLabel,
  type ComparisonAlignMode,
  type ForecastReport,
  type ForecastSeries,
  type RegionalCellSummary,
  type WindyWeatherIcon,
} from './forecast-model';
import { exportForecastText } from './forecast-api';

export type SpotChartTab = 'hydro' | 'soil_fos' | 'soil_profile' | 'energy_snow' | 'forcing';
export type SpotTargetKind = 'cell' | 'outlet' | 'domain';

function soilMoistureColor(satPct: number): string {
  const s = Math.max(0, Math.min(100, satPct));
  if (s >= 88) return '#1d4ed8';
  if (s >= 72) return '#0284c7';
  if (s >= 56) return '#38bdf8';
  if (s >= 38) return '#eab308';
  return '#d97706';
}

function soilTempColor(tempC: number): string {
  if (tempC < 0) return '#38bdf8';
  if (tempC < 6) return '#06b6d4';
  if (tempC < 12) return '#2dd4bf';
  if (tempC < 18) return '#facc15';
  if (tempC < 24) return '#fb923c';
  return '#ef4444';
}

function weatherGlyph(icon: WindyWeatherIcon): string {
  switch (icon) {
    case 'snow':
      return '❄️';
    case 'storm':
      return '⛈️';
    case 'heavy_rain':
      return '🌧️';
    case 'rain':
      return '🌦️';
    case 'cloudy':
      return '☁️';
    case 'partly':
      return '⛅';
    default:
      return '☀️';
  }
}

export type ForecastSpotDrawerProps = {
  en: boolean;
  theme: 'light' | 'dark';
  report: ForecastReport;
  selectedCell: RegionalCellSummary | null;
  activeHourIdx: number;
  expanded: boolean;
  onToggleExpanded: () => void;
  onSelectCell: (cell: RegionalCellSummary | null) => void;
  onHourChange: (hourIdx: number) => void;
  compareReport?: ForecastReport | null;
  compareLabel?: string | null;
  compareAlignMode?: ComparisonAlignMode;
};

export default function ForecastSpotDrawer({
  en,
  theme,
  report,
  selectedCell,
  activeHourIdx,
  expanded,
  onToggleExpanded,
  onSelectCell,
  onHourChange,
  compareReport = null,
  compareLabel = null,
  compareAlignMode = 'epoch',
}: ForecastSpotDrawerProps) {
  const [chartTab, setChartTab] = useState<SpotChartTab>('hydro');
  const [targetMode, setTargetMode] = useState<SpotTargetKind>(selectedCell ? 'cell' : 'domain');
  const [soilHeatmapMode, setSoilHeatmapMode] = useState<'moisture' | 'temp'>('moisture');
  const [hoveredProfileCell, setHoveredProfileCell] = useState<{
    layerIdx: number;
    hourIdx: number;
  } | null>(null);

  const reg = report.regional ?? null;
  const outletCell = useMemo(() => (reg ? findOutletCell(reg) : null), [reg]);

  // If parent explicitly clicks a grid cell on map, focus it smoothly
  const activeTargetKind: SpotTargetKind = selectedCell
    ? 'cell'
    : targetMode === 'outlet' && outletCell
      ? 'outlet'
      : 'domain';

  const targetCell: RegionalCellSummary | null =
    activeTargetKind === 'cell' ? selectedCell : activeTargetKind === 'outlet' ? outletCell : null;

  const targetSeries: ForecastSeries = useMemo(() => {
    if (targetCell) return buildCellSpotSeries(report, targetCell);
    return report.series;
  }, [report, targetCell]);

  const stripCols = useMemo(
    () => buildWindyStripColumns(targetSeries, report.summary, 40),
    [targetSeries, report.summary],
  );

  // Day-group header spans for the Windy horizontal strip
  const daySpans = useMemo(() => {
    const groups: { dayKey: string; count: number }[] = [];
    for (const col of stripCols) {
      const prev = groups[groups.length - 1];
      if (prev && prev.dayKey === col.dayKey) {
        prev.count += 1;
      } else {
        groups.push({ dayKey: col.dayKey, count: 1 });
      }
    }
    return groups;
  }, [stripCols]);

  const closestStripHour = useMemo(() => {
    if (!stripCols.length) return -1;
    let best = stripCols[0].hourIndex;
    let bestDiff = Math.abs(best - activeHourIdx);
    for (const c of stripCols) {
      const d = Math.abs(c.hourIndex - activeHourIdx);
      if (d < bestDiff) {
        bestDiff = d;
        best = c.hourIndex;
      }
    }
    return best;
  }, [stripCols, activeHourIdx]);

  const routed = useMemo(() => targetSeries.routed_discharge_m3s ?? [], [targetSeries]);
  const slopeFos = useMemo(() => targetSeries.min_slope_fos ?? [], [targetSeries]);
  const colmRnof = useMemo(() => targetSeries.colm_rnof_mm_h ?? [], [targetSeries]);
  const colmSoilSat = useMemo(() => targetSeries.colm_soil_sat_pct ?? [], [targetSeries]);
  const colmSurf = useMemo(() => targetSeries.colm_h2osoi_surf_m3m3 ?? [], [targetSeries]);
  const colmQinfl = useMemo(() => targetSeries.colm_qinfl_mm_h ?? [], [targetSeries]);
  const colmScv = useMemo(() => targetSeries.colm_scv_mm ?? [], [targetSeries]);
  const colmTgrnd = useMemo(() => targetSeries.colm_t_grnd_c ?? [], [targetSeries]);
  const colmRnet = useMemo(() => targetSeries.colm_rnet_w_m2 ?? [], [targetSeries]);
  const precipP10 = useMemo(() => targetSeries.precip_p10_mm_h ?? [], [targetSeries]);
  const precipP50 = useMemo(() => targetSeries.precip_p50_mm_h ?? [], [targetSeries]);
  const precipP90 = useMemo(() => targetSeries.precip_p90_mm_h ?? [], [targetSeries]);

  const hasHydro = Boolean(routed.length || slopeFos.length || report.summary.hydro_coupled);
  const hasColm = Boolean(report.summary.colm_executed || colmRnof.length > 0);
  const hasEnsemble = Boolean(precipP90.length > 0 && precipP10.length > 0);

  const clampedActiveHour =
    targetSeries.time_iso.length > 0
      ? Math.max(0, Math.min(Math.round(activeHourIdx), targetSeries.time_iso.length - 1))
      : 0;

  const soilProfile = useMemo(
    () => extractSpotSoilProfile(targetSeries, hasColm),
    [targetSeries, hasColm],
  );

  const alignedBaseline = useMemo(
    () =>
      compareReport
        ? alignBaselineSeriesToTarget(
            report,
            targetSeries,
            compareReport,
            targetCell,
            compareAlignMode,
          )
        : null,
    [compareReport, report, targetSeries, targetCell, compareAlignMode],
  );

  const chartConfig = useMemo<{
    data: uPlot.AlignedData;
    seriesSpecs: ForecastSeriesSpec[];
    thresholds: ThresholdLine[];
    leftAxisLabel: string;
    rightAxisLabel?: string;
  }>(() => {
    const t = targetSeries.epoch_s;
    const runoffTotal = hasColm && colmRnof.length ? colmRnof : targetSeries.runoff_proxy_mm_h;
    const satArr = hasColm && colmSoilSat.length ? colmSoilSat : targetSeries.saturation_proxy_pct;

    if (chartTab === 'soil_fos') {
      const specs: ForecastSeriesSpec[] = [
        { label: en ? 'Soil Saturation (%)' : '土壤饱和度 (%)', stroke: '#f59e0b', width: 2 },
      ];
      const seriesData: (number | null)[][] = [satArr];
      const thresholds: ThresholdLine[] = [
        { value: 85, label: en ? '85% Saturated' : '85% 饱和', stroke: '#f97316' },
      ];
      let rightAxisLabel: string | undefined;

      if (slopeFos.length === t.length) {
        specs.push({
          label: en ? 'Slope FoS' : '边坡安全系数 FoS',
          stroke: '#ef4444',
          width: 2.2,
          scale: 'y2',
        });
        seriesData.push(slopeFos);
        thresholds.push({
          value: 1.3,
          label: 'FoS 1.3',
          stroke: '#ef4444',
          scale: 'y2',
        });
        rightAxisLabel = 'FoS';
      } else if (colmSurf.length === t.length) {
        specs.push({
          label: en ? 'Surface θ (m³/m³)' : '表层含水率 (m³/m³)',
          stroke: '#06b6d4',
          width: 1.8,
          scale: 'y2',
        });
        seriesData.push(colmSurf);
        rightAxisLabel = 'm³/m³';
      }
      if (alignedBaseline && alignedBaseline.time_iso.length === t.length) {
        const baseSat = alignedBaseline.colm_soil_sat_pct?.length
          ? alignedBaseline.colm_soil_sat_pct
          : alignedBaseline.saturation_proxy_pct;
        if (baseSat.length === t.length) {
          specs.push({
            label: en ? 'Baseline Sat (%)' : '基准饱和度 (%)',
            stroke: '#a855f7',
            dash: [5, 4],
            width: 1.7,
          });
          seriesData.push(baseSat);
        }
      }
      return {
        data: [t, ...seriesData] as uPlot.AlignedData,
        seriesSpecs: specs,
        thresholds,
        leftAxisLabel: '%',
        rightAxisLabel,
      };
    }

    if (chartTab === 'energy_snow') {
      const specs: ForecastSeriesSpec[] = [
        {
          label: en ? 'Snow SWE (mm)' : '积雪当量 SCV (mm)',
          stroke: '#38bdf8',
          fill: 'rgba(56,189,248,0.16)',
          width: 2,
        },
        {
          label: en ? 'Ground Temp (°C)' : '地表温度 T_grnd (°C)',
          stroke: '#fb923c',
          width: 1.8,
          scale: 'y2',
        },
      ];
      const scv = colmScv.length ? colmScv : t.map(() => 0);
      const tgrnd = colmTgrnd.length ? colmTgrnd : targetSeries.temp_c;
      const thresholds: ThresholdLine[] = [
        { value: 0, label: '0°C', stroke: '#38bdf8', scale: 'y2' },
      ];
      const seriesList: (number | null)[][] = [scv, tgrnd];
      let rightAxisLabel = '°C';
      if (colmRnet.length === t.length) {
        specs.push({
          label: en ? 'Net Rad Rnet (W/m²)' : '净辐射 Rnet (W/m²)',
          stroke: '#eab308',
          dash: [4, 3],
          width: 1.4,
          scale: 'y2',
        });
        seriesList.push(colmRnet);
        rightAxisLabel = '°C / W·m⁻²';
      }
      if (alignedBaseline && alignedBaseline.time_iso.length === t.length) {
        const baseTgrnd = alignedBaseline.colm_t_grnd_c?.length
          ? alignedBaseline.colm_t_grnd_c
          : alignedBaseline.temp_c;
        if (baseTgrnd.length === t.length) {
          specs.push({
            label: en ? 'Baseline T_grnd (°C)' : '基准地表温度 (°C)',
            stroke: '#a855f7',
            dash: [5, 4],
            width: 1.7,
            scale: 'y2',
          });
          seriesList.push(baseTgrnd);
        }
      }
      return {
        data: [t, ...seriesList] as uPlot.AlignedData,
        seriesSpecs: specs,
        thresholds,
        leftAxisLabel: 'mm',
        rightAxisLabel,
      };
    }

    if (chartTab === 'forcing') {
      if (hasEnsemble) {
        const specs: ForecastSeriesSpec[] = [
          { label: 'P90 (mm/h)', stroke: '#f43f5e', dash: [4, 3], width: 1.6 },
          {
            label: 'P50 Median (mm/h)',
            stroke: '#0ea5e9',
            fill: 'rgba(14,165,233,0.16)',
            width: 2.2,
          },
          { label: 'P10 (mm/h)', stroke: '#94a3b8', dash: [3, 3], width: 1.4 },
        ];
        const seriesList: (number | null)[][] = [
          precipP90,
          precipP50.length ? precipP50 : targetSeries.precip_mm_h,
          precipP10,
        ];
        if (alignedBaseline && alignedBaseline.precip_mm_h.length === t.length) {
          specs.push({
            label: en ? 'Baseline Precip (mm/h)' : '基准降水 (mm/h)',
            stroke: '#a855f7',
            dash: [5, 4],
            width: 1.7,
          });
          seriesList.push(alignedBaseline.precip_mm_h);
        }
        return {
          data: [t, ...seriesList] as uPlot.AlignedData,
          seriesSpecs: specs,
          thresholds: [],
          leftAxisLabel: 'mm/h',
        };
      }
      const specs: ForecastSeriesSpec[] = [
        { label: en ? 'Air Temp (°C)' : '气温 (°C)', stroke: '#f97316', width: 2 },
        { label: en ? 'Wind 10m (m/s)' : '风速 (m/s)', stroke: '#22d3ee', width: 1.6 },
        { label: en ? 'RH (%)' : '相对湿度 (%)', stroke: '#818cf8', width: 1.4, scale: 'y2' },
      ];
      const seriesList: (number | null)[][] = [
        targetSeries.temp_c,
        targetSeries.wind_ms,
        targetSeries.rh_pct,
      ];
      if (alignedBaseline && alignedBaseline.temp_c.length === t.length) {
        specs.push({
          label: en ? 'Baseline Temp (°C)' : '基准气温 (°C)',
          stroke: '#a855f7',
          dash: [5, 4],
          width: 1.7,
        });
        seriesList.push(alignedBaseline.temp_c);
      }
      return {
        data: [t, ...seriesList] as uPlot.AlignedData,
        seriesSpecs: specs,
        thresholds: [{ value: 0, label: '0°C', stroke: '#38bdf8' }],
        leftAxisLabel: '°C / m·s⁻¹',
        rightAxisLabel: '%',
      };
    }

    // Default 'hydro' tab: Precipitation + CoLM Runoff + D8 Routed Discharge
    const specs: ForecastSeriesSpec[] = [
      {
        label: en ? 'Precip (mm/h)' : '降水强迫 (mm/h)',
        stroke: '#38bdf8',
        fill: 'rgba(56,189,248,0.18)',
        width: 2,
      },
      {
        label: hasColm
          ? en
            ? 'CoLM Runoff (mm/h)'
            : 'CoLM 总产流 (mm/h)'
          : en
            ? 'Runoff Proxy (mm/h)'
            : '产流估算 (mm/h)',
        stroke: '#10b981',
        width: 2,
      },
    ];
    const seriesList: number[][] = [targetSeries.precip_mm_h, runoffTotal];
    let rightAxisLabel: string | undefined;

    if (routed.length === t.length) {
      specs.push({
        label: en ? 'Routed Q (m³/s)' : 'D8 汇流流量 (m³/s)',
        stroke: '#f59e0b',
        width: 2.2,
        scale: 'y2',
      });
      seriesList.push(routed);
      rightAxisLabel = 'm³/s';
    } else if (hasColm && colmQinfl.length === t.length) {
      specs.push({
        label: en ? 'Infiltration (mm/h)' : '土壤下渗 (mm/h)',
        stroke: '#a78bfa',
        dash: [4, 2],
        width: 1.5,
      });
      seriesList.push(colmQinfl);
    }

    if (alignedBaseline && alignedBaseline.time_iso.length === t.length) {
      if (
        routed.length === t.length &&
        alignedBaseline.routed_discharge_m3s &&
        alignedBaseline.routed_discharge_m3s.length === t.length
      ) {
        specs.push({
          label: en ? 'Baseline Q (m³/s)' : '基准流量 Q (m³/s)',
          stroke: '#a855f7',
          dash: [5, 4],
          width: 1.7,
          scale: 'y2',
        });
        seriesList.push(alignedBaseline.routed_discharge_m3s);
      } else {
        const baseRunoff = alignedBaseline.colm_rnof_mm_h?.length
          ? alignedBaseline.colm_rnof_mm_h
          : alignedBaseline.runoff_proxy_mm_h;
        if (baseRunoff.length === t.length) {
          specs.push({
            label: en ? 'Baseline Runoff (mm/h)' : '基准产流 (mm/h)',
            stroke: '#a855f7',
            dash: [5, 4],
            width: 1.7,
          });
          seriesList.push(baseRunoff);
        }
      }
    }

    return {
      data: [t, ...seriesList] as uPlot.AlignedData,
      seriesSpecs: specs,
      thresholds: [],
      leftAxisLabel: 'mm/h',
      rightAxisLabel,
    };
  }, [
    chartTab,
    targetSeries,
    alignedBaseline,
    hasColm,
    hasEnsemble,
    en,
    routed,
    slopeFos,
    colmRnof,
    colmSoilSat,
    colmSurf,
    colmQinfl,
    colmScv,
    colmTgrnd,
    colmRnet,
    precipP10,
    precipP50,
    precipP90,
  ]);

  const handleExportSpotCsv = async () => {
    const header = [
      'time_iso',
      'temp_c',
      'precip_mm_h',
      'runoff_mm_h',
      'soil_sat_pct',
      'wind_ms',
      'routed_discharge_m3s',
      'slope_fos',
    ].join(',');
    const runoffArr = hasColm && colmRnof.length ? colmRnof : targetSeries.runoff_proxy_mm_h;
    const satArr = hasColm && colmSoilSat.length ? colmSoilSat : targetSeries.saturation_proxy_pct;
    const rows = targetSeries.time_iso.map((iso, i) =>
      [
        iso,
        targetSeries.temp_c[i] ?? '',
        targetSeries.precip_mm_h[i] ?? '',
        runoffArr[i] ?? '',
        satArr[i] ?? '',
        targetSeries.wind_ms[i] ?? '',
        routed[i] ?? '',
        slopeFos[i] ?? '',
      ].join(','),
    );
    const label = targetCell ? `cell_${targetCell.iy}_${targetCell.ix}` : report.site_name;
    await exportForecastText({
      suggestedName: `${label}_spot_forecast.csv`,
      content: `${header}\n${rows.join('\n')}\n`,
      mimeType: 'text/csv;charset=utf-8',
      title: en ? 'Export Spot Time Series CSV' : '导出点位逐时模拟过程 CSV',
    });
  };

  return (
    <section
      className={`wf-spot-drawer ${expanded ? 'is-expanded' : 'is-collapsed'}`}
      data-testid="forecast-spot-drawer"
    >
      {/* Header Bar with Target Switcher */}
      <div className="wf-spot-header">
        <div className="wf-spot-targets">
          {selectedCell && (
            <button
              type="button"
              className={`wf-target-tab ${activeTargetKind === 'cell' ? 'is-active' : ''}`}
              onClick={() => setTargetMode('cell')}
              data-testid="spot-tab-selected-cell"
            >
              📍 {en ? 'Grid' : '格点'} ({selectedCell.iy},{selectedCell.ix}) ·{' '}
              {selectedCell.lat.toFixed(2)}°N, {selectedCell.lon.toFixed(2)}°E
            </button>
          )}
          {outletCell && (
            <button
              type="button"
              className={`wf-target-tab ${activeTargetKind === 'outlet' ? 'is-active' : ''}`}
              onClick={() => {
                onSelectCell(null);
                setTargetMode('outlet');
              }}
              data-testid="spot-tab-outlet"
            >
              🌊 {en ? 'Catchment Outlet' : '流域出口'} ({outletCell.iy},{outletCell.ix})
            </button>
          )}
          <button
            type="button"
            className={`wf-target-tab ${activeTargetKind === 'domain' ? 'is-active' : ''}`}
            onClick={() => {
              onSelectCell(null);
              setTargetMode('domain');
            }}
            data-testid="spot-tab-domain"
          >
            🌐{' '}
            {reg
              ? en
                ? 'Domain Mean'
                : '全域均值'
              : `${report.site_name} (${report.latitude.toFixed(2)}°, ${report.longitude.toFixed(2)}°)`}
          </button>
        </div>

        {/* Cell Physical Metadata Strip */}
        <div className="wf-spot-meta">
          {targetCell ? (
            <>
              <span className={`wf-risk-pill is-${targetCell.overall_level}`}>
                {severityLabel(targetCell.overall_level, en)} ·{' '}
                {targetCell.overall_score.toFixed(0)}
              </span>
              {targetCell.elevation_m != null && (
                <span>⛰ {targetCell.elevation_m.toFixed(0)}m</span>
              )}
              {targetCell.slope_deg != null && targetCell.slope_deg > 0 && (
                <span>∠ {targetCell.slope_deg.toFixed(1)}°</span>
              )}
              {targetCell.drainage_area_km2 != null && targetCell.drainage_area_km2 > 0 && (
                <span>💧 {targetCell.drainage_area_km2.toFixed(0)} km²</span>
              )}
              {targetCell.landtype != null && (
                <span>{igbpLandtypeLabel(targetCell.landtype, en)}</span>
              )}
            </>
          ) : (
            <>
              <span className="wf-risk-pill is-normal">{report.source_label}</span>
              <span>
                ΣP: {report.summary.forecast_precip_total_mm.toFixed(1)} mm ·{' '}
                {report.summary.colm_executed ? 'CoLM-rs ✓' : 'Proxy'}
                {report.summary.hydro_coupled ? ' · CoLM-Hydro D8 ✓' : ''}
              </span>
            </>
          )}
          {alignedBaseline &&
            compareReport &&
            (() => {
              const pDelta =
                (targetSeries.precip_mm_h[clampedActiveHour] ?? 0) -
                (alignedBaseline.precip_mm_h[clampedActiveHour] ?? 0);
              const qBase = alignedBaseline.routed_discharge_m3s;
              const useQ = Boolean(
                hasHydro &&
                routed.length === targetSeries.time_iso.length &&
                qBase &&
                qBase.length === targetSeries.time_iso.length,
              );
              const secondDelta = useQ
                ? `ΔQ ${formatSignedDelta('discharge', (routed[clampedActiveHour] ?? 0) - (qBase?.[clampedActiveHour] ?? 0))} m³/s`
                : `ΔR ${formatSignedDelta(
                    'runoff',
                    ((hasColm && colmRnof.length ? colmRnof : targetSeries.runoff_proxy_mm_h)[
                      clampedActiveHour
                    ] ?? 0) -
                      ((alignedBaseline.colm_rnof_mm_h?.length
                        ? alignedBaseline.colm_rnof_mm_h
                        : alignedBaseline.runoff_proxy_mm_h)[clampedActiveHour] ?? 0),
                  )} mm/h`;
              return (
                <span className="wf-compare-badge" data-testid="spot-compare-badge">
                  ⚖ vs {compareLabel ?? compareReport.source_label} · ΔP{' '}
                  {formatSignedDelta('precip', pDelta)} mm/h · {secondDelta}
                </span>
              );
            })()}
        </div>

        <div className="wf-spot-actions">
          <button type="button" className="wf-btn-ghost" onClick={() => void handleExportSpotCsv()}>
            ⬇ CSV
          </button>
          <button
            type="button"
            className="wf-btn-ghost"
            onClick={onToggleExpanded}
            data-testid="toggle-spot-drawer"
          >
            {expanded
              ? en
                ? '▼ Collapse'
                : '▼ 收起详情'
              : en
                ? '▲ Spot Forecast'
                : '▲ 展开逐时详情'}
          </button>
        </div>
      </div>

      {/* Expandable Windy Strip + uPlot Physical Curves */}
      {expanded && (
        <div className="wf-spot-body">
          {/* Row 1: Windy-style Multi-Variable Horizontal Time-Strip */}
          <div className="wf-windy-strip-wrap" data-testid="windy-time-strip">
            <table className="wf-windy-strip">
              <thead>
                <tr className="wf-strip-days">
                  <th className="wf-strip-label">{en ? 'Day' : '日期'}</th>
                  {daySpans.map((g, i) => (
                    <th key={`${g.dayKey}-${i}`} colSpan={g.count} className="wf-strip-day-cell">
                      {g.dayKey}
                    </th>
                  ))}
                </tr>
                <tr className="wf-strip-hours">
                  <th className="wf-strip-label">{en ? 'Hour' : '时刻'}</th>
                  {stripCols.map((col) => {
                    const isActive = col.hourIndex === closestStripHour;
                    return (
                      <th
                        key={col.hourIndex}
                        className={`wf-strip-hour-cell ${col.isT0 ? 'is-t0' : ''} ${col.isPeak ? 'is-peak' : ''} ${isActive ? 'is-active' : ''}`}
                      >
                        <button
                          type="button"
                          onClick={() => onHourChange(col.hourIndex)}
                          title={`${col.timeIso}`}
                          data-testid={`windy-col-${col.hourIndex}`}
                        >
                          {col.isT0 ? 'T0' : col.hourLabel.slice(0, 2)}
                        </button>
                      </th>
                    );
                  })}
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td className="wf-strip-label">{en ? 'Wx' : '天气'}</td>
                  {stripCols.map((col) => (
                    <td
                      key={col.hourIndex}
                      className={`wf-strip-td ${col.hourIndex === closestStripHour ? 'is-active' : ''}`}
                      onClick={() => onHourChange(col.hourIndex)}
                    >
                      {weatherGlyph(col.icon)}
                    </td>
                  ))}
                </tr>
                <tr>
                  <td className="wf-strip-label">{en ? 'Temp °C' : '气温 °C'}</td>
                  {stripCols.map((col) => (
                    <td
                      key={col.hourIndex}
                      className={`wf-strip-td ${col.hourIndex === closestStripHour ? 'is-active' : ''}`}
                      onClick={() => onHourChange(col.hourIndex)}
                    >
                      {col.tempC.toFixed(0)}°
                    </td>
                  ))}
                </tr>
                <tr>
                  <td className="wf-strip-label">{en ? 'Rain mm/h' : '降水 mm/h'}</td>
                  {stripCols.map((col) => (
                    <td
                      key={col.hourIndex}
                      className={`wf-strip-td ${col.precipMmH >= 4 ? 'is-heavy-rain' : col.precipMmH > 0.2 ? 'is-rain' : ''} ${col.hourIndex === closestStripHour ? 'is-active' : ''}`}
                      onClick={() => onHourChange(col.hourIndex)}
                    >
                      {col.precipMmH > 0.05 ? col.precipMmH.toFixed(1) : '·'}
                    </td>
                  ))}
                </tr>
                <tr>
                  <td className="wf-strip-label">{en ? 'Runoff' : '产流 mm/h'}</td>
                  {stripCols.map((col) => (
                    <td
                      key={col.hourIndex}
                      className={`wf-strip-td ${col.runoffMmH >= 2 ? 'is-runoff-hi' : ''} ${col.hourIndex === closestStripHour ? 'is-active' : ''}`}
                      onClick={() => onHourChange(col.hourIndex)}
                    >
                      {col.runoffMmH.toFixed(1)}
                    </td>
                  ))}
                </tr>
                <tr>
                  <td className="wf-strip-label">{en ? 'Soil Sat%' : '饱和度 %'}</td>
                  {stripCols.map((col) => (
                    <td
                      key={col.hourIndex}
                      className={`wf-strip-td ${col.soilSatPct >= 85 ? 'is-sat-hi' : ''} ${col.hourIndex === closestStripHour ? 'is-active' : ''}`}
                      onClick={() => onHourChange(col.hourIndex)}
                    >
                      {col.soilSatPct}%
                    </td>
                  ))}
                </tr>
                <tr>
                  <td className="wf-strip-label">{en ? 'Wind m/s' : '风速 m/s'}</td>
                  {stripCols.map((col) => (
                    <td
                      key={col.hourIndex}
                      className={`wf-strip-td ${col.hourIndex === closestStripHour ? 'is-active' : ''}`}
                      onClick={() => onHourChange(col.hourIndex)}
                      title={
                        col.windDirDeg != null
                          ? `${en ? col.windCardinalEn : col.windCardinalZh} (${Math.round(col.windDirDeg)}°) · ${col.windMs.toFixed(1)} m/s`
                          : `${col.windMs.toFixed(1)} m/s`
                      }
                    >
                      {col.windArrow !== '•' ? `${col.windArrow} ` : ''}
                      {col.windMs.toFixed(0)}
                    </td>
                  ))}
                </tr>
                {hasHydro && (
                  <>
                    <tr>
                      <td className="wf-strip-label">{en ? 'Q m³/s' : '汇流 Q'}</td>
                      {stripCols.map((col) => (
                        <td
                          key={col.hourIndex}
                          className={`wf-strip-td ${col.hourIndex === closestStripHour ? 'is-active' : ''}`}
                          onClick={() => onHourChange(col.hourIndex)}
                        >
                          {col.dischargeM3s != null ? col.dischargeM3s.toFixed(0) : '—'}
                        </td>
                      ))}
                    </tr>
                    <tr>
                      <td className="wf-strip-label">FoS</td>
                      {stripCols.map((col) => (
                        <td
                          key={col.hourIndex}
                          className={`wf-strip-td ${col.slopeFos != null && col.slopeFos < 1.3 ? 'is-fos-low' : ''} ${col.hourIndex === closestStripHour ? 'is-active' : ''}`}
                          onClick={() => onHourChange(col.hourIndex)}
                        >
                          {col.slopeFos != null ? col.slopeFos.toFixed(2) : '—'}
                        </td>
                      ))}
                    </tr>
                  </>
                )}
                <tr>
                  <td className="wf-strip-label">{en ? 'Risk' : '风险条'}</td>
                  {stripCols.map((col) => (
                    <td
                      key={col.hourIndex}
                      className="wf-strip-risk-td"
                      onClick={() => onHourChange(col.hourIndex)}
                    >
                      <span className={`wf-strip-risk-bar is-${col.riskLevel}`} />
                    </td>
                  ))}
                </tr>
              </tbody>
            </table>
          </div>

          {/* Row 2: Synchronized uPlot Deep Physical Process Curves */}
          <div className="wf-spot-chart-panel">
            <div className="wf-chart-subtabs">
              {(
                [
                  ['hydro', en ? 'Hydrology & Runoff' : '水文产汇流'],
                  ['soil_fos', en ? 'Soil Moisture & FoS' : '土壤水与滑坡 FoS'],
                  ['soil_profile', en ? 'Soil Profile (z–t)' : '土壤剖面热力图'],
                  ['energy_snow', en ? 'Snow & Energy' : '融雪与地表能量'],
                  [
                    'forcing',
                    hasEnsemble
                      ? en
                        ? 'Ensemble P10-P90'
                        : '集合 P10–P90 概率'
                      : en
                        ? 'Meteo Forcing'
                        : '气象强迫要素',
                  ],
                ] as [SpotChartTab, string][]
              ).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  data-testid={`spot-chart-tab-${id}`}
                  className={chartTab === id ? 'is-active' : ''}
                  onClick={() => setChartTab(id)}
                >
                  {label}
                </button>
              ))}
            </div>
            <div className="wf-spot-uplot-wrap">
              {chartTab === 'soil_profile' ? (
                (() => {
                  const rows = soilProfile.layerLabels.length;
                  const cols = Math.max(1, targetSeries.time_iso.length);
                  const padL = 56;
                  const padR = 12;
                  const padT = 10;
                  const padB = 22;
                  const plotW = 680 - padL - padR;
                  const plotH = 162 - padT - padB;
                  const rowH = plotH / Math.max(1, rows);
                  const colW = plotW / cols;
                  const t0Idx = report.summary.t0_index ?? 0;
                  const probeL = Math.max(
                    0,
                    Math.min(hoveredProfileCell?.layerIdx ?? 0, Math.max(0, rows - 1)),
                  );
                  const probeH = Math.max(
                    0,
                    Math.min(hoveredProfileCell?.hourIdx ?? clampedActiveHour, cols - 1),
                  );
                  const sourceBadge =
                    soilProfile.sourceKind === 'colm10'
                      ? 'CoLM 10-Layer (0–3.8m)'
                      : soilProfile.sourceKind === 'nwp3'
                        ? 'NWP 3-Layer (0–1m)'
                        : '5-Layer Profile';
                  const probeM = soilProfile.moistureM3m3[probeL]?.[probeH] ?? 0;
                  const probeSat = soilProfile.saturationPct[probeL]?.[probeH] ?? 0;
                  const probeT = soilProfile.tempC[probeL]?.[probeH] ?? 0;
                  const probeIso = (targetSeries.time_iso[probeH] ?? '')
                    .replace('T', ' ')
                    .slice(5, 16);
                  const cursorStroke = theme === 'light' ? '#0f172a' : '#f8fafc';
                  const tickIndices = Array.from(
                    new Set([0, t0Idx, Math.floor(cols / 2), cols - 1]),
                  ).filter((i) => i >= 0 && i < cols);

                  return (
                    <div className="wf-soil-heatmap-wrap" data-testid="soil-profile-heatmap">
                      <div className="wf-soil-heatmap-head">
                        <span className="wf-soil-source-badge">{sourceBadge}</span>
                        <div className="wf-soil-mode-pills">
                          <button
                            type="button"
                            data-testid="soil-heatmap-mode-moisture"
                            className={`wf-pill-btn ${soilHeatmapMode === 'moisture' ? 'is-active' : ''}`}
                            onClick={() => setSoilHeatmapMode('moisture')}
                          >
                            θ / Sat%
                          </button>
                          <button
                            type="button"
                            data-testid="soil-heatmap-mode-temp"
                            className={`wf-pill-btn ${soilHeatmapMode === 'temp' ? 'is-active' : ''}`}
                            onClick={() => setSoilHeatmapMode('temp')}
                          >
                            T_soil °C
                          </button>
                        </div>
                        <span className="wf-soil-probe-readout" data-testid="soil-heatmap-readout">
                          {soilProfile.layerLabels[probeL]} · {probeIso} · {probeM.toFixed(3)} m³/m³
                          ({probeSat.toFixed(0)}%) · {probeT.toFixed(1)}°C
                        </span>
                      </div>
                      <svg
                        viewBox="0 0 680 162"
                        className="wf-soil-heatmap-svg"
                        preserveAspectRatio="none"
                      >
                        {soilProfile.layerLabels.map((label, lIdx) => {
                          const y = padT + lIdx * rowH;
                          return (
                            <g key={label}>
                              <text
                                x={padL - 5}
                                y={y + rowH * 0.5 + 3}
                                textAnchor="end"
                                className="wf-soil-axis-text"
                              >
                                {label}
                              </text>
                              {Array.from({ length: cols }, (_, hIdx) => {
                                const satVal = soilProfile.saturationPct[lIdx]?.[hIdx] ?? 45;
                                const tempVal = soilProfile.tempC[lIdx]?.[hIdx] ?? 12;
                                const fill =
                                  soilHeatmapMode === 'moisture'
                                    ? soilMoistureColor(satVal)
                                    : soilTempColor(tempVal);
                                const isProbe =
                                  hoveredProfileCell?.layerIdx === lIdx &&
                                  hoveredProfileCell?.hourIdx === hIdx;
                                return (
                                  <rect
                                    key={hIdx}
                                    x={padL + hIdx * colW}
                                    y={y}
                                    width={Math.max(1.2, colW + 0.3)}
                                    height={Math.max(2, rowH - 0.8)}
                                    fill={fill}
                                    stroke={isProbe ? cursorStroke : 'none'}
                                    strokeWidth={isProbe ? 1 : 0}
                                    style={{ cursor: 'pointer' }}
                                    onMouseEnter={() =>
                                      setHoveredProfileCell({ layerIdx: lIdx, hourIdx: hIdx })
                                    }
                                    onClick={() => onHourChange(hIdx)}
                                  />
                                );
                              })}
                            </g>
                          );
                        })}
                        {t0Idx >= 0 && t0Idx < cols && (
                          <line
                            x1={padL + (t0Idx + 0.5) * colW}
                            y1={padT}
                            x2={padL + (t0Idx + 0.5) * colW}
                            y2={padT + plotH}
                            stroke="#fbbf24"
                            strokeWidth={1.4}
                            strokeDasharray="3 2"
                            pointerEvents="none"
                          />
                        )}
                        <line
                          x1={padL + (clampedActiveHour + 0.5) * colW}
                          y1={padT}
                          x2={padL + (clampedActiveHour + 0.5) * colW}
                          y2={padT + plotH}
                          stroke={cursorStroke}
                          strokeWidth={1.6}
                          pointerEvents="none"
                        />
                        {tickIndices.map((hIdx) => (
                          <text
                            key={hIdx}
                            x={padL + (hIdx + 0.5) * colW}
                            y={padT + plotH + 14}
                            textAnchor="middle"
                            className="wf-soil-axis-text"
                          >
                            {hIdx === t0Idx
                              ? 'T0'
                              : (targetSeries.time_iso[hIdx] ?? '').slice(11, 16)}
                          </text>
                        ))}
                      </svg>
                    </div>
                  );
                })()
              ) : (
                <ForecastLineChart
                  data={chartConfig.data}
                  seriesSpecs={chartConfig.seriesSpecs}
                  theme={theme}
                  height={188}
                  t0EpochS={report.summary.t0_epoch_s}
                  t0Label={en ? 'T0 Analysis' : 'T0 起报边界'}
                  thresholds={chartConfig.thresholds}
                  leftAxisLabel={chartConfig.leftAxisLabel}
                  rightAxisLabel={chartConfig.rightAxisLabel}
                  onHoverIndex={(idx) => {
                    if (idx != null && idx >= 0) {
                      onHourChange(idx);
                    }
                  }}
                />
              )}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
