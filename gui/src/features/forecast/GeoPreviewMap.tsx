import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type PointerEvent,
} from 'react';
import { Button } from '../../components/ui';
import {
  SITE_PRESETS,
  computeRegionalGridAxes,
  formatRegionalCellMetricText,
  regionalCellBgColor,
  regionalCellMetricValue,
  regionalFlowEdges,
  traceCellHydroTopology,
  type RegionalCellSummary,
  type RegionalMetricKey,
  type RiskLevel,
  type SpatialMode,
} from './forecast-model';

const RISK_FILL: Record<RiskLevel, string> = {
  normal: '#16a34a',
  watch: '#0284c7',
  warning: '#ea580c',
  danger: '#dc2626',
};

type MapViewport = {
  id: 'east-asia' | 'global';
  lonMin: number;
  lonMax: number;
  latMin: number;
  latMax: number;
  lonStep: number;
  latStep: number;
  plotH: number;
};

const BASE_VIEWPORTS: Record<'east-asia' | 'global', MapViewport> = {
  // 70° x 53° = 1.32075:1 exact PlateCarree aspect ratio -> PLOT_W 544 x PLOT_H 412
  // Covers complete PRC territory from 53.5°N down to Zengmu Ansha & SCS 10-dash line (2°N..55°N)
  'east-asia': {
    id: 'east-asia',
    lonMin: 70,
    lonMax: 140,
    latMin: 2,
    latMax: 55,
    lonStep: 10,
    latStep: 10,
    plotH: 412,
  },
  // 360° x 150° = 2.40:1 exact PlateCarree aspect ratio -> PLOT_W 544 x PLOT_H 227
  global: {
    id: 'global',
    lonMin: -180,
    lonMax: 180,
    latMin: -65,
    latMax: 85,
    lonStep: 60,
    latStep: 30,
    plotH: 227,
  },
};

const REFERENCE_CITIES: { nameZh: string; nameEn: string; lon: number; lat: number }[] = [
  { nameZh: '北京', nameEn: 'Beijing', lon: 116.4, lat: 39.9 },
  { nameZh: '上海', nameEn: 'Shanghai', lon: 121.5, lat: 31.2 },
  { nameZh: '成都', nameEn: 'Chengdu', lon: 104.1, lat: 30.6 },
  { nameZh: '拉萨', nameEn: 'Lhasa', lon: 91.1, lat: 29.6 },
  { nameZh: '广州', nameEn: 'Guangzhou', lon: 113.3, lat: 23.1 },
  { nameZh: '乌鲁木齐', nameEn: 'Urumqi', lon: 87.6, lat: 43.8 },
];

const SVG_W = 594;
const PAD_L = 38;
const PAD_R = 12;
const PAD_T = 12;
const PAD_B = 24;
const PLOT_W = SVG_W - PAD_L - PAD_R; // 544
const MIN_ZOOM = 1;
const MAX_ZOOM = 24;

type ActiveBounds = {
  lonMin: number;
  lonMax: number;
  latMin: number;
  latMax: number;
};

type CameraState = {
  view: 'east-asia' | 'global';
  zoom: number;
  centerLon: number;
  centerLat: number;
};

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function defaultCamera(base: MapViewport): CameraState {
  return {
    view: base.id,
    zoom: 1,
    centerLon: (base.lonMin + base.lonMax) / 2,
    centerLat: (base.latMin + base.latMax) / 2,
  };
}

function clampCamera(base: MapViewport, cam: CameraState): CameraState & { bounds: ActiveBounds } {
  const zoom = clamp(Number.isFinite(cam.zoom) ? cam.zoom : 1, MIN_ZOOM, MAX_ZOOM);
  const fullLonSpan = base.lonMax - base.lonMin;
  const fullLatSpan = base.latMax - base.latMin;

  if (zoom <= 1.0001) {
    return {
      view: base.id,
      zoom: 1,
      centerLon: (base.lonMin + base.lonMax) / 2,
      centerLat: (base.latMin + base.latMax) / 2,
      bounds: {
        lonMin: base.lonMin,
        lonMax: base.lonMax,
        latMin: base.latMin,
        latMax: base.latMax,
      },
    };
  }

  const halfLon = fullLonSpan / (2 * zoom);
  const halfLat = fullLatSpan / (2 * zoom);
  const rawLon = Number.isFinite(cam.centerLon) ? cam.centerLon : (base.lonMin + base.lonMax) / 2;
  const rawLat = Number.isFinite(cam.centerLat) ? cam.centerLat : (base.latMin + base.latMax) / 2;
  const centerLon = clamp(rawLon, base.lonMin + halfLon, base.lonMax - halfLon);
  const centerLat = clamp(rawLat, base.latMin + halfLat, base.latMax - halfLat);

  return {
    view: base.id,
    zoom,
    centerLon,
    centerLat,
    bounds: {
      lonMin: centerLon - halfLon,
      lonMax: centerLon + halfLon,
      latMin: centerLat - halfLat,
      latMax: centerLat + halfLat,
    },
  };
}

function zoomToSlider(zoom: number): number {
  return Math.round((Math.log(clamp(zoom, MIN_ZOOM, MAX_ZOOM)) / Math.log(MAX_ZOOM)) * 100);
}

function sliderToZoom(val: number): number {
  const ratio = clamp(val / 100, 0, 1);
  return Math.exp(ratio * Math.log(MAX_ZOOM));
}

function project(lon: number, lat: number, bounds: ActiveBounds, plotH: number): [number, number] {
  const x = PAD_L + ((lon - bounds.lonMin) / (bounds.lonMax - bounds.lonMin)) * PLOT_W;
  const y = PAD_T + ((bounds.latMax - lat) / (bounds.latMax - bounds.latMin)) * plotH;
  return [x, y];
}

function pickGridStep(span: number, baseStep: number): number {
  const candidates = [60, 30, 20, 10, 5, 2, 1, 0.5, 0.25];
  for (const step of candidates) {
    if (step > baseStep) continue;
    const count = span / step;
    if (count >= 3.2 && count <= 8.5) return step;
  }
  return span <= 2.2 ? 0.25 : span <= 4.5 ? 0.5 : span <= 9 ? 1 : baseStep;
}

function makeTicks(min: number, max: number, step: number): number[] {
  const start = Math.ceil(min / step) * step;
  const out: number[] = [];
  for (let v = start; v <= max + 1e-6; v += step) {
    out.push(Number(v.toFixed(3)));
  }
  return out;
}

function formatDeg(v: number, pos: string, neg: string): string {
  if (Math.abs(v) < 1e-6) return '0°';
  const mag = Number(Math.abs(v).toFixed(2));
  return `${mag}°${v > 0 ? pos : neg}`;
}

function snapIfsCell(deg: number): number {
  return Math.round(deg * 4) / 4;
}

function fitBboxCamera(
  vp: MapViewport,
  bbox: [number, number, number, number],
  minZoom: number,
  maxZoom: number,
): CameraState {
  const spanLon = Math.max(0.4, (bbox[3] - bbox[1]) * 3.0);
  const spanLat = Math.max(0.4, (bbox[2] - bbox[0]) * 3.0);
  const fitZoom = clamp(
    Math.min((vp.lonMax - vp.lonMin) / spanLon, (vp.latMax - vp.latMin) / spanLat),
    minZoom,
    maxZoom,
  );
  return {
    view: vp.id,
    zoom: Number(fitZoom.toFixed(1)),
    centerLon: 0.5 * (bbox[1] + bbox[3]),
    centerLat: 0.5 * (bbox[0] + bbox[2]),
  };
}

function isValidBbox(
  bbox?: [number, number, number, number] | null,
): bbox is [number, number, number, number] {
  return Boolean(
    bbox &&
    bbox.length === 4 &&
    bbox.every(Number.isFinite) &&
    bbox[2] > bbox[0] &&
    bbox[3] > bbox[1],
  );
}

/**
 * High-resolution Natural Earth shaded-relief & river-basin GIS locator map
 * with exact PlateCarree projection alignment, continuous cursor-anchored wheel zoom
 * (1x..24x), drag-to-pan, adaptive graticule / 0.25° ECMWF IFS mesh overlay, and live HUD.
 */
export default function GeoPreviewMap({
  lat,
  lon,
  siteName,
  en,
  theme = 'dark',
  variant = 'compact',
  spatialMode = 'point',
  bbox,
  polygon,
  gridStepDeg = 0.25,
  regionalCells,
  regionalMetric = 'overall_score',
  metricMin = 0,
  metricMax = 100,
  selectedCellKey,
  hotspotCoord,
  outletCoord,
  onSelectCell,
  onPickCoords,
  onSelectPreset,
}: {
  lat: number;
  lon: number;
  siteName: string;
  en: boolean;
  theme?: 'dark' | 'light';
  variant?: 'compact' | 'hero';
  spatialMode?: SpatialMode;
  bbox?: [number, number, number, number];
  polygon?: [number, number][];
  gridStepDeg?: number;
  regionalCells?: RegionalCellSummary[];
  regionalMetric?: RegionalMetricKey;
  metricMin?: number;
  metricMax?: number;
  selectedCellKey?: string | null;
  hotspotCoord?: { lat: number; lon: number } | null;
  outletCoord?: { lat: number; lon: number; dischargeM3s?: number } | null;
  onSelectCell?: (cell: RegionalCellSummary) => void;
  onPickCoords?: (nextLat: string, nextLon: string) => void;
  onSelectPreset?: (preset: (typeof SITE_PRESETS)[number]) => void;
}) {
  const valid =
    Number.isFinite(lat) &&
    Number.isFinite(lon) &&
    lat >= -90 &&
    lat <= 90 &&
    lon >= -180 &&
    lon <= 180;

  const inEastAsia = valid && lon >= 70 && lon <= 140 && lat >= 2 && lat <= 55;

  const [viewMode, setViewMode] = useState<'east-asia' | 'global'>(
    inEastAsia || !valid ? 'east-asia' : 'global',
  );
  const activeView = !inEastAsia && valid ? 'global' : viewMode;
  const baseVp = BASE_VIEWPORTS[activeView];
  const svgH = baseVp.plotH + PAD_T + PAD_B;

  const [rawCamera, setRawCamera] = useState<CameraState>(() => {
    if (regionalCells && regionalCells.length > 0 && isValidBbox(bbox)) {
      return fitBboxCamera(baseVp, bbox, 1, 16);
    }
    return defaultCamera(baseVp);
  });
  const [hoverCoord, setHoverCoord] = useState<{ lat: number; lon: number } | null>(null);
  const [isDragging, setIsDragging] = useState(false);

  const svgRef = useRef<SVGSVGElement | null>(null);
  const dragRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    startCenterLon: number;
    startCenterLat: number;
    spanLon: number;
    spanLat: number;
    moved: boolean;
  } | null>(null);
  const suppressNextClickRef = useRef(false);
  const pickedFromMapRef = useRef(false);

  // If the active view switched automatically (e.g. site moved outside East Asia), reset to base frame.
  const effectiveCamInput = useMemo(
    () => (rawCamera.view === activeView ? rawCamera : defaultCamera(baseVp)),
    [rawCamera, activeView, baseVp],
  );

  const camera = useMemo(() => clampCamera(baseVp, effectiveCamInput), [baseVp, effectiveCamInput]);
  const { bounds } = camera;

  // Keep external preset/coordinate selections in frame when zoomed in, without fighting map clicks.
  useEffect(() => {
    if (!valid || camera.zoom <= 1.01) return;
    if (pickedFromMapRef.current) {
      pickedFromMapRef.current = false;
      return;
    }
    const padLon = (bounds.lonMax - bounds.lonMin) * 0.08;
    const padLat = (bounds.latMax - bounds.latMin) * 0.08;
    const inside =
      lon >= bounds.lonMin + padLon &&
      lon <= bounds.lonMax - padLon &&
      lat >= bounds.latMin + padLat &&
      lat <= bounds.latMax - padLat;
    if (!inside) {
      setRawCamera((prev) => ({
        view: activeView,
        zoom: prev.view === activeView ? prev.zoom : 1,
        centerLon: lon,
        centerLat: lat,
      }));
    }
  }, [
    lat,
    lon,
    valid,
    activeView,
    camera.zoom,
    bounds.lonMin,
    bounds.lonMax,
    bounds.latMin,
    bounds.latMax,
  ]);

  const basemapHref =
    activeView === 'east-asia'
      ? theme === 'light'
        ? 'assets/map-east-asia-light.webp'
        : 'assets/map-east-asia-dark.webp'
      : theme === 'light'
        ? 'assets/map-global-light.webp'
        : 'assets/map-global-dark.webp';

  // Project the full base raster bounds so arbitrary zoom/pan stays pixel-exact with SVG overlays.
  const [imgX1, imgY1] = project(baseVp.lonMin, baseVp.latMax, bounds, baseVp.plotH);
  const [imgX2, imgY2] = project(baseVp.lonMax, baseVp.latMin, bounds, baseVp.plotH);

  const lonSpan = bounds.lonMax - bounds.lonMin;
  const latSpan = bounds.latMax - bounds.latMin;
  const lonStep = pickGridStep(lonSpan, baseVp.lonStep);
  const latStep = pickGridStep(latSpan, baseVp.latStep);
  const lonTicks = makeTicks(bounds.lonMin, bounds.lonMax, lonStep);
  const latTicks = makeTicks(bounds.latMin, bounds.latMax, latStep);

  const showIfsMesh = lonSpan <= 11 && latSpan <= 11;
  const ifsLonTicks = showIfsMesh ? makeTicks(bounds.lonMin, bounds.lonMax, 0.25) : [];
  const ifsLatTicks = showIfsMesh ? makeTicks(bounds.latMin, bounds.latMax, 0.25) : [];

  const [targetX, targetY] = valid ? project(lon, lat, bounds, baseVp.plotH) : [-999, -999];

  // True 0.25° IFS cell footprint centered at nearest 0.25° grid node (minimum 9px when zoomed out).
  const ifsLon = valid ? snapIfsCell(lon) : 0;
  const ifsLat = valid ? snapIfsCell(lat) : 0;
  const [cellX1, cellY1] = valid
    ? project(ifsLon - 0.125, ifsLat + 0.125, bounds, baseVp.plotH)
    : [0, 0];
  const [cellX2, cellY2] = valid
    ? project(ifsLon + 0.125, ifsLat - 0.125, bounds, baseVp.plotH)
    : [0, 0];
  const cellW = Math.max(9, cellX2 - cellX1);
  const cellH = Math.max(9, cellY2 - cellY1);
  const cellCX = (cellX1 + cellX2) / 2;
  const cellCY = (cellY1 + cellY2) / 2;

  const clientPointToNorm = useCallback(
    (clientX: number, clientY: number) => {
      const svg = svgRef.current;
      if (!svg) return null;
      const rect = svg.getBoundingClientRect();
      if (!rect.width || !rect.height) return null;
      const svgX = ((clientX - rect.left) / rect.width) * SVG_W;
      const svgY = ((clientY - rect.top) / rect.height) * svgH;
      const u = clamp((svgX - PAD_L) / PLOT_W, 0, 1);
      const v = clamp((svgY - PAD_T) / baseVp.plotH, 0, 1);
      return { u, v, rect };
    },
    [svgH, baseVp.plotH],
  );

  const clientToLatLon = useCallback(
    (clientX: number, clientY: number): { lat: number; lon: number } | null => {
      const norm = clientPointToNorm(clientX, clientY);
      if (!norm) return null;
      return {
        lon: bounds.lonMin + norm.u * (bounds.lonMax - bounds.lonMin),
        lat: bounds.latMax - norm.v * (bounds.latMax - bounds.latMin),
      };
    },
    [clientPointToNorm, bounds],
  );

  // Cursor-anchored smooth wheel / trackpad zoom (non-passive so outer container won't scroll).
  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;

    const handleWheel = (e: globalThis.WheelEvent) => {
      if (Math.abs(e.deltaY) < 0.01) return;
      e.preventDefault();

      const norm = clientPointToNorm(e.clientX, e.clientY);
      if (!norm) return;

      const sensitivity = e.ctrlKey ? 0.011 : 0.0024;
      const clampedDelta = clamp(e.deltaY, -240, 240);
      const factor = Math.exp(-clampedDelta * sensitivity);

      setRawCamera((prev) => {
        const cur = clampCamera(baseVp, prev.view === activeView ? prev : defaultCamera(baseVp));
        const nextZoom = clamp(cur.zoom * factor, MIN_ZOOM, MAX_ZOOM);
        if (Math.abs(nextZoom - cur.zoom) < 1e-4) return cur;
        if (nextZoom <= 1.005) return defaultCamera(baseVp);

        const curSpanLon = cur.bounds.lonMax - cur.bounds.lonMin;
        const curSpanLat = cur.bounds.latMax - cur.bounds.latMin;
        const anchorLon = cur.bounds.lonMin + norm.u * curSpanLon;
        const anchorLat = cur.bounds.latMax - norm.v * curSpanLat;

        const nextSpanLon = (baseVp.lonMax - baseVp.lonMin) / nextZoom;
        const nextSpanLat = (baseVp.latMax - baseVp.latMin) / nextZoom;
        const nextCenterLon = anchorLon + (0.5 - norm.u) * nextSpanLon;
        const nextCenterLat = anchorLat + (norm.v - 0.5) * nextSpanLat;

        return clampCamera(baseVp, {
          view: activeView,
          zoom: nextZoom,
          centerLon: nextCenterLon,
          centerLat: nextCenterLat,
        });
      });
    };

    svg.addEventListener('wheel', handleWheel, { passive: false });
    return () => svg.removeEventListener('wheel', handleWheel);
  }, [activeView, baseVp, clientPointToNorm]);

  const applyZoomLevel = (nextZoomRaw: number, focusTarget = false) => {
    const nextZoom = clamp(nextZoomRaw, MIN_ZOOM, MAX_ZOOM);
    if (nextZoom <= 1.005) {
      setRawCamera(defaultCamera(baseVp));
      return;
    }
    const anchorLon = (focusTarget || camera.zoom <= 1.01) && valid ? lon : camera.centerLon;
    const anchorLat = (focusTarget || camera.zoom <= 1.01) && valid ? lat : camera.centerLat;
    setRawCamera(
      clampCamera(baseVp, {
        view: activeView,
        zoom: nextZoom,
        centerLon: anchorLon,
        centerLat: anchorLat,
      }),
    );
  };

  const handleFocusTarget = () => {
    if ((spatialMode === 'bbox' || spatialMode === 'watershed') && isValidBbox(bbox)) {
      setRawCamera(clampCamera(baseVp, fitBboxCamera(baseVp, bbox, 4, 20)));
      return;
    }
    if (!valid) return;
    applyZoomLevel(Math.max(camera.zoom, 4), true);
  };

  const handleResetView = () => {
    setRawCamera(defaultCamera(baseVp));
  };

  const handlePointerDown = (e: PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0 || camera.zoom <= 1.01) return;
    dragRef.current = {
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      startCenterLon: camera.centerLon,
      startCenterLat: camera.centerLat,
      spanLon: bounds.lonMax - bounds.lonMin,
      spanLat: bounds.latMax - bounds.latMin,
      moved: false,
    };
  };

  const handlePointerMove = (e: PointerEvent<SVGSVGElement>) => {
    setHoverCoord(clientToLatLon(e.clientX, e.clientY));

    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;

    const dxPx = e.clientX - drag.startX;
    const dyPx = e.clientY - drag.startY;
    if (!drag.moved && Math.hypot(dxPx, dyPx) > 4) {
      drag.moved = true;
      setIsDragging(true);
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // Ignore in synthetic/test environments without pointer capture support
      }
    }
    if (!drag.moved) return;

    const rect = e.currentTarget.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const plotWidthPx = (PLOT_W / SVG_W) * rect.width;
    const plotHeightPx = (baseVp.plotH / svgH) * rect.height;
    if (!plotWidthPx || !plotHeightPx) return;

    const dLon = -(dxPx / plotWidthPx) * drag.spanLon;
    const dLat = (dyPx / plotHeightPx) * drag.spanLat;

    setRawCamera(
      clampCamera(baseVp, {
        view: activeView,
        zoom: camera.zoom,
        centerLon: drag.startCenterLon + dLon,
        centerLat: drag.startCenterLat + dLat,
      }),
    );
  };

  const finishDrag = (e: PointerEvent<SVGSVGElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    if (drag.moved) {
      suppressNextClickRef.current = true;
      setIsDragging(false);
      try {
        if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
      } catch {
        // Ignore
      }
    }
    dragRef.current = null;
  };

  const handleMapClick = (e: MouseEvent<SVGSVGElement>) => {
    if (suppressNextClickRef.current) {
      suppressNextClickRef.current = false;
      return;
    }
    if (!onPickCoords) return;
    const picked = clientToLatLon(e.clientX, e.clientY);
    if (!picked) return;
    pickedFromMapRef.current = true;
    onPickCoords(picked.lat.toFixed(2), picked.lon.toFixed(2));
  };

  const zoomLabel = camera.zoom < 10 ? `${camera.zoom.toFixed(1)}×` : `${Math.round(camera.zoom)}×`;
  const isZoomed = camera.zoom > 1.01;

  return (
    <div className={`forecast-map-box ${variant === 'hero' ? 'is-hero' : ''}`}>
      <div className="forecast-card-head" style={{ alignItems: 'center', flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          <strong style={{ fontSize: variant === 'hero' ? '0.94rem' : '0.86rem' }}>
            {en
              ? 'Topographic & Basin GIS Map (ECMWF 0.25°)'
              : '实景地形与流域底图（ECMWF 0.25° 网格标定）'}
          </strong>
          <span className="muted" style={{ fontSize: '0.76rem' }}>
            {siteName || 'Custom Site'} ·{' '}
            {valid
              ? `${lat.toFixed(2)}°N, ${lon.toFixed(2)}°E · IFS Node (${ifsLat.toFixed(2)}°, ${ifsLon.toFixed(2)}°)`
              : en
                ? 'Invalid coords'
                : '坐标超出范围'}
          </span>
        </div>
        <div className="forecast-seg-row" style={{ gap: 5, alignItems: 'center' }}>
          <div className="forecast-zoom-control">
            <button
              type="button"
              className="forecast-zoom-btn"
              onClick={() => applyZoomLevel(camera.zoom / 1.45)}
              disabled={!isZoomed}
              title={en ? 'Zoom out' : '缩小视野'}
              aria-label={en ? 'Zoom out' : '缩小'}
            >
              −
            </button>
            <input
              type="range"
              className="forecast-zoom-slider"
              min={0}
              max={100}
              step={1}
              value={zoomToSlider(camera.zoom)}
              onChange={(e) => applyZoomLevel(sliderToZoom(Number(e.target.value)))}
              aria-label={en ? 'Map zoom level' : '地图缩放倍率'}
              title={en ? 'Drag to zoom continuously (1×–24×)' : '连续缩放滑块 (1×–24×)'}
            />
            <button
              type="button"
              className="forecast-zoom-btn"
              onClick={() => applyZoomLevel(camera.zoom * 1.45)}
              disabled={camera.zoom >= MAX_ZOOM - 0.05}
              title={en ? 'Zoom in' : '放大视野'}
              aria-label={en ? 'Zoom in' : '放大'}
            >
              +
            </button>
            <span className="forecast-zoom-readout">{zoomLabel}</span>
            {isZoomed && (
              <button
                type="button"
                className="forecast-zoom-reset"
                onClick={handleResetView}
                title={en ? 'Reset to 1× full view' : '重置为 1× 全图'}
              >
                {en ? 'Reset' : '重置'}
              </button>
            )}
          </div>
          {valid && (
            <Button
              variant="ghost"
              onClick={handleFocusTarget}
              style={{ padding: '4px 8px', fontSize: '0.73rem' }}
              title={en ? 'Center & zoom onto target point' : '聚焦到当前靶点'}
            >
              {en ? 'Target' : '聚焦靶点'}
            </Button>
          )}
          <Button
            variant={activeView === 'east-asia' ? 'primary' : 'ghost'}
            onClick={() => {
              setViewMode('east-asia');
              setRawCamera(defaultCamera(BASE_VIEWPORTS['east-asia']));
            }}
            style={{ padding: '4px 10px', fontSize: '0.74rem' }}
          >
            {en ? 'East Asia' : '东亚 / 中国'}
          </Button>
          <Button
            variant={activeView === 'global' ? 'primary' : 'ghost'}
            onClick={() => {
              setViewMode('global');
              setRawCamera(defaultCamera(BASE_VIEWPORTS.global));
            }}
            style={{ padding: '4px 10px', fontSize: '0.74rem' }}
          >
            {en ? 'Global' : '全球视野'}
          </Button>
        </div>
      </div>

      <svg
        ref={svgRef}
        viewBox={`0 0 ${SVG_W} ${svgH}`}
        className={`forecast-geo-svg ${isDragging ? 'is-dragging' : ''}`}
        role="img"
        aria-label={
          en
            ? 'High-resolution cartographic terrain map for target selection'
            : '高精度地形流域交互定位地图'
        }
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={finishDrag}
        onPointerCancel={finishDrag}
        onClick={handleMapClick}
        onMouseLeave={() => setHoverCoord(null)}
      >
        <defs>
          <clipPath id="forecast-map-clip">
            <rect x={PAD_L} y={PAD_T} width={PLOT_W} height={baseVp.plotH} rx={5} />
          </clipPath>
          {(
            [
              ['forecast-flow-arrow', theme === 'dark' ? '#38bdf8' : '#0284c7'],
              ['forecast-flow-arrow-upstream', '#10b981'],
              ['forecast-flow-arrow-downstream', '#f59e0b'],
            ] as const
          ).map(([markerId, markerFill]) => (
            <marker
              key={markerId}
              id={markerId}
              viewBox="0 0 8 8"
              refX="6.5"
              refY="4"
              markerWidth="4.5"
              markerHeight="4.5"
              orient="auto-start-reverse"
            >
              <path d="M 0 1 L 7 4 L 0 7 z" fill={markerFill} />
            </marker>
          ))}
        </defs>

        <rect
          x={PAD_L}
          y={PAD_T}
          width={PLOT_W}
          height={baseVp.plotH}
          rx={5}
          fill="var(--map-ocean)"
          stroke="var(--border)"
          strokeWidth={1}
        />

        <g clipPath="url(#forecast-map-clip)">
          <image
            href={basemapHref}
            x={imgX1}
            y={imgY1}
            width={Math.max(1, imgX2 - imgX1)}
            height={Math.max(1, imgY2 - imgY1)}
            preserveAspectRatio="none"
            style={{ pointerEvents: 'none' }}
          />

          {/* Fine 0.25° ECMWF IFS model grid mesh when zoomed in */}
          {ifsLonTicks.map((gLon) => {
            const [gx] = project(gLon, bounds.latMin, bounds, baseVp.plotH);
            return (
              <line
                key={`ifslon-${gLon}`}
                x1={gx}
                x2={gx}
                y1={PAD_T}
                y2={PAD_T + baseVp.plotH}
                stroke={theme === 'dark' ? '#38bdf8' : '#0284c7'}
                strokeWidth={0.45}
                strokeOpacity={0.14}
              />
            );
          })}
          {ifsLatTicks.map((gLat) => {
            const [, gy] = project(bounds.lonMin, gLat, bounds, baseVp.plotH);
            return (
              <line
                key={`ifslat-${gLat}`}
                x1={PAD_L}
                x2={PAD_L + PLOT_W}
                y1={gy}
                y2={gy}
                stroke={theme === 'dark' ? '#38bdf8' : '#0284c7'}
                strokeWidth={0.45}
                strokeOpacity={0.14}
              />
            );
          })}

          {/* Primary lat/lon graticule overlay */}
          {lonTicks.map((gLon) => {
            const [gx] = project(gLon, bounds.latMin, bounds, baseVp.plotH);
            return (
              <line
                key={`glon-${gLon}`}
                x1={gx}
                x2={gx}
                y1={PAD_T}
                y2={PAD_T + baseVp.plotH}
                stroke={theme === 'dark' ? '#94a3b8' : '#334155'}
                strokeDasharray="2 4"
                strokeWidth={0.65}
                strokeOpacity={0.3}
              />
            );
          })}
          {latTicks.map((gLat) => {
            const [, gy] = project(bounds.lonMin, gLat, bounds, baseVp.plotH);
            return (
              <line
                key={`glat-${gLat}`}
                x1={PAD_L}
                x2={PAD_L + PLOT_W}
                y1={gy}
                y2={gy}
                stroke={theme === 'dark' ? '#94a3b8' : '#334155'}
                strokeDasharray="2 4"
                strokeWidth={0.65}
                strokeOpacity={0.3}
              />
            );
          })}

          {/* Reference cities in East Asia */}
          {activeView === 'east-asia' &&
            REFERENCE_CITIES.map((c) => {
              const [cx, cy] = project(c.lon, c.lat, bounds, baseVp.plotH);
              if (cx < PAD_L || cx > PAD_L + PLOT_W || cy < PAD_T || cy > PAD_T + baseVp.plotH) {
                return null;
              }
              return (
                <g key={c.nameEn} style={{ pointerEvents: 'none' }}>
                  <circle
                    cx={cx}
                    cy={cy}
                    r={2.1}
                    fill={theme === 'dark' ? '#cbd5e1' : '#334155'}
                    fillOpacity={0.78}
                  />
                  <text
                    x={cx + 4.5}
                    y={cy + 3}
                    fontSize={8.5}
                    fontWeight={500}
                    fill={theme === 'dark' ? '#cbd5e1' : '#334155'}
                    fillOpacity={0.85}
                    style={{ userSelect: 'none' }}
                  >
                    {en ? c.nameEn : c.nameZh}
                  </text>
                </g>
              );
            })}

          {/* Preset monitoring station beacons */}
          {SITE_PRESETS.map((preset) => {
            const [px, py] = project(preset.longitude, preset.latitude, bounds, baseVp.plotH);
            if (px < PAD_L || px > PAD_L + PLOT_W || py < PAD_T || py > PAD_T + baseVp.plotH) {
              return null;
            }
            const selected =
              valid &&
              Math.abs(lat - preset.latitude) < 0.05 &&
              Math.abs(lon - preset.longitude) < 0.05;
            return (
              <g
                key={preset.id}
                style={{ cursor: onSelectPreset ? 'pointer' : undefined }}
                onClick={(ev) => {
                  if (!onSelectPreset || suppressNextClickRef.current) return;
                  ev.stopPropagation();
                  pickedFromMapRef.current = true;
                  onSelectPreset(preset);
                }}
              >
                <circle
                  cx={px}
                  cy={py}
                  r={selected ? 5 : 4}
                  fill={selected ? '#38bdf8' : theme === 'dark' ? '#0b1628' : '#ffffff'}
                  stroke="#38bdf8"
                  strokeWidth={1.6}
                />
                {!selected && (
                  <text
                    x={px + 6}
                    y={py - 5}
                    fontSize={8.5}
                    fontWeight={700}
                    fill={theme === 'dark' ? '#7dd3fc' : '#0369a1'}
                    style={{ userSelect: 'none', pointerEvents: 'none' }}
                  >
                    {preset.name}
                  </text>
                )}
              </g>
            );
          })}

          {/* Regional Bounding Box, Watershed Polygon & Solved Risk Cells overlay */}
          {(spatialMode === 'bbox' || spatialMode === 'watershed') &&
            bbox &&
            bbox.length === 4 &&
            bbox.every(Number.isFinite) &&
            bbox[0] < bbox[2] &&
            bbox[1] < bbox[3] &&
            (() => {
              const [sLat, wLon, nLat, eLon] = bbox;
              const [rx1, ry1] = project(wLon, nLat, bounds, baseVp.plotH);
              const [rx2, ry2] = project(eLon, sLat, bounds, baseVp.plotH);
              const step = Math.max(0.05, gridStepDeg || 0.25);
              const previewGrid = computeRegionalGridAxes(
                [sLat, wLon, nLat, eLon],
                step,
                spatialMode,
                polygon,
              );
              const polyPts =
                spatialMode === 'watershed' && polygon && polygon.length >= 3
                  ? polygon.map(([pLat, pLon]) => project(pLon, pLat, bounds, baseVp.plotH))
                  : null;
              const polyStr = polyPts ? polyPts.map(([px, py]) => `${px},${py}`).join(' ') : '';
              const hasSolvedCells = Boolean(regionalCells && regionalCells.length > 0);
              const selectedCellObj =
                hasSolvedCells && selectedCellKey
                  ? (regionalCells!.find((c) => `${c.iy},${c.ix}` === selectedCellKey) ?? null)
                  : null;
              const hydroTopology = hasSolvedCells
                ? traceCellHydroTopology(regionalCells!, selectedCellObj)
                : null;
              const flowEdges = hasSolvedCells
                ? regionalFlowEdges(regionalCells!).sort((a, b) => {
                    const rankEdge = (edge: typeof a) => {
                      const ek = `${edge.from.iy},${edge.from.ix}->${edge.to.iy},${edge.to.ix}`;
                      if (hydroTopology?.downstreamEdgeKeys.has(ek)) return 2;
                      if (hydroTopology?.upstreamEdgeKeys.has(ek)) return 1;
                      return 0;
                    };
                    return rankEdge(a) - rankEdge(b);
                  })
                : [];
              return (
                <g>
                  <g style={{ pointerEvents: 'none' }}>
                    <rect
                      x={Math.min(rx1, rx2)}
                      y={Math.min(ry1, ry2)}
                      width={Math.max(2, Math.abs(rx2 - rx1))}
                      height={Math.max(2, Math.abs(ry2 - ry1))}
                      fill={hasSolvedCells ? 'rgba(15, 23, 42, 0.16)' : 'rgba(56, 189, 248, 0.14)'}
                      stroke="#38bdf8"
                      strokeWidth={1.6}
                      strokeDasharray={spatialMode === 'watershed' ? '4 3' : undefined}
                      rx={3}
                    />
                    {polyPts && (
                      <>
                        <polygon
                          points={polyStr}
                          fill={
                            hasSolvedCells ? 'rgba(14, 165, 233, 0.1)' : 'rgba(14, 165, 233, 0.24)'
                          }
                          stroke="#0ea5e9"
                          strokeWidth={2}
                        />
                        {polyPts.map(([px, py], idx) => (
                          <circle
                            key={`poly-v-${idx}`}
                            cx={px}
                            cy={py}
                            r={!hasSolvedCells ? (idx === 0 ? 3.5 : 2.7) : 2.3}
                            fill={!hasSolvedCells && idx === 0 ? '#f59e0b' : '#0ea5e9'}
                            stroke="#fff"
                            strokeWidth={!hasSolvedCells ? 1 : 0.7}
                          />
                        ))}
                      </>
                    )}
                  </g>
                  {hasSolvedCells
                    ? regionalCells!.map((cell) => {
                        const cellKey = `${cell.iy},${cell.ix}`;
                        const isSel = selectedCellKey === cellKey;
                        const levelFill = RISK_FILL[cell.overall_level];
                        const val = regionalCellMetricValue(cell, regionalMetric);
                        const fill =
                          regionalMetric === 'overall_score'
                            ? levelFill
                            : regionalCellBgColor(cell, regionalMetric, metricMin, metricMax);
                        const metricText = formatRegionalCellMetricText(val, regionalMetric);
                        const [tx1, ty1] = project(
                          cell.lon - 0.48 * step,
                          cell.lat + 0.48 * step,
                          bounds,
                          baseVp.plotH,
                        );
                        const [tx2, ty2] = project(
                          cell.lon + 0.48 * step,
                          cell.lat - 0.48 * step,
                          bounds,
                          baseVp.plotH,
                        );
                        const [cx, cy] = project(cell.lon, cell.lat, bounds, baseVp.plotH);
                        const tileW = Math.max(10, Math.abs(tx2 - tx1));
                        const tileH = Math.max(10, Math.abs(ty2 - ty1));
                        const tileX = cx - tileW / 2;
                        const tileY = cy - tileH / 2;
                        return (
                          <g
                            key={`reg-risk-${cellKey}`}
                            style={{ cursor: onSelectCell ? 'pointer' : undefined }}
                            onClick={(ev) => {
                              if (!onSelectCell || suppressNextClickRef.current) return;
                              ev.stopPropagation();
                              onSelectCell(cell);
                            }}
                          >
                            <title>
                              {`${cell.lat.toFixed(2)}°N, ${cell.lon.toFixed(2)}°E · ${cell.overall_level.toUpperCase()} (${cell.overall_score}/100) · ${regionalMetric}=${metricText} · ${cell.forecast_precip_total_mm.toFixed(1)}mm`}
                            </title>
                            <rect
                              x={tileX}
                              y={tileY}
                              width={tileW}
                              height={tileH}
                              rx={3}
                              fill={fill}
                              fillOpacity={
                                regionalMetric === 'overall_score'
                                  ? isSel
                                    ? 0.88
                                    : 0.64
                                  : isSel
                                    ? 0.96
                                    : 0.84
                              }
                              stroke={
                                isSel
                                  ? '#ffffff'
                                  : regionalMetric === 'overall_score'
                                    ? levelFill
                                    : 'rgba(255, 255, 255, 0.42)'
                              }
                              strokeWidth={isSel ? 2.2 : 1.1}
                            />
                            {tileW >= 18 && tileH >= 15 && (
                              <text
                                x={cx}
                                y={cy + 3.2}
                                textAnchor="middle"
                                fontSize={8.5}
                                fontWeight={700}
                                fill="#ffffff"
                                style={{ userSelect: 'none', pointerEvents: 'none' }}
                              >
                                {metricText}
                              </text>
                            )}
                          </g>
                        );
                      })
                    : previewGrid
                      ? previewGrid.lats.flatMap((gLat, iy) =>
                          previewGrid.lons.map((gLon, ix) => {
                            const active = previewGrid.activeMask[iy * previewGrid.nx + ix];
                            const [gx, gy] = project(gLon, gLat, bounds, baseVp.plotH);
                            return (
                              <circle
                                key={`reg-cell-${iy}-${ix}`}
                                cx={gx}
                                cy={gy}
                                r={active ? 2.1 : 1.1}
                                fill={active ? '#38bdf8' : theme === 'dark' ? '#64748b' : '#94a3b8'}
                                fillOpacity={active ? 0.9 : 0.35}
                                style={{ pointerEvents: 'none' }}
                              />
                            );
                          }),
                        )
                      : null}
                  {flowEdges.length > 0 && (
                    <g style={{ pointerEvents: 'none' }}>
                      {flowEdges.map((edge) => {
                        const [fx, fy] = project(
                          edge.from.lon,
                          edge.from.lat,
                          bounds,
                          baseVp.plotH,
                        );
                        const [tx, ty] = project(edge.to.lon, edge.to.lat, bounds, baseVp.plotH);
                        const sx = fx + (tx - fx) * 0.16;
                        const sy = fy + (ty - fy) * 0.16;
                        const ex = fx + (tx - fx) * 0.78;
                        const ey = fy + (ty - fy) * 0.78;
                        const edgeKey = `${edge.from.iy},${edge.from.ix}->${edge.to.iy},${edge.to.ix}`;
                        const isDown = hydroTopology?.downstreamEdgeKeys.has(edgeKey) ?? false;
                        const isUp = hydroTopology?.upstreamEdgeKeys.has(edgeKey) ?? false;
                        const baseW = 1.0 + edge.widthRatio * 2.2;
                        const w = isDown ? baseW + 0.9 : isUp ? baseW + 0.5 : baseW;
                        const edgeColor = isDown
                          ? '#f59e0b'
                          : isUp
                            ? '#10b981'
                            : theme === 'dark'
                              ? '#38bdf8'
                              : '#0284c7';
                        const edgeOpacity = isDown
                          ? 0.96
                          : isUp
                            ? 0.92
                            : selectedCellObj
                              ? 0.35
                              : 0.86;
                        const markerRef = isDown
                          ? 'url(#forecast-flow-arrow-downstream)'
                          : isUp
                            ? 'url(#forecast-flow-arrow-upstream)'
                            : 'url(#forecast-flow-arrow)';
                        return (
                          <g key={`flow-edge-${edge.from.iy}-${edge.from.ix}`}>
                            <line
                              x1={sx}
                              y1={sy}
                              x2={ex}
                              y2={ey}
                              stroke={
                                theme === 'dark' ? 'rgba(6, 13, 24, 0.75)' : 'rgba(255,255,255,0.8)'
                              }
                              strokeWidth={w + 1.2}
                              strokeLinecap="round"
                            />
                            <line
                              x1={sx}
                              y1={sy}
                              x2={ex}
                              y2={ey}
                              stroke={edgeColor}
                              strokeWidth={w}
                              strokeOpacity={edgeOpacity}
                              strokeLinecap="round"
                              markerEnd={markerRef}
                            />
                          </g>
                        );
                      })}
                    </g>
                  )}
                  {hotspotCoord &&
                    Number.isFinite(hotspotCoord.lat) &&
                    Number.isFinite(hotspotCoord.lon) &&
                    (() => {
                      const [hx, hy] = project(
                        hotspotCoord.lon,
                        hotspotCoord.lat,
                        bounds,
                        baseVp.plotH,
                      );
                      return (
                        <g style={{ pointerEvents: 'none' }}>
                          <circle
                            cx={hx}
                            cy={hy}
                            r={12}
                            fill="none"
                            stroke="#facc15"
                            strokeWidth={1.6}
                          >
                            <animate
                              attributeName="r"
                              values="8;18;8"
                              dur="2.2s"
                              repeatCount="indefinite"
                            />
                            <animate
                              attributeName="opacity"
                              values="0.9;0.15;0.9"
                              dur="2.2s"
                              repeatCount="indefinite"
                            />
                          </circle>
                          <circle
                            cx={hx}
                            cy={hy}
                            r={4.2}
                            fill="#dc2626"
                            stroke="#facc15"
                            strokeWidth={1.6}
                          />
                          <rect
                            x={Math.min(hx + 8, PAD_L + PLOT_W - 88)}
                            y={Math.max(hy - 20, PAD_T + 4)}
                            width={82}
                            height={15}
                            rx={3}
                            fill={
                              theme === 'dark'
                                ? 'rgba(6, 13, 24, 0.9)'
                                : 'rgba(255, 255, 255, 0.94)'
                            }
                            stroke="#dc2626"
                            strokeWidth={0.9}
                          />
                          <text
                            x={Math.min(hx + 12, PAD_L + PLOT_W - 84)}
                            y={Math.max(hy - 9.5, PAD_T + 14.5)}
                            fontSize={8.5}
                            fontWeight={700}
                            fill="#facc15"
                          >
                            {en ? 'Peak Hotspot' : '峰值热点'}
                          </text>
                        </g>
                      );
                    })()}
                  {outletCoord &&
                    Number.isFinite(outletCoord.lat) &&
                    Number.isFinite(outletCoord.lon) &&
                    (() => {
                      const [ox, oy] = project(
                        outletCoord.lon,
                        outletCoord.lat,
                        bounds,
                        baseVp.plotH,
                      );
                      const label =
                        outletCoord.dischargeM3s != null && outletCoord.dischargeM3s > 0
                          ? en
                            ? `Outlet · ${outletCoord.dischargeM3s.toFixed(1)} m³/s`
                            : `出口 · ${outletCoord.dischargeM3s.toFixed(1)} m³/s`
                          : en
                            ? 'Outlet'
                            : '出口断面';
                      const boxW = Math.min(126, Math.max(58, label.length * 5.6 + 10));
                      const bx = Math.min(ox + 8, PAD_L + PLOT_W - boxW - 4);
                      const by = Math.min(oy + 7, PAD_T + baseVp.plotH - 19);
                      return (
                        <g style={{ pointerEvents: 'none' }}>
                          <polygon
                            points={`${ox},${oy - 6.5} ${ox + 6.5},${oy} ${ox},${oy + 6.5} ${ox - 6.5},${oy}`}
                            fill="#06b6d4"
                            stroke="#ffffff"
                            strokeWidth={1.6}
                          />
                          <rect
                            x={bx}
                            y={by}
                            width={boxW}
                            height={15}
                            rx={3}
                            fill={
                              theme === 'dark'
                                ? 'rgba(6, 13, 24, 0.9)'
                                : 'rgba(255, 255, 255, 0.94)'
                            }
                            stroke="#06b6d4"
                            strokeWidth={0.95}
                          />
                          <text
                            x={bx + 5}
                            y={by + 10.5}
                            fontSize={8.3}
                            fontWeight={700}
                            fill={theme === 'dark' ? '#67e8f9' : '#0e7490'}
                          >
                            {label}
                          </text>
                        </g>
                      );
                    })()}
                </g>
              );
            })()}

          {/* Selected target crosshair + radar pulse + 0.25° IFS grid cell footprint */}
          {valid && !(regionalCells && regionalCells.length > 0) && (
            <g style={{ pointerEvents: 'none' }}>
              <line
                x1={targetX}
                x2={targetX}
                y1={PAD_T}
                y2={PAD_T + baseVp.plotH}
                stroke="var(--danger)"
                strokeWidth={0.95}
                strokeOpacity={0.42}
              />
              <line
                x1={PAD_L}
                x2={PAD_L + PLOT_W}
                y1={targetY}
                y2={targetY}
                stroke="var(--danger)"
                strokeWidth={0.95}
                strokeOpacity={0.42}
              />
              <circle
                cx={targetX}
                cy={targetY}
                r={14}
                fill="none"
                stroke="var(--danger)"
                strokeWidth={1.1}
                strokeOpacity={0.45}
                strokeDasharray="3 2"
              />
              <circle
                cx={targetX}
                cy={targetY}
                r={25}
                fill="none"
                stroke="#38bdf8"
                strokeWidth={0.85}
                strokeOpacity={0.32}
              />
              <rect
                x={cellCX - cellW / 2}
                y={cellCY - cellH / 2}
                width={cellW}
                height={cellH}
                fill="var(--danger)"
                fillOpacity={0.22}
                stroke="var(--danger)"
                strokeWidth={1.4}
              />
              <circle
                cx={targetX}
                cy={targetY}
                r={3.6}
                fill="var(--danger)"
                stroke="#fff"
                strokeWidth={0.9}
              />
              <rect
                x={Math.min(targetX + 8, PAD_L + PLOT_W - 76)}
                y={Math.max(targetY - 19, PAD_T + 4)}
                width={70}
                height={15}
                rx={3}
                fill={theme === 'dark' ? 'rgba(6, 13, 24, 0.84)' : 'rgba(255, 255, 255, 0.9)'}
                stroke="var(--danger)"
                strokeWidth={0.75}
              />
              <text
                x={Math.min(targetX + 13, PAD_L + PLOT_W - 71)}
                y={Math.max(targetY - 8.5, PAD_T + 14.5)}
                fontSize={9.2}
                fontWeight={700}
                fill="var(--danger)"
              >
                {siteName || 'Target'}
              </text>
            </g>
          )}
        </g>

        <rect
          x={PAD_L}
          y={PAD_T}
          width={PLOT_W}
          height={baseVp.plotH}
          rx={5}
          fill="none"
          stroke="var(--border)"
          strokeWidth={1}
        />

        {/* Coordinate axis ticks */}
        {lonTicks.map((gLon) => {
          const [gx] = project(gLon, bounds.latMin, bounds, baseVp.plotH);
          if (gx < PAD_L + 8 || gx > PAD_L + PLOT_W - 8) return null;
          return (
            <text
              key={`tlon-${gLon}`}
              x={gx}
              y={svgH - 6}
              textAnchor="middle"
              fontSize={8.8}
              fill="var(--muted)"
            >
              {formatDeg(gLon, 'E', 'W')}
            </text>
          );
        })}
        {latTicks.map((gLat) => {
          const [, gy] = project(bounds.lonMin, gLat, bounds, baseVp.plotH);
          if (gy < PAD_T + 8 || gy > PAD_T + baseVp.plotH - 6) return null;
          return (
            <text
              key={`tlat-${gLat}`}
              x={PAD_L - 5}
              y={gy + 3}
              textAnchor="end"
              fontSize={8.8}
              fill="var(--muted)"
            >
              {formatDeg(gLat, 'N', 'S')}
            </text>
          );
        })}
      </svg>

      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          flexWrap: 'wrap',
          gap: 6,
          fontSize: '0.75rem',
        }}
        className="muted"
      >
        <span>
          {hoverCoord
            ? `${en ? 'Cursor' : '指针位置'}: ${hoverCoord.lat.toFixed(2)}°N, ${hoverCoord.lon.toFixed(2)}°E · ${en ? 'IFS Grid' : '对应 IFS 网格'} (${snapIfsCell(hoverCoord.lat).toFixed(2)}°, ${snapIfsCell(hoverCoord.lon).toFixed(2)}°)`
            : regionalCells && regionalCells.length > 0
              ? en
                ? 'Scroll wheel / drag to inspect regional cells; click any risk tile to focus cell telemetry.'
                : '支持滚轮缩放与拖拽平移，点击任意风险像元查看该网格物理诊断详情。'
              : en
                ? 'Scroll wheel / slider to zoom arbitrarily (1×–24×); drag to pan when zoomed; click to relocate site.'
                : '支持鼠标滚轮或顶部滑块任意缩放（1×–24×）、放大后拖拽平移，点击任意位置重新标定站址。'}
        </span>
      </div>
    </div>
  );
}
