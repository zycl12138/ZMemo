import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const rootDir = fileURLToPath(new URL('.', import.meta.url));
const pkg = JSON.parse(readFileSync(resolve(rootDir, 'package.json'), 'utf-8')) as {
  version?: string;
};

export default defineConfig({
  plugins: [svelte()],
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version ?? '0.0.0')
  },
  clearScreen: false,
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**']
    }
  },
  build: {
    target: ['es2020', 'safari15'],
    cssTarget: 'safari15',
    minify: 'esbuild',
    rollupOptions: {
      input: {
        drawer: resolve(rootDir, 'index.html'),
        sticky: resolve(rootDir, 'sticky.html'),
        pet: resolve(rootDir, 'pet.html'),
        reminder: resolve(rootDir, 'reminder.html'),
        hub: resolve(rootDir, 'hub.html')
      }
    }
  }
});
