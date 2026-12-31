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
  CLIPBOARD_PEEK_COLLAPSE_MS,
  INITIAL_PURGE_CONFIRM_STATE,
  PURGE_CONFIRM_TIMEOUT_MS,
  TRASH_SEARCH_THRESHOLD,
  canExecuteClipboardPeekCollapse,
  evaluatePurgeConfirmClick,
  filterHistoryNotes,
  isPurgeArmed,
  resetPurgeConfirm,
  resolveClipboardFeedbackPlan,
  shouldShowTrashSearch,
  summarizeHistoryNotes
} = await import('../src/lib/utils/archiveFilter.ts');

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const repoRoot = path.resolve(__dirname, '..');

// Anchor: Wednesday 2026-12-30 15:30:00 local time
const NOW = new Date(2026, 11, 30, 15, 30, 0, 0).getTime();
const HOUR = 60 * 60 * 1000;
const DAY = 24 * HOUR;

function makeNote(overrides = {}) {
  return {
    id: overrides.id ?? 'note-1',
    groupId: overrides.groupId ?? null,
    title: overrides.title ?? '测试便签',
    content: overrides.content ?? '',
    isDone: overrides.isDone ?? false,
    doneAt: overrides.doneAt ?? (overrides.isDone ? NOW - HOUR : null),
    isPinned: overrides.isPinned ?? false,
    isMenubarPinned: false,
    isArchived: overrides.isArchived ?? false,
    isPrivate: overrides.isPrivate ?? false,
    sortOrder: 0,
    remindAt: null,
    remindRepeat: null,
    createdAt: overrides.createdAt ?? NOW - HOUR,
    updatedAt: overrides.updatedAt ?? NOW - HOUR,
    deletedAt: overrides.deletedAt ?? null,
    version: 1,
    deviceId: 'local',
    syncStatus: 'synced'
  };
}

// 1. filterHistoryNotes: scope filtering (default completed excludes in-progress)
{
  const notes = [
    makeNote({ id: 'n-active', isDone: false, isArchived: false, createdAt: NOW - 10 * 60_000 }),
    makeNote({ id: 'n-done', isDone: true, isArchived: false, createdAt: NOW - 2 * HOUR }),
    makeNote({ id: 'n-archived', isDone: true, isArchived: true, createdAt: NOW - DAY }),
    makeNote({ id: 'n-archived-undone', isDone: false, isArchived: true, createdAt: NOW - 2 * DAY })
  ];

  // Default 'completed': only done or archived, sorted descending by createdAt
  const completed = filterHistoryNotes(notes, {
    rangeKind: 'all',
    scope: 'completed',
    nowAnchor: NOW
  });
  assert.deepEqual(
    completed.map((n) => n.id),
    ['n-done', 'n-archived', 'n-archived-undone'],
    'Default completed scope must exclude active unarchived notes and sort newest first'
  );

  // 'all': includes active + done + archived
  const all = filterHistoryNotes(notes, {
    rangeKind: 'all',
    scope: 'all',
    nowAnchor: NOW
  });
  assert.deepEqual(
    all.map((n) => n.id),
    ['n-active', 'n-done', 'n-archived', 'n-archived-undone']
  );

  // 'archived': only archived
  const archivedOnly = filterHistoryNotes(notes, {
    rangeKind: 'all',
    scope: 'archived',
    nowAnchor: NOW
  });
  assert.deepEqual(
    archivedOnly.map((n) => n.id),
    ['n-archived', 'n-archived-undone']
  );
}

// 2. filterHistoryNotes: time range boundaries (today / week / 30d / all)
{
  const todayMorning = new Date(2026, 11, 30, 8, 0, 0, 0).getTime(); // Wed (today)
  const mondayMorning = new Date(2026, 11, 28, 9, 0, 0, 0).getTime(); // Mon (same week)
  const prevSundayNight = new Date(2026, 11, 27, 23, 59, 0, 0).getTime(); // Sun (last week)
  const day29Ago = new Date(2026, 11, 1, 0, 0, 0, 0).getTime(); // Start of 30d window
  const day31Ago = new Date(2026, 10, 30, 23, 59, 59, 0).getTime(); // Outside 30d window

  const notes = [
    makeNote({ id: 'today', isDone: true, createdAt: todayMorning }),
    makeNote({ id: 'mon', isDone: true, createdAt: mondayMorning }),
    makeNote({ id: 'sun', isArchived: true, createdAt: prevSundayNight }),
    makeNote({ id: 'd29', isArchived: true, createdAt: day29Ago }),
    makeNote({ id: 'd31', isArchived: true, createdAt: day31Ago })
  ];

  assert.deepEqual(
    filterHistoryNotes(notes, { rangeKind: 'today', scope: 'completed', nowAnchor: NOW }).map(
      (n) => n.id
    ),
    ['today']
  );
  assert.deepEqual(
    filterHistoryNotes(notes, { rangeKind: 'week', scope: 'completed', nowAnchor: NOW }).map(
      (n) => n.id
    ),
    ['today', 'mon']
  );
  assert.deepEqual(
    filterHistoryNotes(notes, { rangeKind: '30d', scope: 'completed', nowAnchor: NOW }).map(
      (n) => n.id
    ),
    ['today', 'mon', 'sun', 'd29']
  );
  assert.deepEqual(
    filterHistoryNotes(notes, { rangeKind: 'all', scope: 'completed', nowAnchor: NOW }).map(
      (n) => n.id
    ),
    ['today', 'mon', 'sun', 'd29', 'd31']
  );
}

// 3. summarizeHistoryNotes & shouldShowTrashSearch
{
  const stats = summarizeHistoryNotes([
    { isDone: false, isArchived: false },
    { isDone: true, isArchived: false },
    { isDone: false, isArchived: true }
  ]);
  assert.deepEqual(stats, { total: 3, done: 2, active: 1 });

  assert.equal(TRASH_SEARCH_THRESHOLD, 5);
  assert.equal(shouldShowTrashSearch(0, ''), false);
  assert.equal(shouldShowTrashSearch(5, ''), false);
  assert.equal(shouldShowTrashSearch(6, ''), true);
  assert.equal(shouldShowTrashSearch(2, '关键词'), true);
  assert.equal(shouldShowTrashSearch(2, '   '), false);
}

// 4. Single-item trash purge two-step confirmation state machine
{
  assert.equal(PURGE_CONFIRM_TIMEOUT_MS, 3000);
  let state = INITIAL_PURGE_CONFIRM_STATE;

  // First click arms note-a
  const r1 = evaluatePurgeConfirmClick(state, 'note-a', 10_000);
  assert.equal(r1.action, 'arm');
  state = r1.nextState;
  assert.equal(isPurgeArmed(state, 'note-a', 10_500), true);
  assert.equal(isPurgeArmed(state, 'note-b', 10_500), false);

  // Second click within 3s confirms and resets
  const r2 = evaluatePurgeConfirmClick(state, 'note-a', 12_999);
  assert.equal(r2.action, 'confirm');
  state = r2.nextState;
  assert.equal(isPurgeArmed(state, 'note-a', 12_999), false);

  // Arm note-a then let 3s expire -> next click must re-arm, NOT confirm
  const r3 = evaluatePurgeConfirmClick(state, 'note-a', 20_000);
  assert.equal(r3.action, 'arm');
  state = r3.nextState;
  assert.equal(isPurgeArmed(state, 'note-a', 23_000), false, 'Exact timeout boundary must expire');
  const r4 = evaluatePurgeConfirmClick(state, 'note-a', 23_000);
  assert.equal(r4.action, 'arm');
  state = r4.nextState;

  // Clicking another note transfers arm state cleanly
  const r5 = evaluatePurgeConfirmClick(state, 'note-b', 23_500);
  assert.equal(r5.action, 'arm');
  state = r5.nextState;
  assert.equal(isPurgeArmed(state, 'note-a', 23_600), false);
  assert.equal(isPurgeArmed(state, 'note-b', 23_600), true);

  // Explicit reset clears state
  state = resetPurgeConfirm();
  assert.deepEqual(state, { armedId: null, armedAt: null });
}

// 5. resolveClipboardFeedbackPlan: empty / duplicate / created / sticky / collapsed peek auto-collapse
{
  assert.equal(CLIPBOARD_PEEK_COLLAPSE_MS, 3600);

  // 5a. Empty clipboard
  const emptyPlan = resolveClipboardFeedbackPlan({
    ok: false,
    kind: 'empty',
    noteId: null,
    title: null,
    openedSticky: false,
    message: ''
  });
  assert.equal(emptyPlan.status, 'empty');
  assert.equal(emptyPlan.shouldRefresh, false);
  assert.equal(emptyPlan.shouldSchedulePeekCollapse, false);
  assert.equal(emptyPlan.actionKind, 'none');

  // 5b. Duplicate in drawer while drawer was collapsed (docked & unpinned) -> 3.6s auto-collapse + locate action
  const dupDrawerCollapsed = resolveClipboardFeedbackPlan(
    {
      ok: true,
      kind: 'text',
      noteId: 'n-dup-1',
      title: '核对本周发版清单',
      openedSticky: false,
      duplicate: true,
      drawerWasCollapsed: true,
      message: ''
    },
    { pinned: false, docked: true, edgeDockEnabled: true }
  );
  assert.equal(dupDrawerCollapsed.status, 'duplicate-drawer');
  assert.equal(dupDrawerCollapsed.toastMessage.includes('已在清单中，未重复添加'), true);
  assert.equal(dupDrawerCollapsed.actionKind, 'locate');
  assert.equal(dupDrawerCollapsed.actionLabel, '定位');
  assert.equal(dupDrawerCollapsed.shouldPlaySound, false);
  assert.equal(dupDrawerCollapsed.shouldSchedulePeekCollapse, true);
  assert.equal(dupDrawerCollapsed.peekCollapseDelayMs, 3600);

  // 5c. Duplicate already opened as sticky -> locate sticky copy, NO auto-collapse
  const dupSticky = resolveClipboardFeedbackPlan(
    {
      ok: true,
      kind: 'text',
      noteId: 'n-dup-2',
      title: '接口联调说明',
      openedSticky: true,
      duplicate: true,
      drawerWasCollapsed: true,
      message: ''
    },
    { pinned: false, docked: true, edgeDockEnabled: true }
  );
  assert.equal(dupSticky.status, 'duplicate-sticky');
  assert.equal(dupSticky.toastMessage.includes('已在清单中，已为你定位原便签'), true);
  assert.equal(dupSticky.actionKind, 'none');
  assert.equal(dupSticky.shouldSchedulePeekCollapse, false);

  // 5d. Newly created in drawer while collapsed -> 3.6s auto-collapse + tearoff action
  const createdCollapsed = resolveClipboardFeedbackPlan(
    {
      ok: true,
      kind: 'image',
      noteId: 'n-img-1',
      title: '截图备忘',
      openedSticky: false,
      duplicate: false,
      drawerWasCollapsed: true,
      message: ''
    },
    { pinned: false, docked: true, edgeDockEnabled: true }
  );
  assert.equal(createdCollapsed.status, 'created-drawer');
  assert.equal(createdCollapsed.toastMessage.includes('已存入剪贴板截图'), true);
  assert.equal(createdCollapsed.actionKind, 'tearoff');
  assert.equal(createdCollapsed.actionLabel, '撕到桌面');
  assert.equal(createdCollapsed.shouldPlaySound, true);
  assert.equal(createdCollapsed.shouldSchedulePeekCollapse, true);
  assert.equal(createdCollapsed.peekCollapseDelayMs, 3600);

  // 5e. Collapsed capture MUST NOT auto-collapse if drawer is pinned, undocked, or edge dock disabled
  const basePayload = {
    ok: true,
    kind: 'text',
    noteId: 'n-guard',
    title: '不自动收起',
    openedSticky: false,
    duplicate: false,
    drawerWasCollapsed: true,
    message: ''
  };
  assert.equal(
    resolveClipboardFeedbackPlan(basePayload, { pinned: true, docked: true }).shouldSchedulePeekCollapse,
    false
  );
  assert.equal(
    resolveClipboardFeedbackPlan(basePayload, { pinned: false, docked: false }).shouldSchedulePeekCollapse,
    false
  );
  assert.equal(
    resolveClipboardFeedbackPlan(basePayload, {
      pinned: false,
      docked: true,
      edgeDockEnabled: false
    }).shouldSchedulePeekCollapse,
    false
  );
  assert.equal(
    resolveClipboardFeedbackPlan(
      { ...basePayload, drawerWasCollapsed: false },
      { pinned: false, docked: true }
    ).shouldSchedulePeekCollapse,
    false
  );
}

// 6. canExecuteClipboardPeekCollapse runtime safety guard
{
  const idleContext = {
    collapsed: false,
    pinned: false,
    docked: true,
    edgeDockEnabled: true,
    drawerHovered: false,
    activePopover: 'none',
    expandedNoteId: null,
    openRowMenuNoteId: null,
    quickInput: '',
    isComposingInput: false,
    commandPaletteOpen: false,
    onboardingActive: false,
    updateModalOpen: false,
    whatsNewOpen: false,
    isDraggingDrawer: false,
    isResizing: false,
    expandPhase: 'idle'
  };

  assert.equal(canExecuteClipboardPeekCollapse(idleContext), true);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, drawerHovered: true }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, pinned: true }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, docked: false }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, activePopover: 'more' }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, expandedNoteId: 'n-1' }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, openRowMenuNoteId: 'n-1' }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, quickInput: '草稿' }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, commandPaletteOpen: true }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, onboardingActive: true }), false);
  assert.equal(canExecuteClipboardPeekCollapse({ ...idleContext, expandPhase: 'collapsing' }), false);
}

// 7. Static redline & architecture contract audit on refactored drawer files
{
  const drawerPath = path.resolve(repoRoot, 'src/entries/drawer/DrawerApp.svelte');
  const archivePath = path.resolve(repoRoot, 'src/entries/drawer/components/ArchiveView.svelte');
  const todoPath = path.resolve(repoRoot, 'src/entries/drawer/components/TodoItem.svelte');

  const drawerSrc = fs.readFileSync(drawerPath, 'utf8');
  const archiveSrc = fs.readFileSync(archivePath, 'utf8');
  const todoSrc = fs.readFileSync(todoPath, 'utf8');

  for (const [label, src] of [
    ['DrawerApp.svelte', drawerSrc],
    ['ArchiveView.svelte', archiveSrc],
    ['TodoItem.svelte', todoSrc]
  ]) {
    const css = [...src.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)]
      .map((m) => m[1])
      .join('\n')
      .replace(/\/\*[\s\S]*?\*\//g, '');
    assert.equal(
      /\banimation(?:-iteration-count)?\s*:[^;{}]*\binfinite\b/i.test(css),
      false,
      `${label} must NOT use infinite CSS animations`
    );
    assert.equal(
      /\bcolor-mix\s*\(|:has\s*\(|@property\b/.test(css),
      false,
      `${label} must stay Safari 15 compatible`
    );
  }

  // DrawerApp: 3-segment nav, no duplicate "历史归档与搜索" in more menu, peek collapse cleanup
  assert.equal(drawerSrc.includes('class="drawer-nav-bar"'), true);
  assert.equal(drawerSrc.includes('历史归档与搜索'), false);
  assert.equal(drawerSrc.includes('clipboardPeekCollapseTimer'), true);
  assert.equal(drawerSrc.includes('cancelClipboardPeekCollapse()'), true);

  // ArchiveView: unified mode prop, no inner archive-tab-bar / 返回清单, two-step purge confirmation
  assert.equal(archiveSrc.includes('archive-tab-bar'), false);
  assert.equal(archiveSrc.includes('返回清单'), false);
  assert.equal(archiveSrc.includes("mode = 'history'"), true);
  assert.equal(archiveSrc.includes('确认删？'), true);

  // TodoItem: preserves onboarding tearoff marker & privacy aria-label inside compact menu
  assert.equal(todoSrc.includes('data-onboarding-tearoff='), true);
  assert.equal(todoSrc.includes('showTearoffTip'), true);
  assert.equal(todoSrc.includes('class="row-more-menu"'), true);
  assert.equal(todoSrc.includes("note.isPrivate ? '取消隐私遮罩' : '开启隐私遮罩（防偷窥）'"), true);
}

console.log('[drawer-simplify-regressions] ALL PASS (7 suites)');
