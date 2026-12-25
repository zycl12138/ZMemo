import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

import {
  formatDayGroupTitle,
  formatRecordedAtLabel,
  formatShortDateTime,
  resolveArchiveRangeMinMs,
  startOfLocalDayMs,
  startOfLocalDayOffsetMs,
  toLocalDayKey
} from '../src/lib/utils/format.ts';
import {
  buildNoteUpdatePatch,
  createNoteEditDraft,
  createNoteEditSnapshot,
  formatNoteConflictMessage,
  formatRemindInputValue,
  getDirtyNoteFields,
  isNoteConflictError,
  reconcileAfterSaveResponse,
  resolveDraftRemindAt,
  syncNoteEditStateWithRemote
} from '../src/lib/utils/notePatch.ts';
import {
  computeNextDayCheckDelayMs,
  createLocalDayWatcher,
  msUntilNextLocalMidnight
} from '../src/lib/utils/dayClock.ts';
import {
  evaluateDrawerDraftSafety,
  evaluateStickyDraftSafety,
  formatUpdateDeferredMessage,
  isUpdateDeferredError,
  probeWindowsDraftSafety
} from '../src/lib/utils/updateGuard.ts';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const TZ_MODE = process.env.ZMEMO_TZ_TEST_MODE || '';

function runTimezoneSpecificAssertions(tzName) {
  if (tzName === 'America/New_York') {
    // 2026-03-08 is US DST spring-forward (23-hour day: 02:00 jumps to 03:00).
    // On 2026-03-09 10:00 EDT, yesterday MUST be 2026-03-08 (NOT 2026-03-07).
    const mar09Noon = new Date(2026, 2, 9, 10, 0, 0, 0).getTime();
    const mar08Start = new Date(2026, 2, 8, 0, 0, 0, 0).getTime();
    const mar08Late = new Date(2026, 2, 8, 23, 30, 0, 0).getTime();
    const mar07Late = new Date(2026, 2, 7, 23, 30, 0, 0).getTime();

    assert.equal(toLocalDayKey(startOfLocalDayOffsetMs(mar09Noon, -1)), '2026-03-08');
    assert.equal(startOfLocalDayOffsetMs(mar09Noon, -1), mar08Start);

    // Day group title: 2026-03-08 is "昨天", 2026-03-07 is "3月7日"
    const mar08Title = formatDayGroupTitle('2026-03-08', mar09Noon);
    const mar07Title = formatDayGroupTitle('2026-03-07', mar09Noon);
    assert.equal(mar08Title.primary, '昨天');
    assert.equal(mar07Title.primary, '3月7日');

    // Recorded-at label: Mar 8 23:30 is "记于 昨天 23:30"; Mar 7 23:30 must NOT be "昨天"
    assert.equal(formatRecordedAtLabel(mar08Late, mar09Noon), '记于 昨天 23:30');
    assert.equal(formatRecordedAtLabel(mar07Late, mar09Noon), '记于 3/7 23:30');

    // Archive 7d/30d across spring-forward: exact local calendar midnight
    assert.equal(
      resolveArchiveRangeMinMs('7d', mar09Noon),
      new Date(2026, 2, 3, 0, 0, 0, 0).getTime()
    );
    assert.equal(
      resolveArchiveRangeMinMs('30d', mar09Noon),
      new Date(2026, 1, 8, 0, 0, 0, 0).getTime()
    );
    // 2026-03-02 23:30 EST must NOT leak into 7d on 2026-03-09 EDT
    const mar02Late = new Date(2026, 2, 2, 23, 30, 0, 0).getTime();
    assert.ok(mar02Late < resolveArchiveRangeMinMs('7d', mar09Noon));

    // Fall-back DST (2026-11-01 is 25-hour day): on 2026-11-02, Nov 1 00:30 MUST still be "昨天"
    const nov02Noon = new Date(2026, 10, 2, 12, 0, 0, 0).getTime();
    const nov01Early = new Date(2026, 10, 1, 0, 30, 0, 0).getTime();
    assert.equal(toLocalDayKey(startOfLocalDayOffsetMs(nov02Noon, -1)), '2026-11-01');
    assert.equal(formatRecordedAtLabel(nov01Early, nov02Noon), '记于 昨天 00:30');
    assert.equal(formatDayGroupTitle('2026-11-01', nov02Noon).primary, '昨天');
    assert.equal(
      resolveArchiveRangeMinMs('7d', nov02Noon),
      new Date(2026, 9, 27, 0, 0, 0, 0).getTime()
    );

    // Midnight watcher across 23h DST day: from 2026-03-08 00:00 EST to 2026-03-09 00:00 EDT is 23h
    assert.equal(msUntilNextLocalMidnight(mar08Start), 23 * 3_600_000);
    return;
  }

  if (tzName === 'Asia/Taipei') {
    const mar09Noon = new Date(2026, 2, 9, 10, 0, 0, 0).getTime();
    const mar08Start = new Date(2026, 2, 8, 0, 0, 0, 0).getTime();
    const mar08Late = new Date(2026, 2, 8, 23, 30, 0, 0).getTime();
    const mar07Late = new Date(2026, 2, 7, 23, 30, 0, 0).getTime();

    assert.equal(toLocalDayKey(startOfLocalDayOffsetMs(mar09Noon, -1)), '2026-03-08');
    assert.equal(startOfLocalDayOffsetMs(mar09Noon, -1), mar08Start);
    assert.equal(formatDayGroupTitle('2026-03-08', mar09Noon).primary, '昨天');
    assert.equal(formatDayGroupTitle('2026-03-07', mar09Noon).primary, '3月7日');
    assert.equal(formatRecordedAtLabel(mar08Late, mar09Noon), '记于 昨天 23:30');
    assert.equal(formatRecordedAtLabel(mar07Late, mar09Noon), '记于 3/7 23:30');
    assert.equal(
      resolveArchiveRangeMinMs('7d', mar09Noon),
      new Date(2026, 2, 3, 0, 0, 0, 0).getTime()
    );
    assert.equal(
      resolveArchiveRangeMinMs('30d', mar09Noon),
      new Date(2026, 1, 8, 0, 0, 0, 0).getTime()
    );
    assert.equal(msUntilNextLocalMidnight(mar08Start), 24 * 3_600_000);
    return;
  }

  throw new Error(`Unsupported TZ mode: ${tzName}`);
}

async function runCoreAssertions() {
  // 1. Multi-window snapshot field-level patch + unrelated merge + same-field conflict
  const baseNote = {
    id: 'note_1',
    version: 1,
    title: '原标题',
    content: '原正文',
    groupId: 'grp_work',
    remindAt: null
  };
  const snap = createNoteEditSnapshot(baseNote);
  const draft = createNoteEditDraft(baseNote);

  // User edits ONLY content in Drawer/Sticky
  draft.content = '新正文';
  const patchContentOnly = buildNoteUpdatePatch(baseNote.id, draft, snap);
  assert.deepEqual(patchContentOnly, {
    id: 'note_1',
    content: '新正文',
    expectedVersion: 1,
    baseContent: '原正文'
  });
  assert.equal(patchContentOnly.title, undefined, 'untouched title must NOT be submitted');
  assert.equal(patchContentOnly.groupId, undefined, 'untouched groupId must NOT be submitted');

  // Remote window edits ONLY title (unrelated field) -> auto-sync refreshes title, keeps local content draft
  const remoteUnrelated = createNoteEditSnapshot({
    ...baseNote,
    version: 2,
    title: '另一窗口新标题'
  });
  const syncedUnrelated = syncNoteEditStateWithRemote(draft, snap, remoteUnrelated);
  assert.equal(syncedUnrelated.draft.title, '另一窗口新标题');
  assert.equal(syncedUnrelated.draft.content, '新正文');
  assert.equal(syncedUnrelated.snapshot.title, '另一窗口新标题');
  assert.equal(syncedUnrelated.snapshot.content, '原正文');
  assert.deepEqual(syncedUnrelated.remoteConflictingFields, []);

  // Patch after unrelated sync still only sends content with original baseContent
  const patchAfterSync = buildNoteUpdatePatch(
    baseNote.id,
    syncedUnrelated.draft,
    syncedUnrelated.snapshot
  );
  assert.deepEqual(patchAfterSync, {
    id: 'note_1',
    content: '新正文',
    expectedVersion: 1,
    baseContent: '原正文'
  });

  // Remote window edits SAME field (content) -> preserves local draft & flags conflict
  const remoteConflict = createNoteEditSnapshot({
    ...baseNote,
    version: 3,
    title: '另一窗口新标题',
    content: '另一窗口改的正文'
  });
  const syncedConflict = syncNoteEditStateWithRemote(
    syncedUnrelated.draft,
    syncedUnrelated.snapshot,
    remoteConflict
  );
  assert.equal(syncedConflict.draft.content, '新正文', 'local draft must be preserved on conflict');
  assert.deepEqual(syncedConflict.remoteConflictingFields, ['content']);

  // Force overwrite omits expectedVersion/base* but STILL only patches modified fields
  const forcePatch = buildNoteUpdatePatch(
    baseNote.id,
    syncedConflict.draft,
    syncedConflict.snapshot,
    { force: true }
  );
  assert.deepEqual(forcePatch, {
    id: 'note_1',
    content: '新正文'
  });
  assert.equal(forcePatch.title, undefined);

  // Conflict error detection helpers
  assert.equal(isNoteConflictError('NOTE_CONFLICT: 该备忘的内容已在其他窗口修改'), true);
  assert.equal(
    formatNoteConflictMessage(new Error('NOTE_CONFLICT: 该备忘的内容已在其他窗口修改')),
    '该备忘的内容已在其他窗口修改'
  );
  assert.equal(isNoteConflictError('network timeout'), false);

  // 1b. Sub-minute reminder precision (e.g. 10:00:41.125 from Date.now() + 10min):
  // untouched minute-level input MUST preserve exact ms precision across dirty-check,
  // title-only save, remote merge, remount, and auto-update draft safety.
  {
    const subMinRemindAt = new Date(2026, 2, 9, 10, 0, 41, 125).getTime();
    const remindNote = {
      id: 'note_remind_ms',
      version: 4,
      title: '喝水提醒',
      content: '正文',
      groupId: null,
      remindAt: subMinRemindAt
    };
    const remindSnap = createNoteEditSnapshot(remindNote);
    const minuteInputStr = formatRemindInputValue(subMinRemindAt);
    assert.equal(minuteInputStr, '2026-03-09T10:00');

    // Untouched minute input resolves to exact snapshot ms -> NOT dirty, update guard stays safe
    const resolvedUntouched = resolveDraftRemindAt(minuteInputStr, remindSnap.remindAt);
    assert.equal(resolvedUntouched, subMinRemindAt);
    const untouchedDraft = {
      title: remindNote.title,
      content: remindNote.content,
      groupId: remindNote.groupId,
      remindAt: resolvedUntouched
    };
    assert.deepEqual(getDirtyNoteFields(untouchedDraft, remindSnap), []);
    assert.equal(
      evaluateDrawerDraftSafety({
        onboardingActive: false,
        isComposingInput: false,
        quickInput: '',
        expandedNoteDirty: getDirtyNoteFields(untouchedDraft, remindSnap).length > 0
      }).safe,
      true
    );

    // Editing ONLY title must NOT touch or truncate remindAt
    const titleOnlyPatch = buildNoteUpdatePatch(
      remindNote.id,
      { ...untouchedDraft, title: '改了标题但没改提醒' },
      remindSnap
    );
    assert.deepEqual(titleOnlyPatch, {
      id: 'note_remind_ms',
      title: '改了标题但没改提醒',
      expectedVersion: 4,
      baseTitle: '喝水提醒'
    });
    assert.equal(titleOnlyPatch.remindAt, undefined);
    assert.equal(titleOnlyPatch.baseRemindAt, undefined);

    // Remote window changes remindAt (even within the same minute) while local only edited title:
    // untouched remindAt syncs cleanly with ZERO false conflict
    const remoteRemindMs = new Date(2026, 2, 9, 10, 0, 55, 0).getTime();
    const mergedRemind = syncNoteEditStateWithRemote(
      { ...untouchedDraft, title: '改了标题但没改提醒' },
      remindSnap,
      createNoteEditSnapshot({ ...remindNote, version: 5, remindAt: remoteRemindMs })
    );
    assert.deepEqual(mergedRemind.remoteConflictingFields, []);
    assert.equal(mergedRemind.draft.remindAt, remoteRemindMs);
    assert.equal(mergedRemind.snapshot.remindAt, remoteRemindMs);

    // Explicitly changing minute input to 10:15 or clearing to "" marks remindAt dirty with exact baseRemindAt
    const changedRemindMs = resolveDraftRemindAt('2026-03-09T10:15', remindSnap.remindAt);
    assert.equal(changedRemindMs, new Date(2026, 2, 9, 10, 15, 0, 0).getTime());
    const changedPatch = buildNoteUpdatePatch(
      remindNote.id,
      { ...untouchedDraft, remindAt: changedRemindMs },
      remindSnap
    );
    assert.deepEqual(changedPatch, {
      id: 'note_remind_ms',
      remindAt: changedRemindMs,
      expectedVersion: 4,
      baseRemindAt: subMinRemindAt
    });
    assert.equal(resolveDraftRemindAt('', remindSnap.remindAt), null);
  }

  // 1c. In-flight save response reconciliation (StickyApp & TodoItem):
  // never clobber new edits typed while a request is in flight, and never lose real remote conflicts.
  {
    const base = {
      id: 'note_inflight',
      version: 1,
      title: '原标题',
      content: '原正文',
      groupId: null,
      remindAt: null
    };
    const submittedSnap = createNoteEditSnapshot(base);

    // Case A: title-only save in flight while user starts typing content -> preserves new content
    const submittedTitleOnly = { ...createNoteEditDraft(base), title: '新标题' };
    const liveWhileTitleInFlight = { ...submittedTitleOnly, content: '等待期间新输的正文' };
    const serverAfterTitle = { ...base, version: 2, title: '新标题', content: '原正文' };
    const recA = reconcileAfterSaveResponse(
      liveWhileTitleInFlight,
      submittedTitleOnly,
      submittedSnap,
      serverAfterTitle,
      ['title'],
      ['title', 'content']
    );
    assert.equal(recA.draft.title, '新标题');
    assert.equal(recA.draft.content, '等待期间新输的正文', 'new content typed during title save must be preserved');
    assert.equal(recA.snapshot.version, 2);
    assert.equal(recA.snapshot.content, '原正文');
    assert.equal(recA.hasPostSubmitEdits, true);
    assert.deepEqual(recA.remoteConflictingFields, []);
    // Follow-up patch cleanly submits only the new content against v2
    assert.deepEqual(
      buildNoteUpdatePatch(base.id, recA.draft, recA.snapshot, { fields: ['title', 'content'] }),
      {
        id: 'note_inflight',
        content: '等待期间新输的正文',
        expectedVersion: 2,
        baseContent: '原正文'
      }
    );

    // Case B (reverse): content-only save in flight while user edits title -> preserves new title
    const submittedContentOnly = { ...createNoteEditDraft(base), content: '新正文' };
    const liveWhileContentInFlight = { ...submittedContentOnly, title: '等待期间新输的标题' };
    const serverAfterContent = { ...base, version: 2, title: '原标题', content: '新正文' };
    const recB = reconcileAfterSaveResponse(
      liveWhileContentInFlight,
      submittedContentOnly,
      submittedSnap,
      serverAfterContent,
      ['content'],
      ['title', 'content']
    );
    assert.equal(recB.draft.title, '等待期间新输的标题', 'new title typed during content save must be preserved');
    assert.equal(recB.draft.content, '新正文');
    assert.equal(recB.snapshot.title, '原标题');
    assert.equal(recB.hasPostSubmitEdits, true);
    assert.deepEqual(recB.remoteConflictingFields, []);

    // Case C: real remote conflict during flight — title-only save merges on server with Window B's
    // content edit ("远端正文"), while local user also typed "本地新正文" during flight.
    // Must preserve local draft, keep pre-conflict base/version, and report real remote conflict!
    const serverWithRemoteContent = {
      ...base,
      version: 3,
      title: '新标题',
      content: '远端正文'
    };
    const recConflict = reconcileAfterSaveResponse(
      { ...submittedTitleOnly, content: '本地新正文' },
      submittedTitleOnly,
      submittedSnap,
      serverWithRemoteContent,
      ['title'],
      ['title', 'content']
    );
    assert.equal(recConflict.draft.title, '新标题');
    assert.equal(recConflict.draft.content, '本地新正文');
    assert.deepEqual(recConflict.remoteConflictingFields, ['content']);
    assert.equal(recConflict.snapshot.content, '原正文', 'must retain pre-conflict baseContent');
    assert.equal(recConflict.snapshot.version, 1, 'must NOT advance expectedVersion past unseen remote conflict');
    assert.equal(recConflict.hasPostSubmitEdits, true);

    // Case D: TodoItem user kept typing title while title save was in flight -> preserves new title
    // and marks hasPostSubmitEdits=true so editor stays open and pin/toggle-done does not switch lists
    const recPostTitle = reconcileAfterSaveResponse(
      { ...submittedTitleOnly, title: '新标题+补充' },
      submittedTitleOnly,
      submittedSnap,
      serverAfterTitle,
      ['title']
    );
    assert.equal(recPostTitle.draft.title, '新标题+补充');
    assert.equal(recPostTitle.snapshot.title, '新标题');
    assert.equal(recPostTitle.snapshot.version, 2);
    assert.equal(recPostTitle.hasPostSubmitEdits, true);
    assert.deepEqual(recPostTitle.remoteConflictingFields, []);
  }

  // 2. Auto-update cross-window draft safety (drawer + sticky note + compose quickAdd + timeout)
  assert.equal(
    evaluateDrawerDraftSafety({
      onboardingActive: false,
      isComposingInput: false,
      quickInput: '',
      expandedNoteDirty: false
    }).safe,
    true
  );
  assert.equal(
    evaluateDrawerDraftSafety({
      onboardingActive: false,
      isComposingInput: false,
      quickInput: '正在输入',
      expandedNoteDirty: false
    }).safe,
    false
  );
  assert.equal(
    evaluateStickyDraftSafety({
      singleDirty: false,
      hasSaveTimer: false,
      singleSaveInFlight: false,
      hasSaveError: false,
      quickAdd: '速记草稿',
      isComposing: false,
      hasRemindEditing: false
    }).safe,
    false
  );
  assert.equal(
    evaluateStickyDraftSafety({
      singleDirty: true,
      hasSaveTimer: false,
      singleSaveInFlight: false,
      hasSaveError: false,
      quickAdd: '',
      isComposing: false,
      hasRemindEditing: false
    }).safe,
    false
  );
  assert.equal(
    evaluateStickyDraftSafety({
      singleDirty: false,
      hasSaveTimer: false,
      singleSaveInFlight: false,
      hasSaveError: false,
      quickAdd: '',
      isComposing: false,
      hasRemindEditing: false
    }).safe,
    true
  );

  // Probe: all open stickies safe -> passes
  {
    let replyHandler = null;
    const res = await probeWindowsDraftSafety({
      requestId: 'req-ok',
      version: '0.3.2',
      expectedWindowLabels: ['sticky-1', 'sticky-2'],
      timeoutMs: 100,
      listenReply: async (handler) => {
        replyHandler = handler;
        return () => {
          replyHandler = null;
        };
      },
      emitProbe: async (probe) => {
        replyHandler?.({ requestId: 'stale', windowLabel: 'sticky-1', safe: false, reason: 'old' });
        replyHandler?.({ requestId: probe.requestId, windowLabel: 'sticky-1', safe: true });
        replyHandler?.({ requestId: probe.requestId, windowLabel: 'sticky-2', safe: true });
      }
    });
    assert.equal(res.safe, true);
    assert.equal(res.timedOut, false);
  }

  // Probe: compose sticky has quickAdd draft -> defers immediately
  {
    let replyHandler = null;
    const res = await probeWindowsDraftSafety({
      requestId: 'req-unsafe',
      version: '0.3.2',
      expectedWindowLabels: ['sticky-note', 'sticky-compose'],
      timeoutMs: 200,
      listenReply: async (handler) => {
        replyHandler = handler;
        return () => {
          replyHandler = null;
        };
      },
      emitProbe: async (probe) => {
        replyHandler?.({ requestId: probe.requestId, windowLabel: 'sticky-note', safe: true });
        replyHandler?.({
          requestId: probe.requestId,
          windowLabel: 'sticky-compose',
          safe: false,
          reason: '桌面速记/列表输入框有未保存草稿，已暂缓自动更新'
        });
      }
    });
    assert.equal(res.safe, false);
    assert.equal(res.timedOut, false);
    assert.match(res.deferredReason ?? '', /未保存草稿/);
  }

  // Probe: unresponsive sticky window times out -> safely defers
  {
    let replyHandler = null;
    const res = await probeWindowsDraftSafety({
      requestId: 'req-timeout',
      version: '0.3.2',
      expectedWindowLabels: ['sticky-a', 'sticky-hung'],
      timeoutMs: 30,
      listenReply: async (handler) => {
        replyHandler = handler;
        return () => {
          replyHandler = null;
        };
      },
      emitProbe: async (probe) => {
        replyHandler?.({ requestId: probe.requestId, windowLabel: 'sticky-a', safe: true });
      }
    });
    assert.equal(res.safe, false);
    assert.equal(res.timedOut, true);
    assert.deepEqual(res.missingWindows, ['sticky-hung']);
  }

  // Deferred error prefix detection
  assert.equal(isUpdateDeferredError('UPDATE_DEFERRED: 检测到未保存草稿'), true);
  assert.equal(
    formatUpdateDeferredMessage('UPDATE_DEFERRED: 检测到未保存草稿'),
    '检测到未保存草稿'
  );

  // 3. Local midnight rollover + sleep/wake calibration (no high-frequency timers)
  {
    let fakeNow = new Date(2026, 2, 8, 23, 59, 40, 0).getTime();
    let scheduledCb = null;
    let scheduledDelay = -1;
    let wakeTrigger = null;
    const rollovers = [];
    const wakes = [];

    const watcher = createLocalDayWatcher({
      now: () => fakeNow,
      maxSliceMs: 60_000,
      wakeDriftThresholdMs: 15_000,
      setTimeoutFn: (cb, ms) => {
        scheduledCb = cb;
        scheduledDelay = ms;
        return /** @type {any} */ (1);
      },
      clearTimeoutFn: () => {
        scheduledCb = null;
      },
      subscribeWakeEvents: (onWake) => {
        wakeTrigger = onWake;
        return () => {
          wakeTrigger = null;
        };
      },
      onDayRollover: (nowMs, dayKey) => rollovers.push({ nowMs, dayKey }),
      onWakeCalibrate: (nowMs) => wakes.push(nowMs)
    });

    // 20s before midnight -> schedules exact 20,050ms one-shot timer (not 1s polling!)
    assert.equal(scheduledDelay, 20_050);
    assert.equal(rollovers.length, 0);

    // Advance past local midnight and fire timer
    fakeNow = new Date(2026, 2, 9, 0, 0, 0, 50).getTime();
    scheduledCb?.();
    assert.equal(rollovers.length, 1);
    assert.equal(rollovers[0].dayKey, '2026-03-09');
    // Next check after midnight is capped at 60s (low-frequency wake calibration)
    assert.equal(scheduledDelay, 60_000);

    // Normal mid-day slice with no drift -> zero rollover, zero wake callback
    fakeNow += 60_000;
    scheduledCb?.();
    assert.equal(rollovers.length, 1);
    assert.equal(wakes.length, 0);

    // Simulate laptop sleep across next midnight (timer paused for 25 hours!)
    fakeNow = new Date(2026, 2, 10, 8, 15, 0, 0).getTime();
    scheduledCb?.();
    assert.equal(rollovers.length, 2);
    assert.equal(rollovers[1].dayKey, '2026-03-10');

    // Same-day wake via visibility/focus triggers wake calibration
    fakeNow = new Date(2026, 2, 10, 14, 0, 0, 0).getTime();
    wakeTrigger?.();
    assert.equal(rollovers.length, 2);
    assert.equal(wakes.length, 1);

    watcher.destroy();
    assert.equal(scheduledCb, null);
    assert.equal(wakeTrigger, null);
  }

  // formatShortDateTime respects injected nowMs across midnight
  {
    const mar08Time = new Date(2026, 2, 8, 9, 30, 0, 0).getTime();
    const mar08Now = new Date(2026, 2, 8, 23, 59, 0, 0).getTime();
    const mar09Now = new Date(2026, 2, 9, 0, 1, 0, 0).getTime();
    assert.equal(formatShortDateTime(mar08Time, mar08Now), '今天 09:30');
    assert.equal(formatShortDateTime(mar08Time, mar09Now), '3/8 09:30');
  }

  // computeNextDayCheckDelayMs caps cleanly at maxSliceMs during daytime
  {
    const noon = new Date(2026, 2, 9, 12, 0, 0, 0).getTime();
    assert.equal(computeNextDayCheckDelayMs(noon, 60_000), 60_000);
    assert.equal(startOfLocalDayMs(noon), new Date(2026, 2, 9, 0, 0, 0, 0).getTime());
  }

  // Run TZ-isolated child processes for America/New_York and Asia/Taipei
  for (const tz of ['America/New_York', 'Asia/Taipei']) {
    execFileSync(process.execPath, [__filename], {
      cwd: path.resolve(__dirname, '..'),
      env: { ...process.env, TZ: tz, ZMEMO_TZ_TEST_MODE: tz },
      stdio: 'inherit'
    });
  }
}

if (TZ_MODE) {
  runTimezoneSpecificAssertions(TZ_MODE);
  console.log(`[edit-date-regressions] PASS TZ=${TZ_MODE}`);
} else {
  await runCoreAssertions();
  console.log('[edit-date-regressions] PASS ALL');
}
