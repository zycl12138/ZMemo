import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const rootDir = fileURLToPath(new URL('.', import.meta.url));

export default defineConfig({
  plugins: [svelte()],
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
