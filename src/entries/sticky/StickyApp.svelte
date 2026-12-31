<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import RemindEditor from '../../lib/components/RemindEditor.svelte';
  import GroupPicker from '../../lib/components/GroupPicker.svelte';
  import PrivacyMaskCover from '../../lib/components/PrivacyMaskCover.svelte';
  import RichNoteEditor from '../../lib/components/RichNoteEditor.svelte';
  import SkinDecorations from '../../lib/components/SkinDecorations.svelte';
  import SkinHeaderAccent from '../../lib/components/SkinHeaderAccent.svelte';
  import TodoCheckbox from '../../lib/components/TodoCheckbox.svelte';
  import { ICONS } from '../../lib/components/icons';
  import {
    closeStickyWindow,
    createNote,
    detectInitialPlatform,
    drawerExpand,
    emitDrawerFocusOverdue,
    emitPetSignal,
    emitUpdateDraftReady,
    emitUpdateDraftReply,
    getCurrentWindowLabel,
    getInWindowPetHost,
    getSettings,
    getStickyWindow,
    isTauriRuntime,
    listGroups,
    listNotes,
    listRunningApps,
    onClipboardCaptured,
    onInWindowPetHost,
    onNotesChanged,
    onPetSignal,
    onSettingsChanged,
    onStickyHover,
    onStickySleep,
    onUpdateDraftProbe,
    openExternalUrl,
    resizeSticky,
    setStickyAlwaysOnTop,
    setStickyBackdrop,
    setStickyBoundApp,
    setStickyClickThrough,
    setStickySkin,
    startStickyDrag,
    toggleNoteDone,
    transferInWindowPet,
    updateNote
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    ClipboardCaptureResultDto,
    GroupDto,
    InWindowPetHostDto,
    NoteDto,
    RemindRepeat,
    RunningAppDto,
    StickyWindowDto,
    UnlistenFn,
    UpdateNoteInput
  } from '../../lib/ipc/types';
  import PetCompanion from '../../lib/pet/PetCompanion.svelte';
  import { emitPet } from '../../lib/pet/bus';
  import { resolvePetSpecies } from '../../lib/pet/species';
  import {
    SKIN_MANIFESTS,
    applyAppearanceAttributes,
    applySkinAttributes,
    resolveSkinId
  } from '../../lib/skins/registry';
  import { playSkinSound } from '../../lib/skins/sound';
  import { createLocalDayWatcher } from '../../lib/utils/dayClock';
  import {
    formatRecordedAtLabel,
    formatShortDateTime,
    isCrossDayNote
  } from '../../lib/utils/format';
  import { formatRemindRepeatLabel, parseQuickNoteInput } from '../../lib/utils/quickParse';
  import { detectInlineCalc, type InlineCalcMatch } from '../../lib/utils/inlineCalc';
  import { buildNotePrivacyPatch, isNotePrivate } from '../../lib/utils/privacyMask';
  import { splitTextWithLinks } from '../../lib/utils/richtext';
  import {
    buildNoteUpdatePatch,
    createNoteEditSnapshot,
    formatConflictFieldLabels,
    formatNoteConflictMessage,
    getDirtyNoteFields,
    isNoteConflictError,
    reconcileAfterSaveResponse,
    syncNoteEditStateWithRemote,
    type NoteEditDraft,
    type NoteEditSnapshot,
    type NoteEditableField
  } from '../../lib/utils/notePatch';
  import { evaluateStickyDraftSafety } from '../../lib/utils/updateGuard';
  import { hasSavedAppearance, readAppearance, saveAppearance, trackSurfaces } from './appearance';

  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';
  const stickyId =
    typeof window !== 'undefined'
      ? new URLSearchParams(window.location.search).get('id') ?? ''
      : '';
  const windowLabel = getCurrentWindowLabel();
  let hasCustomOpacity = $state(hasSavedAppearance(stickyId));
  let appearance = $state(readAppearance(stickyId));
  const PET_TOGGLE_STORAGE_KEY = stickyId ? `zmemo.sticky.pet.${stickyId}` : '';

  function readInitialPetVisible(): boolean {
    if (typeof window === 'undefined' || !PET_TOGGLE_STORAGE_KEY) return true;
    try {
      const saved = window.sessionStorage.getItem(PET_TOGGLE_STORAGE_KEY);
      if (saved === '0') return false;
    } catch {
      // Ignore restricted sessionStorage
    }
    return true;
  }

  let sticky = $state<StickyWindowDto | null>(null);
  let settingsLoaded = $state(false);
  let settings = $state<AppSettingsDto>({
    skinId: 'auto',
    resolvedPlatform: detectInitialPlatform(),
    dockSide: 'right',
    hoverExpandDelayMs: 180,
    leaveCollapseDelayMs: 450,
    autoArchiveDoneHours: 24,
    globalShortcut: 'Alt+`',
    soundEnabled: false,
    contentProtected: false,
    showInDockOrTaskbar: true,
    customStickerDataUrl: null,
    customStickerLabel: null,
    onboardingDone: true,
    petId: 'auto',
    petInteractive: true,
    petMode: 'in-window',
    petMischiefEnabled: true,
    autoCheckUpdates: true,
    updateCheckIntervalMinutes: 10,
    autoInstallUpdates: false,
    launchAtLogin: false,
    fontSizePx: 13,
    listDensity: 'comfortable',
    defaultStickyOpacity: 100
  });

  let groups = $state<GroupDto[]>([]);
  let noteItem = $state<NoteDto | null>(null);
  let listItems = $state<NoteDto[]>([]);
  let loading = $state(true);
  let skinPickerOpen = $state(false);
  let appPickerOpen = $state(false);
  let runningApps = $state<RunningAppDto[]>([]);
  let loadingRunningApps = $state(false);
  let savingBoundApp = $state(false);
  let celebrating = $state(false);
  let quickAdd = $state('');
  let quickParseBypassed = $state(false);
  let quickParseNow = $state(Date.now());
  let isComposing = $state(false);

  // List & Compose specific states
  let selectedGroupFilterId = $state<string | null>(null);
  let listFilterInitialized = false;
  let listDoneCollapsed = $state(false);
  let composeGroupId = $state<string | null>(null);
  let composeGroupPickerOpen = $state(false);
  // Per-entry group override for the pinned list quick input; resets when the filter tab changes
  let listQuickGroupOverride = $state<{ forTab: string | null; groupId: string | null } | null>(
    null
  );
  let listGroupPickerOpen = $state(false);
  let composeSavedFlash = $state(false);
  let composeHovered = $state(false);
  // Hover-intent reveal of the compose chrome; typing hides it until the mouse moves again
  let composeChromeArmed = $state(false);
  let composeHoverTimer: ReturnType<typeof setTimeout> | null = null;
  let composeTypingQuietAt: { x: number; y: number } | null = null;
  let composeLastPointer = { x: 0, y: 0 };
  let resizeOrigin = $state<{ x: number; y: number } | null>(null);
  let composeResizeRaf: number | null = null;
  let pendingComposeSize: { width: number; height: number } | null = null;
  let cardHovered = $state(false);
  let petVisible = $state(readInitialPetVisible());
  let inWindowPetHost = $state<InWindowPetHostDto>({
    hostLabel: 'drawer',
    hostKind: 'drawer',
    fromLabel: null,
    fromKind: null,
    reason: 'init',
    transferSeq: 0,
    availableTargets: []
  });

  // Local editable drafts for single-note sticky mode
  let draftTitle = $state('');
  let singleNotePrivacyRevealed = $state(false);
  let singleNoteFocused = $state(false);
  let togglingNotePrivate = $state(false);
  let draftContent = $state('');
  let singleEditSnapshot = $state<NoteEditSnapshot | null>(null);
  let singleConflictMessage = $state<string | null>(null);
  let singleDirtyState = $state(false);
  let singleHasSaveTimer = $state(false);
  let blockedUpdateProbe = $state(false);
  // Note id whose inline remind-time editor is open (single note, list & group rows)
  let remindEditingId = $state<string | null>(null);
  let nowTick = $state(Date.now());

  // Sleep & focus state for 0% idle CPU
  let remoteSleeping = $state(false);
  let windowBlurred = $state(typeof document !== 'undefined' ? !document.hasFocus() : false);
  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);

  let cardEl = $state<HTMLDivElement | null>(null);
  let composeInputEl = $state<HTMLInputElement | null>(null);
  let listQuickInputEl = $state<HTMLInputElement | null>(null);
  let groupQuickInputEl = $state<HTMLInputElement | null>(null);
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let celebrateTimer: ReturnType<typeof setTimeout> | null = null;
  let composeFlashTimer: ReturnType<typeof setTimeout> | null = null;
  let actionErrorTimer: ReturnType<typeof setTimeout> | null = null;
  let clipboardBannerText = $state<string | null>(null);
  let clipboardBannerDuplicate = $state(false);
  let clipboardBannerTimer: ReturnType<typeof setTimeout> | null = null;
  let lastClipboardBannerSig = '';
  let lastClipboardBannerAt = 0;
  let pendingClipboardPayload: { payload: ClipboardCaptureResultDto; receivedAt: number } | null =
    null;
  let spotlightRaf: number | null = null;
  let lastTypingSignalAt = 0;
  let singleDirty = false;
  let singleSaveInFlight: Promise<boolean> | null = null;
  let pendingRemoteSingleNote: NoteDto | null = null;
  let singleSaving = $state(false);
  let singleSaveError = $state<string | null>(null);
  let stickyActionError = $state<string | null>(null);
  let singleSavePendingClose = $state(false);
  let closingSticky = $state(false);
  let closeCommitted = false;
  let contentRefreshSeq = 0;
  let appListFetchSeq = 0;
  let addingQuickNote = false;
  let compositionEndedAt = 0;

  const isSleeping = $derived(
    docHidden || ((remoteSleeping || windowBlurred) && !composeHovered && !cardHovered)
  );
  $effect(() => {
    if ((isSleeping || windowBlurred) && !singleNoteFocused) {
      singleNotePrivacyRevealed = false;
    }
  });
  // Chrome only appears while the mouse hovers the capsule, never just because the input is focused
  const composeChromeVisible = $derived(
    (composeHovered && composeChromeArmed) || skinPickerOpen || appPickerOpen || resizeOrigin !== null
  );
  const effectiveSkinSetting = $derived(sticky?.skinId ?? settings.skinId);
  const resolvedSkin = $derived(resolveSkinId(effectiveSkinSetting, settings.resolvedPlatform));
  const isComposeMode = $derived(sticky?.targetType === 'compose');
  const isClickThrough = $derived(Boolean(sticky?.clickThrough));
  const isAppBound = $derived(Boolean(sticky?.boundAppId));
  const boundAppLabel = $derived(sticky?.boundAppName || sticky?.boundAppId || '');
  const windowOpacity = $derived(
    !isClickThrough &&
      (skinPickerOpen ||
        appPickerOpen ||
        composeGroupPickerOpen ||
        resizeOrigin ||
        (appearance.restoreOnHover && (composeHovered || cardHovered)))
      ? 100
      : appearance.opacity
  );
  const isListMode = $derived(sticky?.targetType === 'list');
  const isGroupMode = $derived(sticky?.targetType === 'group');

  const petSpecies = $derived(resolvePetSpecies(settings.petId, resolvedSkin));
  const canShowWindowPet = $derived(
    settingsLoaded &&
      !isClickThrough &&
      settings.petMode !== 'desktop' &&
      settings.petId !== 'none' &&
      petSpecies !== null
  );
  const isStickyPetHost = $derived(
    canShowWindowPet && inWindowPetHost.hostLabel === windowLabel
  );
  const showWindowPet = $derived(isStickyPetHost && petVisible);
  const hasOtherShuttleTargets = $derived(
    inWindowPetHost.availableTargets.some((t) => t.label !== windowLabel)
  );
  const hideSkinMascot = $derived(settings.petId !== 'none' || isComposeMode);

  const groupMap = $derived(new Map(groups.map((g) => [g.id, g])));
  const composeInlineCalc = $derived.by<InlineCalcMatch | null>(() => detectInlineCalc(quickAdd));
  const quickParsed = $derived.by(() => parseQuickNoteInput(quickAdd, groups, quickParseNow));
  const showQuickParseBar = $derived(
    !quickParseBypassed && quickParsed.hasParsedMeta && quickAdd.trim().length > 0
  );
  const listQuickGroupId = $derived.by(() => {
    if (!listQuickGroupOverride || listQuickGroupOverride.forTab !== selectedGroupFilterId) {
      return selectedGroupFilterId;
    }
    const picked = listQuickGroupOverride.groupId;
    return picked === null || groupMap.has(picked) ? picked : selectedGroupFilterId;
  });

  const targetGroup = $derived.by(() => {
    if (!sticky) return undefined;
    if (sticky.targetType === 'group') {
      return groups.find((g) => g.id === sticky?.targetId);
    }
    if (sticky.targetType === 'list' && selectedGroupFilterId) {
      return groups.find((g) => g.id === selectedGroupFilterId);
    }
    if (noteItem?.groupId) {
      return groups.find((g) => g.id === noteItem?.groupId);
    }
    return undefined;
  });

  const filteredListNotes = $derived.by(() => {
    if (isListMode && selectedGroupFilterId !== null) {
      return listItems.filter((n) => n.groupId === selectedGroupFilterId);
    }
    return listItems;
  });

  const activeListNotes = $derived.by(() =>
    filteredListNotes
      .filter((n) => !n.isDone && !n.isArchived)
      .sort((a, b) => {
        if (a.isPinned !== b.isPinned) return a.isPinned ? -1 : 1;
        if (a.sortOrder !== b.sortOrder) return b.sortOrder - a.sortOrder;
        return b.createdAt - a.createdAt;
      })
  );

  const doneListNotes = $derived.by(() =>
    filteredListNotes
      .filter((n) => n.isDone && !n.isArchived)
      .sort((a, b) => (b.doneAt ?? b.updatedAt) - (a.doneAt ?? a.updatedAt))
  );

  const sortedGroupNotes = $derived.by(() =>
    [...listItems].sort((a, b) => {
      if (a.isDone !== b.isDone) return a.isDone ? 1 : -1;
      if (a.isPinned !== b.isPinned) return a.isPinned ? -1 : 1;
      return b.updatedAt - a.updatedAt;
    })
  );

  const doneCount = $derived.by(() => {
    if (isGroupMode) return listItems.filter((n) => n.isDone).length;
    if (isListMode) return doneListNotes.length;
    return noteItem?.isDone ? 1 : 0;
  });

  const totalCount = $derived.by(() => {
    if (isGroupMode) return listItems.length;
    if (isListMode) return activeListNotes.length + doneListNotes.length;
    return noteItem ? 1 : 0;
  });

  const selectedComposeGroup = $derived(
    composeGroupId ? groupMap.get(composeGroupId) ?? null : null
  );

  function notifyTyping(): void {
    const now = Date.now();
    if (now - lastTypingSignalAt < 140) return;
    lastTypingSignalAt = now;
    emitPet({ type: 'typing' });
    void emitPetSignal('typing').catch(() => {});
  }

  function persistPetVisible(visible: boolean): void {
    petVisible = visible;
    if (typeof window !== 'undefined' && PET_TOGGLE_STORAGE_KEY) {
      try {
        window.sessionStorage.setItem(PET_TOGGLE_STORAGE_KEY, visible ? '1' : '0');
      } catch {
        // Ignore restricted sessionStorage
      }
    }
  }

  function handlePawButtonClick(): void {
    if (!isStickyPetHost) {
      persistPetVisible(true);
      void transferInWindowPet(windowLabel, 'summon').catch(() => {});
      return;
    }
    if (hasOtherShuttleTargets) {
      void transferInWindowPet(null, 'hop').catch(() => {});
      return;
    }
    persistPetVisible(!petVisible);
  }

  // Sync skin & zero-CPU sleep attributes onto <html>
  $effect(() => {
    if (typeof document === 'undefined') return;
    applySkinAttributes(document.documentElement, {
      skinId: resolvedSkin,
      sleeping: isSleeping,
      runtime: runtimeKind,
      platform: settings.resolvedPlatform
    });
    if (isSleeping && spotlightRaf !== null) {
      cancelAnimationFrame(spotlightRaf);
      spotlightRaf = null;
    }
  });

  // Sync global font scale & list density onto <html>
  $effect(() => {
    applyAppearanceAttributes({
      fontSizePx: settings.fontSizePx,
      listDensity: settings.listDensity
    });
  });

  // Schedule at most one one-shot timer for the earliest upcoming active reminder in displayed
  // notes so overdue chips turn red live with 0 idle timers when no future reminders exist.
  $effect(() => {
    const baseNow = nowTick;
    const displayed: NoteDto[] =
      sticky?.targetType === 'note'
        ? noteItem
          ? [noteItem]
          : []
        : sticky?.targetType === 'list'
          ? activeListNotes
          : sticky?.targetType === 'group'
            ? listItems
            : [];
    let earliest: number | null = null;
    for (const n of displayed) {
      if (n.isArchived || n.isDone || n.remindAt === null) continue;
      if (n.remindAt >= baseNow && (earliest === null || n.remindAt < earliest)) {
        earliest = n.remindAt;
      }
    }
    if (earliest === null) return;
    const delayMs = Math.min(86_400_000, Math.max(50, earliest - Date.now() + 250));
    const timer = setTimeout(() => {
      nowTick = Date.now();
    }, delayMs);
    return () => {
      clearTimeout(timer);
    };
  });

  // Follow defaultStickyOpacity when this sticky has no custom saved opacity yet
  $effect(() => {
    if (hasCustomOpacity) return;
    const raw = settings.defaultStickyOpacity;
    const nextOpacity =
      typeof raw === 'number' && Number.isFinite(raw)
        ? Math.min(100, Math.max(10, Math.round(raw)))
        : 100;
    if (appearance.opacity !== nextOpacity) {
      appearance.opacity = nextOpacity;
    }
  });

  // CSS opacity alone leaves the OS blur layer obscuring the app below.
  let backdropDisabled = false;
  const dimmed = $derived(windowOpacity < 100);
  $effect(() => {
    if (!sticky || isComposeMode || runtimeKind !== 'tauri') return;
    const skin = effectiveSkinSetting;
    if (!dimmed && !backdropDisabled) return;
    backdropDisabled = dimmed;
    void setStickyBackdrop(dimmed ? null : skin).catch(console.warn);
  });

  $effect(() => {
    if (!sticky || !cardEl || runtimeKind !== 'tauri' || isClickThrough) return;
    // Re-measure after Svelte commits a skin, panel, calc pill or pet change.
    void resolvedSkin;
    void showWindowPet;
    void skinPickerOpen;
    void appPickerOpen;
    void composeGroupPickerOpen;
    void composeInlineCalc;
    return trackSurfaces(cardEl, isComposeMode && !composeChromeVisible);
  });

  // Only bind outside-click / Escape dismissal while the app-binding menu is open (0 idle listeners).
  $effect(() => {
    if (!appPickerOpen || typeof window === 'undefined') return;
    const onPointerDown = (event: PointerEvent): void => {
      const target = event.target as HTMLElement | null;
      if (target?.closest('[data-app-picker]')) return;
      appPickerOpen = false;
    };
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        appPickerOpen = false;
      }
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  });

  function setSingleDirty(dirty: boolean): void {
    singleDirty = dirty;
    singleDirtyState = dirty;
  }

  function clearSingleSaveTimer(): void {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    singleHasSaveTimer = false;
  }

  function buildSingleDraft(): NoteEditDraft {
    return {
      title: draftTitle,
      content: draftContent,
      groupId: noteItem?.groupId ?? null,
      remindAt: noteItem?.remindAt ?? null
    };
  }

  function getStickyDraftSafety() {
    return evaluateStickyDraftSafety({
      singleDirty: singleDirty || singleDirtyState,
      hasSaveTimer: saveTimer !== null || singleHasSaveTimer,
      singleSaveInFlight: singleSaveInFlight !== null || singleSaving,
      hasSaveError: singleSaveError !== null || singleConflictMessage !== null,
      quickAdd,
      isComposing,
      hasRemindEditing: remindEditingId !== null
    });
  }

  // Notify DrawerApp once when a draft that previously blocked an auto-update probe becomes clean.
  $effect(() => {
    if (!blockedUpdateProbe) return;
    void [
      singleDirtyState,
      singleHasSaveTimer,
      singleSaving,
      singleSaveError,
      singleConflictMessage,
      quickAdd,
      isComposing,
      remindEditingId
    ];
    if (getStickyDraftSafety().safe) {
      blockedUpdateProbe = false;
      void emitUpdateDraftReady({ windowLabel }).catch(() => {});
    }
  });

  function syncDraftFromNote(note: NoteDto): void {
    if (draftTitle !== note.title) {
      draftTitle = note.title;
    }
    if (draftContent !== note.content) {
      draftContent = note.content;
    }
    singleEditSnapshot = createNoteEditSnapshot(note);
  }

  async function refreshContent(): Promise<void> {
    if (!sticky) return;
    const seq = ++contentRefreshSeq;
    const nextGroups = await listGroups();
    if (seq !== contentRefreshSeq) return;
    groups = nextGroups;

    if (selectedGroupFilterId && !nextGroups.some((g) => g.id === selectedGroupFilterId)) {
      selectedGroupFilterId = null;
    }
    if (composeGroupId && !nextGroups.some((g) => g.id === composeGroupId)) {
      composeGroupId = null;
    }

    if (sticky.targetType === 'note') {
      const all = await listNotes({ includeArchived: true });
      if (seq !== contentRefreshSeq) return;
      const found = all.find((n) => n.id === sticky?.targetId) ?? null;
      const hasPendingLocalDraft =
        singleDirty ||
        singleSaveInFlight !== null ||
        saveTimer !== null ||
        singleSaveError !== null ||
        singleConflictMessage !== null;
      if (found) {
        if (singleSaveInFlight !== null) {
          // Defer reconciliation until the in-flight save reconciles against its submitted snapshot
          // so our own save echo never causes a false conflict or wipes concurrent typing.
          if (!pendingRemoteSingleNote || found.version >= pendingRemoteSingleNote.version) {
            pendingRemoteSingleNote = found;
          }
          return;
        }
        // Never overwrite a newer locally persisted note version with a stale in-flight refresh.
        if (!noteItem || noteItem.id !== found.id || found.version >= noteItem.version) {
          const isNewNote = !noteItem || noteItem.id !== found.id;
          noteItem = found;
          const remoteSnap = createNoteEditSnapshot(found);
          if (isNewNote || !hasPendingLocalDraft || !singleEditSnapshot) {
            // Keep unedited drafts synchronized with remote edits even when an input is merely focused.
            syncDraftFromNote(found);
          } else {
            // Reconcile remote updates field-by-field: refresh untouched fields, preserve local drafts,
            // and flag same-field conflicts without silently overwriting.
            const synced = syncNoteEditStateWithRemote(
              buildSingleDraft(),
              singleEditSnapshot,
              remoteSnap,
              ['title', 'content']
            );
            draftTitle = synced.draft.title;
            draftContent = synced.draft.content;
            singleEditSnapshot = synced.snapshot;
            if (synced.remoteConflictingFields.length > 0) {
              clearSingleSaveTimer();
              singleConflictMessage = `该备忘的${formatConflictFieldLabels(synced.remoteConflictingFields)}已在其他窗口修改，已保留当前草稿`;
            }
          }
        }
      } else if (!hasPendingLocalDraft) {
        noteItem = null;
        singleEditSnapshot = null;
      }
    } else if (sticky.targetType === 'group') {
      const items = await listNotes({
        groupId: sticky.targetId,
        includeArchived: false
      });
      if (seq !== contentRefreshSeq) return;
      listItems = items;
    } else if (sticky.targetType === 'list') {
      if (!listFilterInitialized) {
        listFilterInitialized = true;
        if (sticky.targetId && sticky.targetId !== 'all') {
          selectedGroupFilterId = nextGroups.some((g) => g.id === sticky?.targetId)
            ? sticky.targetId
            : null;
        }
      }
      const items = await listNotes({ includeArchived: false });
      if (seq !== contentRefreshSeq) return;
      listItems = items;
    }
  }

  $effect(() => {
    let active = true;
    const unlisteners: UnlistenFn[] = [];

    const onBlur = (): void => {
      windowBlurred = true;
      skinPickerOpen = false;
      appPickerOpen = false;
    };
    const onFocus = (): void => {
      windowBlurred = false;
      nowTick = Date.now();
    };
    const onVisibility = (): void => {
      docHidden = document.hidden;
      if (!document.hidden) {
        nowTick = Date.now();
      }
    };
    const onBeforeUnload = (): void => {
      if (singleDirty || saveTimer || singleSaveInFlight) {
        void flushSingleNoteEdits();
      }
    };

    window.addEventListener('blur', onBlur);
    window.addEventListener('focus', onFocus);
    window.addEventListener('beforeunload', onBeforeUnload);
    window.addEventListener('pagehide', onBeforeUnload);
    document.addEventListener('visibilitychange', onVisibility);

    const dayWatcher = createLocalDayWatcher({
      onDayRollover: (ms) => {
        if (!active) return;
        nowTick = ms;
      },
      onWakeCalibrate: (ms) => {
        if (!active) return;
        nowTick = ms;
      }
    });

    void (async () => {
      try {
        let gotSettingsEvent = false;
        let gotPetHostEvent = false;

        // Subscribe BEFORE initial fetches so startup settings / pet-host / notes events are never missed.
        const [u1, u2, u3, u4, u5, u6, u7, u8] = await Promise.all([
          onNotesChanged((evt) => {
            if (!active) return;
            if (evt.reason === 'sticky-windows-changed') {
              return;
            }
            if (evt.reason === 'sticky-click-through-updated' && stickyId) {
              void getStickyWindow(stickyId)
                .then((reloaded) => {
                  if (!active || !reloaded) return;
                  sticky = reloaded;
                  if (reloaded.clickThrough) {
                    skinPickerOpen = false;
                    appPickerOpen = false;
                    composeGroupPickerOpen = false;
                    composeHovered = false;
                    cardHovered = false;
                  }
                })
                .catch(() => {});
              return;
            }
            if (evt.reason === 'sticky-bound-app-updated' && stickyId) {
              void getStickyWindow(stickyId)
                .then((reloaded) => {
                  if (!active || !reloaded) return;
                  sticky = reloaded;
                })
                .catch(() => {});
              return;
            }
            void refreshContent();
          }),
          onSettingsChanged((nextSettings) => {
            if (!active) return;
            gotSettingsEvent = true;
            settings = nextSettings;
            settingsLoaded = true;
          }),
          onStickySleep((evt) => {
            if (!active) return;
            if (!evt.label || evt.label === windowLabel || evt.label === `sticky-${stickyId}`) {
              remoteSleeping = evt.sleeping;
              if (evt.sleeping) {
                skinPickerOpen = false;
                appPickerOpen = false;
              }
            }
          }),
          onInWindowPetHost((host) => {
            if (!active) return;
            gotPetHostEvent = true;
            inWindowPetHost = host;
          }),
          onStickyHover((evt) => {
            if (!active) return;
            if (!evt.label || evt.label === windowLabel || evt.label === `sticky-${stickyId}`) {
              if (isComposeMode) {
                if (evt.hovered) {
                  composeHovered = true;
                  if (!composeTypingQuietAt) {
                    armComposeChromeSoon();
                  }
                } else {
                  handleComposeMouseLeave();
                }
              } else {
                cardHovered = evt.hovered;
              }
            }
          }),
          onPetSignal((evt) => {
            if (!active) return;
            if (evt.signal === 'reminder') {
              nowTick = Date.now();
            }
          }),
          onUpdateDraftProbe((probe) => {
            if (!active || !probe?.requestId) return;
            const safety = getStickyDraftSafety();
            if (!safety.safe) {
              blockedUpdateProbe = true;
            }
            void emitUpdateDraftReply({
              requestId: probe.requestId,
              windowLabel,
              safe: safety.safe,
              reason: safety.reason
            }).catch(() => {});
          }),
          onClipboardCaptured((payload) => {
            if (!active) return;
            handleStickyClipboardCaptured(payload);
          })
        ]);

        if (!active) {
          u1();
          u2();
          u3();
          u4();
          u5();
          u6();
          u7();
          u8();
          return;
        }
        unlisteners.push(u1, u2, u3, u4, u5, u6, u7, u8);

        const [initialSettings, loadedSticky, initialPetHost] = await Promise.all([
          getSettings(),
          stickyId ? getStickyWindow(stickyId) : Promise.resolve(null),
          getInWindowPetHost().catch(() => null)
        ]);
        if (!active) return;
        if (!gotSettingsEvent) {
          settings = initialSettings;
          settingsLoaded = true;
        }
        sticky = loadedSticky;
        if (pendingClipboardPayload) {
          const buffered = pendingClipboardPayload;
          pendingClipboardPayload = null;
          if (Date.now() - buffered.receivedAt < 3000) {
            handleStickyClipboardCaptured(buffered.payload);
          }
        }
        if (
          initialPetHost &&
          (!gotPetHostEvent || initialPetHost.transferSeq >= inWindowPetHost.transferSeq)
        ) {
          inWindowPetHost = initialPetHost;
        }
        let uClose: UnlistenFn | null = null;
        if (runtimeKind === 'tauri' && loadedSticky?.targetType === 'note') {
          try {
            uClose = await getCurrentWindow().onCloseRequested((event) => {
              // Always prevent Tauri's JS wrapper from invoking unpermitted window.destroy();
              // delegate single-note close (Alt+F4 / Cmd+W) to handleCloseSticky() so edits flush first.
              event.preventDefault();
              if (closingSticky || closeCommitted) return;
              void handleCloseSticky();
            });
            if (!active) {
              uClose();
              return;
            }
            unlisteners.push(uClose);
          } catch (err) {
            console.warn('[ZMemo][sticky] failed to register onCloseRequested:', err);
          }
        }
        if (loadedSticky) {
          await refreshContent();
          if (active && loadedSticky.targetType === 'compose') {
            queueMicrotask(() => {
              if (typeof document !== 'undefined' && document.hasFocus()) {
                composeInputEl?.focus();
              }
            });
          }
        }
      } finally {
        if (active) loading = false;
      }
    })();

    return () => {
      active = false;
      dayWatcher.destroy();
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('focus', onFocus);
      window.removeEventListener('beforeunload', onBeforeUnload);
      window.removeEventListener('pagehide', onBeforeUnload);
      document.removeEventListener('visibilitychange', onVisibility);
      unlisteners.forEach((fn) => fn());
      clearSingleSaveTimer();
      if (celebrateTimer) clearTimeout(celebrateTimer);
      if (composeFlashTimer) clearTimeout(composeFlashTimer);
      if (actionErrorTimer) clearTimeout(actionErrorTimer);
      if (clipboardBannerTimer) clearTimeout(clipboardBannerTimer);
      if (composeHoverTimer) clearTimeout(composeHoverTimer);
      if (spotlightRaf !== null) cancelAnimationFrame(spotlightRaf);
      if (composeResizeRaf !== null) {
        cancelAnimationFrame(composeResizeRaf);
        composeResizeRaf = null;
      }
      pendingComposeSize = null;
    };
  });

  function triggerCelebration(): void {
    if (isSleeping) return;
    celebrating = true;
    if (celebrateTimer) clearTimeout(celebrateTimer);
    celebrateTimer = setTimeout(() => {
      celebrating = false;
    }, 900);
  }

  function handleStickyClipboardCaptured(payload: ClipboardCaptureResultDto): void {
    if (!payload.ok || !payload.noteId) return;
    if (!sticky) {
      pendingClipboardPayload = { payload, receivedAt: Date.now() };
      return;
    }
    const currentNoteId =
      sticky.targetType === 'note' ? sticky.targetId : noteItem?.id ?? null;
    if (!currentNoteId || payload.noteId !== currentNoteId) return;

    const sig = `${payload.noteId}:${payload.duplicate ? '1' : '0'}:${payload.kind}`;
    const now = Date.now();
    if (sig === lastClipboardBannerSig && now - lastClipboardBannerAt < 3000) return;
    lastClipboardBannerSig = sig;
    lastClipboardBannerAt = now;

    clipboardBannerDuplicate = Boolean(payload.duplicate);
    if (payload.duplicate) {
      clipboardBannerText = '✓ 已在清单中，已为你定位';
    } else if (payload.kind === 'image') {
      clipboardBannerText = '✓ 已从剪贴板收录截图';
    } else {
      clipboardBannerText = '✓ 已从剪贴板收录';
    }
    if (clipboardBannerTimer) clearTimeout(clipboardBannerTimer);
    clipboardBannerTimer = setTimeout(() => {
      clipboardBannerText = null;
      clipboardBannerTimer = null;
    }, 2400);
  }

  function armComposeChromeSoon(): void {
    if (composeChromeArmed || composeHoverTimer) return;
    composeHoverTimer = setTimeout(() => {
      composeHoverTimer = null;
      if (composeHovered && !composeTypingQuietAt) {
        composeChromeArmed = true;
      }
    }, 160);
  }

  function disarmComposeChrome(): void {
    if (composeHoverTimer) {
      clearTimeout(composeHoverTimer);
      composeHoverTimer = null;
    }
    composeChromeArmed = false;
  }

  function handleComposeMouseEnter(event: MouseEvent): void {
    composeHovered = true;
    composeLastPointer = { x: event.screenX, y: event.screenY };
    composeTypingQuietAt = null;
    armComposeChromeSoon();
  }

  function handleComposeMouseMove(event: MouseEvent): void {
    composeLastPointer = { x: event.screenX, y: event.screenY };
    if (composeTypingQuietAt) {
      // WebKit can synthesize tiny mousemoves on layout changes; require a real nudge
      const moved = Math.hypot(
        event.screenX - composeTypingQuietAt.x,
        event.screenY - composeTypingQuietAt.y
      );
      if (moved < 4) return;
      composeTypingQuietAt = null;
    }
    if (!composeHovered) composeHovered = true;
    armComposeChromeSoon();
  }

  function handleComposeMouseLeave(): void {
    composeHovered = false;
    composeTypingQuietAt = null;
    disarmComposeChrome();
  }

  // Typing inside the capsule keeps it frameless, even if the cursor rests over it
  function quietComposeChromeForTyping(): void {
    if (skinPickerOpen || appPickerOpen) return;
    composeTypingQuietAt = { ...composeLastPointer };
    disarmComposeChrome();
  }

  function stopComposeResize(): void {
    resizeOrigin = null;
    pendingComposeSize = null;
    if (composeResizeRaf !== null) {
      cancelAnimationFrame(composeResizeRaf);
      composeResizeRaf = null;
    }
  }

  function handleToolbarMouseDown(event: MouseEvent): void {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('button, input, textarea, [contenteditable="true"]')) return;
    void startStickyDrag();
  }

  function handleCardMouseMove(event: MouseEvent): void {
    if (resolvedSkin !== 'aurora-glass' || isSleeping || !cardEl) return;
    const x = event.clientX;
    const y = event.clientY;
    if (spotlightRaf !== null) return;
    spotlightRaf = requestAnimationFrame(() => {
      spotlightRaf = null;
      if (resolvedSkin !== 'aurora-glass' || isSleeping || !cardEl) return;
      const rect = cardEl.getBoundingClientRect();
      cardEl.style.setProperty('--mx', `${Math.round(x - rect.left)}px`);
      cardEl.style.setProperty('--my', `${Math.round(y - rect.top)}px`);
    });
  }

  function formatStickyError(err: unknown): string {
    if (err instanceof Error && err.message.trim()) return err.message.trim();
    if (typeof err === 'string' && err.trim()) return err.trim();
    return '请稍后重试';
  }

  function showStickyActionError(message: string): void {
    stickyActionError = message;
    if (actionErrorTimer) clearTimeout(actionErrorTimer);
    actionErrorTimer = setTimeout(() => {
      actionErrorTimer = null;
      stickyActionError = null;
    }, 4200);
  }

  function dismissStickyActionError(): void {
    stickyActionError = null;
    if (actionErrorTimer) {
      clearTimeout(actionErrorTimer);
      actionErrorTimer = null;
    }
  }

  function reconcileSingleNoteMetadataSave(
    updated: NoteDto,
    submittedDraft: NoteEditDraft,
    submittedSnapshot: NoteEditSnapshot,
    patchedFields: readonly NoteEditableField[]
  ): void {
    noteItem = updated;
    const reconciled = reconcileAfterSaveResponse(
      buildSingleDraft(),
      submittedDraft,
      submittedSnapshot,
      updated,
      patchedFields,
      ['title', 'content']
    );
    draftTitle = reconciled.draft.title;
    draftContent = reconciled.draft.content;
    singleEditSnapshot = reconciled.snapshot;

    if (reconciled.remoteConflictingFields.length > 0) {
      clearSingleSaveTimer();
      setSingleDirty(true);
      singleConflictMessage = `该备忘的${formatConflictFieldLabels(reconciled.remoteConflictingFields)}已在其他窗口修改，已保留当前草稿`;
      singleSaveError = null;
    } else if (reconciled.hasPostSubmitEdits) {
      setSingleDirty(true);
    }
  }

  function hasUnsavedSingleNoteChanges(): boolean {
    if (!noteItem) return false;
    const snap = singleEditSnapshot ?? createNoteEditSnapshot(noteItem);
    return getDirtyNoteFields(buildSingleDraft(), snap, ['title', 'content']).length > 0;
  }

  // Serialized single-note save drain: computes field-level patches from the edit snapshot,
  // merges unrelated changes cleanly, and preserves drafts on same-field conflicts.
  async function flushSingleNoteEdits(opts?: { force?: boolean }): Promise<boolean> {
    clearSingleSaveTimer();
    const force = Boolean(opts?.force);

    if (singleSaveInFlight) {
      const prevOk = await singleSaveInFlight;
      if (!prevOk && !force) {
        return false;
      }
      if (!singleDirty && !singleSaveError && !singleConflictMessage && !saveTimer) {
        return true;
      }
      if (!hasUnsavedSingleNoteChanges() && !saveTimer) {
        setSingleDirty(false);
        singleSaveError = null;
        singleConflictMessage = null;
        singleSavePendingClose = false;
        return true;
      }
      return flushSingleNoteEdits(opts);
    }

    if (!noteItem) {
      setSingleDirty(false);
      singleSaveError = null;
      singleConflictMessage = null;
      singleSavePendingClose = false;
      return true;
    }

    // Never silently overwrite when a same-field conflict is waiting for explicit user choice.
    if (singleConflictMessage && !force) {
      return false;
    }

    // Never write back stale drafts when the user only focused/blurred without making local edits.
    if (!singleDirty && !singleSaveError && !singleConflictMessage) {
      syncDraftFromNote(noteItem);
      singleSavePendingClose = false;
      return true;
    }

    if (!hasUnsavedSingleNoteChanges()) {
      setSingleDirty(false);
      singleSaveError = null;
      singleConflictMessage = null;
      singleSavePendingClose = false;
      return true;
    }

    let drain: Promise<boolean> | null = null;
    drain = (async (): Promise<boolean> => {
      singleSaving = true;
      let allowForceThisPass = force;
      try {
        while (
          noteItem &&
          (singleDirty || singleSaveError !== null || singleConflictMessage !== null) &&
          hasUnsavedSingleNoteChanges()
        ) {
          clearSingleSaveTimer();
          const submittedSnapshot = singleEditSnapshot ?? createNoteEditSnapshot(noteItem);
          const submittedDraft = buildSingleDraft();
          const patchedFields = getDirtyNoteFields(submittedDraft, submittedSnapshot, [
            'title',
            'content'
          ]);
          const patch = buildNoteUpdatePatch(noteItem.id, submittedDraft, submittedSnapshot, {
            fields: ['title', 'content'],
            force: allowForceThisPass
          });
          allowForceThisPass = false;
          if (!patch) {
            break;
          }

          try {
            const updated = await updateNote(patch);
            noteItem = updated;
            const reconciled = reconcileAfterSaveResponse(
              buildSingleDraft(),
              submittedDraft,
              submittedSnapshot,
              updated,
              patchedFields,
              ['title', 'content']
            );
            let nextDraft = reconciled.draft;
            let nextSnapshot = reconciled.snapshot;
            const conflictingFields = [...reconciled.remoteConflictingFields];

            const deferredRemote = pendingRemoteSingleNote;
            pendingRemoteSingleNote = null;
            if (deferredRemote && deferredRemote.id === updated.id && deferredRemote.version > updated.version) {
              noteItem = deferredRemote;
              const syncedNewer = syncNoteEditStateWithRemote(
                nextDraft,
                nextSnapshot,
                createNoteEditSnapshot(deferredRemote),
                ['title', 'content']
              );
              nextDraft = syncedNewer.draft;
              nextSnapshot = syncedNewer.snapshot;
              for (const f of syncedNewer.remoteConflictingFields) {
                if (!conflictingFields.includes(f)) {
                  conflictingFields.push(f);
                }
              }
            }

            draftTitle = nextDraft.title;
            draftContent = nextDraft.content;
            singleEditSnapshot = nextSnapshot;

            if (conflictingFields.length > 0) {
              setSingleDirty(true);
              singleConflictMessage = `该备忘的${formatConflictFieldLabels(conflictingFields)}已在其他窗口修改，已保留当前草稿`;
              singleSaveError = null;
              return false;
            }

            singleSaveError = null;
            singleConflictMessage = null;
            singleSavePendingClose = false;
            if (reconciled.hasPostSubmitEdits) {
              setSingleDirty(true);
            }
          } catch (err) {
            pendingRemoteSingleNote = null;
            // Preserve dirty flag and draft text so user sees the error/conflict and can decide.
            setSingleDirty(true);
            if (isNoteConflictError(err)) {
              singleConflictMessage = formatNoteConflictMessage(err);
              singleSaveError = null;
              void refreshContent().catch(() => {});
            } else {
              singleSaveError = formatStickyError(err);
            }
            return false;
          }
        }
        setSingleDirty(false);
        singleSaveError = null;
        singleConflictMessage = null;
        singleSavePendingClose = false;
        return true;
      } finally {
        pendingRemoteSingleNote = null;
        singleSaving = false;
        if (singleSaveInFlight === drain) {
          singleSaveInFlight = null;
        }
      }
    })();

    singleSaveInFlight = drain;
    return await drain;
  }

  function scheduleSingleNoteSave(): void {
    setSingleDirty(true);
    singleSavePendingClose = false;
    notifyTyping();
    clearSingleSaveTimer();
    if (singleConflictMessage) {
      return;
    }
    singleHasSaveTimer = true;
    saveTimer = setTimeout(() => {
      saveTimer = null;
      singleHasSaveTimer = false;
      void flushSingleNoteEdits();
    }, 450);
  }

  function isQuickAddEnter(event: KeyboardEvent): boolean {
    return (
      event.key === 'Enter' &&
      !event.isComposing &&
      !isComposing &&
      event.keyCode !== 229 &&
      Date.now() - compositionEndedAt >= 40
    );
  }

  function isQuickAddTab(event: KeyboardEvent): boolean {
    return (
      event.key === 'Tab' &&
      !event.shiftKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.altKey &&
      !event.isComposing &&
      !isComposing &&
      event.keyCode !== 229 &&
      Date.now() - compositionEndedAt >= 40
    );
  }

  function applyQuickInlineCalc(inputEl: HTMLInputElement | null): void {
    if (!composeInlineCalc) return;
    quickAdd = composeInlineCalc.equationText;
    quickParseNow = Date.now();
    queueMicrotask(() => {
      if (!inputEl) return;
      inputEl.focus();
      const end = inputEl.value.length;
      inputEl.setSelectionRange(end, end);
    });
  }

  function handleStickyContextMenu(event: MouseEvent): void {
    if (!isTauriRuntime() || event.defaultPrevented) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('input, textarea, [contenteditable="true"]')) return;
    event.preventDefault();
  }

  function handleReadonlyLinkClick(event: MouseEvent, href: string): void {
    event.preventDefault();
    event.stopPropagation();
    void openExternalUrl(href).catch(() => {});
  }

  function isRemindOverdue(note: NoteDto): boolean {
    return note.remindAt !== null && !note.isDone && note.remindAt < nowTick;
  }

  function toggleRemindEditor(noteId: string): void {
    remindEditingId = remindEditingId === noteId ? null : noteId;
  }

  async function handleSetRemind(
    note: NoteDto,
    next: number | null,
    nextRepeat: RemindRepeat | null = null
  ): Promise<void> {
    const normalizedRepeat = next === null ? null : (nextRepeat ?? null);
    const currentRepeat = note.remindRepeat ?? null;
    if (next === note.remindAt && normalizedRepeat === currentRepeat) {
      remindEditingId = null;
      return;
    }
    // Flush pending single-note title/content edits first so a refresh never clobbers drafts
    if (noteItem && noteItem.id === note.id && (saveTimer || singleDirty || singleSaveInFlight)) {
      const saved = await flushSingleNoteEdits();
      if (!saved) return;
    }
    const isCurrentSingle = noteItem !== null && noteItem.id === note.id;
    const submittedSnapshot = isCurrentSingle
      ? (singleEditSnapshot ?? createNoteEditSnapshot(noteItem!))
      : null;
    const submittedDraft = isCurrentSingle ? buildSingleDraft() : null;
    const payload: UpdateNoteInput =
      next === null
        ? { id: note.id, clearRemind: true }
        : {
            id: note.id,
            remindAt: next,
            ...(normalizedRepeat === null
              ? { clearRemindRepeat: true }
              : { remindRepeat: normalizedRepeat })
          };
    try {
      const updated = await updateNote(payload);
      remindEditingId = null;
      dismissStickyActionError();
      if (noteItem && noteItem.id === updated.id && submittedDraft && submittedSnapshot) {
        reconcileSingleNoteMetadataSave(updated, submittedDraft, submittedSnapshot, [
          'remindAt',
          'remindRepeat'
        ]);
      }
      nowTick = Date.now();
      await refreshContent();
    } catch (err) {
      remindEditingId = note.id;
      showStickyActionError(`设置提醒失败：${formatStickyError(err)}`);
    }
  }

  async function handleSetNoteGroup(note: NoteDto, groupId: string | null): Promise<void> {
    if (groupId === note.groupId) return;
    if (noteItem && noteItem.id === note.id && (saveTimer || singleDirty || singleSaveInFlight)) {
      const saved = await flushSingleNoteEdits();
      if (!saved) return;
    }
    const isCurrentSingle = noteItem !== null && noteItem.id === note.id;
    const submittedSnapshot = isCurrentSingle
      ? (singleEditSnapshot ?? createNoteEditSnapshot(noteItem!))
      : null;
    const submittedDraft = isCurrentSingle ? buildSingleDraft() : null;
    const payload: UpdateNoteInput =
      groupId === null ? { id: note.id, clearGroup: true } : { id: note.id, groupId };
    try {
      const updated = await updateNote(payload);
      dismissStickyActionError();
      if (noteItem && noteItem.id === updated.id && submittedDraft && submittedSnapshot) {
        reconcileSingleNoteMetadataSave(updated, submittedDraft, submittedSnapshot, ['groupId']);
      }
      await refreshContent();
    } catch (err) {
      showStickyActionError(`修改分组失败：${formatStickyError(err)}`);
    }
  }

  async function handleToggle(note: NoteDto): Promise<void> {
    if (sticky?.targetType === 'note' && noteItem?.id === note.id) {
      const saved = await flushSingleNoteEdits();
      if (!saved) return;
    }
    try {
      const updated = await toggleNoteDone(note.id);
      dismissStickyActionError();
      const rolledRecurring =
        !note.isDone &&
        Boolean(note.remindRepeat) &&
        !updated.isDone &&
        updated.remindAt !== note.remindAt;
      const isCompletedAction = updated.isDone || rolledRecurring;
      if (isCompletedAction) {
        triggerCelebration();
        if (settings.soundEnabled) playSkinSound(resolvedSkin, 'check');
      } else if (settings.soundEnabled) {
        playSkinSound(resolvedSkin, 'uncheck');
      }
      await refreshContent();
      if (isCompletedAction) {
        const remaining = isListMode
          ? activeListNotes.length
          : isGroupMode
            ? listItems.filter((n) => !n.isDone && !n.isArchived).length
            : 0;
        emitPet({ type: 'note-completed', remaining });
        void emitPetSignal('note-completed', remaining).catch(() => {});
        if (canShowWindowPet && !isStickyPetHost) {
          persistPetVisible(true);
          void transferInWindowPet(windowLabel, 'note-completed').catch(() => {});
        }
        if ((isListMode || isGroupMode) && remaining === 0 && totalCount > 0) {
          emitPet({ type: 'all-done' });
          void emitPetSignal('all-done').catch(() => {});
        }
      }
    } catch (err) {
      showStickyActionError(`更新完成状态失败：${formatStickyError(err)}`);
    }
  }

  function handleQuickAddInput(): void {
    quickParseNow = Date.now();
    if (!quickAdd.trim()) {
      quickParseBypassed = false;
    }
    notifyTyping();
  }

  async function handleQuickAddNote(forceRaw = false): Promise<void> {
    if (!sticky || addingQuickNote) return;
    const rawText = quickAdd.trim();
    if (!rawText) return;
    addingQuickNote = true;

    const defaultGroupId =
      sticky.targetType === 'group'
        ? sticky.targetId
        : sticky.targetType === 'list'
          ? listQuickGroupId
          : sticky.targetType === 'compose'
            ? composeGroupId
            : null;

    const parsed = parseQuickNoteInput(rawText, groups, Date.now());
    const useParsed = !forceRaw && !quickParseBypassed && parsed.hasParsedMeta;
    const finalTitle = useParsed ? parsed.title : rawText;
    const targetGroupId = useParsed && parsed.groupId ? parsed.groupId : defaultGroupId;
    const remindAt = useParsed ? parsed.remindAt : null;
    const remindRepeat = useParsed ? parsed.remindRepeat : null;

    try {
      await createNote({
        title: finalTitle,
        groupId: targetGroupId,
        remindAt,
        remindRepeat
      });
      dismissStickyActionError();
      quickAdd = '';
      quickParseBypassed = false;
      if (settings.soundEnabled) playSkinSound(resolvedSkin, 'create');
      emitPet({ type: 'note-added' });
      void emitPetSignal('note-added').catch(() => {});
      if (canShowWindowPet && !isStickyPetHost) {
        persistPetVisible(true);
        void transferInWindowPet(windowLabel, 'note-added').catch(() => {});
      }

      if (sticky.targetType === 'compose') {
        composeSavedFlash = true;
        if (composeFlashTimer) clearTimeout(composeFlashTimer);
        composeFlashTimer = setTimeout(() => {
          composeFlashTimer = null;
          composeSavedFlash = false;
        }, 1350);
      } else {
        await refreshContent();
      }
    } catch (err) {
      showStickyActionError(`新增备忘失败：${formatStickyError(err)}`);
    } finally {
      addingQuickNote = false;
    }
  }

  async function handleSelectSkin(skinId: string | null): Promise<void> {
    if (!sticky) return;
    try {
      sticky = await setStickySkin(sticky.id, skinId);
      skinPickerOpen = false;
      dismissStickyActionError();
    } catch (err) {
      showStickyActionError(`切换皮肤失败：${formatStickyError(err)}`);
    }
  }

  async function handleToggleNotePrivate(note: NoteDto): Promise<void> {
    if (togglingNotePrivate) return;
    togglingNotePrivate = true;
    try {
      await flushSingleNoteEdits();
      const latest = noteItem ?? note;
      const nextPrivate = !isNotePrivate(latest);
      const updated = await updateNote(buildNotePrivacyPatch(latest, nextPrivate));
      noteItem = updated;
      if (nextPrivate) {
        singleNotePrivacyRevealed = false;
        singleNoteFocused = false;
      }
      dismissStickyActionError();
    } catch (err) {
      showStickyActionError(`更新隐私遮罩失败：${formatStickyError(err)}`);
    } finally {
      togglingNotePrivate = false;
    }
  }

  function isCurrentBoundApp(appId: string): boolean {
    const current = sticky?.boundAppId?.trim().toLowerCase();
    return Boolean(current && current === appId.trim().toLowerCase());
  }

  async function toggleAppPicker(): Promise<void> {
    if (appPickerOpen) {
      appPickerOpen = false;
      return;
    }
    skinPickerOpen = false;
    appPickerOpen = true;
    loadingRunningApps = true;
    const seq = ++appListFetchSeq;
    try {
      const apps = await listRunningApps();
      if (seq === appListFetchSeq) {
        runningApps = apps;
      }
    } catch (err) {
      if (seq === appListFetchSeq) {
        runningApps = [];
        showStickyActionError(`获取运行中的应用失败：${formatStickyError(err)}`);
      }
    } finally {
      if (seq === appListFetchSeq) {
        loadingRunningApps = false;
      }
    }
  }

  async function handleSelectBoundApp(
    appId: string | null,
    appName: string | null
  ): Promise<void> {
    if (!sticky || savingBoundApp) return;
    savingBoundApp = true;
    try {
      sticky = await setStickyBoundApp(sticky.id, appId, appName);
      appPickerOpen = false;
      dismissStickyActionError();
    } catch (err) {
      showStickyActionError(`设置按应用显隐失败：${formatStickyError(err)}`);
    } finally {
      savingBoundApp = false;
    }
  }

  async function handleToggleOnTop(): Promise<void> {
    if (!sticky) return;
    try {
      sticky = await setStickyAlwaysOnTop(sticky.id, !sticky.alwaysOnTop);
      dismissStickyActionError();
    } catch (err) {
      showStickyActionError(`切换置顶失败：${formatStickyError(err)}`);
    }
  }

  async function handleToggleClickThrough(): Promise<void> {
    if (!sticky) return;
    const next = !sticky.clickThrough;
    try {
      const updated = await setStickyClickThrough(sticky.id, next);
      if (next) {
        skinPickerOpen = false;
        appPickerOpen = false;
        composeGroupPickerOpen = false;
        composeHovered = false;
        cardHovered = false;
      }
      sticky = updated;
      dismissStickyActionError();
    } catch (err) {
      showStickyActionError(`切换穿透失败：${formatStickyError(err)}`);
    }
  }

  async function handleRetrySingleNoteSave(): Promise<void> {
    if (!sticky || closingSticky) return;
    const shouldCloseAfterSave = singleSavePendingClose;
    const saved = await flushSingleNoteEdits();
    if (saved && shouldCloseAfterSave) {
      await handleCloseSticky();
    }
  }

  async function handleForceSaveSingleNote(): Promise<void> {
    if (!sticky || closingSticky) return;
    const shouldCloseAfterSave = singleSavePendingClose;
    const saved = await flushSingleNoteEdits({ force: true });
    if (saved && shouldCloseAfterSave) {
      await handleCloseSticky();
    }
  }

  async function handleReloadLatestSingleNote(): Promise<void> {
    if (!sticky || closingSticky) return;
    clearSingleSaveTimer();
    setSingleDirty(false);
    singleConflictMessage = null;
    singleSaveError = null;
    singleSavePendingClose = false;
    await refreshContent();
    if (noteItem) {
      syncDraftFromNote(noteItem);
    }
  }

  async function handleCloseSticky(): Promise<void> {
    if (!sticky || closingSticky || closeCommitted) return;
    closingSticky = true;
    try {
      if (sticky.targetType === 'note') {
        const saved = await flushSingleNoteEdits();
        if (!saved) {
          singleSavePendingClose = true;
          return;
        }
      }
      closeCommitted = true;
      await closeStickyWindow(sticky.id);
    } catch (err) {
      closeCommitted = false;
      singleSaveError = `关闭失败：${formatStickyError(err)}`;
    } finally {
      closingSticky = false;
    }
  }

  async function handleForceCloseSticky(): Promise<void> {
    if (!sticky || closingSticky || closeCommitted) return;
    closingSticky = true;
    try {
      clearSingleSaveTimer();
      setSingleDirty(false);
      singleSaveError = null;
      singleConflictMessage = null;
      singleSavePendingClose = false;
      closeCommitted = true;
      await closeStickyWindow(sticky.id);
    } catch (err) {
      closeCommitted = false;
      singleSaveError = `关闭失败：${formatStickyError(err)}`;
    } finally {
      closingSticky = false;
    }
  }
</script>

{#snippet inlineCalcPreview(isCompose: boolean, inputEl: HTMLInputElement | null)}
  {#if composeInlineCalc}
    <div
      class="sticky-inline-calc-bar"
      class:is-compose-calc={isCompose}
      class:is-compose-box={isCompose}
      aria-live="polite"
    >
      <button
        type="button"
        class="sticky-inline-calc-pill"
        title={`点击或按 Tab 填入：${composeInlineCalc.equationText}`}
        onmousedown={(e) => {
          e.preventDefault();
        }}
        onclick={() => {
          applyQuickInlineCalc(inputEl);
        }}
      >
        <span class="sticky-calc-result">= {composeInlineCalc.formatted}</span>
        <span class="sticky-calc-hint">（Tab 填入）</span>
      </button>
    </div>
  {/if}
{/snippet}

{#snippet quickParsePreview(isCompose: boolean)}
  {#if showQuickParseBar}
    <div class="sticky-quick-parse-bar" class:is-compose-parse={isCompose} aria-live="polite">
      <span class="sticky-parse-label">识别</span>
      {#if quickParsed.remindAt !== null}
        <span class="sticky-parse-chip is-accent">
          {formatShortDateTime(quickParsed.remindAt, quickParseNow)}
        </span>
      {/if}
      {#if quickParsed.remindRepeat}
        <span class="sticky-parse-chip is-accent">
          ↻ {formatRemindRepeatLabel(quickParsed.remindRepeat)}
        </span>
      {/if}
      {#if quickParsed.groupName}
        <span class="sticky-parse-chip">
          <span
            class="group-dot"
            style={`background:${quickParsed.groupColor ?? 'var(--accent)'}`}
          ></span>
          {quickParsed.groupName}
        </span>
      {/if}
      <button
        type="button"
        class="sticky-parse-raw-btn"
        title="按原文保存（也可按 Shift+Enter）"
        onclick={() => {
          quickParseBypassed = true;
          if (isCompose) composeInputEl?.focus();
          else listQuickInputEl?.focus();
        }}
      >
        × 按原文
      </button>
    </div>
  {/if}
{/snippet}

{#snippet rowRemindTrigger(item: NoteDto)}
  {#if item.remindAt}
    <button
      type="button"
      class="row-remind-chip"
      class:is-overdue={isRemindOverdue(item)}
      class:is-done={item.isDone}
      data-remind-trigger
      title={item.remindRepeat
        ? `点击修改或清除提醒（${formatRemindRepeatLabel(item.remindRepeat)}重复）`
        : '点击修改或清除提醒时间'}
      onclick={() => toggleRemindEditor(item.id)}
    >
      <svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <path d={ICONS.clock} />
      </svg>
      <span>{formatShortDateTime(item.remindAt, nowTick)}</span>
      {#if item.remindRepeat}
        <span class="remind-repeat-tag">↻{formatRemindRepeatLabel(item.remindRepeat)}</span>
      {/if}
    </button>
  {:else if !item.isDone}
    <button
      type="button"
      class="row-remind-add"
      class:is-active={remindEditingId === item.id}
      data-remind-trigger
      title="添加提醒"
      aria-label="添加提醒"
      onclick={() => toggleRemindEditor(item.id)}
    >
      <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <path d={ICONS.clock} />
      </svg>
    </button>
  {/if}
{/snippet}

{#snippet appBindingMenu(isCompose: boolean)}
  <div
    class={isCompose ? 'compose-app-popover is-compose-box zm-scroll' : 'app-picker-popover zm-scroll'}
    data-app-picker
    role="menu"
    aria-label="按应用自动显隐"
  >
    <div class="app-picker-header">
      <span>仅在所选应用前台时自动显示</span>
      {#if isCompose}
        <button
          type="button"
          class="mini-tool is-compact-tool"
          aria-label="关闭应用选择"
          onclick={() => {
            appPickerOpen = false;
          }}
        >
          <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
            <path d={ICONS.close} />
          </svg>
        </button>
      {/if}
    </div>

    {#if isAppBound}
      <button
        type="button"
        class="app-picker-unbind"
        disabled={savingBoundApp}
        onclick={() => void handleSelectBoundApp(null, null)}
      >
        <span>解除绑定（始终显示）</span>
      </button>
    {/if}

    {#if loadingRunningApps}
      <div class="app-picker-empty">正在检测运行中的应用…</div>
    {:else if runningApps.length === 0}
      <div class="app-picker-empty">暂未检测到其他运行中的应用</div>
    {:else}
      <div class="app-picker-list">
        {#each runningApps as app (app.appId)}
          <button
            type="button"
            role="menuitemradio"
            aria-checked={isCurrentBoundApp(app.appId)}
            class="app-picker-item"
            class:is-selected={isCurrentBoundApp(app.appId)}
            disabled={savingBoundApp}
            title={app.appName}
            onclick={() => void handleSelectBoundApp(app.appId, app.appName)}
          >
            <span class="app-picker-name">{app.appName}</span>
            {#if app.isRecent}
              <span class="app-picker-recent">刚刚</span>
            {/if}
            {#if isCurrentBoundApp(app.appId)}
              <span class="app-picker-check" aria-hidden="true">✓</span>
            {/if}
          </button>
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet transparencyControls()}
  <div class="opacity-controls">
    <label class="opacity-slider">
      <span>不透明度</span>
      <input
        type="range" min="10" max="100" step="1"
        aria-label="不透明度"
        aria-valuetext={appearance.opacity + '%'}
        bind:value={appearance.opacity}
        oninput={() => {
          hasCustomOpacity = true;
          appearance.customOpacity = true;
        }}
        onchange={() => {
          hasCustomOpacity = true;
          appearance.customOpacity = true;
          saveAppearance(stickyId, appearance);
        }}
      />
      <output>{appearance.opacity}%</output>
    </label>
    <label class="hover-restore">
      <input
        type="checkbox"
        checked={appearance.restoreOnHover}
        onchange={(event) => {
          appearance.restoreOnHover = event.currentTarget.checked;
          appearance.customOpacity = hasCustomOpacity;
          saveAppearance(stickyId, appearance);
        }}
      />
      鼠标移入时恢复正常显示
    </label>
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="sticky-viewport"
  class:is-compose-viewport={isComposeMode}
  class:is-dimmed={dimmed}
  style:opacity={windowOpacity / 100}
  onpointerover={(event) => {
    // Removing a hovered popover can skip mouseleave on its parent.
    if (event.target === event.currentTarget) {
      composeHovered = false;
      cardHovered = false;
    }
  }}
  onpointerleave={() => {
    composeHovered = false;
    cardHovered = false;
  }}
  oncontextmenu={handleStickyContextMenu}
>
  {#if isComposeMode}
    <!-- Ultra-Minimal Pinned Quick Compose Capsule with Top Perch Space for Peeking Pet -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="compose-shell-wrap"
      onmouseenter={handleComposeMouseEnter}
      onmousemove={handleComposeMouseMove}
      onmouseleave={handleComposeMouseLeave}
    >
      {#if showWindowPet}
        <PetCompanion
          petId={settings.petId}
          skinId={resolvedSkin}
          context="compose"
          interactive={settings.petInteractive}
          sleeping={isSleeping}
          composeCompact={!composeChromeVisible}
          {windowLabel}
          arrivalSeq={inWindowPetHost.transferSeq}
          arrivalFromKind={inWindowPetHost.fromKind}
          arrivalReason={inWindowPetHost.reason}
          shuttleTargets={inWindowPetHost.availableTargets}
          todoStats={{ active: Math.max(0, totalCount - doneCount), done: doneCount }}
          onshuttle={(target, reason) => {
            void transferInWindowPet(target, reason).catch(() => {});
          }}
          onoverdueclick={() => {
            void drawerExpand().catch(() => {});
            void emitDrawerFocusOverdue().catch(() => {});
          }}
        />
      {/if}

      {#if skinPickerOpen && sticky}
        <div class="compose-skin-strip" role="group" aria-label="皮肤与透明度">
          <div class="compose-swatches">
            <button
              type="button"
              class="compose-swatch-btn"
              class:is-selected={sticky.skinId === null}
              title="跟随全局皮肤"
              onclick={() => void handleSelectSkin(null)}
            >
              <span class="opt-swatch is-auto"></span>
            </button>
            {#each SKIN_MANIFESTS as skin (skin.id)}
              <button
                type="button"
                class="compose-swatch-btn"
                class:is-selected={sticky.skinId === skin.id}
                title={skin.name}
                onclick={() => void handleSelectSkin(skin.id)}
              >
                <span class="opt-swatch" style={`background:${skin.swatches[1]}`}></span>
              </button>
            {/each}
            <button type="button" class="mini-tool is-compact-tool" aria-label="关闭外观设置"
              onclick={() => { skinPickerOpen = false; }}>
              <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
                <path d={ICONS.close} />
              </svg>
            </button>
          </div>
          {@render transparencyControls()}
        </div>
      {/if}

      {#if appPickerOpen && sticky}
        {@render appBindingMenu(true)}
      {/if}

      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        bind:this={cardEl}
        class="sticky-card is-compose-card skin-surface"
        class:is-frameless={!composeChromeVisible || isClickThrough}
        class:is-click-through={isClickThrough}
        class:is-picker-open={composeGroupPickerOpen}
        onmousemove={handleCardMouseMove}
      >
        {#if isClickThrough}
          <span class="click-through-badge" aria-label="置顶穿透中">穿透中</span>
        {/if}
        {#if composeChromeVisible}
          <SkinDecorations
            skinId={resolvedSkin}
            customStickerDataUrl={null}
            customStickerLabel={null}
            compact={true}
            hideMascot={true}
          />
        {/if}

        <!-- Compact draggable top micro-bar -->
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <header
          class="compose-toolbar"
          class:is-hidden={!composeChromeVisible}
          onmousedown={handleToolbarMouseDown}
        >
          <div class="compose-groups" title="拖动胶囊">
            <svg viewBox="0 0 16 16" width="11" height="11" fill="currentColor" class="grip-icon" aria-hidden="true">
              <path d={ICONS.grip} />
            </svg>
            {#if isAppBound}
              <button
                type="button"
                class="bound-app-badge is-compose-badge"
                data-app-picker
                title={`仅在「${boundAppLabel}」前台时显示 · 点击管理`}
                onclick={() => void toggleAppPicker()}
              >
                <span aria-hidden="true">📌</span>
                <span class="bound-app-badge-text">{boundAppLabel}</span>
              </button>
            {/if}
          </div>

          <div class="toolbar-actions is-compose-actions" class:is-visible={skinPickerOpen || appPickerOpen}>
            {#if canShowWindowPet}
              <button
                type="button"
                class="mini-tool is-compact-tool"
                class:is-active={isStickyPetHost && petVisible}
                title={!isStickyPetHost
                  ? '宠物正在其他窗口 · 点击唤到这里来'
                  : hasOtherShuttleTargets
                    ? '让宠物穿梭去其他窗口'
                    : petVisible
                      ? '隐藏此窗口宠物'
                      : '显示此窗口宠物'}
                aria-label={!isStickyPetHost ? '唤回宠物到此窗口' : '切换或穿梭宠物'}
                onclick={handlePawButtonClick}
              >
                <svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor">
                  <path d={ICONS.paw} />
                </svg>
              </button>
            {/if}

            <button
              type="button"
              class="mini-tool is-compact-tool"
              class:is-active={skinPickerOpen}
              title="皮肤与透明度"
              aria-expanded={skinPickerOpen}
              onclick={() => {
                appPickerOpen = false;
                skinPickerOpen = !skinPickerOpen;
              }}
            >
              <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
                <path d={ICONS.palette} />
              </svg>
            </button>

            <button
              type="button"
              class="mini-tool is-compact-tool"
              class:is-active={isAppBound || appPickerOpen}
              data-app-picker
              title={isAppBound
                ? `仅在「${boundAppLabel}」前台时显示 · 点击管理`
                : '按应用自动显隐（仅在指定应用前台时显示）'}
              aria-label="按应用自动显隐"
              aria-expanded={appPickerOpen}
              onclick={() => void toggleAppPicker()}
            >
              <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <rect x="2" y="2.75" width="12" height="10.5" rx="2" />
                <path d="M2 6h12" />
                <circle cx="8" cy="9.6" r="1.35" />
              </svg>
            </button>

            <button
              type="button"
              class="mini-tool is-compact-tool"
              class:is-active={Boolean(sticky?.alwaysOnTop)}
              title={sticky?.alwaysOnTop ? '取消窗口置顶' : '窗口置顶'}
              onclick={() => void handleToggleOnTop()}
            >
              <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
                <path d={ICONS.pin} />
              </svg>
            </button>

            <button
              type="button"
              class="mini-tool is-compact-tool"
              class:is-active={isClickThrough}
              title={`置顶穿透（鼠标操作背后窗口 · 托盘/抽屉或 ${settings.clickThroughShortcut || '托盘'} 可恢复）`}
              aria-label="开启置顶穿透"
              onclick={() => void handleToggleClickThrough()}
            >
              <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
                <path d={ICONS.clickThrough} />
              </svg>
            </button>

            <button
              type="button"
              class="mini-tool is-compact-tool is-close"
              title="关闭极速输入框"
              onclick={() => void handleCloseSticky()}
            >
              <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
                <path d={ICONS.close} />
              </svg>
            </button>
          </div>
        </header>

        {#if composeChromeVisible && runtimeKind === 'tauri'}
          <button type="button" class="compose-resize" title="拖动调整窗口大小"
            onpointerdown={(event) => {
              if (event.button !== 0) return;
              event.currentTarget.setPointerCapture(event.pointerId);
              resizeOrigin = { x: event.screenX - window.innerWidth, y: event.screenY - window.innerHeight };
            }}
            onpointermove={(event) => {
              if (!resizeOrigin) return;
              pendingComposeSize = {
                width: Math.max(260, Math.round(event.screenX - resizeOrigin.x)),
                height: Math.max(140, Math.round(event.screenY - resizeOrigin.y))
              };
              if (composeResizeRaf === null) {
                composeResizeRaf = requestAnimationFrame(() => {
                  composeResizeRaf = null;
                  const next = pendingComposeSize;
                  pendingComposeSize = null;
                  if (!next) return;
                  void resizeSticky(next.width, next.height).catch(console.warn);
                });
              }
            }}
            onpointerup={stopComposeResize}
            onlostpointercapture={stopComposeResize}>
            <svg width="10" height="10" viewBox="0 0 10 10" stroke="currentColor" stroke-linecap="round">
              <path d="M2 8L8 2M6 8L8 6" />
            </svg>
          </button>
        {/if}

        <!-- Main Quick Input Row -->
        <div class="compose-input-row" class:is-picker-open={composeGroupPickerOpen}>
          {#if resolvedSkin === 'cyber-neon'}
            <span class="compose-prefix" aria-hidden="true">&gt;_</span>
          {/if}
          <GroupPicker
            {groups}
            value={composeGroupId}
            menu="strip"
            onopenchange={(open) => {
              composeGroupPickerOpen = open;
            }}
            onchange={(groupId) => {
              composeGroupId = groupId;
              queueMicrotask(() => composeInputEl?.focus());
            }}
          />

          <input
            bind:this={composeInputEl}
            type="text"
            class="compose-quick-input"
            bind:value={quickAdd}
            placeholder={selectedComposeGroup
              ? `速记到「${selectedComposeGroup.name}」，回车直存…`
              : '随手速记一条，回车直存…'}
            oncompositionstart={() => {
              isComposing = true;
              quietComposeChromeForTyping();
            }}
            oncompositionend={() => {
              isComposing = false;
              compositionEndedAt = Date.now();
            }}
            oninput={handleQuickAddInput}
            onkeydown={(e) => {
              if (isQuickAddTab(e) && composeInlineCalc) {
                e.preventDefault();
                quietComposeChromeForTyping();
                applyQuickInlineCalc(e.currentTarget);
                return;
              }
              if (isQuickAddEnter(e)) {
                e.preventDefault();
                void handleQuickAddNote(e.shiftKey);
              } else if (e.key === 'Escape') {
                skinPickerOpen = false;
                appPickerOpen = false;
              }
              if (!e.metaKey && !e.ctrlKey && !e.altKey && e.key !== 'Escape' && e.key !== 'Shift') {
                quietComposeChromeForTyping();
              }
            }}
          />

          {#if composeSavedFlash}
            <span class="compose-saved-pill" role="status" aria-live="polite">已记下 ✓</span>
          {:else if quickAdd.trim()}
            <button
              type="button"
              class="compose-submit-btn"
              title="保存备忘"
              onclick={() => void handleQuickAddNote()}
            >
              ↵
            </button>
          {/if}
        </div>
        {@render inlineCalcPreview(true, composeInputEl)}
        {@render quickParsePreview(true)}
        {#if stickyActionError}
          <div class="sticky-action-error is-compose-error" role="alert">
            <span>{stickyActionError}</span>
            <button
              type="button"
              class="sticky-action-error-close"
              aria-label="关闭错误提示"
              onclick={dismissStickyActionError}
            >
              ×
            </button>
          </div>
        {/if}
      </div>
    </div>
  {:else}
    <!-- Standard Note / Group / Independent List Sticky Card -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      bind:this={cardEl}
      class="sticky-card skin-surface"
      class:is-list-card={isListMode}
      class:is-click-through={isClickThrough}
      onmouseenter={() => {
        if (!isClickThrough) cardHovered = true;
      }}
      onmouseleave={() => {
        cardHovered = false;
      }}
      onmousemove={handleCardMouseMove}
    >
      {#if isClickThrough}
        <span class="click-through-badge" aria-label="置顶穿透中">穿透中</span>
      {/if}
      <SkinDecorations
        skinId={resolvedSkin}
        customStickerDataUrl={settings.customStickerDataUrl}
        customStickerLabel={settings.customStickerLabel}
        compact={true}
        hideMascot={hideSkinMascot}
      />

      <!-- Hover Mini Toolbar -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <header class="sticky-toolbar" onmousedown={handleToolbarMouseDown}>
        <div class="toolbar-left" title="拖动窗口">
          <svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor" class="grip-icon" aria-hidden="true">
            <path d={ICONS.grip} />
          </svg>
          {#if targetGroup}
            <span class="group-pill">
              <span class="group-dot" style={`background:${targetGroup.color}`}></span>
              <span class="group-text">{targetGroup.name}</span>
            </span>
          {:else if isListMode}
            {#if !isAppBound}
              <span class="sticky-label">待办清单</span>
            {/if}
          {:else if !isAppBound}
            <span class="sticky-label">便签</span>
          {/if}
          {#if isAppBound}
            <button
              type="button"
              class="bound-app-badge"
              data-app-picker
              title={`仅在「${boundAppLabel}」前台时显示 · 点击管理`}
              onclick={() => void toggleAppPicker()}
            >
              <span aria-hidden="true">📌</span>
              <span class="bound-app-badge-text">{boundAppLabel}</span>
            </button>
          {/if}
        </div>

        <div class="toolbar-actions" class:is-visible={skinPickerOpen || appPickerOpen}>
          {#if canShowWindowPet}
            <button
              type="button"
              class="mini-tool"
              class:is-active={isStickyPetHost && petVisible}
              title={!isStickyPetHost
                ? '宠物正在其他窗口 · 点击唤到这里来'
                : hasOtherShuttleTargets
                  ? '让宠物穿梭去其他窗口'
                  : petVisible
                    ? '隐藏此窗口宠物'
                    : '显示此窗口宠物'}
              aria-label={!isStickyPetHost ? '唤回宠物到此窗口' : '切换或穿梭宠物'}
              onclick={handlePawButtonClick}
            >
              <svg viewBox="0 0 16 16" width="13" height="13" fill="currentColor">
                <path d={ICONS.paw} />
              </svg>
            </button>
          {/if}

          <button
            type="button"
            class="mini-tool"
            class:is-active={skinPickerOpen}
            title="皮肤与透明度"
            aria-expanded={skinPickerOpen}
            onclick={() => {
              appPickerOpen = false;
              skinPickerOpen = !skinPickerOpen;
            }}
          >
            <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.palette} />
            </svg>
          </button>

          <button
            type="button"
            class="mini-tool"
            class:is-active={isAppBound || appPickerOpen}
            data-app-picker
            title={isAppBound
              ? `仅在「${boundAppLabel}」前台时显示 · 点击管理`
              : '按应用自动显隐（仅在指定应用前台时显示）'}
            aria-label="按应用自动显隐"
            aria-expanded={appPickerOpen}
            onclick={() => void toggleAppPicker()}
          >
            <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <rect x="2" y="2.75" width="12" height="10.5" rx="2" />
              <path d="M2 6h12" />
              <circle cx="8" cy="9.6" r="1.35" />
            </svg>
          </button>

          {#if sticky?.targetType === 'note' && noteItem}
            <button
              type="button"
              class="mini-tool"
              class:is-active={isNotePrivate(noteItem)}
              data-privacy-toggle
              disabled={togglingNotePrivate}
              title={isNotePrivate(noteItem) ? '取消隐私遮罩' : '开启隐私遮罩（防偷窥）'}
              aria-label={isNotePrivate(noteItem) ? '取消隐私遮罩' : '开启隐私遮罩'}
              onclick={() => {
                if (noteItem) void handleToggleNotePrivate(noteItem);
              }}
            >
              <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <rect x="3.25" y="7.25" width="9.5" height="6.5" rx="1.6" />
                <path d="M5.5 7.25V5.25a2.5 2.5 0 0 1 5 0v2" />
              </svg>
            </button>
          {/if}

          <button
            type="button"
            class="mini-tool"
            class:is-active={Boolean(sticky?.alwaysOnTop)}
            title={sticky?.alwaysOnTop ? '取消窗口置顶' : '窗口置顶'}
            onclick={() => void handleToggleOnTop()}
          >
            <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.pin} />
            </svg>
          </button>

          <button
            type="button"
            class="mini-tool"
            class:is-active={isClickThrough}
            title={`置顶穿透（鼠标操作背后窗口 · 托盘/抽屉或 ${settings.clickThroughShortcut || '托盘'} 可恢复）`}
            aria-label="开启置顶穿透"
            onclick={() => void handleToggleClickThrough()}
          >
            <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.clickThrough} />
            </svg>
          </button>

          <button
            type="button"
            class="mini-tool is-close"
            title={closingSticky ? '正在保存并关闭…' : '收回抽屉'}
            disabled={closingSticky}
            onclick={() => void handleCloseSticky()}
          >
            <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
              <path d={ICONS.close} />
            </svg>
          </button>
        </div>
      </header>

      <SkinHeaderAccent
        skinId={resolvedSkin}
        {celebrating}
        {doneCount}
        {totalCount}
        compact={true}
        hideMascot={hideSkinMascot}
      />

      <!-- Independent Per-Sticky Skin Picker -->
      {#if skinPickerOpen && sticky}
        <div class="skin-mini-popover zm-scroll" role="group" aria-label="皮肤与透明度">
          {@render transparencyControls()}
          <button
            type="button"
            class="skin-opt"
            class:is-selected={sticky.skinId === null}
            onclick={() => void handleSelectSkin(null)}
          >
            <span class="opt-swatch is-auto"></span>
            <span>跟随全局皮肤</span>
          </button>
          {#each SKIN_MANIFESTS as skin (skin.id)}
            <button
              type="button"
              class="skin-opt"
              class:is-selected={sticky.skinId === skin.id}
              onclick={() => void handleSelectSkin(skin.id)}
            >
              <span class="opt-swatch" style={`background:${skin.swatches[1]}`}></span>
              <span>{skin.name}</span>
            </button>
          {/each}
        </div>
      {/if}

      <!-- Per-Sticky Foreground App Binding Popover -->
      {#if appPickerOpen && sticky}
        {@render appBindingMenu(false)}
      {/if}

      <!-- Body -->
      <main class="sticky-body zm-scroll">
        {#if clipboardBannerText}
          <div
            class="sticky-clipboard-banner"
            class:is-duplicate={clipboardBannerDuplicate}
            role="status"
            aria-live="polite"
          >
            <span>{clipboardBannerText}</span>
          </div>
        {/if}
        {#if stickyActionError}
          <div class="sticky-action-error" role="alert">
            <span>{stickyActionError}</span>
            <button
              type="button"
              class="sticky-action-error-close"
              aria-label="关闭错误提示"
              onclick={dismissStickyActionError}
            >
              ×
            </button>
          </div>
        {/if}
        {#if loading}
          <div class="sticky-empty">加载便签…</div>
        {:else if !sticky}
          <div class="sticky-empty">未找到对应便签（缺少或无效的 ?id 参数）</div>
        {:else if sticky.targetType === 'note'}
          {#if !noteItem}
            <div class="sticky-empty">该备忘已删除</div>
          {:else}
            <div class="single-note-wrap">
              <PrivacyMaskCover
                masked={isNotePrivate(noteItem) && !singleNoteFocused}
                revealed={singleNotePrivacyRevealed}
                onrevealchange={(next) => {
                  singleNotePrivacyRevealed = next;
                }}
              >
                <div class="single-note-head">
                  <TodoCheckbox
                    checked={noteItem.isDone}
                    skinId={resolvedSkin}
                    ontoggle={() => {
                      if (noteItem) void handleToggle(noteItem);
                    }}
                  />
                  <input
                    type="text"
                    class="single-title-input"
                    class:is-done={noteItem.isDone}
                    bind:value={draftTitle}
                    placeholder="输入标题…"
                    onfocus={() => {
                      singleNoteFocused = true;
                    }}
                    oninput={scheduleSingleNoteSave}
                    onblur={() => {
                      singleNoteFocused = false;
                      void flushSingleNoteEdits();
                    }}
                  />
                </div>

                <div class="single-meta-row">
                  <GroupPicker
                    {groups}
                    value={noteItem.groupId}
                    variant="chip"
                    noneLabel="无分组"
                    onchange={(groupId) => {
                      if (noteItem) void handleSetNoteGroup(noteItem, groupId);
                    }}
                  />

                  {#if isCrossDayNote(noteItem.createdAt, nowTick)}
                    <span class="single-recorded-chip" title="录入时间">
                      {formatRecordedAtLabel(noteItem.createdAt, nowTick)}
                    </span>
                  {/if}

                  {#if remindEditingId !== noteItem.id}
                    {#if noteItem.remindAt}
                      <button
                        type="button"
                        class="single-remind-chip"
                        class:is-overdue={isRemindOverdue(noteItem)}
                        class:is-done={noteItem.isDone}
                        data-remind-trigger
                        title="点击修改或清除提醒时间"
                        onclick={() => {
                          if (noteItem) toggleRemindEditor(noteItem.id);
                        }}
                      >
                        <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                          <path d={ICONS.clock} />
                        </svg>
                        <span>
                          提醒：{formatShortDateTime(noteItem.remindAt, nowTick)}{#if noteItem.remindRepeat} · ↻{formatRemindRepeatLabel(noteItem.remindRepeat)}{/if}
                        </span>
                      </button>
                    {:else if !noteItem.isDone}
                      <button
                        type="button"
                        class="single-remind-add"
                        data-remind-trigger
                        title="给这条备忘添加到点提醒"
                        onclick={() => {
                          if (noteItem) toggleRemindEditor(noteItem.id);
                        }}
                      >
                        <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                          <path d={ICONS.clock} />
                        </svg>
                        <span>添加提醒</span>
                      </button>
                    {/if}
                  {/if}
                </div>

                {#if remindEditingId === noteItem.id}
                  <RemindEditor
                    value={noteItem.remindAt}
                    repeat={noteItem.remindRepeat ?? null}
                    onsave={(next, nextRepeat) => {
                      if (noteItem) void handleSetRemind(noteItem, next, nextRepeat);
                    }}
                    oncancel={() => {
                      remindEditingId = null;
                    }}
                  />
                {/if}

                {#if singleConflictMessage}
                  <div class="single-save-alert" role="alert">
                    <div class="single-save-alert-text">
                      <strong>{singleSavePendingClose ? '检测到编辑冲突，已取消关闭并保留草稿' : '检测到多窗口编辑冲突'}</strong>
                      <span>{singleConflictMessage}</span>
                    </div>
                    <div class="single-save-alert-actions">
                      <button
                        type="button"
                        class="single-save-retry-btn"
                        disabled={singleSaving || closingSticky}
                        onclick={() => void handleForceSaveSingleNote()}
                      >
                        {singleSaving ? '保存中…' : singleSavePendingClose ? '覆盖并关闭' : '覆盖保存'}
                      </button>
                      <button
                        type="button"
                        class="single-save-discard-btn"
                        disabled={singleSaving || closingSticky}
                        onclick={() => void handleReloadLatestSingleNote()}
                      >
                        加载最新
                      </button>
                      {#if singleSavePendingClose}
                        <button
                          type="button"
                          class="single-save-discard-btn"
                          disabled={singleSaving || closingSticky}
                          onclick={() => void handleForceCloseSticky()}
                        >
                          放弃并关闭
                        </button>
                      {/if}
                    </div>
                  </div>
                {:else if singleSaveError}
                  <div class="single-save-alert" role="alert">
                    <div class="single-save-alert-text">
                      <strong>{singleSavePendingClose ? '保存失败，已取消关闭并保留草稿' : '保存失败，草稿已保留'}</strong>
                      <span>{singleSaveError}</span>
                    </div>
                    <div class="single-save-alert-actions">
                      <button
                        type="button"
                        class="single-save-retry-btn"
                        disabled={singleSaving || closingSticky}
                        onclick={() => void handleRetrySingleNoteSave()}
                      >
                        {singleSaving ? '重试中…' : singleSavePendingClose ? '重试并关闭' : '重试保存'}
                      </button>
                      {#if singleSavePendingClose}
                        <button
                          type="button"
                          class="single-save-discard-btn"
                          disabled={singleSaving || closingSticky}
                          onclick={() => void handleForceCloseSticky()}
                        >
                          放弃并关闭
                        </button>
                      {/if}
                    </div>
                  </div>
                {/if}

                <RichNoteEditor
                  value={draftContent}
                  placeholder="在这里随手记下细节、草稿或链接，自动同步回主抽屉…"
                  autoHideToolbar={true}
                  onchange={(html) => {
                    draftContent = html;
                    scheduleSingleNoteSave();
                  }}
                  onfocuschange={(focused) => {
                    singleNoteFocused = focused;
                    if (!focused) {
                      clearSingleSaveTimer();
                      void flushSingleNoteEdits();
                    }
                  }}
                  ontyping={notifyTyping}
                />
              </PrivacyMaskCover>
            </div>
          {/if}
        {:else if sticky.targetType === 'list'}
          <!-- Independent Pinned Todo List Mode -->
          <div class="group-sticky-wrap">
            <!-- Compact Color-Dot Group Filter Strip -->
            <div class="list-filter-strip" role="tablist" aria-label="筛选分组">
              <button
                type="button"
                role="tab"
                aria-selected={selectedGroupFilterId === null}
                class="list-filter-chip"
                class:is-active={selectedGroupFilterId === null}
                onclick={() => {
                  selectedGroupFilterId = null;
                }}
              >
                全部
              </button>
              {#each groups as group (group.id)}
                <button
                  type="button"
                  role="tab"
                  aria-selected={selectedGroupFilterId === group.id}
                  class="list-filter-chip"
                  class:is-active={selectedGroupFilterId === group.id}
                  onclick={() => {
                    selectedGroupFilterId = group.id;
                  }}
                >
                  <span class="group-dot" style={`background:${group.color}`}></span>
                  <span>{group.name}</span>
                </button>
              {/each}
            </div>

            <div class="group-quick-row" class:is-picker-open={listGroupPickerOpen}>
              <GroupPicker
                {groups}
                value={listQuickGroupId}
                onopenchange={(open) => {
                  listGroupPickerOpen = open;
                }}
                onchange={(groupId) => {
                  listQuickGroupOverride = { forTab: selectedGroupFilterId, groupId };
                  queueMicrotask(() => listQuickInputEl?.focus());
                }}
              />
              <input
                bind:this={listQuickInputEl}
                type="text"
                class="group-quick-input"
                bind:value={quickAdd}
                placeholder={listQuickGroupId && groupMap.get(listQuickGroupId)
                  ? `记到「${groupMap.get(listQuickGroupId)?.name}」，回车即存…`
                  : '快速新增一条，回车即存…'}
                oncompositionstart={() => {
                  isComposing = true;
                }}
                oncompositionend={() => {
                  isComposing = false;
                  compositionEndedAt = Date.now();
                }}
                oninput={handleQuickAddInput}
                onkeydown={(e) => {
                  if (isQuickAddTab(e) && composeInlineCalc) {
                    e.preventDefault();
                    applyQuickInlineCalc(e.currentTarget);
                    return;
                  }
                  if (isQuickAddEnter(e)) {
                    e.preventDefault();
                    void handleQuickAddNote(e.shiftKey);
                  }
                }}
              />
            </div>
            {@render inlineCalcPreview(false, listQuickInputEl)}
            {@render quickParsePreview(false)}

            {#if activeListNotes.length === 0 && doneListNotes.length === 0}
              <div class="sticky-empty">当前列表暂无条目</div>
            {:else}
              <div class="group-checklist">
                {#each activeListNotes as item (item.id)}
                  <div class="group-row todo-card">
                    <TodoCheckbox
                      checked={item.isDone}
                      skinId={resolvedSkin}
                      ontoggle={() => void handleToggle(item)}
                    />
                    <div class="list-row-content">
                      <PrivacyMaskCover masked={isNotePrivate(item)} compact={true}>
                        <span class="todo-title-text group-row-text">
                          {#each splitTextWithLinks(item.title) as seg, idx (idx)}
                            {#if seg.href}
                              <a
                                class="sticky-inline-link"
                                href={seg.href}
                                title={`点击打开 ${seg.href}`}
                                onclick={(e) => handleReadonlyLinkClick(e, seg.href!)}
                              >{seg.text}</a>
                            {:else}
                              {seg.text}
                            {/if}
                          {/each}
                        </span>
                      </PrivacyMaskCover>
                      <span class="row-meta">
                        {#if isCrossDayNote(item.createdAt, nowTick)}
                          <span class="row-recorded-chip" title="录入时间">
                            {formatRecordedAtLabel(item.createdAt, nowTick)}
                          </span>
                        {/if}
                        {@render rowRemindTrigger(item)}
                        {#if selectedGroupFilterId === null && item.groupId && groupMap.get(item.groupId)}
                          <span
                            class="list-row-dot"
                            style={`background:${groupMap.get(item.groupId)?.color}`}
                            title={groupMap.get(item.groupId)?.name}
                          ></span>
                        {/if}
                      </span>
                    </div>
                  </div>
                  {#if remindEditingId === item.id}
                    <div class="row-remind-editor">
                      <RemindEditor
                        value={item.remindAt}
                        repeat={item.remindRepeat ?? null}
                        onsave={(next, nextRepeat) => void handleSetRemind(item, next, nextRepeat)}
                        oncancel={() => {
                          remindEditingId = null;
                        }}
                      />
                    </div>
                  {/if}
                {/each}
              </div>

              {#if doneListNotes.length > 0}
                <section class="list-done-section">
                  <button
                    type="button"
                    class="list-done-toggle"
                    onclick={() => {
                      listDoneCollapsed = !listDoneCollapsed;
                    }}
                  >
                    <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                      <path d={listDoneCollapsed ? ICONS.chevronRight : ICONS.chevronDown} />
                    </svg>
                    <span>已完成 ({doneListNotes.length})</span>
                  </button>

                  {#if !listDoneCollapsed}
                    <div class="group-checklist">
                      {#each doneListNotes as item (item.id)}
                        <div class="group-row todo-card is-done">
                          <TodoCheckbox
                            checked={item.isDone}
                            skinId={resolvedSkin}
                            ontoggle={() => void handleToggle(item)}
                          />
                          <div class="list-row-content">
                            <PrivacyMaskCover masked={isNotePrivate(item)} compact={true}>
                              <span class="todo-title-text group-row-text is-done">
                                {item.title}
                              </span>
                            </PrivacyMaskCover>
                            {#if isCrossDayNote(item.createdAt, nowTick)}
                              <span class="row-meta">
                                <span class="row-recorded-chip" title="录入时间">
                                  {formatRecordedAtLabel(item.createdAt, nowTick)}
                                </span>
                              </span>
                            {/if}
                          </div>
                        </div>
                      {/each}
                    </div>
                  {/if}
                </section>
              {/if}
            {/if}
          </div>
        {:else}
          <!-- Compact Group Checklist Mode -->
          <div class="group-sticky-wrap">
            <input
              bind:this={groupQuickInputEl}
              type="text"
              class="group-quick-input"
              bind:value={quickAdd}
              placeholder="快速新增一条，回车即存…"
              oncompositionstart={() => {
                isComposing = true;
              }}
              oncompositionend={() => {
                isComposing = false;
                compositionEndedAt = Date.now();
              }}
              oninput={handleQuickAddInput}
              onkeydown={(e) => {
                if (isQuickAddTab(e) && composeInlineCalc) {
                  e.preventDefault();
                  applyQuickInlineCalc(e.currentTarget);
                  return;
                }
                if (isQuickAddEnter(e)) {
                  e.preventDefault();
                  void handleQuickAddNote(e.shiftKey);
                }
              }}
            />
            {@render inlineCalcPreview(false, groupQuickInputEl)}
            {@render quickParsePreview(false)}

            {#if sortedGroupNotes.length === 0}
              <div class="sticky-empty">此分组暂无条目</div>
            {:else}
              <div class="group-checklist">
                {#each sortedGroupNotes as item (item.id)}
                  <div class="group-row todo-card" class:is-done={item.isDone}>
                    <TodoCheckbox
                      checked={item.isDone}
                      skinId={resolvedSkin}
                      ontoggle={() => void handleToggle(item)}
                    />
                    <div class="list-row-content">
                      <PrivacyMaskCover masked={isNotePrivate(item)} compact={true}>
                        <span class="todo-title-text group-row-text" class:is-done={item.isDone}>
                          {#each splitTextWithLinks(item.title) as seg, idx (idx)}
                            {#if seg.href}
                              <a
                                class="sticky-inline-link"
                                href={seg.href}
                                title={`点击打开 ${seg.href}`}
                                onclick={(e) => handleReadonlyLinkClick(e, seg.href!)}
                              >{seg.text}</a>
                            {:else}
                              {seg.text}
                            {/if}
                          {/each}
                        </span>
                      </PrivacyMaskCover>
                      <span class="row-meta">
                        {#if isCrossDayNote(item.createdAt, nowTick)}
                          <span class="row-recorded-chip" title="录入时间">
                            {formatRecordedAtLabel(item.createdAt, nowTick)}
                          </span>
                        {/if}
                        {@render rowRemindTrigger(item)}
                      </span>
                    </div>
                  </div>
                  {#if remindEditingId === item.id}
                    <div class="row-remind-editor">
                      <RemindEditor
                        value={item.remindAt}
                        repeat={item.remindRepeat ?? null}
                        onsave={(next, nextRepeat) => void handleSetRemind(item, next, nextRepeat)}
                        oncancel={() => {
                          remindEditingId = null;
                        }}
                      />
                    </div>
                  {/if}
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </main>

      {#if showWindowPet}
        <PetCompanion
          petId={settings.petId}
          skinId={resolvedSkin}
          context="sticky"
          interactive={settings.petInteractive}
          sleeping={isSleeping}
          {windowLabel}
          arrivalSeq={inWindowPetHost.transferSeq}
          arrivalFromKind={inWindowPetHost.fromKind}
          arrivalReason={inWindowPetHost.reason}
          shuttleTargets={inWindowPetHost.availableTargets}
          todoStats={{ active: Math.max(0, totalCount - doneCount), done: doneCount }}
          onshuttle={(target, reason) => {
            void transferInWindowPet(target, reason).catch(() => {});
          }}
          onoverdueclick={() => {
            void drawerExpand().catch(() => {});
            void emitDrawerFocusOverdue().catch(() => {});
          }}
        />
      {/if}
    </div>
  {/if}
</div>

<style>
  .sticky-viewport {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: stretch;
    justify-content: stretch;
    transition: opacity 120ms ease;
  }

  .is-dimmed .sticky-card,
  .is-dimmed .sticky-card .compose-input-row {
    -webkit-backdrop-filter: none !important;
    backdrop-filter: none !important;
  }

  .sticky-viewport.is-compose-viewport {
    padding: 48px 6px 8px;
    align-items: stretch;
    justify-content: stretch;
  }

  :global(html[data-runtime="browser"]) .sticky-viewport {
    padding: 16px;
    align-items: center;
    justify-content: center;
  }

  :global(html[data-runtime="browser"]) .sticky-viewport.is-compose-viewport {
    padding: 54px 16px 16px;
  }

  :global(html[data-runtime="browser"]) .sticky-card {
    width: 280px;
    height: 320px;
  }

  :global(html[data-runtime="browser"]) .sticky-card.is-list-card {
    width: 300px;
    height: 380px;
  }

  :global(html[data-runtime="browser"]) .compose-shell-wrap {
    width: 336px;
    height: 84px;
  }

  :global(html[data-runtime="browser"]) .sticky-card.is-compose-card {
    width: 100%;
    height: 100%;
  }

  .compose-shell-wrap {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    pointer-events: none;
  }

  .sticky-card.is-compose-card:not(.is-frameless),
  .compose-input-row,
  .compose-skin-strip,
  .compose-app-popover,
  .sticky-inline-calc-bar.is-compose-calc {
    pointer-events: auto;
  }

  .compose-resize {
    position: absolute;
    bottom: 2px;
    right: 2px;
    z-index: 5;
    width: 14px;
    height: 14px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    cursor: nwse-resize;
    touch-action: none;
  }

  .sticky-card {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    position: relative;
  }

  /* Crisp double-hairline framing so standard stickies remain cleanly defined
     even when macOS native NSWindow shadow is disabled (.shadow(false)). */
  :global(html[data-runtime="tauri"]:not([data-skin="pixel-pet"]):not([data-skin="cyber-neon"]))
    .sticky-card:not(.is-compose-card) {
    border-color: var(--border-outer, var(--border-shell));
    box-shadow: var(--shadow-shell), inset 0 0 0 1px var(--border-shell);
  }

  .sticky-card.is-compose-card {
    justify-content: space-between;
    padding-bottom: 2px;
    box-shadow: 0 6px 16px rgba(0, 0, 0, 0.22), inset 0 1px 0 var(--border-shell);
    transition: background-color 150ms ease, border-color 150ms ease, box-shadow 150ms ease;
  }

  .sticky-card.is-compose-card.is-frameless {
    background: transparent !important;
    background-image: none !important;
    border-color: transparent !important;
    box-shadow: none !important;
    -webkit-backdrop-filter: none !important;
    backdrop-filter: none !important;
    overflow: visible;
  }

  .sticky-card.is-compose-card.is-picker-open {
    overflow: visible;
  }

  .sticky-card.is-click-through {
    border-style: dashed !important;
    border-color: var(--accent) !important;
  }

  .sticky-card.is-click-through.is-compose-card.is-frameless .compose-input-row {
    border-style: dashed;
    border-color: var(--accent);
  }

  .sticky-card.is-click-through .toolbar-actions {
    opacity: 0 !important;
    pointer-events: none;
  }

  .click-through-badge {
    position: absolute;
    top: 6px;
    right: 8px;
    z-index: 20;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--accent-soft);
    border: 1px dashed var(--accent);
    color: var(--accent);
    font-size: 9.5px;
    font-weight: 600;
    line-height: 1.4;
    pointer-events: none;
    user-select: none;
  }

  .sticky-card.is-compose-card .click-through-badge {
    top: auto;
    bottom: 8px;
    right: 12px;
  }

  .sticky-toolbar {
    position: relative;
    z-index: 4;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    padding: 7px 7px 6px 9px;
    cursor: grab;
    flex-shrink: 0;
  }

  .sticky-toolbar:active,
  .compose-toolbar:active {
    cursor: grabbing;
  }

  .compose-toolbar {
    position: relative;
    z-index: 4;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 5px 7px 2px 9px;
    cursor: grab;
    flex-shrink: 0;
    opacity: 1;
    transform: translateY(0);
    transition: opacity 150ms ease, transform 150ms ease;
  }

  .compose-toolbar.is-hidden {
    opacity: 0;
    pointer-events: none;
    transform: translateY(4px);
    transition: opacity 160ms ease, transform 160ms ease;
  }

  .compose-groups {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 4px 4px 2px;
    min-width: 0;
    overflow: visible;
  }

  .compose-skin-strip {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    z-index: 25;
    padding: 6px 9px;
    border-radius: 12px;
    color: var(--text-primary);
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(22px);
    backdrop-filter: blur(22px);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
  }

  .compose-swatches {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding-bottom: 4px;
    margin-bottom: 5px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .opacity-controls {
    display: grid;
    gap: 5px;
    color: var(--text-primary);
    font-size: 11.5px;
    line-height: 16px;
  }

  .opacity-slider,
  .hover-restore {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    white-space: nowrap;
  }

  .opacity-controls input {
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .opacity-slider input {
    flex: 1;
    min-width: 0;
    width: 0;
  }

  .opacity-slider output {
    min-width: 34px;
    text-align: right;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }

  .skin-mini-popover .opacity-controls {
    padding: 5px 7px 8px;
    border-bottom: 1px solid var(--border-subtle);
    margin-bottom: 2px;
  }

  .compose-swatch-btn {
    width: 18px;
    height: 18px;
    padding: 0;
    border: 1.5px solid transparent;
    border-radius: 50%;
    background: transparent;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: border-color 120ms ease, transform 120ms ease;
  }

  .compose-swatch-btn:hover {
    transform: scale(1.1);
  }

  .compose-swatch-btn.is-selected {
    border-color: var(--accent);
  }

  .compose-input-row {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 8px 6px;
    padding: 4px 7px 4px 8px;
    min-height: 36px;
    border-radius: var(--radius-input);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    transition: background-color 150ms ease, border-color 150ms ease, box-shadow 150ms ease;
  }

  .sticky-card.is-compose-card.is-frameless .compose-input-row {
    background: var(--bg-popover);
    border: 1px solid var(--border-shell);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.18), 0 1px 3px rgba(0, 0, 0, 0.08),
      inset 0 1px 0 var(--border-shell);
  }

  .compose-input-row:focus-within {
    border-color: var(--accent);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .compose-input-row.is-picker-open {
    z-index: 30;
  }

  .compose-prefix {
    font-size: 11px;
    font-weight: 700;
    color: var(--accent);
    flex-shrink: 0;
  }

  .compose-quick-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-size: min(var(--zm-font-input, 13px), 17px);
    line-height: 1.35;
    outline: none;
  }

  .compose-quick-input::placeholder {
    color: var(--text-muted);
  }

  .compose-submit-btn {
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    width: 22px;
    height: 22px;
    font-size: 11.5px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .compose-saved-pill {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--accent);
    background: var(--accent-soft);
    padding: 2px 7px;
    border-radius: 999px;
    white-space: nowrap;
    flex-shrink: 0;
    animation: zm-compose-saved 200ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  @keyframes zm-compose-saved {
    from {
      opacity: 0;
      transform: scale(0.88);
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }

  .toolbar-left {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }

  .grip-icon {
    color: var(--text-muted);
    opacity: 0.7;
    flex-shrink: 0;
  }

  .group-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--zm-font-meta, 11px);
    font-weight: 600;
    color: var(--text-primary);
    min-width: 0;
  }

  .group-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .group-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sticky-label {
    font-size: var(--zm-font-meta, 11px);
    font-weight: 600;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .bound-app-badge {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    max-width: 100%;
    padding: 1px 6px;
    border: 1px solid transparent;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 10px;
    font-weight: 600;
    line-height: 1.45;
    font-family: inherit;
    cursor: pointer;
    min-width: 0;
    flex-shrink: 1;
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .bound-app-badge:hover {
    border-color: var(--accent);
  }

  .bound-app-badge.is-compose-badge {
    max-width: 124px;
    padding: 0 5px;
    font-size: 9.5px;
  }

  .bound-app-badge-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .toolbar-actions {
    display: flex;
    align-items: center;
    gap: 1px;
    flex-shrink: 0;
    opacity: 0.4;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .toolbar-actions.is-compose-actions {
    opacity: 0.45;
  }

  .sticky-card:hover .toolbar-actions,
  .sticky-card:focus-within .toolbar-actions,
  .toolbar-actions.is-visible {
    opacity: 1;
  }

  .mini-tool {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .mini-tool.is-compact-tool {
    width: 20px;
    height: 20px;
    border-radius: 6px;
  }

  .mini-tool:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .mini-tool.is-active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .mini-tool.is-close:hover {
    background: rgba(229, 72, 77, 0.14);
    color: var(--danger);
  }

  .skin-mini-popover {
    position: absolute;
    top: 34px;
    right: 8px;
    width: min(218px, calc(100% - 16px));
    max-height: min(272px, calc(100% - 42px));
    z-index: 25;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(24px);
    backdrop-filter: blur(24px);
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    box-shadow: var(--shadow-popover);
    padding: 5px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .skin-opt {
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 11.5px;
    padding: 5px 7px;
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    text-align: left;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .skin-opt:hover {
    background: var(--bg-chip);
  }

  .skin-opt.is-selected {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .opt-swatch {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
    border: 1px solid rgba(0, 0, 0, 0.14);
  }

  .opt-swatch.is-auto {
    background: linear-gradient(135deg, #f5f6fa 50%, #1e2028 50%);
  }

  .app-picker-popover,
  .compose-app-popover {
    z-index: 26;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(24px);
    backdrop-filter: blur(24px);
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    box-shadow: var(--shadow-popover);
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-primary);
  }

  .app-picker-popover {
    position: absolute;
    top: 34px;
    right: 8px;
    width: min(228px, calc(100% - 16px));
    max-height: min(256px, calc(100% - 42px));
  }

  .compose-app-popover {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    max-height: calc(100% - 6px);
    border-radius: 12px;
  }

  .app-picker-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 2px 4px 4px;
    border-bottom: 1px solid var(--border-subtle);
    font-size: 10.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .app-picker-unbind {
    border: 1px solid rgba(229, 72, 77, 0.28);
    border-radius: 7px;
    background: rgba(229, 72, 77, 0.08);
    color: var(--danger, #e5484d);
    font-size: 11px;
    font-weight: 600;
    font-family: inherit;
    padding: 5px 8px;
    text-align: left;
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color 140ms ease, border-color 140ms ease;
  }

  .app-picker-unbind:hover:not(:disabled) {
    background: rgba(229, 72, 77, 0.14);
    border-color: rgba(229, 72, 77, 0.45);
  }

  .app-picker-unbind:disabled,
  .app-picker-item:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .app-picker-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .app-picker-item {
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 11.5px;
    font-family: inherit;
    padding: 5px 7px;
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    text-align: left;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .app-picker-item:hover:not(:disabled) {
    background: var(--bg-chip);
  }

  .app-picker-item.is-selected {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .app-picker-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .app-picker-recent {
    padding: 0 5px;
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-muted);
    font-size: 9.5px;
    font-weight: 600;
    line-height: 1.5;
    flex-shrink: 0;
  }

  .app-picker-item.is-selected .app-picker-recent {
    background: rgba(255, 255, 255, 0.18);
    color: var(--accent);
  }

  .app-picker-check {
    font-size: 11px;
    font-weight: 700;
    flex-shrink: 0;
  }

  .app-picker-empty {
    padding: 10px 6px;
    text-align: center;
    font-size: 11px;
    color: var(--text-muted);
  }

  .sticky-body {
    position: relative;
    z-index: 2;
    flex: 1;
    min-height: 0;
    padding: 4px 10px 10px;
    display: flex;
    flex-direction: column;
  }

  .sticky-empty {
    margin: auto;
    font-size: var(--zm-font-body, 12px);
    color: var(--text-muted);
    text-align: center;
    padding: 16px 8px;
  }

  /* Single Note Mode */
  .single-note-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .single-note-head {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .single-title-input {
    flex: 1;
    min-width: 0;
    border: 0;
    border-bottom: 1px solid transparent;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--zm-font-title, 13px);
    font-weight: 600;
    padding: 2px 0;
    outline: none;
  }

  .single-title-input:focus {
    border-bottom-color: var(--accent);
  }

  .single-title-input.is-done {
    color: var(--text-muted);
    text-decoration: line-through;
  }

  .single-meta-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .single-save-alert {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 7px 9px;
    border-radius: 8px;
    border: 1px solid rgba(229, 72, 77, 0.32);
    background: rgba(229, 72, 77, 0.1);
    color: var(--text-primary);
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.4;
    flex-shrink: 0;
  }

  .sticky-clipboard-banner {
    display: flex;
    align-items: center;
    justify-content: center;
    margin-bottom: 6px;
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--accent-soft);
    color: var(--accent);
    font-size: var(--zm-font-meta, 11px);
    font-weight: 500;
    line-height: 1.3;
    flex-shrink: 0;
    transition: opacity 150ms ease;
  }

  .sticky-clipboard-banner.is-duplicate {
    background: var(--bg-chip);
    color: var(--text-secondary);
  }

  .sticky-action-error {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 6px;
    margin-bottom: 6px;
    padding: 5px 8px;
    border-radius: 7px;
    border: 1px solid rgba(229, 72, 77, 0.34);
    background: rgba(229, 72, 77, 0.12);
    color: var(--danger, #e5484d);
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.35;
    word-break: break-word;
    flex-shrink: 0;
    pointer-events: auto;
  }

  .sticky-action-error.is-compose-error {
    margin: 4px 6px 2px;
  }

  .sticky-action-error-close {
    border: 0;
    background: transparent;
    color: inherit;
    font-size: 13px;
    line-height: 1;
    padding: 0 2px;
    cursor: pointer;
    flex-shrink: 0;
    opacity: 0.78;
  }

  .sticky-action-error-close:hover {
    opacity: 1;
  }

  .single-save-alert-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    word-break: break-word;
  }

  .single-save-alert-text strong {
    color: var(--danger, #e5484d);
    font-weight: 600;
  }

  .single-save-alert-text span {
    color: var(--text-secondary);
  }

  .single-save-alert-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .single-save-retry-btn,
  .single-save-discard-btn {
    border-radius: 6px;
    padding: 2px 8px;
    font-size: var(--zm-font-meta, 11px);
    font-family: inherit;
    line-height: 1.5;
    cursor: pointer;
  }

  .single-save-retry-btn {
    border: 1px solid rgba(229, 72, 77, 0.45);
    background: var(--danger, #e5484d);
    color: #ffffff;
    font-weight: 600;
  }

  .single-save-retry-btn:disabled,
  .single-save-discard-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .single-save-discard-btn {
    border: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--text-secondary);
  }

  .single-save-discard-btn:hover:not(:disabled) {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .single-recorded-chip {
    display: inline-flex;
    align-items: center;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-muted);
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.5;
    white-space: nowrap;
  }

  .single-remind-chip,
  .single-remind-add {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.5;
    padding: 1px 8px 1px 6px;
    border: 1px solid transparent;
    border-radius: 999px;
    cursor: pointer;
    font-family: inherit;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease,
      opacity 140ms ease;
  }

  .single-remind-chip {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .single-remind-chip:hover {
    border-color: var(--accent);
  }

  .single-remind-chip.is-overdue {
    background: rgba(255, 59, 48, 0.12);
    color: var(--danger, #ff3b30);
  }

  .single-remind-chip.is-overdue:hover {
    border-color: var(--danger, #ff3b30);
  }

  .single-remind-chip.is-done {
    background: var(--bg-chip);
    color: var(--text-muted);
  }

  .single-remind-add {
    background: transparent;
    color: var(--text-muted);
    opacity: 0.6;
  }

  .single-remind-add:hover,
  .single-remind-add:focus-visible {
    opacity: 1;
    background: var(--bg-chip);
    color: var(--accent);
  }

  /* Per-row remind chip / hover alarm button in list & group stickies */
  .row-meta {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
  }

  .row-recorded-chip {
    display: inline-flex;
    align-items: center;
    padding: 0 5px;
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-muted);
    font-size: 10px;
    line-height: 1.45;
    white-space: nowrap;
  }

  .row-remind-chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 0 6px 0 4px;
    border: 1px solid transparent;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.45;
    font-family: inherit;
    white-space: nowrap;
    cursor: pointer;
    transition: border-color 140ms ease;
  }

  .row-remind-chip:hover {
    border-color: var(--accent);
  }

  .row-remind-chip.is-overdue {
    background: rgba(255, 59, 48, 0.12);
    color: var(--danger, #ff3b30);
  }

  .row-remind-chip.is-done {
    background: var(--bg-chip);
    color: var(--text-muted);
  }

  .row-remind-add {
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    opacity: 0;
    transition: opacity 140ms ease, background-color 140ms ease, color 140ms ease;
  }

  .group-row:hover .row-remind-add,
  .row-remind-add:focus-visible,
  .row-remind-add.is-active {
    opacity: 1;
  }

  .row-remind-add:hover {
    background: var(--bg-chip);
    color: var(--accent);
  }

  .row-remind-editor {
    padding: 2px 0 6px 4px;
  }

  .remind-repeat-tag {
    font-size: 9.5px;
    font-weight: 600;
    opacity: 0.92;
  }

  .sticky-inline-calc-bar {
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }

  .sticky-inline-calc-bar.is-compose-calc {
    margin: 0 8px 4px;
  }

  .sticky-inline-calc-pill {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    max-width: 100%;
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-popover);
    color: var(--text-primary);
    font-size: 11px;
    line-height: 1.4;
    font-family: inherit;
    cursor: pointer;
    transition: border-color 140ms ease, background-color 140ms ease, color 140ms ease;
  }

  .sticky-inline-calc-pill:hover {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .sticky-calc-result {
    color: var(--accent);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .sticky-calc-hint {
    color: var(--text-muted);
    font-size: 10px;
  }

  .sticky-quick-parse-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    padding: 3px 7px;
    border-radius: 7px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    font-size: 10.5px;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .sticky-quick-parse-bar.is-compose-parse {
    margin: 4px 6px 2px;
  }

  .sticky-parse-label {
    color: var(--text-muted);
    font-size: 10px;
  }

  .sticky-parse-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    line-height: 1.38;
  }

  .sticky-parse-chip.is-accent {
    background: var(--accent-soft);
    border-color: transparent;
    color: var(--accent);
    font-weight: 500;
  }

  .sticky-parse-raw-btn {
    margin-left: auto;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: 10px;
    cursor: pointer;
    padding: 1px 4px;
    border-radius: 4px;
  }

  .sticky-parse-raw-btn:hover {
    color: var(--text-primary);
    background: var(--bg-card);
  }

  /* Group & Independent List Checklist Mode */
  .group-sticky-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .list-filter-strip {
    display: flex;
    align-items: center;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
    flex-shrink: 0;
    padding-bottom: 1px;
  }

  .list-filter-strip::-webkit-scrollbar {
    display: none;
  }

  .list-filter-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid transparent;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: var(--zm-font-meta, 11px);
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .list-filter-chip:hover {
    color: var(--text-primary);
  }

  .list-filter-chip.is-active {
    background: var(--bg-chip-active);
    border-color: var(--accent);
    color: var(--text-primary);
    font-weight: 500;
  }

  .group-quick-row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 30px;
    padding: 3px 8px 3px 6px;
    border: 1px solid var(--input-border-idle, transparent);
    border-radius: var(--radius-input);
    background: var(--input-bg-idle, transparent);
    flex-shrink: 0;
    transition: background-color 160ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 160ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-quick-row.is-picker-open {
    z-index: 30;
  }

  .group-quick-row:hover {
    background: var(--row-bg-hover, var(--bg-chip, rgba(15, 23, 42, 0.045)));
  }

  .group-quick-row:focus-within {
    background: var(--bg-input);
    border-color: var(--border-subtle);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .group-quick-row .group-quick-input {
    flex: 1;
    min-width: 0;
    width: auto;
    min-height: 0;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    box-shadow: none;
  }

  .group-quick-row .group-quick-input:hover,
  .group-quick-row .group-quick-input:focus {
    background: transparent;
    border-color: transparent;
    box-shadow: none;
  }

  .group-quick-input {
    width: 100%;
    min-height: 30px;
    border: 1px solid var(--input-border-idle, transparent);
    border-radius: var(--radius-input);
    background: var(--input-bg-idle, transparent);
    color: var(--text-primary);
    font-size: var(--zm-font-input, 13px);
    line-height: 1.35;
    padding: 4px 9px;
    outline: none;
    flex-shrink: 0;
    transition: background-color 160ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 160ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-quick-input:hover {
    background: var(--row-bg-hover, var(--bg-chip, rgba(15, 23, 42, 0.045)));
  }

  .group-quick-input:focus {
    background: var(--bg-input);
    border-color: var(--border-subtle);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .group-checklist {
    display: flex;
    flex-direction: column;
    gap: var(--row-gap, var(--zm-row-gap, 4px));
  }

  .group-row {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 7px;
    padding: var(--row-padding, var(--zm-row-pad-y, 7px) 8px);
    border-radius: var(--row-radius, 8px);
    background: var(--row-bg, transparent);
    border: 1px var(--row-border-style, solid) var(--row-border, transparent);
    box-shadow: var(--row-shadow, none);
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-row:hover {
    background: var(--row-bg-hover, var(--bg-chip, rgba(15, 23, 42, 0.045)));
  }

  .list-row-content {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .list-row-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
    opacity: 0.85;
  }

  .list-done-section {
    margin-top: 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .list-done-toggle {
    align-self: flex-start;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: var(--zm-font-meta, 11px);
    padding: 2px 3px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
  }

  .list-done-toggle:hover {
    color: var(--text-secondary);
  }

  .todo-card + :global(.todo-card::after) {
    content: '';
    position: absolute;
    top: 0;
    left: 8px;
    right: 8px;
    height: 1px;
    background: var(--row-divider, var(--border-subtle, rgba(15, 23, 42, 0.07)));
    pointer-events: none;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .todo-card + .todo-card:hover::after,
  .todo-card:hover + .todo-card::after,
  .todo-card + .todo-card:focus-within::after,
  .todo-card:focus-within + .todo-card::after {
    opacity: 0;
  }

  .group-row.is-done {
    opacity: 0.72;
  }

  .group-row-text {
    font-size: var(--zm-font-title, 13px);
    line-height: 1.4;
    color: var(--text-primary);
  }

  .sticky-inline-link {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }

  .sticky-inline-link:hover {
    opacity: 0.85;
  }

  @media (prefers-reduced-motion: reduce) {
    .sticky-card.is-compose-card,
    .compose-toolbar,
    .toolbar-actions,
    .mini-tool,
    .skin-opt,
    .bound-app-badge,
    .app-picker-unbind,
    .app-picker-item,
    .compose-swatch-btn,
    .compose-input-row,
    .list-filter-chip,
    .group-quick-row,
    .group-quick-input,
    .group-row,
    .single-remind-chip,
    .single-remind-add,
    .row-remind-chip,
    .row-remind-add,
    .sticky-inline-calc-pill,
    .todo-card + :global(.todo-card::after) {
      transition-duration: 0ms;
    }

    .compose-saved-pill {
      animation: none;
    }
  }
</style>
