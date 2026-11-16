import { useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react';
import type uPlot from 'uplot';
import {
  ForecastLineChart,
  type ForecastBandSpec,
  type ForecastSeriesSpec,
  type ThresholdLine,
} from './ForecastCharts';
import {
  alignBaselineSeriesToTarget,
  buildCellSpotSeries,
  buildDemoObservationCsv,
  buildObservationStationKey,
  buildWindyStripColumns,
  computeCriticalRainfallIdAnalysis,
  computeHydroVerification,
  extractSimVerifySeries,
  maskInvalidColmValues,
  isColmValueValid,
  extractSpotSoilProfile,
  findOutletCell,
  formatCriticalIdCsv,
  formatDischargeM3s,
  formatLayerValue,
  formatSignedDelta,
  igbpLandtypeLabel,
  parseObservationCsv,
  selectDefaultVerifyVariable,
  severityLabel,
  VERIFY_VARIABLE_OPTIONS,
  type ComparisonAlignMode,
  type CriticalIdPoint,
  type ForecastObservationRecord,
  type ForecastReport,
  type ForecastSeries,
  type HydroVerificationSummary,
  type RegionalCellSummary,
  type SpatialLayerId,
  type SpatialTransectProfile,
  type SpatialValueMode,
  type VerifyVariableId,
  type WindyWeatherIcon,
} from './forecast-model';
import { exportForecastText } from './forecast-api';

export type SpotChartTab =
  | 'hydro'
  | 'hydro_ens'
  | 'verify'
  | 'soil_fos'
  | 'soil_profile'
  | 'id_curve'
  | 'transect'
  | 'energy_snow'
  | 'forcing';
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
  activeLayer?: SpatialLayerId;
  valueMode?: SpatialValueMode;
  transectProfile?: SpatialTransectProfile | null;
  hoveredTransectIdx?: number | null;
  onHoverTransectIdx?: (idx: number | null) => void;
  onRequestAutoTransect?: () => void;
  onStartDrawTransect?: () => void;
  onClearTransect?: () => void;
  initialChartTab?: SpotChartTab;
  savedObservations?: ForecastObservationRecord[];
  onSaveObservation?: (record: ForecastObservationRecord) => void | Promise<void>;
  onDeleteObservation?: (stationKey: string) => void | Promise<void>;
  onVerificationChange?: (
    payload: {
      variable: VerifyVariableId;
      stationKey: string;
      summary: HydroVerificationSummary;
    } | null,
  ) => void;
};

function isCompatibleStationMatch(
  obs: ForecastObservationRecord,
  siteName: string,
  lat: number,
  lon: number,
  allowCoordFallback: boolean,
): boolean {
  if (obs.lat.toFixed(4) !== lat.toFixed(4) || obs.lon.toFixed(4) !== lon.toFixed(4)) {
    return false;
  }
  const targetClean = siteName.trim();
  const savedClean = obs.siteName.trim();
  return savedClean && targetClean ? savedClean === targetClean : allowCoordFallback;
}

function findSavedObservationForStation(
  savedObservations: ForecastObservationRecord[],
  siteName: string,
  lat: number,
  lon: number,
  allowCoordFallback: boolean,
): ForecastObservationRecord | null {
  const candidateKeys = new Set(
    VERIFY_VARIABLE_OPTIONS.map((v) => buildObservationStationKey(siteName, lat, lon, v.id)),
  );
  const byKey = savedObservations.find(
    (o) =>
      candidateKeys.has(o.stationKey) &&
      isCompatibleStationMatch(o, siteName, lat, lon, allowCoordFallback),
  );
  if (byKey) return byKey;
  return (
    savedObservations.find((o) =>
      isCompatibleStationMatch(o, siteName, lat, lon, allowCoordFallback),
    ) ?? null
  );
}

const EMPTY_SAVED_OBSERVATIONS: ForecastObservationRecord[] = [];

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
  activeLayer = 'precip',
  valueMode = 'instant',
  transectProfile = null,
  hoveredTransectIdx = null,
  onHoverTransectIdx,
  onRequestAutoTransect,
  onStartDrawTransect,
  onClearTransect,
  initialChartTab,
  savedObservations = EMPTY_SAVED_OBSERVATIONS,
  onSaveObservation,
  onDeleteObservation,
  onVerificationChange,
}: ForecastSpotDrawerProps) {
  const [hoveredIdPoint, setHoveredIdPoint] = useState<CriticalIdPoint | null>(null);
  const [chartTab, setChartTab] = useState<SpotChartTab>(
    () => initialChartTab ?? (transectProfile ? 'transect' : 'hydro'),
  );
  const [targetMode, setTargetMode] = useState<SpotTargetKind>(selectedCell ? 'cell' : 'domain');
  const [soilHeatmapMode, setSoilHeatmapMode] = useState<'moisture' | 'temp'>('moisture');
  const [hoveredProfileCell, setHoveredProfileCell] = useState<{
    layerIdx: number;
    hourIdx: number;
  } | null>(null);
  const initialSavedObs = findSavedObservationForStation(
    savedObservations,
    selectedCell
      ? `${report.site_name}_cell_${selectedCell.iy}_${selectedCell.ix}`
      : report.site_name,
    selectedCell?.lat ?? report.latitude,
    selectedCell?.lon ?? report.longitude,
    !selectedCell,
  );
  const [verifyVar, setVerifyVar] = useState<VerifyVariableId>(
    () =>
      initialSavedObs?.variable ??
      selectDefaultVerifyVariable(
        report.series,
        Boolean(report.summary.colm_executed || report.series.colm_rnof_mm_h?.length),
      ),
  );
  const [obsCsvText, setObsCsvText] = useState(() => initialSavedObs?.csvText ?? '');
  const obsFileInputRef = useRef<HTMLInputElement | null>(null);
  const manualVerifyEditRef = useRef(false);
  const lastVerifyHydrateRef = useRef<{ sig: string; obsKey: string }>({ sig: '', obsKey: '' });

  const reg = report.regional ?? null;
  const outletCell = useMemo(() => (reg ? findOutletCell(reg) : null), [reg]);

  const transectSig = transectProfile
    ? `${transectProfile.start.lat},${transectProfile.start.lon}->${transectProfile.end.lat},${transectProfile.end.lon}`
    : null;
  const lastTransectSigRef = useRef<string | null>(null);
  useEffect(() => {
    if (transectSig && transectSig !== lastTransectSigRef.current) {
      setChartTab('transect');
    } else if (!transectSig && lastTransectSigRef.current && chartTab === 'transect') {
      setChartTab('hydro');
    }
    lastTransectSigRef.current = transectSig;
  }, [transectSig, chartTab]);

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

  const routed = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.routed_discharge_m3s ?? []),
    [targetSeries],
  );
  const slopeFos = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.min_slope_fos ?? []),
    [targetSeries],
  );
  const colmRnof = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.colm_rnof_mm_h ?? []),
    [targetSeries],
  );
  const colmSoilSat = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.colm_soil_sat_pct ?? []),
    [targetSeries],
  );
  const colmSurf = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.colm_h2osoi_surf_m3m3 ?? []),
    [targetSeries],
  );
  const colmQinfl = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.colm_qinfl_mm_h ?? []),
    [targetSeries],
  );
  const colmScv = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.colm_scv_mm ?? []),
    [targetSeries],
  );
  const colmTgrnd = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.colm_t_grnd_c ?? []),
    [targetSeries],
  );
  const colmRnet = useMemo(
    () => maskInvalidColmValues(targetSeries, targetSeries.colm_rnet_w_m2 ?? []),
    [targetSeries],
  );
  const precipP10 = useMemo(() => targetSeries.precip_p10_mm_h ?? [], [targetSeries]);
  const precipP50 = useMemo(() => targetSeries.precip_p50_mm_h ?? [], [targetSeries]);
  const precipP90 = useMemo(() => targetSeries.precip_p90_mm_h ?? [], [targetSeries]);

  const hasHydro = Boolean(routed.length || slopeFos.length || report.summary.hydro_coupled);
  const hasColm = Boolean(report.summary.colm_executed || colmRnof.length > 0);
  const hasEnsemble = Boolean(precipP90.length > 0 && precipP10.length > 0);
  const hydroEns = useMemo(() => {
    const ensemble = report.hydro_ensemble;
    if (!ensemble || targetCell) return null;
    return {
      ...ensemble,
      discharge_p10_m3s: maskInvalidColmValues(targetSeries, ensemble.discharge_p10_m3s),
      discharge_p50_m3s: maskInvalidColmValues(targetSeries, ensemble.discharge_p50_m3s),
      discharge_p90_m3s: maskInvalidColmValues(targetSeries, ensemble.discharge_p90_m3s),
      runoff_p10_mm_h: maskInvalidColmValues(targetSeries, ensemble.runoff_p10_mm_h),
      runoff_p50_mm_h: maskInvalidColmValues(targetSeries, ensemble.runoff_p50_mm_h),
      runoff_p90_mm_h: maskInvalidColmValues(targetSeries, ensemble.runoff_p90_mm_h),
    };
  }, [report.hydro_ensemble, targetCell, targetSeries]);
  const hasHydroEns = Boolean(
    hydroEns &&
    hydroEns.member_count >= 2 &&
    (hydroEns.runoff_p90_mm_h.length === targetSeries.epoch_s.length ||
      hydroEns.discharge_p90_m3s.length === targetSeries.epoch_s.length),
  );

  const targetStationName = useMemo(
    () =>
      targetCell ? `${report.site_name}_cell_${targetCell.iy}_${targetCell.ix}` : report.site_name,
    [report.site_name, targetCell],
  );
  const targetStationLat = targetCell?.lat ?? report.latitude;
  const targetStationLon = targetCell?.lon ?? report.longitude;
  const targetVerifySig = `${report.generated_at_iso}|${targetStationName}|${targetStationLat.toFixed(3)}|${targetStationLon.toFixed(3)}`;

  useEffect(() => {
    const savedMatch = findSavedObservationForStation(
      savedObservations,
      targetStationName,
      targetStationLat,
      targetStationLon,
      activeTargetKind !== 'cell',
    );
    const savedSig = savedMatch ? `${savedMatch.stationKey}:${savedMatch.updatedAtIso ?? ''}` : '';
    if (targetVerifySig !== lastVerifyHydrateRef.current.sig) {
      manualVerifyEditRef.current = false;
      lastVerifyHydrateRef.current = { sig: targetVerifySig, obsKey: savedSig };
      if (savedMatch) {
        setVerifyVar(savedMatch.variable);
        setObsCsvText(savedMatch.csvText);
      } else {
        setVerifyVar(selectDefaultVerifyVariable(targetSeries, hasColm));
        setObsCsvText('');
      }
      return;
    }
    if (
      !manualVerifyEditRef.current &&
      obsCsvText.trim().length === 0 &&
      savedMatch &&
      savedSig !== lastVerifyHydrateRef.current.obsKey
    ) {
      lastVerifyHydrateRef.current = { sig: targetVerifySig, obsKey: savedSig };
      setVerifyVar(savedMatch.variable);
      setObsCsvText(savedMatch.csvText);
    }
  }, [
    targetVerifySig,
    savedObservations,
    targetStationName,
    targetStationLat,
    targetStationLon,
    activeTargetKind,
    targetSeries,
    hasColm,
    obsCsvText,
  ]);

  const activeVerifyMeta = useMemo(
    () => VERIFY_VARIABLE_OPTIONS.find((v) => v.id === verifyVar) ?? VERIFY_VARIABLE_OPTIONS[0],
    [verifyVar],
  );
  const currentStationKey = useMemo(
    () =>
      buildObservationStationKey(targetStationName, targetStationLat, targetStationLon, verifyVar),
    [targetStationName, targetStationLat, targetStationLon, verifyVar],
  );
  const savedCurrentObs = useMemo(
    () =>
      savedObservations.find(
        (o) =>
          o.variable === verifyVar &&
          isCompatibleStationMatch(
            o,
            targetStationName,
            targetStationLat,
            targetStationLon,
            activeTargetKind !== 'cell',
          ),
      ) ?? null,
    [
      savedObservations,
      verifyVar,
      targetStationName,
      targetStationLat,
      targetStationLon,
      activeTargetKind,
    ],
  );
  const isCurrentObsSaved = Boolean(
    savedCurrentObs &&
    obsCsvText.trim().length > 0 &&
    savedCurrentObs.csvText.trim() === obsCsvText.trim(),
  );

  const simVerifySeries = useMemo<(number | null)[]>(
    () => extractSimVerifySeries(targetSeries, verifyVar, hasColm),
    [targetSeries, verifyVar, hasColm],
  );
  const parsedObsPoints = useMemo(
    () => parseObservationCsv(obsCsvText, { allowNegative: verifyVar === 'temp' }),
    [obsCsvText, verifyVar],
  );
  const verifyEnsembleBands = useMemo(() => {
    if (!hydroEns || targetCell) return null;
    if (
      verifyVar === 'discharge' &&
      hydroEns.discharge_p90_m3s.length === targetSeries.epoch_s.length &&
      hydroEns.discharge_p90_m3s.some((v) => v != null)
    ) {
      return {
        p10: hydroEns.discharge_p10_m3s,
        p50: hydroEns.discharge_p50_m3s,
        p90: hydroEns.discharge_p90_m3s,
      };
    }
    if (
      verifyVar === 'runoff' &&
      hydroEns.runoff_p90_mm_h.length === targetSeries.epoch_s.length &&
      hydroEns.runoff_p90_mm_h.some((v) => v != null)
    ) {
      return {
        p10: hydroEns.runoff_p10_mm_h,
        p50: hydroEns.runoff_p50_mm_h,
        p90: hydroEns.runoff_p90_mm_h,
      };
    }
    return null;
  }, [hydroEns, targetCell, verifyVar, targetSeries.epoch_s.length]);
  const verification = useMemo(
    () =>
      computeHydroVerification(
        targetSeries.epoch_s,
        simVerifySeries,
        parsedObsPoints,
        verifyEnsembleBands,
        { variable: verifyVar },
      ),
    [targetSeries.epoch_s, simVerifySeries, parsedObsPoints, verifyEnsembleBands, verifyVar],
  );

  const onVerificationChangeRef = useRef(onVerificationChange);
  onVerificationChangeRef.current = onVerificationChange;
  useEffect(() => {
    if (verification.matchedCount > 0) {
      onVerificationChangeRef.current?.({
        variable: verifyVar,
        stationKey: currentStationKey,
        summary: verification,
      });
    } else {
      onVerificationChangeRef.current?.(null);
    }
  }, [verifyVar, currentStationKey, verification]);

  const formatVerifyMetricValue = (v: number | null | undefined) => {
    if (v == null || !Number.isFinite(v)) return '—';
    if (verifyVar === 'soil_moisture') return v.toFixed(4);
    if (verifyVar === 'temp' || verifyVar === 'swe') return v.toFixed(2);
    return formatDischargeM3s(v);
  };

  const handleSelectVerifyVar = (nextVar: VerifyVariableId) => {
    setVerifyVar(nextVar);
    manualVerifyEditRef.current = false;
    const match = savedObservations.find(
      (o) =>
        o.variable === nextVar &&
        isCompatibleStationMatch(
          o,
          targetStationName,
          targetStationLat,
          targetStationLon,
          activeTargetKind !== 'cell',
        ),
    );
    if (match) {
      setObsCsvText(match.csvText);
    } else if (nextVar !== verifyVar) {
      setObsCsvText('');
    }
  };

  const verifyChart = useMemo<{
    data: uPlot.AlignedData;
    seriesSpecs: ForecastSeriesSpec[];
    bands?: ForecastBandSpec[];
    leftAxisLabel: string;
  }>(() => {
    const unit = activeVerifyMeta.unit;
    const simLabel = en
      ? `CoLM ${activeVerifyMeta.labelEn} (${unit})`
      : `CoLM 模拟${activeVerifyMeta.labelZh} (${unit})`;
    const obsLabel = en
      ? `Observed ${activeVerifyMeta.labelEn} (${unit})`
      : `实测站点${activeVerifyMeta.labelZh} (${unit})`;
    const t = targetSeries.epoch_s;
    const specs: ForecastSeriesSpec[] = [
      {
        label: simLabel,
        stroke: '#f59e0b',
        width: 2.0,
      },
      {
        label: obsLabel,
        stroke: '#22d3ee',
        width: 2.2,
      },
    ];
    const list: (number | null)[][] = [simVerifySeries, verification.alignedObsDischarge];
    const bands: ForecastBandSpec[] = [];
    if (verifyEnsembleBands && (!reg || activeTargetKind !== 'cell')) {
      const p90Idx = list.length + 1;
      specs.push({
        label: `P90 (${unit})`,
        stroke: '#fbbf24',
        dash: [4, 3],
        width: 1.2,
      });
      list.push(verifyEnsembleBands.p90);
      const p10Idx = list.length + 1;
      specs.push({
        label: `P10 (${unit})`,
        stroke: '#fde68a',
        dash: [3, 3],
        width: 1.1,
      });
      list.push(verifyEnsembleBands.p10);
      bands.push({ series: [p90Idx, p10Idx], fill: 'rgba(245, 158, 11, 0.16)' });
    }
    return {
      data: [t, ...list] as uPlot.AlignedData,
      seriesSpecs: specs,
      bands,
      leftAxisLabel: unit,
    };
  }, [
    activeVerifyMeta,
    targetSeries.epoch_s,
    en,
    simVerifySeries,
    verification.alignedObsDischarge,
    verifyEnsembleBands,
    reg,
    activeTargetKind,
  ]);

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
    bands?: ForecastBandSpec[];
    leftAxisLabel: string;
    rightAxisLabel?: string;
  }>(() => {
    const t = targetSeries.epoch_s;
    const runoffTotal = hasColm && colmRnof.length ? colmRnof : targetSeries.runoff_proxy_mm_h;
    const satArr = hasColm && colmSoilSat.length ? colmSoilSat : targetSeries.saturation_proxy_pct;

    if (chartTab === 'hydro_ens' && hydroEns) {
      const hasQSpread =
        hydroEns.discharge_p90_m3s.length === t.length &&
        hydroEns.discharge_p90_m3s.some((v) => v != null);
      const hasRSpread =
        hydroEns.runoff_p90_mm_h.length === t.length &&
        hydroEns.runoff_p90_mm_h.some((v) => v != null);

      if (hasQSpread) {
        const specs: ForecastSeriesSpec[] = [
          { label: 'Q P90 (m³/s)', stroke: '#f59e0b', dash: [4, 3], width: 1.5, scale: 'y' },
          {
            label: en ? 'Q P50 Median (m³/s)' : 'Q P50 中位数 (m³/s)',
            stroke: '#fbbf24',
            width: 2.3,
            scale: 'y',
          },
          { label: 'Q P10 (m³/s)', stroke: '#94a3b8', dash: [3, 3], width: 1.3, scale: 'y' },
        ];
        const seriesList: (number | null)[][] = [
          hydroEns.discharge_p90_m3s,
          hydroEns.discharge_p50_m3s,
          hydroEns.discharge_p10_m3s,
        ];
        const bands: ForecastBandSpec[] = [{ series: [1, 3], fill: 'rgba(245, 158, 11, 0.20)' }];
        let rightAxisLabel: string | undefined;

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
              stroke: '#34d399',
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
          seriesList.push(
            hydroEns.runoff_p90_mm_h,
            hydroEns.runoff_p50_mm_h,
            hydroEns.runoff_p10_mm_h,
          );
          bands.push({ series: [4, 6], fill: 'rgba(16, 185, 129, 0.14)' });
          rightAxisLabel = 'mm/h';
        }

        return {
          data: [t, ...seriesList] as uPlot.AlignedData,
          seriesSpecs: specs,
          thresholds: [],
          bands,
          leftAxisLabel: 'm³/s',
          rightAxisLabel,
        };
      }

      if (hasRSpread) {
        return {
          data: [
            t,
            hydroEns.runoff_p90_mm_h,
            hydroEns.runoff_p50_mm_h,
            hydroEns.runoff_p10_mm_h,
          ] as uPlot.AlignedData,
          seriesSpecs: [
            {
              label: en ? 'Runoff P90 (mm/h)' : '产流 P90 (mm/h)',
              stroke: '#10b981',
              dash: [4, 3],
              width: 1.5,
              scale: 'y',
            },
            {
              label: en ? 'Runoff P50 Median (mm/h)' : '产流 P50 中位数 (mm/h)',
              stroke: '#34d399',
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
          leftAxisLabel: 'mm/h',
        };
      }
    }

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
          ? maskInvalidColmValues(alignedBaseline, alignedBaseline.colm_soil_sat_pct)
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
          ? maskInvalidColmValues(alignedBaseline, alignedBaseline.colm_t_grnd_c)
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
          bands: [{ series: [1, 3], fill: 'rgba(14, 165, 233, 0.18)' }],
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
    const seriesList: (number | null)[][] = [targetSeries.precip_mm_h, runoffTotal];
    const bands: ForecastBandSpec[] = [];
    let rightAxisLabel: string | undefined;

    if (routed.length === t.length) {
      specs.push({
        label: en ? 'Routed Q (m³/s)' : '网格河湖流流量 (m³/s)',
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

    if (hasHydroEns && hydroEns && (!reg || activeTargetKind !== 'cell')) {
      if (
        routed.length === t.length &&
        hydroEns.discharge_p90_m3s.length === t.length &&
        hydroEns.discharge_p90_m3s.some((v) => v != null)
      ) {
        const q90Idx = seriesList.length + 1;
        specs.push({
          label: 'Q P90 (m³/s)',
          stroke: '#fbbf24',
          dash: [4, 3],
          width: 1.3,
          scale: 'y2',
        });
        seriesList.push(hydroEns.discharge_p90_m3s);
        const q10Idx = seriesList.length + 1;
        specs.push({
          label: 'Q P10 (m³/s)',
          stroke: '#fde68a',
          dash: [3, 3],
          width: 1.2,
          scale: 'y2',
        });
        seriesList.push(hydroEns.discharge_p10_m3s);
        bands.push({ series: [q90Idx, q10Idx], fill: 'rgba(245, 158, 11, 0.16)' });
      } else if (
        routed.length !== t.length &&
        hydroEns.runoff_p90_mm_h.length === t.length &&
        hydroEns.runoff_p90_mm_h.some((v) => v != null)
      ) {
        const r90Idx = seriesList.length + 1;
        specs.push({
          label: en ? 'Runoff P90 (mm/h)' : '径流 P90 (mm/h)',
          stroke: '#34d399',
          dash: [4, 3],
          width: 1.3,
          scale: 'y',
        });
        seriesList.push(hydroEns.runoff_p90_mm_h);
        const r10Idx = seriesList.length + 1;
        specs.push({
          label: en ? 'Runoff P10 (mm/h)' : '径流 P10 (mm/h)',
          stroke: '#6ee7b7',
          dash: [3, 3],
          width: 1.2,
          scale: 'y',
        });
        seriesList.push(hydroEns.runoff_p10_mm_h);
        bands.push({ series: [r90Idx, r10Idx], fill: 'rgba(16, 185, 129, 0.16)' });
      }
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
        seriesList.push(
          maskInvalidColmValues(alignedBaseline, alignedBaseline.routed_discharge_m3s),
        );
      } else {
        const baseRunoff = alignedBaseline.colm_rnof_mm_h?.length
          ? maskInvalidColmValues(alignedBaseline, alignedBaseline.colm_rnof_mm_h)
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
      bands,
      leftAxisLabel: 'mm/h',
      rightAxisLabel,
    };
  }, [
    chartTab,
    targetSeries,
    alignedBaseline,
    hasColm,
    hasEnsemble,
    hydroEns,
    hasHydroEns,
    reg,
    activeTargetKind,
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

  const criticalId = useMemo(
    () =>
      computeCriticalRainfallIdAnalysis({
        report,
        selectedCell: targetCell,
        baselineReport: compareReport,
        en,
      }),
    [report, targetCell, compareReport, en],
  );

  const handleExportCriticalIdCsv = async () => {
    await exportForecastText({
      suggestedName: `${report.site_name}_critical_id_curve.csv`,
      content: formatCriticalIdCsv(criticalId),
      mimeType: 'text/csv;charset=utf-8',
      title: en ? 'Export Critical Rainfall I-D CSV' : '导出滑坡临界雨量 I–D 阈值表 CSV',
    });
  };

  const handleExportTransectCsv = async () => {
    if (!transectProfile || !isColmValueValid(targetSeries, clampedActiveHour)) return;
    const header = [
      'station_idx',
      'distance_km',
      'lat',
      'lon',
      'elevation_m',
      'slope_deg',
      'precip_mm_h',
      'runoff_mm_h',
      'soil_sat_pct',
      'discharge_m3s',
      'slope_fos',
      'risk_score',
      'active_layer_val',
      'baseline_layer_val',
      'delta_val',
    ].join(',');
    const rows = transectProfile.stations.map((st) =>
      [
        st.index,
        st.distanceKm.toFixed(2),
        st.lat.toFixed(4),
        st.lon.toFixed(4),
        st.elevationM.toFixed(1),
        st.slopeDeg.toFixed(1),
        st.precipMmH.toFixed(2),
        isColmValueValid(targetSeries, clampedActiveHour) ? st.runoffMmH.toFixed(2) : '',
        isColmValueValid(targetSeries, clampedActiveHour) ? st.soilSatPct.toFixed(1) : '',
        st.dischargeM3s != null ? formatDischargeM3s(st.dischargeM3s) : '',
        st.slopeFos != null ? st.slopeFos.toFixed(3) : '',
        st.riskScore.toFixed(1),
        st.activeLayerVal.toFixed(3),
        st.baselineLayerVal != null ? st.baselineLayerVal.toFixed(3) : '',
        st.deltaLayerVal != null ? st.deltaLayerVal.toFixed(3) : '',
      ].join(','),
    );
    await exportForecastText({
      suggestedName: `${report.site_name}_transect_A_B.csv`,
      content: `${header}\n${rows.join('\n')}\n`,
      mimeType: 'text/csv;charset=utf-8',
      title: en ? 'Export A->B Spatial Transect CSV' : '导出 A→B 空间剖面数据 CSV',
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
              {targetCell.soil_class && <span>🧱 {targetCell.soil_class}</span>}
              {targetCell.peak_flood_depth_m != null && targetCell.peak_flood_depth_m > 0.01 && (
                <span>🌊 {targetCell.peak_flood_depth_m.toFixed(2)} m</span>
              )}
              {targetCell.paw_fraction_min != null && targetCell.paw_fraction_min > 0 && (
                <span>🌱 PAW {Math.round(targetCell.paw_fraction_min * 100)}%</span>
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
                {report.summary.hydro_coupled ? ' · GridRiverLakeFlow ✓' : ''}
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
                isColmValueValid(targetSeries, clampedActiveHour) &&
                isColmValueValid(alignedBaseline, clampedActiveHour) &&
                qBase &&
                qBase.length === targetSeries.time_iso.length,
              );
              const secondDelta =
                !isColmValueValid(targetSeries, clampedActiveHour) ||
                !isColmValueValid(alignedBaseline, clampedActiveHour)
                  ? '—'
                  : useQ
                    ? `ΔQ ${formatSignedDelta('discharge', (routed[clampedActiveHour] ?? 0) - (qBase?.[clampedActiveHour] ?? 0))} m³/s`
                    : `ΔR ${formatSignedDelta(
                        'runoff',
                        ((hasColm && colmRnof.length ? colmRnof : targetSeries.runoff_proxy_mm_h)[
                          clampedActiveHour
                        ] ?? 0) -
                          ((alignedBaseline.colm_rnof_mm_h?.length
                            ? maskInvalidColmValues(alignedBaseline, alignedBaseline.colm_rnof_mm_h)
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
                      {isColmValueValid(targetSeries, col.hourIndex)
                        ? col.runoffMmH.toFixed(1)
                        : '—'}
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
                      {isColmValueValid(targetSeries, col.hourIndex) ? `${col.soilSatPct}%` : '—'}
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
                          {isColmValueValid(targetSeries, col.hourIndex) && col.dischargeM3s != null
                            ? Math.abs(col.dischargeM3s) < 10
                              ? formatDischargeM3s(col.dischargeM3s)
                              : Math.round(col.dischargeM3s).toString()
                            : '—'}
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
                          {isColmValueValid(targetSeries, col.hourIndex) && col.slopeFos != null
                            ? col.slopeFos.toFixed(2)
                            : '—'}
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
                      <span
                        className={`wf-strip-risk-bar is-${col.riskLevel}`}
                        style={{
                          visibility: isColmValueValid(targetSeries, col.hourIndex)
                            ? 'visible'
                            : 'hidden',
                        }}
                      />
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
                  ...(hasHydroEns
                    ? ([['hydro_ens', en ? 'Hydro Plume P10–P90' : '集合洪峰包络']] as [
                        SpotChartTab,
                        string,
                      ][])
                    : []),
                  ...(targetSeries.epoch_s.length > 0
                    ? ([['verify', en ? 'Station Verify' : '实测水文检验']] as [
                        SpotChartTab,
                        string,
                      ][])
                    : []),
                  ['soil_fos', en ? 'Soil Moisture & FoS' : '土壤水与滑坡 FoS'],
                  ['soil_profile', en ? 'Soil Profile (z–t)' : '土壤剖面热力图'],
                  ['id_curve', en ? 'Critical I–D' : '临界雨量 I–D'],
                  ...(Boolean(reg && reg.cells.length >= 2) || Boolean(transectProfile)
                    ? ([['transect', en ? 'Transect (A→B)' : '空间剖面 A→B']] as [
                        SpotChartTab,
                        string,
                      ][])
                    : []),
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
              {chartTab === 'verify' ? (
                <div className="wf-verify-panel" data-testid="spot-verify-panel">
                  <div className="wf-verify-vars" role="group" aria-label="Verify variable">
                    {VERIFY_VARIABLE_OPTIONS.map((opt) => (
                      <button
                        key={opt.id}
                        type="button"
                        data-testid={`verify-var-${opt.id}`}
                        className={`wf-verify-var-btn ${verifyVar === opt.id ? 'is-active' : ''}`}
                        onClick={() => handleSelectVerifyVar(opt.id)}
                      >
                        {en ? opt.labelEn : opt.labelZh} ({opt.unit})
                      </button>
                    ))}
                  </div>
                  <div className="wf-verify-toolbar">
                    <div className="wf-verify-actions">
                      <button
                        type="button"
                        className="wf-pill-btn"
                        data-testid="verify-load-sample-btn"
                        onClick={() => {
                          manualVerifyEditRef.current = true;
                          setObsCsvText(
                            buildDemoObservationCsv(
                              targetSeries.time_iso,
                              simVerifySeries,
                              verifyVar,
                            ),
                          );
                        }}
                      >
                        {en ? '📊 Load Sample Obs' : '📊 载入示例观测'}
                      </button>
                      <button
                        type="button"
                        className="wf-pill-btn"
                        onClick={() => obsFileInputRef.current?.click()}
                      >
                        {en ? '📂 Upload CSV' : '📂 导入实测 CSV'}
                      </button>
                      <button
                        type="button"
                        className="wf-pill-btn"
                        data-testid="verify-save-obs-btn"
                        disabled={obsCsvText.trim().length === 0 || !onSaveObservation}
                        onClick={() => {
                          if (!onSaveObservation || obsCsvText.trim().length === 0) return;
                          manualVerifyEditRef.current = false;
                          void onSaveObservation({
                            stationKey: savedCurrentObs?.stationKey ?? currentStationKey,
                            siteName: targetStationName,
                            lat: targetStationLat,
                            lon: targetStationLon,
                            variable: verifyVar,
                            csvText: obsCsvText,
                          });
                        }}
                      >
                        {en ? '💾 Save Obs' : '💾 保存实测'}
                      </button>
                      {isCurrentObsSaved && (
                        <span className="wf-saved-pill" data-testid="verify-saved-badge">
                          {en ? 'Saved ✓' : '已存档 ✓'}
                        </span>
                      )}
                      <input
                        ref={obsFileInputRef}
                        type="file"
                        accept=".csv,.txt,.tsv"
                        style={{ display: 'none' }}
                        onChange={(ev: ChangeEvent<HTMLInputElement>) => {
                          const file = ev.target.files?.[0];
                          if (!file) return;
                          manualVerifyEditRef.current = true;
                          void file.text().then((txt) => setObsCsvText(txt));
                          ev.target.value = '';
                        }}
                      />
                      {obsCsvText.trim().length > 0 && (
                        <button
                          type="button"
                          className="wf-btn-ghost"
                          data-testid="verify-clear-obs-btn"
                          onClick={() => {
                            manualVerifyEditRef.current = true;
                            setObsCsvText('');
                            if (savedCurrentObs && onDeleteObservation) {
                              void onDeleteObservation(savedCurrentObs.stationKey);
                            }
                          }}
                        >
                          {en ? 'Clear' : '清空'}
                        </button>
                      )}
                    </div>
                    <span className="wf-callout-meta">
                      {verification.matchedCount > 0
                        ? en
                          ? `Matched ${verification.matchedCount} hourly steps (${activeVerifyMeta.unit})`
                          : `已对齐 ${verification.matchedCount} 个小时观测步 (${activeVerifyMeta.unit})`
                        : en
                          ? `Paste time_iso,${activeVerifyMeta.csvCol} CSV or load demo`
                          : `粘贴 time_iso,${activeVerifyMeta.csvCol} 实测序列或载入示例`}
                    </span>
                  </div>

                  <div className="wf-verify-body">
                    <div className="wf-verify-input-col">
                      <textarea
                        className="wf-verify-textarea"
                        data-testid="verify-csv-textarea"
                        spellCheck={false}
                        placeholder={`time_iso,${activeVerifyMeta.csvCol}\n${targetSeries.time_iso[0] ?? '2026-07-01T00:00'},${verifyVar === 'temp' ? '-4.5' : verifyVar === 'soil_moisture' ? '0.2150' : '12.4'}`}
                        value={obsCsvText}
                        onChange={(ev) => {
                          manualVerifyEditRef.current = true;
                          setObsCsvText(ev.target.value);
                        }}
                      />
                      <div className="wf-verify-kpis" data-testid="verify-kpis">
                        <div className="wf-verify-kpi">
                          <span>NSE</span>
                          <strong>
                            {verification.nse != null ? verification.nse.toFixed(3) : '—'}
                          </strong>
                        </div>
                        <div className="wf-verify-kpi">
                          <span>KGE</span>
                          <strong>
                            {verification.kge != null ? verification.kge.toFixed(3) : '—'}
                          </strong>
                        </div>
                        <div className="wf-verify-kpi">
                          <span>RMSE ({activeVerifyMeta.unit})</span>
                          <strong>{formatVerifyMetricValue(verification.rmseM3s)}</strong>
                        </div>
                        {verifyVar === 'temp' ? (
                          <>
                            <div className="wf-verify-kpi">
                              <span>{en ? 'Bias (°C)' : '平均偏差 (°C)'}</span>
                              <strong>
                                {verification.meanBias != null
                                  ? `${verification.meanBias >= 0 ? '+' : ''}${verification.meanBias.toFixed(2)}`
                                  : '—'}
                              </strong>
                            </div>
                            <div className="wf-verify-kpi">
                              <span>MAE (°C)</span>
                              <strong>{formatVerifyMetricValue(verification.mae)}</strong>
                            </div>
                          </>
                        ) : (
                          <>
                            <div className="wf-verify-kpi">
                              <span>PBIAS</span>
                              <strong>
                                {verification.pbiasPct != null
                                  ? `${verification.pbiasPct >= 0 ? '+' : ''}${verification.pbiasPct.toFixed(1)}%`
                                  : '—'}
                              </strong>
                            </div>
                            <div className="wf-verify-kpi">
                              <span>{en ? 'ΔPeak' : '峰值偏差'}</span>
                              <strong>
                                {verification.peakRelErrorPct != null
                                  ? `${verification.peakRelErrorPct >= 0 ? '+' : ''}${verification.peakRelErrorPct.toFixed(1)}%`
                                  : '—'}
                              </strong>
                            </div>
                          </>
                        )}
                        <div className="wf-verify-kpi">
                          <span>{en ? 'Δt Peak' : '峰现时差'}</span>
                          <strong>
                            {verification.peakTimingDeltaHours != null
                              ? `${verification.peakTimingDeltaHours >= 0 ? '+' : ''}${verification.peakTimingDeltaHours.toFixed(0)}h`
                              : '—'}
                          </strong>
                        </div>
                        {verification.meanCrpsM3s != null && (
                          <div className="wf-verify-kpi">
                            <span>CRPS ({activeVerifyMeta.unit})</span>
                            <strong>{formatVerifyMetricValue(verification.meanCrpsM3s)}</strong>
                          </div>
                        )}
                      </div>
                    </div>

                    <div className="wf-verify-chart-col">
                      <ForecastLineChart
                        data={verifyChart.data}
                        seriesSpecs={verifyChart.seriesSpecs}
                        theme={theme}
                        height={154}
                        t0EpochS={report.summary.t0_epoch_s}
                        t0Label={en ? 'T0 Analysis' : 'T0 起报边界'}
                        bands={verifyChart.bands}
                        leftAxisLabel={verifyChart.leftAxisLabel}
                        onHoverIndex={(idx) => {
                          if (idx != null && idx >= 0) {
                            onHourChange(idx);
                          }
                        }}
                      />
                    </div>
                  </div>
                </div>
              ) : chartTab === 'id_curve' ? (
                <div className="wf-id-panel" data-testid="critical-id-panel">
                  <div className="wf-id-head">
                    <div className="wf-id-summary">
                      <span className={`wf-risk-pill is-${criticalId.worstLevel}`}>
                        {severityLabel(criticalId.worstLevel, en)} ·{' '}
                        {criticalId.maxWarningRatio.toFixed(2)}×
                      </span>
                      <span>
                        {en ? criticalId.targetLabelEn : criticalId.targetLabelZh} · ∠{' '}
                        {criticalId.slopeDeg.toFixed(1)}° · θ₀{' '}
                        {criticalId.antecedentSatPct.toFixed(0)}%
                      </span>
                      <span>
                        {criticalId.shortestExceedDurationH != null
                          ? en
                            ? `Exceeds warning @ D=${criticalId.shortestExceedDurationH}h`
                            : `最短超警戒历时 D = ${criticalId.shortestExceedDurationH}h`
                          : en
                            ? 'Below I–D warning envelope'
                            : '全程低于橙色临界雨量包络线'}
                      </span>
                    </div>
                    <button
                      type="button"
                      className="wf-pill-btn"
                      data-testid="export-id-csv-btn"
                      onClick={() => void handleExportCriticalIdCsv()}
                    >
                      {en ? '⬇ I–D CSV' : '⬇ 导出 I–D CSV'}
                    </button>
                  </div>

                  {(() => {
                    const pts = criticalId.points;
                    const padL = 50;
                    const padR = 16;
                    const padT = 12;
                    const padB = 24;
                    const plotW = 720 - padL - padR;
                    const plotH = 162 - padT - padB;
                    const xMin = Math.log10(1);
                    const xMax = Math.log10(Math.max(24, pts[pts.length - 1]?.durationH ?? 72));
                    const maxVal = pts.reduce(
                      (m, p) =>
                        Math.max(
                          m,
                          p.maxIntensityMmH,
                          p.baselineIntensityMmH ?? 0,
                          p.dangerThreshMmH,
                        ),
                      20,
                    );
                    const yMin = Math.log10(0.2);
                    const yMax = Math.log10(Math.max(30, maxVal * 1.35));
                    const mapX = (d: number) =>
                      padL +
                      ((Math.log10(Math.max(1, d)) - xMin) / Math.max(0.1, xMax - xMin)) * plotW;
                    const mapY = (val: number) =>
                      padT +
                      (1 - (Math.log10(Math.max(0.2, val)) - yMin) / Math.max(0.1, yMax - yMin)) *
                        plotH;

                    const lineStr = (pick: (p: CriticalIdPoint) => number | null) =>
                      pts
                        .map((p) => {
                          const v = pick(p);
                          return v != null
                            ? `${mapX(p.durationH).toFixed(1)},${mapY(v).toFixed(1)}`
                            : null;
                        })
                        .filter((s): s is string => Boolean(s))
                        .join(' ');

                    const yGuides = [0.5, 1, 2, 5, 10, 25, 50].filter(
                      (v) => Math.log10(v) >= yMin && Math.log10(v) <= yMax,
                    );
                    const hasBaseline = pts.some((p) => p.baselineIntensityMmH != null);

                    return (
                      <>
                        <svg
                          viewBox="0 0 720 162"
                          className="wf-id-svg"
                          data-testid="critical-id-svg"
                          onMouseLeave={() => setHoveredIdPoint(null)}
                        >
                          {yGuides.map((gVal) => {
                            const gy = mapY(gVal);
                            return (
                              <g key={gVal}>
                                <line
                                  x1={padL}
                                  y1={gy}
                                  x2={padL + plotW}
                                  y2={gy}
                                  stroke="var(--border)"
                                  strokeDasharray="2 3"
                                  strokeWidth={0.8}
                                />
                                <text
                                  x={padL - 5}
                                  y={gy + 3}
                                  textAnchor="end"
                                  className="wf-soil-axis-text"
                                >
                                  {gVal}
                                </text>
                              </g>
                            );
                          })}
                          <text
                            x={8}
                            y={padT + plotH / 2}
                            transform={`rotate(-90, 8, ${padT + plotH / 2})`}
                            textAnchor="middle"
                            className="wf-soil-axis-text"
                          >
                            I (mm/h)
                          </text>
                          {pts.map((p) => (
                            <g key={`x_${p.durationH}`}>
                              <line
                                x1={mapX(p.durationH)}
                                y1={padT}
                                x2={mapX(p.durationH)}
                                y2={padT + plotH}
                                stroke="var(--border)"
                                strokeWidth={0.6}
                                opacity={0.55}
                              />
                              <text
                                x={mapX(p.durationH)}
                                y={padT + plotH + 14}
                                textAnchor="middle"
                                className="wf-soil-axis-text"
                              >
                                {p.durationH}h
                              </text>
                            </g>
                          ))}
                          {/* Power-law I-D Threshold Envelopes */}
                          <polyline
                            fill="none"
                            stroke="#38bdf8"
                            strokeWidth={1.3}
                            strokeDasharray="4 3"
                            points={lineStr((p) => p.watchThreshMmH)}
                          />
                          <polyline
                            fill="none"
                            stroke="#f97316"
                            strokeWidth={1.7}
                            strokeDasharray="5 3"
                            points={lineStr((p) => p.warnThreshMmH)}
                          />
                          <polyline
                            fill="none"
                            stroke="#ef4444"
                            strokeWidth={1.8}
                            points={lineStr((p) => p.dangerThreshMmH)}
                          />
                          {hasBaseline && (
                            <polyline
                              fill="none"
                              stroke="#c084fc"
                              strokeWidth={1.5}
                              strokeDasharray="3 3"
                              points={lineStr((p) => p.baselineIntensityMmH)}
                            />
                          )}
                          {/* Active Forecast / Sandbox Storm Curve */}
                          <polyline
                            fill="none"
                            stroke={theme === 'light' ? '#0284c7' : '#38bdf8'}
                            strokeWidth={2.4}
                            points={lineStr((p) => p.maxIntensityMmH)}
                          />
                          {pts.map((p) => {
                            const cx = mapX(p.durationH);
                            const cy = mapY(p.maxIntensityMmH);
                            const dotFill =
                              p.exceedLevel === 'danger'
                                ? '#ef4444'
                                : p.exceedLevel === 'warning'
                                  ? '#f97316'
                                  : p.exceedLevel === 'watch'
                                    ? '#38bdf8'
                                    : '#22c55e';
                            return (
                              <circle
                                key={`pt_${p.durationH}`}
                                cx={cx}
                                cy={cy}
                                r={hoveredIdPoint?.durationH === p.durationH ? 6.2 : 4.5}
                                fill={dotFill}
                                stroke="#ffffff"
                                strokeWidth={1.4}
                                style={{ cursor: 'pointer' }}
                                onMouseEnter={() => setHoveredIdPoint(p)}
                                onClick={() => {
                                  if (p.peakEndIso) {
                                    const idx = report.series.time_iso.indexOf(p.peakEndIso);
                                    if (idx >= 0) onHourChange(idx);
                                  }
                                }}
                              />
                            );
                          })}
                        </svg>
                        <div className="wf-id-legend">
                          <span className="is-storm">● {en ? 'Storm Max I' : '本次预报雨强'}</span>
                          {hasBaseline && (
                            <span className="is-base">┄ {en ? 'Baseline' : '基准/原预报'}</span>
                          )}
                          <span className="is-watch">┄ {en ? 'Watch I-D' : '蓝色关注'}</span>
                          <span className="is-warn">┄ {en ? 'Warn I-D' : '橙色警戒'}</span>
                          <span className="is-danger">— {en ? 'Danger I-D' : '红色危险'}</span>
                          <span className="wf-transect-probe">
                            {(() => {
                              const probe = hoveredIdPoint ?? pts[2] ?? pts[0];
                              if (!probe) return '';
                              return `D=${probe.durationH}h: ${probe.maxIntensityMmH.toFixed(2)} mm/h (${probe.cumRainMm.toFixed(1)}mm) / ${en ? 'Warn' : '警戒'} ${probe.warnThreshMmH.toFixed(2)} (${probe.warnRatio.toFixed(2)}×)`;
                            })()}
                          </span>
                        </div>
                      </>
                    );
                  })()}
                </div>
              ) : chartTab === 'transect' ? (
                <div className="wf-transect-panel" data-testid="spatial-transect-panel">
                  {!transectProfile || !isColmValueValid(targetSeries, clampedActiveHour) ? (
                    <div className="wf-transect-empty">
                      <p>
                        {en
                          ? 'Draw any A → B line across the watershed map or auto-generate the headwater-to-outlet section to inspect terrain relief, runoff, soil saturation & slope FoS along distance.'
                          : '点击地图上任意两点 A → B，或一键沿上游高危坡面至流域出口生成「地形-水文-边坡 FoS」空间剖面切割视图。'}
                      </p>
                      <div className="wf-transect-actions">
                        {onRequestAutoTransect && (
                          <button
                            type="button"
                            className="wf-pill-btn is-active"
                            data-testid="drawer-auto-transect-btn"
                            onClick={onRequestAutoTransect}
                          >
                            {en ? '⚡ Auto Watershed Section' : '⚡ 自动流域剖面'}
                          </button>
                        )}
                        {onStartDrawTransect && (
                          <button
                            type="button"
                            className="wf-pill-btn"
                            data-testid="drawer-draw-transect-btn"
                            onClick={onStartDrawTransect}
                          >
                            {en ? '📏 Pick A → B on Map' : '📏 地图点选 A→B'}
                          </button>
                        )}
                      </div>
                    </div>
                  ) : (
                    (() => {
                      const sts = transectProfile.stations;
                      const padL = 44;
                      const padR = 14;
                      const hydTop = 12;
                      const hydBot = 78;
                      const terrTop = 86;
                      const terrBot = 144;
                      const plotW = 720 - padL - padR;
                      const xOf = (idx: number) =>
                        padL + (sts.length > 1 ? (idx / (sts.length - 1)) * plotW : plotW * 0.5);

                      const eLo = transectProfile.elevMinM - 20;
                      const eSpan = Math.max(40, transectProfile.elevMaxM + 30 - eLo);
                      const yElev = (elev: number) =>
                        terrBot - ((elev - eLo) / eSpan) * (terrBot - terrTop);

                      const pMax = Math.max(5, transectProfile.maxPrecipMmH * 1.15);
                      const qMax = Math.max(10, (transectProfile.maxDischargeM3s ?? 10) * 1.15);
                      const rMax = Math.max(1.5, transectProfile.maxRunoffMmH * 1.15);
                      const yNorm = (frac: number) =>
                        hydBot - Math.max(0, Math.min(1, frac)) * (hydBot - hydTop);

                      const terrainArea = `${padL},${terrBot} ${sts
                        .map(
                          (st) => `${xOf(st.index).toFixed(1)},${yElev(st.elevationM).toFixed(1)}`,
                        )
                        .join(' ')} ${xOf(sts.length - 1).toFixed(1)},${terrBot}`;

                      const precipLine = sts
                        .map(
                          (st) =>
                            `${xOf(st.index).toFixed(1)},${yNorm(st.precipMmH / pMax).toFixed(1)}`,
                        )
                        .join(' ');
                      const satLine = sts
                        .map(
                          (st) =>
                            `${xOf(st.index).toFixed(1)},${yNorm(st.soilSatPct / 100).toFixed(1)}`,
                        )
                        .join(' ');
                      const thirdLine = sts
                        .map((st) => {
                          const f =
                            hasHydro && st.dischargeM3s != null
                              ? st.dischargeM3s / qMax
                              : st.runoffMmH / rMax;
                          return `${xOf(st.index).toFixed(1)},${yNorm(f).toFixed(1)}`;
                        })
                        .join(' ');

                      const hasBaselineLine =
                        Boolean(compareReport) &&
                        sts.every(
                          (st) =>
                            st.baselineLayerVal != null && Number.isFinite(st.baselineLayerVal),
                        );
                      const activeMaxSpan = hasBaselineLine
                        ? Math.max(
                            1e-3,
                            ...sts.map((st) => Math.abs(st.activeLayerVal)),
                            ...sts.map((st) => Math.abs(st.baselineLayerVal ?? 0)),
                          )
                        : 1;
                      const baselineLine = hasBaselineLine
                        ? sts
                            .map(
                              (st) =>
                                `${xOf(st.index).toFixed(1)},${yNorm(Math.max(0, st.baselineLayerVal ?? 0) / activeMaxSpan).toFixed(1)}`,
                            )
                            .join(' ')
                        : null;

                      const probeIdx =
                        hoveredTransectIdx != null
                          ? Math.max(0, Math.min(sts.length - 1, hoveredTransectIdx))
                          : Math.floor(sts.length / 2);
                      const probe = sts[probeIdx] ?? sts[0];
                      const bandW = plotW / Math.max(1, sts.length);

                      return (
                        <>
                          <div className="wf-transect-head">
                            <div className="wf-transect-summary">
                              <strong>
                                📏 A({transectProfile.start.lat.toFixed(2)}°N,{' '}
                                {transectProfile.start.lon.toFixed(2)}°E) → B(
                                {transectProfile.end.lat.toFixed(2)}°N,{' '}
                                {transectProfile.end.lon.toFixed(2)}°E)
                              </strong>
                              <span>{transectProfile.totalDistanceKm.toFixed(1)} km</span>
                              <span>
                                {valueMode === 'peak'
                                  ? en
                                    ? 'Peak'
                                    : '极值'
                                  : en
                                    ? 'Hourly'
                                    : '逐时'}
                              </span>
                              <span>
                                ⛰ {transectProfile.elevMinM.toFixed(0)}–
                                {transectProfile.elevMaxM.toFixed(0)} m
                              </span>
                              <span>max P {transectProfile.maxPrecipMmH.toFixed(1)} mm/h</span>
                              {transectProfile.maxDischargeM3s != null && (
                                <span>max Q {transectProfile.maxDischargeM3s.toFixed(1)} m³/s</span>
                              )}
                              {transectProfile.minSlopeFos != null && (
                                <span
                                  className={
                                    transectProfile.minSlopeFos < 1.3 ? 'is-crit-text' : ''
                                  }
                                >
                                  min FoS {transectProfile.minSlopeFos.toFixed(2)}
                                </span>
                              )}
                            </div>
                            <div className="wf-transect-actions">
                              {onRequestAutoTransect && (
                                <button
                                  type="button"
                                  className="wf-pill-btn"
                                  data-testid="drawer-auto-transect-btn"
                                  onClick={onRequestAutoTransect}
                                >
                                  {en ? '⚡ Auto' : '⚡ 自动剖面'}
                                </button>
                              )}
                              {onStartDrawTransect && (
                                <button
                                  type="button"
                                  className="wf-pill-btn"
                                  onClick={onStartDrawTransect}
                                >
                                  {en ? '📏 Redraw' : '📏 重绘'}
                                </button>
                              )}
                              <button
                                type="button"
                                className="wf-pill-btn"
                                data-testid="export-transect-csv-btn"
                                onClick={() => void handleExportTransectCsv()}
                              >
                                {en ? '⬇ CSV' : '⬇ 剖面 CSV'}
                              </button>
                              {onClearTransect && (
                                <button
                                  type="button"
                                  className="wf-callout-close"
                                  aria-label={en ? 'Clear transect' : '清除剖面'}
                                  onClick={onClearTransect}
                                >
                                  ×
                                </button>
                              )}
                            </div>
                          </div>

                          <svg
                            viewBox="0 0 720 166"
                            className="wf-transect-svg"
                            data-testid="spatial-transect-svg"
                            onMouseLeave={() => onHoverTransectIdx?.(null)}
                          >
                            {/* Baseline separator */}
                            <line
                              x1={padL}
                              y1={hydBot}
                              x2={padL + plotW}
                              y2={hydBot}
                              stroke="var(--border)"
                              strokeDasharray="3 3"
                            />
                            <text
                              x={padL - 5}
                              y={hydTop + 7}
                              textAnchor="end"
                              className="wf-soil-axis-text"
                            >
                              100%
                            </text>
                            <text
                              x={padL - 5}
                              y={terrTop + 6}
                              textAnchor="end"
                              className="wf-soil-axis-text"
                            >
                              {transectProfile.elevMaxM.toFixed(0)}m
                            </text>
                            <text
                              x={padL - 5}
                              y={terrBot}
                              textAnchor="end"
                              className="wf-soil-axis-text"
                            >
                              {transectProfile.elevMinM.toFixed(0)}m
                            </text>

                            {/* Hydrometeorological curves */}
                            <polyline
                              fill="none"
                              stroke="#38bdf8"
                              strokeWidth={1.8}
                              points={precipLine}
                            />
                            <polyline
                              fill="none"
                              stroke="#2dd4bf"
                              strokeWidth={1.6}
                              points={satLine}
                            />
                            <polyline
                              fill="none"
                              stroke="#fbbf24"
                              strokeWidth={1.9}
                              points={thirdLine}
                            />
                            {baselineLine && (
                              <polyline
                                fill="none"
                                stroke="#c084fc"
                                strokeWidth={1.5}
                                strokeDasharray="4 3"
                                points={baselineLine}
                              />
                            )}

                            {/* Terrain Elevation Silhouette + FoS/Risk Crest Ribbon */}
                            <polygon points={terrainArea} fill="rgba(100, 116, 139, 0.34)" />
                            {sts.slice(0, -1).map((st, idx) => {
                              const next = sts[idx + 1];
                              const fosVal = st.slopeFos;
                              const crestStroke =
                                fosVal != null
                                  ? fosVal < 1.05
                                    ? '#ef4444'
                                    : fosVal < 1.3
                                      ? '#f97316'
                                      : fosVal < 1.6
                                        ? '#eab308'
                                        : '#22c55e'
                                  : st.riskScore >= 70
                                    ? '#ef4444'
                                    : st.riskScore >= 45
                                      ? '#f97316'
                                      : st.riskScore >= 22
                                        ? '#eab308'
                                        : '#10b981';
                              return (
                                <line
                                  key={st.index}
                                  x1={xOf(st.index)}
                                  y1={yElev(st.elevationM)}
                                  x2={xOf(next.index)}
                                  y2={yElev(next.elevationM)}
                                  stroke={crestStroke}
                                  strokeWidth={3.2}
                                  strokeLinecap="round"
                                />
                              );
                            })}

                            {/* Probe Crosshair & A/B Labels */}
                            <line
                              x1={xOf(probe.index)}
                              y1={hydTop}
                              x2={xOf(probe.index)}
                              y2={terrBot}
                              stroke={theme === 'light' ? '#0f172a' : '#f8fafc'}
                              strokeWidth={1.3}
                              strokeDasharray="3 2"
                              pointerEvents="none"
                            />
                            <circle
                              cx={xOf(probe.index)}
                              cy={yElev(probe.elevationM)}
                              r={4}
                              fill="#ffffff"
                              stroke="#0f172a"
                              strokeWidth={1.4}
                              pointerEvents="none"
                            />
                            <text x={padL} y={159} textAnchor="start" className="wf-soil-axis-text">
                              A · 0 km
                            </text>
                            <text
                              x={padL + plotW * 0.5}
                              y={159}
                              textAnchor="middle"
                              className="wf-soil-axis-text"
                            >
                              {(transectProfile.totalDistanceKm * 0.5).toFixed(1)} km
                            </text>
                            <text
                              x={padL + plotW}
                              y={159}
                              textAnchor="end"
                              className="wf-soil-axis-text"
                            >
                              {transectProfile.totalDistanceKm.toFixed(1)} km · B
                            </text>

                            {/* Interactive Hover & Click Station Columns */}
                            {sts.map((st) => (
                              <rect
                                key={st.index}
                                x={xOf(st.index) - bandW * 0.5}
                                y={hydTop}
                                width={Math.max(4, bandW)}
                                height={terrBot - hydTop}
                                fill="transparent"
                                style={{ cursor: 'crosshair' }}
                                onMouseEnter={() => onHoverTransectIdx?.(st.index)}
                                onClick={() => {
                                  onHoverTransectIdx?.(st.index);
                                  if (st.nearestCellKey && reg) {
                                    const match = reg.cells.find(
                                      (c) => `${c.iy},${c.ix}` === st.nearestCellKey,
                                    );
                                    if (match) onSelectCell(match);
                                  }
                                }}
                              />
                            ))}
                          </svg>

                          <div className="wf-transect-legend">
                            <span className="is-p">━ {en ? 'Precip' : '降水'}</span>
                            <span className="is-sat">━ {en ? 'Soil Sat%' : '土壤饱和度'}</span>
                            <span className="is-q">
                              ━ {hasHydro ? (en ? 'Routed Q' : '汇流 Q') : en ? 'Runoff' : '产流'}
                            </span>
                            {baselineLine && (
                              <span className="is-base">
                                ┄ {en ? 'Baseline' : '对比基准'} (
                                {formatLayerValue(activeLayer, probe.baselineLayerVal ?? 0)})
                              </span>
                            )}
                            <span className="is-elev">
                              ▬ {en ? 'Terrain & FoS Crest' : '地形与边坡稳定线'}
                            </span>
                            <span
                              className="wf-transect-probe"
                              data-testid="transect-station-readout"
                            >
                              {probe.distanceKm.toFixed(1)} km · {probe.lat.toFixed(2)}°N,{' '}
                              {probe.lon.toFixed(2)}°E · ⛰ {probe.elevationM.toFixed(0)}m (∠
                              {probe.slopeDeg.toFixed(0)}°) · P {probe.precipMmH.toFixed(1)}mm/h ·
                              Sat {probe.soilSatPct.toFixed(0)}%
                              {probe.dischargeM3s != null &&
                                ` · Q ${formatDischargeM3s(probe.dischargeM3s)}m³/s`}
                              {probe.slopeFos != null && ` · FoS ${probe.slopeFos.toFixed(2)}`}
                              {probe.deltaLayerVal != null &&
                                ` · Δ ${formatSignedDelta(activeLayer, probe.deltaLayerVal)}`}
                            </span>
                          </div>
                        </>
                      );
                    })()
                  )}
                </div>
              ) : chartTab === 'soil_profile' ? (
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
                      : soilProfile.sourceKind === 'nwp4'
                        ? 'ECMWF/ERA5 4-Layer (0–2.55m)'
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
                          {soilProfile.layerLabels[probeL]} · {probeIso} ·{' '}
                          {isColmValueValid(targetSeries, probeH)
                            ? `${probeM.toFixed(3)} m³/m³ (${probeSat.toFixed(0)}%) · ${probeT.toFixed(1)}°C`
                            : '—'}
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
                                const fill = !isColmValueValid(targetSeries, hIdx)
                                  ? 'transparent'
                                  : soilHeatmapMode === 'moisture'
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
                  bands={chartConfig.bands}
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
