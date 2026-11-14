#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

BIND="${COLM_FORECAST_BIND:-127.0.0.1:8787}"
RUNS_DIR="${COLM_FORECAST_RUNS_DIR:-${HOME:-/tmp}/CoLM-cases/forecast}"
WEB_DIR="${COLM_FORECAST_WEB_DIR:-$ROOT_DIR/gui/build}"
SKIP_BUILD="${COLM_SKIP_BUILD:-0}"

if [[ "$SKIP_BUILD" != "1" ]]; then
  if [[ ! -d "$ROOT_DIR/gui/node_modules" ]]; then
    echo "[serve-forecast-web] Installing GUI dependencies..."
    npm --prefix "$ROOT_DIR/gui" ci
  fi
  echo "[serve-forecast-web] Building GUI web bundle..."
  npm --prefix "$ROOT_DIR/gui" run build
  echo "[serve-forecast-web] Building release colm-cli (+ mksrfdata-rs, mkinidata-rs, colm-rs)..."
  cargo build --release -p colm-cli --bin colm-cli \
    -p colm-srfdata --bin mksrfdata-rs \
    -p colm-init --bin mkinidata-rs \
    -p colm-runtime --bin colm-rs
fi

CLI_BIN="${COLM_CLI_BIN:-$ROOT_DIR/target/release/colm-cli}"
if [[ ! -x "$CLI_BIN" ]]; then
  CLI_BIN="$ROOT_DIR/target/debug/colm-cli"
fi
if [[ ! -x "$CLI_BIN" ]]; then
  echo "Error: colm-cli binary not found at target/release/colm-cli or target/debug/colm-cli" >&2
  exit 1
fi

ARGS=(
  forecast-serve
  --bind "$BIND"
  --web-dir "$WEB_DIR"
  --runs-dir "$RUNS_DIR"
)
if [[ -n "${COLM_FORECAST_TOKEN:-}" ]]; then
  ARGS+=(--token "$COLM_FORECAST_TOKEN")
fi

echo "[serve-forecast-web] Starting CoLM Forecast Web Workbench at http://$BIND/"
exec "$CLI_BIN" "${ARGS[@]}"
