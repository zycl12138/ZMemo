import assert from 'node:assert/strict';
import fs from 'node:fs';
import { registerHooks } from 'node:module';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

// Allow Node's native TypeScript execution to resolve extensionless relative TS imports
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (
      (specifier.startsWith('./') || specifier.startsWith('../')) &&
      !path.extname(specifier) &&
      context.parentURL?.startsWith('file:')
    ) {
      const parentDir = path.dirname(fileURLToPath(context.parentURL));
      const tsCandidate = path.resolve(parentDir, `${specifier}.ts`);
      if (fs.existsSync(tsCandidate)) {
        return {
          url: pathToFileURL(tsCandidate).href,
          shortCircuit: true
        };
      }
    }
    return nextResolve(specifier, context);
  }
});

const {
  PRIVACY_MASK_TITLE,
  PRIVACY_MASK_HINT,
  PRIVACY_MASK_COMPACT_HINT,
  isNotePrivate,
  shouldMaskNoteContent,
  formatPaletteNoteDisplay,
  buildNotePrivacyPatch
} = await import('../src/lib/utils/privacyMask.ts');

const { buildDefaultPaletteActions, filterCommandPalette } = await import(
  '../src/lib/utils/commandPalette.ts'
);

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const repoRoot = path.resolve(__dirname, '..');

const NOW = new Date(2026, 11, 30, 14, 0, 0, 0).getTime();

function makeNote(overrides) {
  return {
    id: overrides.id ?? 'note-1',
    groupId: overrides.groupId ?? null,
    title: overrides.title ?? '默认标题',
    content: overrides.content ?? '',
    isDone: overrides.isDone ?? false,
    doneAt: overrides.isDone ? NOW - 5000 : null,
    isPinned: overrides.isPinned ?? false,
    isMenubarPinned: false,
    isArchived: overrides.isArchived ?? false,
    isPrivate: overrides.isPrivate,
    sortOrder: 0,
    remindAt: overrides.remindAt ?? null,
    remindRepeat: null,
    createdAt: overrides.createdAt ?? NOW - 60000,
    updatedAt: overrides.updatedAt ?? NOW - 30000,
    deletedAt: overrides.deletedAt ?? null,
    version: overrides.version ?? 1,
    deviceId: 'local',
    syncStatus: 'synced'
  };
}

// 1. Constants and isNotePrivate
{
  assert.equal(PRIVACY_MASK_TITLE, '隐私备忘');
  assert.equal(PRIVACY_MASK_HINT, '隐私内容 · 悬停或点击查看');
  assert.equal(PRIVACY_MASK_COMPACT_HINT, '隐私内容 · 点击查看');

  assert.equal(isNotePrivate(null), false);
  assert.equal(isNotePrivate(undefined), false);
  assert.equal(isNotePrivate({}), false);
  assert.equal(isNotePrivate({ isPrivate: undefined }), false);
  assert.equal(isNotePrivate({ isPrivate: false }), false);
  assert.equal(isNotePrivate({ isPrivate: true }), true);
}

// 2. shouldMaskNoteContent state matrix (default / revealed / editing)
{
  assert.equal(shouldMaskNoteContent(true, false, false), true, 'Private note masked by default');
  assert.equal(shouldMaskNoteContent(true, true, false), false, 'Revealed private note shows plaintext');
  assert.equal(shouldMaskNoteContent(true, false, true), false, 'Editing private note shows plaintext');
  assert.equal(shouldMaskNoteContent(true, true, true), false, 'Editing + revealed shows plaintext');
  assert.equal(shouldMaskNoteContent(false, false, false), false, 'Public note never masked');
  assert.equal(shouldMaskNoteContent(false, true, false), false);
  assert.equal(shouldMaskNoteContent(false, false, true), false);
}

// 3. formatPaletteNoteDisplay prevents leaking sensitive title or snippet
{
  const publicDisplay = formatPaletteNoteDisplay(
    { title: '周会同步', isPrivate: false },
    '确认下周发版节奏'
  );
  assert.deepEqual(publicDisplay, {
    title: '周会同步',
    snippet: '确认下周发版节奏',
    masked: false
  });

  const legacyPublicDisplay = formatPaletteNoteDisplay(
    { title: '老数据无字段' },
    '正文摘要'
  );
  assert.deepEqual(legacyPublicDisplay, {
    title: '老数据无字段',
    snippet: '正文摘要',
    masked: false
  });

  const secretTitle = '银行卡密码 884812';
  const secretSnippet = 'PIN=991022 验证码不要外传';
  const privateDisplay = formatPaletteNoteDisplay(
    { title: secretTitle, isPrivate: true },
    secretSnippet
  );
  assert.deepEqual(privateDisplay, {
    title: '🔒 隐私备忘',
    snippet: '已开启隐私遮罩 · 打开后可临时查看',
    masked: true
  });
  assert.equal(privateDisplay.title.includes('884812'), false);
  assert.equal(privateDisplay.snippet.includes('991022'), false);
}

// 4. buildNotePrivacyPatch constructs optimistic-lock payload with baseIsPrivate
{
  const patchEnable = buildNotePrivacyPatch(
    { id: 'n-enable', version: 4, isPrivate: false },
    true
  );
  assert.deepEqual(patchEnable, {
    id: 'n-enable',
    isPrivate: true,
    expectedVersion: 4,
    baseIsPrivate: false
  });

  const patchDisable = buildNotePrivacyPatch(
    { id: 'n-disable', version: 9, isPrivate: true },
    false
  );
  assert.deepEqual(patchDisable, {
    id: 'n-disable',
    isPrivate: false,
    expectedVersion: 9,
    baseIsPrivate: true
  });

  const patchFromLegacy = buildNotePrivacyPatch(
    { id: 'n-legacy', version: 2, isPrivate: undefined },
    true
  );
  assert.deepEqual(patchFromLegacy, {
    id: 'n-legacy',
    isPrivate: true,
    expectedVersion: 2,
    baseIsPrivate: false
  });
}

// 5. Command palette masks private notes on both empty query and keyword search
{
  const groups = [
    {
      id: 'g-work',
      name: '工作',
      color: '#5AC8FA',
      sortOrder: 0,
      createdAt: NOW - 100000,
      updatedAt: NOW - 100000,
      version: 1
    }
  ];
  const actions = buildDefaultPaletteActions({
    isMac: true,
    currentSkinId: 'macos-native',
    petVisible: true,
    clickThroughCount: 0
  });
  const notes = [
    makeNote({
      id: 'n-secret',
      groupId: 'g-work',
      title: '生产服务器密钥',
      content: '<p>ssh-key <b>TOP_SECRET_TOKEN_9527</b></p>',
      isPrivate: true,
      isPinned: true,
      updatedAt: NOW - 1000
    }),
    makeNote({
      id: 'n-public',
      groupId: 'g-work',
      title: '普通迭代排期',
      content: '<p>公开讨论内容</p>',
      isPrivate: false,
      updatedAt: NOW - 2000
    })
  ];

  // Empty query lists recent private note with masked title & snippet
  const emptyRes = filterCommandPalette('', actions, notes, groups, NOW);
  const secretRowEmpty = emptyRes.notes.find((n) => n.noteId === 'n-secret');
  assert.ok(secretRowEmpty, 'Private note appears in recent palette list');
  assert.equal(secretRowEmpty.isPrivate, true);
  assert.equal(secretRowEmpty.title, '🔒 隐私备忘');
  assert.equal(secretRowEmpty.snippet, '已开启隐私遮罩 · 打开后可临时查看');
  assert.equal(secretRowEmpty.title.includes('密钥'), false);
  assert.equal(secretRowEmpty.snippet.includes('TOP_SECRET_TOKEN_9527'), false);

  // Title search matches private note by title but NEVER echoes title or body plaintext
  const titleSearchRes = filterCommandPalette('服务器密钥', actions, notes, groups, NOW);
  assert.equal(titleSearchRes.notes.length, 1);
  assert.equal(titleSearchRes.notes[0].noteId, 'n-secret');
  assert.equal(titleSearchRes.notes[0].isPrivate, true);
  assert.equal(titleSearchRes.notes[0].title, '🔒 隐私备忘');
  assert.equal(titleSearchRes.notes[0].snippet, '已开启隐私遮罩 · 打开后可临时查看');

  // Body-only secret token must NOT be probed/leaked via command palette search
  const bodyProbeRes = filterCommandPalette('TOP_SECRET_TOKEN_9527', actions, notes, groups, NOW);
  assert.equal(
    bodyProbeRes.notes.some((n) => n.noteId === 'n-secret'),
    false,
    'Private note body content must not match or leak via command palette'
  );
}

// 6. Static performance & Safari 15 redline audit of PrivacyMaskCover.svelte
{
  const coverPath = path.resolve(repoRoot, 'src/lib/components/PrivacyMaskCover.svelte');
  const src = fs.readFileSync(coverPath, 'utf8');
  const styleMatches = [...src.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)];
  assert.ok(styleMatches.length >= 1, 'PrivacyMaskCover.svelte must contain a <style> block');
  const css = styleMatches
    .map((m) => m[1])
    .join('\n')
    .replace(/\/\*[\s\S]*?\*\//g, '');

  assert.equal(
    /\bblur\s*\(/i.test(css),
    false,
    'PrivacyMaskCover.svelte must NOT use CSS blur()'
  );
  assert.equal(
    /\b(?:-webkit-)?backdrop-filter\s*:/i.test(css),
    false,
    'PrivacyMaskCover.svelte must NOT use backdrop-filter'
  );
  assert.equal(
    /\banimation(?:-iteration-count)?\s*:[^;{}]*\binfinite\b/i.test(css),
    false,
    'PrivacyMaskCover.svelte must NOT use infinite CSS animations'
  );
  assert.equal(
    /\bcolor-mix\s*\(|:has\s*\(|@property\b/.test(css),
    false,
    'PrivacyMaskCover.svelte must stay Safari 15 compatible'
  );
  assert.equal(
    /repeating-linear-gradient\s*\(/.test(css),
    true,
    'PrivacyMaskCover.svelte must render static repeating-linear-gradient stripes'
  );
  assert.equal(
    src.includes('data-privacy-masked='),
    true,
    'PrivacyMaskCover.svelte must expose data-privacy-masked attribute'
  );
  assert.equal(
    src.includes('clearTimeout'),
    true,
    'PrivacyMaskCover.svelte must clear hover reveal timers cleanly'
  );
}

console.log('[privacyMask-regressions] ALL PASS (6 suites)');
