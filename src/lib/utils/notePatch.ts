import type { NoteDto, RemindRepeat, UpdateNoteInput } from '../ipc/types';

export const NOTE_CONFLICT_PREFIX = 'NOTE_CONFLICT:';

export type NoteEditableField = 'title' | 'content' | 'groupId' | 'remindAt' | 'remindRepeat';

const ALL_EDITABLE_FIELDS: readonly NoteEditableField[] = [
  'title',
  'content',
  'groupId',
  'remindAt',
  'remindRepeat'
];

export interface NoteEditSnapshot {
  version: number;
  title: string;
  content: string;
  groupId: string | null;
  remindAt: number | null;
  remindRepeat?: RemindRepeat | null;
}

export interface NoteEditDraft {
  title: string;
  content: string;
  groupId: string | null;
  remindAt: number | null;
  remindRepeat?: RemindRepeat | null;
}

export interface NoteEditSyncResult {
  draft: NoteEditDraft;
  snapshot: NoteEditSnapshot;
  remoteConflictingFields: NoteEditableField[];
}

export interface SaveReconcileResult {
  draft: NoteEditDraft;
  snapshot: NoteEditSnapshot;
  hasPostSubmitEdits: boolean;
  remoteConflictingFields: NoteEditableField[];
}

/**
 * Format a timestamp into the minute-precision string used by `<input>` / `DateTimePicker`.
 */
export function formatRemindInputValue(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return '';
  const d = new Date(ms);
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  const hh = String(d.getHours()).padStart(2, '0');
  const min = String(d.getMinutes()).padStart(2, '0');
  return `${yyyy}-${mm}-${dd}T${hh}:${min}`;
}

function parseRemindInputValue(value: string): number | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(trimmed);
  if (match) {
    const year = Number(match[1]);
    const month = Number(match[2]);
    const day = Number(match[3]);
    const hour = Number(match[4]);
    const minute = Number(match[5]);
    const second = match[6] ? Number(match[6]) : 0;
    const date = new Date(year, month - 1, day, hour, minute, second, 0);
    if (
      date.getFullYear() === year &&
      date.getMonth() === month - 1 &&
      date.getDate() === day &&
      date.getHours() === hour &&
      date.getMinutes() === minute
    ) {
      return date.getTime();
    }
    return null;
  }
  const parsed = Date.parse(trimmed);
  return Number.isNaN(parsed) ? null : parsed;
}

/**
 * Resolve the effective millisecond `remindAt` for a minute-precision UI input.
 * When the user has NOT altered the input string away from the snapshot's formatted minute,
 * preserve `snapshotRemindAt` verbatim (including seconds/milliseconds such as `10:00:41.125`)
 * so untouched sub-minute reminders are never falsely marked dirty or truncated on save.
 */
export function resolveDraftRemindAt(
  draftRemindInput: string,
  snapshotRemindAt: number | null
): number | null {
  const trimmed = draftRemindInput.trim();
  if (!trimmed) return null;
  if (snapshotRemindAt !== null && trimmed === formatRemindInputValue(snapshotRemindAt)) {
    return snapshotRemindAt;
  }
  return parseRemindInputValue(trimmed);
}

export function createNoteEditSnapshot(
  note: Pick<NoteDto, 'version' | 'title' | 'content' | 'groupId' | 'remindAt'> & {
    remindRepeat?: RemindRepeat | null;
  }
): NoteEditSnapshot {
  return {
    version: note.version,
    title: note.title,
    content: note.content,
    groupId: note.groupId,
    remindAt: note.remindAt,
    remindRepeat: note.remindRepeat ?? null
  };
}

export function createNoteEditDraft(
  note: Pick<NoteDto, 'title' | 'content' | 'groupId' | 'remindAt'> & {
    remindRepeat?: RemindRepeat | null;
  }
): NoteEditDraft {
  return {
    title: note.title,
    content: note.content,
    groupId: note.groupId,
    remindAt: note.remindAt,
    remindRepeat: note.remindRepeat ?? null
  };
}

export function normalizeDraftTitle(rawTitle: string, fallbackTitle: string): string {
  const trimmed = rawTitle.trim();
  return trimmed.length > 0 ? trimmed : fallbackTitle;
}

export function getDirtyNoteFields(
  draft: NoteEditDraft,
  snapshot: NoteEditSnapshot,
  fields: readonly NoteEditableField[] = ALL_EDITABLE_FIELDS
): NoteEditableField[] {
  const dirty: NoteEditableField[] = [];
  for (const field of fields) {
    if (field === 'title') {
      if (normalizeDraftTitle(draft.title, snapshot.title) !== snapshot.title) {
        dirty.push('title');
      }
    } else if (field === 'content') {
      if (draft.content !== snapshot.content) {
        dirty.push('content');
      }
    } else if (field === 'groupId') {
      if (draft.groupId !== snapshot.groupId) {
        dirty.push('groupId');
      }
    } else if (field === 'remindAt') {
      if (draft.remindAt !== snapshot.remindAt) {
        dirty.push('remindAt');
      }
    } else if (field === 'remindRepeat') {
      const nextRepeat = draft.remindAt === null ? null : (draft.remindRepeat ?? null);
      const baseRepeat = snapshot.remindRepeat ?? null;
      if (nextRepeat !== baseRepeat) {
        dirty.push('remindRepeat');
      }
    }
  }
  return dirty;
}

/**
 * Reconcile an open local edit session when a newer remote version of the same note arrives.
 * - Unmodified local fields are refreshed cleanly to match the latest remote state.
 * - Locally modified fields keep both their unsaved draft AND their original base snapshot
 *   so same-field conflicts are still detected on save while unrelated fields merge cleanly.
 */
export function syncNoteEditStateWithRemote(
  draft: NoteEditDraft,
  snapshot: NoteEditSnapshot,
  latest: NoteEditSnapshot,
  fields: readonly NoteEditableField[] = ALL_EDITABLE_FIELDS
): NoteEditSyncResult {
  const dirtySet = new Set(getDirtyNoteFields(draft, snapshot, fields));
  const nextDraft: NoteEditDraft = { ...draft };
  const nextSnapshot: NoteEditSnapshot = { ...snapshot };
  const remoteConflictingFields: NoteEditableField[] = [];

  for (const field of fields) {
    if (!dirtySet.has(field)) {
      if (field === 'title') {
        nextDraft.title = latest.title;
        nextSnapshot.title = latest.title;
      } else if (field === 'content') {
        nextDraft.content = latest.content;
        nextSnapshot.content = latest.content;
      } else if (field === 'groupId') {
        nextDraft.groupId = latest.groupId;
        nextSnapshot.groupId = latest.groupId;
      } else if (field === 'remindAt') {
        nextDraft.remindAt = latest.remindAt;
        nextSnapshot.remindAt = latest.remindAt;
      } else if (field === 'remindRepeat') {
        nextDraft.remindRepeat = latest.remindRepeat ?? null;
        nextSnapshot.remindRepeat = latest.remindRepeat ?? null;
      }
      continue;
    }

    if (field === 'title') {
      const normalized = normalizeDraftTitle(draft.title, snapshot.title);
      if (latest.title !== snapshot.title && latest.title !== normalized) {
        remoteConflictingFields.push('title');
      }
    } else if (field === 'content') {
      if (latest.content !== snapshot.content && latest.content !== draft.content) {
        remoteConflictingFields.push('content');
      }
    } else if (field === 'groupId') {
      if (latest.groupId !== snapshot.groupId && latest.groupId !== draft.groupId) {
        remoteConflictingFields.push('groupId');
      }
    } else if (field === 'remindAt') {
      if (latest.remindAt !== snapshot.remindAt && latest.remindAt !== draft.remindAt) {
        remoteConflictingFields.push('remindAt');
      }
    } else if (field === 'remindRepeat') {
      const latestRep = latest.remindRepeat ?? null;
      const snapRep = snapshot.remindRepeat ?? null;
      const draftRep = draft.remindAt === null ? null : (draft.remindRepeat ?? null);
      if (latestRep !== snapRep && latestRep !== draftRep) {
        remoteConflictingFields.push('remindRepeat');
      }
    }
  }

  if (dirtySet.size === 0) {
    nextSnapshot.version = latest.version;
  }

  return {
    draft: nextDraft,
    snapshot: nextSnapshot,
    remoteConflictingFields
  };
}

/**
 * Compute a minimal field-level patch relative to the editing snapshot.
 * Unmodified fields are omitted so stale values can never overwrite concurrent edits in other windows.
 */
export function buildNoteUpdatePatch(
  noteId: string,
  draft: NoteEditDraft,
  snapshot: NoteEditSnapshot,
  opts?: {
    fields?: readonly NoteEditableField[];
    force?: boolean;
  }
): UpdateNoteInput | null {
  const fields = opts?.fields ?? ALL_EDITABLE_FIELDS;
  const dirty = getDirtyNoteFields(draft, snapshot, fields);
  if (dirty.length === 0) {
    return null;
  }

  const force = Boolean(opts?.force);
  const payload: UpdateNoteInput = { id: noteId };

  if (!force) {
    payload.expectedVersion = snapshot.version;
  }

  for (const field of dirty) {
    if (field === 'title') {
      payload.title = normalizeDraftTitle(draft.title, snapshot.title);
      if (!force) payload.baseTitle = snapshot.title;
    } else if (field === 'content') {
      payload.content = draft.content;
      if (!force) payload.baseContent = snapshot.content;
    } else if (field === 'groupId') {
      if (draft.groupId === null) {
        payload.clearGroup = true;
      } else {
        payload.groupId = draft.groupId;
      }
      if (!force) payload.baseGroupId = snapshot.groupId;
    } else if (field === 'remindAt') {
      if (draft.remindAt === null) {
        payload.clearRemind = true;
      } else {
        payload.remindAt = draft.remindAt;
      }
      if (!force) payload.baseRemindAt = snapshot.remindAt;
    } else if (field === 'remindRepeat') {
      if (draft.remindAt !== null) {
        const nextRepeat = draft.remindRepeat ?? null;
        if (nextRepeat === null) {
          payload.clearRemindRepeat = true;
        } else {
          payload.remindRepeat = nextRepeat;
        }
        if (!force) payload.baseRemindRepeat = snapshot.remindRepeat ?? null;
      }
    }
  }

  return payload;
}

/**
 * Reconcile live editor state when an async `updateNote` response returns.
 * Compares the live draft against the exact draft & snapshot that were submitted:
 * - Fields NOT edited further while the request was in flight sync cleanly to `updated`.
 * - Fields edited further while in flight ALWAYS preserve the user's new input.
 * - If an unpatched field was modified remotely while the user also started editing that
 *   same field in flight, preserve the original base snapshot & version and report a real
 *   remote conflict so the concurrent remote edit can never be silently overwritten.
 */
export function reconcileAfterSaveResponse(
  currentDraft: NoteEditDraft,
  submittedDraft: NoteEditDraft,
  submittedSnapshot: NoteEditSnapshot,
  updated: Pick<NoteDto, 'version' | 'title' | 'content' | 'groupId' | 'remindAt'> & {
    remindRepeat?: RemindRepeat | null;
  },
  patchedFields: readonly NoteEditableField[],
  fields: readonly NoteEditableField[] = ALL_EDITABLE_FIELDS
): SaveReconcileResult {
  const updatedSnap = createNoteEditSnapshot(updated);
  const patchedSet = new Set(patchedFields);
  const nextDraft: NoteEditDraft = { ...currentDraft };
  const nextSnapshot: NoteEditSnapshot = { ...submittedSnapshot };
  const remoteConflictingFields: NoteEditableField[] = [];
  let hasPostSubmitEdits = false;

  for (const field of fields) {
    if (field === 'title') {
      const editedDuringFlight = currentDraft.title !== submittedDraft.title;
      if (!editedDuringFlight) {
        nextDraft.title = updatedSnap.title;
        nextSnapshot.title = updatedSnap.title;
      } else {
        hasPostSubmitEdits = true;
        if (patchedSet.has('title')) {
          nextSnapshot.title = updatedSnap.title;
        } else {
          const normalizedCurrent = normalizeDraftTitle(
            currentDraft.title,
            submittedSnapshot.title
          );
          if (
            updatedSnap.title !== submittedSnapshot.title &&
            updatedSnap.title !== normalizedCurrent
          ) {
            remoteConflictingFields.push('title');
            nextSnapshot.title = submittedSnapshot.title;
          } else {
            nextSnapshot.title =
              updatedSnap.title === normalizedCurrent
                ? updatedSnap.title
                : submittedSnapshot.title;
          }
        }
      }
    } else if (field === 'content') {
      const editedDuringFlight = currentDraft.content !== submittedDraft.content;
      if (!editedDuringFlight) {
        nextDraft.content = updatedSnap.content;
        nextSnapshot.content = updatedSnap.content;
      } else {
        hasPostSubmitEdits = true;
        if (patchedSet.has('content')) {
          nextSnapshot.content = updatedSnap.content;
        } else if (
          updatedSnap.content !== submittedSnapshot.content &&
          updatedSnap.content !== currentDraft.content
        ) {
          remoteConflictingFields.push('content');
          nextSnapshot.content = submittedSnapshot.content;
        } else {
          nextSnapshot.content =
            updatedSnap.content === currentDraft.content
              ? updatedSnap.content
              : submittedSnapshot.content;
        }
      }
    } else if (field === 'groupId') {
      const editedDuringFlight = currentDraft.groupId !== submittedDraft.groupId;
      if (!editedDuringFlight) {
        nextDraft.groupId = updatedSnap.groupId;
        nextSnapshot.groupId = updatedSnap.groupId;
      } else {
        hasPostSubmitEdits = true;
        if (patchedSet.has('groupId')) {
          nextSnapshot.groupId = updatedSnap.groupId;
        } else if (
          updatedSnap.groupId !== submittedSnapshot.groupId &&
          updatedSnap.groupId !== currentDraft.groupId
        ) {
          remoteConflictingFields.push('groupId');
          nextSnapshot.groupId = submittedSnapshot.groupId;
        } else {
          nextSnapshot.groupId =
            updatedSnap.groupId === currentDraft.groupId
              ? updatedSnap.groupId
              : submittedSnapshot.groupId;
        }
      }
    } else if (field === 'remindAt') {
      const editedDuringFlight = currentDraft.remindAt !== submittedDraft.remindAt;
      if (!editedDuringFlight) {
        nextDraft.remindAt = updatedSnap.remindAt;
        nextSnapshot.remindAt = updatedSnap.remindAt;
      } else {
        hasPostSubmitEdits = true;
        if (patchedSet.has('remindAt')) {
          nextSnapshot.remindAt = updatedSnap.remindAt;
        } else if (
          updatedSnap.remindAt !== submittedSnapshot.remindAt &&
          updatedSnap.remindAt !== currentDraft.remindAt
        ) {
          remoteConflictingFields.push('remindAt');
          nextSnapshot.remindAt = submittedSnapshot.remindAt;
        } else {
          nextSnapshot.remindAt =
            updatedSnap.remindAt === currentDraft.remindAt
              ? updatedSnap.remindAt
              : submittedSnapshot.remindAt;
        }
      }
    } else if (field === 'remindRepeat') {
      const curRep = currentDraft.remindAt === null ? null : (currentDraft.remindRepeat ?? null);
      const subRep = submittedDraft.remindAt === null ? null : (submittedDraft.remindRepeat ?? null);
      const snapRep = submittedSnapshot.remindRepeat ?? null;
      const updRep = updatedSnap.remindRepeat ?? null;
      const editedDuringFlight = curRep !== subRep;
      if (!editedDuringFlight) {
        nextDraft.remindRepeat = updRep;
        nextSnapshot.remindRepeat = updRep;
      } else {
        hasPostSubmitEdits = true;
        if (patchedSet.has('remindRepeat')) {
          nextSnapshot.remindRepeat = updRep;
        } else if (updRep !== snapRep && updRep !== curRep) {
          remoteConflictingFields.push('remindRepeat');
          nextSnapshot.remindRepeat = snapRep;
        } else {
          nextSnapshot.remindRepeat = updRep === curRep ? updRep : snapRep;
        }
      }
    }
  }

  // Keep fields outside `fields` (e.g. groupId/remindAt in single-note sticky mode) aligned with latest server state.
  for (const field of ALL_EDITABLE_FIELDS) {
    if (fields.includes(field)) continue;
    if (field === 'title') {
      nextDraft.title = updatedSnap.title;
      nextSnapshot.title = updatedSnap.title;
    } else if (field === 'content') {
      nextDraft.content = updatedSnap.content;
      nextSnapshot.content = updatedSnap.content;
    } else if (field === 'groupId') {
      nextDraft.groupId = updatedSnap.groupId;
      nextSnapshot.groupId = updatedSnap.groupId;
    } else if (field === 'remindAt') {
      nextDraft.remindAt = updatedSnap.remindAt;
      nextSnapshot.remindAt = updatedSnap.remindAt;
    } else if (field === 'remindRepeat') {
      nextDraft.remindRepeat = updatedSnap.remindRepeat ?? null;
      nextSnapshot.remindRepeat = updatedSnap.remindRepeat ?? null;
    }
  }

  nextSnapshot.version =
    remoteConflictingFields.length > 0 ? submittedSnapshot.version : updatedSnap.version;

  return {
    draft: nextDraft,
    snapshot: nextSnapshot,
    hasPostSubmitEdits,
    remoteConflictingFields
  };
}

function extractErrorText(err: unknown): string {
  if (err instanceof Error && err.message.trim()) return err.message.trim();
  if (typeof err === 'string' && err.trim()) return err.trim();
  return '';
}

export function isNoteConflictError(err: unknown): boolean {
  return extractErrorText(err).includes(NOTE_CONFLICT_PREFIX);
}

export function formatNoteConflictMessage(err: unknown): string {
  const raw = extractErrorText(err);
  const idx = raw.indexOf(NOTE_CONFLICT_PREFIX);
  if (idx >= 0) {
    const rest = raw.slice(idx + NOTE_CONFLICT_PREFIX.length).trim();
    if (rest) return rest;
  }
  return '该备忘已在其他窗口修改，已保留当前草稿';
}

export function formatConflictFieldLabels(fields: readonly NoteEditableField[]): string {
  const map: Record<NoteEditableField, string> = {
    title: '标题',
    content: '内容',
    groupId: '分组',
    remindAt: '提醒',
    remindRepeat: '重复规则'
  };
  return fields.map((f) => map[f]).join('、');
}
