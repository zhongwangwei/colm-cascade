import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type PointerEvent,
  type WheelEvent,
} from 'react';
import {
  buildRegionalScalarField,
  computeCellComparisonDelta,
  continuousLayerRgba,
  deltaColorScale,
  exposureCategoryMeta,
  extractIsoContours,
  formatDischargeM3s,
  formatLayerValue,
  formatSignedDelta,
  getDeltaLegendStops,
  getLayerLegendStops,
  haversineDistanceKm,
  isStormSandboxModified,
  isColmValueValid,
  layerColorScale,
  regionalCellValueAtHour,
  regionalFlowEdges,
  sampleSpatialWindAt,
  severityLabel,
  SPATIAL_LAYER_OPTIONS,
  traceCellHydroTopology,
  type ComparisonAlignMode,
  type ExposureImpactAssessment,
  type ForecastConfigState,
  type ForecastReport,
  type RegionalCellSummary,
  type SpatialLayerId,
  type SpatialValueMode,
  type StormSandboxSpec,
  type TransectEndpoint,
  type TransectStation,
} from './forecast-model';

const MAX_MERC_LAT = 85.0511;

export function lonToWorldX(lon: number): number {
  return (lon + 180) / 360;
}

export function latToWorldY(lat: number): number {
  const clamped = Math.max(-MAX_MERC_LAT, Math.min(MAX_MERC_LAT, lat));
  const rad = (clamped * Math.PI) / 180;
  return 0.5 - Math.log(Math.tan(Math.PI / 4 + rad / 2)) / (2 * Math.PI);
}

export function worldXToLon(wx: number): number {
  return wx * 360 - 180;
}

export function worldYToLat(wy: number): number {
  const n = Math.PI - 2 * Math.PI * wy;
  return (180 / Math.PI) * Math.atan(0.5 * (Math.exp(n) - Math.exp(-n)));
}

export type BasemapKind = 'vector' | 'terrain' | 'dark';

// Refined offline vector coastlines, South China & provincial borders so Guangdong/East Asia render crisply offline
const OFFLINE_COASTLINES: [number, number][][] = [
  // East / Southeast / South Asia mainland outline with refined Leizhou, Pearl River Estuary & Fujian coast
  [
    [1.3, 103.8],
    [7.0, 100.5],
    [13.7, 100.5],
    [10.0, 105.0],
    [16.0, 108.2],
    [20.8, 107.2],
    [21.5, 108.3],
    [21.45, 109.1],
    [20.23, 109.92],
    [20.28, 110.22],
    [21.18, 110.42],
    [21.45, 111.08],
    [21.75, 112.18],
    [22.18, 113.48],
    [22.72, 113.65],
    [22.48, 114.12],
    [22.68, 114.68],
    [22.74, 115.32],
    [23.22, 116.76],
    [23.68, 117.35],
    [24.48, 118.12],
    [26.05, 119.65],
    [28.0, 121.2],
    [30.8, 121.8],
    [35.0, 119.5],
    [37.5, 122.0],
    [39.0, 117.8],
    [40.7, 121.0],
    [38.9, 121.6],
    [35.1, 129.0],
    [38.0, 128.5],
    [42.5, 130.8],
    [52.0, 141.0],
    [60.0, 165.0],
    [66.0, 170.0],
    [72.0, 130.0],
    [73.0, 80.0],
    [69.0, 60.0],
  ],
  // Hainan Island
  [
    [20.02, 110.18],
    [19.95, 110.95],
    [19.22, 110.65],
    [18.25, 109.52],
    [18.55, 108.68],
    [19.45, 108.95],
    [20.02, 110.18],
  ],
  // Indochina / India / Arabian west flank
  [
    [1.3, 103.8],
    [5.5, 95.3],
    [16.8, 96.1],
    [22.3, 91.8],
    [16.5, 82.0],
    [8.1, 77.5],
    [19.0, 72.8],
    [24.8, 67.0],
    [25.2, 55.3],
    [12.8, 45.0],
  ],
  // Japan Archipelago
  [
    [31.4, 130.5],
    [33.6, 130.4],
    [34.7, 135.5],
    [35.6, 139.8],
    [38.3, 141.0],
    [41.4, 141.3],
    [45.4, 141.7],
    [43.0, 145.0],
    [38.0, 140.9],
    [34.0, 136.9],
    [31.4, 130.5],
  ],
  // Taiwan
  [
    [21.9, 120.8],
    [25.1, 121.5],
    [24.0, 121.6],
    [22.5, 121.0],
    [21.9, 120.8],
  ],
  // Europe simplified coastline
  [
    [36.0, -5.6],
    [43.5, -9.3],
    [48.4, -4.5],
    [51.0, 1.4],
    [54.0, 8.5],
    [57.7, 10.6],
    [63.5, 10.0],
    [70.0, 20.0],
    [66.0, 24.0],
    [59.9, 30.3],
    [54.4, 19.0],
    [55.7, 12.6],
    [51.9, 4.5],
    [43.3, 5.4],
    [41.9, 12.5],
    [38.0, 15.6],
    [37.9, 23.7],
    [41.0, 29.0],
    [36.0, -5.6],
  ],
  // North America simplified
  [
    [25.0, -80.2],
    [30.4, -81.4],
    [38.9, -77.0],
    [42.3, -71.0],
    [47.5, -52.7],
    [60.0, -64.0],
    [70.0, -95.0],
    [71.3, -156.8],
    [61.2, -150.0],
    [48.6, -124.7],
    [37.8, -122.4],
    [32.5, -117.1],
    [23.0, -109.9],
    [16.0, -95.0],
    [21.2, -86.8],
    [29.9, -90.1],
    [25.0, -80.2],
  ],
];

const PROVINCE_BORDERS: [number, number][][] = [
  // Guangdong land border (Guangxi-Guangdong-Hunan-Jiangxi-Fujian)
  [
    [21.55, 109.75],
    [22.12, 110.42],
    [22.85, 110.88],
    [23.48, 111.45],
    [24.28, 111.88],
    [25.08, 112.35],
    [25.48, 113.55],
    [25.35, 114.48],
    [24.72, 115.65],
    [24.75, 116.45],
    [24.15, 116.85],
    [23.62, 117.08],
  ],
];

const OFFLINE_RIVERS: { name: string; pts: [number, number][] }[] = [
  {
    name: 'Yangtze',
    pts: [
      [33.5, 91.5],
      [31.5, 97.5],
      [27.0, 101.8],
      [28.8, 104.6],
      [29.6, 106.5],
      [30.6, 114.3],
      [29.7, 116.0],
      [31.3, 121.6],
    ],
  },
  {
    name: 'Yellow River',
    pts: [
      [34.8, 97.5],
      [36.0, 103.8],
      [38.5, 106.3],
      [40.6, 110.0],
      [34.6, 112.4],
      [34.8, 113.7],
      [37.7, 119.1],
    ],
  },
  {
    name: 'West River (Xijiang)',
    pts: [
      [24.5, 104.0],
      [23.9, 108.0],
      [23.48, 111.3],
      [23.08, 112.46],
      [23.16, 112.9],
      [22.65, 113.15],
      [22.18, 113.45],
    ],
  },
  {
    name: 'North River (Beijiang)',
    pts: [
      [25.15, 113.38],
      [24.81, 113.6],
      [24.22, 113.42],
      [23.68, 113.08],
      [23.16, 112.9],
    ],
  },
  {
    name: 'East River (Dongjiang)',
    pts: [
      [24.48, 115.25],
      [23.74, 114.7],
      [23.15, 114.4],
      [23.06, 113.75],
      [22.85, 113.55],
    ],
  },
  {
    name: 'Hanjiang',
    pts: [
      [24.65, 116.58],
      [24.41, 116.56],
      [23.66, 116.62],
      [23.35, 116.72],
    ],
  },
  {
    name: 'Jianjiang',
    pts: [
      [22.35, 110.95],
      [21.66, 110.75],
      [21.38, 110.62],
      [21.22, 110.72],
    ],
  },
];

const REFERENCE_CITIES: {
  nameZh: string;
  nameEn: string;
  lat: number;
  lon: number;
  tier: 1 | 2;
}[] = [
  { nameZh: '北京', nameEn: 'Beijing', lat: 39.9, lon: 116.4, tier: 1 },
  { nameZh: '上海', nameEn: 'Shanghai', lat: 31.2, lon: 121.5, tier: 1 },
  { nameZh: '武汉', nameEn: 'Wuhan', lat: 30.6, lon: 114.3, tier: 1 },
  { nameZh: '南昌', nameEn: 'Nanchang', lat: 28.68, lon: 115.86, tier: 1 },
  { nameZh: '成都', nameEn: 'Chengdu', lat: 30.6, lon: 104.1, tier: 1 },
  { nameZh: '拉萨', nameEn: 'Lhasa', lat: 29.6, lon: 91.1, tier: 1 },
  { nameZh: '乌鲁木齐', nameEn: 'Urumqi', lat: 43.8, lon: 87.6, tier: 1 },
  // All 21 Guangdong Prefecture-Level Cities (Guangzhou & Shenzhen prioritized Tier 1)
  { nameZh: '广州', nameEn: 'Guangzhou', lat: 23.13, lon: 113.26, tier: 1 },
  { nameZh: '深圳', nameEn: 'Shenzhen', lat: 22.54, lon: 114.06, tier: 1 },
  { nameZh: '韶关', nameEn: 'Shaoguan', lat: 24.81, lon: 113.6, tier: 2 },
  { nameZh: '湛江', nameEn: 'Zhanjiang', lat: 21.27, lon: 110.36, tier: 2 },
  { nameZh: '汕头', nameEn: 'Shantou', lat: 23.35, lon: 116.68, tier: 2 },
  { nameZh: '梅州', nameEn: 'Meizhou', lat: 24.29, lon: 116.12, tier: 2 },
  { nameZh: '肇庆', nameEn: 'Zhaoqing', lat: 23.05, lon: 112.46, tier: 2 },
  { nameZh: '阳江', nameEn: 'Yangjiang', lat: 21.86, lon: 111.98, tier: 2 },
  { nameZh: '惠州', nameEn: 'Huizhou', lat: 23.11, lon: 114.42, tier: 2 },
  { nameZh: '茂名', nameEn: 'Maoming', lat: 21.66, lon: 110.93, tier: 2 },
  { nameZh: '河源', nameEn: 'Heyuan', lat: 23.74, lon: 114.7, tier: 2 },
  { nameZh: '清远', nameEn: 'Qingyuan', lat: 23.68, lon: 113.06, tier: 2 },
  { nameZh: '汕尾', nameEn: 'Shanwei', lat: 22.79, lon: 115.37, tier: 2 },
  { nameZh: '珠海', nameEn: 'Zhuhai', lat: 22.27, lon: 113.58, tier: 2 },
  { nameZh: '佛山', nameEn: 'Foshan', lat: 23.02, lon: 113.12, tier: 2 },
  { nameZh: '东莞', nameEn: 'Dongguan', lat: 23.02, lon: 113.75, tier: 2 },
  { nameZh: '江门', nameEn: 'Jiangmen', lat: 22.58, lon: 113.08, tier: 2 },
  { nameZh: '中山', nameEn: 'Zhongshan', lat: 22.52, lon: 113.39, tier: 2 },
  { nameZh: '云浮', nameEn: 'Yunfu', lat: 22.92, lon: 112.04, tier: 2 },
  { nameZh: '潮州', nameEn: 'Chaozhou', lat: 23.66, lon: 116.62, tier: 2 },
  { nameZh: '揭阳', nameEn: 'Jieyang', lat: 23.55, lon: 116.37, tier: 2 },
];

function renderWarpedRaster(
  prefix: string,
  href: string,
  bounds: { lonMin: number; lonMax: number; latMin: number; latMax: number },
  size: { width: number; height: number },
  project: (lat: number, lon: number) => [number, number],
  opacity = 1,
) {
  const bands = 16;
  const bandH = 1000 / bands;
  const out = [];
  for (let k = 0; k < bands; k++) {
    const latTop = bounds.latMax - (k / bands) * (bounds.latMax - bounds.latMin);
    const latBot = bounds.latMax - ((k + 1) / bands) * (bounds.latMax - bounds.latMin);
    const [x1, y1] = project(latTop, bounds.lonMin);
    const [x2, y2] = project(latBot, bounds.lonMax);
    if (x2 < -20 || x1 > size.width + 20 || y2 < -20 || y1 > size.height + 20) continue;
    out.push(
      <svg
        key={`${prefix}-${k}`}
        x={x1}
        y={y1}
        width={Math.max(1, x2 - x1)}
        height={Math.max(1, y2 - y1 + 0.6)}
        viewBox={`0 ${k * bandH} 1000 ${bandH}`}
        preserveAspectRatio="none"
        opacity={opacity}
      >
        <image href={href} x={0} y={0} width={1000} height={1000} preserveAspectRatio="none" />
      </svg>,
    );
  }
  return out;
}

function cellKey(cell: Pick<RegionalCellSummary, 'iy' | 'ix'>): string {
  return `${cell.iy},${cell.ix}`;
}

export type ForecastMapCanvasProps = {
  en: boolean;
  theme?: 'dark' | 'light';
  config: ForecastConfigState;
  report: ForecastReport | null;
  activeLayer: SpatialLayerId;
  valueMode: SpatialValueMode;
  activeHourIdx: number;
  playing: boolean;
  selectedCellKey: string | null;
  adhocPoint: { lat: number; lon: number } | null;
  basemap: BasemapKind;
  onBasemapChange: (kind: BasemapKind) => void;
  onLayerChange: (layer: SpatialLayerId) => void;
  onValueModeChange: (mode: SpatialValueMode) => void;
  onHourChange: (hourIdx: number) => void;
  onTogglePlay: () => void;
  onSelectCell: (cell: RegionalCellSummary | null) => void;
  onPickAdhocPoint: (lat: number, lon: number) => void;
  onLaunchPointAt?: (lat: number, lon: number) => void;
  onUpdateConfig?: (patch: Partial<ForecastConfigState>) => void;
  compareReport?: ForecastReport | null;
  compareLabel?: string | null;
  compareAlignMode?: ComparisonAlignMode;
  compareIsSandboxBaseline?: boolean;
  onClearCompare?: () => void;
  sandboxSpec?: StormSandboxSpec | null;
  onResetSandbox?: () => void;
  exposures?: ExposureImpactAssessment[];
  selectedExposureId?: string | null;
  exposurePinMode?: boolean;
  onToggleExposurePinMode?: () => void;
  onPickExposureLocation?: (pt: { lat: number; lon: number }) => void;
  onSelectExposure?: (id: string) => void;
  transectMode?: boolean;
  transectDraftStart?: TransectEndpoint | null;
  transectEndpoints?: [TransectEndpoint, TransectEndpoint] | null;
  hoveredTransectStation?: TransectStation | null;
  onToggleTransectMode?: () => void;
  onPickTransectPoint?: (pt: TransectEndpoint) => void;
  onApplyAutoTransect?: () => void;
  onClearTransect?: () => void;
};

export default function ForecastMapCanvas({
  en,
  theme = 'dark',
  config,
  report,
  activeLayer,
  valueMode,
  activeHourIdx,
  playing,
  selectedCellKey,
  adhocPoint,
  basemap,
  onBasemapChange,
  onLayerChange,
  onValueModeChange,
  onHourChange,
  onTogglePlay,
  onSelectCell,
  onPickAdhocPoint,
  onLaunchPointAt,
  compareReport = null,
  compareLabel = null,
  compareAlignMode = 'epoch',
  compareIsSandboxBaseline = false,
  onClearCompare,
  sandboxSpec = null,
  onResetSandbox,
  exposures = [],
  selectedExposureId = null,
  exposurePinMode = false,
  onToggleExposurePinMode,
  onPickExposureLocation,
  onSelectExposure,
  transectMode = false,
  transectDraftStart = null,
  transectEndpoints = null,
  hoveredTransectStation = null,
  onToggleTransectMode,
  onPickTransectPoint,
  onApplyAutoTransect,
  onClearTransect,
}: ForecastMapCanvasProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const windCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const [size, setSize] = useState({ width: 920, height: 560 });
  const [showWindParticles, setShowWindParticles] = useState(true);
  const [showDeltaChoropleth, setShowDeltaChoropleth] = useState(!compareIsSandboxBaseline);
  const [smoothField, setSmoothField] = useState(true);
  const [showContours, setShowContours] = useState(true);

  useEffect(() => {
    if (compareReport && compareIsSandboxBaseline) {
      setShowDeltaChoropleth(false);
    } else if (compareReport) {
      setShowDeltaChoropleth(true);
    }
  }, [compareReport, compareIsSandboxBaseline]);

  // Center & zoom computed from active report or draft config
  const domainTarget = useMemo(() => {
    if (report?.regional) {
      const [s, w, n, e] = report.regional.bbox;
      return {
        south: s,
        west: w,
        north: n,
        east: e,
        centerLat: 0.5 * (s + n),
        centerLon: 0.5 * (w + e),
        isPoint: false,
      };
    }
    if (report) {
      return {
        south: report.latitude - 0.8,
        west: report.longitude - 0.8,
        north: report.latitude + 0.8,
        east: report.longitude + 0.8,
        centerLat: report.latitude,
        centerLon: report.longitude,
        isPoint: true,
      };
    }
    if (config.spatialMode === 'point') {
      const lat = Number.parseFloat(config.latitude) || 35.0;
      const lon = Number.parseFloat(config.longitude) || 105.0;
      return {
        south: lat - 1.2,
        west: lon - 1.2,
        north: lat + 1.2,
        east: lon + 1.2,
        centerLat: lat,
        centerLon: lon,
        isPoint: true,
      };
    }
    const s = Number.parseFloat(config.bboxSouth) || 29.0;
    const w = Number.parseFloat(config.bboxWest) || 103.0;
    const n = Number.parseFloat(config.bboxNorth) || 32.0;
    const e = Number.parseFloat(config.bboxEast) || 106.0;
    return {
      south: Math.min(s, n),
      west: Math.min(w, e),
      north: Math.max(s, n),
      east: Math.max(w, e),
      centerLat: 0.5 * (s + n),
      centerLon: 0.5 * (w + e),
      isPoint: false,
    };
  }, [
    report,
    config.spatialMode,
    config.latitude,
    config.longitude,
    config.bboxSouth,
    config.bboxWest,
    config.bboxNorth,
    config.bboxEast,
  ]);

  const computeFitView = (target: typeof domainTarget, wPx: number, hPx: number) => {
    const padSpanLon = Math.max(0.45, target.east - target.west);
    const padSpanLat = Math.max(0.45, target.north - target.south);
    const wxSpan = Math.max(1e-5, lonToWorldX(target.west + padSpanLon) - lonToWorldX(target.west));
    const wySpan = Math.max(
      1e-5,
      latToWorldY(target.centerLat - padSpanLat / 2) -
        latToWorldY(target.centerLat + padSpanLat / 2),
    );
    const usableW = Math.max(240, wPx * 0.58);
    const usableH = Math.max(180, hPx * 0.56);
    const neededScale = Math.min(usableW / wxSpan, usableH / wySpan);
    const z = Math.max(2.5, Math.min(11.5, Math.log2(neededScale / 256)));
    return {
      centerLat: target.centerLat,
      centerLon: target.centerLon,
      zoom: Number(z.toFixed(2)),
    };
  };

  const [viewport, setViewport] = useState(() => computeFitView(domainTarget, 920, 560));
  const [cursorCoords, setCursorCoords] = useState<{ lat: number; lon: number } | null>(null);
  const [hoveredCell, setHoveredCell] = useState<RegionalCellSummary | null>(null);
  const dragStateRef = useRef<{
    active: boolean;
    moved: boolean;
    startX: number;
    startY: number;
    startCenterLat: number;
    startCenterLon: number;
  } | null>(null);

  // Measure container size in browser (never fails SSR)
  useEffect(() => {
    if (typeof window === 'undefined' || !containerRef.current) return;
    const el = containerRef.current;
    const syncSize = () => {
      const rect = el.getBoundingClientRect();
      if (rect.width > 40 && rect.height > 40) {
        setSize({ width: Math.round(rect.width), height: Math.round(rect.height) });
      }
    };
    syncSize();
    if (typeof ResizeObserver !== 'undefined') {
      const obs = new ResizeObserver(syncSize);
      obs.observe(el);
      return () => obs.disconnect();
    }
    window.addEventListener('resize', syncSize);
    return () => window.removeEventListener('resize', syncSize);
  }, []);

  // Refit map when report or target coordinates change intentionally
  const fitSignature = report
    ? `rep:${report.generated_at_iso}:${report.latitude}:${report.longitude}:${report.regional?.bbox.join(',') ?? ''}`
    : `cfg:${config.spatialMode}:${config.latitude}:${config.longitude}:${config.bboxSouth}:${config.bboxWest}:${config.bboxNorth}:${config.bboxEast}`;

  useEffect(() => {
    setViewport(computeFitView(domainTarget, size.width, size.height));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitSignature]);

  const worldScale = 256 * Math.pow(2, viewport.zoom);
  const centerWx = lonToWorldX(viewport.centerLon);
  const centerWy = latToWorldY(viewport.centerLat);

  const project = (lat: number, lon: number): [number, number] => {
    const x = size.width / 2 + (lonToWorldX(lon) - centerWx) * worldScale;
    const y = size.height / 2 + (latToWorldY(lat) - centerWy) * worldScale;
    return [x, y];
  };

  const unproject = (px: number, py: number): { lat: number; lon: number } => {
    const wx = centerWx + (px - size.width / 2) / worldScale;
    const wy = Math.max(0.01, Math.min(0.99, centerWy + (py - size.height / 2) / worldScale));
    let lon = worldXToLon(wx);
    while (lon > 180) lon -= 360;
    while (lon < -180) lon += 360;
    const lat = Math.max(-85, Math.min(85, worldYToLat(wy)));
    return { lat, lon };
  };

  const reg = report?.regional ?? null;
  const cells = useMemo(() => reg?.cells ?? [], [reg]);
  const selectedCell = useMemo(() => {
    if (!reg || !selectedCellKey) return null;
    return reg.cells.find((c) => cellKey(c) === selectedCellKey) ?? null;
  }, [reg, selectedCellKey]);

  const topology = useMemo(() => {
    if (!selectedCell || !reg?.hydro_coupled || !cells.length) return null;
    return traceCellHydroTopology(cells, selectedCell);
  }, [selectedCell, reg?.hydro_coupled, cells]);

  const downstreamCellKeys = useMemo(() => {
    if (!topology) return new Set<string>();
    return new Set(topology.downstreamPathCells.map((c) => cellKey(c)));
  }, [topology]);

  const flowEdges = useMemo(() => {
    if (!reg?.hydro_coupled || !cells.length) return [];
    return regionalFlowEdges(cells);
  }, [reg?.hydro_coupled, cells]);

  const totalHours = report?.series.time_iso.length ?? 0;
  const clampedHour = totalHours > 0 ? Math.max(0, Math.min(activeHourIdx, totalHours - 1)) : 0;
  const activeTimeIso = report?.series.time_iso[clampedHour] ?? '';
  const t0Index = report?.summary.t0_index ?? 0;
  const hasHydro = Boolean(report?.summary.hydro_coupled || reg?.hydro_coupled);
  const hasEnsembleSpatial = Boolean(
    (report?.summary.ensemble_member_count ?? 0) >= 2 ||
    report?.summary.prob_24h_ge25_pct != null ||
    reg?.cells.some(
      (c) =>
        c.prob_hydro_exceed_pct != null ||
        c.prob_24h_ge25_pct != null ||
        c.ensemble_discharge_p90_m3s != null ||
        c.ensemble_precip_p90_mm != null,
    ),
  );

  const isDeltaActive = Boolean(compareReport && report && showDeltaChoropleth);
  const visibleLayers = useMemo(
    () =>
      SPATIAL_LAYER_OPTIONS.filter(
        (opt) => (!opt.requiresHydro || hasHydro) && (!opt.requiresEnsemble || hasEnsembleSpatial),
      ),
    [hasHydro, hasEnsembleSpatial],
  );
  const legendStops = useMemo(
    () =>
      isDeltaActive
        ? getDeltaLegendStops(activeLayer, en)
        : getLayerLegendStops(activeLayer, en, valueMode),
    [isDeltaActive, activeLayer, en, valueMode],
  );
  const activeLayerMeta =
    SPATIAL_LAYER_OPTIONS.find((l) => l.id === activeLayer) ?? SPATIAL_LAYER_OPTIONS[0];

  const graticuleTicks = useMemo(() => {
    const lats: number[] = [];
    const lons: number[] = [];
    const gridStep =
      viewport.zoom >= 8.5 ? 0.25 : viewport.zoom >= 6.5 ? 1 : viewport.zoom >= 4.5 ? 5 : 15;
    const nwLat = Math.max(
      -75,
      Math.min(
        75,
        worldYToLat(Math.max(0.01, Math.min(0.99, centerWy - size.height / 2 / worldScale))),
      ),
    );
    const seLat = Math.max(
      -75,
      Math.min(
        75,
        worldYToLat(Math.max(0.01, Math.min(0.99, centerWy + size.height / 2 / worldScale))),
      ),
    );
    const minLat = Math.floor(Math.min(nwLat, seLat) / gridStep) * gridStep;
    const maxLat = Math.ceil(Math.max(nwLat, seLat) / gridStep) * gridStep;
    const rawMinLon = worldXToLon(centerWx - size.width / 2 / worldScale);
    const rawMaxLon = worldXToLon(centerWx + size.width / 2 / worldScale);
    const minLon = Math.max(-180, Math.floor(Math.min(rawMinLon, rawMaxLon) / gridStep) * gridStep);
    const maxLon = Math.min(180, Math.ceil(Math.max(rawMinLon, rawMaxLon) / gridStep) * gridStep);
    for (let la = minLat; la <= maxLat + 1e-6 && lats.length < 28; la += gridStep) {
      lats.push(Number(la.toFixed(4)));
    }
    for (let lo = minLon; lo <= maxLon + 1e-6 && lons.length < 32; lo += gridStep) {
      lons.push(Number(lo.toFixed(4)));
    }
    return { lats, lons, gridStep };
  }, [viewport.zoom, centerWx, centerWy, worldScale, size.width, size.height]);

  // Online XYZ tiles (computed cleanly only when terrain/dark basemap selected)
  const tileImages = useMemo(() => {
    if (basemap === 'vector') return [];
    const tz = Math.max(2, Math.min(12, Math.floor(viewport.zoom)));
    const nTiles = 1 << tz;
    const tilePx = worldScale / nTiles;
    const halfW = size.width / 2;
    const halfH = size.height / 2;
    const minX = Math.floor((centerWx * worldScale - halfW) / tilePx);
    const maxX = Math.floor((centerWx * worldScale + halfW) / tilePx);
    const minY = Math.max(0, Math.floor((centerWy * worldScale - halfH) / tilePx));
    const maxY = Math.min(nTiles - 1, Math.floor((centerWy * worldScale + halfH) / tilePx));

    const tiles: { key: string; url: string; left: number; top: number; sizePx: number }[] = [];
    for (let ty = minY; ty <= maxY; ty++) {
      for (let tx = minX; tx <= maxX; tx++) {
        if (tiles.length >= 42) break;
        const wrapX = ((tx % nTiles) + nTiles) % nTiles;
        const left = halfW + tx * tilePx - centerWx * worldScale;
        const top = halfH + ty * tilePx - centerWy * worldScale;
        const url =
          basemap === 'dark'
            ? `https://server.arcgisonline.com/ArcGIS/rest/services/Canvas/World_Dark_Gray_Base/MapServer/tile/${tz}/${ty}/${wrapX}`
            : `https://server.arcgisonline.com/ArcGIS/rest/services/World_Topo_Map/MapServer/tile/${tz}/${ty}/${wrapX}`;
        tiles.push({ key: `${tz}-${tx}-${ty}`, url, left, top, sizePx: tilePx + 0.6 });
      }
    }
    return tiles;
  }, [basemap, viewport.zoom, worldScale, size.width, size.height, centerWx, centerWy]);

  const handlePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest('[data-map-control="true"]')) return;
    dragStateRef.current = {
      active: true,
      moved: false,
      startX: e.clientX,
      startY: e.clientY,
      startCenterLat: viewport.centerLat,
      startCenterLon: viewport.centerLon,
    };
  };

  const handlePointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const rect = containerRef.current?.getBoundingClientRect();
    if (rect) {
      const px = e.clientX - rect.left;
      const py = e.clientY - rect.top;
      const geo = unproject(px, py);
      setCursorCoords(geo);
    }
    const drag = dragStateRef.current;
    if (!drag?.active) return;
    const dx = e.clientX - drag.startX;
    const dy = e.clientY - drag.startY;
    if (Math.abs(dx) > 4 || Math.abs(dy) > 4) {
      drag.moved = true;
    }
    if (drag.moved) {
      const startWx = lonToWorldX(drag.startCenterLon);
      const startWy = latToWorldY(drag.startCenterLat);
      const nextWx = startWx - dx / worldScale;
      const nextWy = Math.max(0.05, Math.min(0.95, startWy - dy / worldScale));
      setViewport((v) => ({
        ...v,
        centerLat: worldYToLat(nextWy),
        centerLon: worldXToLon(nextWx),
      }));
    }
  };

  const handlePointerUp = () => {
    if (dragStateRef.current) {
      const moved = dragStateRef.current.moved;
      dragStateRef.current.active = false;
      // Preserve moved flag briefly for the ensuing onClick handler
      setTimeout(() => {
        if (dragStateRef.current) dragStateRef.current.moved = false;
      }, 20);
      void moved;
    }
  };

  const handleWheel = (e: WheelEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest('[data-map-control="true"]')) return;
    const delta = e.deltaY < 0 ? 0.45 : -0.45;
    setViewport((v) => ({
      ...v,
      zoom: Math.max(2.0, Math.min(13.0, Number((v.zoom + delta).toFixed(2)))),
    }));
  };

  const handleCanvasClick = (e: MouseEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest('[data-map-control="true"]')) return;
    if (dragStateRef.current?.moved) return;
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    const px = e.clientX - rect.left;
    const py = e.clientY - rect.top;
    const geo = unproject(px, py);
    const pt = { lat: Number(geo.lat.toFixed(4)), lon: Number(geo.lon.toFixed(4)) };

    if (exposurePinMode && onPickExposureLocation) {
      onPickExposureLocation(pt);
      return;
    }

    if (transectMode && onPickTransectPoint) {
      onPickTransectPoint(pt);
      return;
    }

    // If user clicked directly on a rendered SVG cell button, that handler stops propagation.
    // Reaching here means click landed outside grid cells (or in pre-run / point mode):
    onSelectCell(null);
    onPickAdhocPoint(pt.lat, pt.lon);
  };

  // Pin position for selected regional cell OR simulated single-point target
  const calloutTarget = useMemo(() => {
    if (selectedCell) {
      const [sx, sy] = project(selectedCell.lat, selectedCell.lon);
      const val = regionalCellValueAtHour(
        selectedCell,
        activeLayer,
        clampedHour,
        valueMode,
        report ?? undefined,
      );
      const cs = selectedCell.cell_series;
      const idx = cs?.precip_mm_h?.length
        ? Math.max(0, Math.min(clampedHour, cs.precip_mm_h.length - 1))
        : 0;
      const validPhysics =
        valueMode === 'peak' ||
        !report ||
        isColmValueValid(
          {
            epoch_s: report.series.epoch_s,
            colm_valid_from_epoch_s:
              cs?.colm_valid_from_epoch_s ?? report.series.colm_valid_from_epoch_s,
          },
          idx,
        );
      const cmp =
        report && compareReport
          ? computeCellComparisonDelta(
              selectedCell,
              report,
              compareReport,
              activeLayer,
              clampedHour,
              valueMode,
              compareAlignMode,
            )
          : null;
      return {
        kind: 'cell' as const,
        x: sx,
        y: sy,
        title: `(${selectedCell.iy}, ${selectedCell.ix}) · ${selectedCell.lat.toFixed(2)}°, ${selectedCell.lon.toFixed(2)}°`,
        elev: selectedCell.elevation_m,
        riskLevel: selectedCell.overall_level,
        mainVal: `${formatLayerValue(activeLayer, val)} ${activeLayerMeta.shortUnit}`.trim(),
        deltaText: cmp
          ? `${formatSignedDelta(activeLayer, cmp.delta)} ${activeLayerMeta.shortUnit}`.trim()
          : null,
        precip:
          valueMode === 'peak'
            ? selectedCell.forecast_precip_total_mm
            : (cs?.precip_mm_h[idx] ?? selectedCell.max_precip_1h_mm),
        runoff: !validPhysics
          ? null
          : valueMode === 'peak'
            ? selectedCell.colm_runoff_peak_mm_h
            : (cs?.runoff_mm_h[idx] ?? selectedCell.colm_runoff_peak_mm_h),
        sat: !validPhysics
          ? null
          : valueMode === 'peak'
            ? selectedCell.soil_sat_peak_pct
            : (cs?.soil_sat_pct[idx] ?? selectedCell.soil_sat_peak_pct),
        discharge:
          hasHydro && validPhysics
            ? valueMode === 'peak'
              ? (selectedCell.routed_discharge_peak_m3s ?? 0)
              : (cs?.routed_discharge_m3s?.[idx] ?? selectedCell.routed_discharge_peak_m3s ?? 0)
            : null,
        fos:
          hasHydro && validPhysics
            ? valueMode === 'peak'
              ? (selectedCell.slope_fos_min ?? null)
              : (cs?.slope_fos?.[idx] ?? selectedCell.slope_fos_min ?? null)
            : null,
      };
    }
    if (report && !reg) {
      const [sx, sy] = project(report.latitude, report.longitude);
      const s = report.series;
      const idx = Math.max(0, Math.min(clampedHour, s.time_iso.length - 1));
      const validPhysics = isColmValueValid(s, idx);
      const runoffArr = s.colm_rnof_mm_h?.length ? s.colm_rnof_mm_h : s.runoff_proxy_mm_h;
      const satArr = s.colm_soil_sat_pct?.length ? s.colm_soil_sat_pct : s.saturation_proxy_pct;
      return {
        kind: 'point' as const,
        x: sx,
        y: sy,
        title: `${report.site_name} · ${report.latitude.toFixed(2)}°, ${report.longitude.toFixed(2)}°`,
        elev: null,
        riskLevel: report.hazards[0]?.level ?? 'normal',
        mainVal: `${(s.precip_mm_h[idx] ?? 0).toFixed(1)} mm/h`,
        deltaText: null as string | null,
        precip: s.precip_mm_h[idx] ?? 0,
        runoff: validPhysics ? (runoffArr[idx] ?? null) : null,
        sat: validPhysics ? (satArr[idx] ?? null) : null,
        discharge: hasHydro && validPhysics ? (s.routed_discharge_m3s?.[idx] ?? null) : null,
        fos: hasHydro && validPhysics ? (s.min_slope_fos?.[idx] ?? null) : null,
      };
    }
    return null;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    selectedCell,
    report,
    compareReport,
    compareAlignMode,
    reg,
    activeLayer,
    clampedHour,
    valueMode,
    size.width,
    size.height,
    viewport,
  ]);

  // 28x20 screen-space 10m wind velocity lattice for animated particle streamlines
  const WIND_GRID_W = 28;
  const WIND_GRID_H = 20;
  const windFieldGrid = useMemo(() => {
    if (!report || !showWindParticles || size.width < 80 || size.height < 80) return null;
    const total = WIND_GRID_W * WIND_GRID_H;
    const vx = new Float32Array(total);
    const vy = new Float32Array(total);
    const speed = new Float32Array(total);
    for (let gy = 0; gy < WIND_GRID_H; gy++) {
      const py = (gy / (WIND_GRID_H - 1)) * size.height;
      const wy = Math.max(0.01, Math.min(0.99, centerWy + (py - size.height / 2) / worldScale));
      const lat = Math.max(-85, Math.min(85, worldYToLat(wy)));
      for (let gx = 0; gx < WIND_GRID_W; gx++) {
        const px = (gx / (WIND_GRID_W - 1)) * size.width;
        const wx = centerWx + (px - size.width / 2) / worldScale;
        let lon = worldXToLon(wx);
        while (lon > 180) lon -= 360;
        while (lon < -180) lon += 360;
        const w = sampleSpatialWindAt(report, clampedHour, lat, lon);
        const idx = gy * WIND_GRID_W + gx;
        vx[idx] = w.u * 0.42;
        vy[idx] = -w.v * 0.42;
        speed[idx] = w.speedMs;
      }
    }
    return { cols: WIND_GRID_W, rows: WIND_GRID_H, vx, vy, speed };
  }, [
    report,
    showWindParticles,
    clampedHour,
    centerWx,
    centerWy,
    worldScale,
    size.width,
    size.height,
  ]);

  // Animated 10m streamline particle advection on transparent Canvas2D overlay
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const canvas = windCanvasRef.current;
    if (!canvas) return;
    const w = size.width;
    const h = size.height;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.max(1, Math.round(w * dpr));
    canvas.height = Math.max(1, Math.round(h * dpr));
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    if (!showWindParticles || !report || !windFieldGrid) {
      return;
    }

    const { cols, rows, vx: gvx, vy: gyArr, speed: gsp } = windFieldGrid;
    const count = 320;
    const particles = Array.from({ length: count }, () => ({
      x: Math.random() * w,
      y: Math.random() * h,
      age: Math.floor(Math.random() * 60),
      maxAge: 55 + Math.floor(Math.random() * 56),
    }));

    const lightSurface = theme === 'light' || basemap === 'terrain';
    const colors = lightSurface
      ? ['rgba(14, 116, 144, 0.72)', 'rgba(2, 132, 199, 0.85)', 'rgba(217, 119, 6, 0.92)']
      : ['rgba(186, 230, 253, 0.72)', 'rgba(56, 189, 248, 0.84)', 'rgba(251, 191, 36, 0.92)'];

    const sampleAt = (px: number, py: number): { vx: number; vy: number; sp: number } => {
      const fx = Math.max(0, Math.min(cols - 1.001, (px / Math.max(1, w)) * (cols - 1)));
      const fy = Math.max(0, Math.min(rows - 1.001, (py / Math.max(1, h)) * (rows - 1)));
      const x0 = Math.floor(fx);
      const y0 = Math.floor(fy);
      const tx = fx - x0;
      const ty = fy - y0;
      const i00 = y0 * cols + x0;
      const i10 = i00 + 1;
      const i01 = i00 + cols;
      const i11 = i01 + 1;
      const w00 = (1 - tx) * (1 - ty);
      const w10 = tx * (1 - ty);
      const w01 = (1 - tx) * ty;
      const w11 = tx * ty;
      return {
        vx: gvx[i00] * w00 + gvx[i10] * w10 + gvx[i01] * w01 + gvx[i11] * w11,
        vy: gyArr[i00] * w00 + gyArr[i10] * w10 + gyArr[i01] * w01 + gyArr[i11] * w11,
        sp: gsp[i00] * w00 + gsp[i10] * w10 + gsp[i01] * w01 + gsp[i11] * w11,
      };
    };

    let rafId = 0;
    const slowSegs: number[] = [];
    const medSegs: number[] = [];
    const fastSegs: number[] = [];

    const tick = () => {
      ctx.globalCompositeOperation = 'destination-in';
      ctx.fillStyle = 'rgba(0, 0, 0, 0.89)';
      ctx.fillRect(0, 0, w, h);
      ctx.globalCompositeOperation = 'source-over';

      slowSegs.length = 0;
      medSegs.length = 0;
      fastSegs.length = 0;

      for (let i = 0; i < particles.length; i++) {
        const p = particles[i];
        const s = sampleAt(p.x, p.y);
        const nx = p.x + s.vx;
        const ny = p.y + s.vy;
        if (p.age >= p.maxAge || s.sp < 0.05 || nx < -4 || nx > w + 4 || ny < -4 || ny > h + 4) {
          p.x = Math.random() * w;
          p.y = Math.random() * h;
          p.age = 0;
          p.maxAge = 55 + Math.floor(Math.random() * 56);
          continue;
        }
        const bucket = s.sp >= 9 ? fastSegs : s.sp >= 4 ? medSegs : slowSegs;
        bucket.push(p.x, p.y, nx, ny);
        p.x = nx;
        p.y = ny;
        p.age += 1;
      }

      ctx.lineCap = 'round';
      const passes: [number[], string, number][] = [
        [slowSegs, colors[0], 1.25],
        [medSegs, colors[1], 1.55],
        [fastSegs, colors[2], 1.9],
      ];
      for (const [segs, stroke, lw] of passes) {
        if (segs.length === 0) continue;
        ctx.beginPath();
        ctx.strokeStyle = stroke;
        ctx.lineWidth = lw;
        for (let k = 0; k < segs.length; k += 4) {
          ctx.moveTo(segs[k], segs[k + 1]);
          ctx.lineTo(segs[k + 2], segs[k + 3]);
        }
        ctx.stroke();
      }

      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [showWindParticles, report, windFieldGrid, size.width, size.height, theme, basemap]);

  const draftPolyPoints =
    config.spatialMode === 'watershed' && config.watershedPolygon.length >= 3
      ? config.watershedPolygon.map(([la, lo]) => project(la, lo).join(',')).join(' ')
      : null;

  const repPolyPoints =
    reg?.polygon && reg.polygon.length >= 3
      ? reg.polygon.map(([la, lo]) => project(la, lo).join(',')).join(' ')
      : null;

  const hasSmoothRegional = Boolean(report && reg && cells.length >= 2);

  const mercatorScalarField = useMemo(() => {
    if (!report || !reg || cells.length < 2 || !smoothField) return null;
    const dense = cells.length > 80;
    return buildRegionalScalarField({
      report,
      layer: activeLayer,
      hourIdx: clampedHour,
      valueMode,
      compareReport,
      compareAlignMode,
      isDelta: isDeltaActive,
      rows: dense ? 96 : 64,
      cols: dense ? 120 : 84,
      latDistribution: 'mercator',
    });
  }, [
    report,
    reg,
    cells.length,
    smoothField,
    activeLayer,
    clampedHour,
    valueMode,
    compareReport,
    compareAlignMode,
    isDeltaActive,
  ]);

  const smoothFieldDataUrl = useMemo(() => {
    if (!mercatorScalarField || typeof document === 'undefined') return null;
    try {
      const canvas = document.createElement('canvas');
      canvas.width = mercatorScalarField.cols;
      canvas.height = mercatorScalarField.rows;
      const ctx = canvas.getContext('2d');
      if (!ctx) return null;
      const img = ctx.createImageData(mercatorScalarField.cols, mercatorScalarField.rows);
      const data = img.data;
      const { rows, cols, values, mask } = mercatorScalarField;
      for (let py = 0; py < rows; py++) {
        // Canvas row 0 is North (top), scalar field row 0 is South
        const srcRow = rows - 1 - py;
        for (let px = 0; px < cols; px++) {
          const srcIdx = srcRow * cols + px;
          const dstIdx = (py * cols + px) * 4;
          if (!mask[srcIdx]) {
            data[dstIdx + 3] = 0;
            continue;
          }
          const [r, g, b, a] = continuousLayerRgba(
            activeLayer,
            values[srcIdx],
            valueMode,
            isDeltaActive,
          );
          data[dstIdx] = r;
          data[dstIdx + 1] = g;
          data[dstIdx + 2] = b;
          data[dstIdx + 3] = a;
        }
      }
      ctx.putImageData(img, 0, 0);
      return canvas.toDataURL();
    } catch {
      return null;
    }
  }, [mercatorScalarField, activeLayer, valueMode, isDeltaActive]);

  const isoContours = useMemo(() => {
    if (!report || !reg || cells.length < 2 || !showContours) return [];
    const dense = cells.length > 80;
    const field = buildRegionalScalarField({
      report,
      layer: activeLayer,
      hourIdx: clampedHour,
      valueMode,
      compareReport,
      compareAlignMode,
      isDelta: isDeltaActive,
      rows: dense ? 54 : 36,
      cols: dense ? 68 : 48,
      latDistribution: 'linear',
    });
    if (!field) return [];
    return extractIsoContours(field, activeLayer, valueMode, isDeltaActive);
  }, [
    report,
    reg,
    cells.length,
    showContours,
    activeLayer,
    clampedHour,
    valueMode,
    compareReport,
    compareAlignMode,
    isDeltaActive,
  ]);

  const smoothRasterActive = Boolean(smoothField && mercatorScalarField && smoothFieldDataUrl);

  return (
    <div
      ref={containerRef}
      className={`wf-map-stage ${transectMode ? 'is-transect-mode' : ''}`}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onWheel={handleWheel}
      onClick={handleCanvasClick}
      data-testid="forecast-map-canvas"
    >
      {/* Online Slippy Map Tile Underlay (when basemap !== 'vector') */}
      {basemap !== 'vector' && (
        <div className="wf-map-tiles" aria-hidden="true">
          {tileImages.map((t) => (
            <img
              key={t.key}
              src={t.url}
              alt=""
              draggable={false}
              style={{
                left: t.left,
                top: t.top,
                width: t.sizePx,
                height: t.sizePx,
              }}
              onError={(ev) => {
                ev.currentTarget.style.display = 'none';
              }}
            />
          ))}
        </div>
      )}

      {/* Synchronized Mercator SVG Layer: Vector coastlines, rivers, cells, D8 flow, boundaries & markers */}
      <svg
        className="wf-map-svg"
        viewBox={`0 0 ${size.width} ${size.height}`}
        width={size.width}
        height={size.height}
      >
        <defs>
          <marker
            id="wf-flow-arrow"
            viewBox="0 0 8 8"
            refX="6"
            refY="4"
            markerWidth="5"
            markerHeight="5"
            orient="auto-start-reverse"
          >
            <path d="M0,1 L7,4 L0,7 z" fill="#38bdf8" />
          </marker>
          <marker
            id="wf-flow-arrow-hi"
            viewBox="0 0 8 8"
            refX="6"
            refY="4"
            markerWidth="6"
            markerHeight="6"
            orient="auto-start-reverse"
          >
            <path d="M0,1 L7,4 L0,7 z" fill="#fbbf24" />
          </marker>
          {repPolyPoints && (
            <clipPath id="wf-watershed-clip">
              <polygon points={repPolyPoints} />
            </clipPath>
          )}
        </defs>

        {/* Bundled Local HD Geographic Raster Basemaps (warped to Mercator, zero external tile dependency) */}
        {basemap === 'vector' && (
          <g pointerEvents="none">
            {renderWarpedRaster(
              'hd-global',
              theme === 'light' ? 'assets/map-global-light.webp' : 'assets/map-global-dark.webp',
              { lonMin: -180, lonMax: 180, latMin: -65, latMax: 85 },
              size,
              project,
              0.92,
            )}
            {renderWarpedRaster(
              'hd-east-asia',
              theme === 'light'
                ? 'assets/map-east-asia-light.webp'
                : 'assets/map-east-asia-dark.webp',
              { lonMin: 70, lonMax: 140, latMin: 2, latMax: 55 },
              size,
              project,
              1,
            )}
          </g>
        )}

        {/* Lat/Lon Graticule */}
        {graticuleTicks.lats.map((lat) => {
          const [, y] = project(lat, 0);
          if (y < -20 || y > size.height + 20) return null;
          return (
            <g key={`glat-${lat}`}>
              <line x1={0} y1={y} x2={size.width} y2={y} className="wf-graticule" />
              <text x={8} y={y - 3} className="wf-graticule-label">
                {lat >= 0 ? `${lat}°N` : `${-lat}°S`}
              </text>
            </g>
          );
        })}
        {graticuleTicks.lons.map((lon) => {
          const [x] = project(0, lon);
          if (x < -20 || x > size.width + 20) return null;
          return (
            <g key={`glon-${lon}`}>
              <line x1={x} y1={0} x2={x} y2={size.height} className="wf-graticule" />
              <text x={x + 4} y={Math.max(24, size.height - 104)} className="wf-graticule-label">
                {lon >= 0 ? `${lon}°E` : `${-lon}°W`}
              </text>
            </g>
          );
        })}

        {/* Built-in Offline Vector Basemap (or faint vector reference on online tiles) */}
        <g opacity={basemap === 'vector' ? 0.55 : 0.28}>
          {OFFLINE_COASTLINES.map((ring, idx) => (
            <polygon
              key={`coast-${idx}`}
              points={ring.map(([la, lo]) => project(la, lo).join(',')).join(' ')}
              className="wf-vector-land"
            />
          ))}
          {OFFLINE_RIVERS.map((rv) => (
            <polyline
              key={rv.name}
              points={rv.pts.map(([la, lo]) => project(la, lo).join(',')).join(' ')}
              className="wf-vector-river"
            />
          ))}
          {PROVINCE_BORDERS.map((border, bIdx) => (
            <polyline
              key={`pborder-${bIdx}`}
              points={border.map(([la, lo]) => project(la, lo).join(',')).join(' ')}
              className="wf-vector-border"
            />
          ))}
        </g>

        {/* Subtle Geographic Reference Cities with Screen-Space Collision Culling */}
        <g
          pointerEvents="none"
          opacity={basemap === 'vector' ? 0.9 : 0.76}
          data-testid="map-ref-cities"
        >
          {(() => {
            const placed: { x: number; y: number }[] = [];
            return REFERENCE_CITIES.map((city) => {
              if (city.tier === 2 && viewport.zoom < 5.0) return null;
              const [cx, cy] = project(city.lat, city.lon);
              if (cx < 14 || cx > size.width - 28 || cy < 14 || cy > size.height - 20) return null;
              if (placed.some((p) => Math.abs(p.x - cx) < 42 && Math.abs(p.y - cy) < 15)) {
                return null;
              }
              placed.push({ x: cx, y: cy });
              return (
                <g key={city.nameEn} transform={`translate(${cx}, ${cy})`}>
                  <circle
                    r={city.tier === 1 ? 2.6 : 1.9}
                    fill={city.tier === 1 ? '#e2e8f0' : '#94a3b8'}
                    stroke="rgba(2, 6, 23, 0.85)"
                    strokeWidth={1}
                  />
                  <text
                    x={5}
                    y={3}
                    fontSize={city.tier === 1 ? 10.5 : 9.5}
                    fontWeight={city.tier === 1 ? 700 : 500}
                    fill={theme === 'light' ? '#1e293b' : '#e2e8f0'}
                    stroke={theme === 'light' ? 'rgba(248, 250, 252, 0.9)' : 'rgba(2, 6, 23, 0.88)'}
                    strokeWidth={2.6}
                    style={{ paintOrder: 'stroke' }}
                  >
                    {en ? city.nameEn : city.nameZh}
                  </text>
                </g>
              );
            });
          })()}
        </g>

        {/* Draft Target Geometry Preview */}
        {!report &&
          config.spatialMode === 'bbox' &&
          (() => {
            const [x1, y1] = project(domainTarget.north, domainTarget.west);
            const [x2, y2] = project(domainTarget.south, domainTarget.east);
            return (
              <rect
                x={Math.min(x1, x2)}
                y={Math.min(y1, y2)}
                width={Math.max(8, Math.abs(x2 - x1))}
                height={Math.max(8, Math.abs(y2 - y1))}
                className="wf-draft-bbox"
              />
            );
          })()}
        {!report && draftPolyPoints && (
          <polygon points={draftPolyPoints} className="wf-draft-poly" />
        )}
        {!report &&
          config.spatialMode === 'point' &&
          (() => {
            const [px, py] = project(domainTarget.centerLat, domainTarget.centerLon);
            return (
              <g transform={`translate(${px}, ${py})`}>
                <circle r={11} className="wf-point-halo" />
                <circle r={5.5} className="wf-point-core" />
              </g>
            );
          })()}

        {/* Smooth Bilinear Continuous Scalar Field Overlay */}
        {smoothRasterActive &&
          mercatorScalarField &&
          smoothFieldDataUrl &&
          (() => {
            const [xWest, yNorth] = project(mercatorScalarField.north, mercatorScalarField.west);
            const [xEast, ySouth] = project(mercatorScalarField.south, mercatorScalarField.east);
            return (
              <image
                data-testid="map-smooth-heatmap"
                href={smoothFieldDataUrl}
                x={Math.min(xWest, xEast)}
                y={Math.min(yNorth, ySouth)}
                width={Math.max(1, Math.abs(xEast - xWest))}
                height={Math.max(1, Math.abs(ySouth - yNorth))}
                preserveAspectRatio="none"
                opacity={0.84}
                clipPath={repPolyPoints ? 'url(#wf-watershed-clip)' : undefined}
                pointerEvents="none"
              />
            );
          })()}

        {/* Simulated Regional Active Cells Choropleth & Interactive Hit-Targets */}
        {reg &&
          cells.map((cell) => {
            const half = Math.max(0.02, reg.step_deg * 0.5);
            const [x1, y1] = project(cell.lat + half, cell.lon - half);
            const [x2, y2] = project(cell.lat - half, cell.lon + half);
            const rx = Math.min(x1, x2);
            const ry = Math.min(y1, y2);
            const rw = Math.max(6, Math.abs(x2 - x1));
            const rh = Math.max(6, Math.abs(y2 - y1));
            const key = cellKey(cell);
            const isSelected = key === selectedCellKey;
            const isHovered = Boolean(hoveredCell && cellKey(hoveredCell) === key);
            const isUpstream = Boolean(topology?.upstreamCellKeys.has(key));
            const isDownstream = downstreamCellKeys.has(key);
            const val = regionalCellValueAtHour(
              cell,
              activeLayer,
              clampedHour,
              valueMode,
              report ?? undefined,
            );
            const cmp =
              isDeltaActive && report && compareReport
                ? computeCellComparisonDelta(
                    cell,
                    report,
                    compareReport,
                    activeLayer,
                    clampedHour,
                    valueMode,
                    compareAlignMode,
                  )
                : null;
            const fill = cmp
              ? deltaColorScale(activeLayer, cmp.delta, valueMode)
              : layerColorScale(activeLayer, val, valueMode);
            const cellText = cmp
              ? formatSignedDelta(activeLayer, cmp.delta)
              : formatLayerValue(activeLayer, val);

            return (
              <g
                key={key}
                data-testid={`map-cell-${cell.iy}-${cell.ix}`}
                style={{ cursor: transectMode || exposurePinMode ? 'crosshair' : 'pointer' }}
                onMouseEnter={() => setHoveredCell(cell)}
                onMouseLeave={() =>
                  setHoveredCell((cur) => (cur && cellKey(cur) === key ? null : cur))
                }
                onClick={(ev) => {
                  ev.stopPropagation();
                  if (dragStateRef.current?.moved) return;
                  if (exposurePinMode && onPickExposureLocation) {
                    const rect = containerRef.current?.getBoundingClientRect();
                    if (rect) {
                      const gPt = unproject(ev.clientX - rect.left, ev.clientY - rect.top);
                      onPickExposureLocation({
                        lat: Number(gPt.lat.toFixed(4)),
                        lon: Number(gPt.lon.toFixed(4)),
                      });
                    } else {
                      onPickExposureLocation({
                        lat: Number(cell.lat.toFixed(4)),
                        lon: Number(cell.lon.toFixed(4)),
                      });
                    }
                    return;
                  }
                  if (transectMode && onPickTransectPoint) {
                    const rect = containerRef.current?.getBoundingClientRect();
                    if (rect) {
                      const gPt = unproject(ev.clientX - rect.left, ev.clientY - rect.top);
                      onPickTransectPoint({
                        lat: Number(gPt.lat.toFixed(4)),
                        lon: Number(gPt.lon.toFixed(4)),
                      });
                    } else {
                      onPickTransectPoint({
                        lat: Number(cell.lat.toFixed(4)),
                        lon: Number(cell.lon.toFixed(4)),
                      });
                    }
                    return;
                  }
                  onSelectCell(cell);
                }}
              >
                <rect
                  x={rx + 0.6}
                  y={ry + 0.6}
                  width={Math.max(4, rw - 1.2)}
                  height={Math.max(4, rh - 1.2)}
                  rx={3}
                  fill={fill}
                  fillOpacity={
                    smoothRasterActive ? (isSelected ? 0.24 : 0.015) : isSelected ? 0.92 : 0.78
                  }
                  stroke={
                    isSelected
                      ? '#ffffff'
                      : isDownstream
                        ? '#fbbf24'
                        : isUpstream
                          ? '#38bdf8'
                          : smoothRasterActive
                            ? cells.length > 100
                              ? 'rgba(148, 163, 184, 0.09)'
                              : 'rgba(148, 163, 184, 0.22)'
                            : 'rgba(15, 23, 42, 0.55)'
                  }
                  strokeWidth={
                    isSelected
                      ? 2.6
                      : isUpstream || isDownstream
                        ? 1.8
                        : smoothRasterActive && cells.length > 100
                          ? 0.45
                          : 0.8
                  }
                />
                {rw >= 34 &&
                  rh >= 24 &&
                  (!smoothRasterActive || !showContours || isSelected || isHovered) && (
                    <text
                      x={rx + rw / 2}
                      y={ry + rh / 2 + 4}
                      textAnchor="middle"
                      className="wf-cell-num"
                      pointerEvents="none"
                    >
                      {cellText}
                    </text>
                  )}
              </g>
            );
          })}

        {/* Marching Squares Iso-Contours Overlay */}
        {showContours && isoContours.length > 0 && (
          <g
            className="wf-iso-contours"
            data-testid="map-iso-contours"
            clipPath={repPolyPoints ? 'url(#wf-watershed-clip)' : undefined}
            pointerEvents="none"
          >
            {isoContours.map((cnt) => (
              <g key={`contour-${cnt.level}`}>
                {cnt.polylines.map((line, pIdx) => (
                  <polyline
                    key={`cl-${cnt.level}-${pIdx}`}
                    points={line.map(([la, lo]) => project(la, lo).join(',')).join(' ')}
                    fill="none"
                    stroke={
                      cnt.isZero
                        ? '#f8fafc'
                        : cnt.isCritical
                          ? '#fb7185'
                          : 'rgba(241, 245, 249, 0.78)'
                    }
                    strokeWidth={cnt.isZero || cnt.isCritical ? 1.7 : 1.15}
                    strokeDasharray={cnt.isZero ? '5 3' : undefined}
                    strokeLinejoin="round"
                    strokeLinecap="round"
                  />
                ))}
                {cnt.labelPoint &&
                  (() => {
                    const [lx, ly] = project(cnt.labelPoint[0], cnt.labelPoint[1]);
                    return (
                      <text
                        x={lx}
                        y={ly - 3}
                        textAnchor="middle"
                        className={`wf-contour-label ${cnt.isCritical ? 'is-critical' : ''}`}
                      >
                        {cnt.label}
                      </text>
                    );
                  })()}
              </g>
            ))}
          </g>
        )}

        {/* Reported Watershed Boundary */}
        {repPolyPoints && <polygon points={repPolyPoints} className="wf-report-poly" />}

        {/* CoLM GridRiverLakeFlow Channel Network Overlay */}
        {flowEdges.map((edge, idx) => {
          const [x1, y1] = project(edge.from.lat, edge.from.lon);
          const [x2, y2] = project(edge.to.lat, edge.to.lon);
          const mx = x1 + (x2 - x1) * 0.76;
          const my = y1 + (y2 - y1) * 0.76;
          const fKey = cellKey(edge.from);
          const tKey = cellKey(edge.to);
          const edgeKey = `${fKey}->${tKey}`;
          const isPath = Boolean(
            topology &&
            (topology.upstreamEdgeKeys.has(edgeKey) || topology.downstreamEdgeKeys.has(edgeKey)),
          );
          const q = edge.from.routed_discharge_peak_m3s ?? 1;
          const strokeW = isPath ? 2.6 : Math.min(3.2, 1.0 + Math.log10(Math.max(1, q)) * 0.7);
          return (
            <line
              key={`edge-${idx}`}
              x1={x1}
              y1={y1}
              x2={mx}
              y2={my}
              stroke={isPath ? '#fbbf24' : 'rgba(125, 211, 252, 0.75)'}
              strokeWidth={strokeW}
              markerEnd={isPath ? 'url(#wf-flow-arrow-hi)' : 'url(#wf-flow-arrow)'}
              pointerEvents="none"
            />
          );
        })}

        {/* Catchment Multi-Outlet & Hotspot Markers */}
        {reg?.hydro_coupled && (reg.outlets?.length ?? 0) > 0 && (
          <g data-testid="map-outlet-pins" pointerEvents="none">
            {reg.outlets!.slice(0, 8).map((o) => {
              const [ox, oy] = project(o.lat, o.lon);
              if (ox < -20 || ox > size.width + 20 || oy < -20 || oy > size.height + 20) {
                return null;
              }
              const flooded = o.peak_flood_depth_m >= 0.3;
              return (
                <g key={`mo-${o.rank}-${o.iy}-${o.ix}`} transform={`translate(${ox}, ${oy})`}>
                  <circle
                    r={o.rank === 1 ? 8 : 6.2}
                    fill={flooded ? 'rgba(249, 115, 22, 0.28)' : 'rgba(14, 165, 233, 0.25)'}
                    stroke={flooded ? '#fb923c' : '#38bdf8'}
                    strokeWidth={o.rank === 1 ? 2.1 : 1.5}
                  />
                  <text x={9} y={3.5} className="wf-marker-tag wf-outlet-tag">
                    🌊 O{o.rank} {formatDischargeM3s(o.peak_discharge_m3s)} m³/s
                  </text>
                </g>
              );
            })}
          </g>
        )}
        {reg?.hydro_coupled &&
          !(reg.outlets && reg.outlets.length > 0) &&
          reg.outlet_lat != null &&
          reg.outlet_lon != null &&
          (() => {
            const [ox, oy] = project(reg.outlet_lat, reg.outlet_lon);
            return (
              <g transform={`translate(${ox}, ${oy})`} pointerEvents="none">
                <circle r={8} fill="rgba(14, 165, 233, 0.25)" stroke="#38bdf8" strokeWidth={2} />
                <text x={11} y={4} className="wf-marker-tag">
                  🌊 {en ? 'Outlet' : '出口'}
                </text>
              </g>
            );
          })()}
        {reg &&
          (() => {
            const [hx, hy] = project(reg.hotspot_lat, reg.hotspot_lon);
            return (
              <g transform={`translate(${hx}, ${hy})`} pointerEvents="none">
                <circle
                  r={6}
                  fill="none"
                  stroke="#f43f5e"
                  strokeWidth={1.8}
                  strokeDasharray="3 2"
                />
              </g>
            );
          })()}

        {/* Single-point simulated target marker */}
        {report &&
          !reg &&
          (() => {
            const [px, py] = project(report.latitude, report.longitude);
            return (
              <g
                transform={`translate(${px}, ${py})`}
                style={{ cursor: 'pointer' }}
                onClick={(ev) => {
                  ev.stopPropagation();
                  onSelectCell(null);
                }}
              >
                <circle r={13} className="wf-point-halo" />
                <circle r={6.5} className="wf-point-core" />
              </g>
            );
          })()}

        {/* Ad-hoc Spot Probe Marker (outside grid or exploring new point) */}
        {adhocPoint &&
          (() => {
            const [ax, ay] = project(adhocPoint.lat, adhocPoint.lon);
            return (
              <g transform={`translate(${ax}, ${ay})`} pointerEvents="none">
                <circle r={10} fill="rgba(251, 191, 36, 0.22)" stroke="#fbbf24" strokeWidth={1.8} />
                <circle r={4} fill="#fbbf24" />
              </g>
            );
          })()}

        {/* Interactive A -> B Spatial Transect Cross-Section Line */}
        {(transectDraftStart || transectEndpoints) && (
          <g className="wf-transect-layer" data-testid="map-transect-overlay" pointerEvents="none">
            {transectDraftStart &&
              !transectEndpoints &&
              (() => {
                const [ax, ay] = project(transectDraftStart.lat, transectDraftStart.lon);
                const previewPt = cursorCoords;
                const previewProj = previewPt ? project(previewPt.lat, previewPt.lon) : null;
                const liveKm = previewPt
                  ? haversineDistanceKm(
                      transectDraftStart.lat,
                      transectDraftStart.lon,
                      previewPt.lat,
                      previewPt.lon,
                    )
                  : 0;
                return (
                  <>
                    {previewProj && (
                      <>
                        <line
                          x1={ax}
                          y1={ay}
                          x2={previewProj[0]}
                          y2={previewProj[1]}
                          stroke="#facc15"
                          strokeWidth={2.2}
                          strokeDasharray="6 4"
                        />
                        <text
                          x={(ax + previewProj[0]) / 2}
                          y={(ay + previewProj[1]) / 2 - 8}
                          textAnchor="middle"
                          className="wf-contour-label is-transect"
                        >
                          {liveKm.toFixed(1)} km
                        </text>
                      </>
                    )}
                    <g transform={`translate(${ax}, ${ay})`}>
                      <circle r={9} fill="#22c55e" stroke="#0f172a" strokeWidth={2} />
                      <text y={3.5} textAnchor="middle" className="wf-transect-pin-text">
                        A
                      </text>
                    </g>
                  </>
                );
              })()}
            {transectEndpoints &&
              (() => {
                const [ptA, ptB] = transectEndpoints;
                const [ax, ay] = project(ptA.lat, ptA.lon);
                const [bx, by] = project(ptB.lat, ptB.lon);
                const distKm = haversineDistanceKm(ptA.lat, ptA.lon, ptB.lat, ptB.lon);
                return (
                  <>
                    <line
                      x1={ax}
                      y1={ay}
                      x2={bx}
                      y2={by}
                      stroke="rgba(15, 23, 42, 0.8)"
                      strokeWidth={5.2}
                      strokeLinecap="round"
                    />
                    <line
                      x1={ax}
                      y1={ay}
                      x2={bx}
                      y2={by}
                      stroke="#facc15"
                      strokeWidth={2.6}
                      strokeLinecap="round"
                    />
                    {[0.25, 0.5, 0.75].map((f) => {
                      const tx = ax + (bx - ax) * f;
                      const ty = ay + (by - ay) * f;
                      return (
                        <circle
                          key={f}
                          cx={tx}
                          cy={ty}
                          r={2.5}
                          fill="#fef08a"
                          stroke="#0f172a"
                          strokeWidth={1}
                        />
                      );
                    })}
                    <text
                      x={(ax + bx) / 2}
                      y={(ay + by) / 2 - 9}
                      textAnchor="middle"
                      className="wf-contour-label is-transect"
                    >
                      A→B {distKm.toFixed(1)} km
                    </text>
                    <g transform={`translate(${ax}, ${ay})`}>
                      <circle r={9.5} fill="#22c55e" stroke="#ffffff" strokeWidth={1.8} />
                      <text y={3.5} textAnchor="middle" className="wf-transect-pin-text">
                        A
                      </text>
                    </g>
                    <g transform={`translate(${bx}, ${by})`}>
                      <circle r={9.5} fill="#f97316" stroke="#ffffff" strokeWidth={1.8} />
                      <text y={3.5} textAnchor="middle" className="wf-transect-pin-text">
                        B
                      </text>
                    </g>
                    {hoveredTransectStation &&
                      (() => {
                        const [hx, hy] = project(
                          hoveredTransectStation.lat,
                          hoveredTransectStation.lon,
                        );
                        return (
                          <g
                            transform={`translate(${hx}, ${hy})`}
                            data-testid="map-transect-hover-pin"
                          >
                            <circle
                              r={10}
                              fill="rgba(56, 189, 248, 0.25)"
                              stroke="#38bdf8"
                              strokeWidth={2}
                            />
                            <circle r={4} fill="#ffffff" stroke="#0f172a" strokeWidth={1.4} />
                          </g>
                        );
                      })()}
                  </>
                );
              })()}
          </g>
        )}

        {/* Exposed Assets / Critical Targets Marker Layer */}
        {exposures.length > 0 && (
          <g
            className="wf-exposure-layer"
            data-testid="map-exposure-pins"
            pointerEvents={exposurePinMode || transectMode ? 'none' : undefined}
          >
            {exposures.map((item) => {
              const [ex, ey] = project(item.exposure.lat, item.exposure.lon);
              if (ex < -30 || ex > size.width + 30 || ey < -30 || ey > size.height + 30) {
                return null;
              }
              const meta = exposureCategoryMeta(item.exposure.category, en);
              const isSelected = item.exposure.id === selectedExposureId;
              const toneColor =
                item.peakLevel === 'danger'
                  ? '#ef4444'
                  : item.peakLevel === 'warning'
                    ? '#f97316'
                    : item.peakLevel === 'watch'
                      ? '#38bdf8'
                      : '#22c55e';
              const leadReach =
                item.firstDangerLeadH ?? item.firstWarningLeadH ?? item.firstWatchLeadH;
              const shortTitle =
                item.exposure.name.length > 9
                  ? `${item.exposure.name.slice(0, 8)}…`
                  : item.exposure.name;
              return (
                <g
                  key={item.exposure.id}
                  transform={`translate(${ex.toFixed(1)}, ${ey.toFixed(1)})`}
                  className={`wf-exposure-pin ${isSelected ? 'is-selected' : ''} is-${item.peakLevel}`}
                  data-testid={`map-exposure-pin-${item.exposure.id}`}
                  style={{ cursor: 'pointer' }}
                  onClick={(ev) => {
                    ev.stopPropagation();
                    onSelectExposure?.(item.exposure.id);
                    if (item.nearestCell) {
                      onSelectCell(item.nearestCell);
                    }
                  }}
                >
                  {isSelected && (
                    <circle
                      r={18}
                      fill="none"
                      stroke="#fbbf24"
                      strokeWidth={2}
                      strokeDasharray="3 2"
                    />
                  )}
                  <path
                    d="M0,-13 L11,-2 L0,11 L-11,-2 Z"
                    fill={toneColor}
                    stroke="#ffffff"
                    strokeWidth={1.6}
                  />
                  <text
                    y={1}
                    textAnchor="middle"
                    dominantBaseline="middle"
                    fontSize={10}
                    style={{ pointerEvents: 'none' }}
                  >
                    {meta.icon}
                  </text>
                  <g transform="translate(0, 21)" style={{ pointerEvents: 'none' }}>
                    <rect
                      x={-48}
                      y={-9}
                      width={96}
                      height={16}
                      rx={4}
                      fill={theme === 'light' ? 'rgba(255,255,255,0.92)' : 'rgba(15, 23, 42, 0.88)'}
                      stroke={toneColor}
                      strokeWidth={0.9}
                    />
                    <text
                      y={2}
                      textAnchor="middle"
                      fontSize={9.5}
                      fontWeight={700}
                      fill={theme === 'light' ? '#0f172a' : '#f8fafc'}
                    >
                      {leadReach != null ? `${shortTitle} T+${leadReach}h` : shortTitle}
                    </text>
                  </g>
                </g>
              );
            })}
          </g>
        )}
      </svg>

      {/* Dynamic 10m Wind Particle Streamlines Canvas Overlay */}
      <canvas
        ref={windCanvasRef}
        className="wf-wind-canvas"
        data-testid="wind-particle-canvas"
        width={size.width}
        height={size.height}
        style={{ display: showWindParticles ? 'block' : 'none' }}
        aria-hidden="true"
      />

      {/* Active Batch Comparison Banner */}
      {compareReport && report && (
        <div className="wf-compare-banner" data-map-control="true" data-testid="map-compare-banner">
          <span>
            ⚖ {en ? 'Comparing vs' : '对比基准'}:{' '}
            <strong>{compareLabel ?? compareReport.source_label}</strong>
          </span>
          <button
            type="button"
            className={`wf-pill-btn ${showDeltaChoropleth ? 'is-active' : ''}`}
            data-testid="toggle-delta-choropleth"
            onClick={() => setShowDeltaChoropleth((v) => !v)}
          >
            {showDeltaChoropleth
              ? en
                ? 'Δ Delta View'
                : 'Δ 差值色斑'
              : en
                ? 'Absolute View'
                : '当前绝对值'}
          </button>
          {onClearCompare && (
            <button
              type="button"
              className="wf-callout-close"
              aria-label={en ? 'Exit comparison' : '退出对比'}
              onClick={onClearCompare}
            >
              ×
            </button>
          )}
        </div>
      )}

      {/* Active Transect Cross-Section Mode Banner */}
      {(transectMode || transectEndpoints) && (
        <div
          className="wf-transect-banner"
          data-map-control="true"
          data-testid="map-transect-banner"
        >
          <span>
            📏{' '}
            {transectMode
              ? transectDraftStart
                ? en
                  ? 'Start A fixed — click map for endpoint B'
                  : '已固定起点 A，请点击地图选取终点 B'
                : en
                  ? 'Click map to set A → B transect endpoints'
                  : '剖面切割模式：请依次点击地图两点 A → B'
              : transectEndpoints
                ? `${en ? 'Transect A→B' : '空间剖面 A→B'} · ${haversineDistanceKm(
                    transectEndpoints[0].lat,
                    transectEndpoints[0].lon,
                    transectEndpoints[1].lat,
                    transectEndpoints[1].lon,
                  ).toFixed(1)} km`
                : ''}
          </span>
          {hasSmoothRegional && onApplyAutoTransect && (
            <button
              type="button"
              className="wf-pill-btn"
              data-testid="transect-auto-btn"
              onClick={onApplyAutoTransect}
            >
              {en ? '⚡ Auto Basin Line' : '⚡ 自动流域剖面'}
            </button>
          )}
          {onToggleTransectMode && !transectMode && (
            <button
              type="button"
              className="wf-pill-btn"
              data-testid="transect-redraw-btn"
              onClick={onToggleTransectMode}
            >
              {en ? 'Redraw A→B' : '重绘 A→B'}
            </button>
          )}
          {onClearTransect && (
            <button
              type="button"
              className="wf-callout-close"
              data-testid="transect-clear-btn"
              aria-label={en ? 'Clear transect' : '清除剖面'}
              onClick={onClearTransect}
            >
              ×
            </button>
          )}
        </div>
      )}

      {/* Active Exposure Pinning Banner */}
      {exposurePinMode && (
        <div
          className="wf-exposure-banner"
          data-map-control="true"
          data-testid="map-exposure-banner"
        >
          <span>
            📍{' '}
            {en
              ? 'Exposure Pinning Active — click anywhere on map to place a settlement / reservoir / bridge asset'
              : '承灾点标绘模式：请在地图上点击需要设防评估的村镇、水库或桥梁位置'}
          </span>
          {onToggleExposurePinMode && (
            <button
              type="button"
              className="wf-callout-close"
              aria-label={en ? 'Exit pin mode' : '退出标绘'}
              onClick={onToggleExposurePinMode}
            >
              ×
            </button>
          )}
        </div>
      )}

      {/* Active What-If Storm Sandbox Banner */}
      {sandboxSpec && isStormSandboxModified(sandboxSpec) && (
        <div className="wf-sandbox-banner" data-map-control="true" data-testid="map-sandbox-banner">
          <span>
            🧪{' '}
            {en
              ? `Storm Stress ×${sandboxSpec.precipMultiplier.toFixed(2)} · Soil ${sandboxSpec.antecedentSatOffsetPct >= 0 ? '+' : ''}${sandboxSpec.antecedentSatOffsetPct.toFixed(0)}% · Shift ${sandboxSpec.stormShiftHours >= 0 ? '+' : ''}${sandboxSpec.stormShiftHours}h`
              : `暴雨推演：雨强 ×${sandboxSpec.precipMultiplier.toFixed(2)} · 前期土壤 ${sandboxSpec.antecedentSatOffsetPct >= 0 ? '+' : ''}${sandboxSpec.antecedentSatOffsetPct.toFixed(0)}% · 时移 ${sandboxSpec.stormShiftHours >= 0 ? '+' : ''}${sandboxSpec.stormShiftHours}h`}
          </span>
          {onResetSandbox && (
            <button
              type="button"
              className="wf-pill-btn"
              data-testid="map-sandbox-reset-btn"
              onClick={onResetSandbox}
            >
              {en ? '↺ Reset 1.0×' : '↺ 还原原预报'}
            </button>
          )}
        </div>
      )}

      {/* Top-Right Basemap, Wind Toggle, Zoom & Cursor Controls */}
      <div className="wf-map-topright" data-map-control="true">
        <div className="wf-basemap-pills">
          {(
            [
              ['vector', en ? 'Built-in HD' : '内置高清'],
              ['dark', en ? 'Esri Dark' : '暗色瓦片'],
              ['terrain', en ? 'Esri Topo' : '地形瓦片'],
            ] as [BasemapKind, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              className={`wf-pill-btn ${basemap === id ? 'is-active' : ''}`}
              onClick={() => onBasemapChange(id)}
            >
              {label}
            </button>
          ))}
          <button
            type="button"
            data-testid="toggle-wind-particles"
            className={`wf-pill-btn ${showWindParticles ? 'is-active' : ''}`}
            onClick={() => setShowWindParticles((v) => !v)}
            title={en ? 'Toggle 10m wind streamlines' : '开关 10m 动态风场粒子流线'}
          >
            {en ? '💨 Wind Flow' : '💨 动态风场'}
          </button>
          {hasSmoothRegional && (
            <>
              <button
                type="button"
                data-testid="toggle-smooth-field"
                className={`wf-pill-btn ${smoothField ? 'is-active' : ''}`}
                onClick={() => setSmoothField((v) => !v)}
                title={en ? 'Toggle bilinear smooth heatmap' : '切换平滑连续热力场 / 离散格网'}
              >
                {en ? '🌈 Smooth' : '🌈 平滑热力'}
              </button>
              <button
                type="button"
                data-testid="toggle-iso-contours"
                className={`wf-pill-btn ${showContours ? 'is-active' : ''}`}
                onClick={() => setShowContours((v) => !v)}
                title={en ? 'Toggle Marching Squares iso-contours' : '开关等值线叠加'}
              >
                {en ? '〰 Contours' : '〰 等值线'}
              </button>
            </>
          )}
          {onToggleTransectMode && (
            <button
              type="button"
              data-testid="toggle-transect-tool"
              className={`wf-pill-btn ${transectMode || transectEndpoints ? 'is-active' : ''}`}
              onClick={onToggleTransectMode}
              title={en ? 'Draw A -> B spatial cross-section' : '地图 A→B 空间剖面切割'}
            >
              {en ? '📏 Transect' : '📏 剖面切割'}
            </button>
          )}
          {onToggleExposurePinMode && (
            <button
              type="button"
              data-testid="toggle-exposure-pin-mode"
              className={`wf-pill-btn ${exposurePinMode ? 'is-active' : ''}`}
              onClick={onToggleExposurePinMode}
              title={
                en
                  ? 'Drop exposed village / reservoir / bridge asset on map'
                  : '在地图上标绘村镇/水库/桥梁承灾点并自动计算风险到达时刻'
              }
            >
              {en ? '📍 Assets' : '📍 承灾点'}
            </button>
          )}
        </div>
        <div className="wf-zoom-stack">
          <button
            type="button"
            title={en ? 'Zoom in' : '放大'}
            onClick={() =>
              setViewport((v) => ({ ...v, zoom: Math.min(13, Number((v.zoom + 0.8).toFixed(2))) }))
            }
          >
            +
          </button>
          <button
            type="button"
            title={en ? 'Zoom out' : '缩小'}
            onClick={() =>
              setViewport((v) => ({ ...v, zoom: Math.max(2, Number((v.zoom - 0.8).toFixed(2))) }))
            }
          >
            −
          </button>
          <button
            type="button"
            title={en ? 'Fit domain' : '居中全览'}
            onClick={() => setViewport(computeFitView(domainTarget, size.width, size.height))}
          >
            ⌖
          </button>
        </div>
        <div className="wf-coord-chip">
          {cursorCoords
            ? `${cursorCoords.lat.toFixed(2)}°N, ${cursorCoords.lon.toFixed(2)}°E`
            : `${viewport.centerLat.toFixed(2)}°N, ${viewport.centerLon.toFixed(2)}°E`}
          {hoveredCell &&
            ` · ${formatLayerValue(activeLayer, regionalCellValueAtHour(hoveredCell, activeLayer, clampedHour, valueMode, report ?? undefined))} ${activeLayerMeta.shortUnit}`}
        </div>
      </div>

      {/* Floating Legend Box */}
      <div className="wf-map-legend" data-map-control="true">
        <div className="wf-legend-title">
          {en ? activeLayerMeta.labelEn : activeLayerMeta.labelZh}
          {isDeltaActive ? ' Δ' : ''}{' '}
          {activeLayerMeta.unit && <span>({activeLayerMeta.unit})</span>}
        </div>
        <div className="wf-legend-stops">
          {legendStops.map((st, idx) => (
            <span key={idx} className="wf-legend-stop">
              <i style={{ background: st.color }} />
              {st.label}
            </span>
          ))}
        </div>
      </div>

      {/* Windy-Style Spot Callout Flag above Clicked Grid Cell */}
      {calloutTarget && !exposurePinMode && !transectMode && (
        <div
          className="wf-spot-callout"
          data-map-control="true"
          data-testid="windy-spot-callout"
          style={{
            left: Math.max(16, Math.min(size.width - 260, calloutTarget.x - 115)),
            top: Math.max(14, Math.min(size.height - 150, calloutTarget.y - 118)),
          }}
        >
          <div className="wf-callout-head">
            <span className={`wf-risk-dot is-${calloutTarget.riskLevel}`} />
            <span className="wf-callout-title">{calloutTarget.title}</span>
            {calloutTarget.kind === 'cell' && (
              <button
                type="button"
                className="wf-callout-close"
                aria-label={en ? 'Close spot callout' : '关闭点位浮标'}
                onClick={() => onSelectCell(null)}
              >
                ×
              </button>
            )}
          </div>
          <div className="wf-callout-main">
            <strong>{calloutTarget.mainVal}</strong>
            {calloutTarget.deltaText && (
              <span className="wf-callout-delta" data-testid="callout-delta">
                Δ {calloutTarget.deltaText}
              </span>
            )}
            <span className="wf-callout-badge">{severityLabel(calloutTarget.riskLevel, en)}</span>
            {calloutTarget.elev != null && (
              <span className="wf-callout-meta">{calloutTarget.elev.toFixed(0)}m</span>
            )}
          </div>
          <div className="wf-callout-metrics">
            <span>P: {calloutTarget.precip.toFixed(1)}mm</span>
            <span>R: {calloutTarget.runoff?.toFixed(2) ?? '—'}mm/h</span>
            <span>Sat: {calloutTarget.sat?.toFixed(0) ?? '—'}%</span>
            {hasHydro && (
              <span>
                Q:{' '}
                {calloutTarget.discharge == null
                  ? '—'
                  : formatDischargeM3s(calloutTarget.discharge)}
                m³/s
              </span>
            )}
            {hasHydro && <span>FoS: {calloutTarget.fos?.toFixed(2) ?? '—'}</span>}
          </div>
        </div>
      )}

      {/* Ad-hoc Point Probe Card (when user clicks outside simulated grid or anywhere before running) */}
      {adhocPoint && onLaunchPointAt && (
        <div className="wf-adhoc-banner" data-map-control="true" data-testid="adhoc-probe-card">
          <span>
            📍 {en ? 'Selected Spot' : '探测坐标'}: {adhocPoint.lat.toFixed(3)}°N,{' '}
            {adhocPoint.lon.toFixed(3)}°E
          </span>
          <button
            type="button"
            className="wf-adhoc-launch"
            onClick={() => onLaunchPointAt(adhocPoint.lat, adhocPoint.lon)}
          >
            ⚡ {en ? 'Simulate Spot Now' : '立即单点模拟该坐标'}
          </button>
        </div>
      )}

      {/* Floating Bottom Windy TimeScrubber & Layer Bar */}
      <div className="wf-bottom-controls" data-map-control="true">
        {report && totalHours > 0 && (
          <div className="wf-time-scrubber" data-testid="windy-time-scrubber">
            <button
              type="button"
              className="wf-play-btn"
              onClick={onTogglePlay}
              aria-label={playing ? (en ? 'Pause' : '暂停') : en ? 'Play' : '播放'}
            >
              {playing ? '⏸' : '▶'}
            </button>
            <div className="wf-step-btns">
              <button type="button" onClick={() => onHourChange(Math.max(0, clampedHour - 3))}>
                -3h
              </button>
              <button type="button" onClick={() => onHourChange(Math.max(0, clampedHour - 1))}>
                -1h
              </button>
              <button type="button" onClick={() => onHourChange(t0Index)} className="is-t0">
                T0
              </button>
              <button
                type="button"
                onClick={() => onHourChange(Math.min(totalHours - 1, clampedHour + 1))}
              >
                +1h
              </button>
              <button
                type="button"
                onClick={() => onHourChange(Math.min(totalHours - 1, clampedHour + 3))}
              >
                +3h
              </button>
            </div>
            <input
              type="range"
              min={0}
              max={Math.max(0, totalHours - 1)}
              value={clampedHour}
              onChange={(ev) => onHourChange(Number(ev.currentTarget.value))}
              aria-label={en ? 'Forecast timeline scrubber' : '预报时间轴滑块'}
              className="wf-time-slider"
            />
            <div className="wf-time-readout" data-testid="scrubber-time-readout">
              <strong>{activeTimeIso.replace('T', ' ').slice(0, 16)}</strong>
              <span>
                {clampedHour < t0Index
                  ? `${en ? 'Past' : '实况'} T${clampedHour - t0Index}h`
                  : clampedHour === t0Index
                    ? 'T0'
                    : `+${clampedHour - t0Index}h`}
              </span>
            </div>
          </div>
        )}

        <div className="wf-layer-bar">
          <div className="wf-layer-pills">
            {visibleLayers.map((opt) => (
              <button
                key={opt.id}
                type="button"
                data-testid={`layer-pill-${opt.id}`}
                className={`wf-layer-pill ${activeLayer === opt.id ? 'is-active' : ''}`}
                onClick={() => onLayerChange(opt.id)}
              >
                {en ? opt.labelEn : opt.labelZh}
              </button>
            ))}
          </div>
          {reg && (
            <div className="wf-mode-switch">
              <button
                type="button"
                className={valueMode === 'instant' ? 'is-active' : ''}
                onClick={() => onValueModeChange('instant')}
              >
                {en ? 'Hourly' : '逐时'}
              </button>
              <button
                type="button"
                className={valueMode === 'peak' ? 'is-active' : ''}
                onClick={() => onValueModeChange('peak')}
              >
                {en ? 'Peak' : '极值'}
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
