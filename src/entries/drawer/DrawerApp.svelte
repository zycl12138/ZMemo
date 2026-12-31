<script lang="ts">
  import { flip } from 'svelte/animate';
  import { cubicOut } from 'svelte/easing';
  import { fade, slide } from 'svelte/transition';
  import SkinDecorations from '../../lib/components/SkinDecorations.svelte';
  import GroupPicker from '../../lib/components/GroupPicker.svelte';
  import SkinHeaderAccent from '../../lib/components/SkinHeaderAccent.svelte';
  import { ICONS } from '../../lib/components/icons';
  import {
    captureClipboardToNote,
    checkForUpdate,
    closeStickyWindow,
    createGroup,
    createNote,
    deleteGroup,
    deleteNote,
    detectInitialPlatform,
    drawerCollapse,
    drawerDragEnd,
    drawerDragMove,
    drawerDragStart,
    drawerExpand,
    drawerPrepareCollapse,
    drawerResizeEnd,
    drawerResizeMove,
    drawerResizeStart,
    drawerSetBackdropVibrancy,
    drawerSetDockSide,
    drawerSetPeek,
    drawerSetPinned,
    emitPetSignal,
    emitUpdateDraftProbe,
    emitUpdateDraftReply,
    exportNotesToFile,
    forceShowStickyWindow,
    getAppVersion,
    getDrawerState,
    getInWindowPetHost,
    getSettings,
    getSyncStatus,
    installUpdate,
    isTauriRuntime,
    listDeletedNotes,
    listGroups,
    listNotes,
    listStickyWindows,
    onClipboardCaptured,
    onDockProximity,
    onDrawerFocus,
    onDrawerFocusOverdue,
    onDrawerState,
    onInWindowPetHost,
    onNativeHover,
    onNotesChanged,
    onPetFocusChanged,
    onPetSignal,
    onSettingsChanged,
    onUpdateDraftProbe,
    onUpdateDraftReady,
    onUpdateDraftReply,
    onUpdateProgress,
    openStickyWindow,
    petOpenHub,
    petSetFocusMode,
    pinNoteToMenubar,
    restoreAllClickThrough,
    restoreNote,
    runAutoArchive,
    setNoteArchived,
    setStickyBoundApp,
    setStickyClickThrough,
    toggleNoteDone,
    transferInWindowPet,
    updateGroup,
    updateNote,
    updateSettings
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    ClipboardCaptureResultDto,
    DockProximityEvent,
    DockSide,
    DrawerResizeEdge,
    DrawerSizeDto,
    DrawerStateDto,
    GroupDto,
    InWindowPetHostDto,
    ListDensity,
    NativeHoverEvent,
    NoteDto,
    StickyWindowDto,
    SyncStatusDto,
    UnlistenFn,
    UpdateCheckResultDto,
    UpdateNoteInput,
    UpdateProgressEvent
  } from '../../lib/ipc/types';
  import { emitPet } from '../../lib/pet/bus';
  import PetCompanion from '../../lib/pet/PetCompanion.svelte';
  import {
    CREAMY_PUPPY_QUOTES,
    applyAppearanceAttributes,
    applySkinAttributes,
    playSkinSound,
    resolveSkinId
  } from '../../lib/skins';
  import { createLocalDayWatcher } from '../../lib/utils/dayClock';
  import {
    canExecuteClipboardPeekCollapse,
    resolveClipboardFeedbackPlan,
    type DrawerNavMode
  } from '../../lib/utils/archiveFilter';
  import { formatShortDateTime, groupNotesByCreatedDay, toLocalDayKey } from '../../lib/utils/format';
  import { detectInlineCalc } from '../../lib/utils/inlineCalc';
  import { buildNotePrivacyPatch, isNotePrivate, PRIVACY_MASK_TITLE } from '../../lib/utils/privacyMask';
  import type { CommandPaletteActionId } from '../../lib/utils/commandPalette';
  import { formatRemindRepeatLabel, parseQuickNoteInput } from '../../lib/utils/quickParse';
  import {
    getDirtyNoteFields,
    isNoteConflictError,
    resolveDraftRemindAt
  } from '../../lib/utils/notePatch';
  import {
    evaluateDrawerDraftSafety,
    formatUpdateDeferredMessage,
    isUpdateDeferredError,
    probeWindowsDraftSafety
  } from '../../lib/utils/updateGuard';
  import ArchiveView from './components/ArchiveView.svelte';
  import CommandPalette from './components/CommandPalette.svelte';
  import Onboarding, {
    type OnboardingStep,
    type SpotlightRect
  } from './components/Onboarding.svelte';
  import SettingsPopover from './components/SettingsPopover.svelte';
  import WhatsNewModal from './components/WhatsNewModal.svelte';
  import ReleaseNotesView from '../../lib/components/ReleaseNotesView.svelte';
  import {
    normalizeReleaseVersion,
    resolveWhatsNewToShow,
    type BundledReleaseNote
  } from '../../lib/utils/releaseNotes';
  import SkinGalleryPopover from './components/SkinGalleryPopover.svelte';
  import TodoItem, { type InlineEditSession } from './components/TodoItem.svelte';

  const GROUP_COLOR_PRESETS = [
    '#5AC8FA',
    '#FF7A90',
    '#FFCC00',
    '#34C759',
    '#AF82FF',
    '#FF9F43',
    '#2DD4BF',
    '#94A3B8'
  ] as const;

  const WEEKDAYS = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'] as const;
  const PEEK_CENTER_Y = 90;
  const PEEK_MIN_Y = 44;
  const PEEK_MAX_Y = 136;
  const EXPAND_ANIM_MS = 260;
  const COLLAPSE_ANIM_MS = 180;
  const REDUCED_MOTION_MS = 120;
  const STRIP_POP_MS = 120;

  function getTimeGreeting(hour: number): string {
    if (hour >= 5 && hour < 11) return '早上好';
    if (hour >= 11 && hour < 13) return '中午好';
    if (hour >= 13 && hour < 18) return '下午好';
    if (hour >= 18 && hour < 23) return '晚上好';
    return '夜深了';
  }

  function formatHeroDate(d: Date): string {
    const greeting = getTimeGreeting(d.getHours());
    return `${greeting} · ${d.getMonth() + 1}月${d.getDate()}日 ${WEEKDAYS[d.getDay()]}`;
  }

  function buildDropletPath(side: 'left' | 'right', rawCy: number): string {
    const cy = Math.max(PEEK_MIN_Y, Math.min(PEEK_MAX_Y, rawCy));
    const r = 12.2;
    const topY = Math.max(25, cy - 30);
    const botY = Math.min(155, cy + 30);
    // Smooth concave meniscus joining the 6px strip tangent to the ~250deg water drop bulb
    const joinAngle = 0.72; // radians (~41deg from horizontal toward the strip)
    const joinDx = r * Math.cos(joinAngle);
    const joinDy = r * Math.sin(joinAngle);

    if (side === 'right') {
      const cx = 16.2;
      const jx = cx + joinDx;
      const topJy = cy - joinDy;
      const botJy = cy + joinDy;
      const neckBotCtrl1Y = botY - (botY - botJy) * 0.56;
      const neckTopCtrl2Y = topY + (topJy - topY) * 0.56;
      return [
        'M 36 22',
        'L 36 158',
        'L 33 158',
        'Q 30 158 30 155',
        `L 30 ${botY.toFixed(1)}`,
        `C 30 ${neckBotCtrl1Y.toFixed(1)} 28.4 ${(botJy + 4.2).toFixed(1)} ${jx.toFixed(1)} ${botJy.toFixed(1)}`,
        `A ${r} ${r} 0 1 1 ${jx.toFixed(1)} ${topJy.toFixed(1)}`,
        `C 28.4 ${(topJy - 4.2).toFixed(1)} 30 ${neckTopCtrl2Y.toFixed(1)} 30 ${topY.toFixed(1)}`,
        'L 30 25',
        'Q 30 22 33 22',
        'Z'
      ].join(' ');
    }

    const cx = 19.8;
    const jx = cx - joinDx;
    const topJy = cy - joinDy;
    const botJy = cy + joinDy;
    const neckBotCtrl1Y = botY - (botY - botJy) * 0.56;
    const neckTopCtrl2Y = topY + (topJy - topY) * 0.56;
    return [
      'M 0 22',
      'L 0 158',
      'L 3 158',
      'Q 6 158 6 155',
      `L 6 ${botY.toFixed(1)}`,
      `C 6 ${neckBotCtrl1Y.toFixed(1)} 7.6 ${(botJy + 4.2).toFixed(1)} ${jx.toFixed(1)} ${botJy.toFixed(1)}`,
      `A ${r} ${r} 0 1 0 ${jx.toFixed(1)} ${topJy.toFixed(1)}`,
      `C 7.6 ${(topJy - 4.2).toFixed(1)} 6 ${neckTopCtrl2Y.toFixed(1)} 6 ${topY.toFixed(1)}`,
      'L 6 25',
      'Q 6 22 3 22',
      'Z'
    ].join(' ');
  }

  function prefersReducedMotion(): boolean {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  interface ToastState {
    id: number;
    message: string;
    undoLabel?: string;
    onUndo?: () => Promise<void>;
  }

  let drawerState = $state<DrawerStateDto>({
    collapsed: false,
    pinned: false,
    docked: true,
    dockSide: 'right',
    sleeping: false
  });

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
    petSize: 'auto',
    petOpacity: 100,
    petGhostOpacity: 42,
    petMischiefEnabled: true,
    petRoutineEnabled: true,
    petActivityLevel: 'balanced',
    petDesktopZoneMode: 'free',
    petStripWidthPct: 60,
    petStripAlign: 'center',
    petFocusMode: 'normal',
    petDoubleClickAction: 'ball',
    petRpgEnabled: true,
    petHookEnabled: false,
    petSystemMetricsEnabled: false,
    petEventFrequency: 'low',
    petSedentaryMinutes: 0,
    autoCheckUpdates: true,
    updateCheckIntervalMinutes: 10,
    autoInstallUpdates: false,
    updateMirrorMode: 'auto',
    updateMirrorUrl: '',
    launchAtLogin: false,
    drawerWidth: 348,
    drawerHeight: 580,
    drawerSizeLocked: false,
    drawerOpacity: 100,
    drawerRestoreOpacityOnHover: true,
    drawerAlwaysOnTop: true,
    drawerEdgeDockEnabled: true,
    drawerCollapseOnBlur: true,
    drawerCollapsedWidth: 6,
    fontSizePx: 13,
    listDensity: 'comfortable',
    defaultStickyOpacity: 100,
    reminderAutoDismissSeconds: 0,
    reminderPetAdvanceMinutes: 5,
    clipboardCaptureShortcut: 'Alt+Shift+V',
    clipboardCaptureMode: 'drawer'
  });

  let updateCheck = $state<UpdateCheckResultDto | null>(null);
  let settingsLoaded = $state(false);
  let checkingMenuUpdate = $state(false);
  let settingsInitialTab = $state<'general' | 'shortcuts' | 'appearance' | 'pet' | 'about'>('general');
  let commandPaletteOpen = $state(false);
  let activeNav = $state<DrawerNavMode>('list');
  let trashCount = $state(0);
  let openRowMenuNoteId = $state<string | null>(null);
  let previewOpacity = $state<number | null>(null);
  let previewFontSizePx = $state<number | null>(null);
  let previewListDensity = $state<ListDensity | null>(null);
  let updateModalOpen = $state(false);
  let modalInstallingUpdate = $state(false);
  let modalUpdateProgress = $state<UpdateProgressEvent | null>(null);
  const bundledReleaseNotes: readonly BundledReleaseNote[] =
    typeof __RELEASE_NOTES__ !== 'undefined' && Array.isArray(__RELEASE_NOTES__)
      ? __RELEASE_NOTES__
      : [];
  let whatsNewOpen = $state(false);
  let whatsNewIsPostUpdate = $state(false);
  let whatsNewDismissedThisSession = $state(false);

  let syncStatus = $state<SyncStatusDto>({
    enabled: false,
    provider: 'noop',
    deviceId: 'local',
    pendingCount: 0,
    lastSyncCursor: null
  });

  let groups = $state<GroupDto[]>([]);
  let notes = $state<NoteDto[]>([]);
  let selectedGroupId = $state<string | null>(null);
  // Per-entry group override for the quick input; auto-resets whenever the group tab changes
  let quickGroupOverride = $state<{ forTab: string | null; groupId: string | null } | null>(null);
  let quickGroupPickerOpen = $state(false);
  let activePopover = $state<
    'none' | 'more' | 'floating' | 'skins' | 'settings' | 'new-group' | 'edit-group'
  >(
    !isTauriRuntime() &&
      typeof window !== 'undefined' &&
      new URLSearchParams(window.location.search).get('openSettings') === '1'
      ? 'settings'
      : 'none'
  );
  let openStickies = $state<StickyWindowDto[]>([]);
  let floatingMenuEl = $state<HTMLDivElement | null>(null);
  let floatingBtnEl = $state<HTMLButtonElement | null>(null);
  let expandedNoteId = $state<string | null>(null);
  let inlineEditSession = $state<InlineEditSession | null>(null);
  let inlineEditSaving = $state(false);
  let activeInlineFlusher:
    | ((opts?: { force?: boolean; closeOnSuccess?: boolean }) => Promise<boolean>)
    | null = null;
  const expandedNoteDirty = $derived.by(() => {
    if (!expandedNoteId || !inlineEditSession || inlineEditSession.noteId !== expandedNoteId) {
      return false;
    }
    return (
      getDirtyNoteFields(
        {
          title: inlineEditSession.draftTitle,
          content: inlineEditSession.draftContent,
          groupId: inlineEditSession.draftGroupId || null,
          remindAt: resolveDraftRemindAt(
            inlineEditSession.draftRemind,
            inlineEditSession.snapshot.remindAt
          ),
          remindRepeat: inlineEditSession.draftRemindRepeat ?? null
        },
        inlineEditSession.snapshot
      ).length > 0
    );
  });

  function registerInlineFlusher(
    fn: (opts?: { force?: boolean; closeOnSuccess?: boolean }) => Promise<boolean>
  ): () => void {
    activeInlineFlusher = fn;
    return () => {
      if (activeInlineFlusher === fn) {
        activeInlineFlusher = null;
      }
    };
  }
  let doneCollapsed = $state(false);
  let quickInput = $state('');
  let quickParseBypassed = $state(false);
  let quickParseNow = $state(Date.now());
  let isComposingInput = $state(false);
  let newGroupName = $state('');
  let newGroupColor = $state<string>(GROUP_COLOR_PRESETS[0]);
  let editingGroupId = $state<string | null>(null);
  let editGroupName = $state('');
  let editGroupColor = $state<string>(GROUP_COLOR_PRESETS[0]);
  let editGroupInputEl = $state<HTMLInputElement | null>(null);
  let editGroupDeleteArmed = $state(false);
  let celebrating = $state(false);
  let quoteIndex = $state(0);
  let heroDateText = $state(formatHeroDate(new Date()));
  let nowTick = $state(Date.now());
  let isDroppingText = $state(false);
  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  let winBlurred = $state(false);
  let drawerHovered = $state(false);
  let inWindowPetHost = $state<InWindowPetHostDto>({
    hostLabel: 'drawer',
    hostKind: 'drawer',
    fromLabel: null,
    fromKind: null,
    reason: 'init',
    transferSeq: 0,
    availableTargets: [{ label: 'drawer', kind: 'drawer', title: '主列表' }]
  });
  let toast = $state<ToastState | null>(null);
  let archiveRefreshToken = $state(0);
  let cascadeAnimating = $state(false);
  let completingNoteId = $state<string | null>(null);

  // Onboarding state (5-step hands-on interactive coach)
  const ONBOARDING_EXAMPLE_TEXT = '喝杯水，试试 ZMemo';
  let onboardingStep = $state<OnboardingStep>(1);
  let onboardingAwaitingReopen = $state(false);
  let onboardingFeedback = $state<string | null>(null);
  let onboardingSessionNoteId = $state<string | null>(null);
  let onboardingSessionNoteIsSample = $state(false);
  let onboardingSampleInitialTitle = $state<string | null>(null);
  let onboardingSampleInitialContent = $state('');
  let onboardingExampleFilledText = $state<string | null>(null);
  let onboardingPracticeStickyId = $state<string | null>(null);
  let onboardingCompletedSteps = $state<Record<number, boolean>>({});
  let onboardingSpotlight = $state<SpotlightRect | null>(null);
  let onboardingPetCenterX = $state<number | null>(null);
  let shellWidth = $state(348);
  let shellHeight = $state(580);

  // Droplet peek & expand/collapse transition state
  let isPeeking = $state(false);
  // Blank the strip before the native window grows, so its last frame can't flash at the top-left
  let stripHidden = $state(false);
  let dropletY = $state(PEEK_CENTER_Y);
  let expandPhase = $state<'idle' | 'expanding' | 'collapsing'>('idle');
  let expandOriginY = $state(290);
  let expandRevealRadius = $state(720);
  let stripPopping = $state(false);

  // Magnetic edge-snap proximity & fusion state
  let dockProxSide = $state<DockSide | null>(null);
  let dockProxStrength = $state(0);
  let dockSnapped = $state(false);
  let isDraggingDrawer = $state(false);

  // Drawer edge/corner resize state
  const ALL_RESIZE_EDGES: readonly DrawerResizeEdge[] = [
    'n',
    's',
    'e',
    'w',
    'ne',
    'nw',
    'se',
    'sw'
  ];
  const DOCKED_RIGHT_EDGES: readonly DrawerResizeEdge[] = ['w', 'n', 's', 'nw', 'sw'];
  const DOCKED_LEFT_EDGES: readonly DrawerResizeEdge[] = ['e', 'n', 's', 'ne', 'se'];

  let isResizing = $state(false);
  let liveResizeSize = $state<DrawerSizeDto | null>(null);

  let shellEl = $state<HTMLDivElement | null>(null);
  let headerEl = $state<HTMLElement | null>(null);
  let collapseBtnEl = $state<HTMLButtonElement | null>(null);
  let quickComposeEl = $state<HTMLDivElement | null>(null);
  let quickInputEl = $state<HTMLInputElement | null>(null);
  let todoListEl = $state<HTMLElement | null>(null);
  let peekZoneEl = $state<HTMLButtonElement | null>(null);
  let moreMenuEl = $state<HTMLDivElement | null>(null);
  let moreBtnEl = $state<HTMLButtonElement | null>(null);

  let hoverTimer: ReturnType<typeof setTimeout> | null = null;
  let leaveTimer: ReturnType<typeof setTimeout> | null = null;
  let blurCollapseTimer: ReturnType<typeof setTimeout> | null = null;
  let clipboardPeekCollapseTimer: ReturnType<typeof setTimeout> | null = null;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let celebrateTimer: ReturnType<typeof setTimeout> | null = null;
  let cascadeTimer: ReturnType<typeof setTimeout> | null = null;
  let completingTimer: ReturnType<typeof setTimeout> | null = null;
  let expandAnimTimer: ReturnType<typeof setTimeout> | null = null;
  let collapseAnimTimer: ReturnType<typeof setTimeout> | null = null;
  let updateCheckTimer: ReturnType<typeof setTimeout> | null = null;
  let autoUpdateTimer: ReturnType<typeof setTimeout> | null = null;
  let deferredRetryTimer: ReturnType<typeof setTimeout> | null = null;
  let hasRunInitialUpdateCheck = false;
  let updateCheckInFlight = false;
  let autoInstallProbing = false;
  let autoInstallingUpdate = false;
  let autoInstallAttemptedVersion: string | null = null;
  let autoInstallCancelledVersion: string | null = null;
  let appVersion = $state(
    typeof __APP_VERSION__ !== 'undefined' && __APP_VERSION__ ? __APP_VERSION__ : '0.1.0'
  );
  let deferredAutoUpdateVersion = $state<string | null>(null);
  let updateProbeSeq = 0;
  let wasDrawerUnsafeForDeferred = false;
  let promptedUpdateVersion: string | null = null;
  let stripPopTimer: ReturnType<typeof setTimeout> | null = null;
  let onboardingAdvanceTimer: ReturnType<typeof setTimeout> | null = null;
  let onboardingMeasureTimer: ReturnType<typeof setTimeout> | null = null;
  let dockSnapTimer: ReturnType<typeof setTimeout> | null = null;
  let spotlightRaf: number | null = null;
  let onboardingMeasureRaf: number | null = null;
  let dropletRaf: number | null = null;
  let dragRaf: number | null = null;
  let resizeRaf: number | null = null;
  let activeResizePointerId = -1;
  let activeResizeTarget: HTMLElement | null = null;
  let resizeStartPromise: Promise<void> | null = null;
  let resizeMoveInFlight = false;
  let resizeMoveQueued = false;
  let lastBackdropVibrancy: boolean | null = null;
  let dragPointerDown = false;
  let activeDragPointerId = -1;
  let dragDownClientX = 0;
  let dragDownClientY = 0;
  let dragGraceUntil = 0;
  let pendingDropletY = PEEK_CENTER_Y;
  let toastSeq = 0;
  let wasCollapsed = false;
  let prevOnboardingDone = true;
  let expandingFromFrontend = false;
  let collapsingFromFrontend = false;
  let nativeHoverInside = false;
  let nativeHoverInitialized = false;
  let stripDomHovered = false;
  let stripExpandSeq = 0;
  let stripPeekEnteredAt = 0;
  let lastTypingSignalAt = 0;
  let lastEmittedOverdueCount = -1;
  let submittingQuickNote = false;
  let compositionEndedAt = 0;
  let lastSettingsErrorAt = 0;

  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';
  const resolvedSkin = $derived(resolveSkinId(settings.skinId, settings.resolvedPlatform));
  const onboardingActive = $derived(!settings.onboardingDone);
  const isInWindowPetEnabled = $derived(
    settings.petMode !== 'desktop' && settings.petId !== 'none'
  );
  const isDrawerPetHost = $derived(
    settingsLoaded && isInWindowPetEnabled && inWindowPetHost.hostLabel === 'drawer'
  );
  const isPetStealthMode = $derived(
    settings.petId !== 'none' &&
      (settings.petFocusMode === 'ghost' || settings.petFocusMode === 'hidden')
  );
  const showSummonPetBtn = $derived(
    settingsLoaded &&
      isInWindowPetEnabled &&
      !isDrawerPetHost &&
      !isPetStealthMode &&
      inWindowPetHost.availableTargets.length > 0
  );
  const hideSkinMascot = $derived(settings.petId !== 'none');
  const isSleeping = $derived(
    (drawerState.sleeping && !stripPopping && !isPeeking) ||
      docHidden ||
      (!drawerState.collapsed &&
        winBlurred &&
        !drawerHovered &&
        !dockSnapped &&
        dockProxStrength <= 0 &&
        !isDraggingDrawer &&
        !isResizing)
  );
  const skinOpen = $derived(activePopover === 'skins');
  const baseDrawerOpacity = $derived(
    Math.min(100, Math.max(35, Math.round(previewOpacity ?? settings.drawerOpacity ?? 100)))
  );
  const restoreOnHover = $derived(settings.drawerRestoreOpacityOnHover !== false);
  const effectiveDrawerOpacity = $derived.by(() => {
    if (drawerState.collapsed || skinOpen || isResizing) return 100;
    if (previewOpacity !== null) return baseDrawerOpacity;
    if (restoreOnHover && drawerHovered) return 100;
    return baseDrawerOpacity;
  });
  const collapsedStripWidth = $derived(settings.drawerCollapsedWidth === 10 ? 10 : 6);
  const activeResizeEdges = $derived.by((): readonly DrawerResizeEdge[] => {
    if (drawerState.collapsed || settings.drawerSizeLocked || runtimeKind !== 'tauri') {
      return [];
    }
    if (!drawerState.docked) return ALL_RESIZE_EDGES;
    return drawerState.dockSide === 'right' ? DOCKED_RIGHT_EDGES : DOCKED_LEFT_EDGES;
  });
  const hasEastResize = $derived(activeResizeEdges.includes('e'));
  const groupMap = $derived(new Map(groups.map((g) => [g.id, g])));
  const quickGroupId = $derived.by(() => {
    if (!quickGroupOverride || quickGroupOverride.forTab !== selectedGroupId) {
      return selectedGroupId;
    }
    const picked = quickGroupOverride.groupId;
    return picked === null || groupMap.has(picked) ? picked : selectedGroupId;
  });
  const dropletPath = $derived(buildDropletPath(drawerState.dockSide, dropletY));
  const dropletCenterX = $derived(drawerState.dockSide === 'right' ? 16.2 : 19.8);
  const dropletClampedY = $derived(Math.max(PEEK_MIN_Y, Math.min(PEEK_MAX_Y, dropletY)));

  const filteredNotes = $derived(
    selectedGroupId === null
      ? notes
      : notes.filter((n) => n.groupId === selectedGroupId)
  );

  const activeNotes = $derived.by(() =>
    filteredNotes
      .filter((n) => !n.isDone && !n.isArchived)
      .sort((a, b) => {
        if (a.isPinned !== b.isPinned) return a.isPinned ? -1 : 1;
        if (a.sortOrder !== b.sortOrder) return b.sortOrder - a.sortOrder;
        return b.createdAt - a.createdAt;
      })
  );

  const doneNotes = $derived.by(() =>
    filteredNotes
      .filter((n) => n.isDone && !n.isArchived)
      .sort((a, b) => (b.doneAt ?? b.updatedAt) - (a.doneAt ?? a.updatedAt))
  );

  const ACTIVE_PAGE_SIZE = 30;
  const DONE_PAGE_SIZE = 15;
  let activeRenderLimit = $state(ACTIVE_PAGE_SIZE);
  let doneRenderLimit = $state(DONE_PAGE_SIZE);

  const pinnedActiveNotes = $derived(activeNotes.filter((n) => n.isPinned));
  const unpinnedActiveNotes = $derived(activeNotes.filter((n) => !n.isPinned));
  const activeDayTotalCounts = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const note of unpinnedActiveNotes) {
      const k = toLocalDayKey(note.createdAt);
      counts.set(k, (counts.get(k) ?? 0) + 1);
    }
    return counts;
  });
  const visibleUnpinnedActiveNotes = $derived(
    unpinnedActiveNotes.length <= activeRenderLimit
      ? unpinnedActiveNotes
      : unpinnedActiveNotes.slice(0, activeRenderLimit)
  );
  const remainingActiveCount = $derived(
    Math.max(0, unpinnedActiveNotes.length - visibleUnpinnedActiveNotes.length)
  );
  const activeDayGroups = $derived(groupNotesByCreatedDay(visibleUnpinnedActiveNotes, nowTick));

  const doneDayTotalCounts = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const note of doneNotes) {
      const k = toLocalDayKey(note.createdAt);
      counts.set(k, (counts.get(k) ?? 0) + 1);
    }
    return counts;
  });
  const visibleDoneNotes = $derived(
    doneNotes.length <= doneRenderLimit ? doneNotes : doneNotes.slice(0, doneRenderLimit)
  );
  const remainingDoneCount = $derived(Math.max(0, doneNotes.length - visibleDoneNotes.length));
  const doneDayGroups = $derived(groupNotesByCreatedDay(visibleDoneNotes, nowTick));

  $effect(() => {
    void selectedGroupId;
    activeRenderLimit = ACTIVE_PAGE_SIZE;
    doneRenderLimit = DONE_PAGE_SIZE;
  });

  // Programmatic note expansion (e.g. from reminder card) auto-extends slice so target is always mounted
  $effect(() => {
    const targetId = expandedNoteId;
    if (!targetId) return;
    const activeIdx = unpinnedActiveNotes.findIndex((n) => n.id === targetId);
    if (activeIdx >= activeRenderLimit) {
      activeRenderLimit = activeIdx + 10;
      return;
    }
    const doneIdx = doneNotes.findIndex((n) => n.id === targetId);
    if (doneIdx >= doneRenderLimit) {
      doneRenderLimit = doneIdx + 10;
    }
  });

  function maybeLoadMoreTodoList(): void {
    if (!todoListEl) return;
    const nearBottom =
      todoListEl.scrollTop + todoListEl.clientHeight >= todoListEl.scrollHeight - 140;
    if (!nearBottom) return;
    if (remainingActiveCount > 0) {
      activeRenderLimit += ACTIVE_PAGE_SIZE;
    } else if (!doneCollapsed && remainingDoneCount > 0) {
      doneRenderLimit += DONE_PAGE_SIZE;
    }
  }
  const clickThroughStickies = $derived(openStickies.filter((s) => s.clickThrough));
  const isDesktopPetGhost = $derived(
    settings.petMode === 'desktop' &&
      settings.petId !== 'none' &&
      settings.petFocusMode === 'ghost'
  );
  const clickThroughCount = $derived(clickThroughStickies.length + (isDesktopPetGhost ? 1 : 0));
  const showFloatingManagerBtn = $derived(openStickies.length > 0 || isDesktopPetGhost);

  function stickyDisplayLabel(s: StickyWindowDto): { kind: string; title: string } {
    if (s.targetType === 'compose') {
      return { kind: '输入框', title: '桌面极速输入框' };
    }
    if (s.targetType === 'list') {
      return { kind: '列表', title: '独立待办清单' };
    }
    if (s.targetType === 'group') {
      const grp = groupMap.get(s.targetId);
      return { kind: '分组', title: grp ? grp.name : '分组便签' };
    }
    const matched = notes.find((n) => n.id === s.targetId);
    if (matched && isNotePrivate(matched)) {
      return { kind: '便签', title: `🔒 ${PRIVACY_MASK_TITLE}` };
    }
    return { kind: '便签', title: matched?.title || '单条便签' };
  }

  const totalUnarchivedCount = $derived(notes.filter((n) => !n.isArchived).length);
  const totalDoneCount = $derived(notes.filter((n) => !n.isArchived && n.isDone).length);
  const totalActiveCount = $derived(totalUnarchivedCount - totalDoneCount);
  const dropletBadgeText = $derived(totalActiveCount > 99 ? '99+' : String(totalActiveCount));
  const heroActiveCount = $derived(activeNav !== 'list' ? totalActiveCount : activeNotes.length);
  const heroDoneCount = $derived(activeNav !== 'list' ? totalDoneCount : doneNotes.length);
  const currentQuote = $derived(CREAMY_PUPPY_QUOTES[quoteIndex % CREAMY_PUPPY_QUOTES.length]);
  const hasFooterQuote = $derived(
    resolvedSkin === 'creamy-puppy' || resolvedSkin === 'cyber-neon'
  );
  const displayedAppVersion = $derived(updateCheck?.currentVersion || appVersion);

  function handleCloseWhatsNew(): void {
    whatsNewOpen = false;
    whatsNewDismissedThisSession = true;
    const targetVer = normalizeReleaseVersion(displayedAppVersion);
    if (targetVer && normalizeReleaseVersion(settings.lastSeenVersion) !== targetVer) {
      settings = { ...settings, lastSeenVersion: targetVer };
      void handleUpdateSettings({ lastSeenVersion: targetVer });
    }
  }

  $effect(() => {
    if (
      !settingsLoaded ||
      whatsNewOpen ||
      whatsNewDismissedThisSession ||
      updateModalOpen ||
      activePopover !== 'none'
    ) {
      return;
    }
    const candidate = resolveWhatsNewToShow({
      currentVersion: displayedAppVersion,
      lastSeenVersion: settings.lastSeenVersion,
      onboardingDone: settings.onboardingDone,
      collapsed: drawerState.collapsed,
      bundledNotes: bundledReleaseNotes
    });
    if (candidate) {
      whatsNewIsPostUpdate = true;
      whatsNewOpen = true;
    }
  });
  const hasFooterContent = $derived(
    hasFooterQuote || runtimeKind === 'browser' || Boolean(displayedAppVersion)
  );

  const onboardingSessionNote = $derived.by(() => {
    if (!onboardingSessionNoteId) return null;
    return notes.find((n) => n.id === onboardingSessionNoteId && !n.isArchived) ?? null;
  });

  // Only an unedited sample note (example button or generated practice) is eligible for auto-cleanup.
  const onboardingSampleNote = $derived.by(() => {
    if (!onboardingSessionNoteIsSample || !onboardingSessionNote) return null;
    if (
      onboardingSampleInitialTitle !== null &&
      (onboardingSessionNote.title !== onboardingSampleInitialTitle ||
        onboardingSessionNote.content !== onboardingSampleInitialContent)
    ) {
      return null;
    }
    return onboardingSessionNote;
  });

  const onboardingUserSessionNote = $derived.by(() => {
    if (!onboardingSessionNote || onboardingSampleNote !== null) return null;
    return onboardingSessionNote;
  });

  // Steps 2 & 3 NEVER fall back to existing real user notes — only the session note is targeted.
  const onboardingStep2TargetNote = $derived.by(() => {
    if (!onboardingActive || onboardingStep !== 2) return null;
    return onboardingSessionNote;
  });

  const onboardingStep2AlreadyDone = $derived(
    onboardingStep === 2 && Boolean(onboardingStep2TargetNote?.isDone)
  );

  const onboardingStep3TargetNote = $derived.by(() => {
    if (!onboardingActive || onboardingStep !== 3) return null;
    return onboardingSessionNote;
  });

  const onboardingHasTargetNote = $derived.by(() => {
    if (onboardingStep === 2) return onboardingStep2TargetNote !== null;
    if (onboardingStep === 3) return onboardingStep3TargetNote !== null;
    return true;
  });

  const onboardingCanGoNext = $derived.by(() => {
    if (onboardingStep >= 5) return false;
    if (onboardingStep === 2 && onboardingStep2AlreadyDone) return true;
    return Boolean(onboardingCompletedSteps[onboardingStep]);
  });

  function getTodoOnboardingMode(noteId: string): 'none' | 'checkbox' | 'tearoff' {
    if (!onboardingActive || onboardingFeedback !== null) return 'none';
    if (onboardingStep === 2 && onboardingStep2TargetNote?.id === noteId) {
      return 'checkbox';
    }
    if (onboardingStep === 3 && onboardingStep3TargetNote?.id === noteId) {
      return 'tearoff';
    }
    return 'none';
  }

  function motionDuration(ms: number): number {
    return prefersReducedMotion() || isSleeping ? 0 : ms;
  }

  function triggerExpandCascade(): void {
    if (prefersReducedMotion() || isSleeping) return;
    cascadeAnimating = true;
    if (cascadeTimer) clearTimeout(cascadeTimer);
    cascadeTimer = setTimeout(() => {
      cascadeAnimating = false;
      cascadeTimer = null;
    }, 300);
  }

  function triggerStripPop(): void {
    if (prefersReducedMotion()) return;
    stripPopping = true;
    if (stripPopTimer) clearTimeout(stripPopTimer);
    stripPopTimer = setTimeout(() => {
      stripPopping = false;
      stripPopTimer = null;
    }, STRIP_POP_MS);
  }

  function checkAndEmitOverdue(): void {
    const now = Date.now();
    const overdueCount = notes.filter(
      (n) => !n.isArchived && !n.isDone && n.remindAt !== null && n.remindAt < now
    ).length;
    emitPet({ type: 'overdue', count: overdueCount });
    if (overdueCount !== lastEmittedOverdueCount) {
      lastEmittedOverdueCount = overdueCount;
      void emitPetSignal('overdue', overdueCount).catch(() => {});
    }
  }

  function clearOnboardingTimers(): void {
    if (onboardingAdvanceTimer) {
      clearTimeout(onboardingAdvanceTimer);
      onboardingAdvanceTimer = null;
    }
    if (onboardingMeasureTimer) {
      clearTimeout(onboardingMeasureTimer);
      onboardingMeasureTimer = null;
    }
    if (onboardingMeasureRaf !== null) {
      cancelAnimationFrame(onboardingMeasureRaf);
      onboardingMeasureRaf = null;
    }
  }

  function formatErrorMessage(err: unknown, fallback: string): string {
    if (err instanceof Error && err.message.trim()) return err.message.trim();
    if (typeof err === 'string' && err.trim()) return err.trim();
    return fallback;
  }

  function measureOnboardingSpotlight(): void {
    if (!onboardingActive || drawerState.collapsed || !shellEl) {
      onboardingSpotlight = null;
      return;
    }
    const shellRect = shellEl.getBoundingClientRect();
    shellWidth = Math.round(shellRect.width);
    shellHeight = Math.round(shellRect.height);

    const makeRect = (
      el: HTMLElement | null,
      padX: number,
      padY: number,
      radius: number,
      pointerEl?: HTMLElement | null
    ): SpotlightRect | null => {
      if (!el) return null;
      const r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return null;
      const left = Math.round(r.left - shellRect.left - padX);
      const top = Math.round(r.top - shellRect.top - padY);
      const width = Math.round(r.width + padX * 2);
      const height = Math.round(r.height + padY * 2);
      let pointerX = left + width / 2;
      if (pointerEl) {
        const pr = pointerEl.getBoundingClientRect();
        if (pr.width > 0) {
          pointerX = Math.round(pr.left + pr.width / 2 - shellRect.left);
        }
      }
      return { left, top, width, height, radius, pointerX };
    };

    if (onboardingStep === 1) {
      onboardingSpotlight = makeRect(quickComposeEl, 3, 3, 11, quickInputEl);
      return;
    }

    if (onboardingStep === 2) {
      const targetId = onboardingStep2TargetNote?.id;
      if (!targetId || !todoListEl) {
        onboardingSpotlight = null;
        return;
      }
      const rowEl = todoListEl.querySelector<HTMLElement>(
        `.todo-row[data-note-id="${CSS.escape(targetId)}"]`
      );
      if (!rowEl) {
        onboardingSpotlight = null;
        return;
      }
      const checkEl = rowEl.querySelector<HTMLElement>('[data-onboarding-checkbox="true"]');
      onboardingSpotlight = makeRect(rowEl, 5, 4, 10, checkEl ?? rowEl);
      return;
    }

    if (onboardingStep === 3) {
      const targetId = onboardingStep3TargetNote?.id;
      if (!targetId || !todoListEl) {
        onboardingSpotlight = null;
        return;
      }
      const rowEl = todoListEl.querySelector<HTMLElement>(
        `.todo-row[data-note-id="${CSS.escape(targetId)}"]`
      );
      if (!rowEl) {
        onboardingSpotlight = null;
        return;
      }
      const tearoffEl = rowEl.querySelector<HTMLElement>('[data-onboarding-tearoff="true"]');
      onboardingSpotlight = makeRect(rowEl, 5, 4, 10, tearoffEl ?? rowEl);
      return;
    }

    if (onboardingStep === 4) {
      onboardingSpotlight = makeRect(collapseBtnEl, 5, 5, 9, collapseBtnEl);
      return;
    }

    const petBtn = shellEl.querySelector<HTMLElement>('.pet-host-layer button');
    if (petBtn) {
      const pr = petBtn.getBoundingClientRect();
      onboardingPetCenterX = pr.width > 0 ? pr.left + pr.width / 2 - shellRect.left : null;
    } else {
      onboardingPetCenterX = null;
    }

    onboardingSpotlight = makeRect(moreBtnEl, 5, 5, 9, moreBtnEl);
  }

  function scheduleOnboardingMeasure(scrollIntoView = false): void {
    if (!onboardingActive || drawerState.collapsed) {
      onboardingSpotlight = null;
      return;
    }
    if (onboardingMeasureRaf !== null) {
      cancelAnimationFrame(onboardingMeasureRaf);
    }
    onboardingMeasureRaf = requestAnimationFrame(() => {
      onboardingMeasureRaf = null;
      if (scrollIntoView && todoListEl) {
        const targetId =
          onboardingStep === 2
            ? onboardingStep2TargetNote?.id
            : onboardingStep === 3
              ? onboardingStep3TargetNote?.id
              : null;
        if (targetId) {
          const rowEl = todoListEl.querySelector<HTMLElement>(
            `.todo-row[data-note-id="${CSS.escape(targetId)}"]`
          );
          rowEl?.scrollIntoView({ block: 'nearest' });
        }
      }
      measureOnboardingSpotlight();
    });
  }

  function completeOnboardingStep(
    stepNum: OnboardingStep,
    message: string,
    nextStep: OnboardingStep,
    delayMs = 600
  ): void {
    clearOnboardingTimers();
    onboardingCompletedSteps = { ...onboardingCompletedSteps, [stepNum]: true };
    onboardingFeedback = message;
    const petStep: 1 | 2 | 3 = stepNum <= 2 ? 2 : 3;
    emitPet({ type: 'onboarding', step: petStep });
    onboardingAdvanceTimer = setTimeout(() => {
      onboardingAdvanceTimer = null;
      onboardingFeedback = null;
      if (onboardingActive && onboardingStep === stepNum) {
        onboardingStep = nextStep;
      }
    }, delayMs);
  }

  function clearAppearancePreview(): void {
    previewOpacity = null;
    previewFontSizePx = null;
    previewListDensity = null;
  }

  function getEffectiveDrawerDimensions(): { width: number; height: number } {
    const fallbackW = Math.max(300, settings.drawerWidth ?? 348);
    const fallbackH = Math.max(400, settings.drawerHeight ?? 580);
    if (typeof window === 'undefined') {
      return { width: fallbackW, height: fallbackH };
    }
    const winW = window.innerWidth > 100 ? window.innerWidth : fallbackW;
    const winH = window.innerHeight > 200 ? window.innerHeight : fallbackH;
    return {
      width: Math.max(300, winW),
      height: Math.max(400, winH)
    };
  }

  function computeRevealRadius(originY: number, width: number, height: number): number {
    const maxDy = Math.max(originY, Math.abs(height - originY), height * 0.5);
    return Math.ceil(Math.hypot(width, maxDy)) + 24;
  }

  // Sync skin, dock-side, and zero-CPU sleep attributes onto <html>
  $effect(() => {
    if (typeof document === 'undefined') return;
    applySkinAttributes(document.documentElement, {
      skinId: resolvedSkin,
      dockSide: drawerState.dockSide,
      sleeping: isSleeping,
      runtime: runtimeKind,
      platform: settings.resolvedPlatform
    });
    if (isSleeping) {
      if (spotlightRaf !== null) {
        cancelAnimationFrame(spotlightRaf);
        spotlightRaf = null;
      }
      if (dropletRaf !== null) {
        cancelAnimationFrame(dropletRaf);
        dropletRaf = null;
      }
    }
  });

  // Sync global font scale & list density onto <html> (supports live slider preview)
  $effect(() => {
    applyAppearanceAttributes({
      fontSizePx: previewFontSizePx ?? settings.fontSizePx,
      listDensity: previewListDensity ?? settings.listDensity
    });
  });

  // Clear live appearance preview whenever Settings popover closes
  $effect(() => {
    if (activePopover !== 'settings') {
      clearAppearancePreview();
    }
  });

  // Synchronize native OS vibrancy with drawer opacity (deduplicated: 0 redundant IPC calls)
  $effect(() => {
    if (runtimeKind !== 'tauri' || !settingsLoaded || drawerState.collapsed) return;
    const wantVibrancy = effectiveDrawerOpacity >= 100;
    if (wantVibrancy === lastBackdropVibrancy) return;
    lastBackdropVibrancy = wantVibrancy;
    void drawerSetBackdropVibrancy(wantVibrancy).catch(() => {
      lastBackdropVibrancy = null;
    });
  });

  // Schedule at most one one-shot timer for the earliest upcoming active reminder so overdue badges
  // turn red live with 0 timers when no future reminders exist.
  $effect(() => {
    const baseNow = nowTick;
    let earliest: number | null = null;
    for (const n of notes) {
      if (n.isArchived || n.isDone || n.remindAt === null) continue;
      if (n.remindAt >= baseNow && (earliest === null || n.remindAt < earliest)) {
        earliest = n.remindAt;
      }
    }
    if (earliest === null) return;
    const delayMs = Math.min(86_400_000, Math.max(50, earliest - Date.now() + 250));
    const timer = setTimeout(() => {
      nowTick = Date.now();
      if (!drawerState.collapsed) {
        checkAndEmitOverdue();
      }
    }, delayMs);
    return () => {
      clearTimeout(timer);
    };
  });

  // Abort active resize cleanly if drawer locks or collapses mid-drag
  $effect(() => {
    if ((drawerState.collapsed || settings.drawerSizeLocked) && isResizing) {
      void finishResize();
    }
  });

  // React to settings.onboardingDone changes (fresh install or Settings "重新查看入门指引")
  $effect(() => {
    const doneNow = settings.onboardingDone;
    if (prevOnboardingDone && !doneNow) {
      clearOnboardingTimers();
      onboardingStep = 1;
      onboardingAwaitingReopen = false;
      onboardingFeedback = null;
      onboardingSessionNoteId = null;
      onboardingSessionNoteIsSample = false;
      onboardingSampleInitialTitle = null;
      onboardingSampleInitialContent = '';
      onboardingExampleFilledText = null;
      onboardingPracticeStickyId = null;
      onboardingCompletedSteps = {};
      activePopover = 'none';
      activeNav = 'list';
      openRowMenuNoteId = null;
      selectedGroupId = null;
      expandedNoteId = null;
      inlineEditSession = null;
      emitPet({ type: 'onboarding', step: 1 });
    } else if (!prevOnboardingDone && doneNow) {
      clearOnboardingTimers();
      onboardingAwaitingReopen = false;
      onboardingFeedback = null;
      onboardingSpotlight = null;
    }
    prevOnboardingDone = doneNow;
  });

  // Keep onboarding spotlight & target visibility aligned across steps, skins, and layout changes
  $effect(() => {
    if (!onboardingActive || drawerState.collapsed || !shellEl) {
      onboardingSpotlight = null;
      return;
    }
    // Reactive dependencies for re-measuring on skin / dock / list / step changes
    const stepNow = onboardingStep;
    const _skinDep = resolvedSkin;
    const _dockDep = drawerState.dockSide;
    const _target2 = onboardingStep2TargetNote?.id ?? '';
    const _target3 = onboardingStep3TargetNote?.id ?? '';
    const _activeLen = activeNotes.length;
    const _doneLen = doneNotes.length;
    const _doneCollapsed = doneCollapsed;
    void [_skinDep, _dockDep, _target2, _target3, _activeLen, _doneLen, _doneCollapsed];

    if (activeNav !== 'list') {
      activeNav = 'list';
    }
    if (openRowMenuNoteId !== null) {
      openRowMenuNoteId = null;
    }
    if (stepNow < 5 && activePopover !== 'none') {
      activePopover = 'none';
    }
    if (expandedNoteId !== null) {
      expandedNoteId = null;
      inlineEditSession = null;
    }
    if (
      ((stepNow === 2 && onboardingStep2TargetNote?.isDone) ||
        (stepNow === 3 && onboardingStep3TargetNote?.isDone)) &&
      doneCollapsed
    ) {
      doneCollapsed = false;
    }

    scheduleOnboardingMeasure(true);
    if (onboardingMeasureTimer) clearTimeout(onboardingMeasureTimer);
    onboardingMeasureTimer = setTimeout(() => {
      onboardingMeasureTimer = null;
      scheduleOnboardingMeasure(true);
    }, 240);

    if (stepNow === 1) {
      queueMicrotask(() => quickInputEl?.focus());
    }

    const ro =
      typeof ResizeObserver !== 'undefined'
        ? new ResizeObserver(() => {
            scheduleOnboardingMeasure(false);
          })
        : null;
    ro?.observe(shellEl);
    return () => {
      ro?.disconnect();
    };
  });

  // Handle expand/collapse transitions (droplet reveal, cascade, pet events, onboarding step 4)
  $effect(() => {
    const collapsedNow = drawerState.collapsed;
    if (wasCollapsed && !collapsedNow) {
      const dims = getEffectiveDrawerDimensions();
      const targetW = Math.max(dims.width, settings.drawerWidth ?? 348);
      const targetH = Math.max(dims.height, settings.drawerHeight ?? 580);
      if (!expandingFromFrontend) {
        expandOriginY = Math.round(targetH * 0.5);
      }
      expandRevealRadius = computeRevealRadius(expandOriginY, targetW, targetH);
      expandingFromFrontend = false;
      isPeeking = false;
      stripPopping = false;
      winBlurred = false;

      quoteIndex = (quoteIndex + 1) % CREAMY_PUPPY_QUOTES.length;
      heroDateText = formatHeroDate(new Date());

      if (onboardingActive && onboardingStep === 4 && onboardingAwaitingReopen) {
        onboardingAwaitingReopen = false;
        completeOnboardingStep(4, '叫出来啦！平时不用就这样藏在边上', 5, 700);
      }

      const animMs = prefersReducedMotion() ? REDUCED_MOTION_MS : EXPAND_ANIM_MS;
      expandPhase = 'expanding';
      if (expandAnimTimer) clearTimeout(expandAnimTimer);
      expandAnimTimer = setTimeout(() => {
        expandPhase = 'idle';
        expandAnimTimer = null;
        triggerExpandCascade();
        emitPet({ type: 'drawer-opened' });
        checkAndEmitOverdue();
        if (onboardingActive) {
          scheduleOnboardingMeasure(false);
        }
      }, animMs);

      if (activeNav === 'list' && activePopover === 'none' && !onboardingActive) {
        queueMicrotask(() => quickInputEl?.focus());
      }
    } else if (!wasCollapsed && collapsedNow) {
      cancelClipboardPeekCollapse();
      openRowMenuNoteId = null;
      if (expandAnimTimer) {
        clearTimeout(expandAnimTimer);
        expandAnimTimer = null;
      }
      if (leaveTimer) {
        clearTimeout(leaveTimer);
        leaveTimer = null;
      }
      if (onboardingActive && onboardingStep === 4) {
        onboardingAwaitingReopen = true;
      }
      expandPhase = 'idle';
      isPeeking = false;
      if (!collapsingFromFrontend) {
        triggerStripPop();
      }
    }
    wasCollapsed = collapsedNow;
  });

  async function refreshData(): Promise<void> {
    const [nextGroups, nextNotes, nextSync, allStickies, nextTrashCount] = await Promise.all([
      listGroups(),
      listNotes({ includeArchived: false }),
      getSyncStatus(),
      listStickyWindows().catch(() => [] as StickyWindowDto[]),
      listDeletedNotes()
        .then((items) => items.length)
        .catch(() => trashCount)
    ]);
    groups = nextGroups;
    notes = nextNotes;
    syncStatus = nextSync;
    openStickies = allStickies.filter((s) => s.isOpen);
    trashCount = nextTrashCount;
    // If a sample note's title or content was edited (e.g. inside an open sticky window),
    // immediately promote it to a user-owned note so onboarding never deletes it or closes its sticky.
    if (onboardingSessionNoteIsSample && onboardingSessionNoteId) {
      const liveSample = nextNotes.find((n) => n.id === onboardingSessionNoteId);
      if (
        liveSample &&
        onboardingSampleInitialTitle !== null &&
        (liveSample.title !== onboardingSampleInitialTitle ||
          liveSample.content !== onboardingSampleInitialContent)
      ) {
        onboardingSessionNoteIsSample = false;
        onboardingPracticeStickyId = null;
      }
    }
    if (selectedGroupId && !nextGroups.some((g) => g.id === selectedGroupId)) {
      selectedGroupId = null;
    }
    if (expandedNoteId && !nextNotes.some((n) => n.id === expandedNoteId)) {
      expandedNoteId = null;
      inlineEditSession = null;
      inlineEditSaving = false;
    }
    if (openRowMenuNoteId && !nextNotes.some((n) => n.id === openRowMenuNoteId)) {
      openRowMenuNoteId = null;
    }
    archiveRefreshToken += 1;
    if (!drawerState.collapsed) {
      checkAndEmitOverdue();
    }
  }

  // Bootstrap state & Tauri event subscriptions
  $effect(() => {
    let active = true;
    const unlisteners: UnlistenFn[] = [];

    const handleVisibility = (): void => {
      docHidden = document.hidden;
      if (!document.hidden) {
        nowTick = Date.now();
        if (!drawerState.collapsed) {
          heroDateText = formatHeroDate(new Date());
        }
      }
    };
    const handleDrawerFocusLost = (): void => {
      winBlurred = true;
      if (isDraggingDrawer) {
        void finishHeaderDrag();
      }
      if (isPeeking && !nativeHoverInside) {
        leaveStripPeek();
      }
      if (blurCollapseTimer) {
        clearTimeout(blurCollapseTimer);
        blurCollapseTimer = null;
      }
      if (
        settings.drawerEdgeDockEnabled !== false &&
        settings.drawerCollapseOnBlur !== false &&
        drawerState.docked &&
        !drawerState.collapsed &&
        !drawerState.pinned &&
        !isDraggingDrawer &&
        !isResizing &&
        !onboardingActive &&
        !updateModalOpen &&
        !whatsNewOpen &&
        activePopover === 'none' &&
        expandedNoteId === null &&
        openRowMenuNoteId === null &&
        !quickGroupPickerOpen &&
        !isComposingInput &&
        !expandedNoteDirty &&
        expandPhase !== 'collapsing'
      ) {
        blurCollapseTimer = setTimeout(() => {
          blurCollapseTimer = null;
          if (
            settings.drawerEdgeDockEnabled === false ||
            settings.drawerCollapseOnBlur === false ||
            !winBlurred ||
            !drawerState.docked ||
            drawerState.collapsed ||
            drawerState.pinned ||
            isDraggingDrawer ||
            isResizing ||
            onboardingActive ||
            updateModalOpen ||
            whatsNewOpen ||
            activePopover !== 'none' ||
            expandedNoteId !== null ||
            openRowMenuNoteId !== null ||
            quickGroupPickerOpen ||
            isComposingInput ||
            expandedNoteDirty ||
            expandPhase === 'collapsing'
          ) {
            return;
          }
          expandedNoteId = null;
          openRowMenuNoteId = null;
          activePopover = 'none';
          void collapseWithAnimation();
        }, 120);
      }
    };
    const handleDrawerFocusGained = (): void => {
      winBlurred = false;
      nowTick = Date.now();
      heroDateText = formatHeroDate(new Date(nowTick));
      if (blurCollapseTimer) {
        clearTimeout(blurCollapseTimer);
        blurCollapseTimer = null;
      }
    };
    const handleWindowBlur = (): void => {
      handleDrawerFocusLost();
    };
    const handleWindowFocus = (): void => {
      handleDrawerFocusGained();
    };
    document.addEventListener('visibilitychange', handleVisibility);
    window.addEventListener('blur', handleWindowBlur);
    window.addEventListener('focus', handleWindowFocus);

    const dayWatcher = createLocalDayWatcher({
      onDayRollover: (nowMs) => {
        if (!active) return;
        nowTick = nowMs;
        heroDateText = formatHeroDate(new Date(nowMs));
        if (!drawerState.collapsed) {
          checkAndEmitOverdue();
        }
      },
      onWakeCalibrate: (nowMs) => {
        if (!active) return;
        nowTick = nowMs;
        heroDateText = formatHeroDate(new Date(nowMs));
        if (!drawerState.collapsed) {
          checkAndEmitOverdue();
        }
      }
    });

    void (async () => {
      try {
        let gotSettingsEvent = false;
        let gotDrawerEvent = false;
        let gotPetHostEvent = false;

        // Subscribe BEFORE initial fetches so startup settings / pet-host / drawer-state events are never missed.
        const [u1, u2, u3, u4, u5, u6, u7, u8, u9, u10, u11, u12, u13] = await Promise.all([
          onNotesChanged(() => {
            if (!active) return;
            void refreshData();
            if (deferredAutoUpdateVersion && settings.autoInstallUpdates) {
              scheduleDeferredAutoUpdateRetry(1800);
            }
          }),
          onDrawerState((nextState) => {
            if (!active) return;
            gotDrawerEvent = true;
            drawerState = nextState;
            if (!nextState.docked) {
              if (leaveTimer) {
                clearTimeout(leaveTimer);
                leaveTimer = null;
              }
              if (dockSnapTimer) {
                clearTimeout(dockSnapTimer);
                dockSnapTimer = null;
              }
              dockProxStrength = 0;
              dockProxSide = null;
              dockSnapped = false;
            }
          }),
          onSettingsChanged((nextSettings) => {
            if (!active) return;
            gotSettingsEvent = true;
            settings = nextSettings;
            settingsLoaded = true;
          }),
          onNativeHover((evt) => {
            if (!active) return;
            handleNativeHover(evt);
          }),
          onDockProximity((evt) => {
            if (!active) return;
            handleDockProximity(evt);
          }),
          onDrawerFocus((evt) => {
            if (!active) return;
            if (evt.focused) {
              handleDrawerFocusGained();
            } else {
              handleDrawerFocusLost();
            }
          }),
          onInWindowPetHost((host) => {
            if (!active) return;
            gotPetHostEvent = true;
            inWindowPetHost = host;
          }),
          onPetFocusChanged((payload) => {
            if (!active) return;
            settings = { ...settings, petFocusMode: payload.focusMode };
          }),
          onPetSignal((evt) => {
            if (!active) return;
            if (evt.signal === 'reminder') {
              nowTick = Date.now();
            }
          }),
          onUpdateDraftProbe((probe) => {
            if (!active || !probe?.requestId) return;
            const safety = getDrawerDraftSafety();
            void emitUpdateDraftReply({
              requestId: probe.requestId,
              windowLabel: 'drawer',
              safe: safety.safe,
              reason: safety.reason
            }).catch(() => {});
          }),
          onUpdateDraftReady(() => {
            if (!active) return;
            if (deferredAutoUpdateVersion && settings.autoInstallUpdates) {
              scheduleDeferredAutoUpdateRetry(1200);
            }
          }),
          onDrawerFocusOverdue(() => {
            if (!active) return;
            void focusEarliestOverdueNote();
          }),
          onClipboardCaptured((payload) => {
            if (!active) return;
            handleClipboardCaptured(payload);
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
          u9();
          u10();
          u11();
          u12();
          u13();
          return;
        }
        unlisteners.push(u1, u2, u3, u4, u5, u6, u7, u8, u9, u10, u11, u12, u13);

        const [initialDrawer, initialSettings, initialPetHost, initialVersion] = await Promise.all([
          getDrawerState(),
          getSettings(),
          getInWindowPetHost().catch(() => null),
          getAppVersion().catch(() => null)
        ]);
        if (!active) return;
        if (initialVersion) {
          appVersion = initialVersion;
        }
        if (!gotDrawerEvent) {
          drawerState = initialDrawer;
          wasCollapsed = initialDrawer.collapsed;
        }
        if (!gotSettingsEvent) {
          settings = initialSettings;
          settingsLoaded = true;
        }
        if (
          initialPetHost &&
          (!gotPetHostEvent || initialPetHost.transferSeq >= inWindowPetHost.transferSeq)
        ) {
          inWindowPetHost = initialPetHost;
        }
        const effectiveCollapsed = drawerState.collapsed;
        if (!effectiveCollapsed) {
          heroDateText = formatHeroDate(new Date());
        }

        await refreshData();
        const archivedCount = await runAutoArchive().catch(() => 0);
        if (active && archivedCount > 0) {
          await refreshData();
        }
        if (active && !drawerState.collapsed) {
          emitPet({ type: 'drawer-opened' });
          checkAndEmitOverdue();
          if (settings.onboardingDone) {
            queueMicrotask(() => quickInputEl?.focus());
          }
        }
      } catch (err) {
        console.error('[ZMemo] drawer init failed:', err);
      }
    })();

    return () => {
      active = false;
      dayWatcher.destroy();
      document.removeEventListener('visibilitychange', handleVisibility);
      window.removeEventListener('blur', handleWindowBlur);
      window.removeEventListener('focus', handleWindowFocus);
      unlisteners.forEach((fn) => fn());
      clearAllTimers();
    };
  });

  function cancelClipboardPeekCollapse(): void {
    if (clipboardPeekCollapseTimer) {
      clearTimeout(clipboardPeekCollapseTimer);
      clipboardPeekCollapseTimer = null;
    }
  }

  function clearAllTimers(): void {
    if (hoverTimer) clearTimeout(hoverTimer);
    if (leaveTimer) clearTimeout(leaveTimer);
    if (blurCollapseTimer) clearTimeout(blurCollapseTimer);
    cancelClipboardPeekCollapse();
    if (toastTimer) clearTimeout(toastTimer);
    if (celebrateTimer) clearTimeout(celebrateTimer);
    if (updateCheckTimer) clearTimeout(updateCheckTimer);
    if (autoUpdateTimer) clearTimeout(autoUpdateTimer);
    if (deferredRetryTimer) clearTimeout(deferredRetryTimer);
    if (cascadeTimer) clearTimeout(cascadeTimer);
    if (completingTimer) clearTimeout(completingTimer);
    if (expandAnimTimer) clearTimeout(expandAnimTimer);
    if (collapseAnimTimer) clearTimeout(collapseAnimTimer);
    if (stripPopTimer) clearTimeout(stripPopTimer);
    if (dockSnapTimer) clearTimeout(dockSnapTimer);
    if (spotlightRaf !== null) cancelAnimationFrame(spotlightRaf);
    if (dropletRaf !== null) cancelAnimationFrame(dropletRaf);
    if (dragRaf !== null) cancelAnimationFrame(dragRaf);
    if (resizeRaf !== null) cancelAnimationFrame(resizeRaf);
    clearOnboardingTimers();
    hoverTimer = null;
    leaveTimer = null;
    blurCollapseTimer = null;
    toastTimer = null;
    celebrateTimer = null;
    updateCheckTimer = null;
    autoUpdateTimer = null;
    deferredRetryTimer = null;
    cascadeTimer = null;
    completingTimer = null;
    expandAnimTimer = null;
    collapseAnimTimer = null;
    stripPopTimer = null;
    dockSnapTimer = null;
    spotlightRaf = null;
    dropletRaf = null;
    dragRaf = null;
    resizeRaf = null;
  }

  function getDrawerDraftSafety() {
    return evaluateDrawerDraftSafety({
      onboardingActive,
      isComposingInput,
      quickInput,
      expandedNoteDirty,
      expandedNoteSaving: inlineEditSaving,
      hasInlineConflict: Boolean(inlineEditSession?.conflictMessage),
      newGroupDraft: activePopover === 'new-group' ? newGroupName : ''
    });
  }

  async function checkAllWindowsSafeForUpdate(
    version: string
  ): Promise<{ safe: boolean; reason: string | null }> {
    const localSafety = getDrawerDraftSafety();
    if (!localSafety.safe) {
      return {
        safe: false,
        reason: localSafety.reason ?? '检测到未保存草稿，已暂缓自动更新'
      };
    }

    let openStickyList: StickyWindowDto[];
    try {
      const allStickies = await listStickyWindows();
      openStickyList = allStickies.filter((s) => s.isOpen);
    } catch {
      return {
        safe: false,
        reason: '检查桌面便签草稿状态失败，已安全暂缓更新'
      };
    }

    const expectedWindowLabels = openStickyList.map((s) => `sticky-${s.id}`);
    if (expectedWindowLabels.length === 0) {
      return { safe: true, reason: null };
    }

    const probeResult = await probeWindowsDraftSafety({
      requestId: `pre-download-${Date.now()}-${++updateProbeSeq}`,
      version,
      phase: 'pre-download',
      expectedWindowLabels,
      timeoutMs: 1800,
      emitProbe: emitUpdateDraftProbe,
      listenReply: onUpdateDraftReply
    });

    if (!probeResult.safe) {
      return {
        safe: false,
        reason: probeResult.deferredReason ?? '检测到其他窗口存在未保存草稿，已暂缓自动更新'
      };
    }

    return { safe: true, reason: null };
  }

  function scheduleDeferredAutoUpdateRetry(delayMs = 1500): void {
    const targetVersion = deferredAutoUpdateVersion;
    if (
      !targetVersion ||
      !isTauriRuntime() ||
      !settings.autoInstallUpdates ||
      autoInstallingUpdate ||
      modalInstallingUpdate ||
      autoInstallCancelledVersion === targetVersion
    ) {
      return;
    }
    if (deferredRetryTimer) {
      clearTimeout(deferredRetryTimer);
    }
    deferredRetryTimer = setTimeout(() => {
      deferredRetryTimer = null;
      const ver = deferredAutoUpdateVersion;
      if (!ver || !settings.autoInstallUpdates || autoInstallCancelledVersion === ver) return;
      void scheduleAutoInstall(ver);
    }, delayMs);
  }

  function deferAutoInstall(version: string, reason: string, afterDownload = false): void {
    autoInstallAttemptedVersion = null;
    deferredAutoUpdateVersion = version;
    const msg = afterDownload
      ? `${reason}（v${version}），稍后将重新下载安装`
      : `${reason}（v${version}）`;
    showToast(msg, {
      undoLabel: '重试',
      durationMs: 4800,
      onUndo: async () => {
        autoInstallCancelledVersion = null;
        void scheduleAutoInstall(version, { immediate: true });
      }
    });
  }

  async function scheduleAutoInstall(
    version: string,
    opts?: { immediate?: boolean }
  ): Promise<void> {
    if (
      !isTauriRuntime() ||
      !settings.autoInstallUpdates ||
      autoInstallProbing ||
      autoInstallingUpdate ||
      modalInstallingUpdate ||
      autoInstallCancelledVersion === version
    ) {
      return;
    }
    if (!opts?.immediate && autoInstallAttemptedVersion === version) {
      return;
    }
    if (autoUpdateTimer) {
      clearTimeout(autoUpdateTimer);
      autoUpdateTimer = null;
    }
    if (deferredRetryTimer) {
      clearTimeout(deferredRetryTimer);
      deferredRetryTimer = null;
    }

    autoInstallProbing = true;
    let preCheck: { safe: boolean; reason: string | null };
    try {
      preCheck = await checkAllWindowsSafeForUpdate(version);
    } finally {
      autoInstallProbing = false;
    }
    if (
      !settings.autoInstallUpdates ||
      autoInstallingUpdate ||
      modalInstallingUpdate ||
      autoInstallCancelledVersion === version
    ) {
      return;
    }
    if (!preCheck.safe) {
      deferAutoInstall(version, preCheck.reason ?? '检测到未保存草稿，已暂缓自动更新');
      return;
    }

    autoInstallAttemptedVersion = version;
    deferredAutoUpdateVersion = null;

    const runDownloadAndConfirmedInstall = async (): Promise<void> => {
      if (!settings.autoInstallUpdates || autoInstallCancelledVersion === version) {
        autoInstallAttemptedVersion = null;
        return;
      }
      const secondCheck = await checkAllWindowsSafeForUpdate(version);
      if (!secondCheck.safe) {
        deferAutoInstall(version, secondCheck.reason ?? '检测到未保存草稿，已暂缓自动更新');
        return;
      }

      autoInstallingUpdate = true;
      showToast(`正在后台下载并安装 v${version}…`, { durationMs: 4000 });
      try {
        await installUpdate({
          confirmBeforeInstall: true
        });
      } catch (err) {
        if (isUpdateDeferredError(err)) {
          deferAutoInstall(version, formatUpdateDeferredMessage(err), true);
        } else {
          autoInstallAttemptedVersion = null;
          deferredAutoUpdateVersion = version;
          showToast(formatErrorMessage(err, '自动更新失败，请稍后重试'), {
            undoLabel: '重试',
            durationMs: 4800,
            onUndo: async () => {
              autoInstallCancelledVersion = null;
              void scheduleAutoInstall(version, { immediate: true });
            }
          });
        }
      } finally {
        autoInstallingUpdate = false;
      }
    };

    if (opts?.immediate) {
      await runDownloadAndConfirmedInstall();
      return;
    }

    showToast(`发现新版本 v${version}，3 秒后自动下载更新`, {
      undoLabel: '暂不',
      durationMs: 3200,
      onUndo: async () => {
        autoInstallCancelledVersion = version;
        deferredAutoUpdateVersion = null;
        if (autoUpdateTimer) {
          clearTimeout(autoUpdateTimer);
          autoUpdateTimer = null;
        }
        showToast('已暂缓自动更新，可在菜单随时手动更新');
      }
    });

    autoUpdateTimer = setTimeout(() => {
      autoUpdateTimer = null;
      void runDownloadAndConfirmedInstall();
    }, 3000);
  }

  // Event-driven retry (zero idle polling): when Drawer's own draft clears while an auto-update is
  // deferred, trigger one debounced re-check.
  $effect(() => {
    const pendingVer = deferredAutoUpdateVersion;
    const autoOn = settings.autoInstallUpdates;
    const safeNow = getDrawerDraftSafety().safe;
    if (!pendingVer || !autoOn) {
      wasDrawerUnsafeForDeferred = false;
      return;
    }
    if (wasDrawerUnsafeForDeferred && safeNow) {
      scheduleDeferredAutoUpdateRetry(1500);
    }
    wasDrawerUnsafeForDeferred = !safeNow;
  });

  function openSettingsPopover(
    tab: 'general' | 'shortcuts' | 'appearance' | 'pet' | 'about' = 'general'
  ): void {
    settingsInitialTab = tab;
    activePopover = 'settings';
    // Refresh live OS state (e.g. launchAtLogin) whenever Settings opens
    void getSettings()
      .then((fresh) => {
        settings = fresh;
      })
      .catch(() => {});
  }

  async function handleModalInstallUpdate(): Promise<void> {
    if (modalInstallingUpdate || autoInstallingUpdate) return;
    if (autoUpdateTimer) {
      clearTimeout(autoUpdateTimer);
      autoUpdateTimer = null;
    }
    if (deferredRetryTimer) {
      clearTimeout(deferredRetryTimer);
      deferredRetryTimer = null;
    }
    modalInstallingUpdate = true;
    modalUpdateProgress = { phase: 'downloading', downloaded: 0, total: null, percent: 0 };
    let unlisten: UnlistenFn | null = null;
    try {
      unlisten = await onUpdateProgress((evt) => {
        modalUpdateProgress = evt;
      });
      await installUpdate();
    } catch (err) {
      modalInstallingUpdate = false;
      modalUpdateProgress = null;
      showToast(formatErrorMessage(err, '下载或安装更新失败，请稍后重试'), { durationMs: 4000 });
    } finally {
      unlisten?.();
    }
  }

  async function runSilentUpdateCheck(): Promise<void> {
    if (!isTauriRuntime() || updateCheckInFlight || autoInstallingUpdate || modalInstallingUpdate) {
      return;
    }
    updateCheckInFlight = true;
    try {
      const res = await checkForUpdate();
      // Silent background check only surfaces available updates or clean status;
      // never pollute Settings with a stale background network error.
      if (res.available || !res.error) {
        updateCheck = res;
      }
      if (res.available && res.version) {
        if (settings.autoInstallUpdates) {
          void scheduleAutoInstall(res.version);
        } else if (promptedUpdateVersion !== res.version && !onboardingActive) {
          promptedUpdateVersion = res.version;
          updateModalOpen = true;
          if (drawerState.collapsed) {
            void drawerExpand()
              .then((state) => {
                drawerState = state;
              })
              .catch(() => {});
          }
        }
      }
    } catch {
      // Ignore silent network failure
    } finally {
      updateCheckInFlight = false;
    }
  }

  async function handleMenuCheckUpdate(): Promise<void> {
    if (updateCheck?.available && updateCheck.version) {
      openSettingsPopover('about');
      return;
    }
    if (checkingMenuUpdate || updateCheckInFlight) return;
    checkingMenuUpdate = true;
    updateCheckInFlight = true;
    try {
      const res = await checkForUpdate();
      updateCheck = res;
      if (res.available && res.version) {
        openSettingsPopover('about');
        showToast(`发现新版本 v${res.version}`);
      } else if (res.error) {
        showToast(res.error, { durationMs: 3600 });
      } else {
        showToast(`当前已是最新版本 v${res.currentVersion}`);
      }
    } catch (err) {
      showToast(formatErrorMessage(err, '检查更新失败'), { durationMs: 3600 });
    } finally {
      checkingMenuUpdate = false;
      updateCheckInFlight = false;
    }
  }

  // Periodic silent update checker (default every 10 minutes) + optional auto-install
  $effect(() => {
    if (!settingsLoaded || !settings.autoCheckUpdates || !isTauriRuntime()) {
      return;
    }
    const intervalMinutes = Math.min(
      1440,
      Math.max(5, Number(settings.updateCheckIntervalMinutes) || 10)
    );
    const intervalMs = intervalMinutes * 60_000;
    let initialTimer: ReturnType<typeof setTimeout> | null = null;

    if (!hasRunInitialUpdateCheck) {
      hasRunInitialUpdateCheck = true;
      initialTimer = setTimeout(() => {
        initialTimer = null;
        void runSilentUpdateCheck();
      }, 8000);
    }

    const periodicId = setInterval(() => {
      void runSilentUpdateCheck();
    }, intervalMs);

    return () => {
      if (initialTimer) clearTimeout(initialTimer);
      clearInterval(periodicId);
    };
  });

  // If user turns on auto-install when an update is already known, schedule it safely
  $effect(() => {
    if (settings.autoInstallUpdates && updateCheck?.available && updateCheck.version) {
      void scheduleAutoInstall(updateCheck.version);
    }
  });

  function showToast(
    message: string,
    opts?: { undoLabel?: string; onUndo?: () => Promise<void>; durationMs?: number }
  ): void {
    toastSeq += 1;
    const id = toastSeq;
    toast = {
      id,
      message,
      undoLabel: opts?.undoLabel,
      onUndo: opts?.onUndo
    };
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      if (toast?.id === id) {
        toast = null;
      }
    }, opts?.durationMs ?? 2000);
  }

  function triggerCelebration(): void {
    if (isSleeping) return;
    celebrating = true;
    quoteIndex = (quoteIndex + 1) % CREAMY_PUPPY_QUOTES.length;
    if (celebrateTimer) clearTimeout(celebrateTimer);
    celebrateTimer = setTimeout(() => {
      celebrating = false;
    }, 950);
  }

  function isEdgeStripHoverActive(): boolean {
    return nativeHoverInside || stripDomHovered;
  }

  // Edge strip hover -> water-drop peek -> expand
  async function expandFromDroplet(fromHover = false): Promise<void> {
    if (hoverTimer) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
    if (dropletRaf !== null) {
      cancelAnimationFrame(dropletRaf);
      dropletRaf = null;
    }
    if (stripPopTimer) {
      clearTimeout(stripPopTimer);
      stripPopTimer = null;
    }
    if (!drawerState.collapsed) return;
    if (fromHover && !isEdgeStripHoverActive()) {
      leaveStripPeek();
      return;
    }
    const expandSeq = ++stripExpandSeq;
    const clampedY = Math.max(PEEK_MIN_Y, Math.min(PEEK_MAX_Y, dropletY));
    const dims = getEffectiveDrawerDimensions();
    const targetW = Math.max(dims.width, settings.drawerWidth ?? 348);
    const targetH = Math.max(dims.height, settings.drawerHeight ?? 580);
    expandOriginY = Math.round(Math.max(0, (targetH - 180) * 0.5) + clampedY);
    expandRevealRadius = computeRevealRadius(expandOriginY, targetW, targetH);
    expandingFromFrontend = true;
    isPeeking = false;
    stripPopping = false;
    winBlurred = false;

    stripHidden = true;
    try {
      await waitForPaint();
      if (
        fromHover &&
        (!drawerState.collapsed || expandSeq !== stripExpandSeq || !isEdgeStripHoverActive())
      ) {
        expandingFromFrontend = false;
        if (drawerState.collapsed) {
          void drawerSetPeek(false);
        }
        return;
      }
      drawerState = await drawerExpand();
    } catch (err) {
      expandingFromFrontend = false;
      console.error('[ZMemo] drawerExpand failed:', err);
    } finally {
      stripHidden = false;
    }
  }

  function waitForPaint(): Promise<void> {
    return new Promise((resolve) => {
      const fallback = setTimeout(resolve, 60);
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          clearTimeout(fallback);
          resolve();
        })
      );
    });
  }

  function mapNativeYToDropletY(localY: number | null, windowHeight: number | null): number {
    if (prefersReducedMotion() || localY === null || !Number.isFinite(localY)) {
      return PEEK_CENTER_Y;
    }
    const offset =
      windowHeight !== null && windowHeight > 0
        ? Math.max(0, (180 - windowHeight) * 0.5)
        : isPeeking
          ? 0
          : 22;
    return Math.max(PEEK_MIN_Y, Math.min(PEEK_MAX_Y, localY + offset));
  }

  function enterStripPeek(mappedY: number): void {
    if (!drawerState.collapsed || stripHidden) return;
    if (isPeeking) {
      moveStripPeek(mappedY);
      return;
    }

    if (hoverTimer) clearTimeout(hoverTimer);
    if (stripPopTimer) {
      clearTimeout(stripPopTimer);
      stripPopTimer = null;
    }
    stripPopping = false;
    stripPeekEnteredAt = Date.now();
    dropletY = prefersReducedMotion()
      ? PEEK_CENTER_Y
      : Math.max(PEEK_MIN_Y, Math.min(PEEK_MAX_Y, mappedY));

    isPeeking = true;
    void drawerSetPeek(true);

    const delay = Math.max(0, settings.hoverExpandDelayMs);
    hoverTimer = setTimeout(() => {
      hoverTimer = null;
      void expandFromDroplet(true);
    }, delay);
  }

  function moveStripPeek(mappedY: number): void {
    if (!isPeeking || prefersReducedMotion()) return;
    pendingDropletY = Math.max(PEEK_MIN_Y, Math.min(PEEK_MAX_Y, mappedY));
    if (dropletRaf !== null) return;
    dropletRaf = requestAnimationFrame(() => {
      dropletRaf = null;
      if (!isPeeking) return;
      dropletY = pendingDropletY;
    });
  }

  function leaveStripPeek(): void {
    stripExpandSeq += 1;
    if (hoverTimer) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
    if (dropletRaf !== null) {
      cancelAnimationFrame(dropletRaf);
      dropletRaf = null;
    }
    if (isPeeking) {
      isPeeking = false;
      void drawerSetPeek(false);
    }
  }

  function handleNativeHover(evt: NativeHoverEvent): void {
    nativeHoverInitialized = true;
    nativeHoverInside = evt.inside;
    if (!evt.inside) {
      stripDomHovered = false;
    }
    if (isDraggingDrawer || isResizing) {
      return;
    }
    if (drawerState.collapsed) {
      if (evt.inside) {
        const mappedY = mapNativeYToDropletY(evt.localY, evt.windowHeight);
        enterStripPeek(mappedY);
      } else {
        leaveStripPeek();
      }
      return;
    }

    // Expanded drawer native tracking (works cleanly even when unfocused!)
    if (evt.inside) {
      handleDrawerEnter();
    } else {
      handleDrawerLeave();
    }
  }

  function handleDockProximity(evt: DockProximityEvent): void {
    const strength = Math.max(0, Math.min(1, Number(evt.strength) || 0));
    if (evt.snapped) {
      dockProxSide = evt.side;
      dockProxStrength = 1;
      dockSnapped = true;
      if (dockSnapTimer) clearTimeout(dockSnapTimer);
      dockSnapTimer = setTimeout(() => {
        dockSnapTimer = null;
        dockSnapped = false;
        dockProxStrength = 0;
        dockProxSide = null;
      }, 340);
      return;
    }

    if (strength > 0.01) {
      if (dockSnapTimer) {
        clearTimeout(dockSnapTimer);
        dockSnapTimer = null;
      }
      dockSnapped = false;
      dockProxSide = evt.side;
      dockProxStrength = strength;
    } else if (!dockSnapped) {
      dockProxStrength = 0;
      dockProxSide = null;
    }
  }

  function handleStripEnter(event: MouseEvent): void {
    stripDomHovered = true;
    let mappedY = PEEK_CENTER_Y;
    if (!prefersReducedMotion() && peekZoneEl) {
      const rect = peekZoneEl.getBoundingClientRect();
      // If entering the 136px resting strip, offset by +22px for 180px peek window height
      const offset = isPeeking ? 0 : 22;
      mappedY = event.clientY - rect.top + offset;
    }
    enterStripPeek(mappedY);
  }

  function handleStripMove(event: MouseEvent): void {
    stripDomHovered = true;
    if (!isPeeking || prefersReducedMotion() || !peekZoneEl) return;
    const rect = peekZoneEl.getBoundingClientRect();
    moveStripPeek(event.clientY - rect.top);
  }

  function handleStripLeave(): void {
    stripDomHovered = false;
    // Authoritative native hover still reports cursor inside the strip/peek window; ignore spurious
    // WebView2/WKWebView DOM mouseleave (e.g. during 6px->36px resize or over SVG gaps).
    if (nativeHoverInside) {
      return;
    }
    // Also guard right after entering peek in Tauri while HWND resize settles before native hover updates.
    if (runtimeKind === 'tauri' && isPeeking && Date.now() - stripPeekEnteredAt < 220) {
      return;
    }
    leaveStripPeek();
  }

  function handleStripClick(): void {
    void expandFromDroplet(false);
  }

  // Expanded drawer hover/leave -> auto-collapse when unpinned & idle
  function handleDrawerEnter(): void {
    drawerHovered = true;
    cancelClipboardPeekCollapse();
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = null;
    }
    if (blurCollapseTimer && !winBlurred) {
      clearTimeout(blurCollapseTimer);
      blurCollapseTimer = null;
    }
  }

  function handleDrawerLeave(): void {
    drawerHovered = false;
    if (!drawerState.docked || settings.drawerEdgeDockEnabled === false) {
      return;
    }
    if (
      isDraggingDrawer ||
      isResizing ||
      onboardingActive ||
      updateModalOpen ||
      whatsNewOpen ||
      drawerState.pinned ||
      activePopover !== 'none' ||
      expandedNoteId !== null ||
      openRowMenuNoteId !== null ||
      isComposingInput ||
      quickInput.trim().length > 0 ||
      expandPhase === 'collapsing'
    ) {
      return;
    }
    if (leaveTimer !== null) return;
    const baseDelay = Math.max(100, settings.leaveCollapseDelayMs);
    const graceRemaining = Math.max(0, dragGraceUntil - Date.now());
    const delay = graceRemaining > 0 ? Math.max(baseDelay, graceRemaining + 80) : baseDelay;
    leaveTimer = setTimeout(() => {
      leaveTimer = null;
      if (
        settings.drawerEdgeDockEnabled === false ||
        !drawerState.docked ||
        drawerState.collapsed ||
        drawerState.pinned ||
        isDraggingDrawer ||
        isResizing ||
        onboardingActive ||
        updateModalOpen ||
        whatsNewOpen ||
        activePopover !== 'none' ||
        expandedNoteId !== null ||
        openRowMenuNoteId !== null ||
        isComposingInput ||
        quickInput.trim().length > 0 ||
        expandPhase === 'collapsing'
      ) {
        return;
      }
      void collapseWithAnimation();
    }, delay);
  }

  // Aurora Glass subtle mouse spotlight (immediately halted when collapsed or sleeping)
  function handleShellMouseMove(event: MouseEvent): void {
    if (resolvedSkin !== 'aurora-glass' || drawerState.collapsed || isSleeping || !shellEl) return;
    const x = event.clientX;
    const y = event.clientY;
    if (spotlightRaf !== null) return;
    spotlightRaf = requestAnimationFrame(() => {
      spotlightRaf = null;
      if (resolvedSkin !== 'aurora-glass' || drawerState.collapsed || isSleeping || !shellEl) return;
      const rect = shellEl.getBoundingClientRect();
      shellEl.style.setProperty('--mx', `${Math.round(x - rect.left)}px`);
      shellEl.style.setProperty('--my', `${Math.round(y - rect.top)}px`);
    });
  }

  // Pointer-captured cross-screen window drag (works smoothly across mixed-DPI monitors without
  // fighting macOS non-blocking `performWindowDragWithEvent:` or triggering premature collapse)
  function handleHeaderPointerDown(event: PointerEvent): void {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('button, input, select, textarea, [contenteditable="true"]')) return;

    dragPointerDown = true;
    activeDragPointerId = event.pointerId;
    dragDownClientX = event.clientX;
    dragDownClientY = event.clientY;
    cancelClipboardPeekCollapse();
    openRowMenuNoteId = null;
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = null;
    }

    try {
      headerEl?.setPointerCapture(event.pointerId);
    } catch {
      // Ignore synthetic pointer capture failures
    }
  }

  function handleHeaderPointerMove(event: PointerEvent): void {
    if (!dragPointerDown || event.pointerId !== activeDragPointerId) return;

    if (!isDraggingDrawer) {
      const dist = Math.hypot(event.clientX - dragDownClientX, event.clientY - dragDownClientY);
      if (dist < 4) return;
      isDraggingDrawer = true;
      if (leaveTimer) {
        clearTimeout(leaveTimer);
        leaveTimer = null;
      }
      const ax = Math.round(dragDownClientX);
      const ay = Math.round(dragDownClientY);
      void drawerDragStart(ax, ay)
        .then(() => {
          if (isDraggingDrawer) {
            void drawerDragMove().catch(() => {});
          }
        })
        .catch(() => {});
      return;
    }

    if (dragRaf === null) {
      dragRaf = requestAnimationFrame(() => {
        dragRaf = null;
        if (!isDraggingDrawer) return;
        void drawerDragMove().catch(() => {});
      });
    }
  }

  async function finishHeaderDrag(event?: PointerEvent): Promise<void> {
    if (event && event.pointerId !== activeDragPointerId) return;
    const pointerId = activeDragPointerId;
    dragPointerDown = false;
    activeDragPointerId = -1;

    if (pointerId >= 0) {
      try {
        headerEl?.releasePointerCapture(pointerId);
      } catch {
        // Ignore release failures
      }
    }

    if (dragRaf !== null) {
      cancelAnimationFrame(dragRaf);
      dragRaf = null;
    }

    if (!isDraggingDrawer) return;
    isDraggingDrawer = false;
    dragGraceUntil = Date.now() + 900;
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = null;
    }

    try {
      const nextState = await drawerDragEnd();
      if (nextState) {
        drawerState = nextState;
        if (!nextState.docked) {
          if (dockSnapTimer) {
            clearTimeout(dockSnapTimer);
            dockSnapTimer = null;
          }
          dockProxStrength = 0;
          dockProxSide = null;
          dockSnapped = false;
        }
      }
    } catch {
      // Ignore transient drag-end errors
    } finally {
      if (!dockSnapped || !drawerState.docked) {
        dockProxStrength = 0;
        dockProxSide = null;
        if (!drawerState.docked) {
          dockSnapped = false;
        }
      }
    }
  }

  async function handleResizePointerDown(
    edge: DrawerResizeEdge,
    event: PointerEvent
  ): Promise<void> {
    if (event.button !== 0 || isResizing || settings.drawerSizeLocked || drawerState.collapsed) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();

    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = null;
    }
    if (blurCollapseTimer) {
      clearTimeout(blurCollapseTimer);
      blurCollapseTimer = null;
    }

    const target = event.currentTarget as HTMLElement;
    activeResizePointerId = event.pointerId;
    activeResizeTarget = target;
    try {
      target.setPointerCapture(event.pointerId);
    } catch {
      // Ignore synthetic pointer capture failures
    }

    isResizing = true;
    if (shellEl) {
      const rect = shellEl.getBoundingClientRect();
      liveResizeSize = {
        width: Math.round(rect.width),
        height: Math.round(rect.height)
      };
    }

    const startPromise = drawerResizeStart(edge)
      .catch(() => {
        if (isResizing && activeResizePointerId === event.pointerId) {
          isResizing = false;
          liveResizeSize = null;
          activeResizePointerId = -1;
          activeResizeTarget = null;
        }
      })
      .finally(() => {
        if (resizeStartPromise === startPromise) {
          resizeStartPromise = null;
        }
      });
    resizeStartPromise = startPromise;
  }

  function pumpResizeMove(): void {
    if (!isResizing) return;
    if (resizeMoveInFlight) {
      resizeMoveQueued = true;
      return;
    }
    resizeMoveInFlight = true;
    resizeMoveQueued = false;
    void drawerResizeMove()
      .then((size) => {
        if (isResizing && size && Number.isFinite(size.width) && Number.isFinite(size.height)) {
          liveResizeSize = size;
        }
      })
      .catch(() => {})
      .finally(() => {
        resizeMoveInFlight = false;
        if (isResizing && resizeMoveQueued && resizeRaf === null) {
          resizeMoveQueued = false;
          resizeRaf = requestAnimationFrame(() => {
            resizeRaf = null;
            pumpResizeMove();
          });
        }
      });
  }

  function handleResizePointerMove(event: PointerEvent): void {
    if (!isResizing || event.pointerId !== activeResizePointerId) return;
    if (resizeRaf !== null) return;
    resizeRaf = requestAnimationFrame(() => {
      resizeRaf = null;
      pumpResizeMove();
    });
  }

  async function finishResize(event?: PointerEvent): Promise<void> {
    if (event && activeResizePointerId >= 0 && event.pointerId !== activeResizePointerId) {
      return;
    }
    if (!isResizing) return;

    const pointerId = activeResizePointerId;
    const target = activeResizeTarget;
    isResizing = false;
    liveResizeSize = null;
    activeResizePointerId = -1;
    activeResizeTarget = null;
    resizeMoveQueued = false;

    if (runtimeKind === 'tauri' && nativeHoverInitialized) {
      drawerHovered = nativeHoverInside;
    } else if (
      event &&
      shellEl &&
      Number.isFinite(event.clientX) &&
      Number.isFinite(event.clientY)
    ) {
      const rect = shellEl.getBoundingClientRect();
      drawerHovered =
        event.clientX >= rect.left &&
        event.clientX <= rect.right &&
        event.clientY >= rect.top &&
        event.clientY <= rect.bottom;
    } else if (shellEl && typeof shellEl.matches === 'function') {
      drawerHovered = shellEl.matches(':hover');
    }

    if (resizeRaf !== null) {
      cancelAnimationFrame(resizeRaf);
      resizeRaf = null;
    }

    if (pointerId >= 0 && target) {
      try {
        if (target.hasPointerCapture(pointerId)) {
          target.releasePointerCapture(pointerId);
        }
      } catch {
        // Ignore release failures
      }
    }

    dragGraceUntil = Date.now() + 600;
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = null;
    }

    if (resizeStartPromise) {
      await resizeStartPromise;
    }

    try {
      const updated = await drawerResizeEnd();
      if (updated) {
        settings = updated;
      }
    } catch {
      // Ignore transient resize-end errors
    } finally {
      if (!isResizing && runtimeKind === 'tauri' && nativeHoverInitialized) {
        drawerHovered = nativeHoverInside;
      }
    }
  }

  async function toggleDockSide(): Promise<void> {
    if (settings.drawerEdgeDockEnabled === false) return;
    const next = drawerState.dockSide === 'right' ? 'left' : 'right';
    drawerState = await drawerSetDockSide(next);
  }

  async function togglePinned(): Promise<void> {
    drawerState = await drawerSetPinned(!drawerState.pinned);
  }

  async function collapseWithAnimation(): Promise<void> {
    if (drawerState.collapsed || expandPhase === 'collapsing' || isDraggingDrawer || isResizing) return;
    cancelClipboardPeekCollapse();
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = null;
    }
    if (blurCollapseTimer) {
      clearTimeout(blurCollapseTimer);
      blurCollapseTimer = null;
    }
    if (expandAnimTimer) {
      clearTimeout(expandAnimTimer);
      expandAnimTimer = null;
    }
    activePopover = 'none';
    openRowMenuNoteId = null;
    const dims = getEffectiveDrawerDimensions();
    expandRevealRadius = computeRevealRadius(Math.round(dims.height * 0.5), dims.width, dims.height);
    collapsingFromFrontend = true;
    expandPhase = 'collapsing';
    void drawerPrepareCollapse();

    const animMs = prefersReducedMotion() ? REDUCED_MOTION_MS : COLLAPSE_ANIM_MS;
    if (collapseAnimTimer) clearTimeout(collapseAnimTimer);
    collapseAnimTimer = setTimeout(() => {
      collapseAnimTimer = null;
      void drawerCollapse()
        .then((state) => {
          expandPhase = 'idle';
          drawerState = state;
          triggerStripPop();
          collapsingFromFrontend = false;
        })
        .catch(() => {
          expandPhase = 'idle';
          collapsingFromFrontend = false;
        });
    }, animMs);
  }

  async function collapseNow(): Promise<void> {
    await collapseWithAnimation();
  }

  async function handleUpdateSettings(patch: Partial<AppSettingsDto>): Promise<boolean> {
    try {
      settings = await updateSettings(patch);
      lastSettingsErrorAt = 0;
      return true;
    } catch (err) {
      lastSettingsErrorAt = Date.now();
      settings = { ...settings };
      showToast(formatErrorMessage(err, '保存设置失败'));
      return false;
    } finally {
      clearAppearancePreview();
    }
  }

  function handleOnboardingPrev(): void {
    clearOnboardingTimers();
    onboardingFeedback = null;
    onboardingAwaitingReopen = false;
    if (onboardingStep > 1) {
      onboardingStep = (onboardingStep - 1) as OnboardingStep;
    }
  }

  function handleOnboardingNext(): void {
    clearOnboardingTimers();
    onboardingFeedback = null;
    onboardingAwaitingReopen = false;
    if (onboardingStep < 5) {
      onboardingStep = (onboardingStep + 1) as OnboardingStep;
    }
  }

  function handleOnboardingFillExample(): void {
    quickInput = ONBOARDING_EXAMPLE_TEXT;
    onboardingExampleFilledText = ONBOARDING_EXAMPLE_TEXT;
    queueMicrotask(() => {
      quickInputEl?.focus();
      quickInputEl?.setSelectionRange(quickInput.length, quickInput.length);
    });
  }

  async function handleOnboardingCreatePractice(): Promise<void> {
    try {
      const created = await createNote({
        title: '试试勾选完成并钉到桌面',
        groupId: selectedGroupId
      });
      onboardingSessionNoteId = created.id;
      onboardingSessionNoteIsSample = true;
      onboardingSampleInitialTitle = created.title;
      onboardingSampleInitialContent = created.content;
      onboardingExampleFilledText = null;
      onboardingPracticeStickyId = null;
      await refreshData();
      scheduleOnboardingMeasure(true);
    } catch (err) {
      showToast(formatErrorMessage(err, '生成示例便签失败'));
    }
  }

  async function cleanupOnboardingPractice(): Promise<{ deletedNoteId: string | null }> {
    let deletedNoteId: string | null = null;
    const isSample = onboardingSessionNoteIsSample;
    const sampleId = onboardingSessionNoteId;
    const expectedTitle = onboardingSampleInitialTitle;
    const expectedContent = onboardingSampleInitialContent;
    const stickyId = onboardingPracticeStickyId;

    onboardingSessionNoteId = null;
    onboardingSessionNoteIsSample = false;
    onboardingSampleInitialTitle = null;
    onboardingSampleInitialContent = '';
    onboardingExampleFilledText = null;
    onboardingPracticeStickyId = null;

    // Never auto-delete a user-written note or a sample note whose title/content was edited by user.
    if (!isSample) {
      return { deletedNoteId: null };
    }

    const liveNote = sampleId ? notes.find((n) => n.id === sampleId && !n.isArchived) : undefined;
    if (
      liveNote &&
      expectedTitle !== null &&
      (liveNote.title !== expectedTitle || liveNote.content !== expectedContent)
    ) {
      return { deletedNoteId: null };
    }

    if (stickyId) {
      await closeStickyWindow(stickyId).catch(() => {});
    }
    if (liveNote && sampleId) {
      if (expandedNoteId === sampleId) {
        expandedNoteId = null;
        inlineEditSession = null;
      }
      await deleteNote(sampleId).catch(() => {});
      deletedNoteId = sampleId;
      await refreshData().catch(() => {});
    }
    return { deletedNoteId };
  }

  async function handleOnboardingFinish(keepSampleNote: boolean): Promise<void> {
    clearOnboardingTimers();
    onboardingAwaitingReopen = false;
    onboardingFeedback = null;
    activePopover = 'none';
    settings = { ...settings, onboardingDone: true };

    let deletedNoteId: string | null = null;
    if (!keepSampleNote && onboardingSessionNoteIsSample) {
      const cleaned = await cleanupOnboardingPractice().catch(() => ({ deletedNoteId: null }));
      deletedNoteId = cleaned.deletedNoteId;
    } else {
      onboardingSessionNoteId = null;
      onboardingSessionNoteIsSample = false;
      onboardingSampleInitialTitle = null;
      onboardingSampleInitialContent = '';
      onboardingExampleFilledText = null;
      onboardingPracticeStickyId = null;
    }

    await handleUpdateSettings({
      onboardingDone: true,
      lastSeenVersion: normalizeReleaseVersion(displayedAppVersion) || appVersion
    });
    if (deletedNoteId) {
      const idToRestore = deletedNoteId;
      showToast('已清理示例便签，开始使用吧', {
        undoLabel: '恢复',
        onUndo: async () => {
          await restoreNote(idToRestore);
          await refreshData();
        }
      });
    }
  }

  function handleOnboardingSkip(): void {
    clearOnboardingTimers();
    onboardingAwaitingReopen = false;
    onboardingFeedback = null;
    activePopover = 'none';
    // Dismiss the overlay immediately so a slow or failing cleanup/IPC never traps the drawer UI.
    settings = { ...settings, onboardingDone: true };
    void (async () => {
      const { deletedNoteId } = await cleanupOnboardingPractice().catch(() => ({
        deletedNoteId: null
      }));
      await handleUpdateSettings({
      onboardingDone: true,
      lastSeenVersion: normalizeReleaseVersion(displayedAppVersion) || appVersion
    });
      if (deletedNoteId) {
        showToast('已跳过入门指引（已清理示例便签）', {
          undoLabel: '恢复',
          onUndo: async () => {
            await restoreNote(deletedNoteId);
            await refreshData();
          }
        });
      }
    })();
  }

  function finishOnboardingForMenuAction(action: () => void): void {
    if (onboardingActive && onboardingStep === 5) {
      clearOnboardingTimers();
      onboardingAwaitingReopen = false;
      onboardingFeedback = null;
      void (async () => {
        const { deletedNoteId } = await cleanupOnboardingPractice();
        await handleUpdateSettings({
      onboardingDone: true,
      lastSeenVersion: normalizeReleaseVersion(displayedAppVersion) || appVersion
    });
        action();
        if (deletedNoteId) {
          showToast('已清理示例便签', {
            undoLabel: '恢复',
            onUndo: async () => {
              await restoreNote(deletedNoteId);
              await refreshData();
            }
          });
        }
      })();
      return;
    }
    action();
  }

  function handleShellContextMenu(event: MouseEvent): void {
    if (!isTauriRuntime()) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('input, textarea, [contenteditable="true"]')) return;
    event.preventDefault();
  }

  function handleTodoRowHover(rowEl: HTMLElement): void {
    if (isSleeping || onboardingActive || !shellEl) return;
    const shellRect = shellEl.getBoundingClientRect();
    const rowRect = rowEl.getBoundingClientRect();
    emitPet({
      type: 'row-hover',
      top: Math.round(rowRect.top - shellRect.top),
      left: Math.round(rowRect.left - shellRect.left),
      height: Math.round(rowRect.height)
    });
  }

  const quickParsed = $derived.by(() => parseQuickNoteInput(quickInput, groups, quickParseNow));
  const quickInlineCalc = $derived.by(() => detectInlineCalc(quickInput));
  const showQuickParseBar = $derived(
    !quickParseBypassed && quickParsed.hasParsedMeta && quickInput.trim().length > 0
  );

  function applyQuickInlineCalc(): void {
    const match = quickInlineCalc;
    if (!match) return;
    quickInput = match.equationText;
    quickParseNow = Date.now();
    queueMicrotask(() => {
      quickInputEl?.focus();
      const len = quickInput.length;
      quickInputEl?.setSelectionRange(len, len);
    });
  }

  function handleQuickInput(): void {
    cancelClipboardPeekCollapse();
    quickParseNow = Date.now();
    if (!quickInput.trim()) {
      quickParseBypassed = false;
    }
    if (onboardingExampleFilledText !== null && quickInput !== onboardingExampleFilledText) {
      onboardingExampleFilledText = null;
    }
    const now = Date.now();
    if (now - lastTypingSignalAt < 140) return;
    lastTypingSignalAt = now;
    emitPet({ type: 'typing' });
    void emitPetSignal('typing').catch(() => {});
  }

  // Quick note creation
  async function submitQuickNote(forceRaw = false): Promise<void> {
    if (submittingQuickNote) return;
    const text = quickInput.trim();
    if (!text) return;
    submittingQuickNote = true;
    try {
      const isUnmodifiedExample =
        onboardingActive &&
        onboardingStep === 1 &&
        onboardingExampleFilledText !== null &&
        text === onboardingExampleFilledText;
      const submitNow = Date.now();
      const parsed = parseQuickNoteInput(text, groups, submitNow);
      const useParsed = !forceRaw && !quickParseBypassed && parsed.hasParsedMeta;
      const finalTitle = useParsed ? parsed.title : text;
      const targetGroupId = useParsed && parsed.groupId ? parsed.groupId : quickGroupId;
      const remindAt = useParsed ? parsed.remindAt : null;
      const remindRepeat = useParsed ? parsed.remindRepeat : null;
      const created = await createNote({
        title: finalTitle,
        groupId: targetGroupId,
        remindAt,
        remindRepeat
      });
      quickInput = '';
      quickParseBypassed = false;
      if (useParsed && remindAt !== null) {
        const repeatText = remindRepeat ? ` · ${formatRemindRepeatLabel(remindRepeat)}` : '';
        const targetName =
          selectedGroupId !== null && targetGroupId !== selectedGroupId && targetGroupId
            ? ` · 分组「${groupMap.get(targetGroupId)?.name ?? ''}」`
            : '';
        showToast(`已设提醒 ${formatShortDateTime(remindAt, submitNow)}${repeatText}${targetName}`);
      } else if (selectedGroupId !== null && targetGroupId !== selectedGroupId) {
        const targetName = targetGroupId ? groupMap.get(targetGroupId)?.name : null;
        showToast(targetName ? `已记到「${targetName}」` : '已记到默认收件箱');
      }
      onboardingExampleFilledText = null;
      if (onboardingActive && onboardingStep === 1) {
        onboardingSessionNoteId = created.id;
        onboardingSessionNoteIsSample = isUnmodifiedExample;
        onboardingSampleInitialTitle = isUnmodifiedExample ? created.title : null;
        onboardingSampleInitialContent = isUnmodifiedExample ? created.content : '';
        onboardingPracticeStickyId = null;
      }
      if (settings.soundEnabled) {
        playSkinSound(resolvedSkin, 'create');
      }
      await refreshData();
      emitPet({ type: 'note-added' });
      void emitPetSignal('note-added').catch(() => {});
      if (isInWindowPetEnabled && !isDrawerPetHost) {
        void transferInWindowPet('drawer', 'note-added').catch(() => {});
      }
      if (onboardingActive && onboardingStep === 1) {
        completeOnboardingStep(1, '记好啦！这就去试着划掉它', 2, 550);
      }
    } catch (err) {
      showToast(formatErrorMessage(err, '保存待办失败'));
    } finally {
      submittingQuickNote = false;
    }
  }

  function handleQuickKeydown(event: KeyboardEvent): void {
    const recentlyComposed = Date.now() - compositionEndedAt < 40;
    if (
      event.key === 'Tab' &&
      !event.shiftKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.altKey &&
      !event.isComposing &&
      !isComposingInput &&
      event.keyCode !== 229 &&
      quickInlineCalc
    ) {
      event.preventDefault();
      applyQuickInlineCalc();
      return;
    }
    if (
      event.key === 'Enter' &&
      !event.isComposing &&
      !isComposingInput &&
      event.keyCode !== 229 &&
      !recentlyComposed
    ) {
      event.preventDefault();
      void submitQuickNote(event.shiftKey);
    }
  }

  // Drag & drop plain text / URLs onto drawer to create a note
  function handleShellDragOver(event: DragEvent): void {
    if (activePopover !== 'none') return;
    const types = event.dataTransfer?.types;
    if (!types) return;
    if (types.includes('text/plain') || types.includes('text/uri-list')) {
      event.preventDefault();
      isDroppingText = true;
    }
  }

  function handleShellDragLeave(event: DragEvent): void {
    if (event.currentTarget === event.target) {
      isDroppingText = false;
    }
  }

  async function handleShellDrop(event: DragEvent): Promise<void> {
    if (activePopover !== 'none') return;
    isDroppingText = false;
    const raw =
      event.dataTransfer?.getData('text/plain') ||
      event.dataTransfer?.getData('text/uri-list') ||
      '';
    const trimmed = raw.trim();
    if (!trimmed) return;
    event.preventDefault();

    const lines = trimmed
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    const title = (lines[0] ?? trimmed).slice(0, 120);
    const content = lines.length > 1 ? lines.slice(1).join('\n') : '';

    try {
      const created = await createNote({
        title,
        content,
        groupId: selectedGroupId
      });
      if (onboardingActive && onboardingStep === 1) {
        onboardingSessionNoteId = created.id;
        onboardingSessionNoteIsSample = false;
        onboardingSampleInitialTitle = null;
        onboardingSampleInitialContent = '';
        onboardingExampleFilledText = null;
        onboardingPracticeStickyId = null;
      }
      if (settings.soundEnabled) {
        playSkinSound(resolvedSkin, 'create');
      }
      await refreshData();
      emitPet({ type: 'note-added' });
      void emitPetSignal('note-added').catch(() => {});
      if (isInWindowPetEnabled && !isDrawerPetHost) {
        void transferInWindowPet('drawer', 'note-added').catch(() => {});
      }
      if (onboardingActive && onboardingStep === 1) {
        completeOnboardingStep(1, '记好啦！这就去试着划掉它', 2, 550);
      } else {
        showToast('已拖入创建新备忘');
      }
    } catch (err) {
      showToast(formatErrorMessage(err, '拖入创建备忘失败'));
    }
  }

  async function ensureExpandedNoteSavedBeforeSwitch(noteId: string): Promise<boolean> {
    if (expandedNoteId !== noteId) return true;
    const needsSave =
      expandedNoteDirty ||
      Boolean(inlineEditSession?.noteId === noteId && inlineEditSession.conflictMessage) ||
      Boolean(inlineEditSession?.noteId === noteId && inlineEditSession.saveError);
    if (!needsSave) return true;
    if (!activeInlineFlusher) {
      showToast('请先保存或处理当前草稿');
      return false;
    }
    const saved = await activeInlineFlusher({ closeOnSuccess: false });
    if (!saved) {
      showToast('草稿尚未保存成功，已保留编辑内容');
      return false;
    }
    return true;
  }

  // Note operations
  async function handleToggleDone(note: NoteDto): Promise<void> {
    const saved = await ensureExpandedNoteSavedBeforeSwitch(note.id);
    if (!saved) return;

    if (!note.isDone) {
      completingNoteId = note.id;
      if (completingTimer) clearTimeout(completingTimer);
      completingTimer = setTimeout(() => {
        if (completingNoteId === note.id) {
          completingNoteId = null;
        }
      }, 600);
    }
    try {
      const updated = await toggleNoteDone(note.id);
      if (expandedNoteId === note.id) {
        expandedNoteId = null;
        inlineEditSession = null;
      }
      const rolledRecurring =
        !note.isDone &&
        Boolean(note.remindRepeat) &&
        !updated.isDone &&
        updated.remindAt !== note.remindAt;
      const isCompletedAction = updated.isDone || rolledRecurring;
      const isOnboardingCompleteStep =
        onboardingActive &&
        onboardingStep === 2 &&
        onboardingSessionNoteId === note.id &&
        isCompletedAction;
      if (rolledRecurring) {
        triggerCelebration();
        if (settings.soundEnabled) playSkinSound(resolvedSkin, 'check');
        if (!isOnboardingCompleteStep) {
          const nextTimeText = updated.remindAt
            ? formatShortDateTime(updated.remindAt, Date.now())
            : '下个周期';
          showToast(`已完成今日打卡，已顺延至 ${nextTimeText}`);
        }
      } else if (updated.isDone) {
        triggerCelebration();
        if (settings.soundEnabled) playSkinSound(resolvedSkin, 'check');
        if (!isOnboardingCompleteStep) {
          showToast(`已完成「${note.title.slice(0, 14)}」`, {
            undoLabel: '撤回',
            onUndo: async () => {
              await toggleNoteDone(note.id);
              await refreshData();
            }
          });
        }
      } else if (settings.soundEnabled) {
        playSkinSound(resolvedSkin, 'uncheck');
      }
      await refreshData();
      if (isCompletedAction) {
        const remaining = notes.filter((n) => !n.isArchived && !n.isDone).length;
        emitPet({ type: 'note-completed', remaining });
        void emitPetSignal('note-completed', remaining).catch(() => {});
        if (isInWindowPetEnabled && !isDrawerPetHost) {
          void transferInWindowPet('drawer', 'note-completed').catch(() => {});
        }
        if (remaining === 0) {
          emitPet({ type: 'all-done' });
          void emitPetSignal('all-done').catch(() => {});
        }
      }
      if (isOnboardingCompleteStep) {
        completeOnboardingStep(2, '划掉啦，清爽！', 3, 620);
      }
    } catch (err) {
      showToast(formatErrorMessage(err, '更新完成状态失败'));
    }
  }

  async function handleUpdateNote(input: UpdateNoteInput): Promise<NoteDto> {
    try {
      const updated = await updateNote(input);
      if (
        onboardingSessionNoteIsSample &&
        onboardingSessionNoteId === updated.id &&
        onboardingSampleInitialTitle !== null &&
        (updated.title !== onboardingSampleInitialTitle ||
          updated.content !== onboardingSampleInitialContent)
      ) {
        onboardingSessionNoteIsSample = false;
        onboardingPracticeStickyId = null;
      }
      await refreshData();
      return updated;
    } catch (err) {
      if (isNoteConflictError(err)) {
        void refreshData().catch(() => {});
      }
      throw err;
    }
  }

  async function handleTearOffNote(note: NoteDto): Promise<void> {
    try {
      const sticky = await openStickyWindow({ targetType: 'note', targetId: note.id });
      if (onboardingActive && onboardingStep === 3 && onboardingSessionNoteId === note.id) {
        if (onboardingSessionNoteIsSample) {
          onboardingPracticeStickyId = sticky.id;
        }
        completeOnboardingStep(3, '已钉到桌面！点便签右上角 × 随时收回', 4, 760);
        return;
      }
      showToast('已撕出为桌面便签');
    } catch (err) {
      showToast(formatErrorMessage(err, '打开桌面便签失败'));
    }
  }

  async function handleTearOffGroup(group: GroupDto): Promise<void> {
    try {
      await openStickyWindow({ targetType: 'group', targetId: group.id });
      showToast(`已撕出「${group.name}」分组便签`);
    } catch (err) {
      showToast(formatErrorMessage(err, '打开分组便签失败'));
    }
  }

  async function handlePinCurrentList(): Promise<void> {
    try {
      const targetType = selectedGroupId ? 'group' : 'list';
      const targetId = selectedGroupId ?? 'all';
      await openStickyWindow({ targetType, targetId });
      const groupName = selectedGroupId ? groupMap.get(selectedGroupId)?.name : null;
      showToast(groupName ? `已将「${groupName}」列表钉在桌面` : '已将当前待办列表钉在桌面');
    } catch (err) {
      showToast(formatErrorMessage(err, '将列表钉在桌面失败'));
    }
  }

  async function handlePinQuickCompose(): Promise<void> {
    try {
      await openStickyWindow({ targetType: 'compose', targetId: 'quick' });
      showToast('已将极速输入框钉在桌面');
    } catch (err) {
      showToast(formatErrorMessage(err, '将极速输入框钉在桌面失败'));
    }
  }

  async function handlePinMenubar(note: NoteDto): Promise<void> {
    try {
      const nextId = note.isMenubarPinned ? null : note.id;
      await pinNoteToMenubar(nextId);
      await refreshData();
      showToast(nextId ? '已钉在菜单栏顶部' : '已取消菜单栏置顶');
    } catch (err) {
      showToast(formatErrorMessage(err, '更新菜单栏置顶失败'));
    }
  }

  async function handlePinTop(note: NoteDto): Promise<void> {
    const saved = await ensureExpandedNoteSavedBeforeSwitch(note.id);
    if (!saved) return;
    try {
      await updateNote({ id: note.id, isPinned: !note.isPinned });
      await refreshData();
    } catch (err) {
      showToast(formatErrorMessage(err, '更新置顶状态失败'));
    }
  }

  async function handleTogglePrivate(note: NoteDto, nextPrivate: boolean): Promise<void> {
    const saved = await ensureExpandedNoteSavedBeforeSwitch(note.id);
    if (!saved) return;
    try {
      await updateNote(buildNotePrivacyPatch(note, nextPrivate));
      await refreshData();
      showToast(nextPrivate ? '已开启隐私遮罩（悬停或点击临时查看）' : '已取消隐私遮罩');
    } catch (err) {
      showToast(formatErrorMessage(err, '更新隐私遮罩失败'));
    }
  }

  async function handleArchiveNote(note: NoteDto): Promise<void> {
    try {
      await setNoteArchived(note.id, true);
      if (expandedNoteId === note.id) {
        expandedNoteId = null;
        inlineEditSession = null;
        inlineEditSaving = false;
      }
      await refreshData();
      showToast('已移入历史归档', {
        undoLabel: '撤回',
        onUndo: async () => {
          try {
            await setNoteArchived(note.id, false);
            await refreshData();
          } catch (err) {
            showToast(formatErrorMessage(err, '撤回归档失败'));
          }
        }
      });
    } catch (err) {
      showToast(formatErrorMessage(err, '归档备忘失败'));
    }
  }

  async function handleDeleteNote(note: NoteDto): Promise<void> {
    try {
      await deleteNote(note.id);
      if (expandedNoteId === note.id) {
        expandedNoteId = null;
        inlineEditSession = null;
        inlineEditSaving = false;
      }
      await refreshData();
      emitPet({ type: 'note-deleted' });
      showToast(`已删除「${note.title.slice(0, 14)}」`, {
        undoLabel: '撤回',
        onUndo: async () => {
          try {
            await restoreNote(note.id);
            await refreshData();
          } catch (err) {
            showToast(formatErrorMessage(err, '撤回删除失败'));
          }
        }
      });
    } catch (err) {
      showToast(formatErrorMessage(err, '删除备忘失败'));
    }
  }

  async function handleCreateGroup(): Promise<void> {
    const name = newGroupName.trim();
    if (!name) return;
    try {
      const created = await createGroup({ name, color: newGroupColor });
      newGroupName = '';
      activePopover = 'none';
      selectedGroupId = created.id;
      await refreshData();
    } catch (err) {
      showToast(formatErrorMessage(err, '新建分组失败'));
    }
  }

  function openEditGroupPopover(group: GroupDto): void {
    editingGroupId = group.id;
    editGroupName = group.name;
    editGroupColor = group.color;
    editGroupDeleteArmed = false;
    activePopover = 'edit-group';
    queueMicrotask(() => {
      editGroupInputEl?.focus();
      editGroupInputEl?.select();
    });
  }

  async function handleSaveEditGroup(): Promise<void> {
    if (!editingGroupId) return;
    const name = editGroupName.trim();
    if (!name) return;
    try {
      await updateGroup({
        id: editingGroupId,
        name,
        color: editGroupColor
      });
      activePopover = 'none';
      editingGroupId = null;
      editGroupDeleteArmed = false;
      await refreshData();
      showToast(`已更新分组「${name}」`);
    } catch (err) {
      showToast(formatErrorMessage(err, '更新分组失败'));
    }
  }

  async function handleDeleteGroup(group: GroupDto): Promise<void> {
    try {
      await deleteGroup(group.id);
      if (selectedGroupId === group.id) selectedGroupId = null;
      if (editingGroupId === group.id) {
        editingGroupId = null;
        editGroupDeleteArmed = false;
        if (activePopover === 'edit-group') activePopover = 'none';
      }
      await refreshData();
      showToast(`已移除分组「${group.name}」`);
    } catch (err) {
      showToast(formatErrorMessage(err, '删除分组失败'));
    }
  }

  async function handleRestoreFromArchive(note: NoteDto): Promise<void> {
    try {
      await setNoteArchived(note.id, false);
      await refreshData();
      showToast('已恢复到主清单');
    } catch (err) {
      showToast(formatErrorMessage(err, '恢复备忘失败'));
    }
  }

  function switchNav(next: DrawerNavMode): void {
    cancelClipboardPeekCollapse();
    openRowMenuNoteId = null;
    if (activePopover !== 'none') {
      activePopover = 'none';
    }
    if (next !== 'list') {
      expandedNoteId = null;
      inlineEditSession = null;
      inlineEditSaving = false;
      archiveRefreshToken += 1;
    }
    activeNav = next;
    if (next === 'list' && !onboardingActive) {
      queueMicrotask(() => quickInputEl?.focus());
    }
  }

  async function locateAndFocusNote(noteId: string): Promise<void> {
    cancelClipboardPeekCollapse();
    commandPaletteOpen = false;
    activePopover = 'none';
    openRowMenuNoteId = null;
    activeNav = 'list';
    let target = notes.find((n) => n.id === noteId);
    if (!target) {
      await refreshData();
      target = notes.find((n) => n.id === noteId);
    }
    if (!target) {
      showToast('未找到该便签');
      return;
    }
    if (selectedGroupId !== null && target.groupId !== selectedGroupId) {
      selectedGroupId = null;
    }
    if (target.isDone && doneCollapsed) {
      doneCollapsed = false;
    }
    expandedNoteId = target.id;
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        const card = todoListEl?.querySelector<HTMLElement>(
          `[data-note-id="${CSS.escape(target.id)}"]`
        );
        card?.scrollIntoView({
          block: 'center',
          behavior: prefersReducedMotion() ? 'auto' : 'smooth'
        });
      });
    });
  }

  function handleWindowKeydown(event: KeyboardEvent): void {
    if (
      (event.metaKey || event.ctrlKey) &&
      !event.altKey &&
      !event.shiftKey &&
      event.key.toLowerCase() === 'k' &&
      !drawerState.collapsed &&
      !onboardingActive &&
      !updateModalOpen &&
      !whatsNewOpen
    ) {
      event.preventDefault();
      cancelClipboardPeekCollapse();
      openRowMenuNoteId = null;
      commandPaletteOpen = !commandPaletteOpen;
      if (commandPaletteOpen) {
        activePopover = 'none';
      }
      return;
    }
    if (event.key === 'Escape') {
      if (commandPaletteOpen) {
        commandPaletteOpen = false;
      } else if (whatsNewOpen) {
        handleCloseWhatsNew();
      } else if (updateModalOpen && !modalInstallingUpdate) {
        updateModalOpen = false;
      } else if (onboardingActive) {
        handleOnboardingSkip();
      } else if (activePopover !== 'none') {
        activePopover = 'none';
      } else if (openRowMenuNoteId !== null) {
        openRowMenuNoteId = null;
      } else if (expandedNoteId !== null) {
        expandedNoteId = null;
        inlineEditSession = null;
      } else if (activeNav !== 'list') {
        activeNav = 'list';
      }
    }
  }

  let lastClipboardToastSig = '';
  let lastClipboardToastAt = 0;

  function scheduleClipboardPeekCollapse(delayMs: number): void {
    cancelClipboardPeekCollapse();
    if (delayMs <= 0) return;
    clipboardPeekCollapseTimer = setTimeout(() => {
      clipboardPeekCollapseTimer = null;
      const allowed = canExecuteClipboardPeekCollapse({
        collapsed: drawerState.collapsed,
        pinned: drawerState.pinned,
        docked: drawerState.docked,
        edgeDockEnabled: settings.drawerEdgeDockEnabled !== false,
        drawerHovered,
        activePopover,
        expandedNoteId,
        openRowMenuNoteId,
        quickInput,
        isComposingInput,
        commandPaletteOpen,
        onboardingActive,
        updateModalOpen,
        whatsNewOpen,
        isDraggingDrawer,
        isResizing,
        expandPhase
      });
      if (allowed) {
        void collapseWithAnimation();
      }
    }, delayMs);
  }

  function handleClipboardCaptured(payload: ClipboardCaptureResultDto): void {
    const sig = `${payload.ok}:${payload.noteId ?? ''}:${payload.kind}:${Boolean(payload.duplicate)}`;
    const now = Date.now();
    if (sig === lastClipboardToastSig && now - lastClipboardToastAt < 800) return;
    lastClipboardToastSig = sig;
    lastClipboardToastAt = now;

    const plan = resolveClipboardFeedbackPlan(payload, {
      pinned: drawerState.pinned,
      docked: drawerState.docked,
      edgeDockEnabled: settings.drawerEdgeDockEnabled !== false
    });

    if (plan.shouldRefresh) {
      void refreshData();
    }
    if (plan.shouldPlaySound && settings.soundEnabled) {
      playSkinSound(resolvedSkin, 'create');
    }

    const noteId = payload.noteId;
    if (plan.actionKind === 'locate' && noteId) {
      showToast(plan.toastMessage, {
        undoLabel: plan.actionLabel ?? '定位',
        durationMs: plan.durationMs,
        onUndo: async () => {
          cancelClipboardPeekCollapse();
          await locateAndFocusNote(noteId);
        }
      });
    } else if (plan.actionKind === 'tearoff' && noteId) {
      showToast(plan.toastMessage, {
        undoLabel: plan.actionLabel ?? '撕到桌面',
        durationMs: plan.durationMs,
        onUndo: async () => {
          cancelClipboardPeekCollapse();
          try {
            await openStickyWindow({ targetType: 'note', targetId: noteId });
            await refreshData();
          } catch (err) {
            showToast(formatErrorMessage(err, '撕出桌面便签失败'));
          }
        }
      });
    } else {
      showToast(plan.toastMessage, { durationMs: plan.durationMs });
    }

    if (plan.shouldSchedulePeekCollapse) {
      scheduleClipboardPeekCollapse(plan.peekCollapseDelayMs);
    }
  }

  function handleCommandPaletteSelectNote(noteId: string): void {
    void locateAndFocusNote(noteId);
  }

  async function handleCommandPaletteAction(
    actionId: CommandPaletteActionId,
    payload?: string
  ): Promise<void> {
    commandPaletteOpen = false;
    activePopover = 'none';
    openRowMenuNoteId = null;
    cancelClipboardPeekCollapse();
    switch (actionId) {
      case 'new-note':
        activeNav = 'list';
        queueMicrotask(() => quickInputEl?.focus());
        return;
      case 'clipboard-capture':
        try {
          const res = await captureClipboardToNote();
          handleClipboardCaptured(res);
        } catch (err) {
          showToast(formatErrorMessage(err, '读取剪贴板失败'));
        }
        return;
      case 'open-compose-sticky':
        await handlePinQuickCompose();
        return;
      case 'open-archive':
        switchNav('history');
        return;
      case 'open-trash':
        switchNav('trash');
        return;
      case 'open-settings-shortcuts':
        openSettingsPopover('shortcuts');
        return;
      case 'open-settings':
        openSettingsPopover('general');
        return;
      case 'restore-click-through':
        await handleRestoreAllClickThrough();
        return;
      case 'toggle-click-through':
        if (clickThroughCount > 0) {
          await handleRestoreAllClickThrough();
        } else if (openStickies.length > 0) {
          try {
            await Promise.all(openStickies.map((s) => setStickyClickThrough(s.id, true)));
            await refreshData();
            showToast(`已将 ${openStickies.length} 个桌面便签切为置顶穿透`);
          } catch (err) {
            showToast(formatErrorMessage(err, '开启穿透失败'));
          }
        } else {
          showToast('当前没有打开的桌面浮窗');
        }
        return;
      case 'toggle-pet-visibility':
        if (settings.petId === 'none') {
          openSettingsPopover('pet');
          showToast('请先在宠物设置中选择一个桌面伙伴');
          return;
        }
        try {
          const nextMode = settings.petFocusMode === 'hidden' ? 'normal' : 'hidden';
          settings = await petSetFocusMode(nextMode);
          showToast(nextMode === 'hidden' ? '已暂时隐藏桌面伙伴' : '已恢复显示桌面伙伴');
        } catch (err) {
          showToast(formatErrorMessage(err, '切换宠物显示失败'));
        }
        return;
      case 'open-pet-hub':
        await handleOpenPetHubFromDrawer();
        return;
      case 'switch-skin':
        if (payload) {
          const ok = await handleUpdateSettings({ skinId: payload as AppSettingsDto['skinId'] });
          if (ok) showToast('已切换皮肤');
        }
        return;
      case 'export-backup':
        try {
          const exported = await exportNotesToFile('json');
          if (exported?.fileName) {
            showToast(`已导出备份：${exported.fileName}`, { durationMs: 3200 });
          }
        } catch (err) {
          showToast(formatErrorMessage(err, '导出备份失败'));
        }
        return;
    }
  }

  function handleWindowMouseDown(event: MouseEvent): void {
    if (activePopover !== 'more' && activePopover !== 'floating') return;
    const target = event.target as Node | null;
    if (!target) return;
    if (
      activePopover === 'more' &&
      (moreMenuEl?.contains(target) || moreBtnEl?.contains(target))
    ) {
      return;
    }
    if (
      activePopover === 'floating' &&
      (floatingMenuEl?.contains(target) || floatingBtnEl?.contains(target))
    ) {
      return;
    }
    activePopover = 'none';
  }

  async function handleToggleStickyClickThrough(sticky: StickyWindowDto): Promise<void> {
    try {
      const next = !sticky.clickThrough;
      const updated = await setStickyClickThrough(sticky.id, next);
      openStickies = openStickies.map((s) => (s.id === updated.id ? updated : s));
      showToast(next ? '已开启置顶穿透（可从托盘/抽屉或快捷键恢复）' : '已恢复窗口交互操作');
    } catch (err) {
      showToast(formatErrorMessage(err, '切换穿透状态失败'));
    }
  }

  async function handleForceShowSticky(sticky: StickyWindowDto): Promise<void> {
    try {
      await forceShowStickyWindow(sticky.id);
      showToast('已临时显示该悬浮便签');
    } catch (err) {
      showToast(formatErrorMessage(err, '显示悬浮便签失败'));
    }
  }

  async function handleUnbindStickyApp(sticky: StickyWindowDto): Promise<void> {
    try {
      const updated = await setStickyBoundApp(sticky.id, null, null);
      openStickies = openStickies.map((s) => (s.id === updated.id ? updated : s));
      showToast('已解除应用绑定，恢复始终显示');
    } catch (err) {
      showToast(formatErrorMessage(err, '解除应用绑定失败'));
    }
  }

  async function handleRestoreAllClickThrough(): Promise<void> {
    try {
      const count = await restoreAllClickThrough();
      await refreshData();
      showToast(count > 0 ? `已恢复 ${count} 个穿透窗口` : '当前没有穿透中的窗口');
    } catch (err) {
      showToast(formatErrorMessage(err, '恢复穿透窗口失败'));
    }
  }

  async function handleOpenPetHubFromDrawer(): Promise<void> {
    try {
      await petOpenHub('status');
    } catch (err) {
      showToast(formatErrorMessage(err, '打开宠物养成中心失败'));
    }
  }

  async function handleRecoverPetFromStealth(): Promise<void> {
    try {
      settings = await petSetFocusMode('normal');
      showToast('已恢复宠物正常显示');
    } catch (err) {
      showToast(formatErrorMessage(err, '恢复宠物显示失败'));
    }
  }

  async function focusEarliestOverdueNote(): Promise<void> {
    if (drawerState.collapsed) {
      try {
        drawerState = await drawerExpand();
      } catch {
        // Continue focusing the note even if drawer expand returns an error in mock mode
      }
    }
    activePopover = 'none';
    openRowMenuNoteId = null;
    cancelClipboardPeekCollapse();
    activeNav = 'list';

    const now = Date.now();
    nowTick = now;
    const overdue = notes
      .filter((n) => !n.isArchived && !n.isDone && n.remindAt !== null && n.remindAt <= now)
      .sort((a, b) => (a.remindAt ?? 0) - (b.remindAt ?? 0));
    const target = overdue[0];
    if (!target) {
      await refreshData();
      showToast('当前没有已到期的提醒待办');
      return;
    }

    if (selectedGroupId !== null && target.groupId !== selectedGroupId) {
      selectedGroupId = null;
    }
    expandedNoteId = target.id;
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        const card = todoListEl?.querySelector<HTMLElement>(
          `[data-note-id="${CSS.escape(target.id)}"]`
        );
        card?.scrollIntoView({ block: 'center', behavior: prefersReducedMotion() ? 'auto' : 'smooth' });
      });
    });
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} onmousedown={handleWindowMouseDown} />

<div
  class="drawer-viewport"
  class:is-left={drawerState.dockSide === 'left'}
  class:is-collapsed={drawerState.collapsed}
>
  {#if drawerState.collapsed}
    <!-- Collapsed 6px edge strip / 36x180 transparent water-drop peek trigger -->
    <button
      bind:this={peekZoneEl}
      type="button"
      class="edge-handle-strip"
      class:is-left={drawerState.dockSide === 'left'}
      class:is-right={drawerState.dockSide === 'right'}
      class:is-peeking={isPeeking}
      class:is-popping={stripPopping}
      class:is-hidden={stripHidden}
      style={!isPeeking ? `--collapsed-strip-width:${collapsedStripWidth}px;` : undefined}
      aria-label="展开 ZMemo 抽屉"
      onmouseenter={handleStripEnter}
      onmousemove={handleStripMove}
      onmouseleave={handleStripLeave}
      onclick={handleStripClick}
    >
      {#if isPeeking}
        <svg
          class="droplet-svg"
          viewBox="0 0 36 180"
          width="36"
          height="180"
          xmlns="http://www.w3.org/2000/svg"
          aria-hidden="true"
        >
          <path class="droplet-body" d={dropletPath} />
          <circle
            class="droplet-sheen"
            cx={drawerState.dockSide === 'right' ? dropletCenterX - 3.6 : dropletCenterX + 3.6}
            cy={dropletClampedY - 4.2}
            r="2.4"
          />
          {#if totalActiveCount > 0}
            <text
              class="droplet-count"
              x={dropletCenterX}
              y={dropletClampedY + 0.5}
              text-anchor="middle"
              dominant-baseline="central"
            >
              {dropletBadgeText}
            </text>
          {:else}
            <circle
              class="droplet-idle-dot"
              cx={dropletCenterX}
              cy={dropletClampedY}
              r="3"
            />
          {/if}
        </svg>
      {:else}
        <span class="edge-glow-bar" aria-hidden="true"></span>
        {#if totalActiveCount > 0}
          <span class="edge-unread-dot" aria-hidden="true"></span>
        {/if}
      {/if}
    </button>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      bind:this={shellEl}
      class="drawer-shell skin-surface"
      class:is-dropping={isDroppingText}
      class:is-expanding={expandPhase === 'expanding'}
      class:is-collapsing={expandPhase === 'collapsing'}
      class:is-dimmed={effectiveDrawerOpacity < 100}
      class:is-resizing={isResizing}
      class:has-east-resize={hasEastResize}
      class:is-dock-left={drawerState.dockSide === 'left'}
      class:is-dock-right={drawerState.dockSide === 'right'}
      class:is-dock-prox-left={dockProxSide === 'left' && (dockProxStrength > 0 || dockSnapped)}
      class:is-dock-prox-right={dockProxSide === 'right' && (dockProxStrength > 0 || dockSnapped)}
      class:is-dock-snapped={dockSnapped}
      style={`--droplet-origin-y:${expandOriginY}px;--droplet-reveal-radius:${expandRevealRadius}px;--dock-prox-strength:${dockProxStrength.toFixed(3)};--preview-drawer-w:${settings.drawerWidth ?? 348}px;--preview-drawer-h:${settings.drawerHeight ?? 580}px;`}
      style:opacity={effectiveDrawerOpacity / 100}
      onmouseenter={handleDrawerEnter}
      onmouseleave={handleDrawerLeave}
      onmousemove={handleShellMouseMove}
      oncontextmenu={handleShellContextMenu}
      ondragover={handleShellDragOver}
      ondragleave={handleShellDragLeave}
      ondrop={handleShellDrop}
    >
      {#if dockProxSide !== null && (dockProxStrength > 0 || dockSnapped)}
        <div
          class="dock-fusion-rim"
          class:is-left={dockProxSide === 'left'}
          class:is-right={dockProxSide === 'right'}
          class:is-snapped={dockSnapped}
          aria-hidden="true"
        ></div>
      {/if}

      <SkinDecorations
        skinId={resolvedSkin}
        customStickerDataUrl={settings.customStickerDataUrl}
        customStickerLabel={settings.customStickerLabel}
        hideMascot={hideSkinMascot}
      />

      <!-- Hero Header & Collapsed 3-Button Toolbar -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <header
        bind:this={headerEl}
        class="drawer-header"
        class:is-dragging={isDraggingDrawer}
        onpointerdown={handleHeaderPointerDown}
        onpointermove={handleHeaderPointerMove}
        onpointerup={(e) => void finishHeaderDrag(e)}
        onpointercancel={(e) => void finishHeaderDrag(e)}
      >
        <div
          class="drawer-hero"
          title={drawerState.docked
            ? '拖动移出边缘即可自由悬浮，拖向左右外缘可切换吸附'
            : '自由悬浮中 · 拖向屏幕左右外缘即可重新贴边吸附'}
        >
          <div class="hero-main">
            {#if heroActiveCount > 0}
              <span class="hero-count">{heroActiveCount}</span>
              <span class="hero-label">项待办</span>
            {:else if heroDoneCount > 0}
              <span class="hero-label is-all-done">全部完成</span>
            {:else}
              <span class="hero-count">0</span>
              <span class="hero-label">项待办</span>
            {/if}
          </div>
          <div class="hero-date">{heroDateText}</div>
        </div>

        <div class="header-tools">
          {#if isPetStealthMode}
            <button
              type="button"
              class="tool-btn is-pet-summon"
              title={settings.petFocusMode === 'hidden'
                ? '宠物专注隐身中 · 点击恢复显示'
                : '宠物半透明防误触中 · 点击恢复正常互动'}
              aria-label="恢复宠物正常显示"
              onclick={() => void handleRecoverPetFromStealth()}
            >
              <svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true">
                <path d={ICONS.paw} />
              </svg>
            </button>
          {/if}

          {#if showSummonPetBtn}
            <button
              type="button"
              class="tool-btn is-pet-summon"
              title="宠物正在其他窗口串门 · 点击唤回主列表"
              aria-label="唤回桌面宠物到主列表"
              onclick={() => void transferInWindowPet('drawer', 'summon').catch(() => {})}
            >
              <svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true">
                <path d={ICONS.paw} />
              </svg>
            </button>
          {/if}

          {#if showFloatingManagerBtn}
            <button
              bind:this={floatingBtnEl}
              type="button"
              class="tool-btn is-floating-mgr"
              class:is-active={activePopover === 'floating' || clickThroughCount > 0}
              title={clickThroughCount > 0
                ? `桌面浮窗管理（${clickThroughCount} 个穿透中 · 点击一键恢复）`
                : `桌面浮窗管理（已打开 ${openStickies.length} 个桌面窗口）`}
              aria-label="桌面浮窗与穿透管理"
              aria-haspopup="menu"
              aria-expanded={activePopover === 'floating'}
              onclick={() => {
                activePopover = activePopover === 'floating' ? 'none' : 'floating';
                if (activePopover === 'floating') {
                  void refreshData();
                }
              }}
            >
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={clickThroughCount > 0 ? ICONS.clickThrough : ICONS.floatingWindows} />
              </svg>
              {#if clickThroughCount > 0}
                <span class="floating-ct-badge" aria-hidden="true">{clickThroughCount}</span>
              {/if}
            </button>
          {/if}

          <button
            type="button"
            class="tool-btn"
            class:is-active={drawerState.pinned}
            title={!drawerState.docked
              ? drawerState.pinned
                ? '自由悬浮中（已开启钉住 · 重新贴边后仍保持展开）'
                : '自由悬浮中（移开不会收起 · 点击预设贴边钉住）'
              : drawerState.pinned
                ? '已钉住 · 点击恢复贴边自动收起'
                : '钉住抽屉（未钉住时鼠标移开自动贴边收起）'}
            aria-label={drawerState.pinned ? '取消钉住抽屉' : '钉住抽屉'}
            onclick={() => void togglePinned()}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.pin} />
            </svg>
          </button>

          <button
            bind:this={collapseBtnEl}
            type="button"
            class="tool-btn"
            title={settings.drawerEdgeDockEnabled === false
              ? '隐藏到托盘'
              : drawerState.docked
                ? '贴边收起'
                : '重新贴边并收起'}
            aria-label={settings.drawerEdgeDockEnabled === false
              ? '隐藏到托盘'
              : drawerState.docked
                ? '贴边收起'
                : '重新贴边并收起'}
            onclick={() => void collapseNow()}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={drawerState.dockSide === 'right' ? ICONS.collapseRight : ICONS.collapseLeft} />
            </svg>
          </button>

          <button
            bind:this={moreBtnEl}
            type="button"
            class="tool-btn"
            class:is-active={activePopover === 'more'}
            title={updateCheck?.available && updateCheck.version
              ? `更多（发现新版本 v${updateCheck.version}）`
              : '更多'}
            aria-label="更多"
            aria-haspopup="menu"
            aria-expanded={activePopover === 'more'}
            onclick={() => {
              activePopover = activePopover === 'more' ? 'none' : 'more';
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true">
              <path d={ICONS.more} />
            </svg>
            {#if updateCheck?.available}
              <span class="update-dot" aria-hidden="true"></span>
            {/if}
          </button>
        </div>
      </header>

      <!-- Header Mascot / Pixel HUD Accent -->
      <SkinHeaderAccent
        skinId={resolvedSkin}
        {celebrating}
        doneCount={totalDoneCount}
        totalCount={totalUnarchivedCount}
        hideMascot={hideSkinMascot}
      />

      <!-- Unified 3-Segment Top Navigation -->
      <div class="drawer-nav-bar" role="tablist" aria-label="主视图切换">
        <button
          type="button"
          role="tab"
          aria-selected={activeNav === 'list'}
          class="drawer-nav-pill"
          class:is-active={activeNav === 'list'}
          onclick={() => switchNav('list')}
        >
          <span>待办</span>
          {#if totalActiveCount > 0}
            <span class="drawer-nav-badge">{totalActiveCount > 99 ? '99+' : totalActiveCount}</span>
          {/if}
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={activeNav === 'history'}
          class="drawer-nav-pill"
          class:is-active={activeNav === 'history'}
          onclick={() => switchNav('history')}
        >
          <span>历史</span>
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={activeNav === 'trash'}
          class="drawer-nav-pill"
          class:is-active={activeNav === 'trash'}
          onclick={() => switchNav('trash')}
        >
          <span>回收站</span>
          {#if trashCount > 0}
            <span class="drawer-nav-badge is-trash">{trashCount > 99 ? '99+' : trashCount}</span>
          {/if}
        </button>
      </div>

      {#if activeNav === 'history' || activeNav === 'trash'}
        <ArchiveView
          mode={activeNav}
          {groups}
          refreshToken={archiveRefreshToken}
          {nowTick}
          onrestore={handleRestoreFromArchive}
          ondelete={handleDeleteNote}
          onchanged={refreshData}
          ontrashcountchange={(count) => {
            trashCount = count;
          }}
          onnotify={(msg) => showToast(msg)}
        />
      {:else}
        <!-- Color-Dot Group Bar -->
        <div class="group-bar" role="tablist" aria-label="轻色点分组">
          <button
            type="button"
            role="tab"
            aria-selected={selectedGroupId === null}
            class="group-chip"
            class:is-active={selectedGroupId === null}
            onclick={() => {
              selectedGroupId = null;
            }}
          >
            全部
          </button>

          {#each groups as group (group.id)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="group-chip-wrap"
              class:is-active={selectedGroupId === group.id}
              title={`点击筛选「${group.name}」 · 右键编辑名称与颜色`}
              oncontextmenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                openEditGroupPopover(group);
              }}
            >
              <button
                type="button"
                role="tab"
                aria-selected={selectedGroupId === group.id}
                class="group-chip-btn"
                onclick={() => {
                  selectedGroupId = group.id;
                }}
              >
                <span class="group-dot" style={`background:${group.color}`}></span>
                <span class="group-name">{group.name}</span>
              </button>

              <span class="group-hover-ops">
                <button
                  type="button"
                  class="group-op-btn"
                  title={`撕出「${group.name}」为桌面便签`}
                  onclick={(e) => {
                    e.stopPropagation();
                    void handleTearOffGroup(group);
                  }}
                >
                  <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                    <path d={ICONS.tearOff} />
                  </svg>
                </button>
                <button
                  type="button"
                  class="group-op-btn is-danger"
                  title={`删除「${group.name}」分组`}
                  onclick={(e) => {
                    e.stopPropagation();
                    void handleDeleteGroup(group);
                  }}
                >
                  <svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
                    <path d={ICONS.close} />
                  </svg>
                </button>
              </span>
            </div>
          {/each}

          <button
            type="button"
            class="group-add-btn"
            class:is-active={activePopover === 'new-group'}
            title="新建色点分组"
            onclick={() => {
              activePopover = activePopover === 'new-group' ? 'none' : 'new-group';
            }}
          >
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              <path d={ICONS.plus} />
            </svg>
          </button>

          <button
            type="button"
            class="group-pin-list-btn"
            title="将当前列表钉在桌面"
            aria-label="将当前列表钉在桌面"
            onclick={() => void handlePinCurrentList()}
          >
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.tearOff} />
            </svg>
          </button>
        </div>

        {#if activePopover === 'new-group'}
          <div class="new-group-bar" transition:slide={{ duration: motionDuration(160), easing: cubicOut }}>
            <input
              type="text"
              class="new-group-input"
              maxlength="12"
              placeholder="新分组名称…"
              bind:value={newGroupName}
              onkeydown={(e) => {
                if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
                  e.preventDefault();
                  void handleCreateGroup();
                } else if (e.key === 'Escape') {
                  activePopover = 'none';
                }
              }}
            />
            <div class="color-dot-picker">
              {#each GROUP_COLOR_PRESETS as color (color)}
                <button
                  type="button"
                  class="color-dot-opt"
                  class:is-picked={newGroupColor === color}
                  style={`background:${color}`}
                  aria-label={`选择颜色 ${color}`}
                  onclick={() => {
                    newGroupColor = color;
                  }}
                ></button>
              {/each}
            </div>
            <button
              type="button"
              class="new-group-confirm"
              onclick={() => void handleCreateGroup()}
            >
              添加
            </button>
          </div>
        {:else if activePopover === 'edit-group' && editingGroupId}
          {@const targetEditingGroup = groupMap.get(editingGroupId)}
          {#if targetEditingGroup}
            <div class="new-group-bar is-edit-group" transition:slide={{ duration: motionDuration(160), easing: cubicOut }}>
              <input
                bind:this={editGroupInputEl}
                type="text"
                class="new-group-input"
                maxlength="12"
                placeholder="分组名称…"
                bind:value={editGroupName}
                onkeydown={(e) => {
                  if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
                    e.preventDefault();
                    void handleSaveEditGroup();
                  } else if (e.key === 'Escape') {
                    activePopover = 'none';
                    editingGroupId = null;
                    editGroupDeleteArmed = false;
                  }
                }}
              />
              <div class="color-dot-picker">
                {#each GROUP_COLOR_PRESETS as color (color)}
                  <button
                    type="button"
                    class="color-dot-opt"
                    class:is-picked={editGroupColor === color}
                    style={`background:${color}`}
                    aria-label={`选择颜色 ${color}`}
                    onclick={() => {
                      editGroupColor = color;
                    }}
                  ></button>
                {/each}
              </div>
              <div class="edit-group-actions">
                <button
                  type="button"
                  class="new-group-confirm"
                  onclick={() => void handleSaveEditGroup()}
                >
                  保存
                </button>
                <button
                  type="button"
                  class="edit-group-delete-btn"
                  class:is-armed={editGroupDeleteArmed}
                  onclick={() => {
                    if (!editGroupDeleteArmed) {
                      editGroupDeleteArmed = true;
                      return;
                    }
                    void handleDeleteGroup(targetEditingGroup);
                  }}
                >
                  {editGroupDeleteArmed ? '确认删除' : '删除'}
                </button>
                <button
                  type="button"
                  class="edit-group-cancel-btn"
                  onclick={() => {
                    activePopover = 'none';
                    editingGroupId = null;
                    editGroupDeleteArmed = false;
                  }}
                >
                  取消
                </button>
              </div>
            </div>
          {/if}
        {/if}

        <!-- Quiet Zero-Friction Quick Input -->
        <div
          bind:this={quickComposeEl}
          class="quick-compose"
          class:is-picker-open={quickGroupPickerOpen}
          class:is-onboarding-step1={onboardingActive && onboardingStep === 1 && activeNav === 'list'}
        >
          {#if resolvedSkin === 'cyber-neon'}
            <span class="compose-prefix" aria-hidden="true">&gt;_</span>
          {/if}
          <GroupPicker
            {groups}
            value={quickGroupId}
            noneLabel="默认收件箱"
            onopenchange={(open) => {
              quickGroupPickerOpen = open;
            }}
            onchange={(groupId) => {
              quickGroupOverride = { forTab: selectedGroupId, groupId };
              queueMicrotask(() => quickInputEl?.focus());
            }}
          />
          <input
            bind:this={quickInputEl}
            type="text"
            class="quick-input"
            bind:value={quickInput}
            placeholder={quickGroupId && groupMap.get(quickGroupId)
              ? `记到「${groupMap.get(quickGroupId)?.name}」`
              : '记一条，回车保存'}
            oncompositionstart={() => {
              isComposingInput = true;
            }}
            oncompositionend={() => {
              isComposingInput = false;
              compositionEndedAt = Date.now();
            }}
            oninput={handleQuickInput}
            onkeydown={handleQuickKeydown}
          />
          {#if quickInput.trim()}
            <button
              type="button"
              class="quick-submit-btn"
              onclick={() => void submitQuickNote()}
            >
              ↵
            </button>
          {/if}
          <button
            type="button"
            class="quick-pin-btn"
            title="将极速输入框钉在桌面"
            aria-label="将极速输入框钉在桌面"
            onclick={() => void handlePinQuickCompose()}
          >
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.pin} />
            </svg>
          </button>
        </div>

        {#if quickInlineCalc}
          <div class="quick-parse-bar is-calc-bar" aria-live="polite">
            <span class="quick-parse-label">计算</span>
            <button
              type="button"
              class="quick-parse-chip is-accent is-calc-btn"
              title="按 Tab 或点击填入计算结果"
              onclick={applyQuickInlineCalc}
            >
              = {quickInlineCalc.formatted}（Tab 填入）
            </button>
          </div>
        {/if}

        {#if showQuickParseBar}
          <div class="quick-parse-bar" aria-live="polite">
            <span class="quick-parse-label">识别</span>
            {#if quickParsed.remindAt !== null}
              <span class="quick-parse-chip is-accent">
                {formatShortDateTime(quickParsed.remindAt, quickParseNow)}
              </span>
            {/if}
            {#if quickParsed.remindRepeat}
              <span class="quick-parse-chip is-accent">
                ↻ {formatRemindRepeatLabel(quickParsed.remindRepeat)}
              </span>
            {/if}
            {#if quickParsed.groupName}
              <span class="quick-parse-chip">
                <span
                  class="dot"
                  style={`background:${quickParsed.groupColor ?? 'var(--accent)'}`}
                ></span>
                {quickParsed.groupName}
              </span>
            {/if}
            <button
              type="button"
              class="quick-parse-raw-btn"
              title="按原文本保存，不提取时间/分组（也可按 Shift+Enter）"
              onclick={() => {
                quickParseBypassed = true;
                quickInputEl?.focus();
              }}
            >
              × 按原文
            </button>
          </div>
        {/if}

        {#snippet renderTodoItem(note: NoteDto, showArchive: boolean)}
          <TodoItem
            {note}
            group={note.groupId ? groupMap.get(note.groupId) : undefined}
            {groups}
            skinId={resolvedSkin}
            {nowTick}
            expanded={expandedNoteId === note.id}
            draftSession={expandedNoteId === note.id ? inlineEditSession : null}
            ondraftsessionchange={(session) => {
              if (expandedNoteId === note.id) {
                inlineEditSession = session;
              }
            }}
            onregisterflusher={registerInlineFlusher}
            onsavingchange={(savingState) => {
              if (expandedNoteId === note.id) {
                inlineEditSaving = savingState;
              }
            }}
            onexpand={(id) => {
              cancelClipboardPeekCollapse();
              openRowMenuNoteId = null;
              if (id !== expandedNoteId) {
                inlineEditSession = null;
                inlineEditSaving = false;
              }
              expandedNoteId = id;
              if (id === null) {
                inlineEditSession = null;
                inlineEditSaving = false;
              }
            }}
            menuOpen={openRowMenuNoteId === note.id}
            onmenuopenchange={(open) => {
              if (open) {
                cancelClipboardPeekCollapse();
                openRowMenuNoteId = note.id;
              } else if (openRowMenuNoteId === note.id) {
                openRowMenuNoteId = null;
              }
            }}
            ontoggle={(n) => void handleToggleDone(n)}
            onupdate={handleUpdateNote}
            ontearoff={(n) => void handleTearOffNote(n)}
            onpinmenubar={(n) => void handlePinMenubar(n)}
            onpintop={(n) => void handlePinTop(n)}
            ontoggleprivate={(n, next) => void handleTogglePrivate(n, next)}
            onarchive={showArchive ? (n) => void handleArchiveNote(n) : undefined}
            ondelete={(n) => void handleDeleteNote(n)}
            onrowhover={handleTodoRowHover}
            suppressTearoffTip={onboardingActive}
            onboardingMode={getTodoOnboardingMode(note.id)}
          />
        {/snippet}

        <!-- Todo List -->
        <main
          bind:this={todoListEl}
          class="todo-list zm-scroll"
          onscroll={() => {
            maybeLoadMoreTodoList();
            if (onboardingActive) scheduleOnboardingMeasure(false);
          }}
        >
          {#if activeNotes.length === 0 && doneNotes.length === 0}
            <div class="empty-state">
              <div class="empty-title">此刻轻装上阵</div>
              <div class="empty-sub">在上方输入后回车，或直接把文字 / 链接拖进抽屉</div>
            </div>
          {:else}
            {#if pinnedActiveNotes.length > 0}
              <section class="day-group is-pinned-group" aria-label="置顶待办">
                {#if activeDayGroups.length > 0}
                  <div class="day-group-head is-pinned">
                    <span class="day-group-primary">置顶</span>
                    <span class="day-group-line" aria-hidden="true"></span>
                    <span class="day-group-count">{pinnedActiveNotes.length}</span>
                  </div>
                {/if}
                {#each pinnedActiveNotes as note, idx (note.id)}
                  <div
                    class="todo-card"
                    data-note-id={note.id}
                    class:is-done={note.isDone}
                    class:is-expanded={expandedNoteId === note.id}
                    class:is-menu-open={openRowMenuNoteId === note.id}
                    class:is-onboarding-target={getTodoOnboardingMode(note.id) !== 'none'}
                    class:is-cascading={cascadeAnimating}
                    style={cascadeAnimating ? `--cascade-delay:${Math.min(idx, 4) * 30}ms` : undefined}
                    animate:flip={{ duration: motionDuration(200), easing: cubicOut }}
                    in:slide={{ duration: motionDuration(180), easing: cubicOut }}
                    out:slide={{
                      duration: motionDuration(180),
                      delay: completingNoteId === note.id ? motionDuration(160) : 0,
                      easing: cubicOut
                    }}
                  >
                    {@render renderTodoItem(note, false)}
                  </div>
                {/each}
              </section>
            {/if}

            {#each activeDayGroups as dayGroup (dayGroup.dayKey)}
              <section class="day-group" aria-label={dayGroup.primary}>
                <div class="day-group-head" class:is-today={dayGroup.isToday}>
                  <span class="day-group-primary">{dayGroup.primary}</span>
                  {#if dayGroup.secondary}
                    <span class="day-group-secondary">{dayGroup.secondary}</span>
                  {/if}
                  <span class="day-group-line" aria-hidden="true"></span>
                  <span class="day-group-count">{activeDayTotalCounts.get(dayGroup.dayKey) ?? dayGroup.items.length}</span>
                </div>
                {#each dayGroup.items as note, idx (note.id)}
                  <div
                    class="todo-card"
                    data-note-id={note.id}
                    class:is-done={note.isDone}
                    class:is-expanded={expandedNoteId === note.id}
                    class:is-menu-open={openRowMenuNoteId === note.id}
                    class:is-onboarding-target={getTodoOnboardingMode(note.id) !== 'none'}
                    class:is-cascading={cascadeAnimating}
                    style={cascadeAnimating ? `--cascade-delay:${Math.min(idx, 4) * 30}ms` : undefined}
                    animate:flip={{ duration: motionDuration(200), easing: cubicOut }}
                    in:slide={{ duration: motionDuration(180), easing: cubicOut }}
                    out:slide={{
                      duration: motionDuration(180),
                      delay: completingNoteId === note.id ? motionDuration(160) : 0,
                      easing: cubicOut
                    }}
                  >
                    {@render renderTodoItem(note, false)}
                  </div>
                {/each}
              </section>
            {/each}

            {#if remainingActiveCount > 0}
              <button
                type="button"
                class="list-load-more-btn"
                onclick={() => {
                  activeRenderLimit += ACTIVE_PAGE_SIZE;
                }}
              >
                加载更多待办（剩余 {remainingActiveCount} 条）
              </button>
            {/if}

            {#if doneNotes.length > 0}
              <section
                class="done-section"
                in:fade={{
                  duration: motionDuration(180),
                  delay: completingNoteId ? motionDuration(280) : 0
                }}
                out:fade={{ duration: motionDuration(140) }}
              >
                <button
                  type="button"
                  class="done-toggle-btn"
                  onclick={() => {
                    doneCollapsed = !doneCollapsed;
                  }}
                >
                  <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                    <path d={doneCollapsed ? ICONS.chevronRight : ICONS.chevronDown} />
                  </svg>
                  <span>已完成 ({doneNotes.length})</span>
                </button>

                {#if !doneCollapsed}
                  <div
                    class="done-items"
                    transition:slide={{ duration: motionDuration(180), easing: cubicOut }}
                  >
                    {#each doneDayGroups as dayGroup (dayGroup.dayKey)}
                      <section class="day-group is-done-group" aria-label={`已完成 ${dayGroup.primary}`}>
                        {#if doneDayGroups.length > 1 || !dayGroup.isToday}
                          <div class="day-group-head is-done-head" class:is-today={dayGroup.isToday}>
                            <span class="day-group-primary">{dayGroup.primary}</span>
                            {#if dayGroup.secondary}
                              <span class="day-group-secondary">{dayGroup.secondary}</span>
                            {/if}
                            <span class="day-group-line" aria-hidden="true"></span>
                            <span class="day-group-count">{doneDayTotalCounts.get(dayGroup.dayKey) ?? dayGroup.items.length}</span>
                          </div>
                        {/if}
                        {#each dayGroup.items as note, idx (note.id)}
                          <div
                            class="todo-card"
                            data-note-id={note.id}
                            class:is-done={note.isDone}
                            class:is-expanded={expandedNoteId === note.id}
                            class:is-menu-open={openRowMenuNoteId === note.id}
                            class:is-onboarding-target={getTodoOnboardingMode(note.id) !== 'none'}
                            class:is-cascading={cascadeAnimating}
                            style={cascadeAnimating
                              ? `--cascade-delay:${Math.min(activeNotes.length + idx, 4) * 30}ms`
                              : undefined}
                            animate:flip={{ duration: motionDuration(200), easing: cubicOut }}
                            in:slide={{
                              duration: motionDuration(180),
                              delay: completingNoteId === note.id ? motionDuration(300) : 0,
                              easing: cubicOut
                            }}
                            out:slide={{ duration: motionDuration(160), easing: cubicOut }}
                          >
                            {@render renderTodoItem(note, true)}
                          </div>
                        {/each}
                      </section>
                    {/each}
                    {#if remainingDoneCount > 0}
                      <button
                        type="button"
                        class="list-load-more-btn"
                        onclick={() => {
                          doneRenderLimit += DONE_PAGE_SIZE;
                        }}
                      >
                        加载更多已完成（剩余 {remainingDoneCount} 条）
                      </button>
                    {/if}
                  </div>
                {/if}
              </section>
            {/if}
          {/if}
        </main>

        <!-- Minimal Footer (auto-collapses when empty) -->
        <footer
          class="drawer-footer"
          class:is-quiet={!hasFooterQuote}
          class:is-empty={!hasFooterContent}
        >
          {#if resolvedSkin === 'creamy-puppy'}
            <span class="footer-quote">{currentQuote}</span>
          {:else if resolvedSkin === 'cyber-neon'}
            <span class="footer-quote">LOCAL://WAL · READY [{totalActiveCount}]</span>
          {/if}
          <div class="footer-meta-right">
            {#if runtimeKind === 'browser'}
              <button
                type="button"
                class="preview-collapse-btn"
                onclick={() => {
                  void drawerSetPinned(false).then(() => collapseWithAnimation());
                }}
              >
                模拟收起
              </button>
            {/if}
            {#if displayedAppVersion}
              <button
                type="button"
                class="footer-version-btn"
                class:has-update={Boolean(updateCheck?.available && updateCheck.version)}
                title={updateCheck?.available && updateCheck.version
                  ? `当前版本 v${displayedAppVersion} · 发现新版本 v${updateCheck.version}，点击查看更新`
                  : `ZMemo v${displayedAppVersion} · 点击查看版本与更新`}
                aria-label={updateCheck?.available && updateCheck.version
                  ? `当前版本 v${displayedAppVersion}，发现新版本 v${updateCheck.version}，点击查看更新`
                  : `当前版本 v${displayedAppVersion}，点击查看版本与更新`}
                onclick={() => {
                  finishOnboardingForMenuAction(() => {
                    if (updateCheck?.available && updateCheck.version) {
                      updateModalOpen = true;
                    } else {
                      openSettingsPopover('about');
                    }
                  });
                }}
              >
                {#if updateCheck?.available && updateCheck.version}
                  <span class="footer-version-dot" aria-hidden="true"></span>
                {/if}
                <span>v{displayedAppVersion}</span>
                {#if updateCheck?.available && updateCheck.version}
                  <span class="footer-version-upgrade">· 可更新</span>
                {/if}
              </button>
            {/if}
          </div>
        </footer>
      {/if}

      <!-- Floating Desktop Windows & Click-Through Manager Popover -->
      {#if activePopover === 'floating'}
        <div
          bind:this={floatingMenuEl}
          class="floating-menu"
          role="dialog"
          aria-label="桌面浮窗与穿透管理"
          transition:fade={{ duration: motionDuration(140) }}
        >
          <div class="floating-menu-head">
            <span class="floating-menu-title">桌面浮窗与穿透</span>
            {#if clickThroughCount > 0}
              <button
                type="button"
                class="floating-restore-all-btn"
                onclick={() => void handleRestoreAllClickThrough()}
              >
                全部恢复 ({clickThroughCount})
              </button>
            {/if}
          </div>

          <div class="floating-menu-list zm-scroll">
            {#each openStickies as st (st.id)}
              {@const info = stickyDisplayLabel(st)}
              <div class="floating-row" class:is-ct={st.clickThrough} class:is-app-bound={Boolean(st.boundAppId)}>
                <div class="floating-row-main">
                  <div class="floating-row-info">
                    <span class="floating-kind-pill">{info.kind}</span>
                    <span class="floating-row-title" title={info.title}>{info.title}</span>
                  </div>
                  <button
                    type="button"
                    class="floating-ct-toggle"
                    class:is-ct={st.clickThrough}
                    onclick={() => void handleToggleStickyClickThrough(st)}
                  >
                    {st.clickThrough ? '恢复操作' : '置顶穿透'}
                  </button>
                </div>
                {#if st.boundAppId}
                  <div class="floating-row-bind">
                    <span
                      class="floating-bind-pill"
                      title={`仅在「${st.boundAppName || st.boundAppId}」前台时自动显示`}
                    >
                      📌 {st.boundAppName || st.boundAppId}
                    </span>
                    <div class="floating-bind-actions">
                      <button
                        type="button"
                        class="floating-bind-btn"
                        onclick={() => void handleForceShowSticky(st)}
                      >
                        立即显示
                      </button>
                      <button
                        type="button"
                        class="floating-bind-btn is-unbind"
                        onclick={() => void handleUnbindStickyApp(st)}
                      >
                        解绑
                      </button>
                    </div>
                  </div>
                {/if}
              </div>
            {/each}

            {#if settings.petMode === 'desktop' && settings.petId !== 'none'}
              <div class="floating-row" class:is-ct={isDesktopPetGhost}>
                <div class="floating-row-info">
                  <span class="floating-kind-pill">桌宠</span>
                  <span class="floating-row-title">全桌面宠物</span>
                </div>
                <button
                  type="button"
                  class="floating-ct-toggle"
                  class:is-ct={isDesktopPetGhost}
                  onclick={async () => {
                    try {
                      const nextMode = isDesktopPetGhost ? 'normal' : 'ghost';
                      settings = await petSetFocusMode(nextMode);
                      showToast(
                        nextMode === 'ghost' ? '桌宠已开启半透明穿透' : '桌宠已恢复正常交互'
                      );
                    } catch (err) {
                      showToast(formatErrorMessage(err, '切换桌宠穿透状态失败'));
                    }
                  }}
                >
                  {isDesktopPetGhost ? '恢复操作' : '置顶穿透'}
                </button>
              </div>
            {/if}
          </div>

          <div class="floating-menu-tip">
            {#if settings.clickThroughShortcut}
              快捷键 <strong>{settings.clickThroughShortcut}</strong> 可一键穿透 / 全部恢复
            {:else}
              可在偏好设置中开启一键穿透快捷键
            {/if}
          </div>
        </div>
      {/if}

      <!-- More Menu Popover -->
      {#if activePopover === 'more'}
        <div
          bind:this={moreMenuEl}
          class="more-menu"
          role="menu"
          aria-label="更多操作"
          transition:fade={{ duration: motionDuration(140) }}
        >
          <button
            type="button"
            role="menuitem"
            class="more-menu-item"
            disabled={settings.drawerEdgeDockEnabled === false}
            title={settings.drawerEdgeDockEnabled === false
              ? '已关闭边缘磁吸，可在偏好设置中重新开启'
              : undefined}
            onclick={() => {
              if (settings.drawerEdgeDockEnabled === false) return;
              activePopover = 'none';
              void toggleDockSide();
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d={drawerState.dockSide === 'right' ? ICONS.dockLeft : ICONS.dockRight} />
            </svg>
            <span>
              {!drawerState.docked
                ? drawerState.dockSide === 'right'
                  ? '吸附到左侧边缘'
                  : '吸附到右侧边缘'
                : drawerState.dockSide === 'right'
                  ? '切换到左侧吸附'
                  : '切换到右侧吸附'}
            </span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="more-menu-item"
            onclick={() => {
              activePopover = 'none';
              finishOnboardingForMenuAction(() => {
                activePopover = 'skins';
              });
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d={ICONS.palette} />
            </svg>
            <span>皮肤与贴纸</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="more-menu-item"
            onclick={() => {
              activePopover = 'none';
              finishOnboardingForMenuAction(() => {
                void handleOpenPetHubFromDrawer();
              });
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true">
              <path d={ICONS.paw} />
            </svg>
            <span>宠物养成中心</span>
          </button>

          {#if clickThroughCount > 0}
            <button
              type="button"
              role="menuitem"
              class="more-menu-item is-ct-restore"
              onclick={() => {
                activePopover = 'none';
                void handleRestoreAllClickThrough();
              }}
            >
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={ICONS.restore} />
              </svg>
              <span>恢复全部穿透窗口 ({clickThroughCount})</span>
            </button>
          {/if}

          {#if isPetStealthMode}
            <button
              type="button"
              role="menuitem"
              class="more-menu-item"
              onclick={() => {
                activePopover = 'none';
                void handleRecoverPetFromStealth();
              }}
            >
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d={ICONS.restore} />
              </svg>
              <span>恢复宠物显示</span>
            </button>
          {/if}

          <button
            type="button"
            role="menuitem"
            class="more-menu-item"
            onclick={() => {
              activePopover = 'none';
              finishOnboardingForMenuAction(() => {
                openSettingsPopover('general');
              });
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d={ICONS.settings} />
            </svg>
            <span>偏好设置</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="more-menu-item"
            disabled={checkingMenuUpdate}
            onclick={() => {
              activePopover = 'none';
              finishOnboardingForMenuAction(() => {
                void handleMenuCheckUpdate();
              });
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d={ICONS.download} />
            </svg>
            <span>{checkingMenuUpdate ? '检查更新中…' : '检查更新'}</span>
            {#if updateCheck?.available && updateCheck.version}
              <span class="menu-update-badge">v{displayedAppVersion} → v{updateCheck.version}</span>
            {:else if displayedAppVersion}
              <span class="menu-version-tag">v{displayedAppVersion}</span>
            {/if}
          </button>
        </div>
      {/if}

      <!-- Popover Scrim (only for Skin Gallery & Settings popovers) -->
      {#if activePopover === 'skins' || activePopover === 'settings'}
        <button
          type="button"
          class="popover-scrim"
          aria-label="关闭面板"
          onclick={() => {
            activePopover = 'none';
          }}
          transition:fade={{ duration: motionDuration(140) }}
        ></button>
      {/if}

      <!-- Skin Gallery Popover -->
      {#if activePopover === 'skins'}
        <SkinGalleryPopover
          {settings}
          onupdatesettings={async (patch) => {
            await handleUpdateSettings(patch);
          }}
          onclose={() => {
            activePopover = 'none';
          }}
        />
      {/if}

      <!-- Settings Popover -->
      {#if activePopover === 'settings'}
        <SettingsPopover
          {settings}
          {syncStatus}
          updateResult={updateCheck}
          initialTab={settingsInitialTab}
          onpreviewappearance={(preview) => {
            if (preview.drawerOpacity !== undefined) previewOpacity = preview.drawerOpacity;
            if (preview.fontSizePx !== undefined) previewFontSizePx = preview.fontSizePx;
            if (preview.listDensity !== undefined) previewListDensity = preview.listDensity;
          }}
          onupdatechecked={(res) => {
            updateCheck = res;
          }}
          onupdatesettings={handleUpdateSettings}
          onarchived={refreshData}
          onopenwhatsnew={() => {
            clearAppearancePreview();
            activePopover = 'none';
            whatsNewIsPostUpdate = false;
            whatsNewOpen = true;
          }}
          onnotify={(msg) => {
            if (Date.now() - lastSettingsErrorAt < 80) return;
            showToast(msg);
          }}
          onclose={() => {
            clearAppearancePreview();
            activePopover = 'none';
          }}
        />
      {/if}

      <!-- Automatic Update Discovery Notification Modal -->
      {#if updateModalOpen && updateCheck?.available && updateCheck.version}
        <div
          class="update-modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-label="发现新版本"
          transition:fade={{ duration: motionDuration(150) }}
        >
          <div class="update-modal-card">
            <div class="update-modal-head">
              <div class="update-modal-title-wrap">
                <span class="update-modal-title">发现新版本</span>
                <span class="update-modal-ver">
                  v{updateCheck.currentVersion} → v{updateCheck.version}
                </span>
              </div>
              {#if !modalInstallingUpdate}
                <button
                  type="button"
                  class="update-modal-close"
                  aria-label="稍后再说"
                  onclick={() => {
                    updateModalOpen = false;
                  }}
                >
                  <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
                    <path d={ICONS.close} />
                  </svg>
                </button>
              {/if}
            </div>

            {#if updateCheck.body}
              <div class="update-modal-notes zm-scroll">
                <ReleaseNotesView markdown={updateCheck.body} compact />
              </div>
            {:else}
              <p class="update-modal-desc">
                ZMemo v{updateCheck.version} 已发布，点击下方按钮将自动校验签名并重启升级。
              </p>
            {/if}

            {#if modalInstallingUpdate && modalUpdateProgress}
              <div class="update-modal-progress">
                <div class="update-modal-track">
                  <div
                    class="update-modal-fill"
                    style={`width:${modalUpdateProgress.percent ?? 15}%`}
                  ></div>
                </div>
                <span class="update-modal-status">
                  {#if modalUpdateProgress.phase === 'restarting'}
                    正在重启应用…
                  {:else if modalUpdateProgress.phase === 'installing'}
                    正在校验并安装…
                  {:else if modalUpdateProgress.percent !== null}
                    正在下载更新 {modalUpdateProgress.percent}%
                  {:else}
                    正在下载更新…
                  {/if}
                </span>
              </div>
            {:else}
              <div class="update-modal-actions">
                <button
                  type="button"
                  class="update-modal-btn is-secondary"
                  onclick={() => {
                    updateModalOpen = false;
                  }}
                >
                  稍后再说
                </button>
                <button
                  type="button"
                  class="update-modal-btn is-primary"
                  onclick={() => void handleModalInstallUpdate()}
                >
                  立即更新并重启
                </button>
              </div>
            {/if}
          </div>
        </div>
      {/if}

      <!-- Post-Update "What's New" Modal (auto-shown once after upgrade on first drawer expand) -->
      {#if whatsNewOpen && bundledReleaseNotes.length > 0}
        <WhatsNewModal
          currentVersion={displayedAppVersion}
          notes={bundledReleaseNotes}
          isPostUpdate={whatsNewIsPostUpdate}
          {motionDuration}
          onclose={handleCloseWhatsNew}
        />
      {/if}

      <!-- Drag-and-Drop Overlay -->
      {#if isDroppingText}
        <div class="drop-overlay" aria-hidden="true">
          <span>松手即可创建一条新备忘</span>
        </div>
      {/if}

      <!-- First-Run Onboarding Guide -->
      {#if onboardingActive}
        <Onboarding
          step={onboardingStep}
          spotlight={onboardingSpotlight}
          {shellWidth}
          {shellHeight}
          dockSide={drawerState.dockSide}
          {settings}
          feedback={onboardingFeedback}
          canGoNext={onboardingCanGoNext}
          hasTargetNote={onboardingHasTargetNote}
          step2AlreadyDone={onboardingStep2AlreadyDone}
          hasSampleNote={onboardingSampleNote !== null}
          sampleNoteTitle={onboardingSampleNote?.title ?? null}
          userNoteTitle={onboardingUserSessionNote?.title ?? null}
          hasPetVisible={isDrawerPetHost}
          petCenterX={onboardingPetCenterX}
          onprev={handleOnboardingPrev}
          onnext={handleOnboardingNext}
          onskip={handleOnboardingSkip}
          onfillexample={handleOnboardingFillExample}
          oncreatepractice={handleOnboardingCreatePractice}
          onfinish={handleOnboardingFinish}
        />
      {/if}

      <!-- 2-Second Undo Toast -->
      <CommandPalette
        open={commandPaletteOpen}
        {notes}
        {groups}
        isMac={settings.resolvedPlatform === 'macos'}
        currentSkinId={resolvedSkin}
        petVisible={settings.petId !== 'none' && settings.petFocusMode !== 'hidden'}
        {clickThroughCount}
        clipboardShortcut={settings.clipboardCaptureShortcut ?? 'Alt+Shift+V'}
        clickThroughShortcut={settings.clickThroughShortcut ?? 'Alt+Shift+P'}
        onselectnote={handleCommandPaletteSelectNote}
        onrunaction={(actionId, payload) => void handleCommandPaletteAction(actionId, payload)}
        onclose={() => {
          commandPaletteOpen = false;
        }}
      />

      {#if toast}
        <div
          class="toast-bar"
          role="status"
          aria-live="polite"
          transition:fade={{ duration: motionDuration(150) }}
        >
          <span class="toast-text">{toast.message}</span>
          {#if toast.undoLabel && toast.onUndo}
            <button
              type="button"
              class="toast-undo-btn"
              onclick={() => {
                const action = toast?.onUndo;
                toast = null;
                if (action) void action();
              }}
            >
              {toast.undoLabel}
            </button>
          {/if}
        </div>
      {/if}

      <!-- Resizable Edge & Corner Hit Strips (completely unmounted when locked or collapsed) -->
      {#if activeResizeEdges.length > 0}
        {#each activeResizeEdges as edge (edge)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class={`resize-handle is-${edge}`}
            class:is-corner={edge.length === 2}
            class:has-grip={edge === 'se' && !drawerState.docked}
            data-resize-edge={edge}
            onpointerdown={(e) => void handleResizePointerDown(edge, e)}
            onpointermove={handleResizePointerMove}
            onpointerup={(e) => void finishResize(e)}
            onpointercancel={(e) => void finishResize(e)}
            onlostpointercapture={(e) => void finishResize(e)}
          >
            {#if edge === 'se' && !drawerState.docked}
              <svg
                class="resize-grip-icon"
                width="9"
                height="9"
                viewBox="0 0 10 10"
                fill="none"
                stroke="currentColor"
                stroke-width="1.35"
                stroke-linecap="round"
                aria-hidden="true"
              >
                <path d="M2.5 8.5L8.5 2.5M6 8.5L8.5 6" />
              </svg>
            {/if}
          </div>
        {/each}
      {/if}

      <!-- Live Resize Dimension Pill -->
      {#if isResizing && liveResizeSize}
        <div class="resize-size-pill" role="status" aria-live="polite">
          {Math.round(liveResizeSize.width)} × {Math.round(liveResizeSize.height)}
        </div>
      {/if}

      <!-- Desktop Pet Companion (single shared in-window pet; shuttles across open ZMemo windows) -->
      {#if isDrawerPetHost}
        <div
          class="pet-host-layer"
          class:is-onboarding-reveal={onboardingActive && onboardingStep === 5}
        >
          <PetCompanion
            petId={settings.petId}
            skinId={resolvedSkin}
            context="drawer"
            interactive={settings.petInteractive}
            sleeping={isSleeping}
            windowLabel="drawer"
            arrivalSeq={inWindowPetHost.transferSeq}
            arrivalFromKind={inWindowPetHost.fromKind}
            arrivalReason={inWindowPetHost.reason}
            shuttleTargets={inWindowPetHost.availableTargets}
            todoStats={{ active: totalActiveCount, done: totalDoneCount }}
            onshuttle={(target, reason) => {
              void transferInWindowPet(target, reason).catch(() => {});
            }}
            onoverdueclick={() => {
              void focusEarliestOverdueNote();
            }}
          />
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .drawer-viewport {
    width: 100%;
    height: 100%;
    display: flex;
    justify-content: flex-end;
    align-items: stretch;
  }

  .drawer-viewport.is-left {
    justify-content: flex-start;
  }

  /* Browser preview sizing so desktop-like proportions are visible outside Tauri */
  :global(html[data-runtime="browser"]) .drawer-viewport {
    padding: 20px 0;
    align-items: center;
  }

  :global(html[data-runtime="browser"]) .drawer-shell {
    width: var(--preview-drawer-w, 348px);
    height: var(--preview-drawer-h, 580px);
    max-width: 96vw;
    max-height: 92vh;
  }

  :global(html[data-runtime="browser"]) .edge-handle-strip {
    height: 136px;
  }

  :global(html[data-runtime="browser"]) .edge-handle-strip.is-peeking {
    width: 36px;
    height: 180px;
  }

  /* Collapsed 6px/10px vertical edge handle strip */
  .edge-handle-strip {
    position: relative;
    width: var(--collapsed-strip-width, 6px);
    height: 100%;
    padding: 0;
    border: 0;
    background: var(--edge-strip-bg);
    box-shadow: 0 0 12px var(--edge-strip-glow);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    outline: none;
    overflow: visible;
  }

  .edge-handle-strip.is-right {
    border-radius: 6px 0 0 6px;
    transform-origin: right center;
  }

  .edge-handle-strip.is-left {
    border-radius: 0 6px 6px 0;
    transform-origin: left center;
  }

  .edge-handle-strip.is-peeking {
    width: 36px;
    height: 100%;
    border-radius: 0;
    background: rgba(0, 0, 0, 0.004);
    box-shadow: none;
  }

  .edge-handle-strip.is-popping {
    animation: zm-strip-pop 120ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .edge-handle-strip.is-hidden {
    visibility: hidden;
  }

  .droplet-svg {
    display: block;
    width: 36px;
    height: 180px;
    overflow: visible;
    pointer-events: none;
  }

  .droplet-body {
    fill: var(--edge-strip-bg);
    stroke: var(--accent);
    stroke-opacity: 0.45;
    stroke-width: 1;
    filter: drop-shadow(0 2px 6px var(--edge-strip-glow));
  }

  .droplet-sheen {
    fill: rgba(255, 255, 255, 0.55);
  }

  .droplet-count {
    fill: var(--text-primary);
    font-family: var(--font-sans);
    font-size: 10.5px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .droplet-idle-dot {
    fill: var(--accent);
    opacity: 0.9;
  }

  .edge-glow-bar {
    width: 2px;
    height: 36px;
    border-radius: 999px;
    background: var(--accent);
    opacity: 0.85;
  }

  .edge-unread-dot {
    position: absolute;
    top: 12px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 6px var(--edge-strip-glow);
  }

  /* Expanded drawer container */
  .drawer-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    position: relative;
    transition: opacity 120ms ease;
  }

  .drawer-shell.is-dimmed {
    -webkit-backdrop-filter: none !important;
    backdrop-filter: none !important;
  }

  /* Resize Edge/Corner Hit Strips & Floating Size Pill (Safari 15 flat selectors) */
  .resize-handle {
    position: absolute;
    z-index: 42;
    background: transparent;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }

  .resize-handle.is-corner {
    z-index: 43;
    width: 11px;
    height: 11px;
  }

  .resize-handle.is-n {
    top: 0;
    left: 11px;
    right: 11px;
    height: 5px;
    cursor: ns-resize;
  }

  .resize-handle.is-s {
    bottom: 0;
    left: 11px;
    right: 11px;
    height: 5px;
    cursor: ns-resize;
  }

  .resize-handle.is-e {
    top: 11px;
    bottom: 11px;
    right: 0;
    width: 3px;
    cursor: ew-resize;
  }

  .resize-handle.is-w {
    top: 11px;
    bottom: 11px;
    left: 0;
    width: 5px;
    cursor: ew-resize;
  }

  .resize-handle.is-ne {
    top: 0;
    right: 0;
    cursor: nesw-resize;
  }

  .resize-handle.is-nw {
    top: 0;
    left: 0;
    cursor: nwse-resize;
  }

  .resize-handle.is-se {
    bottom: 0;
    right: 0;
    cursor: nwse-resize;
  }

  .resize-handle.is-sw {
    bottom: 0;
    left: 0;
    cursor: nesw-resize;
  }

  .resize-handle.has-grip {
    display: flex;
    align-items: flex-end;
    justify-content: flex-end;
    padding: 0 2px 2px 0;
    color: var(--text-muted);
  }

  .resize-grip-icon {
    opacity: 0;
    pointer-events: none;
    transition: opacity 150ms ease;
  }

  .drawer-shell:hover .resize-grip-icon,
  .drawer-shell.is-resizing .resize-grip-icon {
    opacity: 0.52;
  }

  .resize-handle.has-grip:hover .resize-grip-icon {
    opacity: 0.9;
  }

  .resize-size-pill {
    position: absolute;
    left: 50%;
    bottom: 14px;
    transform: translateX(-50%);
    z-index: 46;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--bg-popover);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    color: var(--text-primary);
    font-size: 11.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.02em;
    white-space: nowrap;
    pointer-events: none;
  }

  .drawer-shell.is-expanding.is-dock-right {
    animation: zm-droplet-expand-right 260ms cubic-bezier(0.25, 0.85, 0.35, 1) 1 both;
  }

  .drawer-shell.is-expanding.is-dock-left {
    animation: zm-droplet-expand-left 260ms cubic-bezier(0.25, 0.85, 0.35, 1) 1 both;
  }

  .drawer-shell.is-collapsing.is-dock-right {
    animation: zm-droplet-collapse-right 180ms cubic-bezier(0.4, 0, 1, 1) 1 forwards;
    pointer-events: none;
  }

  .drawer-shell.is-collapsing.is-dock-left {
    animation: zm-droplet-collapse-left 180ms cubic-bezier(0.4, 0, 1, 1) 1 forwards;
    pointer-events: none;
  }

  @keyframes zm-droplet-expand-right {
    from {
      -webkit-clip-path: circle(14px at 100% var(--droplet-origin-y, 50%));
      clip-path: circle(14px at 100% var(--droplet-origin-y, 50%));
      opacity: 0.72;
    }
    to {
      -webkit-clip-path: circle(var(--droplet-reveal-radius, 720px) at 100% var(--droplet-origin-y, 50%));
      clip-path: circle(var(--droplet-reveal-radius, 720px) at 100% var(--droplet-origin-y, 50%));
      opacity: 1;
    }
  }

  @keyframes zm-droplet-expand-left {
    from {
      -webkit-clip-path: circle(14px at 0% var(--droplet-origin-y, 50%));
      clip-path: circle(14px at 0% var(--droplet-origin-y, 50%));
      opacity: 0.72;
    }
    to {
      -webkit-clip-path: circle(var(--droplet-reveal-radius, 720px) at 0% var(--droplet-origin-y, 50%));
      clip-path: circle(var(--droplet-reveal-radius, 720px) at 0% var(--droplet-origin-y, 50%));
      opacity: 1;
    }
  }

  @keyframes zm-droplet-collapse-right {
    from {
      -webkit-clip-path: circle(var(--droplet-reveal-radius, 720px) at 100% 50%);
      clip-path: circle(var(--droplet-reveal-radius, 720px) at 100% 50%);
      opacity: 1;
    }
    to {
      -webkit-clip-path: circle(8px at 100% 50%);
      clip-path: circle(8px at 100% 50%);
      opacity: 0.45;
    }
  }

  @keyframes zm-droplet-collapse-left {
    from {
      -webkit-clip-path: circle(var(--droplet-reveal-radius, 720px) at 0% 50%);
      clip-path: circle(var(--droplet-reveal-radius, 720px) at 0% 50%);
      opacity: 1;
    }
    to {
      -webkit-clip-path: circle(8px at 0% 50%);
      clip-path: circle(8px at 0% 50%);
      opacity: 0.45;
    }
  }

  @keyframes zm-strip-pop {
    0% {
      transform: scale(1);
    }
    45% {
      transform: scale(1.15);
    }
    100% {
      transform: scale(1);
    }
  }

  @keyframes zm-reduced-fade-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes zm-reduced-fade-out {
    from {
      opacity: 1;
    }
    to {
      opacity: 0;
    }
  }

  .drawer-shell.is-dropping {
    border-color: var(--accent);
  }

  /* Magnetic Edge-Snap Luminous Fusion Rim & Settle Light Wave */
  .dock-fusion-rim {
    position: absolute;
    top: 6px;
    bottom: 6px;
    width: 3px;
    z-index: 45;
    border-radius: 999px;
    background: linear-gradient(
      180deg,
      transparent 0%,
      var(--accent) 24%,
      var(--accent) 76%,
      transparent 100%
    );
    box-shadow: 0 0 12px var(--edge-strip-glow, var(--accent-soft));
    opacity: calc(var(--dock-prox-strength, 0) * 0.92);
    transform: scaleY(calc(0.35 + var(--dock-prox-strength, 0) * 0.65));
    transform-origin: center center;
    pointer-events: none;
    transition: opacity 90ms ease-out, transform 90ms ease-out;
  }

  .dock-fusion-rim.is-left {
    left: 0;
  }

  .dock-fusion-rim.is-right {
    right: 0;
  }

  .dock-fusion-rim.is-snapped {
    animation: zm-dock-rim-wave 320ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  @keyframes zm-dock-rim-wave {
    0% {
      opacity: 1;
      transform: scaleY(0.55) scaleX(1.35);
      box-shadow: 0 0 16px var(--edge-strip-glow, var(--accent-soft));
    }
    45% {
      opacity: 0.95;
      transform: scaleY(1.04) scaleX(1.1);
      box-shadow: 0 0 20px var(--edge-strip-glow, var(--accent-soft));
    }
    100% {
      opacity: 0;
      transform: scaleY(1.12) scaleX(0.6);
      box-shadow: 0 0 4px var(--edge-strip-glow, var(--accent-soft));
    }
  }

  /* Header & Hero */
  .drawer-header {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    padding: 12px 10px 6px 14px;
    cursor: grab;
    touch-action: none;
    flex-shrink: 0;
  }

  .drawer-header.is-dragging,
  .drawer-header:active {
    cursor: grabbing;
  }

  .drawer-hero {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    min-width: 0;
  }

  .hero-main {
    display: flex;
    align-items: baseline;
    gap: 5px;
    min-height: 26px;
  }

  .hero-count {
    font-family: var(--font-display, var(--font-sans));
    font-size: 22px;
    font-weight: var(--hero-weight, 300);
    color: var(--hero-color, var(--text-primary));
    font-variant-numeric: tabular-nums;
    line-height: 1.15;
    letter-spacing: -0.02em;
  }

  .hero-label {
    font-size: var(--zm-font-body, 12px);
    font-weight: 400;
    color: var(--text-secondary);
    line-height: 1.2;
  }

  .hero-label.is-all-done {
    font-family: var(--font-display, var(--font-sans));
    font-size: 18px;
    font-weight: var(--hero-weight, 300);
    color: var(--hero-color, var(--text-primary));
    line-height: 1.35;
  }

  .hero-date {
    font-size: var(--zm-font-meta, 11px);
    color: var(--text-muted);
    line-height: 1.35;
    letter-spacing: 0.01em;
  }

  .header-tools {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .tool-btn {
    position: relative;
    width: 26px;
    height: 26px;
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

  .tool-btn:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .tool-btn.is-active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .tool-btn.is-pet-summon {
    color: var(--accent);
    background: var(--accent-soft);
  }

  .tool-btn.is-pet-summon:hover {
    background: var(--accent);
    color: var(--accent-contrast, #ffffff);
  }

  .update-dot {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #ff5c5c;
    box-shadow: 0 0 0 1.5px var(--bg-popover);
    pointer-events: none;
  }

  .menu-update-badge {
    margin-left: auto;
    font-size: 10px;
    font-weight: 600;
    color: #ffffff;
    background: var(--accent);
    border-radius: 999px;
    padding: 1px 6px;
    line-height: 1.4;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .menu-version-tag {
    margin-left: auto;
    font-size: 10px;
    font-weight: 500;
    color: var(--text-muted);
    line-height: 1.4;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  /* More Menu Popover */
  .more-menu {
    position: absolute;
    top: 42px;
    right: 10px;
    min-width: 186px;
    z-index: 36;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(24px);
    backdrop-filter: blur(24px);
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    box-shadow: var(--shadow-popover);
    padding: 5px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .floating-ct-badge {
    position: absolute;
    top: -2px;
    right: -2px;
    min-width: 14px;
    height: 14px;
    padding: 0 3px;
    border-radius: 999px;
    background: var(--accent);
    color: #ffffff;
    font-size: 9px;
    font-weight: 700;
    line-height: 14px;
    text-align: center;
  }

  .floating-menu {
    position: absolute;
    top: 42px;
    right: 10px;
    width: 268px;
    max-width: calc(100% - 20px);
    z-index: 36;
    background: var(--bg-popover);
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    box-shadow: var(--shadow-popover);
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .floating-menu-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 0 2px;
  }

  .floating-menu-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .floating-restore-all-btn {
    border: 1px solid var(--accent);
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 10.5px;
    font-weight: 600;
    padding: 2px 8px;
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .floating-restore-all-btn:hover {
    background: var(--accent);
    color: #ffffff;
  }

  .floating-menu-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 210px;
    overflow-y: auto;
  }

  .floating-row {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 5px 7px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
  }

  .floating-row-main {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    width: 100%;
  }

  .floating-row-bind {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding-top: 4px;
    border-top: 1px dashed var(--border-subtle);
  }

  .floating-bind-pill {
    font-size: 10.5px;
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
    flex: 1;
  }

  .floating-bind-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .floating-bind-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 10px;
    padding: 1.5px 6px;
    cursor: pointer;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .floating-bind-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
    background: var(--accent-soft);
  }

  .floating-bind-btn.is-unbind:hover {
    border-color: var(--danger, #e5534b);
    color: var(--danger, #e5534b);
    background: rgba(229, 83, 75, 0.1);
  }

  .floating-row.is-ct {
    border-style: dashed;
    border-color: var(--accent);
  }

  .floating-row-info {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    flex: 1;
  }

  .floating-kind-pill {
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--bg-chip);
    color: var(--text-muted);
    font-size: 10px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .floating-row-title {
    font-size: 11.5px;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .floating-ct-toggle {
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 10.5px;
    font-weight: 500;
    padding: 3px 7px;
    flex-shrink: 0;
    cursor: pointer;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .floating-ct-toggle:hover {
    border-color: var(--accent);
    color: var(--accent);
    background: var(--accent-soft);
  }

  .floating-ct-toggle.is-ct {
    border-color: var(--accent);
    background: var(--accent);
    color: #ffffff;
    font-weight: 600;
  }

  .floating-menu-tip {
    font-size: 10.5px;
    color: var(--text-muted);
    line-height: 1.4;
    padding: 2px 2px 0;
  }

  .more-menu-item.is-ct-restore {
    color: var(--accent);
    font-weight: 600;
  }

  .more-menu-item {
    width: 100%;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--zm-font-body, 12px);
    padding: 7px 9px;
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    text-align: left;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .more-menu-item svg {
    color: var(--text-secondary);
    flex-shrink: 0;
    transition: color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .more-menu-item:hover:not(:disabled) {
    background: var(--bg-chip);
  }

  .more-menu-item:hover:not(:disabled) svg {
    color: var(--text-primary);
  }

  .more-menu-item:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .more-menu-item.is-active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }

  .more-menu-item.is-active svg {
    color: var(--accent);
  }

  /* Scrim under Skin Gallery & Settings Popovers */
  .popover-scrim {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 29;
    border: 0;
    margin: 0;
    padding: 0;
    background: var(--bg-shell);
    opacity: 0.72;
    cursor: default;
  }

  /* Unified 3-Segment Top Navigation */
  .drawer-nav-bar {
    position: relative;
    z-index: 3;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    align-items: center;
    gap: 3px;
    margin: 2px 12px 4px;
    padding: 2px;
    height: 30px;
    border-radius: 9px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .drawer-nav-pill {
    height: 100%;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11.5px;
    font-weight: 500;
    padding: 0 6px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    cursor: pointer;
    white-space: nowrap;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
      color 140ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .drawer-nav-pill:hover {
    color: var(--text-primary);
  }

  .drawer-nav-pill.is-active {
    background: var(--bg-card);
    color: var(--accent);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
  }

  .drawer-nav-badge {
    min-width: 15px;
    padding: 0 4.5px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 10px;
    font-weight: 600;
    line-height: 1.45;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .drawer-nav-badge.is-trash {
    background: var(--bg-card);
    color: var(--text-muted);
    border: 1px solid var(--border-subtle);
  }

  .drawer-nav-pill.is-active .drawer-nav-badge.is-trash {
    background: var(--accent-soft);
    color: var(--accent);
    border-color: transparent;
  }

  /* Group Bar */
  .group-bar {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 12px 6px;
    overflow-x: auto;
    scrollbar-width: none;
    flex-shrink: 0;
  }

  .group-bar::-webkit-scrollbar {
    display: none;
  }

  .group-chip,
  .group-chip-wrap {
    display: inline-flex;
    align-items: center;
    border-radius: 999px;
    border: 1px solid transparent;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: var(--zm-font-meta, 11px);
    flex-shrink: 0;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-chip {
    padding: 3px 9px;
    cursor: pointer;
  }

  .group-chip:hover,
  .group-chip-wrap:hover {
    color: var(--text-primary);
  }

  .group-chip.is-active,
  .group-chip-wrap.is-active {
    background: var(--bg-chip-active);
    border-color: var(--accent);
    color: var(--text-primary);
    font-weight: 500;
  }

  .group-chip-btn {
    border: 0;
    background: transparent;
    padding: 3px 8px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
    font-size: var(--zm-font-meta, 11px);
  }

  .group-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .group-hover-ops {
    display: none;
    align-items: center;
    gap: 1px;
    padding-right: 4px;
  }

  .group-chip-wrap:hover .group-hover-ops,
  .group-chip-wrap:focus-within .group-hover-ops {
    display: inline-flex;
  }

  .group-op-btn {
    width: 17px;
    height: 17px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-op-btn:hover {
    background: var(--bg-card);
    color: var(--accent);
  }

  .group-op-btn.is-danger:hover {
    color: var(--danger);
  }

  .group-add-btn {
    width: 23px;
    height: 23px;
    padding: 0;
    border: 1px dashed var(--border-subtle);
    border-radius: 999px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-add-btn:hover,
  .group-add-btn.is-active {
    border-color: var(--accent);
    color: var(--accent);
  }

  .group-pin-list-btn {
    width: 23px;
    height: 23px;
    padding: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-pin-list-btn:hover {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .new-group-bar {
    position: relative;
    z-index: 2;
    margin: 0 12px 6px;
    padding: 7px 8px;
    border-radius: 10px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .new-group-input {
    flex: 1;
    min-width: 110px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: var(--zm-font-input, 13px);
    padding: 4px 7px;
    outline: none;
    transition: box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .new-group-input:focus {
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .color-dot-picker {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .color-dot-opt {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid transparent;
    padding: 0;
    cursor: pointer;
    transition: transform 150ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .color-dot-opt.is-picked {
    border-color: var(--text-primary);
    transform: scale(1.1);
  }

  .new-group-confirm {
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 11px;
    padding: 4px 9px;
    cursor: pointer;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .new-group-confirm:hover {
    opacity: 0.9;
  }

  .edit-group-actions {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-left: auto;
  }

  .edit-group-delete-btn,
  .edit-group-cancel-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    padding: 3.5px 8px;
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease, background-color 140ms ease;
  }

  .edit-group-delete-btn:hover {
    border-color: var(--danger);
    color: var(--danger);
  }

  .edit-group-delete-btn.is-armed {
    border-color: var(--danger);
    background: var(--danger);
    color: #ffffff;
    font-weight: 600;
  }

  .edit-group-cancel-btn:hover {
    color: var(--text-primary);
  }

  .quick-parse-bar {
    position: relative;
    z-index: 2;
    margin: -2px 12px 6px;
    padding: 3px 8px;
    border-radius: 7px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    font-size: 10.5px;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .quick-parse-label {
    color: var(--text-muted);
    font-size: 10px;
  }

  .quick-parse-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    line-height: 1.4;
  }

  .quick-parse-chip.is-accent {
    background: var(--accent-soft);
    border-color: transparent;
    color: var(--accent);
    font-weight: 500;
  }

  .quick-parse-chip.is-calc-btn {
    cursor: pointer;
    font-family: inherit;
    font-size: inherit;
    transition: filter 120ms ease, transform 120ms ease;
  }

  .quick-parse-chip.is-calc-btn:hover {
    filter: brightness(1.06);
  }

  .quick-parse-chip.is-calc-btn:active {
    transform: scale(0.97);
  }

  .quick-parse-chip .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .list-load-more-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    margin: 6px 0 4px;
    padding: 6px 10px;
    border-radius: 8px;
    border: 1px dashed var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 11px;
    line-height: 16px;
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease, border-color 140ms ease;
  }

  .list-load-more-btn:hover {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .quick-parse-raw-btn {
    margin-left: auto;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: 10px;
    cursor: pointer;
    padding: 1px 4px;
    border-radius: 4px;
  }

  .quick-parse-raw-btn:hover {
    color: var(--text-primary);
    background: var(--bg-card);
  }

  /* Quiet Quick Input */
  .quick-compose {
    position: relative;
    z-index: 2;
    margin: 2px 12px 6px;
    padding: 0 8px 0 9px;
    border-radius: var(--radius-input);
    background: var(--input-bg-idle, transparent);
    border: 1px solid var(--input-border-idle, transparent);
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    transition: background-color 160ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 160ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .quick-compose.is-picker-open {
    z-index: 30;
  }

  .quick-compose:hover {
    background: var(--row-bg-hover, var(--bg-chip, rgba(15, 23, 42, 0.045)));
  }

  .quick-compose:focus-within {
    background: var(--bg-input);
    border-color: var(--border-subtle);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .quick-compose.is-onboarding-step1,
  .quick-compose.is-onboarding-step1:focus-within {
    background: var(--bg-input);
    border-color: transparent;
    box-shadow: none;
  }

  .quick-compose.is-onboarding-step1 .quick-pin-btn {
    opacity: 0.2;
    pointer-events: none;
  }

  .pet-host-layer {
    position: absolute;
    inset: 0;
    z-index: 15;
    pointer-events: none;
  }

  .pet-host-layer.is-onboarding-reveal {
    z-index: 32;
  }

  .compose-prefix {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--accent);
    flex-shrink: 0;
  }

  .quick-input {
    flex: 1;
    min-width: 0;
    min-height: 32px;
    padding: 5px 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--zm-font-input, 13px);
    line-height: 1.35;
    outline: none;
  }

  .quick-input::placeholder {
    color: var(--text-muted);
  }

  .quick-submit-btn {
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    width: 22px;
    height: 22px;
    font-size: 12px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .quick-submit-btn:hover {
    opacity: 0.9;
  }

  .quick-pin-btn {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    opacity: 0.52;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1),
      background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .quick-compose:hover .quick-pin-btn,
  .quick-compose:focus-within .quick-pin-btn {
    opacity: 0.88;
  }

  .quick-pin-btn:hover {
    opacity: 1;
    background: var(--accent-soft);
    color: var(--accent);
  }

  /* Todo List & De-carded Row Styles */
  .todo-list {
    position: relative;
    z-index: 2;
    flex: 1;
    min-height: 0;
    padding: 4px 12px 52px;
    display: flex;
    flex-direction: column;
    gap: var(--row-gap, var(--zm-row-gap, 4px));
  }

  .day-group {
    display: flex;
    flex-direction: column;
    gap: var(--row-gap, var(--zm-row-gap, 4px));
  }

  .day-group + .day-group {
    margin-top: 6px;
  }

  .day-group-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 6px 1px;
    font-size: 11px;
    line-height: 1.4;
    color: var(--text-muted);
    user-select: none;
  }

  .day-group-primary {
    font-weight: 600;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .day-group-head.is-today .day-group-primary {
    color: var(--accent);
  }

  .day-group-head.is-done-head .day-group-primary {
    color: var(--text-muted);
  }

  .day-group-secondary {
    opacity: 0.82;
    flex-shrink: 0;
  }

  .day-group-line {
    flex: 1;
    min-width: 10px;
    height: 1px;
    background: var(--border-subtle, rgba(15, 23, 42, 0.08));
    opacity: 0.7;
  }

  .day-group-count {
    font-size: 10px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }

  /* Keep scrollbars cleanly inset from the 3px east resize handle */
  .drawer-shell.has-east-resize .todo-list {
    margin-right: 4px;
    padding-right: 8px;
  }

  .drawer-shell.has-east-resize :global(.archive-list) {
    margin-right: 4px;
    padding-right: 4px;
  }

  .todo-card {
    position: relative;
    background: var(--row-bg, transparent);
    border: 1px var(--row-border-style, solid) var(--row-border, transparent);
    border-radius: var(--row-radius, 8px);
    padding: var(--row-padding, var(--zm-row-pad-y, 7px) 8px);
    box-shadow: var(--row-shadow, none);
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .todo-card:hover {
    background: var(--row-bg-hover, var(--bg-chip, rgba(15, 23, 42, 0.045)));
  }

  .todo-card.is-done {
    opacity: 0.78;
  }

  .todo-card.is-done.is-onboarding-target {
    opacity: 1;
  }

  .todo-card.is-expanded {
    background: var(--row-bg-hover, var(--bg-chip, rgba(15, 23, 42, 0.045)));
    border-color: var(--border-subtle);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .todo-card.is-menu-open {
    z-index: 20;
    opacity: 1;
  }

  /* Hairline row divider on ::after only (::before reserved for skins) */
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
  .todo-card:focus-within + .todo-card::after,
  .todo-card + .todo-card.is-expanded::after,
  .todo-card.is-expanded + .todo-card::after {
    opacity: 0;
  }

  .todo-card.is-cascading {
    animation: zm-row-cascade 160ms cubic-bezier(0.22, 1, 0.36, 1) var(--cascade-delay, 0ms) 1 both;
  }

  @keyframes zm-row-cascade {
    from {
      opacity: 0;
      transform: translate3d(0, 6px, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  .empty-state {
    margin: auto 0;
    padding: 28px 14px;
    text-align: center;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .empty-title {
    font-size: var(--zm-font-title, 13px);
    font-weight: 600;
    color: var(--text-secondary);
  }

  .empty-sub {
    font-size: var(--zm-font-body, 12px);
    color: var(--text-muted);
    line-height: 1.5;
  }

  .done-section {
    margin-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .done-toggle-btn {
    align-self: flex-start;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: var(--zm-font-meta, 11px);
    padding: 2px 4px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    transition: color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .done-toggle-btn:hover {
    color: var(--text-secondary);
  }

  .done-items {
    display: flex;
    flex-direction: column;
    gap: var(--row-gap, var(--zm-row-gap, 4px));
  }

  /* Footer */
  .drawer-footer {
    position: relative;
    z-index: 2;
    padding: 6px 12px 8px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-shrink: 0;
  }

  .drawer-footer.is-quiet {
    border-top-color: transparent;
    padding: 2px 12px 6px;
  }

  .drawer-footer.is-empty {
    border-top-color: transparent;
    padding: 0;
    height: 4px;
  }

  .footer-quote {
    font-size: var(--zm-font-meta, 11px);
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }

  .footer-meta-right {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .preview-collapse-btn {
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    opacity: 0.6;
    font-size: 10px;
    padding: 2px 6px;
    cursor: pointer;
    flex-shrink: 0;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1),
      background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .preview-collapse-btn:hover {
    opacity: 1;
    background: var(--bg-chip);
    color: var(--text-secondary);
  }

  .footer-version-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    opacity: 0.72;
    font-size: 10px;
    font-family: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-variant-numeric: tabular-nums;
    line-height: 1.3;
    padding: 2px 5px;
    cursor: pointer;
    flex-shrink: 0;
    white-space: nowrap;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1),
      background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .footer-version-btn:hover {
    opacity: 1;
    background: var(--bg-chip);
    color: var(--text-secondary);
  }

  .footer-version-btn.has-update {
    opacity: 0.95;
    color: var(--accent);
  }

  .footer-version-btn.has-update:hover {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .footer-version-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--accent);
    flex-shrink: 0;
  }

  .footer-version-upgrade {
    font-family: var(--font-sans);
    font-weight: 600;
  }

  /* Automatic Update Discovery Modal */
  .update-modal-backdrop {
    position: absolute;
    inset: 0;
    z-index: 38;
    background: rgba(10, 14, 24, 0.42);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }

  .update-modal-card {
    width: 100%;
    border-radius: 13px;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(24px);
    backdrop-filter: blur(24px);
    border: 1px solid var(--border-outer, var(--border-subtle));
    box-shadow: var(--shadow-popover);
    padding: 13px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .update-modal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .update-modal-title-wrap {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }

  .update-modal-title {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .update-modal-ver {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--accent);
    background: var(--accent-soft);
    border-radius: 999px;
    padding: 1px 7px;
    white-space: nowrap;
  }

  .update-modal-close {
    width: 22px;
    height: 22px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
  }

  .update-modal-close:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .update-modal-notes {
    max-height: 210px;
    overflow-y: auto;
    padding-right: 2px;
  }

  .update-modal-desc {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-secondary);
  }

  .update-modal-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }

  .update-modal-btn {
    border-radius: 8px;
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    padding: 6px 12px;
    cursor: pointer;
    transition: opacity 140ms ease, background-color 140ms ease, border-color 140ms ease;
  }

  .update-modal-btn.is-secondary {
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
  }

  .update-modal-btn.is-secondary:hover {
    color: var(--text-primary);
    border-color: var(--accent);
  }

  .update-modal-btn.is-primary {
    border: 0;
    background: var(--accent);
    color: var(--accent-contrast);
  }

  .update-modal-btn.is-primary:hover {
    opacity: 0.92;
  }

  .update-modal-progress {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .update-modal-track {
    height: 6px;
    border-radius: 999px;
    background: var(--bg-chip);
    overflow: hidden;
  }

  .update-modal-fill {
    height: 100%;
    border-radius: 999px;
    background: var(--accent);
    transition: width 160ms ease;
  }

  .update-modal-status {
    font-size: 11px;
    color: var(--text-secondary);
  }

  /* Drop Overlay */
  .drop-overlay {
    position: absolute;
    inset: 8px;
    z-index: 40;
    border-radius: 12px;
    border: 2px dashed var(--accent);
    background: var(--bg-popover);
    opacity: 0.94;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    font-weight: 600;
    color: var(--accent);
    pointer-events: none;
  }

  /* Undo Toast */
  .toast-bar {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 32px;
    z-index: 35;
    padding: 7px 11px;
    border-radius: 10px;
    background: var(--bg-popover);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12px;
    color: var(--text-primary);
  }

  .toast-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .toast-undo-btn {
    border: 0;
    border-radius: 6px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 11.5px;
    font-weight: 600;
    padding: 3px 8px;
    cursor: pointer;
    flex-shrink: 0;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .toast-undo-btn:hover {
    opacity: 0.85;
  }

  @media (prefers-reduced-motion: reduce) {
    .todo-card.is-cascading,
    .edge-handle-strip.is-popping,
    .dock-fusion-rim.is-snapped {
      animation: none;
    }

    .drawer-shell.is-expanding.is-dock-right,
    .drawer-shell.is-expanding.is-dock-left {
      animation: zm-reduced-fade-in 120ms ease-out 1 both;
    }

    .drawer-shell.is-collapsing.is-dock-right,
    .drawer-shell.is-collapsing.is-dock-left {
      animation: zm-reduced-fade-out 120ms ease-in 1 forwards;
    }

    .edge-handle-strip,
    .drawer-shell,
    .resize-grip-icon,
    .tool-btn,
    .more-menu-item,
    .more-menu-item svg,
    .group-chip,
    .group-chip-wrap,
    .group-op-btn,
    .group-add-btn,
    .group-pin-list-btn,
    .dock-fusion-rim,
    .new-group-input,
    .color-dot-opt,
    .new-group-confirm,
    .quick-compose,
    .quick-submit-btn,
    .quick-pin-btn,
    .todo-card,
    .todo-card + :global(.todo-card::after),
    .done-toggle-btn,
    .preview-collapse-btn,
    .toast-undo-btn {
      transition-duration: 0ms;
    }
  }
</style>
