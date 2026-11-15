import { useEffect, useRef } from 'react';
import uPlot from 'uplot';
import { chartTimeRange, sameSeries } from '../results/chart-data';
import { formatModelClock, timeTicks } from '../results/time-ticks';

export type ForecastSeriesSpec = {
  label: string;
  stroke: string;
  fill?: string;
  dash?: number[];
  width?: number;
  scale?: string;
};

export type ThresholdLine = {
  value: number;
  label: string;
  stroke: string;
  scale?: string;
};

export type ForecastBandSpec = {
  /** 1-based uPlot series indices: [upperSeriesIdx, lowerSeriesIdx] */
  series: [number, number];
  fill: string;
};

/**
 * Interactive uPlot wrapper for real-time forecast time series.
 * Renders a shaded transition zone prior to T0, a vertical dashed T0 line,
 * optional quantile bands, and optional hazard threshold guide lines.
 */
export function ForecastLineChart({
  data,
  seriesSpecs,
  theme,
  height = 290,
  t0EpochS,
  t0Label = 'T0 起报边界',
  thresholds = [],
  bands = [],
  onHoverIndex,
  rightAxisLabel,
  leftAxisLabel,
}: {
  data: uPlot.AlignedData;
  seriesSpecs: ForecastSeriesSpec[];
  theme: 'light' | 'dark';
  height?: number;
  t0EpochS?: number;
  t0Label?: string;
  thresholds?: ThresholdLine[];
  bands?: ForecastBandSpec[];
  onHoverIndex?: (index: number | null) => void;
  leftAxisLabel?: string;
  rightAxisLabel?: string;
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  const plotRef = useRef<uPlot | null>(null);
  const stableData = useRef(data);
  if (!sameSeries(stableData.current, data)) stableData.current = data;

  const hoverRef = useRef(onHoverIndex);
  hoverRef.current = onHoverIndex;

  const specKey = JSON.stringify(seriesSpecs);
  const thresholdKey = JSON.stringify(thresholds);
  const bandKey = JSON.stringify(bands);
  const hasData = data[0].length > 0;
  const hasRightAxis = seriesSpecs.some((s) => s.scale && s.scale !== 'y');

  useEffect(() => {
    const host = hostRef.current;
    if (!host || !hasData) return;

    const specs = JSON.parse(specKey) as ForecastSeriesSpec[];
    const threshList = JSON.parse(thresholdKey) as ThresholdLine[];
    const bandList = JSON.parse(bandKey) as ForecastBandSpec[];
    const axisStroke = theme === 'dark' ? '#b8c7d9' : '#475569';
    const gridStroke = theme === 'dark' ? 'rgba(148, 163, 184, 0.14)' : 'rgba(15, 23, 42, 0.08)';
    const transitionFill =
      theme === 'dark' ? 'rgba(148, 163, 184, 0.10)' : 'rgba(100, 116, 139, 0.08)';
    const t0Stroke = theme === 'dark' ? '#fbbf24' : '#d97706';

    const scales: uPlot.Scales = {
      x: {
        time: true,
        range: (_u, min, max) => chartTimeRange(stableData.current[0], min, max),
      },
      y: { auto: true },
    };
    if (hasRightAxis) {
      scales.y2 = { auto: true };
    }

    const axes: uPlot.Axis[] = [
      {
        stroke: axisStroke,
        grid: { stroke: gridStroke },
        values: timeTicks,
      },
      {
        scale: 'y',
        label: leftAxisLabel,
        stroke: axisStroke,
        grid: { stroke: gridStroke },
        size: 56,
      },
    ];
    if (hasRightAxis) {
      axes.push({
        scale: 'y2',
        side: 1,
        label: rightAxisLabel,
        stroke: axisStroke,
        grid: { show: false },
        size: 54,
      });
    }

    const plot = new uPlot(
      {
        width: Math.max(200, host.clientWidth),
        height,
        legend: { show: true },
        tzDate: (ts) => uPlot.tzDate(new Date(ts * 1000), 'Etc/UTC'),
        scales,
        axes,
        bands: bandList.length > 0 ? bandList : undefined,
        series: [
          {
            value: (_u, raw) => (typeof raw === 'number' ? formatModelClock(raw) : '—'),
          },
          ...specs.map((spec) => ({
            label: spec.label,
            stroke: spec.stroke,
            fill: spec.fill,
            dash: spec.dash ?? [],
            width: spec.width ?? 1.8,
            scale: spec.scale ?? 'y',
            points: { show: false },
          })),
        ],
        hooks: {
          setCursor: [
            (u) => {
              hoverRef.current?.(u.cursor.idx ?? null);
            },
          ],
          draw: [
            (u) => {
              const ctx = u.ctx;
              const { left, top, width, height: bboxH } = u.bbox;
              ctx.save();
              ctx.beginPath();
              ctx.rect(left, top, width, bboxH);
              ctx.clip();

              if (typeof t0EpochS === 'number' && Number.isFinite(t0EpochS)) {
                const t0Px = u.valToPos(t0EpochS, 'x', true);
                if (t0Px > left) {
                  ctx.fillStyle = transitionFill;
                  ctx.fillRect(left, top, Math.min(width, t0Px - left), bboxH);
                }
                if (t0Px >= left && t0Px <= left + width) {
                  ctx.strokeStyle = t0Stroke;
                  ctx.lineWidth = 2;
                  ctx.setLineDash([6, 4]);
                  ctx.beginPath();
                  ctx.moveTo(t0Px, top);
                  ctx.lineTo(t0Px, top + bboxH);
                  ctx.stroke();
                  ctx.setLineDash([]);
                  ctx.fillStyle = t0Stroke;
                  ctx.font = '600 11px sans-serif';
                  ctx.fillText(t0Label, Math.min(t0Px + 6, left + width - 90), top + 14);
                }
              }

              for (const thr of threshList) {
                const scaleKey = thr.scale ?? 'y';
                const py = u.valToPos(thr.value, scaleKey, true);
                if (py >= top && py <= top + bboxH) {
                  ctx.strokeStyle = thr.stroke;
                  ctx.lineWidth = 1.25;
                  ctx.setLineDash([4, 4]);
                  ctx.beginPath();
                  ctx.moveTo(left, py);
                  ctx.lineTo(left + width, py);
                  ctx.stroke();
                  ctx.setLineDash([]);
                  ctx.fillStyle = thr.stroke;
                  ctx.font = '600 10px sans-serif';
                  ctx.fillText(thr.label, left + 8, Math.max(top + 12, py - 4));
                }
              }

              ctx.restore();
            },
          ],
        },
      },
      stableData.current,
      host,
    );

    plotRef.current = plot;
    const resize = new ResizeObserver(() => {
      if (!host) return;
      plot.setSize({ width: Math.max(200, host.clientWidth), height });
    });
    resize.observe(host);

    return () => {
      resize.disconnect();
      plot.destroy();
      plotRef.current = null;
    };
  }, [
    hasData,
    specKey,
    thresholdKey,
    bandKey,
    theme,
    height,
    t0EpochS,
    t0Label,
    hasRightAxis,
    leftAxisLabel,
    rightAxisLabel,
  ]);

  useEffect(() => {
    plotRef.current?.setData(stableData.current);
  }, [data]);

  return (
    <div
      ref={hostRef}
      style={{ minWidth: 0, width: '100%' }}
      aria-label={seriesSpecs.map((s) => s.label).join(', ')}
    />
  );
}
