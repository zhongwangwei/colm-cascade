import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath, URL } from 'node:url';

const DEV_FORECAST_PORT = 18823;
const DEV_FORECAST_TARGET = process.env.COLM_FORECAST_API || `http://127.0.0.1:${DEV_FORECAST_PORT}`;

function probeTcpPort(port: number, host = '127.0.0.1'): Promise<boolean> {
  return new Promise((resolve) => {
    const sock = net.createConnection({ port, host });
    const done = (ok: boolean) => {
      sock.destroy();
      resolve(ok);
    };
    sock.setTimeout(350);
    sock.once('connect', () => done(true));
    sock.once('timeout', () => done(false));
    sock.once('error', () => done(false));
  });
}

function autoStartForecastBackend(): Plugin {
  let child: ChildProcess | null = null;
  return {
    name: 'colm-forecast-dev-backend',
    apply: 'serve',
    async configureServer(server) {
      if (process.env.COLM_FORECAST_API) return;
      const alreadyUp = await probeTcpPort(DEV_FORECAST_PORT);
      if (alreadyUp) return;

      const rootDir = path.resolve(fileURLToPath(new URL('..', import.meta.url)));
      const candidates = [
        path.join(rootDir, 'target', 'release', 'colm-cli'),
        path.join(rootDir, 'target', 'debug', 'colm-cli'),
      ];
      const cliBin = candidates.find((p) => fs.existsSync(p));
      if (!cliBin) return;

      child = spawn(
        cliBin,
        ['forecast-serve', '--bind', `127.0.0.1:${DEV_FORECAST_PORT}`],
        {
          cwd: rootDir,
          stdio: ['ignore', 'pipe', 'pipe'],
        },
      );
      child.once('error', () => {
        child = null;
      });
      server.httpServer?.once('close', () => {
        if (child && !child.killed) {
          child.kill('SIGTERM');
          child = null;
        }
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), autoStartForecastBackend()],
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  base: './',
  server: {
    port: 18822,
    strictPort: true,
    proxy: {
      '/api/forecast': {
        target: DEV_FORECAST_TARGET,
        changeOrigin: true,
      },
    },
  },
  // 发布包不带 sourcemap（原来 6.1 MB 产物里 4.3 MB 是 .map，随包装进应用）；排查时 COLM_SOURCEMAP=1 再打开。
  build: { outDir: 'build', emptyOutDir: true, target: 'es2022', sourcemap: process.env.COLM_SOURCEMAP === '1' },
  publicDir: 'public',
});
