import path from 'path';
import { readFileSync } from 'node:fs';
import tailwindcss from '@tailwindcss/vite';
import react, { reactCompilerPreset } from '@vitejs/plugin-react';
import babel from '@rolldown/plugin-babel';
import { defineConfig } from 'vite';

export default defineConfig({
  server: {
    // Allow Tailscale MagicDNS / Serve hostnames for testing on other devices.
    allowedHosts: ['.ts.net'],
    // The API, the sign-in pages and the one-time owner link go to the Rust
    // server (`gradercraft serve`). The server makes this browser the owner
    // only with its owner cookie, which a one-time link sets. The cookie's
    // name holds the port the browser reached (5173 here), so this dev
    // server needs a link of its own: a development build of `serve` prints
    // one for `http://localhost:5173` beside its own. The proxy keeps the
    // browser's `Host` (no `changeOrigin`), which the server reads for that
    // port and to know the request comes from this computer.
    proxy: {
      '^/courses/[^/]+/(api|auth)(/|$)': {
        target: process.env.GRADERCRAFT_API_URL ?? 'http://127.0.0.1:8100',
      },
      '/api': {
        target: process.env.GRADERCRAFT_API_URL ?? 'http://127.0.0.1:8100',
      },
      '/auth': {
        target: process.env.GRADERCRAFT_API_URL ?? 'http://127.0.0.1:8100',
        changeOrigin: false,
      },
    },
  },
  plugins: [
    {
      name: 'third-party-notices',
      generateBundle() {
        this.emitFile({
          type: 'asset',
          fileName: 'assets/THIRD_PARTY_LICENSES.txt',
          source: readFileSync(
            path.resolve(import.meta.dirname, '../THIRD_PARTY_LICENSES'),
            'utf8'
          ),
        });
      },
    },
    react(),
    babel({ presets: [reactCompilerPreset()] }),
    tailwindcss(),
  ],
  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
    },
  },
});
