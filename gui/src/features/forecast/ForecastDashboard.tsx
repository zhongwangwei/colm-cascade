import { useMemo, useState } from 'react';
import type uPlot from 'uplot';
import { Button, Card, Notice } from '../../components/ui';
import { download, errorText } from '../../lib/utils';
import {
  ForecastLineChart,
  type ForecastBandSpec,
  type ForecastSeriesSpec,
  type ThresholdLine,
} from './ForecastCharts';
import GeoPreviewMap from './GeoPreviewMap';
import {
  compareRegionalCells,
  formatBriefingMarkdown,
  formatDischargeM3s,
  formatEnsembleMemberLabel,
  formatHourlyCsv,
  formatHydroPropagationBadge,
  formatRegionalCellMetricText,
  formatRegionalCellsCsv,
  formatRegionalGeoJson,
  hazardTitle,
  igbpLandtypeLabel,
  isColmValueValid,
  maskInvalidColmValues,
  overallRiskLevel,
  regionalCellBgColor,
  regionalCellMetricValue,
  regionalMetricLabel,
  regionalMetricOptions,
  severityLabel,
  summarizeForcingVariables,
  surfaceSourceLabel,
  traceCellHydroTopology,
  type ForecastConfigState,
  type ForecastReport,
  type RegionalCellSummary,
  type RegionalMetricKey,
  type RiskLevel,
  type SavedForecastRun,
} from './forecast-model';

type DashboardTab = 'overview' | 'hazards' | 'forcing' | 'tracking';
type OverviewChartMode =
  | 'hydro'
  | 'ensemble'
  | 'hydro_ens'
  | 'routing'
  | 'soil'
  | 'snow'
  | 'energy'
  | 'cum'
  | 'thermo'
  | 'radiation';
type TableFilterMode = 'forecast' | 'all' | 'risk';

function badgeToneForLevel(level: RiskLevel): string {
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

export default function ForecastDashboard({
  en,
  theme,
  report,
  modelName,
  config,
  savedRuns,
  reloading,
  onRerun,
  onEditWizard,
  onLoadRun,
  onDeleteRun,
  onSwitchMode,
}: {
  en: boolean;
  theme: 'light' | 'dark';
  report: ForecastReport;
  modelName: string;
  config: ForecastConfigState;
  savedRuns: SavedForecastRun[];
  reloading: boolean;
  onRerun: () => void;
  onEditWizard: () => void;
  onLoadRun: (run: SavedForecastRun) => void;
  onDeleteRun: (runId: string) => void;
  onSwitchMode: () => void;
}) {
  const [tab, setTab] = useState<DashboardTab>('overview');
  const [chartMode, setChartMode] = useState<OverviewChartMode>('hydro');
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const [tableFilter, setTableFilter] = useState<TableFilterMode>('forecast');
  const [compareMetric, setCompareMetric] = useState<'precip' | 'temp' | 'api' | 'runoff'>('api');
  const [exportStatus, setExportStatus] = useState<string | null>(null);
  const [regionalMetric, setRegionalMetric] = useState<RegionalMetricKey>('overall_score');
  const [selectedCellKey, setSelectedCellKey] = useState<string | null>(null);
  const [sortRankByMetric, setSortRankByMetric] = useState(false);
  const [cellChartMode, setCellChartMode] = useState<'hydro' | 'routing'>('hydro');
  const [cellHoverIdx, setCellHoverIdx] = useState<number | null>(null);

  const regional = report.regional ?? null;
  const hasRegionalProb = Boolean(regional?.cells.some((c) => c.prob_24h_ge25_pct != null));
  const hasRegionalElevation = Boolean(regional?.cells.some((c) => c.elevation_m != null));
  const metricOptions = useMemo(
    () =>
      regionalMetricOptions(
        hasRegionalProb,
        Boolean(regional?.hydro_coupled),
        en,
        hasRegionalElevation,
      ),
    [hasRegionalProb, regional?.hydro_coupled, en, hasRegionalElevation],
  );
  const regionalStats = useMemo(() => {
    if (!regional || !regional.cells.length) return null;
    const cellMap = new Map<string, RegionalCellSummary>();
    let minVal = Infinity;
    let maxVal = -Infinity;
    for (const c of regional.cells) {
      cellMap.set(`${c.iy},${c.ix}`, c);
      const v = regionalCellMetricValue(c, regionalMetric);
      if (v < minVal) minVal = v;
      if (v > maxVal) maxVal = v;
    }
    const rankedByRisk = [...regional.cells].sort((a, b) => b.overall_score - a.overall_score);
    const ranked =
      sortRankByMetric && regionalMetric !== 'overall_score'
        ? [...regional.cells].sort((a, b) => compareRegionalCells(a, b, regionalMetric))
        : rankedByRisk;
    const activeCell =
      (selectedCellKey ? cellMap.get(selectedCellKey) : undefined) ?? rankedByRisk[0] ?? null;
    const outletCell =
      regional.hydro_coupled && regional.outlet_lat != null && regional.outlet_lon != null
        ? (regional.cells.find(
            (c) =>
              Math.abs(c.lat - regional.outlet_lat!) < 0.05 &&
              Math.abs(c.lon - regional.outlet_lon!) < 0.05,
          ) ?? null)
        : null;
    const hotspotCell = rankedByRisk[0] ?? null;
    const activeTopology = traceCellHydroTopology(regional.cells, activeCell);
    const rows = Array.from({ length: regional.ny }, (_, idx) => regional.ny - 1 - idx);
    const cols = Array.from({ length: regional.nx }, (_, ix) => ix);
    return {
      cellMap,
      minVal,
      maxVal,
      ranked,
      activeCell,
      hotspotCell,
      outletCell,
      activeTopology,
      rows,
      cols,
    };
  }, [regional, regionalMetric, selectedCellKey, sortRankByMetric]);

  const s = report.series;
  const sum = report.summary;
  const activeIdx =
    hoverIdx !== null && hoverIdx >= 0 && hoverIdx < s.time_iso.length ? hoverIdx : sum.t0_index;

  const sortedHazards = useMemo(() => {
    const rank: Record<RiskLevel, number> = { danger: 3, warning: 2, watch: 1, normal: 0 };
    return [...report.hazards].sort((a, b) => {
      const aFocus = config.hazardsFocus.includes(a.id) ? 1 : 0;
      const bFocus = config.hazardsFocus.includes(b.id) ? 1 : 0;
      if (aFocus !== bFocus) return bFocus - aFocus;
      return rank[b.level] - rank[a.level];
    });
  }, [report.hazards, config.hazardsFocus]);

  const topRisk = overallRiskLevel(report.hazards, config.hazardsFocus);
  const varStats = useMemo(() => summarizeForcingVariables(report), [report]);
  const hasColm = Boolean(sum.colm_executed && s.colm_rnof_mm_h?.length);
  const hasHydro = Boolean(sum.hydro_coupled && s.routed_discharge_m3s?.length);
  const hasEnsemble = Boolean(
    sum.ensemble_member_count && (s.precip_p90_mm_h?.length || sum.forecast_precip_p90_mm != null),
  );
  const hydroEns = report.hydro_ensemble ?? null;
  const hasHydroEns = Boolean(
    hydroEns &&
    hydroEns.member_count >= 2 &&
    (hydroEns.runoff_p90_mm_h.length === s.epoch_s.length ||
      hydroEns.discharge_p90_m3s.length === s.epoch_s.length),
  );

  const cellDrilldownChart = useMemo<{
    cell: RegionalCellSummary;
    hasRouting: boolean;
    mode: 'hydro' | 'routing';
    data: uPlot.AlignedData;
    specs: ForecastSeriesSpec[];
    thresholds: ThresholdLine[];
    leftLabel: string;
    rightLabel: string;
  } | null>(() => {
    const cell = regionalStats?.activeCell;
    const cs = cell?.cell_series;
    if (!cell || !cs || !s.epoch_s.length || cs.precip_mm_h.length !== s.epoch_s.length) {
      return null;
    }
    const cellValidity = {
      epoch_s: s.epoch_s,
      colm_valid_from_epoch_s: cs.colm_valid_from_epoch_s ?? s.colm_valid_from_epoch_s,
    };
    const hasRouting = Boolean(
      regional?.hydro_coupled &&
      cs.routed_discharge_m3s &&
      cs.routed_discharge_m3s.length === s.epoch_s.length,
    );
    const mode: 'hydro' | 'routing' =
      cellChartMode === 'routing' && hasRouting ? 'routing' : 'hydro';
    if (mode === 'routing') {
      const hasOutletRef = Boolean(
        s.routed_discharge_m3s && s.routed_discharge_m3s.length === s.epoch_s.length,
      );
      const dataCols = hasOutletRef
        ? [cs.routed_discharge_m3s!, s.routed_discharge_m3s!, cs.soil_sat_pct]
        : [cs.routed_discharge_m3s!, cs.soil_sat_pct];
      const specs: ForecastSeriesSpec[] = [
        {
          label: en
            ? `Cell (${cell.iy},${cell.ix}) Routed Q (m³/s)`
            : `当前像元 (${cell.iy},${cell.ix}) 汇流流量 (m³/s)`,
          stroke: '#0ea5e9',
          fill: 'rgba(14, 165, 233, 0.18)',
          width: 2.1,
          scale: 'y',
        },
        ...(hasOutletRef
          ? [
              {
                label: en ? 'Basin Outlet Q Ref (m³/s)' : '全流域出口参考流量 (m³/s)',
                stroke: '#f59e0b',
                dash: [5, 3],
                width: 1.6,
                scale: 'y',
              },
            ]
          : []),
        {
          label: en ? 'Cell Soil Sat (%)' : '像元土壤饱和度 (%)',
          stroke: '#ea580c',
          width: 1.9,
          scale: 'y2',
        },
      ];
      return {
        cell,
        hasRouting,
        mode,
        data: [s.epoch_s, ...dataCols.map((values) => maskInvalidColmValues(cellValidity, values))],
        specs,
        thresholds: [
          {
            value: 75,
            label: en ? '75% Slope Wetness Warning' : '75% 坡体饱和警戒线',
            stroke: '#dc2626',
            scale: 'y2',
          },
        ],
        leftLabel: 'm³/s',
        rightLabel: '%',
      };
    }

    return {
      cell,
      hasRouting,
      mode,
      data: [
        s.epoch_s,
        cs.precip_mm_h,
        maskInvalidColmValues(cellValidity, cs.runoff_mm_h),
        maskInvalidColmValues(cellValidity, cs.soil_sat_pct),
      ],
      specs: [
        {
          label: en ? 'Cell Precip (mm/h)' : '像元小时降水 (mm/h)',
          stroke: '#0284c7',
          fill: 'rgba(2, 132, 199, 0.18)',
          width: 1.7,
          scale: 'y',
        },
        {
          label: en ? 'Cell Runoff (mm/h)' : '像元径流深 (mm/h)',
          stroke: '#0d9488',
          width: 2.0,
          scale: 'y',
        },
        {
          label: en ? 'Cell Soil Sat (%)' : '像元土壤饱和度 (%)',
          stroke: '#ea580c',
          width: 2.0,
          scale: 'y2',
        },
      ],
      thresholds: [
        {
          value: 75,
          label: en ? '75% Slope Wetness Warning' : '75% 坡体饱和警戒线',
          stroke: '#dc2626',
          scale: 'y2',
        },
      ],
      leftLabel: 'mm/h',
      rightLabel: '%',
    };
  }, [regionalStats?.activeCell, s, regional?.hydro_coupled, cellChartMode, en]);

  const activeCellTimeIdx =
    cellHoverIdx !== null && cellHoverIdx >= 0 && cellHoverIdx < s.time_iso.length
      ? cellHoverIdx
      : sum.t0_index;

  const overviewChart = useMemo<{
    data: uPlot.AlignedData;
    specs: ForecastSeriesSpec[];
    thresholds: ThresholdLine[];
    bands?: ForecastBandSpec[];
    leftLabel: string;
    rightLabel?: string;
  }>(() => {
    switch (chartMode) {
      case 'hydro':
        if (hasColm) {
          return {
            data: [
              s.epoch_s,
              s.precip_mm_h,
              maskInvalidColmValues(s, s.colm_rnof_mm_h ?? []),
              maskInvalidColmValues(s, s.colm_rsur_mm_h ?? []),
              maskInvalidColmValues(s, s.colm_soil_sat_pct ?? []),
            ],
            specs: [
              {
                label: en ? 'Precip (mm/h)' : '小时降水 (mm/h)',
                stroke: '#0284c7',
                fill: 'rgba(2, 132, 199, 0.18)',
                width: 1.6,
                scale: 'y',
              },
              {
                label: en ? 'CoLM Total Runoff f_rnof (mm/h)' : 'CoLM 总径流 f_rnof (mm/h)',
                stroke: '#0d9488',
                width: 2.0,
                scale: 'y',
              },
              {
                label: en ? 'CoLM Surface Runoff f_rsur (mm/h)' : 'CoLM 地表径流 f_rsur (mm/h)',
                stroke: '#6366f1',
                dash: [5, 3],
                width: 1.5,
                scale: 'y',
              },
              {
                label: en ? 'CoLM Root-Zone Sat (%)' : 'CoLM 根区土壤饱和度 (%)',
                stroke: '#ea580c',
                width: 2.0,
                scale: 'y2',
              },
            ],
            thresholds: [
              {
                value: 75,
                label: en ? '75% Slope Wetness Warning' : '75% 坡体饱和预警线',
                stroke: '#dc2626',
                scale: 'y2',
              },
              {
                value: 55,
                label: en ? '55% Watch' : '55% 关注线',
                stroke: '#d97706',
                scale: 'y2',
              },
            ],
            leftLabel: 'mm/h',
            rightLabel: '%',
          };
        }
        return {
          data: [s.epoch_s, s.precip_mm_h, s.runoff_proxy_mm_h, s.saturation_proxy_pct],
          specs: [
            {
              label: en ? 'Precip (mm/h)' : '小时降水 (mm/h)',
              stroke: '#0284c7',
              fill: 'rgba(2, 132, 199, 0.22)',
              width: 1.8,
              scale: 'y',
            },
            {
              label: en ? 'Runoff Proxy (mm/h)' : '产流前兆 (mm/h)',
              stroke: '#0d9488',
              dash: [5, 3],
              width: 1.6,
              scale: 'y',
            },
            {
              label: en ? 'API Saturation (%)' : '饱和前兆指数 (%)',
              stroke: '#ea580c',
              width: 2.0,
              scale: 'y2',
            },
          ],
          thresholds: [
            {
              value: 75,
              label: en ? '75% Slope Wetness Warning' : '75% 坡体饱和预警线',
              stroke: '#dc2626',
              scale: 'y2',
            },
            {
              value: 55,
              label: en ? '55% Watch' : '55% 关注线',
              stroke: '#d97706',
              scale: 'y2',
            },
          ],
          leftLabel: 'mm/h',
          rightLabel: '%',
        };
      case 'routing': {
        const specs: ForecastSeriesSpec[] = [
          {
            label: en ? 'Routed Outlet Q (m³/s)' : '出口汇流流量 Q (m³/s)',
            stroke: '#0284c7',
            fill: 'rgba(2, 132, 199, 0.20)',
            width: 2.1,
            scale: 'y',
          },
          {
            label: en ? 'Domain Min Slope FoS' : '流域最低边坡安全系数 FoS',
            stroke: '#dc2626',
            width: 2.0,
            scale: 'y2',
          },
        ];
        const dataCols: (number | null)[][] = [
          maskInvalidColmValues(s, s.routed_discharge_m3s ?? []),
          maskInvalidColmValues(s, s.min_slope_fos ?? []),
        ];
        const bands: ForecastBandSpec[] = [];
        if (
          hasHydroEns &&
          hydroEns &&
          hydroEns.discharge_p90_m3s.length === s.epoch_s.length &&
          hydroEns.discharge_p90_m3s.some((v) => v != null)
        ) {
          const q90Idx = dataCols.length + 1;
          specs.push({
            label: 'Q P90 (m³/s)',
            stroke: '#38bdf8',
            dash: [4, 3],
            width: 1.4,
            scale: 'y',
          });
          dataCols.push(maskInvalidColmValues(s, hydroEns.discharge_p90_m3s));
          const q10Idx = dataCols.length + 1;
          specs.push({
            label: 'Q P10 (m³/s)',
            stroke: '#94a3b8',
            dash: [3, 3],
            width: 1.2,
            scale: 'y',
          });
          dataCols.push(maskInvalidColmValues(s, hydroEns.discharge_p10_m3s));
          bands.push({ series: [q90Idx, q10Idx], fill: 'rgba(2, 132, 199, 0.16)' });
        }
        return {
          data: [s.epoch_s, ...dataCols],
          specs,
          thresholds: [
            {
              value: 1.35,
              label: en ? 'FoS 1.35 Slope Watch' : 'FoS 1.35 边坡警戒线',
              stroke: '#ea580c',
              scale: 'y2',
            },
            {
              value: 1.0,
              label: en ? 'FoS 1.0 Critical Limit' : 'FoS 1.0 失稳临界线',
              stroke: '#dc2626',
              scale: 'y2',
            },
          ],
          bands,
          leftLabel: 'm³/s',
          rightLabel: 'FoS',
        };
      }
      case 'hydro_ens': {
        if (hydroEns) {
          const hasQSpread =
            hydroEns.discharge_p90_m3s.length === s.epoch_s.length &&
            hydroEns.discharge_p90_m3s.some((v) => v != null);
          const hasRSpread =
            hydroEns.runoff_p90_mm_h.length === s.epoch_s.length &&
            hydroEns.runoff_p90_mm_h.some((v) => v != null);
          if (hasQSpread) {
            const specs: ForecastSeriesSpec[] = [
              { label: 'Q P90 (m³/s)', stroke: '#f59e0b', dash: [4, 3], width: 1.5, scale: 'y' },
              {
                label: en ? 'Q P50 Median (m³/s)' : 'Q P50 中位数 (m³/s)',
                stroke: '#d97706',
                width: 2.3,
                scale: 'y',
              },
              { label: 'Q P10 (m³/s)', stroke: '#94a3b8', dash: [3, 3], width: 1.3, scale: 'y' },
            ];
            const dataCols: (number | null)[][] = [
              maskInvalidColmValues(s, hydroEns.discharge_p90_m3s),
              maskInvalidColmValues(s, hydroEns.discharge_p50_m3s),
              maskInvalidColmValues(s, hydroEns.discharge_p10_m3s),
            ];
            const bands: ForecastBandSpec[] = [
              { series: [1, 3], fill: 'rgba(245, 158, 11, 0.20)' },
            ];
            let rightLabel: string | undefined;
            if (hasRSpread) {
              specs.push(
                {
                  label: en ? 'Runoff P90 (mm/h)' : '径流 P90 (mm/h)',
                  stroke: '#10b981',
                  dash: [4, 3],
                  width: 1.4,
                  scale: 'y2',
                },
                {
                  label: en ? 'Runoff P50 (mm/h)' : '径流 P50 (mm/h)',
                  stroke: '#0d9488',
                  width: 2.0,
                  scale: 'y2',
                },
                {
                  label: en ? 'Runoff P10 (mm/h)' : '径流 P10 (mm/h)',
                  stroke: '#6ee7b7',
                  dash: [3, 3],
                  width: 1.2,
                  scale: 'y2',
                },
              );
              dataCols.push(
                maskInvalidColmValues(s, hydroEns.runoff_p90_mm_h),
                maskInvalidColmValues(s, hydroEns.runoff_p50_mm_h),
                maskInvalidColmValues(s, hydroEns.runoff_p10_mm_h),
              );
              bands.push({ series: [4, 6], fill: 'rgba(16, 185, 129, 0.14)' });
              rightLabel = 'mm/h';
            }
            return {
              data: [s.epoch_s, ...dataCols],
              specs,
              thresholds: [],
              bands,
              leftLabel: 'm³/s',
              rightLabel,
            };
          }
          if (hasRSpread) {
            return {
              data: [
                s.epoch_s,
                maskInvalidColmValues(s, hydroEns.runoff_p90_mm_h),
                maskInvalidColmValues(s, hydroEns.runoff_p50_mm_h),
                maskInvalidColmValues(s, hydroEns.runoff_p10_mm_h),
              ],
              specs: [
                {
                  label: en ? 'Runoff P90 (mm/h)' : '产流 P90 (mm/h)',
                  stroke: '#10b981',
                  dash: [4, 3],
                  width: 1.5,
                  scale: 'y',
                },
                {
                  label: en ? 'Runoff P50 Median (mm/h)' : '产流 P50 中位数 (mm/h)',
                  stroke: '#0d9488',
                  width: 2.3,
                  scale: 'y',
                },
                {
                  label: en ? 'Runoff P10 (mm/h)' : '产流 P10 (mm/h)',
                  stroke: '#6ee7b7',
                  dash: [3, 3],
                  width: 1.3,
                  scale: 'y',
                },
              ],
              thresholds: [],
              bands: [{ series: [1, 3], fill: 'rgba(16, 185, 129, 0.20)' }],
              leftLabel: 'mm/h',
            };
          }
        }
        return {
          data: [s.epoch_s, maskInvalidColmValues(s, s.colm_rnof_mm_h ?? s.runoff_proxy_mm_h)],
          specs: [
            {
              label: en ? 'Runoff (mm/h)' : '径流深 (mm/h)',
              stroke: '#0d9488',
              width: 2.0,
              scale: 'y',
            },
          ],
          thresholds: [],
          leftLabel: 'mm/h',
        };
      }
      case 'ensemble':
        return {
          data: [
            s.epoch_s,
            s.precip_p90_mm_h?.length ? s.precip_p90_mm_h : s.precip_mm_h,
            s.precip_p50_mm_h?.length ? s.precip_p50_mm_h : s.precip_mm_h,
            s.precip_p10_mm_h?.length ? s.precip_p10_mm_h : s.precip_mm_h,
            s.precip_prob_ge3_pct?.length ? s.precip_prob_ge3_pct : s.precip_mm_h.map(() => 0),
          ],
          specs: [
            {
              label: en ? 'Precip P90 (mm/h)' : '降水 P90 上包络 (mm/h)',
              stroke: '#2563eb',
              width: 1.9,
              scale: 'y',
            },
            {
              label: en ? 'Precip P50 Median (mm/h)' : '降水 P50 中位数 (mm/h)',
              stroke: '#0d9488',
              width: 2.0,
              scale: 'y',
            },
            {
              label: en ? 'Precip P10 (mm/h)' : '降水 P10 下包络 (mm/h)',
              stroke: '#64748b',
              dash: [4, 3],
              width: 1.4,
              scale: 'y',
            },
            {
              label: en ? 'Prob(Rain ≥ 3 mm/h) %' : '强降雨概率 P(≥3 mm/h) %',
              stroke: '#ea580c',
              width: 1.8,
              scale: 'y2',
            },
          ],
          thresholds: [
            {
              value: 50,
              label: en ? '50% Exceedance Watch' : '50% 集合半数突破概率线',
              stroke: '#dc2626',
              scale: 'y2',
            },
          ],
          bands: [{ series: [1, 3], fill: 'rgba(37, 99, 235, 0.16)' }],
          leftLabel: 'mm/h',
          rightLabel: '%',
        };
      case 'soil':
        return {
          data: [
            s.epoch_s,
            maskInvalidColmValues(s, s.colm_h2osoi_surf_m3m3 ?? []),
            maskInvalidColmValues(s, s.colm_h2osoi_root_m3m3 ?? []),
            maskInvalidColmValues(s, s.colm_soil_sat_pct ?? s.saturation_proxy_pct),
          ],
          specs: [
            {
              label: en ? '0–10 cm f_h2osoi (m³/m³)' : '表层 0–10 cm 含水率 (m³/m³)',
              stroke: '#0284c7',
              width: 2.0,
              scale: 'y',
            },
            {
              label: en ? '0–60 cm Root f_h2osoi (m³/m³)' : '根区 0–60 cm 含水率 (m³/m³)',
              stroke: '#0d9488',
              dash: [5, 3],
              width: 1.7,
              scale: 'y',
            },
            {
              label: en ? 'CoLM Saturation (%)' : '根区饱和度 (%)',
              stroke: '#ea580c',
              width: 2.0,
              scale: 'y2',
            },
          ],
          thresholds: [
            {
              value: 75,
              label: en ? '75% Slope Wetness Warning' : '75% 坡体饱和预警线',
              stroke: '#dc2626',
              scale: 'y2',
            },
          ],
          leftLabel: 'm³/m³',
          rightLabel: '%',
        };
      case 'snow':
        return {
          data: [
            s.epoch_s,
            maskInvalidColmValues(s, s.colm_scv_mm ?? []),
            maskInvalidColmValues(s, s.colm_t_grnd_c ?? s.temp_c),
            s.temp_c,
          ],
          specs: [
            {
              label: en ? 'CoLM SWE f_scv (mm)' : 'CoLM 雪水当量 f_scv (mm)',
              stroke: '#2563eb',
              fill: 'rgba(37, 99, 235, 0.16)',
              width: 1.9,
              scale: 'y',
            },
            {
              label: en ? 'Ground Temp f_t_grnd (°C)' : 'CoLM 地表温度 f_t_grnd (℃)',
              stroke: '#ea580c',
              width: 1.9,
              scale: 'y2',
            },
            {
              label: en ? '2m Air Temp (°C)' : '2m 气温 (℃)',
              stroke: '#e11d48',
              dash: [4, 3],
              width: 1.4,
              scale: 'y2',
            },
          ],
          thresholds: [
            {
              value: 0,
              label: en ? '0°C Freeze-Thaw' : '0℃ 冻融线',
              stroke: '#0284c7',
              scale: 'y2',
            },
          ],
          leftLabel: 'SWE mm',
          rightLabel: '°C',
        };
      case 'energy':
        return {
          data: [
            s.epoch_s,
            maskInvalidColmValues(s, s.colm_rnet_w_m2 ?? s.sw_down_w_m2),
            maskInvalidColmValues(s, s.colm_lfevpa_w_m2 ?? []),
            maskInvalidColmValues(s, s.colm_fsena_w_m2 ?? []),
          ],
          specs: [
            {
              label: en ? 'Net Radiation f_rnet (W/m²)' : 'CoLM 净辐射 f_rnet (W/m²)',
              stroke: '#f59e0b',
              fill: 'rgba(245, 158, 11, 0.15)',
              width: 1.8,
              scale: 'y',
            },
            {
              label: en ? 'Latent Heat f_lfevpa (W/m²)' : '潜热通量 f_lfevpa (W/m²)',
              stroke: '#0284c7',
              width: 1.8,
              scale: 'y',
            },
            {
              label: en ? 'Sensible Heat f_fsena (W/m²)' : '感热通量 f_fsena (W/m²)',
              stroke: '#e11d48',
              width: 1.6,
              scale: 'y',
            },
          ],
          thresholds: [],
          leftLabel: 'W/m²',
        };
      case 'cum':
        return {
          data: [s.epoch_s, s.forecast_cum_precip_mm, s.api_mm],
          specs: [
            {
              label: en ? 'Forecast Cum Precip (mm)' : '预报期累计降水 (mm)',
              stroke: '#2563eb',
              fill: 'rgba(37, 99, 235, 0.16)',
              width: 2.0,
              scale: 'y',
            },
            {
              label: en ? 'Antecedent Precip Index API (mm)' : '前期雨量指数 API (mm)',
              stroke: '#ea580c',
              width: 2.0,
              scale: 'y2',
            },
          ],
          thresholds: [],
          leftLabel: 'Cum mm',
          rightLabel: 'API mm',
        };
      case 'thermo':
        return {
          data: [s.epoch_s, s.temp_c, s.dewpoint_c, s.rh_pct],
          specs: [
            {
              label: en ? 'Air Temp (°C)' : '2m 气温 (℃)',
              stroke: '#e11d48',
              width: 2.0,
              scale: 'y',
            },
            {
              label: en ? 'Dewpoint (°C)' : '露点温度 (℃)',
              stroke: '#0284c7',
              dash: [5, 3],
              width: 1.5,
              scale: 'y',
            },
            {
              label: en ? 'RH (%)' : '相对湿度 (%)',
              stroke: '#0d9488',
              width: 1.4,
              scale: 'y2',
            },
          ],
          thresholds: [
            {
              value: 0,
              label: en ? '0°C Freeze-Thaw' : '0℃ 冻融线',
              stroke: '#0284c7',
              scale: 'y',
            },
          ],
          leftLabel: '°C',
          rightLabel: 'RH %',
        };
      case 'radiation':
        return {
          data: [s.epoch_s, s.sw_down_w_m2, s.lw_down_w_m2, s.wind_ms],
          specs: [
            {
              label: en ? 'SWdown (W/m²)' : '向下短波 (W/m²)',
              stroke: '#f59e0b',
              fill: 'rgba(245, 158, 11, 0.16)',
              width: 1.8,
              scale: 'y',
            },
            {
              label: en ? 'LWdown Brutsaert (W/m²)' : 'Brutsaert 长波 (W/m²)',
              stroke: '#6366f1',
              width: 1.8,
              scale: 'y',
            },
            {
              label: en ? 'Wind 10m (m/s)' : '10m 风速 (m/s)',
              stroke: '#0d9488',
              width: 1.4,
              scale: 'y2',
            },
          ],
          thresholds: [],
          leftLabel: 'W/m²',
          rightLabel: 'm/s',
        };
    }
  }, [chartMode, s, en, hasColm, hydroEns, hasHydroEns]);

  const filteredRows = useMemo(() => {
    const out: number[] = [];
    for (let i = 0; i < s.time_iso.length; i++) {
      if (tableFilter === 'forecast' && i < sum.t0_index) continue;
      if (
        tableFilter === 'risk' &&
        s.precip_mm_h[i] < 1.0 &&
        (!isColmValueValid(s, i) || (s.colm_rnof_mm_h?.[i] ?? 0) < 0.1) &&
        (!isColmValueValid(s, i) ||
          (s.colm_soil_sat_pct?.[i] ?? s.saturation_proxy_pct[i]) < 55.0) &&
        Math.abs(s.temp_c[i]) > 1.0
      ) {
        continue;
      }
      out.push(i);
    }
    return out.slice(0, 120);
  }, [s, sum.t0_index, tableFilter]);

  const comparisonData = useMemo(() => {
    const comparableRuns = savedRuns.slice(0, 4);
    if (comparableRuns.length === 0) return null;

    const palette = ['#2563eb', '#ea580c', '#0d9488', '#9333ea'];
    // Align onto the currently open report's epoch timeline so runs across nearby issue dates overlap naturally.
    const baseEpochs = s.epoch_s;
    const columns: (number | null)[][] = comparableRuns.map((run) => {
      const lookup = new Map<number, number>();
      const rs = run.report.series;
      for (let i = 0; i < rs.epoch_s.length; i++) {
        if ((compareMetric === 'runoff' || compareMetric === 'api') && !isColmValueValid(rs, i))
          continue;
        const val =
          compareMetric === 'precip'
            ? rs.precip_mm_h[i]
            : compareMetric === 'temp'
              ? rs.temp_c[i]
              : compareMetric === 'runoff'
                ? (rs.colm_rnof_mm_h?.[i] ?? rs.runoff_proxy_mm_h[i])
                : (rs.colm_soil_sat_pct?.[i] ?? rs.saturation_proxy_pct[i]);
        lookup.set(rs.epoch_s[i], val);
      }
      return baseEpochs.map((ep) => lookup.get(ep) ?? null);
    });
    const specs: ForecastSeriesSpec[] = comparableRuns.map((run, idx) => ({
      label: `${run.report.site_name} · ${run.createdAtIso.slice(5, 16).replace('T', ' ')}`,
      stroke: palette[idx % palette.length],
      dash: idx === 0 ? [] : [5, 3],
      width: idx === 0 ? 2.1 : 1.5,
    }));
    return { data: [baseEpochs, ...columns] as unknown as uPlot.AlignedData, specs };
  }, [savedRuns, s.epoch_s, compareMetric]);

  const handleExport = async (kind: 'csv' | 'cells_csv' | 'geojson' | 'json' | 'md') => {
    setExportStatus(null);
    const stamp = report.generated_at_iso.slice(0, 10);
    try {
      if (kind === 'csv') {
        const res = await download(
          `${report.site_name}_forecast_${stamp}.csv`,
          formatHourlyCsv(report),
          'text/csv;charset=utf-8',
        );
        setExportStatus(
          res.status === 'cancelled'
            ? en
              ? 'Export cancelled.'
              : '已取消导出。'
            : en
              ? `CSV exported (${res.path ?? res.filename}).`
              : `已导出逐时 CSV（${res.path ?? res.filename}）。`,
        );
      } else if (kind === 'cells_csv') {
        const csv = formatRegionalCellsCsv(report);
        if (!csv) return;
        const res = await download(
          `${report.site_name}_regional_cells_${stamp}.csv`,
          csv,
          'text/csv;charset=utf-8',
        );
        setExportStatus(
          res.status === 'cancelled'
            ? en
              ? 'Export cancelled.'
              : '已取消导出。'
            : en
              ? `Regional cell table CSV exported (${res.path ?? res.filename}).`
              : `已导出区域网格 CSV（${res.path ?? res.filename}）。`,
        );
      } else if (kind === 'geojson') {
        const gj = formatRegionalGeoJson(report);
        if (!gj) return;
        const res = await download(
          `${report.site_name}_regional_hazards_${stamp}.geojson`,
          gj,
          'application/geo+json;charset=utf-8',
        );
        setExportStatus(
          res.status === 'cancelled'
            ? en
              ? 'Export cancelled.'
              : '已取消导出。'
            : en
              ? `Regional hazard GeoJSON exported (${res.path ?? res.filename}).`
              : `已导出区域空间风险 GeoJSON（${res.path ?? res.filename}）。`,
        );
      } else if (kind === 'json') {
        const res = await download(
          `${report.site_name}_forecast_${stamp}.json`,
          JSON.stringify(report, null, 2),
          'application/json',
        );
        setExportStatus(
          res.status === 'cancelled'
            ? en
              ? 'Export cancelled.'
              : '已取消导出。'
            : en
              ? `JSON exported (${res.path ?? res.filename}).`
              : `已导出完整 JSON（${res.path ?? res.filename}）。`,
        );
      } else {
        const res = await download(
          `${report.site_name}_briefing_${stamp}.md`,
          formatBriefingMarkdown(report, modelName, en),
          'text/markdown;charset=utf-8',
        );
        setExportStatus(
          res.status === 'cancelled'
            ? en
              ? 'Export cancelled.'
              : '已取消导出。'
            : en
              ? `Markdown briefing exported (${res.path ?? res.filename}).`
              : `已导出灾情简报 Markdown（${res.path ?? res.filename}）。`,
        );
      }
    } catch (error) {
      setExportStatus(errorText(error));
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div
        style={{
          display: 'flex',
          flexWrap: 'wrap',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
        }}
      >
        <div
          className="forecast-tabs"
          role="tablist"
          style={{ borderBottom: 'none', paddingBottom: 0 }}
        >
          {(
            [
              ['overview', en ? 'Warning Overview' : '1. 预警总览'],
              ['hazards', en ? 'Hazard Deep-Dive' : '2. 灾害专项分析'],
              ['forcing', en ? 'Forcing Inspector' : '3. 驱动预报检验'],
              ['tracking', en ? 'Run Tracking & Export' : '4. 起报追踪与导出'],
            ] as [DashboardTab, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={tab === id}
              className={`forecast-tab-btn ${tab === id ? 'is-active' : ''}`}
              onClick={() => setTab(id)}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="button-row">
          {hasColm && (
            <span className="forecast-badge tone-accent">
              {en
                ? `CoLM-rs Physics · ${sum.colm_runtime_ms ?? 0}ms`
                : `CoLM-rs 物理求解 · ${sum.colm_runtime_ms ?? 0}ms`}
            </span>
          )}
          <span className={`forecast-badge ${badgeToneForLevel(topRisk)}`}>
            {en ? 'Overall: ' : '综合态势：'}
            {severityLabel(topRisk, en)}
          </span>
          <Button variant="secondary" onClick={onEditWizard} disabled={reloading}>
            {en ? 'Reconfigure Wizard' : '调整向导参数'}
          </Button>
          <Button variant="primary" onClick={onRerun} disabled={reloading}>
            {reloading
              ? en
                ? 'Updating Forecast…'
                : '正在刷新起报…'
              : en
                ? 'Refresh Forecast'
                : '刷新最新起报'}
          </Button>
        </div>
      </div>

      {exportStatus && <Notice tone="info">{exportStatus}</Notice>}

      {tab === 'overview' && (
        <>
          {regional && (
            <div
              className="forecast-kpi-card"
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fit, minmax(175px, 1fr))',
                gap: 12,
                padding: '12px 14px',
              }}
            >
              <div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? 'Spatial Domain Mode' : '空间预报模式'}
                </div>
                <strong style={{ fontSize: '0.96rem' }}>
                  {regional.spatial_mode === 'watershed'
                    ? en
                      ? 'Watershed Basin'
                      : '流域 / 集水区'
                    : en
                      ? 'Lat-Lon Bounding Box'
                      : '矩形经纬网格'}
                </strong>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {regional.ny} × {regional.nx} ({regional.active_cells}{' '}
                  {en ? 'active cells' : '个有效像元'}) @ {regional.step_deg.toFixed(2)}°
                </div>
              </div>
              <div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? 'Domain Area & Bounds' : '覆盖面积与范围'}
                </div>
                <strong style={{ fontSize: '0.96rem' }}>{regional.area_km2.toFixed(0)} km²</strong>
                <div className="muted forecast-mono" style={{ fontSize: '0.73rem' }}>
                  {regional.bbox[0].toFixed(2)}°~{regional.bbox[2].toFixed(2)}°N,{' '}
                  {regional.bbox[1].toFixed(2)}°~{regional.bbox[3].toFixed(2)}°E
                </div>
              </div>
              <div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? 'Area at Elevated Risk' : '关注及以上风险面积比'}
                </div>
                <strong style={{ fontSize: '0.96rem' }}>
                  {regional.area_at_risk_pct.toFixed(1)}%
                </strong>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? 'Watch / Warning / Danger' : '超蓝色关注阈值像元占比'}
                </div>
              </div>
              <div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? 'Peak Risk Hotspot' : '最高致灾风险热点像元'}
                </div>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <strong className="forecast-mono" style={{ fontSize: '0.9rem' }}>
                    {regional.hotspot_lat.toFixed(3)}°N, {regional.hotspot_lon.toFixed(3)}°E
                  </strong>
                  <span className={`forecast-badge ${badgeToneForLevel(regional.hotspot_level)}`}>
                    {severityLabel(regional.hotspot_level, en)} · {regional.hotspot_score}
                  </span>
                </div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? 'Area-weighted mean plotted below' : '下方曲线为 cos(lat) 区域面积加权平均'}
                </div>
              </div>
              {regional.hydro_coupled && (
                <div>
                  <div className="muted" style={{ fontSize: '0.75rem' }}>
                    {en ? 'GridRiverLakeFlow Outlet Q / Min FoS' : '网格河湖流洪峰 / 最低边坡 FoS'}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    <strong className="forecast-mono" style={{ fontSize: '0.94rem' }}>
                      {formatDischargeM3s(regional.outlet_discharge_peak_m3s ?? 0)} m³/s
                    </strong>
                    {regional.min_slope_fos != null && (
                      <span
                        className={`forecast-badge ${
                          regional.min_slope_fos <= 1.0
                            ? 'tone-danger'
                            : regional.min_slope_fos <= 1.35
                              ? 'tone-warning'
                              : 'tone-ok'
                        }`}
                      >
                        FoS {regional.min_slope_fos.toFixed(2)}
                      </span>
                    )}
                  </div>
                  <div className="muted forecast-mono" style={{ fontSize: '0.73rem' }}>
                    {regional.outlet_lat != null && regional.outlet_lon != null
                      ? `${en ? 'Outlet' : '出口断面'}: ${regional.outlet_lat.toFixed(2)}°N, ${regional.outlet_lon.toFixed(2)}°E`
                      : en
                        ? 'GridRiverLakeFlow + FoS'
                        : '原生网格河湖流与边坡 FoS 耦合'}
                  </div>
                </div>
              )}
            </div>
          )}

          {hasEnsemble && (
            <div
              className="forecast-kpi-card"
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fit, minmax(175px, 1fr))',
                gap: 12,
                padding: '12px 14px',
              }}
            >
              <div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? 'Probabilistic Ensemble Driver' : '集合概率预报体系'}
                </div>
                <strong style={{ fontSize: '0.96rem' }}>
                  {sum.ensemble_member_count}{' '}
                  {report.source_id === 'ecmwf_ifs_ens'
                    ? en
                      ? 'Members (IFS-ENS)'
                      : '成员 (IFS-ENS)'
                    : report.source_id === 'multi_model'
                      ? en
                        ? 'Models (IFS + AIFS + GFS)'
                        : '模式 (IFS + AIFS + GFS)'
                      : en
                        ? 'Ensemble Members'
                        : '集合成员'}
                </strong>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {report.source_id === 'multi_model'
                    ? en
                      ? 'Weighted forcing · inter-model spread'
                      : '三源加权强迫 · 模式间 P10–P90 离散度'
                    : en
                      ? 'True member-wise event quantiles'
                      : '全成员逐时与过程统计分位数'}
                </div>
              </div>
              <div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? 'Forecast Precip P10–P90' : '过程累计降水 P10–P90 区间'}
                </div>
                <strong className="forecast-mono" style={{ fontSize: '0.96rem' }}>
                  {(sum.forecast_precip_p10_mm ?? 0).toFixed(1)} –{' '}
                  {(sum.forecast_precip_p90_mm ?? 0).toFixed(1)} mm
                </strong>
                <div className="muted forecast-mono" style={{ fontSize: '0.75rem' }}>
                  P50 {en ? 'Median' : '中位'}: {(sum.forecast_precip_p50_mm ?? 0).toFixed(1)} mm
                </div>
              </div>
              <div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {en ? '24h Heavy Rain Exceedance' : '24h 强降水突破概率'}
                </div>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                  <strong className="forecast-mono" style={{ fontSize: '0.96rem' }}>
                    ≥25mm: {(sum.prob_24h_ge25_pct ?? 0).toFixed(0)}%
                  </strong>
                  <span
                    className={`forecast-badge ${
                      (sum.prob_24h_ge50_pct ?? 0) >= 30 ? 'tone-danger' : 'tone-accent'
                    }`}
                  >
                    ≥50mm: {(sum.prob_24h_ge50_pct ?? 0).toFixed(0)}%
                  </span>
                </div>
                <div className="muted" style={{ fontSize: '0.75rem' }}>
                  {regional?.max_prob_24h_ge25_pct != null
                    ? en
                      ? `Domain cell peak P(≥25mm): ${regional.max_prob_24h_ge25_pct.toFixed(0)}%`
                      : `区域像元最高 P(≥25mm): ${regional.max_prob_24h_ge25_pct.toFixed(0)}%`
                    : en
                      ? 'Rolling 24h peak across members'
                      : '基于各成员滑动 24h 峰值统计'}
                </div>
              </div>
            </div>
          )}

          {hydroEns &&
            (() => {
              const propBadge = formatHydroPropagationBadge(hydroEns.propagation_mode, en);
              const qSpan = hydroEns.peak_discharge_quantiles_m3s;
              const fosSpan = hydroEns.min_fos_quantiles;
              return (
                <div
                  className="forecast-kpi-card"
                  data-testid="dashboard-hydro-ensemble-panel"
                  style={{ padding: '12px 14px', display: 'grid', gap: 10, overflowX: 'auto' }}
                >
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      flexWrap: 'wrap',
                      gap: 8,
                    }}
                  >
                    <strong style={{ fontSize: '0.92rem' }}>
                      {en
                        ? 'Nonlinear Hydrological Ensemble Propagation'
                        : '集合水文非线性传播与成员洪峰矩阵'}
                    </strong>
                    <div
                      style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}
                    >
                      <span className={`forecast-badge ${propBadge.tone}`}>{propBadge.label}</span>
                      <span
                        className={`forecast-badge ${
                          hydroEns.prob_warning_or_higher_pct >= 50 ? 'tone-warning' : 'tone-accent'
                        }`}
                      >
                        P(≥{en ? 'Warning' : '预警'}):{' '}
                        {hydroEns.prob_warning_or_higher_pct.toFixed(0)}%
                      </span>
                      <span
                        className={`forecast-badge ${
                          hydroEns.prob_danger_pct >= 30 ? 'tone-danger' : 'tone-muted'
                        }`}
                      >
                        P({en ? 'Danger' : '警报'}): {hydroEns.prob_danger_pct.toFixed(0)}%
                      </span>
                    </div>
                  </div>

                  {(qSpan || fosSpan) && (
                    <div
                      className="muted forecast-mono"
                      style={{ fontSize: '0.78rem', display: 'flex', gap: 16, flexWrap: 'wrap' }}
                    >
                      {qSpan && (
                        <span>
                          {en ? 'Peak Q (P10 / P50 / P90)' : '洪峰流量 (P10 / P50 / P90)'}:{' '}
                          <strong>
                            {formatDischargeM3s(qSpan[0])} / {formatDischargeM3s(qSpan[1])} /{' '}
                            {formatDischargeM3s(qSpan[2])} m³/s
                          </strong>
                        </span>
                      )}
                      {fosSpan && (
                        <span>
                          {en
                            ? 'Min Slope FoS (P10 / P50 / P90)'
                            : '最小边坡 FoS (P10 / P50 / P90)'}
                          :{' '}
                          <strong>
                            {fosSpan[0].toFixed(2)} / {fosSpan[1].toFixed(2)} /{' '}
                            {fosSpan[2].toFixed(2)}
                          </strong>
                        </span>
                      )}
                    </div>
                  )}

                  <table className="forecast-table" style={{ width: '100%', fontSize: '0.78rem' }}>
                    <thead>
                      <tr>
                        <th>{en ? 'Ensemble Member' : '物理成员'}</th>
                        <th>{en ? 'Weight' : '权重'}</th>
                        <th>{en ? 'Forecast Rain' : '预报总降水'}</th>
                        <th>{en ? 'Peak Runoff' : '峰值产流'}</th>
                        <th>{en ? 'Peak Q' : '洪峰流量'}</th>
                        <th>{en ? 'Peak Sat' : '峰值饱和度'}</th>
                        <th>{en ? 'Min FoS' : '最小 FoS'}</th>
                        <th>{en ? 'Member Risk' : '成员风险'}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {hydroEns.members.map((m) => (
                        <tr key={m.member_id}>
                          <td>
                            <strong>{formatEnsembleMemberLabel(m.member_id, en)}</strong>
                          </td>
                          <td className="forecast-mono">{(m.weight * 100).toFixed(0)}%</td>
                          <td className="forecast-mono">
                            {m.forecast_precip_total_mm.toFixed(1)} mm
                          </td>
                          <td className="forecast-mono">{m.peak_runoff_mm_h.toFixed(2)} mm/h</td>
                          <td className="forecast-mono">
                            {m.peak_discharge_m3s != null
                              ? `${formatDischargeM3s(m.peak_discharge_m3s)} m³/s`
                              : '—'}
                          </td>
                          <td className="forecast-mono">{m.peak_soil_sat_pct.toFixed(1)}%</td>
                          <td className="forecast-mono">
                            {m.min_slope_fos != null ? m.min_slope_fos.toFixed(2) : '—'}
                          </td>
                          <td>
                            <span
                              className={`forecast-badge ${badgeToneForLevel(m.overall_risk_level as RiskLevel)}`}
                            >
                              {severityLabel(m.overall_risk_level as RiskLevel, en)} ·{' '}
                              {Math.round(m.overall_risk_score)}
                            </span>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              );
            })()}

          {report.disaster_chain && (
            <div
              className="forecast-kpi-card"
              data-testid="disaster-chain-panel"
              style={{ padding: '12px 14px', display: 'grid', gap: 10 }}
            >
              <div
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  flexWrap: 'wrap',
                  gap: 8,
                }}
              >
                <strong style={{ fontSize: '0.92rem' }}>
                  {en
                    ? 'Full-Chain T₀ Initialization & 6-Sub-Hazard Disaster Chain'
                    : '全链条 T₀ 初值同化溯源与六亚型级联灾变评估'}
                </strong>
                <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                  <span className="forecast-badge tone-accent">
                    {report.disaster_chain.init_diagnostics.init_mode} ·{' '}
                    {report.disaster_chain.init_diagnostics.source_kind}
                  </span>
                  <span className="forecast-badge tone-ok">
                    {en ? 'Warm Matched' : '暖启动像元'}:{' '}
                    {report.disaster_chain.init_diagnostics.matched_warm_cells}/
                    {report.disaster_chain.init_diagnostics.total_active_cells}
                  </span>
                  <span className="forecast-badge tone-muted">
                    {surfaceSourceLabel(
                      report.disaster_chain.init_diagnostics.surface_source ??
                        report.summary.surface_source,
                      en,
                    )}
                  </span>
                  {report.disaster_chain.init_diagnostics.assimilated_4layer_soil && (
                    <span className="forecast-badge tone-accent">4-Layer NWP Soil</span>
                  )}
                  {report.disaster_chain.init_diagnostics.assimilated_snowpack && (
                    <span className="forecast-badge tone-accent">Snowpack Assim</span>
                  )}
                  {report.disaster_chain.init_diagnostics.hydrated_hydraulic_equilibrium && (
                    <span className="forecast-badge tone-accent">wa/zwt/smp Eq.</span>
                  )}
                </div>
              </div>
              <div
                className="muted forecast-mono"
                style={{ fontSize: '0.75rem', display: 'flex', gap: 14, flexWrap: 'wrap' }}
              >
                <span>
                  {en ? 'Outlets' : '独立口门'}: {report.disaster_chain.multi_outlet_count}
                </span>
                <span>
                  {en ? 'Domain Outflow' : '全域出口峰流'}:{' '}
                  {report.disaster_chain.domain_peak_outflow_m3s.toFixed(1)} m³/s
                </span>
                <span>
                  {en ? 'Max Flood Depth' : '最大洪泛水深'}:{' '}
                  {report.disaster_chain.max_inundation_depth_m.toFixed(2)} m
                </span>
                <span>
                  {en ? 'Min Wetting FoS' : '最小湿润锋 FoS'}:{' '}
                  {report.disaster_chain.min_wetting_fos.toFixed(2)}
                </span>
                <span>
                  {en ? 'Min PAW' : '最小可利用水 PAW'}:{' '}
                  {(report.disaster_chain.min_paw_fraction * 100).toFixed(0)}%
                </span>
                {report.disaster_chain.init_diagnostics.heterogeneous_soil_classes.length > 0 && (
                  <span>
                    {en ? 'Soil Classes' : '异质土壤带'}:{' '}
                    {report.disaster_chain.init_diagnostics.heterogeneous_soil_classes.join(' / ')}
                  </span>
                )}
              </div>
              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(auto-fit, minmax(190px, 1fr))',
                  gap: 8,
                }}
              >
                {report.disaster_chain.sub_hazards.map((sh) => (
                  <div
                    key={sh.id}
                    className={`forecast-kpi-card level-${sh.level}`}
                    style={{ padding: '8px 10px' }}
                  >
                    <div className="forecast-card-head">
                      <strong style={{ fontSize: '0.82rem' }}>{sh.title}</strong>
                      <span
                        className={`forecast-badge ${badgeToneForLevel(sh.level as RiskLevel)}`}
                      >
                        {severityLabel(sh.level as RiskLevel, en)} · {sh.score.toFixed(0)}
                      </span>
                    </div>
                    <div className="forecast-mono" style={{ fontSize: '0.8rem', marginTop: 4 }}>
                      {sh.physical_metric_label}:{' '}
                      <strong>{sh.physical_metric_value.toFixed(2)}</strong>
                    </div>
                    <div className="muted" style={{ fontSize: '0.73rem', marginTop: 3 }}>
                      {sh.summary}
                    </div>
                  </div>
                ))}
              </div>
              {report.disaster_chain.coupled_cascades.length > 0 && (
                <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                  {report.disaster_chain.coupled_cascades.map((c, idx) => (
                    <span key={idx} className="forecast-badge tone-warning">
                      ⛓ {c}
                    </span>
                  ))}
                </div>
              )}
            </div>
          )}

          {regional?.outlets && regional.outlets.length > 0 && (
            <div
              className="forecast-kpi-card"
              data-testid="multi-outlets-panel"
              style={{ padding: '12px 14px', overflowX: 'auto' }}
            >
              <strong style={{ fontSize: '0.88rem', display: 'block', marginBottom: 8 }}>
                {en
                  ? `Multi-Estuary & Catchment Outlets (${regional.outlets.length})`
                  : `多水系独立入海口门 / 控制断面 (${regional.outlets.length})`}
              </strong>
              <table className="forecast-table" style={{ width: '100%', fontSize: '0.78rem' }}>
                <thead>
                  <tr>
                    <th>{en ? 'Rank' : '序号'}</th>
                    <th>{en ? 'Basin / Mouth' : '水系/口门'}</th>
                    <th>{en ? 'Coords' : '坐标'}</th>
                    <th>{en ? 'Area (km²)' : '集水面积'}</th>
                    <th>{en ? 'Peak Q (m³/s)' : '峰流量'}</th>
                    <th>{en ? 'Bankfull Q' : '漫滩 Q'}</th>
                    <th>{en ? 'Stage Ratio' : '超警比'}</th>
                    <th>{en ? 'Flood Depth' : '洪泛水深'}</th>
                  </tr>
                </thead>
                <tbody>
                  {regional.outlets.map((o) => (
                    <tr
                      key={`dash-outlet-${o.rank}-${o.iy}-${o.ix}`}
                      style={{ cursor: 'pointer' }}
                      onClick={() => {
                        setSelectedCellKey(`${o.iy},${o.ix}`);
                        setTab('overview');
                      }}
                    >
                      <td className="forecast-mono">O{o.rank}</td>
                      <td>{o.basin_name}</td>
                      <td className="forecast-mono">
                        {o.lat.toFixed(2)}°N, {o.lon.toFixed(2)}°E
                      </td>
                      <td className="forecast-mono">{o.drainage_area_km2.toFixed(0)} km²</td>
                      <td className="forecast-mono">
                        <strong>{formatDischargeM3s(o.peak_discharge_m3s)}</strong>
                      </td>
                      <td className="forecast-mono">
                        {formatDischargeM3s(o.bankfull_discharge_m3s)}
                      </td>
                      <td className="forecast-mono">{o.peak_stage_ratio.toFixed(2)}×</td>
                      <td className="forecast-mono">{o.peak_flood_depth_m.toFixed(2)} m</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          <div className="forecast-kpi-grid">
            {sortedHazards.map((h) => {
              const focused = config.hazardsFocus.includes(h.id);
              return (
                <div
                  key={h.id}
                  className={`forecast-kpi-card level-${h.level} ${!focused ? 'is-unfocused' : ''}`}
                >
                  <div className="forecast-card-head">
                    <strong style={{ fontSize: '0.9rem' }}>{hazardTitle(h.id, en)}</strong>
                    <span className={`forecast-badge ${badgeToneForLevel(h.level)}`}>
                      {severityLabel(h.level, en)}
                    </span>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'baseline',
                      justifyContent: 'space-between',
                    }}
                  >
                    <span className="forecast-kpi-value">
                      {h.peak_value}{' '}
                      <small style={{ fontSize: '0.8rem', fontWeight: 500 }}>{h.unit}</small>
                    </span>
                    <span className="muted" style={{ fontSize: '0.78rem' }}>
                      {en ? `Score ${h.score}/100` : `指数 ${h.score}/100`}
                    </span>
                  </div>
                  <p className="muted" style={{ margin: 0, fontSize: '0.8rem' }}>
                    {en ? h.detail_en : h.detail_zh}
                  </p>
                </div>
              );
            })}
          </div>

          <div className="forecast-dash-split">
            <Card
              title={
                en
                  ? 'Continuous Transition ➔ Forecast Evolution (T₀ Split)'
                  : 'T₀ 前后连续演变：强迫与致灾前兆曲线'
              }
              description={
                en
                  ? `Shaded left zone shows ${report.past_days}d transition analysis up to T₀ (${sum.t0_time}); right zone spans ${report.forecast_days}d ${report.source_label} forecast.`
                  : `左侧阴影区为 T₀（${sum.t0_time}）前 ${report.past_days} 天实况过渡强迫，黄色虚线右侧为未来 ${report.forecast_days} 天 ${report.source_label} 预报演进。`
              }
            >
              <div className="forecast-chart-header">
                <div className="forecast-seg-row">
                  {(
                    [
                      [
                        'hydro',
                        hasColm
                          ? en
                            ? 'Runoff Response'
                            : '产流响应'
                          : en
                            ? 'Precip & Wetness'
                            : '降水与饱和前兆',
                      ],
                      ...(hasEnsemble && s.precip_p90_mm_h?.length
                        ? ([['ensemble', en ? 'Ensemble P10/P50/P90' : '集合 P10–P90 概率']] as [
                            OverviewChartMode,
                            string,
                          ][])
                        : []),
                      ...(hasHydroEns
                        ? ([['hydro_ens', en ? 'Hydro Plume P10–P90' : '集合洪峰包络']] as [
                            OverviewChartMode,
                            string,
                          ][])
                        : []),
                      ...(hasHydro
                        ? ([['routing', en ? 'RiverLake Routing & FoS' : '汇流洪峰与 FoS']] as [
                            OverviewChartMode,
                            string,
                          ][])
                        : []),
                      ...(hasColm
                        ? ([
                            ['soil', en ? 'Soil Profile' : '土壤水剖面'],
                            ['snow', en ? 'Snow & Freeze' : '雪冻融'],
                            ['energy', en ? 'Surface Energy' : '陆面能量'],
                          ] as [OverviewChartMode, string][])
                        : []),
                      ['cum', en ? 'Cum Rain & API' : '累计降水与 API'],
                      ['thermo', en ? 'Temp & Freeze-Thaw' : '温湿与 0℃ 冻融'],
                      ['radiation', en ? 'SW/LW Radiation' : '短波与长波辐射'],
                    ] as [OverviewChartMode, string][]
                  ).map(([id, label]) => (
                    <button
                      key={id}
                      type="button"
                      className={`forecast-seg-btn ${chartMode === id ? 'is-active' : ''}`}
                      onClick={() => setChartMode(id)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="forecast-hover-bar">
                <span>
                  <strong>{s.time_iso[activeIdx]}</strong> (
                  {activeIdx < sum.t0_index
                    ? en
                      ? 'Transition'
                      : '过渡期'
                    : en
                      ? 'Forecast'
                      : '预报期'}
                  )
                </span>
                <span>
                  {en ? 'Precip' : '降水'}: <strong>{s.precip_mm_h[activeIdx]} mm/h</strong>
                </span>
                {hasEnsemble && s.precip_p90_mm_h?.length ? (
                  <span>
                    P10–P90:{' '}
                    <strong>
                      {s.precip_p10_mm_h?.[activeIdx] ?? 0}–{s.precip_p90_mm_h?.[activeIdx] ?? 0}{' '}
                      mm/h
                    </strong>{' '}
                    (P≥3mm: <strong>{s.precip_prob_ge3_pct?.[activeIdx] ?? 0}%</strong>)
                  </span>
                ) : null}
                {hasColm && (
                  <>
                    <span>
                      f_rnof:{' '}
                      <strong>
                        {isColmValueValid(s, activeIdx)
                          ? (s.colm_rnof_mm_h?.[activeIdx] ?? '—')
                          : '—'}{' '}
                        mm/h
                      </strong>
                    </span>
                    <span>
                      h2osoi(0-10):{' '}
                      <strong>
                        {isColmValueValid(s, activeIdx)
                          ? (s.colm_h2osoi_surf_m3m3?.[activeIdx] ?? '—')
                          : '—'}{' '}
                        m³/m³
                      </strong>
                    </span>
                    <span>
                      {en ? 'CoLM Sat' : '土壤饱和度'}:{' '}
                      <strong>
                        {isColmValueValid(s, activeIdx)
                          ? (s.colm_soil_sat_pct?.[activeIdx] ?? '—')
                          : '—'}
                        %
                      </strong>
                    </span>
                    <span>
                      f_t_grnd:{' '}
                      <strong>
                        {isColmValueValid(s, activeIdx)
                          ? (s.colm_t_grnd_c?.[activeIdx] ?? '—')
                          : '—'}{' '}
                        °C
                      </strong>
                    </span>
                  </>
                )}
                {!hasColm && (
                  <>
                    <span>
                      {en ? 'Temp' : '气温'}: <strong>{s.temp_c[activeIdx]} °C</strong>
                    </span>
                    <span>
                      {en ? 'Sat Proxy' : '饱和前兆'}:{' '}
                      <strong>{s.saturation_proxy_pct[activeIdx]}%</strong>
                    </span>
                    <span>
                      API: <strong>{s.api_mm[activeIdx]} mm</strong>
                    </span>
                  </>
                )}
              </div>

              <ForecastLineChart
                data={overviewChart.data}
                seriesSpecs={overviewChart.specs}
                thresholds={overviewChart.thresholds}
                bands={overviewChart.bands}
                leftAxisLabel={overviewChart.leftLabel}
                rightAxisLabel={overviewChart.rightLabel}
                theme={theme}
                height={320}
                t0EpochS={sum.t0_epoch_s}
                t0Label={en ? 'T0 Launch' : 'T0 起报边界'}
                onHoverIndex={setHoverIdx}
              />
            </Card>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
              <Card
                title={en ? 'Detected Risk Windows' : '自动识别高风险窗口'}
                description={
                  en
                    ? 'Threshold exceedance intervals scanned across the forward forecast horizon.'
                    : '沿未来预报时间轴扫描到的强降水与高饱和阈值区间。'
                }
              >
                {report.risk_windows.length === 0 ? (
                  <p className="muted" style={{ margin: 0, fontSize: '0.85rem' }}>
                    {en
                      ? 'No heavy-rain or slope-saturation warning windows exceeded configured thresholds.'
                      : '当前预报时效内未出现超出关注阈值的强降水或坡体高饱和时段。'}
                  </p>
                ) : (
                  <div className="forecast-window-list">
                    {report.risk_windows.map((win, idx) => (
                      <div key={`${win.hazard_id}-${idx}`} className="forecast-window-item">
                        <div className="forecast-card-head">
                          <strong>{hazardTitle(win.hazard_id, en)}</strong>
                          <span className={`forecast-badge ${badgeToneForLevel(win.level)}`}>
                            {severityLabel(win.level, en)}
                          </span>
                        </div>
                        <span className="muted">{en ? win.summary_en : win.summary_zh}</span>
                      </div>
                    ))}
                  </div>
                )}
              </Card>

              <Card title={en ? 'Run Artifact & Diagnostics Metadata' : '起报产物与科学口径'}>
                <div
                  style={{ display: 'flex', flexDirection: 'column', gap: 8, fontSize: '0.83rem' }}
                >
                  <div>
                    <span className="muted">{en ? 'Model: ' : '模型版本：'}</span>
                    <strong>{modelName}</strong>
                    {sum.hydro_coupled && (
                      <span className="forecast-badge tone-accent" style={{ marginLeft: 8 }}>
                        {en ? 'GridRiverLakeFlow + FoS' : '原生 GridRiverLakeFlow + FoS'}
                      </span>
                    )}
                  </div>
                  <div>
                    <span className="muted">{en ? 'Source: ' : '驱动数据：'}</span>
                    <strong>{report.source_label}</strong>
                  </div>
                  {hasColm && (
                    <>
                      {sum.colm_landtype != null && (
                        <div>
                          <span className="muted">{en ? 'Land Cover: ' : '植被地类：'}</span>
                          <strong>{igbpLandtypeLabel(sum.colm_landtype, en)}</strong>
                        </div>
                      )}
                      <div>
                        <span className="muted">{en ? 'Surface Source: ' : '下垫面来源：'}</span>
                        <strong>
                          {surfaceSourceLabel(
                            sum.surface_source ??
                              report.disaster_chain?.init_diagnostics?.surface_source,
                            en,
                          )}
                        </strong>
                        {(sum.rawdata_path ||
                          report.disaster_chain?.init_diagnostics?.rawdata_path) && (
                          <div
                            className="forecast-mono muted"
                            style={{ wordBreak: 'break-all', marginTop: 2, fontSize: '0.72rem' }}
                          >
                            {sum.rawdata_path ||
                              report.disaster_chain?.init_diagnostics?.rawdata_path}
                          </div>
                        )}
                      </div>
                      <div>
                        <span className="muted">{en ? 'CoLM Case: ' : 'CoLM 算例目录：'}</span>
                        <div
                          className="forecast-mono"
                          style={{ wordBreak: 'break-all', marginTop: 2 }}
                        >
                          {sum.colm_case_dir}
                        </div>
                      </div>
                    </>
                  )}
                  <div>
                    <span className="muted">{en ? 'Generated: ' : '生成时刻：'}</span>
                    <span className="forecast-mono">{report.generated_at_iso}</span>
                  </div>
                  <div>
                    <span className="muted">{en ? 'Forcing File: ' : 'CoLM 强迫场路径：'}</span>
                    <div className="forecast-mono" style={{ wordBreak: 'break-all', marginTop: 2 }}>
                      {report.forcing_nc_path}
                    </div>
                  </div>
                  <Notice tone="info">
                    {hasColm
                      ? regional
                        ? en
                          ? `Executed distributed regional CoLM-rs pipeline (${regional.active_cells} active grid cells in parallel, ${sum.colm_runtime_ms ?? 0} ms); flood, landslide, snowmelt & drought metrics aggregate genuine NetCDF physics.`
                          : `已完整运行纯 Rust CoLM 区域分布式管线（${regional.active_cells} 个有效网格像元并行求解，耗时 ${sum.colm_runtime_ms ?? 0} ms），区域及各像元风险指标均基于真实物理输出。`
                        : en
                          ? `Executed pure-Rust CoLM pipeline (mksrfdata-rs → mkinidata-rs → colm-rs) in ${sum.colm_runtime_ms ?? 0} ms; flood, landslide, snowmelt & drought metrics use genuine simulated NetCDF physics.`
                          : `已完整运行纯 Rust CoLM 单点管线（mksrfdata-rs → mkinidata-rs → colm-rs，耗时 ${sum.colm_runtime_ms ?? 0} ms），所有径流、土壤湿度与雪融预警均基于真实物理历史输出。`
                      : en
                        ? `Diagnostics computed from ${report.source_label} atmospheric conversions and API precursors.`
                        : `当前展示基于 ${report.source_label} 大气强迫热力学转换与 API 水文前兆诊断（在桌面软件起报将同步执行 CoLM-rs 全物理求解）。`}
                  </Notice>
                </div>
              </Card>
            </div>
          </div>

          {regional && regionalStats && (
            <>
              <Card
                title={
                  en
                    ? 'Regional / Catchment Spatial Risk Overlay Map'
                    : '区域 / 流域致灾风险空间地理叠加图'
                }
                description={
                  en
                    ? `Interactive ${regional.ny}×${regional.nx} solved CoLM grid overlay (${regional.step_deg}° resolution). Switch metrics or click any tile to trace upstream/downstream flow paths.`
                    : `交互式展示 ${regional.ny}×${regional.nx} 网格 CoLM 求解空间场（分辨率 ${regional.step_deg}°）。切换下方指标或点击任意像元即可追踪上下游汇流路径与详情。`
                }
              >
                <div
                  className="forecast-chart-header"
                  style={{ marginBottom: 8, gap: 6, flexWrap: 'wrap' }}
                >
                  <div className="forecast-seg-row">
                    {metricOptions.map(({ id, label }) => (
                      <button
                        key={id}
                        type="button"
                        className={`forecast-seg-btn ${regionalMetric === id ? 'is-active' : ''}`}
                        onClick={() => setRegionalMetric(id)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <div className="button-row" style={{ gap: 6 }}>
                    {regionalStats.hotspotCell && (
                      <Button
                        variant="ghost"
                        style={{ padding: '3px 9px', fontSize: '0.75rem' }}
                        onClick={() =>
                          setSelectedCellKey(
                            `${regionalStats.hotspotCell!.iy},${regionalStats.hotspotCell!.ix}`,
                          )
                        }
                      >
                        {en ? 'Focus Hotspot' : '聚焦峰值热点'}
                      </Button>
                    )}
                    {regionalStats.outletCell && (
                      <Button
                        variant="ghost"
                        style={{ padding: '3px 9px', fontSize: '0.75rem' }}
                        onClick={() =>
                          setSelectedCellKey(
                            `${regionalStats.outletCell!.iy},${regionalStats.outletCell!.ix}`,
                          )
                        }
                      >
                        {en ? 'Focus Outlet' : '聚焦出口断面'}
                      </Button>
                    )}
                  </div>
                </div>
                <div
                  style={{
                    display: 'flex',
                    flexWrap: 'wrap',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    marginBottom: 10,
                    fontSize: '0.76rem',
                  }}
                >
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, alignItems: 'center' }}>
                    {regionalMetric === 'overall_score' ? (
                      (
                        [
                          ['normal', '#16a34a', en ? 'Normal' : '常规'],
                          ['watch', '#0284c7', en ? 'Watch' : '关注'],
                          ['warning', '#ea580c', en ? 'Warning' : '预警'],
                          ['danger', '#dc2626', en ? 'Danger' : '高危'],
                        ] as const
                      ).map(([lvl, color, label]) => (
                        <span
                          key={lvl}
                          style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}
                        >
                          <span
                            style={{
                              width: 10,
                              height: 10,
                              borderRadius: 2,
                              background: color,
                              display: 'inline-block',
                            }}
                          />
                          <span>{label}</span>
                        </span>
                      ))
                    ) : (
                      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                        <span>{regionalMetricLabel(regionalMetric, en)}:</span>
                        <span className="forecast-mono">
                          {formatRegionalCellMetricText(regionalStats.minVal, regionalMetric)}
                        </span>
                        <span
                          style={{
                            width: 72,
                            height: 8,
                            borderRadius: 4,
                            display: 'inline-block',
                            background:
                              regionalMetric === 'slope_fos_min'
                                ? 'linear-gradient(90deg, hsla(10,78%,40%,0.86), hsla(195,78%,50%,0.42))'
                                : regionalMetric === 'colm_scv_peak_mm'
                                  ? 'linear-gradient(90deg, hsla(210,82%,58%,0.4), hsla(155,82%,42%,0.85))'
                                  : regionalMetric === 'elevation_m'
                                    ? 'linear-gradient(90deg, hsla(145,68%,46%,0.5), hsla(28,68%,40%,0.86))'
                                    : regionalMetric === 'drainage_area_km2'
                                      ? 'linear-gradient(90deg, hsla(192,82%,56%,0.4), hsla(216,82%,40%,0.88))'
                                      : 'linear-gradient(90deg, hsla(195,78%,50%,0.42), hsla(10,78%,40%,0.86))',
                          }}
                        />
                        <span className="forecast-mono">
                          {formatRegionalCellMetricText(regionalStats.maxVal, regionalMetric)}
                        </span>
                      </span>
                    )}
                    {regional.hydro_coupled && (
                      <>
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                          <span
                            style={{
                              width: 14,
                              height: 2.5,
                              background: '#38bdf8',
                              borderRadius: 2,
                              display: 'inline-block',
                            }}
                          />
                          <span>{en ? 'RiverLake Network' : '网格河湖流河网'}</span>
                        </span>
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                          <span
                            style={{
                              width: 14,
                              height: 2.5,
                              background: '#10b981',
                              borderRadius: 2,
                              display: 'inline-block',
                            }}
                          />
                          <span>{en ? 'Upstream Basin' : '上游汇水支流'}</span>
                        </span>
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                          <span
                            style={{
                              width: 14,
                              height: 2.5,
                              background: '#f59e0b',
                              borderRadius: 2,
                              display: 'inline-block',
                            }}
                          />
                          <span>{en ? 'Downstream Path' : '下游归槽路径'}</span>
                        </span>
                      </>
                    )}
                    {regional.hydro_coupled &&
                      regional.outlet_lat != null &&
                      regional.outlet_lon != null && (
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                          <span
                            style={{
                              width: 9,
                              height: 9,
                              background: '#06b6d4',
                              border: '1px solid #ffffff',
                              transform: 'rotate(45deg)',
                              display: 'inline-block',
                            }}
                          />
                          <span>{en ? 'Basin Outlet' : '流域出口控制断面'}</span>
                        </span>
                      )}
                  </div>
                  <div className="button-row" style={{ gap: 6 }}>
                    <Button
                      variant="secondary"
                      style={{ padding: '4px 10px', fontSize: '0.78rem' }}
                      onClick={() => void handleExport('cells_csv')}
                    >
                      {en ? 'Export Regional Cells (.csv)' : '导出区域网格表 (.csv)'}
                    </Button>
                    <Button
                      variant="secondary"
                      style={{ padding: '4px 10px', fontSize: '0.78rem' }}
                      onClick={() => void handleExport('geojson')}
                    >
                      {en ? 'Export GeoJSON' : '导出空间 GeoJSON'}
                    </Button>
                  </div>
                </div>
                <GeoPreviewMap
                  lat={0.5 * (regional.bbox[0] + regional.bbox[2])}
                  lon={0.5 * (regional.bbox[1] + regional.bbox[3])}
                  siteName={report.site_name}
                  en={en}
                  theme={theme}
                  spatialMode={regional.spatial_mode}
                  bbox={regional.bbox}
                  polygon={regional.polygon}
                  gridStepDeg={regional.step_deg}
                  regionalCells={regional.cells}
                  regionalMetric={regionalMetric}
                  metricMin={regionalStats.minVal}
                  metricMax={regionalStats.maxVal}
                  selectedCellKey={
                    regionalStats.activeCell
                      ? `${regionalStats.activeCell.iy},${regionalStats.activeCell.ix}`
                      : selectedCellKey
                  }
                  hotspotCoord={{ lat: regional.hotspot_lat, lon: regional.hotspot_lon }}
                  outletCoord={
                    regional.hydro_coupled &&
                    regional.outlet_lat != null &&
                    regional.outlet_lon != null
                      ? {
                          lat: regional.outlet_lat,
                          lon: regional.outlet_lon,
                          dischargeM3s: regional.outlet_discharge_peak_m3s,
                        }
                      : null
                  }
                  onSelectCell={(cell) => setSelectedCellKey(`${cell.iy},${cell.ix}`)}
                />
              </Card>

              <div className="forecast-dash-split">
                <Card
                  title={
                    en
                      ? 'Spatial Hazard Grid Heatmap (2D Catchment / Mesh)'
                      : '区域网格空间风险热力矩阵 (North-Up)'
                  }
                  description={
                    en
                      ? `Click any active cell (${regional.ny} rows × ${regional.nx} cols) to inspect local rain, runoff, soil wetness and snowpack.`
                      : `上北下南展示 ${regional.ny} 行 × ${regional.nx} 列像元空间分布；点击任意有效像元可查看局部降水、产流与饱和详情。`
                  }
                >
                  <div className="forecast-chart-header">
                    <div className="forecast-seg-row">
                      {metricOptions.map(({ id, label }) => (
                        <button
                          key={id}
                          type="button"
                          className={`forecast-seg-btn ${regionalMetric === id ? 'is-active' : ''}`}
                          onClick={() => setRegionalMetric(id)}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div
                    style={{
                      display: 'grid',
                      gridTemplateColumns: `repeat(${regional.nx}, minmax(40px, 1fr))`,
                      gap: 4,
                      marginTop: 10,
                    }}
                  >
                    {regionalStats.rows.flatMap((iy) =>
                      regionalStats.cols.map((ix) => {
                        const key = `${iy},${ix}`;
                        const cell = regionalStats.cellMap.get(key);
                        if (!cell) {
                          return (
                            <div
                              key={key}
                              title={en ? 'Outside watershed mask' : '流域掩膜外像元'}
                              style={{
                                minHeight: 42,
                                borderRadius: 6,
                                border: '1px dashed var(--line)',
                                opacity: 0.3,
                              }}
                            />
                          );
                        }
                        const isSelected =
                          regionalStats.activeCell?.iy === cell.iy &&
                          regionalStats.activeCell?.ix === cell.ix;
                        const val = regionalCellMetricValue(cell, regionalMetric);
                        const bg = regionalCellBgColor(
                          cell,
                          regionalMetric,
                          regionalStats.minVal,
                          regionalStats.maxVal,
                        );
                        return (
                          <button
                            key={key}
                            type="button"
                            onClick={() => setSelectedCellKey(key)}
                            title={`${cell.lat.toFixed(3)}°N, ${cell.lon.toFixed(3)}°E · ${severityLabel(cell.overall_level, en)}`}
                            style={{
                              minHeight: 42,
                              borderRadius: 6,
                              border: isSelected
                                ? '2px solid var(--fg)'
                                : '1px solid rgba(148, 163, 184, 0.35)',
                              background: bg,
                              color: '#ffffff',
                              textShadow: '0 1px 2px rgba(15, 23, 42, 0.7)',
                              fontSize: '0.72rem',
                              fontWeight: 600,
                              padding: '4px 3px',
                              cursor: 'pointer',
                              display: 'flex',
                              flexDirection: 'column',
                              alignItems: 'center',
                              justifyContent: 'center',
                              lineHeight: 1.15,
                            }}
                          >
                            <span>{formatRegionalCellMetricText(val, regionalMetric)}</span>
                            <span style={{ fontSize: '0.62rem', opacity: 0.88 }}>
                              {cell.lat.toFixed(2)}°
                            </span>
                          </button>
                        );
                      }),
                    )}
                  </div>

                  {regionalStats.activeCell && (
                    <div
                      className="forecast-window-item"
                      style={{ marginTop: 12, display: 'flex', flexDirection: 'column', gap: 6 }}
                    >
                      <div className="forecast-card-head">
                        <strong className="forecast-mono" style={{ fontSize: '0.84rem' }}>
                          {en ? 'Selected Cell' : '当前聚焦像元'} (iy={regionalStats.activeCell.iy},
                          ix={regionalStats.activeCell.ix}) ·{' '}
                          {regionalStats.activeCell.lat.toFixed(3)}°N,{' '}
                          {regionalStats.activeCell.lon.toFixed(3)}°E
                        </strong>
                        <span
                          className={`forecast-badge ${badgeToneForLevel(regionalStats.activeCell.overall_level)}`}
                        >
                          {severityLabel(regionalStats.activeCell.overall_level, en)} ·{' '}
                          {regionalStats.activeCell.overall_score}/100
                        </span>
                      </div>
                      <div
                        style={{
                          display: 'grid',
                          gridTemplateColumns: 'repeat(auto-fit, minmax(120px, 1fr))',
                          gap: 8,
                          fontSize: '0.78rem',
                        }}
                      >
                        <span>
                          {en ? 'Total Rain:' : '总降水：'}{' '}
                          <strong>
                            {regionalStats.activeCell.forecast_precip_total_mm.toFixed(1)} mm
                          </strong>
                        </span>
                        <span>
                          {en ? 'Max 1h Rain:' : '最大小时雨强：'}{' '}
                          <strong>
                            {regionalStats.activeCell.max_precip_1h_mm.toFixed(2)} mm/h
                          </strong>
                        </span>
                        <span>
                          {en ? 'CoLM Runoff:' : 'CoLM 径流：'}{' '}
                          <strong>
                            {regionalStats.activeCell.colm_runoff_total_mm.toFixed(1)} mm
                          </strong>
                        </span>
                        <span>
                          {en ? 'Peak Soil Sat:' : '土壤饱和峰值：'}{' '}
                          <strong>{regionalStats.activeCell.soil_sat_peak_pct.toFixed(1)}%</strong>
                        </span>
                        <span>
                          {en ? 'Peak SWE:' : '雪当量峰值：'}{' '}
                          <strong>{regionalStats.activeCell.colm_scv_peak_mm.toFixed(1)} mm</strong>
                        </span>
                        {regionalStats.activeCell.elevation_m != null && (
                          <span>
                            {en ? 'DEM Elevation:' : '海拔高程：'}{' '}
                            <strong className="forecast-mono">
                              {Math.round(regionalStats.activeCell.elevation_m)} m
                            </strong>
                          </span>
                        )}
                        {regionalStats.activeCell.prob_24h_ge25_pct != null && (
                          <span>
                            {en ? 'Ensemble P10–P90 / P≥25:' : '集合 P10–P90 / ≥25mm 概率：'}{' '}
                            <strong className="forecast-mono">
                              {(regionalStats.activeCell.ensemble_precip_p10_mm ?? 0).toFixed(1)}–
                              {(regionalStats.activeCell.ensemble_precip_p90_mm ?? 0).toFixed(1)} mm
                              ({regionalStats.activeCell.prob_24h_ge25_pct.toFixed(0)}%)
                            </strong>
                          </span>
                        )}
                        {regional.hydro_coupled && (
                          <>
                            <span>
                              {en ? 'Slope / Catchment:' : '地形坡度 / 汇水区：'}{' '}
                              <strong className="forecast-mono">
                                {(regionalStats.activeCell.slope_deg ?? 0).toFixed(1)}° /{' '}
                                {(regionalStats.activeCell.drainage_area_km2 ?? 0).toFixed(0)} km²
                              </strong>
                            </span>
                            <span>
                              {en ? 'Routed Q Peak:' : '汇流峰值流量：'}{' '}
                              <strong>
                                {formatDischargeM3s(
                                  regionalStats.activeCell.routed_discharge_peak_m3s ?? 0,
                                )}{' '}
                                m³/s
                              </strong>
                            </span>
                            <span>
                              {en ? 'Min Slope FoS:' : '边坡安全系数 FoS：'}{' '}
                              <strong>
                                {(regionalStats.activeCell.slope_fos_min ?? 9.99).toFixed(2)}
                              </strong>
                            </span>
                            {regionalStats.activeCell.flow_to_iy != null &&
                            regionalStats.activeCell.flow_to_ix != null ? (
                              <span>
                                {en ? 'Downstream Cell:' : '下游汇入：'}{' '}
                                <button
                                  type="button"
                                  className="forecast-seg-btn"
                                  style={{ padding: '1px 6px', fontSize: '0.73rem' }}
                                  onClick={() =>
                                    setSelectedCellKey(
                                      `${regionalStats.activeCell!.flow_to_iy},${regionalStats.activeCell!.flow_to_ix}`,
                                    )
                                  }
                                >
                                  ↳ ({regionalStats.activeCell.flow_to_iy},
                                  {regionalStats.activeCell.flow_to_ix})
                                </button>
                                {regionalStats.activeTopology.downstreamPathCells.length > 1 && (
                                  <span className="muted" style={{ marginLeft: 4 }}>
                                    (
                                    {en
                                      ? `${regionalStats.activeTopology.downstreamPathCells.length - 1} reaches to outlet`
                                      : `距出口 ${regionalStats.activeTopology.downstreamPathCells.length - 1} 级`}
                                    )
                                  </span>
                                )}
                              </span>
                            ) : (
                              <span>
                                {en ? 'Drainage Role:' : '水文角色：'}{' '}
                                <strong>{en ? 'Basin / Edge Outlet' : '流域出口控制像元'}</strong>
                              </span>
                            )}
                            <span>
                              {en ? 'Upstream Inflows:' : '上游支流汇入：'}{' '}
                              {regionalStats.activeTopology.directUpstreamCells.length > 0 ? (
                                <span
                                  style={{
                                    display: 'inline-flex',
                                    flexWrap: 'wrap',
                                    gap: 4,
                                    alignItems: 'center',
                                  }}
                                >
                                  <strong className="forecast-mono">
                                    {regionalStats.activeTopology.upstreamCellKeys.size}
                                    {en ? ' cells' : ' 像元'}
                                  </strong>
                                  {regionalStats.activeTopology.directUpstreamCells
                                    .slice(0, 4)
                                    .map((up) => (
                                      <button
                                        key={`up-${up.iy}-${up.ix}`}
                                        type="button"
                                        className="forecast-seg-btn"
                                        style={{ padding: '1px 5px', fontSize: '0.71rem' }}
                                        onClick={() => setSelectedCellKey(`${up.iy},${up.ix}`)}
                                      >
                                        ↗ ({up.iy},{up.ix})
                                      </button>
                                    ))}
                                </span>
                              ) : (
                                <strong>{en ? 'Headwater cell (0)' : '源头产流像元 (0)'}</strong>
                              )}
                            </span>
                          </>
                        )}
                        <span>
                          {en ? 'F/L/S/D:' : '洪/滑/融/旱：'}{' '}
                          <strong className="forecast-mono">
                            {regionalStats.activeCell.flood_score}/
                            {regionalStats.activeCell.landslide_score}/
                            {regionalStats.activeCell.snowmelt_score}/
                            {regionalStats.activeCell.drought_score}
                          </strong>
                        </span>
                      </div>
                    </div>
                  )}
                </Card>

                <Card
                  title={en ? 'Hotspot Cell Ranking' : '高风险像元排行'}
                  description={
                    en
                      ? 'Active domain grid cells ranked by composite hazard score or current spatial metric.'
                      : '按综合致灾指数或当前空间指标排序，快速定位重点防控与极值像元。'
                  }
                >
                  {regionalMetric !== 'overall_score' && (
                    <div
                      className="forecast-chart-header"
                      style={{ marginBottom: 8, justifyContent: 'flex-end' }}
                    >
                      <div className="forecast-seg-row">
                        <button
                          type="button"
                          className={`forecast-seg-btn ${!sortRankByMetric ? 'is-active' : ''}`}
                          onClick={() => setSortRankByMetric(false)}
                        >
                          {en ? 'Sort: Risk Score' : '按综合风险'}
                        </button>
                        <button
                          type="button"
                          className={`forecast-seg-btn ${sortRankByMetric ? 'is-active' : ''}`}
                          onClick={() => setSortRankByMetric(true)}
                        >
                          {en ? 'Sort: Active Metric' : '按当前指标'}
                        </button>
                      </div>
                    </div>
                  )}
                  <div style={{ overflowX: 'auto', maxHeight: 360 }}>
                    <table
                      className="forecast-table"
                      style={{ width: '100%', fontSize: '0.79rem' }}
                    >
                      <thead>
                        <tr>
                          <th>#</th>
                          <th>{en ? 'Lat / Lon' : '经纬度'}</th>
                          {hasRegionalElevation && <th>{en ? 'Elev' : '海拔'}</th>}
                          <th>{en ? 'Precip' : '降水'}</th>
                          <th>{en ? 'Runoff' : '径流'}</th>
                          <th>{en ? 'Sat%' : '饱和%'}</th>
                          {hasRegionalProb && <th>P(≥25mm)</th>}
                          {regional.hydro_coupled && (
                            <>
                              <th>Q(m³/s)</th>
                              <th>FoS</th>
                            </>
                          )}
                          <th>{en ? 'Risk' : '等级'}</th>
                        </tr>
                      </thead>
                      <tbody>
                        {regionalStats.ranked.slice(0, 16).map((cell, idx) => {
                          const key = `${cell.iy},${cell.ix}`;
                          const active =
                            regionalStats.activeCell?.iy === cell.iy &&
                            regionalStats.activeCell?.ix === cell.ix;
                          return (
                            <tr
                              key={key}
                              onClick={() => setSelectedCellKey(key)}
                              style={{
                                cursor: 'pointer',
                                background: active ? 'rgba(14, 165, 233, 0.12)' : undefined,
                              }}
                            >
                              <td>{idx + 1}</td>
                              <td className="forecast-mono">
                                {cell.lat.toFixed(2)}°, {cell.lon.toFixed(2)}°
                              </td>
                              {hasRegionalElevation && (
                                <td className="forecast-mono">
                                  {cell.elevation_m != null
                                    ? `${Math.round(cell.elevation_m)}m`
                                    : '—'}
                                </td>
                              )}
                              <td>{cell.forecast_precip_total_mm.toFixed(1)}</td>
                              <td>{cell.colm_runoff_total_mm.toFixed(1)}</td>
                              <td>{cell.soil_sat_peak_pct.toFixed(0)}%</td>
                              {hasRegionalProb && (
                                <td className="forecast-mono">
                                  {(cell.prob_24h_ge25_pct ?? 0).toFixed(0)}%
                                </td>
                              )}
                              {regional.hydro_coupled && (
                                <>
                                  <td className="forecast-mono">
                                    {formatDischargeM3s(cell.routed_discharge_peak_m3s ?? 0)}
                                  </td>
                                  <td className="forecast-mono">
                                    {(cell.slope_fos_min ?? 9.99).toFixed(2)}
                                  </td>
                                </>
                              )}
                              <td>
                                <span
                                  className={`forecast-badge ${badgeToneForLevel(cell.overall_level)}`}
                                >
                                  {severityLabel(cell.overall_level, en)} · {cell.overall_score}
                                </span>
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>
                </Card>
              </div>

              {cellDrilldownChart && (
                <Card
                  title={
                    en
                      ? `Selected Cell Hourly Evolution · (${cellDrilldownChart.cell.iy}, ${cellDrilldownChart.cell.ix}) · ${cellDrilldownChart.cell.lat.toFixed(2)}°N, ${cellDrilldownChart.cell.lon.toFixed(2)}°E`
                      : `当前像元逐时过程线 · (${cellDrilldownChart.cell.iy}, ${cellDrilldownChart.cell.ix}) · ${cellDrilldownChart.cell.lat.toFixed(2)}°N, ${cellDrilldownChart.cell.lon.toFixed(2)}°E`
                  }
                  description={
                    en
                      ? 'Click any active grid cell, heatmap tile, upstream tributary, or ranking row above to inspect its local hourly trajectory.'
                      : '在上方空间分布图、热力矩阵、支流跳转按钮或风险排行中点选任意像元，即可联动查看其逐时产汇流与饱和动态。'
                  }
                >
                  <div className="forecast-chart-header">
                    <div className="forecast-seg-row">
                      <button
                        type="button"
                        className={`forecast-seg-btn ${cellDrilldownChart.mode === 'hydro' ? 'is-active' : ''}`}
                        onClick={() => setCellChartMode('hydro')}
                      >
                        {en ? 'Cell Precip, Runoff & Sat%' : '像元降水 / 径流 / 饱和度'}
                      </button>
                      {cellDrilldownChart.hasRouting && (
                        <button
                          type="button"
                          className={`forecast-seg-btn ${cellDrilldownChart.mode === 'routing' ? 'is-active' : ''}`}
                          onClick={() => setCellChartMode('routing')}
                        >
                          {en ? 'Cell Routed Q vs Outlet Q' : '像元汇流 vs 出口洪峰'}
                        </button>
                      )}
                    </div>
                  </div>
                  <div className="forecast-hover-bar">
                    <span>
                      <strong>{s.time_iso[activeCellTimeIdx]}</strong> (
                      {activeCellTimeIdx < sum.t0_index
                        ? en
                          ? 'Transition'
                          : '过渡期'
                        : en
                          ? 'Forecast'
                          : '预报期'}
                      )
                    </span>
                    <span>
                      {en ? 'Precip' : '降水'}:{' '}
                      <strong>
                        {cellDrilldownChart.cell.cell_series?.precip_mm_h[activeCellTimeIdx] ?? 0}{' '}
                        mm/h
                      </strong>
                    </span>
                    <span>
                      {en ? 'Runoff' : '径流'}:{' '}
                      <strong>
                        {isColmValueValid(
                          {
                            epoch_s: s.epoch_s,
                            colm_valid_from_epoch_s:
                              cellDrilldownChart.cell.cell_series?.colm_valid_from_epoch_s ??
                              s.colm_valid_from_epoch_s,
                          },
                          activeCellTimeIdx,
                        )
                          ? (cellDrilldownChart.cell.cell_series?.runoff_mm_h[activeCellTimeIdx] ??
                            '—')
                          : '—'}{' '}
                        mm/h
                      </strong>
                    </span>
                    <span>
                      {en ? 'Soil Sat' : '饱和度'}:{' '}
                      <strong>
                        {isColmValueValid(
                          {
                            epoch_s: s.epoch_s,
                            colm_valid_from_epoch_s:
                              cellDrilldownChart.cell.cell_series?.colm_valid_from_epoch_s ??
                              s.colm_valid_from_epoch_s,
                          },
                          activeCellTimeIdx,
                        )
                          ? (cellDrilldownChart.cell.cell_series?.soil_sat_pct[activeCellTimeIdx] ??
                            '—')
                          : '—'}
                        %
                      </strong>
                    </span>
                    {cellDrilldownChart.hasRouting && (
                      <span>
                        {en ? 'Cell Q' : '像元流量'}:{' '}
                        <strong>
                          {isColmValueValid(
                            {
                              epoch_s: s.epoch_s,
                              colm_valid_from_epoch_s:
                                cellDrilldownChart.cell.cell_series?.colm_valid_from_epoch_s ??
                                s.colm_valid_from_epoch_s,
                            },
                            activeCellTimeIdx,
                          )
                            ? (cellDrilldownChart.cell.cell_series?.routed_discharge_m3s?.[
                                activeCellTimeIdx
                              ] ?? '—')
                            : '—'}{' '}
                          m³/s
                        </strong>
                      </span>
                    )}
                  </div>
                  <ForecastLineChart
                    data={cellDrilldownChart.data}
                    seriesSpecs={cellDrilldownChart.specs}
                    thresholds={cellDrilldownChart.thresholds}
                    leftAxisLabel={cellDrilldownChart.leftLabel}
                    rightAxisLabel={cellDrilldownChart.rightLabel}
                    theme={theme}
                    height={235}
                    t0EpochS={sum.t0_epoch_s}
                    t0Label={en ? 'T0 Launch' : 'T0 起报边界'}
                    onHoverIndex={setCellHoverIdx}
                  />
                </Card>
              )}
            </>
          )}
        </>
      )}

      {tab === 'hazards' && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          <div className="forecast-grid">
            {report.hazards.map((h) => (
              <Card key={h.id} title={hazardTitle(h.id, en)}>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                  <div className="forecast-card-head">
                    <span className="forecast-kpi-value">
                      {h.peak_value} <small style={{ fontSize: '0.85rem' }}>{h.unit}</small>
                    </span>
                    <span className={`forecast-badge ${badgeToneForLevel(h.level)}`}>
                      {severityLabel(h.level, en)} · {h.score}/100
                    </span>
                  </div>
                  <p style={{ margin: 0, fontSize: '0.86rem' }}>{en ? h.detail_en : h.detail_zh}</p>
                  {h.peak_time && (
                    <span className="muted" style={{ fontSize: '0.8rem' }}>
                      {en ? 'Peak timestamp (UTC): ' : '峰值出现时刻 (UTC)：'}
                      <span className="forecast-mono">{h.peak_time}</span>
                    </span>
                  )}
                </div>
              </Card>
            ))}
          </div>

          <Card
            title={
              hasColm
                ? en
                  ? 'CoLM-rs Soil Saturation & Runoff Trajectory'
                  : 'CoLM-rs 土壤饱和度与真实产流响应轨迹'
                : en
                  ? 'Hydrological & Slope Wetting Trajectory'
                  : '产流过程与坡体饱和前兆细粒度演变'
            }
            description={
              hasColm
                ? en
                  ? 'Displays simulated CoLM 0–60 cm root-zone soil saturation (% θ/θs) against total hourly runoff f_rnof (mm/h).'
                  : '展示 CoLM-rs 求解的 0–60 cm 根区土壤饱和度（%）与逐时总径流 f_rnof（mm/h），直观定位暴雨叠加高饱和致灾峰值。'
                : en
                  ? 'Illustrates how past 5-day transition moisture bridges into forward rainfall runoff excess and slope wetting buildup.'
                  : '对比前期雨量指数 API、饱和度前兆（含 55%/75%/88% 阈值参考线）及有效产流响应。'
            }
          >
            <ForecastLineChart
              data={
                hasColm
                  ? [
                      s.epoch_s,
                      maskInvalidColmValues(s, s.colm_soil_sat_pct ?? []),
                      maskInvalidColmValues(s, s.colm_rnof_mm_h ?? []),
                    ]
                  : [s.epoch_s, s.saturation_proxy_pct, s.runoff_proxy_mm_h]
              }
              seriesSpecs={[
                {
                  label: hasColm
                    ? en
                      ? 'CoLM 0–60 cm Saturation (%)'
                      : 'CoLM 0–60 cm 土壤饱和度 (%)'
                    : en
                      ? 'Slope Saturation Proxy (%)'
                      : '坡体饱和前兆 (%)',
                  stroke: '#ea580c',
                  width: 2.1,
                  scale: 'y',
                },
                {
                  label: hasColm
                    ? en
                      ? 'CoLM Total Runoff f_rnof (mm/h)'
                      : 'CoLM 总径流 f_rnof (mm/h)'
                    : en
                      ? 'Runoff Excess Proxy (mm/h)'
                      : '产流响应指数 (mm/h)',
                  stroke: '#0284c7',
                  fill: 'rgba(2, 132, 199, 0.2)',
                  width: 1.7,
                  scale: 'y2',
                },
              ]}
              thresholds={[
                {
                  value: 88,
                  label: en ? '88% Severe Landslide Precursor' : '88% 高危饱和阈值',
                  stroke: '#dc2626',
                  scale: 'y',
                },
                {
                  value: 75,
                  label: en ? '75% Warning' : '75% 橙色预警',
                  stroke: '#d97706',
                  scale: 'y',
                },
              ]}
              leftAxisLabel="%"
              rightAxisLabel="mm/h"
              theme={theme}
              height={280}
              t0EpochS={sum.t0_epoch_s}
              t0Label={en ? 'T0 Split' : 'T0 分界'}
            />
          </Card>

          <Card
            title={
              en
                ? 'Freeze-Thaw 0°C Oscillation & Thermal Comfort'
                : '低温 0℃ 冻融穿越与温露点差过程'
            }
          >
            <ForecastLineChart
              data={[s.epoch_s, s.temp_c, s.dewpoint_c]}
              seriesSpecs={[
                {
                  label: en ? 'Air Temp (°C)' : '2m 气温 (℃)',
                  stroke: '#e11d48',
                  width: 2.0,
                },
                {
                  label: en ? 'Dew Point (°C)' : '露点温度 (℃)',
                  stroke: '#0d9488',
                  dash: [5, 3],
                  width: 1.6,
                },
              ]}
              thresholds={[
                {
                  value: 0,
                  label: '0°C',
                  stroke: '#0284c7',
                },
              ]}
              leftAxisLabel="°C"
              theme={theme}
              height={250}
              t0EpochS={sum.t0_epoch_s}
              t0Label={en ? 'T0 Split' : 'T0 分界'}
            />
          </Card>
        </div>
      )}

      {tab === 'forcing' && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          <Card
            title={
              en
                ? 'CoLM Forcing Variables Statistical Summary'
                : 'CoLM 驱动强迫场物理量统计对比（过渡期 vs 预报期）'
            }
            description={
              en
                ? `Mean values across the ${sum.past_hours}h transition bridge compared with min/mean/max across the ${sum.forecast_hours}h forward forecast (${report.source_label}${regional ? ', area-weighted mean' : ''}).`
                : `校验从 ${report.source_label} 转换为 CoLM 标准单位后的气象与辐射变量范围（前 ${sum.past_hours}h 过渡期均值对比未来 ${sum.forecast_hours}h 统计值${regional ? '；区域模式按 cos(lat) 面积加权统计' : ''}）。`
            }
          >
            <div className="forecast-table-wrap">
              <table className="forecast-table">
                <thead>
                  <tr>
                    <th>{en ? 'Variable' : '变量'}</th>
                    <th>{en ? 'Unit' : '单位'}</th>
                    <th>{en ? 'Transition Mean (<T₀)' : '过渡期均值 (<T₀)'}</th>
                    <th>{en ? 'Forecast Min' : '预报极小值'}</th>
                    <th>{en ? 'Forecast Mean' : '预报均值'}</th>
                    <th>{en ? 'Forecast Max' : '预报极大值'}</th>
                  </tr>
                </thead>
                <tbody>
                  {varStats.map((row) => (
                    <tr key={row.id}>
                      <td>
                        <strong>{en ? row.labelEn : row.labelZh}</strong>
                      </td>
                      <td className="muted">{row.unit}</td>
                      <td>{row.pastMean.toFixed(2)}</td>
                      <td>{row.forecastMin.toFixed(2)}</td>
                      <td>{row.forecastMean.toFixed(2)}</td>
                      <td>{row.forecastMax.toFixed(2)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </Card>

          <Card
            title={en ? 'Hourly Sequence Inspector' : '逐小时强迫与诊断数据明细'}
            description={
              en
                ? 'Showing up to 120 matching rows; export full hourly CSV in Tab 4.'
                : '列表最多展示前 120 条匹配时段，完整逐小时矩阵可在第 4 页签一键导出 CSV。'
            }
          >
            <div className="forecast-seg-row" style={{ marginBottom: 12 }}>
              {(
                [
                  ['forecast', en ? 'Forecast Only (≥ T₀)' : '仅预报期 (≥ T₀)'],
                  ['risk', en ? 'Elevated Risk / Rain Hours' : '仅筛选强降水/高湿/近 0℃ 时段'],
                  ['all', en ? 'All Hours (Transition + Forecast)' : '全部时段（含 T₀ 前过渡）'],
                ] as [TableFilterMode, string][]
              ).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  className={`forecast-seg-btn ${tableFilter === id ? 'is-active' : ''}`}
                  onClick={() => setTableFilter(id)}
                >
                  {label}
                </button>
              ))}
            </div>

            <div className="forecast-table-wrap">
              <table className="forecast-table">
                <thead>
                  <tr>
                    <th>UTC Time</th>
                    <th>{en ? 'Phase' : '阶段'}</th>
                    <th>T (°C)</th>
                    <th>RH (%)</th>
                    <th>Precip (mm/h)</th>
                    <th>Wind (m/s)</th>
                    <th>SW (W/m²)</th>
                    <th>API (mm)</th>
                    {hasColm ? (
                      <>
                        <th>f_rnof (mm/h)</th>
                        <th>h2osoi (m³/m³)</th>
                        <th>CoLM Sat (%)</th>
                        <th>SWE (mm)</th>
                        <th>T_grnd (°C)</th>
                      </>
                    ) : (
                      <th>Sat Proxy (%)</th>
                    )}
                  </tr>
                </thead>
                <tbody>
                  {filteredRows.map((i) => (
                    <tr key={s.time_iso[i]}>
                      <td className="forecast-mono">{s.time_iso[i]}</td>
                      <td>
                        <span
                          className={`forecast-badge ${
                            i < sum.t0_index ? 'tone-muted' : 'tone-accent'
                          }`}
                        >
                          {i < sum.t0_index
                            ? en
                              ? 'Transition'
                              : '过渡'
                            : en
                              ? 'Forecast'
                              : '预报'}
                        </span>
                      </td>
                      <td>{s.temp_c[i]}</td>
                      <td>{s.rh_pct[i]}</td>
                      <td style={{ fontWeight: s.precip_mm_h[i] >= 1 ? 700 : 400 }}>
                        {s.precip_mm_h[i]}
                      </td>
                      <td>{s.wind_ms[i]}</td>
                      <td>{s.sw_down_w_m2[i]}</td>
                      <td>{s.api_mm[i]}</td>
                      {hasColm ? (
                        <>
                          <td>{isColmValueValid(s, i) ? (s.colm_rnof_mm_h?.[i] ?? '—') : '—'}</td>
                          <td>
                            {isColmValueValid(s, i) ? (s.colm_h2osoi_surf_m3m3?.[i] ?? '—') : '—'}
                          </td>
                          <td>
                            {isColmValueValid(s, i) ? (s.colm_soil_sat_pct?.[i] ?? '—') : '—'}%
                          </td>
                          <td>{isColmValueValid(s, i) ? (s.colm_scv_mm?.[i] ?? '—') : '—'}</td>
                          <td>{isColmValueValid(s, i) ? (s.colm_t_grnd_c?.[i] ?? '—') : '—'}</td>
                        </>
                      ) : (
                        <td>{s.saturation_proxy_pct[i]}%</td>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </Card>
        </div>
      )}

      {tab === 'tracking' && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          <Card
            title={
              en ? 'Multi-Run Forecast Consistency Comparison' : '多次起报一致性与滚动订正对比'
            }
            description={
              en
                ? 'Compares the current run against previously cached runs over overlapping UTC hours.'
                : '将最近保存的多轮起报结果按共同 UTC 时标叠加对比，便于追踪模式滚动更新后降水与前兆指标的一致性漂移。'
            }
          >
            <div className="forecast-seg-row" style={{ marginBottom: 12 }}>
              {(
                [
                  ['api', en ? 'Soil Saturation (%)' : '土壤饱和度对比 (%)'],
                  ['runoff', en ? 'Total Runoff (mm/h)' : '总径流过程对比 (mm/h)'],
                  ['precip', en ? 'Precipitation (mm/h)' : '逐时降水对比 (mm/h)'],
                  ['temp', en ? 'Temperature (°C)' : '气温曲线对比 (℃)'],
                ] as ['api' | 'runoff' | 'precip' | 'temp', string][]
              ).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  className={`forecast-seg-btn ${compareMetric === id ? 'is-active' : ''}`}
                  onClick={() => setCompareMetric(id)}
                >
                  {label}
                </button>
              ))}
            </div>
            {comparisonData ? (
              <ForecastLineChart
                data={comparisonData.data}
                seriesSpecs={comparisonData.specs}
                theme={theme}
                height={280}
                t0EpochS={sum.t0_epoch_s}
                t0Label={en ? 'Current T0' : '当前 T0'}
              />
            ) : (
              <p className="muted" style={{ margin: 0 }}>
                {en ? 'No saved runs to compare yet.' : '暂无多次历史起报缓存。'}
              </p>
            )}
          </Card>

          <Card
            title={
              en ? 'Export Operational Briefing & Data Artifacts' : '一键导出灾情简报与科研分析数据'
            }
          >
            <div className="button-row" style={{ flexWrap: 'wrap' }}>
              <Button variant="primary" onClick={() => void handleExport('md')}>
                {en ? 'Export Warning Briefing (.md)' : '导出灾情预警简报 (.md)'}
              </Button>
              <Button variant="secondary" onClick={() => void handleExport('csv')}>
                {en ? 'Export Hourly Time Series (.csv)' : '导出逐时强迫与前兆 (.csv)'}
              </Button>
              {regional && regional.cells.length > 0 && (
                <>
                  <Button variant="secondary" onClick={() => void handleExport('cells_csv')}>
                    {en ? 'Export Regional Cells (.csv)' : '导出区域网格风险表 (.csv)'}
                  </Button>
                  <Button variant="secondary" onClick={() => void handleExport('geojson')}>
                    {en ? 'Export Regional GeoJSON (.geojson)' : '导出空间网格 GeoJSON (.geojson)'}
                  </Button>
                </>
              )}
              <Button variant="secondary" onClick={() => void handleExport('json')}>
                {en ? 'Export Full Diagnostic Report (.json)' : '导出结构化诊断报告 (.json)'}
              </Button>
            </div>
          </Card>

          <Card
            title={en ? 'Saved Forecast Run History' : '本机历史起报追踪列表'}
            description={
              en
                ? 'Switch between saved forecasts stored in this app profile or prune older cached runs.'
                : '保存在 CoLM Disaster 独立应用档案下的历史起报快照（最多保留最近 8 次），可随时一键切换回顾。'
            }
          >
            <div className="forecast-table-wrap">
              <table className="forecast-table">
                <thead>
                  <tr>
                    <th>{en ? 'Issued (UTC)' : '起报生成时间'}</th>
                    <th>{en ? 'Site / Domain' : '站点 / 空间域'}</th>
                    <th>{en ? 'Model' : '模型'}</th>
                    <th>{en ? 'Lead' : '时效'}</th>
                    <th>{en ? 'Total Rain' : '总降水'}</th>
                    <th>{en ? 'Peak Sat' : '峰值饱和度'}</th>
                    <th>{en ? 'Actions' : '操作'}</th>
                  </tr>
                </thead>
                <tbody>
                  {savedRuns.map((run) => {
                    const isCurrent =
                      run.report.generated_at_iso === report.generated_at_iso &&
                      run.report.site_name === report.site_name;
                    const reg = run.report.regional;
                    return (
                      <tr key={run.runId}>
                        <td className="forecast-mono">{run.createdAtIso}</td>
                        <td>
                          <div
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              gap: 6,
                              flexWrap: 'wrap',
                            }}
                          >
                            <strong>{run.report.site_name}</strong>
                            <span className="forecast-badge">
                              {reg
                                ? `${
                                    reg.spatial_mode === 'watershed'
                                      ? en
                                        ? 'Watershed'
                                        : '流域'
                                      : en
                                        ? 'Regional'
                                        : '区域'
                                  } ${reg.ny}×${reg.nx}`
                                : en
                                  ? 'Point'
                                  : '单点'}
                            </span>
                          </div>
                        </td>
                        <td>{run.modelName}</td>
                        <td>{run.report.forecast_days}d</td>
                        <td>{run.report.summary.forecast_precip_total_mm} mm</td>
                        <td>{run.report.summary.saturation_peak_pct}%</td>
                        <td>
                          <div className="button-row">
                            <Button
                              variant={isCurrent ? 'primary' : 'secondary'}
                              disabled={isCurrent}
                              onClick={() => onLoadRun(run)}
                            >
                              {isCurrent ? (en ? 'Viewing' : '当前查看') : en ? 'Open' : '打开看板'}
                            </Button>
                            <Button variant="ghost" onClick={() => onDeleteRun(run.runId)}>
                              {en ? 'Delete' : '删除'}
                            </Button>
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </Card>
        </div>
      )}

      <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
        <Button variant="ghost" onClick={onSwitchMode}>
          {en ? 'Switch Back to Mode Select' : '切换至模式选择页'}
        </Button>
      </div>
    </div>
  );
}
