import type { ClipboardCaptureResultDto, NoteDto } from '../ipc/types';
import { resolveArchiveRangeMinMs } from './format';

export type DrawerNavMode = 'list' | 'history' | 'trash';
export type HistoryTimeRangeKind = 'all' | 'today' | 'week' | '30d';
export type HistoryScopeKind = 'completed' | 'all' | 'archived';

export interface HistoryFilterOptions {
  rangeKind: HistoryTimeRangeKind;
  scope: HistoryScopeKind;
  nowAnchor?: number;
}

export interface HistorySummaryStats {
  total: number;
  done: number;
  active: number;
}

export const PURGE_CONFIRM_TIMEOUT_MS = 3000;
export const CLIPBOARD_PEEK_COLLAPSE_MS = 3600;
export const TRASH_SEARCH_THRESHOLD = 5;

export interface PurgeConfirmState {
  armedId: string | null;
  armedAt: number | null;
}

export const INITIAL_PURGE_CONFIRM_STATE: PurgeConfirmState = {
  armedId: null,
  armedAt: null
};

export interface ClipboardFeedbackContext {
  pinned?: boolean;
  docked?: boolean;
  edgeDockEnabled?: boolean;
}

export type ClipboardFeedbackStatus =
  | 'empty'
  | 'duplicate-sticky'
  | 'duplicate-drawer'
  | 'created-sticky'
  | 'created-drawer';

export type ClipboardFeedbackActionKind = 'none' | 'locate' | 'tearoff';

export interface ClipboardFeedbackPlan {
  status: ClipboardFeedbackStatus;
  toastMessage: string;
  durationMs: number;
  actionKind: ClipboardFeedbackActionKind;
  actionLabel?: string;
  shouldRefresh: boolean;
  shouldPlaySound: boolean;
  shouldSchedulePeekCollapse: boolean;
  peekCollapseDelayMs: number;
}

export interface ClipboardPeekCollapseGuardInput {
  collapsed: boolean;
  pinned: boolean;
  docked: boolean;
  edgeDockEnabled: boolean;
  drawerHovered: boolean;
  activePopover: string;
  expandedNoteId: string | null;
  openRowMenuNoteId: string | null;
  quickInput: string;
  isComposingInput: boolean;
  commandPaletteOpen: boolean;
  onboardingActive: boolean;
  updateModalOpen: boolean;
  whatsNewOpen: boolean;
  isDraggingDrawer: boolean;
  isResizing: boolean;
  expandPhase: 'idle' | 'expanding' | 'collapsing';
}

export function filterHistoryNotes<T extends Pick<NoteDto, 'isDone' | 'isArchived' | 'createdAt'>>(
  notes: readonly T[],
  options: HistoryFilterOptions
): T[] {
  const nowAnchor = options.nowAnchor ?? Date.now();
  const minMs = resolveArchiveRangeMinMs(options.rangeKind, nowAnchor);

  return notes
    .filter((note) => {
      if (options.scope === 'archived' && !note.isArchived) return false;
      if (options.scope === 'completed' && !note.isDone && !note.isArchived) return false;
      if (minMs !== null && note.createdAt < minMs) return false;
      return true;
    })
    .sort((a, b) => b.createdAt - a.createdAt);
}

export function summarizeHistoryNotes(
  notes: readonly Pick<NoteDto, 'isDone' | 'isArchived'>[]
): HistorySummaryStats {
  let done = 0;
  let active = 0;
  for (const item of notes) {
    if (item.isDone || item.isArchived) {
      done += 1;
    } else {
      active += 1;
    }
  }
  return { total: notes.length, done, active };
}

export function shouldShowTrashSearch(trashCount: number, search: string): boolean {
  return trashCount > TRASH_SEARCH_THRESHOLD || search.trim().length > 0;
}

export function isPurgeArmed(
  state: PurgeConfirmState,
  noteId: string,
  nowMs: number,
  timeoutMs = PURGE_CONFIRM_TIMEOUT_MS
): boolean {
  if (!state.armedId || state.armedAt === null) return false;
  if (state.armedId !== noteId) return false;
  return nowMs - state.armedAt >= 0 && nowMs - state.armedAt < timeoutMs;
}

export function evaluatePurgeConfirmClick(
  state: PurgeConfirmState,
  noteId: string,
  nowMs: number,
  timeoutMs = PURGE_CONFIRM_TIMEOUT_MS
): { action: 'arm' | 'confirm'; nextState: PurgeConfirmState } {
  if (isPurgeArmed(state, noteId, nowMs, timeoutMs)) {
    return {
      action: 'confirm',
      nextState: resetPurgeConfirm()
    };
  }
  return {
    action: 'arm',
    nextState: {
      armedId: noteId,
      armedAt: nowMs
    }
  };
}

export function resetPurgeConfirm(): PurgeConfirmState {
  return { armedId: null, armedAt: null };
}

function truncateClipboardTitle(title: string | null | undefined, maxLen = 16): string {
  const raw = (title ?? '').trim();
  if (!raw) return '';
  const chars = Array.from(raw);
  return chars.length > maxLen ? `${chars.slice(0, maxLen).join('')}…` : raw;
}

export function resolveClipboardFeedbackPlan(
  payload: ClipboardCaptureResultDto,
  context: ClipboardFeedbackContext = {}
): ClipboardFeedbackPlan {
  if (!payload.ok || !payload.noteId) {
    return {
      status: 'empty',
      toastMessage: payload.message?.trim() || '剪贴板里没有可记录的文字或截图',
      durationMs: 2200,
      actionKind: 'none',
      shouldRefresh: false,
      shouldPlaySound: false,
      shouldSchedulePeekCollapse: false,
      peekCollapseDelayMs: 0
    };
  }

  const shortTitle = truncateClipboardTitle(payload.title);
  const canAutoCollapse =
    Boolean(payload.drawerWasCollapsed) &&
    !payload.openedSticky &&
    !context.pinned &&
    context.docked !== false &&
    context.edgeDockEnabled !== false;

  if (payload.duplicate) {
    if (payload.openedSticky) {
      return {
        status: 'duplicate-sticky',
        toastMessage: shortTitle
          ? `已在清单中，已为你定位原便签「${shortTitle}」`
          : '已在清单中，已为你定位原便签',
        durationMs: 2800,
        actionKind: 'none',
        shouldRefresh: true,
        shouldPlaySound: false,
        shouldSchedulePeekCollapse: false,
        peekCollapseDelayMs: 0
      };
    }

    return {
      status: 'duplicate-drawer',
      toastMessage: shortTitle
        ? `已在清单中，未重复添加「${shortTitle}」`
        : '已在清单中，未重复添加',
      durationMs: 4200,
      actionKind: 'locate',
      actionLabel: '定位',
      shouldRefresh: true,
      shouldPlaySound: false,
      shouldSchedulePeekCollapse: canAutoCollapse,
      peekCollapseDelayMs: canAutoCollapse ? CLIPBOARD_PEEK_COLLAPSE_MS : 0
    };
  }

  if (payload.openedSticky) {
    return {
      status: 'created-sticky',
      toastMessage: shortTitle ? `已撕出剪贴板便签「${shortTitle}」` : '已撕出剪贴板便签',
      durationMs: 2800,
      actionKind: 'none',
      shouldRefresh: true,
      shouldPlaySound: true,
      shouldSchedulePeekCollapse: false,
      peekCollapseDelayMs: 0
    };
  }

  const kindLabel = payload.kind === 'image' ? '剪贴板截图' : '剪贴板便签';
  return {
    status: 'created-drawer',
    toastMessage: shortTitle ? `已存入${kindLabel}「${shortTitle}」` : `已存入${kindLabel}`,
    durationMs: 4500,
    actionKind: 'tearoff',
    actionLabel: '撕到桌面',
    shouldRefresh: true,
    shouldPlaySound: true,
    shouldSchedulePeekCollapse: canAutoCollapse,
    peekCollapseDelayMs: canAutoCollapse ? CLIPBOARD_PEEK_COLLAPSE_MS : 0
  };
}

export function canExecuteClipboardPeekCollapse(input: ClipboardPeekCollapseGuardInput): boolean {
  return (
    !input.collapsed &&
    !input.pinned &&
    input.docked &&
    input.edgeDockEnabled &&
    !input.drawerHovered &&
    input.activePopover === 'none' &&
    input.expandedNoteId === null &&
    input.openRowMenuNoteId === null &&
    input.quickInput.trim().length === 0 &&
    !input.isComposingInput &&
    !input.commandPaletteOpen &&
    !input.onboardingActive &&
    !input.updateModalOpen &&
    !input.whatsNewOpen &&
    !input.isDraggingDrawer &&
    !input.isResizing &&
    input.expandPhase !== 'collapsing'
  );
}
