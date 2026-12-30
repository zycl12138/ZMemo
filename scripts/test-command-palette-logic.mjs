import assert from 'node:assert/strict';
import fs from 'node:fs';
import { registerHooks } from 'node:module';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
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

const { buildDefaultPaletteActions, filterCommandPalette } = await import(
  '../src/lib/utils/commandPalette.ts'
);
const { SKIN_MANIFESTS } = await import('../src/lib/skins/registry.ts');

const NOW = new Date(2026, 11, 30, 11, 0, 0, 0).getTime();

const groups = [
  { id: 'g-work', name: '工作', color: '#5AC8FA', sortOrder: 0, createdAt: NOW - 100000, updatedAt: NOW - 100000, version: 1 },
  { id: 'g-life', name: '生活', color: '#FF7A90', sortOrder: 1, createdAt: NOW - 100000, updatedAt: NOW - 100000, version: 1 }
];

function makeNote(overrides) {
  return {
    id: overrides.id,
    groupId: overrides.groupId ?? null,
    title: overrides.title ?? '',
    content: overrides.content ?? '',
    isDone: overrides.isDone ?? false,
    doneAt: overrides.isDone ? NOW - 5000 : null,
    isPinned: overrides.isPinned ?? false,
    isMenubarPinned: false,
    isArchived: overrides.isArchived ?? false,
    sortOrder: 0,
    remindAt: overrides.remindAt ?? null,
    remindRepeat: null,
    createdAt: overrides.createdAt ?? NOW - 60000,
    updatedAt: overrides.updatedAt ?? NOW - 30000,
    deletedAt: overrides.deletedAt ?? null,
    version: 1,
    deviceId: 'local',
    syncStatus: 'synced'
  };
}

const defaultActions = buildDefaultPaletteActions({
  isMac: true,
  currentSkinId: 'aurora-glass',
  petVisible: true,
  clickThroughCount: 0,
  clipboardShortcut: 'CommandOrControl+Shift+V',
  clickThroughShortcut: 'Alt+Shift+T'
});

// 1. Default actions include all skin manifests & mark active skin with '当前'
{
  const skinActions = defaultActions.filter((a) => a.section === 'skins');
  assert.equal(skinActions.length, SKIN_MANIFESTS.length);
  const activeSkin = skinActions.find((a) => a.payload === 'aurora-glass');
  assert.ok(activeSkin);
  assert.equal(activeSkin.badge, '当前');
  const otherSkin = skinActions.find((a) => a.payload === 'cyber-neon');
  assert.equal(otherSkin?.badge, undefined);

  const clipAction = defaultActions.find((a) => a.actionId === 'clipboard-capture');
  assert.equal(clipAction?.shortcutHint, '⌘⇧V');
}

// 2. Empty query defaults: compact primary actions (<= 6), recent/pinned active notes (<= 6), skins hidden
{
  const sampleNotes = [
    makeNote({ id: 'n-done', title: '已完成旧任务', isDone: true, isPinned: true, updatedAt: NOW - 100 }),
    makeNote({ id: 'n-archived', title: '已归档任务', isArchived: true, updatedAt: NOW - 50 }),
    makeNote({ id: 'n-deleted', title: '已删除任务', deletedAt: NOW - 10, updatedAt: NOW - 10 }),
    makeNote({ id: 'n-pinned', title: '置顶需求评审', isPinned: true, updatedAt: NOW - 5000, groupId: 'g-work' }),
    makeNote({ id: 'n-recent-1', title: '最新普通便签', updatedAt: NOW - 1000, remindAt: NOW - 500 }),
    makeNote({ id: 'n-recent-2', title: '第二新便签', updatedAt: NOW - 2000 }),
    makeNote({ id: 'n-recent-3', title: '第三新便签', updatedAt: NOW - 3000 }),
    makeNote({ id: 'n-recent-4', title: '第四新便签', updatedAt: NOW - 4000 }),
    makeNote({ id: 'n-recent-5', title: '第五新便签', updatedAt: NOW - 6000 })
  ];

  const res = filterCommandPalette('', defaultActions, sampleNotes, groups, NOW);
  assert.equal(res.actions.length, 6);
  assert.equal(res.skins.length, 0, 'Skins must be hidden on empty query');
  assert.equal(res.notes.length, 6);
  assert.equal(res.totalMatchedNotes, 7, 'Excludes archived and deleted notes');
  assert.equal(res.notes[0].noteId, 'n-pinned', 'Active pinned note ranks first');
  assert.equal(res.notes[1].noteId, 'n-recent-1', 'Most recent active note ranks second');
  assert.equal(res.notes[1].isOverdue, true, 'Overdue active note flagged');
  assert.equal(res.notes[0].groupName, '工作');
  assert.equal(res.notes[0].groupColor, '#5AC8FA');
  assert.equal(res.notes.some((n) => n.noteId === 'n-archived' || n.noteId === 'n-deleted'), false);
  assert.equal(res.flat.length, res.actions.length + res.notes.length + res.skins.length);
}

// 3. Multi-token matching ('皮肤 极光', 'shortcut', '回收站')
{
  const skinRes = filterCommandPalette('皮肤 极光', defaultActions, [], groups, NOW);
  assert.equal(skinRes.skins.length, 1);
  assert.equal(skinRes.skins[0].actionId, 'switch-skin');
  assert.equal(skinRes.skins[0].payload, 'aurora-glass');
  assert.equal(skinRes.skins[0].badge, '当前');

  const shortcutRes = filterCommandPalette('shortcut', defaultActions, [], groups, NOW);
  assert.ok(shortcutRes.actions.length >= 1);
  assert.equal(shortcutRes.actions[0].actionId, 'open-settings-shortcuts');

  const trashRes = filterCommandPalette('回收站', defaultActions, [], groups, NOW);
  assert.equal(trashRes.actions.length, 1);
  assert.equal(trashRes.actions[0].actionId, 'open-trash');

  const allSkinRes = filterCommandPalette('skin', defaultActions, [], groups, NOW);
  assert.equal(allSkinRes.skins.length, 5, 'Skin results capped at 5');
}

// 4. Note ranking: exact/prefix title > substring title > body match; active/pinned > done
{
  const rankNotes = [
    makeNote({
      id: 'n-body-active',
      title: '其他事项',
      content: '<p>今天准备发版 <b>日报</b> 汇总</p>',
      updatedAt: NOW - 100
    }),
    makeNote({
      id: 'n-title-done',
      title: '日报',
      content: '已完成的日报',
      isDone: true,
      updatedAt: NOW - 200
    }),
    makeNote({
      id: 'n-title-prefix-active',
      title: '日报模板整理',
      content: '',
      updatedAt: NOW - 300
    }),
    makeNote({
      id: 'n-title-exact-active',
      title: '日报',
      content: '今日进展与风险',
      updatedAt: NOW - 400
    }),
    makeNote({
      id: 'n-body-done',
      title: '旧记录',
      content: '上周日报存档',
      isDone: true,
      updatedAt: NOW - 50
    })
  ];

  const res = filterCommandPalette('日报', defaultActions, rankNotes, groups, NOW);
  const ids = res.notes.map((n) => n.noteId);
  assert.deepEqual(ids, [
    'n-title-exact-active',
    'n-title-done',
    'n-title-prefix-active',
    'n-body-active',
    'n-body-done'
  ]);
  // Verify rich HTML was stripped cleanly in snippet
  const bodyActive = res.notes.find((n) => n.noteId === 'n-body-active');
  assert.equal(bodyActive?.snippet, '今天准备发版 日报 汇总');

  // Verify pinned active beats unpinned active for identical title match
  const tieNotes = [
    makeNote({ id: 'n-unpinned', title: '站会纪要', updatedAt: NOW - 100 }),
    makeNote({ id: 'n-pinned', title: '站会纪要', isPinned: true, updatedAt: NOW - 5000 })
  ];
  const tieRes = filterCommandPalette('站会纪要', defaultActions, tieNotes, groups, NOW);
  assert.deepEqual(
    tieRes.notes.map((n) => n.noteId),
    ['n-pinned', 'n-unpinned']
  );

  // Verify multi-token note matching across group + content
  const multiNotes = [
    makeNote({ id: 'n-match', title: '接口联调', content: '核对 token 刷新', groupId: 'g-work' }),
    makeNote({ id: 'n-miss', title: '接口联调', content: '买菜做饭', groupId: 'g-life' })
  ];
  const multiRes = filterCommandPalette('工作 token', defaultActions, multiNotes, groups, NOW);
  assert.deepEqual(
    multiRes.notes.map((n) => n.noteId),
    ['n-match']
  );
}

// 5. 1,500-note scale benchmark: capped output (<= 12 notes, <= 20 total rows) & fast (< 25 ms)
{
  const bigNotes = [];
  for (let i = 0; i < 1500; i += 1) {
    bigNotes.push(
      makeNote({
        id: `big-${i}`,
        groupId: i % 2 === 0 ? 'g-work' : 'g-life',
        title: i % 5 === 0 ? `发版检查清单 #${i}` : `常规事项记录 ${i}`,
        content:
          i % 7 === 0
            ? `<p>详情包含 <b>发版</b> 回归验证步骤 ${i}</p>`
            : `普通正文内容，包含关键字 发版 编号 ${i}`,
        isDone: i % 4 === 0,
        isPinned: i % 50 === 0,
        updatedAt: NOW - i * 1000
      })
    );
  }

  // Warmup once
  filterCommandPalette('发版', defaultActions, bigNotes, groups, NOW);

  const t0 = performance.now();
  const resSearch = filterCommandPalette('发版', defaultActions, bigNotes, groups, NOW);
  const elapsedSearchMs = performance.now() - t0;

  assert.equal(resSearch.notes.length, 12, 'Matched notes capped at 12');
  assert.ok(resSearch.totalMatchedNotes === 1500, 'Reports full matched count');
  assert.ok(resSearch.flat.length <= 20, `Rendered rows capped at <= 20 (got ${resSearch.flat.length})`);
  assert.ok(
    elapsedSearchMs < 25,
    `1,500-note search too slow: ${elapsedSearchMs.toFixed(2)}ms (expected < 25ms)`
  );

  // Also test broad single-char query matching actions + skins + notes simultaneously
  const t1 = performance.now();
  const resBroad = filterCommandPalette('a', defaultActions, bigNotes, groups, NOW);
  const elapsedBroadMs = performance.now() - t1;
  assert.ok(resBroad.actions.length <= 8);
  assert.ok(resBroad.skins.length <= 5);
  assert.ok(resBroad.notes.length <= 12);
  assert.ok(resBroad.flat.length <= 20, `Broad query flat rows capped at <= 20 (got ${resBroad.flat.length})`);
  assert.ok(
    elapsedBroadMs < 25,
    `1,500-note broad query too slow: ${elapsedBroadMs.toFixed(2)}ms`
  );

  const t2 = performance.now();
  const resEmpty = filterCommandPalette('', defaultActions, bigNotes, groups, NOW);
  const elapsedEmptyMs = performance.now() - t2;
  assert.equal(resEmpty.notes.length, 6);
  assert.equal(resEmpty.actions.length, 6);
  assert.equal(resEmpty.skins.length, 0);
  assert.ok(
    elapsedEmptyMs < 25,
    `1,500-note empty query too slow: ${elapsedEmptyMs.toFixed(2)}ms`
  );

  console.log(
    `[commandPalette-logic] ALL PASS (5 suites | 1,500 notes: search=${elapsedSearchMs.toFixed(2)}ms, empty=${elapsedEmptyMs.toFixed(2)}ms)`
  );
}
