import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const repoRoot = path.resolve(__dirname, '..');

function loadTsModule(relPath) {
  const absPath = path.join(repoRoot, relPath);
  const src = fs.readFileSync(absPath, 'utf8');
  const transpiled = ts.transpileModule(src, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2020,
      esModuleInterop: true
    },
    fileName: absPath
  }).outputText;
  const mod = { exports: {} };
  const fn = new Function('exports', 'module', transpiled);
  fn(mod.exports, mod);
  return mod.exports;
}

const {
  normalizeReleaseVersion,
  splitLeadingIcon,
  parseInlineSpans,
  parseReleaseNotesMarkdown,
  resolveWhatsNewToShow
} = loadTsModule('src/lib/utils/releaseNotes.ts');

// Suite 1: Version normalization & leading emoji icon split
assert.equal(normalizeReleaseVersion(' v0.4.2 '), '0.4.2');
assert.equal(normalizeReleaseVersion('0.4.2'), '0.4.2');
assert.equal(normalizeReleaseVersion(null), '');

assert.deepEqual(splitLeadingIcon('⚡ 极致低耗性能优化'), {
  icon: '⚡',
  title: '极致低耗性能优化'
});
assert.deepEqual(splitLeadingIcon('纯文本标题'), {
  icon: null,
  title: '纯文本标题'
});

// Suite 2: Inline spans (`**bold**`, `` `code` ``, XSS safety)
const spans = parseInlineSpans('按 `Alt+Shift+V` 一键保存**剪贴板截图**，不执行 <script>alert(1)</script>');
assert.deepEqual(spans, [
  { kind: 'text', text: '按 ' },
  { kind: 'code', text: 'Alt+Shift+V' },
  { kind: 'text', text: ' 一键保存' },
  { kind: 'bold', text: '剪贴板截图' },
  { kind: 'text', text: '，不执行 <script>alert(1)</script>' }
]);

// Suite 3: Full Markdown section parsing drops redundant top banner & structures cards cleanly
const sampleMd = `## ZMemo v0.4.2 更新内容

### ⚡ 极致低耗性能优化
- 空闲 CPU 几乎归零，支持 \`Cmd/Ctrl+K\` 极速搜索。
- 强化 **隐私防偷窥** 遮罩。

### 🛠 稳定性修复
- 修复了跨屏位移抖动。
`;
const parsed = parseReleaseNotesMarkdown(sampleMd);
assert.equal(parsed.length, 2);
assert.equal(parsed[0].icon, '⚡');
assert.equal(parsed[0].title, '极致低耗性能优化');
assert.equal(parsed[0].bullets.length, 2);
assert.ok(parsed[0].bullets[0].some((s) => s.kind === 'code' && s.text === 'Cmd/Ctrl+K'));
assert.ok(parsed[0].bullets[1].some((s) => s.kind === 'bold' && s.text === '隐私防偷窥'));
assert.equal(parsed[1].icon, '🛠');
assert.equal(parsed[1].title, '稳定性修复');

// Suite 4: Unstructured plain bullet fallback
const plainParsed = parseReleaseNotesMarkdown('- 修复了一个小问题\n- 界面更清爽');
assert.equal(plainParsed.length, 1);
assert.equal(plainParsed[0].title, '本次更新亮点');
assert.equal(plainParsed[0].bullets.length, 2);

// Suite 5: Post-update trigger gating (onboarding / collapsed / already seen / upgraded)
const bundled = [{ version: '0.4.2', date: '2026-12-28', body: sampleMd }];
assert.equal(
  resolveWhatsNewToShow({
    currentVersion: '0.4.2',
    lastSeenVersion: null,
    onboardingDone: false,
    collapsed: false,
    bundledNotes: bundled
  }),
  null,
  'must not interrupt onboarding'
);
assert.equal(
  resolveWhatsNewToShow({
    currentVersion: '0.4.2',
    lastSeenVersion: '0.4.1',
    onboardingDone: true,
    collapsed: true,
    bundledNotes: bundled
  }),
  null,
  'must not pop up while drawer is collapsed/autostart-hidden'
);
assert.equal(
  resolveWhatsNewToShow({
    currentVersion: '0.4.2',
    lastSeenVersion: 'v0.4.2',
    onboardingDone: true,
    collapsed: false,
    bundledNotes: bundled
  }),
  null,
  'must not re-show once current version is already seen'
);
const triggered = resolveWhatsNewToShow({
  currentVersion: '0.4.2',
  lastSeenVersion: '0.4.1',
  onboardingDone: true,
  collapsed: false,
  bundledNotes: bundled
});
assert.equal(triggered?.version, '0.4.2');

const legacyUpgrade = resolveWhatsNewToShow({
  currentVersion: '0.4.2',
  lastSeenVersion: null,
  onboardingDone: true,
  collapsed: false,
  bundledNotes: bundled
});
assert.equal(legacyUpgrade?.version, '0.4.2');

// Suite 6: Real CHANGELOG.md parses cleanly with zero raw markdown markers left in titles
const changelogText = fs.readFileSync(path.join(repoRoot, 'CHANGELOG.md'), 'utf8');
const firstSectionMatch = /^##\s+\[([^\]]+)\][^\n]*\n([\s\S]*?)(?=^##\s+\[|\Z)/m.exec(changelogText);
assert.ok(firstSectionMatch, 'CHANGELOG.md must have at least one version section');
const realSections = parseReleaseNotesMarkdown(firstSectionMatch[2]);
assert.ok(realSections.length >= 1, 'latest CHANGELOG section must parse into at least 1 UI card');
for (const sec of realSections) {
  assert.ok(!sec.title.startsWith('#'), 'section title must not keep raw # prefix');
}

console.log('[releaseNotes-regressions] ALL PASS (6 suites)');
