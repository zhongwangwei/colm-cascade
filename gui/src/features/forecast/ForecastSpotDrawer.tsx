import { useMemo, useState } from 'react';
import type uPlot from 'uplot';
import { ForecastLineChart, type ForecastSeriesSpec, type ThresholdLine } from './ForecastCharts';
import {
  buildCellSpotSeries,
  buildWindyStripColumns,
  findOutletCell,
  igbpLandtypeLabel,
  severityLabel,
  type ForecastReport,
  type ForecastSeries,
  type RegionalCellSummary,
  type WindyWeatherIcon,
} from './forecast-model';
import { exportForecastText } from './forecast-api';

export type SpotChartTab = 'hydro' | 'soil_fos' | 'energy_snow' | 'forcing';
export type SpotTargetKind = 'cell' | 'outlet' | 'domain';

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
}: ForecastSpotDrawerProps) {
  const [chartTab, setChartTab] = useState<SpotChartTab>('hydro');
  const [targetMode, setTargetMode] = useState<SpotTargetKind>(selectedCell ? 'cell' : 'domain');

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
      if (colmRnet.length === t.length) {
        specs.push({
          label: en ? 'Net Rad Rnet (W/m²)' : '净辐射 Rnet (W/m²)',
          stroke: '#eab308',
          dash: [4, 3],
          width: 1.4,
          scale: 'y2',
        });
        return {
          data: [t, scv, tgrnd, colmRnet] as uPlot.AlignedData,
          seriesSpecs: specs,
          thresholds,
          leftAxisLabel: 'mm',
          rightAxisLabel: '°C / W·m⁻²',
        };
      }
      return {
        data: [t, scv, tgrnd] as uPlot.AlignedData,
        seriesSpecs: specs,
        thresholds,
        leftAxisLabel: 'mm',
        rightAxisLabel: '°C',
      };
    }

    if (chartTab === 'forcing') {
      if (hasEnsemble) {
        return {
          data: [
            t,
            precipP90,
            precipP50.length ? precipP50 : targetSeries.precip_mm_h,
            precipP10,
          ] as uPlot.AlignedData,
          seriesSpecs: [
            { label: 'P90 (mm/h)', stroke: '#f43f5e', dash: [4, 3], width: 1.6 },
            {
              label: 'P50 Median (mm/h)',
              stroke: '#0ea5e9',
              fill: 'rgba(14,165,233,0.16)',
              width: 2.2,
            },
            { label: 'P10 (mm/h)', stroke: '#94a3b8', dash: [3, 3], width: 1.4 },
          ],
          thresholds: [],
          leftAxisLabel: 'mm/h',
        };
      }
      return {
        data: [
          t,
          targetSeries.temp_c,
          targetSeries.wind_ms,
          targetSeries.rh_pct,
        ] as uPlot.AlignedData,
        seriesSpecs: [
          { label: en ? 'Air Temp (°C)' : '气温 (°C)', stroke: '#f97316', width: 2 },
          { label: en ? 'Wind 10m (m/s)' : '风速 (m/s)', stroke: '#22d3ee', width: 1.6 },
          { label: en ? 'RH (%)' : '相对湿度 (%)', stroke: '#818cf8', width: 1.4, scale: 'y2' },
        ],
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
                    >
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
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
