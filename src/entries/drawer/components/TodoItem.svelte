<script module lang="ts">
  import type { RemindRepeat } from '../../../lib/ipc/types';
  import type { NoteEditSnapshot } from '../../../lib/utils/notePatch';

  export interface InlineEditSession {
    noteId: string;
    draftTitle: string;
    draftContent: string;
    draftGroupId: string;
    draftRemind: string;
    draftRemindRepeat: RemindRepeat | null;
    snapshot: NoteEditSnapshot;
    conflictMessage: string | null;
    saveError: string | null;
  }

  const TEAROFF_TIP_STORAGE_KEY = 'zmemo.tip.tearoff.v1';
  let tearoffTipFallbackSeen = false;

  function hasSeenTearoffTip(): boolean {
    if (typeof window !== 'undefined') {
      try {
        return window.localStorage.getItem(TEAROFF_TIP_STORAGE_KEY) !== null;
      } catch {
        return tearoffTipFallbackSeen;
      }
    }
    return tearoffTipFallbackSeen;
  }

  function markTearoffTipSeen(): void {
    tearoffTipFallbackSeen = true;
    if (typeof window !== 'undefined') {
      try {
        window.localStorage.setItem(TEAROFF_TIP_STORAGE_KEY, '1');
      } catch {
        // Ignore restricted storage errors
      }
    }
  }
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import DateTimePicker, {
    buildRemindPresets,
    formatLocalDateInput
  } from '../../../lib/components/DateTimePicker.svelte';
  import PrivacyMaskCover from '../../../lib/components/PrivacyMaskCover.svelte';
  import RichNoteEditor from '../../../lib/components/RichNoteEditor.svelte';
  import TodoCheckbox from '../../../lib/components/TodoCheckbox.svelte';
  import { ICONS } from '../../../lib/components/icons';
  import { openExternalUrl, updateNote } from '../../../lib/ipc';
  import type { GroupDto, NoteDto, UpdateNoteInput } from '../../../lib/ipc/types';
  import type { ConcreteSkinId } from '../../../lib/skins/types';
  import {
    formatRecordedAtLabel,
    formatShortDateTime,
    isCrossDayNote,
    toDatetimeLocalValue
  } from '../../../lib/utils/format';
  import {
    buildNotePrivacyPatch,
    isNotePrivate,
    shouldMaskNoteContent
  } from '../../../lib/utils/privacyMask';
  import { formatRemindRepeatLabel } from '../../../lib/utils/quickParse';
  import {
    buildNoteUpdatePatch,
    createNoteEditSnapshot,
    formatConflictFieldLabels,
    formatNoteConflictMessage,
    getDirtyNoteFields,
    isNoteConflictError,
    reconcileAfterSaveResponse,
    resolveDraftRemindAt,
    syncNoteEditStateWithRemote,
    type NoteEditDraft
  } from '../../../lib/utils/notePatch';
  import {
    extractAttachmentsFromHtml,
    richHtmlToPlainText,
    splitTextWithLinks
  } from '../../../lib/utils/richtext';

  interface Props {
    note: NoteDto;
    group?: GroupDto;
    groups: GroupDto[];
    skinId: ConcreteSkinId;
    expanded: boolean;
    nowTick?: number;
    draftSession?: InlineEditSession | null;
    ondraftsessionchange?: (session: InlineEditSession | null) => void;
    onregisterflusher?: (
      fn: (opts?: { force?: boolean; closeOnSuccess?: boolean }) => Promise<boolean>
    ) => () => void;
    onsavingchange?: (saving: boolean) => void;
    onexpand: (id: string | null) => void;
    ontoggle: (note: NoteDto) => void;
    onupdate: (input: UpdateNoteInput) => Promise<NoteDto>;
    ontearoff: (note: NoteDto) => void;
    onpinmenubar: (note: NoteDto) => void;
    onpintop: (note: NoteDto) => void;
    ontoggleprivate?: (note: NoteDto, nextPrivate: boolean) => void;
    onarchive?: (note: NoteDto) => void;
    ondelete: (note: NoteDto) => void;
    onrowhover?: (rowEl: HTMLElement) => void;
    ondirtychange?: (dirty: boolean) => void;
    menuOpen?: boolean;
    onmenuopenchange?: (open: boolean) => void;
    suppressTearoffTip?: boolean;
    onboardingMode?: 'none' | 'checkbox' | 'tearoff';
  }

  let {
    note,
    group,
    groups,
    skinId,
    expanded,
    nowTick,
    draftSession = null,
    ondraftsessionchange,
    onregisterflusher,
    onsavingchange,
    onexpand,
    ontoggle,
    onupdate,
    ontearoff,
    onpinmenubar,
    onpintop,
    ontoggleprivate,
    onarchive,
    ondelete,
    onrowhover,
    ondirtychange,
    menuOpen = false,
    onmenuopenchange,
    suppressTearoffTip = false,
    onboardingMode = 'none'
  }: Props = $props();

  const REPEAT_OPTIONS: readonly { id: RemindRepeat | null; label: string }[] = [
    { id: null, label: '不重复' },
    { id: 'daily', label: '每天' },
    { id: 'weekdays', label: '工作日' },
    { id: 'weekly', label: '每周' },
    { id: 'monthly', label: '每月' }
  ];

  const LOCK_CLOSED_ICON =
    'M4.5 7.2V5.4a3.5 3.5 0 1 1 7 0v1.8M3.6 7.2h8.8a.9.9 0 0 1 .9.9v4.6a.9.9 0 0 1-.9.9H3.6a.9.9 0 0 1-.9-.9V8.1a.9.9 0 0 1 .9-.9Z';
  const LOCK_OPEN_ICON =
    'M5.1 7.2V5.3a3.2 3.2 0 0 1 5.9-1.6M3.6 7.2h8.8a.9.9 0 0 1 .9.9v4.6a.9.9 0 0 1-.9.9H3.6a.9.9 0 0 1-.9-.9V8.1a.9.9 0 0 1 .9-.9Z';

  let draftTitle = $state('');
  let draftContent = $state('');
  let draftGroupId = $state('');
  let draftRemind = $state('');
  let draftRemindRepeat = $state<RemindRepeat | null>(null);
  let editSnapshot = $state<NoteEditSnapshot | null>(null);
  let conflictMessage = $state<string | null>(null);
  let saveError = $state<string | null>(null);
  let remindCheckNow = $state(Date.now());
  let saving = $state(false);
  let togglingPrivate = $state(false);
  let rowEl = $state<HTMLDivElement | null>(null);
  let moreBtnEl = $state<HTMLButtonElement | null>(null);
  let moreMenuEl = $state<HTMLDivElement | null>(null);
  let localMenuOpen = $state(false);
  let menuDropUp = $state(false);
  let showTearoffTip = $state(false);
  let tearoffTipTimer: ReturnType<typeof setTimeout> | null = null;
  let wasExpanded = false;
  let draftSyncedNoteId = '';
  let lastSeenRemoteVersion = -1;
  let hydratingSession = false;

  const isRowMenuOpen = $derived(onmenuopenchange ? Boolean(menuOpen) : localMenuOpen);

  function setRowMenuOpen(next: boolean): void {
    if (onmenuopenchange) {
      onmenuopenchange(next);
    } else {
      localMenuOpen = next;
    }
  }

  function toggleRowMenu(event: MouseEvent): void {
    event.stopPropagation();
    dismissTearoffTip();
    if (isRowMenuOpen) {
      setRowMenuOpen(false);
      return;
    }
    if (moreBtnEl) {
      const btnRect = moreBtnEl.getBoundingClientRect();
      const scrollHost =
        moreBtnEl.closest('.todo-list') ?? moreBtnEl.closest('.zm-scroll');
      const hostRect = scrollHost
        ? scrollHost.getBoundingClientRect()
        : { top: 0, bottom: window.innerHeight };
      const spaceBelow = hostRect.bottom - btnRect.bottom;
      const spaceAbove = btnRect.top - hostRect.top;
      menuDropUp = spaceBelow < 188 && spaceAbove > spaceBelow;
    } else {
      menuDropUp = false;
    }
    setRowMenuOpen(true);
  }

  $effect(() => {
    if (expanded && isRowMenuOpen) {
      setRowMenuOpen(false);
    }
  });

  $effect(() => {
    if (!isRowMenuOpen) return;
    const handleOutsideMouseDown = (event: MouseEvent): void => {
      const target = event.target as Node | null;
      if (!target) return;
      if (moreMenuEl?.contains(target) || moreBtnEl?.contains(target)) return;
      setRowMenuOpen(false);
    };
    const handleMenuKeydown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        setRowMenuOpen(false);
      }
    };
    window.addEventListener('mousedown', handleOutsideMouseDown, true);
    window.addEventListener('keydown', handleMenuKeydown, true);
    return () => {
      window.removeEventListener('mousedown', handleOutsideMouseDown, true);
      window.removeEventListener('keydown', handleMenuKeydown, true);
    };
  });

  $effect(() => {
    return () => {
      if (tearoffTipTimer) {
        clearTimeout(tearoffTipTimer);
        tearoffTipTimer = null;
      }
    };
  });

  function dismissTearoffTip(): void {
    showTearoffTip = false;
    if (tearoffTipTimer) {
      clearTimeout(tearoffTipTimer);
      tearoffTipTimer = null;
    }
  }

  function handleRowMouseEnter(): void {
    if (rowEl && onrowhover) {
      onrowhover(rowEl);
    }
    if (!suppressTearoffTip && !hasSeenTearoffTip()) {
      markTearoffTipSeen();
      showTearoffTip = true;
      if (tearoffTipTimer) clearTimeout(tearoffTipTimer);
      tearoffTipTimer = setTimeout(() => {
        showTearoffTip = false;
        tearoffTipTimer = null;
      }, 3000);
    }
  }

  function buildCurrentDraft(snapshotOverride?: NoteEditSnapshot | null): NoteEditDraft {
    const snap = snapshotOverride ?? editSnapshot;
    const resolvedRemindAt = resolveDraftRemindAt(draftRemind, snap?.remindAt ?? note.remindAt);
    return {
      title: draftTitle,
      content: draftContent,
      groupId: draftGroupId || null,
      remindAt: resolvedRemindAt,
      remindRepeat: resolvedRemindAt === null ? null : draftRemindRepeat
    };
  }

  function applyDraftAndSnapshot(nextDraft: NoteEditDraft, nextSnap: NoteEditSnapshot): void {
    draftTitle = nextDraft.title;
    draftContent = nextDraft.content;
    draftGroupId = nextDraft.groupId ?? '';
    draftRemind = toDatetimeLocalValue(nextDraft.remindAt);
    draftRemindRepeat = nextDraft.remindAt === null ? null : (nextDraft.remindRepeat ?? null);
    editSnapshot = nextSnap;
  }

  function emitDraftSessionSnapshot(): void {
    if (!expanded || !editSnapshot || draftSyncedNoteId !== note.id) return;
    ondraftsessionchange?.({
      noteId: note.id,
      draftTitle,
      draftContent,
      draftGroupId,
      draftRemind,
      draftRemindRepeat,
      snapshot: editSnapshot,
      conflictMessage,
      saveError
    });
  }

  // Initialize / restore drafts when opening (or remounting across lists), and merge unrelated
  // remote updates without clobbering locally modified fields.
  $effect(() => {
    const isOpen = expanded;
    const currentId = note.id;
    const currentVersion = note.version;
    const remoteSnap = createNoteEditSnapshot(note);

    if (isOpen && (!wasExpanded || draftSyncedNoteId !== currentId)) {
      hydratingSession = true;
      const existing = untrack(() => draftSession);
      if (existing && existing.noteId === currentId) {
        draftTitle = existing.draftTitle;
        draftContent = existing.draftContent;
        draftGroupId = existing.draftGroupId;
        draftRemind = existing.draftRemind;
        draftRemindRepeat = existing.draftRemindRepeat ?? null;
        editSnapshot = existing.snapshot;
        conflictMessage = existing.conflictMessage;
        saveError = existing.saveError;
        if (existing.snapshot.version !== currentVersion) {
          const synced = syncNoteEditStateWithRemote(
            {
              title: existing.draftTitle,
              content: existing.draftContent,
              groupId: existing.draftGroupId || null,
              remindAt: resolveDraftRemindAt(existing.draftRemind, existing.snapshot.remindAt),
              remindRepeat: existing.draftRemindRepeat ?? null
            },
            existing.snapshot,
            remoteSnap
          );
          applyDraftAndSnapshot(synced.draft, synced.snapshot);
          if (synced.remoteConflictingFields.length > 0 && !conflictMessage) {
            conflictMessage = `该备忘的${formatConflictFieldLabels(synced.remoteConflictingFields)}已在其他窗口修改，已保留当前草稿`;
          }
        }
      } else {
        draftTitle = note.title;
        draftContent = note.content;
        draftGroupId = note.groupId ?? '';
        draftRemind = toDatetimeLocalValue(note.remindAt);
        draftRemindRepeat = note.remindRepeat ?? null;
        editSnapshot = remoteSnap;
        conflictMessage = null;
        saveError = null;
      }
      remindCheckNow = Date.now();
      draftSyncedNoteId = currentId;
      lastSeenRemoteVersion = currentVersion;
      hydratingSession = false;
      emitDraftSessionSnapshot();
    } else if (isOpen && currentVersion !== lastSeenRemoteVersion) {
      // Defer self-echo reconciliation while `saveEdits()` is in flight; `saveEdits()` reconciles
      // against the exact submitted draft snapshot as soon as the IPC response resolves.
      if (untrack(() => saving)) {
        return;
      }
      lastSeenRemoteVersion = currentVersion;
      const baseSnap = untrack(() => editSnapshot);
      if (baseSnap) {
        const currentDraft = untrack(() => buildCurrentDraft(baseSnap));
        const synced = syncNoteEditStateWithRemote(currentDraft, baseSnap, remoteSnap);
        applyDraftAndSnapshot(synced.draft, synced.snapshot);
        if (synced.remoteConflictingFields.length > 0) {
          conflictMessage = `该备忘的${formatConflictFieldLabels(synced.remoteConflictingFields)}已在其他窗口修改，已保留当前草稿`;
        }
      }
    } else if (!isOpen) {
      draftSyncedNoteId = '';
      lastSeenRemoteVersion = -1;
      editSnapshot = null;
      conflictMessage = null;
      saveError = null;
    }
    wasExpanded = isOpen;
  });

  // Sync active draft upward to DrawerApp so remounts across pinned/unpinned/done lists never lose edits.
  $effect(() => {
    if (!expanded || !editSnapshot || draftSyncedNoteId !== note.id || hydratingSession) return;
    const session: InlineEditSession = {
      noteId: note.id,
      draftTitle,
      draftContent,
      draftGroupId,
      draftRemind,
      draftRemindRepeat,
      snapshot: editSnapshot,
      conflictMessage,
      saveError
    };
    ondraftsessionchange?.(session);
  });

  // Register reliable save flusher while expanded so pin/toggle-done can save-first.
  $effect(() => {
    if (!expanded || !onregisterflusher) return;
    const unregister = onregisterflusher(saveEdits);
    return () => {
      unregister();
    };
  });

  $effect(() => {
    onsavingchange?.(saving);
    return () => {
      onsavingchange?.(false);
    };
  });

  const baseSnapshot = $derived(editSnapshot ?? createNoteEditSnapshot(note));
  const draftRemindMs = $derived(resolveDraftRemindAt(draftRemind, baseSnapshot.remindAt));
  const remindChanged = $derived(draftRemindMs !== baseSnapshot.remindAt);

  const hasUnsavedChanges = $derived.by(() => {
    if (!expanded) return false;
    return getDirtyNoteFields(buildCurrentDraft(baseSnapshot), baseSnapshot).length > 0;
  });

  $effect(() => {
    if (expanded) {
      ondirtychange?.(hasUnsavedChanges);
      return () => {
        ondirtychange?.(false);
      };
    }
  });

  const effectiveNow = $derived(nowTick ?? Date.now());
  const isOverdue = $derived(
    note.remindAt !== null && !note.isDone && note.remindAt < effectiveNow
  );
  const isCrossDay = $derived(isCrossDayNote(note.createdAt, effectiveNow));
  const recordedAtLabel = $derived(
    isCrossDay ? formatRecordedAtLabel(note.createdAt, effectiveNow) : ''
  );
  const remindPresets = $derived(buildRemindPresets(remindCheckNow));
  const minRemindDate = $derived(formatLocalDateInput(remindCheckNow));
  const isDraftRemindPast = $derived(
    remindChanged &&
      draftRemindMs !== null &&
      draftRemindMs <= Math.max(remindCheckNow, nowTick ?? 0)
  );
  const attachmentCount = $derived(extractAttachmentsFromHtml(note.content).length);
  const contentPreview = $derived.by(() => {
    const plain = richHtmlToPlainText(note.content).replace(/\s+/g, ' ').trim();
    if (attachmentCount > 0) {
      return plain.replace(/\[图片\]/g, '').replace(/\s+/g, ' ').trim();
    }
    return plain;
  });
  const titleSegments = $derived(splitTextWithLinks(note.title));
  const previewSegments = $derived(splitTextWithLinks(contentPreview));
  const isPrivateNote = $derived(isNotePrivate(note));
  const isContentMasked = $derived(shouldMaskNoteContent(isPrivateNote, false, expanded));
  const hasNonSensitiveMeta = $derived(
    Boolean(
      group ||
        note.remindAt ||
        isCrossDay ||
        note.isPinned ||
        note.isMenubarPinned ||
        isPrivateNote
    )
  );

  async function handleTogglePrivate(): Promise<void> {
    if (togglingPrivate) return;
    const nextPrivate = !isPrivateNote;
    if (ontoggleprivate) {
      ontoggleprivate(note, nextPrivate);
      return;
    }
    togglingPrivate = true;
    try {
      const patch = buildNotePrivacyPatch(note, nextPrivate);
      if (onupdate) {
        await onupdate(patch);
      } else {
        await updateNote(patch);
      }
    } catch {
      // Ignore transient toggle errors in standalone fallback path
    } finally {
      togglingPrivate = false;
    }
  }

  function handleReadonlyLinkClick(event: MouseEvent, href: string): void {
    event.preventDefault();
    event.stopPropagation();
    void openExternalUrl(href).catch(() => {});
  }

  function toggleExpand(): void {
    onexpand(expanded ? null : note.id);
  }

  function reloadLatestRemoteNote(): void {
    const latestSnap = createNoteEditSnapshot(note);
    draftTitle = note.title;
    draftContent = note.content;
    draftGroupId = note.groupId ?? '';
    draftRemind = toDatetimeLocalValue(note.remindAt);
    draftRemindRepeat = note.remindRepeat ?? null;
    editSnapshot = latestSnap;
    lastSeenRemoteVersion = note.version;
    conflictMessage = null;
    saveError = null;
    remindCheckNow = Date.now();
  }

  function formatSaveError(err: unknown): string {
    if (err instanceof Error && err.message.trim()) return err.message.trim();
    if (typeof err === 'string' && err.trim()) return err.trim();
    return '保存失败，已保留当前草稿';
  }

  async function saveEdits(opts?: {
    force?: boolean;
    closeOnSuccess?: boolean;
  }): Promise<boolean> {
    if (saving) return false;
    const closeOnSuccess = opts?.closeOnSuccess !== false;
    const force = Boolean(opts?.force);
    const submittedSnapshot = editSnapshot ?? createNoteEditSnapshot(note);
    const submittedDraft = buildCurrentDraft(submittedSnapshot);
    const submittedRemindInput = draftRemind;
    const freshNow = Date.now();
    remindCheckNow = freshNow;

    if (
      submittedDraft.remindAt !== submittedSnapshot.remindAt &&
      submittedDraft.remindAt !== null &&
      submittedDraft.remindAt <= freshNow
    ) {
      saveError = '提醒时间必须晚于当前时间，已保留草稿';
      return false;
    }

    const patchedFields = getDirtyNoteFields(submittedDraft, submittedSnapshot);
    const patch = buildNoteUpdatePatch(note.id, submittedDraft, submittedSnapshot, { force });
    if (!patch) {
      conflictMessage = null;
      saveError = null;
      if (closeOnSuccess) {
        onexpand(null);
      }
      return true;
    }

    saving = true;
    saveError = null;
    try {
      const updated = await onupdate(patch);
      const liveDraft = buildCurrentDraft(submittedSnapshot);
      const reconciled = reconcileAfterSaveResponse(
        liveDraft,
        submittedDraft,
        submittedSnapshot,
        updated,
        patchedFields
      );

      let nextDraft = reconciled.draft;
      let nextSnapshot = reconciled.snapshot;
      const conflictingFields = [...reconciled.remoteConflictingFields];
      let latestVersion = updated.version;

      if (note.version > updated.version) {
        const syncedNewer = syncNoteEditStateWithRemote(
          nextDraft,
          nextSnapshot,
          createNoteEditSnapshot(note)
        );
        nextDraft = syncedNewer.draft;
        nextSnapshot = syncedNewer.snapshot;
        latestVersion = note.version;
        for (const f of syncedNewer.remoteConflictingFields) {
          if (!conflictingFields.includes(f)) {
            conflictingFields.push(f);
          }
        }
      }

      draftTitle = nextDraft.title;
      draftContent = nextDraft.content;
      draftGroupId = nextDraft.groupId ?? '';
      if (draftRemind === submittedRemindInput) {
        draftRemind = toDatetimeLocalValue(nextDraft.remindAt);
      }
      draftRemindRepeat = nextDraft.remindAt === null ? null : (nextDraft.remindRepeat ?? null);
      editSnapshot = nextSnapshot;
      lastSeenRemoteVersion = latestVersion;

      if (conflictingFields.length > 0) {
        conflictMessage = `该备忘的${formatConflictFieldLabels(conflictingFields)}已在其他窗口修改，已保留当前草稿`;
        saveError = null;
        emitDraftSessionSnapshot();
        return false;
      }

      conflictMessage = null;
      saveError = null;

      // If the user typed additional edits while this save was in flight, keep the editor open
      // with their new draft intact and prevent callers (pin / toggle-done) from switching away.
      if (reconciled.hasPostSubmitEdits) {
        emitDraftSessionSnapshot();
        return false;
      }

      if (closeOnSuccess) {
        onexpand(null);
      } else {
        emitDraftSessionSnapshot();
      }
      return true;
    } catch (err) {
      if (isNoteConflictError(err)) {
        conflictMessage = formatNoteConflictMessage(err);
        saveError = null;
      } else {
        saveError = formatSaveError(err);
      }
      return false;
    } finally {
      saving = false;
    }
  }

  function handleEditorKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      onexpand(null);
    } else if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
      event.preventDefault();
      void saveEdits();
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={rowEl}
  class="todo-row"
  class:is-onboarding-checkbox={onboardingMode === 'checkbox'}
  class:is-onboarding-tearoff={onboardingMode === 'tearoff'}
  data-note-id={note.id}
  onmouseenter={handleRowMouseEnter}
>
  <span class="checkbox-anchor" data-onboarding-checkbox={onboardingMode === 'checkbox' ? 'true' : undefined}>
    <TodoCheckbox
      checked={note.isDone}
      {skinId}
      ariaLabel={note.isDone ? '标记为未完成' : '标记为已完成'}
      ontoggle={() => ontoggle(note)}
    />
  </span>

  <div
    role="button"
    tabindex="0"
    class="todo-body-btn"
    onclick={toggleExpand}
    onkeydown={(e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        toggleExpand();
      }
    }}
    title="点击展开备注与提醒"
  >
    {#if isContentMasked}
      <PrivacyMaskCover masked={true}>
        <div class="todo-headline">
          {#if skinId === 'cyber-neon'}
            <span class="cyber-prompt" aria-hidden="true">&gt;</span>
          {/if}
          <span class="todo-title-text" class:is-done={note.isDone}>
            {#each titleSegments as seg, idx (idx)}
              {#if seg.href}
                <a
                  class="readonly-note-link"
                  href={seg.href}
                  title={`点击打开 ${seg.href}`}
                  onclick={(e) => handleReadonlyLinkClick(e, seg.href!)}
                >{seg.text}</a>
              {:else}
                {seg.text}
              {/if}
            {/each}
          </span>
        </div>

        {#if attachmentCount > 0 || contentPreview}
          <div class="todo-meta todo-privacy-preview">
            {#if attachmentCount > 0}
              <span class="meta-att-badge" title={`包含 ${attachmentCount} 张截图`}>
                <svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                  <path d={ICONS.image} />
                </svg>
                {attachmentCount}
              </span>
            {/if}
            {#if contentPreview}
              <span class="meta-snippet">
                {#each previewSegments as seg, idx (idx)}
                  {#if seg.href}
                    <a
                      class="readonly-note-link"
                      href={seg.href}
                      title={`点击打开 ${seg.href}`}
                      onclick={(e) => handleReadonlyLinkClick(e, seg.href!)}
                    >{seg.text}</a>
                  {:else}
                    {seg.text}
                  {/if}
                {/each}
              </span>
            {/if}
          </div>
        {/if}
      </PrivacyMaskCover>

      {#if hasNonSensitiveMeta}
        <div class="todo-meta">
          {#if group}
            <span class="meta-dot-tag">
              <span class="dot" style={`background:${group.color}`}></span>
              {group.name}
            </span>
          {/if}
          {#if note.isPinned}
            <span class="meta-icon" title="已置顶" aria-label="已置顶">
              <svg viewBox="0 0 16 16" width="11" height="11" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" aria-hidden="true">
                <path d={ICONS.star} />
              </svg>
            </span>
          {/if}
          {#if note.isMenubarPinned}
            <span class="meta-icon is-accent" title="已钉在菜单栏" aria-label="已钉在菜单栏">
              <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={ICONS.menubar} />
              </svg>
            </span>
          {/if}
          {#if isPrivateNote}
            <span class="meta-icon is-accent" title="已开启隐私遮罩" aria-label="已开启隐私遮罩">
              <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={LOCK_CLOSED_ICON} />
              </svg>
            </span>
          {/if}
          {#if isCrossDay}
            <span class="meta-recorded" title={`录入时间：${formatShortDateTime(note.createdAt, effectiveNow)}`}>
              {recordedAtLabel}
            </span>
          {/if}
          {#if note.remindAt}
            <span
              class="meta-remind"
              class:is-overdue={isOverdue}
              title={note.remindRepeat
                ? `提醒：${formatShortDateTime(note.remindAt, effectiveNow)}（${formatRemindRepeatLabel(note.remindRepeat)}重复）`
                : `提醒：${formatShortDateTime(note.remindAt, effectiveNow)}`}
            >
              {formatShortDateTime(note.remindAt, effectiveNow)}{#if note.remindRepeat}<span class="meta-repeat-badge">↻{formatRemindRepeatLabel(note.remindRepeat)}</span>{/if}
            </span>
          {/if}
        </div>
      {/if}
    {:else}
      <div class="todo-headline">
        {#if skinId === 'cyber-neon'}
          <span class="cyber-prompt" aria-hidden="true">&gt;</span>
        {/if}
        <span class="todo-title-text" class:is-done={note.isDone}>
          {#each titleSegments as seg, idx (idx)}
            {#if seg.href}
              <a
                class="readonly-note-link"
                href={seg.href}
                title={`点击打开 ${seg.href}`}
                onclick={(e) => handleReadonlyLinkClick(e, seg.href!)}
              >{seg.text}</a>
            {:else}
              {seg.text}
            {/if}
          {/each}
        </span>
      </div>

      {#if !expanded && (group || contentPreview || attachmentCount > 0 || note.remindAt || isCrossDay || note.isPinned || note.isMenubarPinned)}
        <div class="todo-meta">
          {#if group}
            <span class="meta-dot-tag">
              <span class="dot" style={`background:${group.color}`}></span>
              {group.name}
            </span>
          {/if}
          {#if note.isPinned}
            <span class="meta-icon" title="已置顶" aria-label="已置顶">
              <svg viewBox="0 0 16 16" width="11" height="11" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" aria-hidden="true">
                <path d={ICONS.star} />
              </svg>
            </span>
          {/if}
          {#if note.isMenubarPinned}
            <span class="meta-icon is-accent" title="已钉在菜单栏" aria-label="已钉在菜单栏">
              <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={ICONS.menubar} />
              </svg>
            </span>
          {/if}
          {#if isPrivateNote}
            <span class="meta-icon is-accent" title="已开启隐私遮罩" aria-label="已开启隐私遮罩">
              <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={LOCK_CLOSED_ICON} />
              </svg>
            </span>
          {/if}
          {#if isCrossDay}
            <span class="meta-recorded" title={`录入时间：${formatShortDateTime(note.createdAt, effectiveNow)}`}>
              {recordedAtLabel}
            </span>
          {/if}
          {#if note.remindAt}
            <span
              class="meta-remind"
              class:is-overdue={isOverdue}
              title={note.remindRepeat
                ? `提醒：${formatShortDateTime(note.remindAt, effectiveNow)}（${formatRemindRepeatLabel(note.remindRepeat)}重复）`
                : `提醒：${formatShortDateTime(note.remindAt, effectiveNow)}`}
            >
              {formatShortDateTime(note.remindAt, effectiveNow)}{#if note.remindRepeat}<span class="meta-repeat-badge">↻{formatRemindRepeatLabel(note.remindRepeat)}</span>{/if}
            </span>
          {/if}
          {#if attachmentCount > 0}
            <span class="meta-att-badge" title={`包含 ${attachmentCount} 张截图`}>
              <svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={ICONS.image} />
              </svg>
              {attachmentCount}
            </span>
          {/if}
          {#if contentPreview}
            <span class="meta-snippet">
              {#each previewSegments as seg, idx (idx)}
                {#if seg.href}
                  <a
                    class="readonly-note-link"
                    href={seg.href}
                    title={`点击打开 ${seg.href}`}
                    onclick={(e) => handleReadonlyLinkClick(e, seg.href!)}
                  >{seg.text}</a>
                {:else}
                  {seg.text}
                {/if}
              {/each}
            </span>
          {/if}
        </div>
      {/if}
    {/if}
  </div>

  <div
    class="todo-actions"
    class:has-tip={showTearoffTip}
    class:is-menu-open={isRowMenuOpen}
    class:is-onboarding-visible={onboardingMode === 'tearoff'}
    class:is-onboarding-muted={onboardingMode === 'checkbox'}
  >
    {#if showTearoffTip}
      <div class="tearoff-tip-bubble" role="tooltip">拖出来可以钉在桌面哦</div>
    {/if}
    <button
      type="button"
      class="action-btn"
      class:is-onboarding-highlight={onboardingMode === 'tearoff'}
      data-onboarding-tearoff={onboardingMode === 'tearoff' ? 'true' : undefined}
      title="撕出为桌面便签"
      aria-label="撕出为桌面便签"
      onclick={(e) => {
        e.stopPropagation();
        dismissTearoffTip();
        setRowMenuOpen(false);
        ontearoff(note);
      }}
    >
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
        <path d={ICONS.tearOff} />
      </svg>
    </button>

    <button
      bind:this={moreBtnEl}
      type="button"
      class="action-btn"
      class:is-active={isRowMenuOpen}
      title="更多操作"
      aria-label="更多操作"
      aria-haspopup="menu"
      aria-expanded={isRowMenuOpen}
      onclick={toggleRowMenu}
    >
      <svg viewBox="0 0 16 16" width="13" height="13" fill="currentColor" aria-hidden="true">
        <path d={ICONS.more} />
      </svg>
    </button>

    {#if isRowMenuOpen}
      <div
        bind:this={moreMenuEl}
        class="row-more-menu"
        class:is-drop-up={menuDropUp}
        role="menu"
        tabindex="-1"
        aria-label="便签操作"
      >
        <button
          type="button"
          role="menuitem"
          class="row-menu-item"
          class:is-active={note.isPinned}
          onclick={(e) => {
            e.stopPropagation();
            setRowMenuOpen(false);
            onpintop(note);
          }}
        >
          <svg viewBox="0 0 16 16" width="13" height="13" fill={note.isPinned ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d={ICONS.star} />
          </svg>
          <span>{note.isPinned ? '取消置顶' : '列表置顶'}</span>
        </button>

        <button
          type="button"
          role="menuitem"
          class="row-menu-item"
          class:is-active={note.isMenubarPinned}
          onclick={(e) => {
            e.stopPropagation();
            setRowMenuOpen(false);
            onpinmenubar(note);
          }}
        >
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d={ICONS.menubar} />
          </svg>
          <span>{note.isMenubarPinned ? '取消菜单栏' : '钉在菜单栏'}</span>
        </button>

        <button
          type="button"
          role="menuitemcheckbox"
          class="row-menu-item"
          class:is-active={Boolean(note.isPrivate)}
          aria-label={note.isPrivate ? '取消隐私遮罩' : '开启隐私遮罩（防偷窥）'}
          aria-checked={Boolean(note.isPrivate)}
          disabled={togglingPrivate}
          onclick={(e) => {
            e.stopPropagation();
            setRowMenuOpen(false);
            void handleTogglePrivate();
          }}
        >
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d={note.isPrivate ? LOCK_CLOSED_ICON : LOCK_OPEN_ICON} />
          </svg>
          <span>{note.isPrivate ? '取消遮罩' : '隐私遮罩'}</span>
        </button>

        {#if note.isDone && onarchive}
          <button
            type="button"
            role="menuitem"
            class="row-menu-item"
            onclick={(e) => {
              e.stopPropagation();
              setRowMenuOpen(false);
              onarchive(note);
            }}
          >
            <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d={ICONS.archive} />
            </svg>
            <span>移入归档</span>
          </button>
        {/if}

        <div class="row-menu-divider" role="separator"></div>

        <button
          type="button"
          role="menuitem"
          class="row-menu-item is-danger"
          onclick={(e) => {
            e.stopPropagation();
            setRowMenuOpen(false);
            ondelete(note);
          }}
        >
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d={ICONS.trash} />
          </svg>
          <span>删除</span>
        </button>
      </div>
    {/if}
  </div>
</div>

{#if expanded}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="inline-editor" onkeydown={handleEditorKeydown}>
    <input
      class="editor-title-input"
      type="text"
      bind:value={draftTitle}
      placeholder="备忘标题"
    />
    <RichNoteEditor
      value={draftContent}
      placeholder="添加详细备注、链接或步骤…"
      compact={true}
      onchange={(html) => {
        draftContent = html;
      }}
    />

    <div class="editor-controls">
      <label class="editor-field">
        <span>分组</span>
        <select bind:value={draftGroupId}>
          <option value="">默认收件箱</option>
          {#each groups as g (g.id)}
            <option value={g.id}>{g.name}</option>
          {/each}
        </select>
      </label>

      <div class="editor-field">
        <span>提醒</span>
        <div class="editor-remind-presets">
          {#each remindPresets as preset (preset.id)}
            <button
              type="button"
              class="editor-remind-chip"
              onclick={() => {
                const freshNow = Date.now();
                remindCheckNow = freshNow;
                draftRemind = toDatetimeLocalValue(preset.resolveAt(freshNow));
              }}
            >
              {preset.label}
            </button>
          {/each}
        </div>
        <DateTimePicker
          bind:value={draftRemind}
          minDate={minRemindDate}
          invalid={isDraftRemindPast}
          compact={true}
          autoDefaultTime={true}
          onchange={() => {
            remindCheckNow = Date.now();
          }}
        />
        {#if draftRemind.trim()}
          <div class="editor-repeat-row" role="radiogroup" aria-label="重复提醒周期">
            <span class="editor-repeat-label">重复</span>
            {#each REPEAT_OPTIONS as opt (opt.id ?? 'none')}
              <button
                type="button"
                role="radio"
                aria-checked={draftRemindRepeat === opt.id}
                class="editor-repeat-chip"
                class:is-active={draftRemindRepeat === opt.id}
                onclick={() => {
                  draftRemindRepeat = opt.id;
                }}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        {/if}
        {#if isDraftRemindPast}
          <span class="editor-remind-warning" role="alert">请选择晚于现在的时间</span>
        {/if}
      </div>
    </div>

    {#if conflictMessage}
      <div class="editor-conflict-alert" role="alert">
        <div class="editor-conflict-text">
          <strong>检测到多窗口编辑冲突</strong>
          <span>{conflictMessage}</span>
        </div>
        <div class="editor-conflict-actions">
          <button
            type="button"
            class="editor-btn is-primary"
            disabled={saving || isDraftRemindPast}
            onclick={() => void saveEdits({ force: true })}
          >
            覆盖保存
          </button>
          <button
            type="button"
            class="editor-btn"
            disabled={saving}
            onclick={reloadLatestRemoteNote}
          >
            加载最新
          </button>
        </div>
      </div>
    {:else if saveError}
      <div class="editor-conflict-alert" role="alert">
        <div class="editor-conflict-text">
          <strong>保存失败，草稿已保留</strong>
          <span>{saveError}</span>
        </div>
        <div class="editor-conflict-actions">
          <button
            type="button"
            class="editor-btn is-primary"
            disabled={saving || isDraftRemindPast}
            onclick={() => void saveEdits()}
          >
            重试保存
          </button>
        </div>
      </div>
    {/if}

    <div class="editor-footer">
      {#if draftRemind}
        <button
          type="button"
          class="editor-link-btn"
          onclick={() => {
            draftRemind = '';
            draftRemindRepeat = null;
            remindCheckNow = Date.now();
          }}
        >
          清除提醒
        </button>
      {/if}
      <div class="editor-footer-right">
        <button type="button" class="editor-btn" onclick={() => onexpand(null)}>
          取消
        </button>
        <button
          type="button"
          class="editor-btn is-primary"
          disabled={saving || isDraftRemindPast}
          onclick={() => void saveEdits()}
        >
          {saving ? '保存中…' : '保存'}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .todo-row {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }

  .checkbox-anchor {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    border-radius: 50%;
  }

  .todo-row.is-onboarding-checkbox .checkbox-anchor {
    box-shadow: 0 0 0 2px var(--accent), 0 0 0 5px var(--accent-soft);
  }

  .todo-row.is-onboarding-checkbox .todo-body-btn,
  .todo-row.is-onboarding-tearoff .todo-body-btn {
    pointer-events: none;
  }

  .todo-body-btn {
    flex: 1;
    min-width: 0;
    padding: 1px 0 0;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .todo-headline {
    width: 100%;
    font-size: var(--zm-font-title, 13px);
    line-height: 1.42;
    color: var(--text-primary);
    display: flex;
    align-items: baseline;
    gap: 4px;
  }

  .cyber-prompt {
    color: var(--accent);
    font-weight: 700;
    font-size: var(--zm-font-body, 12px);
    flex-shrink: 0;
  }

  .todo-meta {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 6px;
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.35;
    color: var(--text-muted);
    min-width: 0;
    overflow: hidden;
  }

  .todo-privacy-preview {
    margin-top: 2px;
  }

  .meta-dot-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .meta-dot-tag .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .meta-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    flex-shrink: 0;
    line-height: 1;
  }

  .meta-icon.is-accent {
    color: var(--accent);
  }

  .meta-recorded {
    padding: 0 5px;
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-muted);
    font-size: calc(var(--zm-font-meta, 11px) - 0.5px);
    flex-shrink: 0;
    white-space: nowrap;
  }

  .meta-remind {
    color: var(--text-secondary);
    font-size: var(--zm-font-meta, 11px);
    flex-shrink: 0;
    white-space: nowrap;
  }

  .meta-remind.is-overdue {
    padding: 0 5px;
    border-radius: 999px;
    background: rgba(229, 72, 77, 0.14);
    color: var(--danger);
    font-weight: 500;
  }

  .meta-repeat-badge {
    margin-left: 3px;
    padding: 0 4px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: calc(var(--zm-font-meta, 11px) - 1px);
    font-weight: 500;
  }

  .meta-snippet {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
  }

  .meta-att-badge {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 0 5px;
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: calc(var(--zm-font-meta, 11px) - 0.5px);
    flex-shrink: 0;
  }

  .readonly-note-link {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }

  .readonly-note-link:hover {
    opacity: 0.85;
  }

  /* Floating pill toolbar aligned to first line, zero resting width */
  .todo-actions {
    position: absolute;
    top: -4px;
    right: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 0;
    padding: 2px;
    border-radius: 8px;
    background: var(--bg-popover, #ffffff);
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.08));
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.08);
    opacity: 0;
    pointer-events: none;
    transform: translate3d(4px, 0, 0);
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  :global(.todo-card:hover) .todo-actions,
  :global(.todo-card:focus-within) .todo-actions,
  :global(.todo-card.is-expanded) .todo-actions,
  .todo-actions.has-tip,
  .todo-actions.is-menu-open,
  .todo-actions.is-onboarding-visible {
    opacity: 1;
    pointer-events: auto;
    transform: translate3d(0, 0, 0);
  }

  .todo-actions.is-menu-open {
    z-index: 24;
  }

  .todo-actions.is-onboarding-muted {
    opacity: 0 !important;
    pointer-events: none !important;
  }

  .todo-actions.is-onboarding-visible .action-btn:not(.is-onboarding-highlight) {
    opacity: 0.32;
    pointer-events: none;
  }

  .action-btn.is-onboarding-highlight {
    background: var(--accent);
    color: var(--accent-contrast);
    box-shadow: 0 0 0 2px var(--accent-soft);
  }

  .action-btn.is-onboarding-highlight:hover {
    background: var(--accent);
    color: var(--accent-contrast);
    opacity: 0.92;
  }

  .tearoff-tip-bubble {
    position: absolute;
    right: calc(100% + 7px);
    top: 50%;
    transform: translateY(-50%);
    padding: 4px 8px;
    border-radius: 7px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.3;
    white-space: nowrap;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.2);
    pointer-events: none;
    z-index: 6;
  }

  .tearoff-tip-bubble::after {
    content: '';
    position: absolute;
    left: 100%;
    top: 50%;
    transform: translateY(-50%);
    border: 4px solid transparent;
    border-left-color: var(--accent);
  }

  .action-btn {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .action-btn:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .action-btn.is-active {
    color: var(--accent);
    background: var(--accent-soft);
  }

  .row-more-menu {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    min-width: 132px;
    padding: 4px;
    border-radius: 10px;
    background: var(--bg-popover, #ffffff);
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.1));
    box-shadow: var(--shadow-popover, 0 8px 24px rgba(15, 23, 42, 0.14));
    display: flex;
    flex-direction: column;
    gap: 1px;
    z-index: 30;
  }

  .row-more-menu.is-drop-up {
    top: auto;
    bottom: calc(100% + 4px);
  }

  .row-menu-item {
    width: 100%;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 11.5px;
    line-height: 1.3;
    padding: 6px 8px;
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    text-align: left;
    white-space: nowrap;
    transition: background-color 130ms ease, color 130ms ease;
  }

  .row-menu-item svg {
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .row-menu-item:hover:not(:disabled) {
    background: var(--bg-chip);
  }

  .row-menu-item.is-active {
    color: var(--accent);
    font-weight: 500;
  }

  .row-menu-item.is-active svg {
    color: var(--accent);
  }

  .row-menu-item.is-danger {
    color: var(--danger, #e5484d);
  }

  .row-menu-item.is-danger svg {
    color: var(--danger, #e5484d);
  }

  .row-menu-item.is-danger:hover:not(:disabled) {
    background: rgba(229, 72, 77, 0.12);
  }

  .row-menu-item:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .row-menu-divider {
    height: 1px;
    margin: 3px 4px;
    background: var(--border-subtle);
  }

  .inline-editor {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .editor-title-input {
    width: 100%;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: var(--zm-font-input, 13px);
    padding: 5px 8px;
    outline: none;
    transition: border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .editor-field select {
    width: 100%;
    min-width: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: var(--zm-font-body, 12px);
    padding: 5px 8px;
    outline: none;
    transition: border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .editor-title-input:focus,
  .editor-field select:focus {
    border-color: var(--border-subtle);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .editor-controls {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .editor-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    font-size: var(--zm-font-meta, 11px);
    color: var(--text-muted);
  }

  .editor-remind-presets {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .editor-remind-chip {
    padding: 2px 7px;
    border: 1px solid transparent;
    border-radius: 999px;
    background: var(--bg-chip, rgba(15, 23, 42, 0.05));
    color: var(--text-secondary);
    font-size: 10.5px;
    line-height: 1.45;
    cursor: pointer;
    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
  }

  .editor-remind-chip:hover {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .editor-repeat-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-top: 2px;
  }

  .editor-repeat-label {
    font-size: 10.5px;
    color: var(--text-muted);
    margin-right: 2px;
  }

  .editor-repeat-chip {
    padding: 1.5px 7px;
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 10.5px;
    line-height: 1.45;
    cursor: pointer;
    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
  }

  .editor-repeat-chip:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .editor-repeat-chip.is-active {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 500;
  }

  .editor-remind-warning {
    font-size: 10.5px;
    color: var(--danger, #e5484d);
    line-height: 1.35;
  }

  .editor-conflict-alert {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 7px 9px;
    border-radius: 7px;
    background: rgba(229, 72, 77, 0.1);
    border: 1px solid rgba(229, 72, 77, 0.28);
  }

  .editor-conflict-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 11px;
    line-height: 1.4;
    color: var(--text-primary);
  }

  .editor-conflict-text strong {
    color: var(--danger, #e5484d);
    font-weight: 600;
  }

  .editor-conflict-text span {
    color: var(--text-secondary);
    word-break: break-word;
  }

  .editor-conflict-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .editor-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    margin-top: 2px;
  }

  .editor-footer-right {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }

  .editor-link-btn {
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: var(--zm-font-meta, 11px);
    cursor: pointer;
    padding: 2px 4px;
    transition: color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .editor-link-btn:hover {
    color: var(--danger);
  }

  .editor-btn {
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    border-radius: 6px;
    font-size: var(--zm-font-meta, 11px);
    padding: 4px 10px;
    cursor: pointer;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .editor-btn:hover {
    color: var(--text-primary);
  }

  .editor-btn.is-primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-contrast);
  }

  .editor-btn.is-primary:hover {
    color: var(--accent-contrast);
    opacity: 0.92;
  }

  .editor-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  @media (prefers-reduced-motion: reduce) {
    .todo-actions,
    .action-btn,
    .editor-title-input,
    .editor-field select,
    .editor-remind-chip,
    .editor-link-btn,
    .editor-btn {
      transition-duration: 0ms;
    }

    .todo-actions {
      transform: none;
    }
  }
</style>
