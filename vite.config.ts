import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const rootDir = fileURLToPath(new URL('.', import.meta.url));
const pkg = JSON.parse(readFileSync(resolve(rootDir, 'package.json'), 'utf-8')) as {
  version?: string;
};

interface BundledReleaseNote {
  version: string;
  date: string | null;
  body: string;
}

function loadBundledReleaseNotes(maxEntries = 5): BundledReleaseNote[] {
  const changelogPath = resolve(rootDir, 'CHANGELOG.md');
  if (!existsSync(changelogPath)) return [];
  try {
    const raw = readFileSync(changelogPath, 'utf-8').replace(/\r\n?/g, '\n');
    const headingRe = /^##\s+\[([^\]]+)\](?:\s*-\s*([^\n]+))?[ \t]*$/gm;
    const matches: Array<{ version: string; date: string | null; start: number; bodyStart: number }> = [];
    let m: RegExpExecArray | null;
    while ((m = headingRe.exec(raw)) !== null) {
      matches.push({
        version: m[1].trim().replace(/^v/i, ''),
        date: m[2] ? m[2].trim() : null,
        start: m.index,
        bodyStart: m.index + m[0].length
      });
    }
    const out: BundledReleaseNote[] = [];
    for (let i = 0; i < matches.length && out.length < maxEntries; i += 1) {
      const cur = matches[i];
      const end = i + 1 < matches.length ? matches[i + 1].start : raw.length;
      const body = raw.slice(cur.bodyStart, end).trim();
      if (!cur.version || !body) continue;
      out.push({
        version: cur.version,
        date: cur.date,
        body
      });
    }
    return out;
  } catch {
    return [];
  }
}

export default defineConfig({
  plugins: [svelte()],
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version ?? '0.0.0'),
    __RELEASE_NOTES__: JSON.stringify(loadBundledReleaseNotes(5))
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
