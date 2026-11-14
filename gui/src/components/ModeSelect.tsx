import { useState, type ReactNode } from 'react';
import { useApp } from '../lib/app-state';
import { hasBackend } from '../lib/ipc';
import ForecastFlow from '../features/forecast/ForecastFlow';

type AppMode = 'forecast' | 'hindcast' | null;

function resolveInitialMode(): AppMode {
  if (typeof window !== 'undefined') {
    try {
      const m = new URLSearchParams(window.location.search).get('mode');
      if (m === 'forecast') return 'forecast';
      if (m === 'hindcast') return 'hindcast';
      if (m === 'select') return null;
    } catch {
      // ignore invalid URL search
    }
  }
  return typeof window !== 'undefined' && hasBackend() ? null : 'forecast';
}

/**
 * 进入主界面前的模式选择页：实时预报 / 历史回报。
 * - 实时预报：进入独立的地图空间交互 + 灾害预警工作台（ForecastFlow，桌面与网页通用）；
 * - 历史回报：进入原有的科研模拟主界面（桌面端保持原样不变）。
 */
export default function ModeSelect({ children }: { children: ReactNode }) {
  const { state } = useApp();
  const en = state.language === 'en';
  const [mode, setMode] = useState<AppMode>(resolveInitialMode);

  const startup = state.startup;
  const loading = startup?.phase === 'failed' || state.starting || startup?.phase === 'booting';
  // loading 期间只显示 App 自带的启动封面（含失败重试），结束后才弹出模式选择。
  if (loading) return <>{children}</>;

  if (mode === 'hindcast') return <>{children}</>;
  if (mode === 'forecast') return <ForecastFlow onBackToSelect={() => setMode(null)} />;

  const cards = [
    {
      key: 'realtime',
      badge: en ? 'REAL-TIME FORECAST' : '实时灾害预报',
      title: en ? 'Real-time forecast' : '实时预报',
      desc: en
        ? 'Run real-time flood, landslide, snowmelt & drought forecasts driven by ECMWF IFS 0.25° and the pure-Rust CoLM-rs model.'
        : '基于 ECMWF IFS 气象预报与纯 Rust CoLM-rs 求解器，分析站点与区域的洪涝、滑坡、融雪及干旱风险。',
      onClick: () => setMode('forecast'),
      primary: true,
    },
    {
      key: 'hindcast',
      badge: en ? 'HISTORICAL HINDCAST' : '科研历史回报',
      title: en ? 'Historical hindcast' : '历史回报',
      desc: en
        ? 'Open the full CoLM research workspace for reanalysis hindcasts, model calibration, version freezing, and scientific evaluation.'
        : '使用再分析等历史数据进行历史回算、参数率定、源码修订管理与模拟对比评估。',
      onClick: () => setMode('hindcast'),
      primary: false,
    },
  ];

  return (
    <>
      {children}
      <div className="start-cover mode-select">
        <div className="mode-select-panel">
          <div className="mode-select-header">
            <img src="assets/colm-icon.png" alt="" className="mode-select-logo" />
            <div>
              <h1 className="mode-select-heading">CoLM Disaster</h1>
              <p className="mode-select-sub">
                {en
                  ? 'Select real-time forecast or historical hindcast mode'
                  : '选择实时灾害预报或历史回报工作模式'}
              </p>
            </div>
          </div>
          <div className="mode-select-cards">
            {cards.map((card) => (
              <div
                className={`mode-select-card ${card.primary ? 'is-forecast' : 'is-hindcast'}`}
                key={card.key}
              >
                <span className="mode-select-badge">{card.badge}</span>
                <button
                  type="button"
                  className={`mode-select-big${card.primary ? ' primary' : ''}`}
                  onClick={card.onClick}
                >
                  {card.title}
                </button>
                <p className="mode-select-desc">{card.desc}</p>
              </div>
            ))}
          </div>
        </div>
      </div>
    </>
  );
}
