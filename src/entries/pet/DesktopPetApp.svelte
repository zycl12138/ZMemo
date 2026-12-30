<script lang="ts">
  import { untrack } from 'svelte';
  import {
    detectInitialPlatform,
    emitPetOpacityPreview,
    getDesktopPetState,
    getPetCatalog,
    getPetMemorySummary,
    getPetRpgState,
    getSettings,
    isTauriRuntime,
    onDesktopPetState,
    onPetCursorProximity,
    onPetFocusChanged,
    onPetMemoryChanged,
    onPetMenuDismiss,
    onPetOpacityPreview,
    onPetRpgChanged,
    onPetSignal,
    onSettingsChanged,
    petClaimMicroEvent,
    petCompletePomodoroNote,
    petDragEnd,
    petDragMove,
    petDragStart,
    petFeedItem,
    petJumpToHookAgent,
    petOpenHub,
    petOpenMysteryBox,
    petQuickNoteFromDrop,
    petSetChaseCursor,
    petSetFocusMode,
    petSetHitRegions,
    petSetMenuOpen,
    petStartPomodoro,
    petTriggerAction,
    updateSettings
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    DesktopPetAction,
    DesktopPetStateDto,
    PetBubbleKind,
    PetBubblePlacement,
    PetCatalogItemDto,
    PetCursorProximityEvent,
    PetDoubleClickAction,
    PetFocusMode,
    PetHitRegion,
    PetId,
    PetMenuLayoutDto,
    PetMoodKind,
    PetRpgStateDto,
    PetSignalEvent,
    PetSize,
    UnlistenFn
  } from '../../lib/ipc/types';
  import PetSprite from '../../lib/pet/PetSprite.svelte';
  import PetBowl from '../../lib/pet/PetBowl.svelte';
  import PetPropOverlay from '../../lib/pet/PetPropOverlay.svelte';
  import PetSceneOverlay from '../../lib/pet/PetSceneOverlay.svelte';
  import toyYarnBallUrl from '../../lib/pet/props/assets/toy_yarn_ball.webp';
  import { formatCompanionDaysLabel } from '../../lib/pet/memory';
  import { normalizeBowlState } from '../../lib/pet/routine';
  import {
    getAffectionHearts,
    getAffectionTierLabel,
    getMoodMeta,
    getZmemoPerchLabel
  } from '../../lib/pet/lines';
  import {
    DEFAULT_PET_GHOST_OPACITY,
    DEFAULT_PET_OPACITY,
    PET_SIZE_OPTIONS,
    isCustomPetId,
    normalizePetAnim,
    normalizePetGhostOpacity,
    normalizePetOpacity,
    normalizePetSize,
    resolvePetEffectiveOpacity,
    resolvePetSpecies,
    resolvePetSpriteWidth,
    resolvePetWindowSize,
    type PetAnim,
    type PetPose,
    type PetSpecies
  } from '../../lib/pet/species';
  import {
    ensureCustomPetPacksLoaded,
    getCustomPetPackByPetId
  } from '../../lib/pet/customPack/store.svelte';
  import { isBigActionAnim } from '../../lib/pet/clickReaction';
  import { PET_CURSOR_VARS_STYLE } from '../../lib/pet/cursors';
  import { getClipHitbox, type ClipId } from '../../lib/pet/xiaoman/clips';
  import { applySkinAttributes, resolveSkinId } from '../../lib/skins/registry';

  const STROKE_LIVE_PX = 8;
  const STROKE_SOFT_PX = 16;
  const STROKE_TRIGGER_PX = 38;
  const LIVE_PETTING_HOLD_MS = 520;
  const TEASE_COOLDOWN_MS = 6000;
  const CURSOR_TURN_COOLDOWN_MS = 2400;
  const CURSOR_GREET_COOLDOWN_MS = 10000;
  const PET_ACTOR_VERTICAL_PADDING_PX = 5;
  const PET_CLIMB_BOTTOM_OFFSET_PX = 24;
  const TOP_PILLS_TOP_PX = 4;
  const DEFAULT_TOP_PILLS_HEIGHT_PX = 20;
  const BUBBLE_SHIFT_DEFAULT_PX = 16;
  const BUBBLE_SHIFT_WITH_TOP_PILL_PX = 8;
  const SPECIES_CYCLE: readonly PetSpecies[] = ['puppy', 'cat', 'pixel', 'xiaoman'];
  const HEART_SLOTS = [1, 2, 3, 4, 5] as const;

  const SPECIES_SHORT_LABELS: Readonly<Record<PetSpecies, string>> = {
    puppy: '小狗',
    cat: '奶猫',
    pixel: '像素',
    xiaoman: '小满'
  };

  const FOCUS_MODE_OPTIONS: ReadonlyArray<{
    id: PetFocusMode;
    icon: string;
    label: string;
    title: string;
  }> = [
    { id: 'normal', icon: '🔔', label: '正常', title: '正常陪伴，显示对话气泡并可互动' },
    { id: 'muted', icon: '🔇', label: '静音', title: '仅保留安静动作，暂停对话气泡与捣乱' },
    { id: 'ghost', icon: '👻', label: '穿透', title: '鼠标直接穿透宠物操作背后窗口（托盘可恢复）' },
    { id: 'hidden', icon: '🙈', label: '隐藏', title: '暂时隐藏桌面宠物（托盘可随时唤回）' }
  ];

  const DOUBLE_CLICK_HINTS: Readonly<Record<PetDoubleClickAction, string>> = {
    ball: '双击丢球',
    hub: '双击打开养成中心',
    pomodoro: '双击专注番茄',
    ghost: '双击切换半透明穿透'
  };

  function normalizeFocusMode(raw: unknown): PetFocusMode {
    if (raw === 'ghost' || raw === 'hidden' || raw === 'muted') return raw;
    return 'normal';
  }

  function normalizeDoubleClickAction(raw: unknown): PetDoubleClickAction {
    if (raw === 'hub' || raw === 'pomodoro' || raw === 'ghost') return raw;
    return 'ball';
  }

  function formatShortTitle(title: string, maxChars = 12): string {
    const trimmed = title.trim() || '待办事项';
    return trimmed.length > maxChars ? `${trimmed.slice(0, maxChars)}…` : trimmed;
  }

  function resolveAdaptiveOverlayTop(params: {
    minTop: number;
    desiredShift: number;
    overlayHeight: number;
    fallbackHeight: number;
    safeGap: number;
    petTop: number;
  }): number {
    const effectiveHeight =
      params.overlayHeight > 0 ? params.overlayHeight : params.fallbackHeight;
    const desiredTop = params.minTop + params.desiredShift;
    const maxSafeTop = params.petTop - params.safeGap - effectiveHeight;
    return Math.round(Math.max(params.minTop, Math.min(desiredTop, maxSafeTop)));
  }

  type MenuActionId =
    | DesktopPetAction
    | 'trick'
    | 'toggle-chase'
    | 'toggle-mischief'
    | 'switch-pet';

  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';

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
    petMode: 'desktop',
    petMischiefEnabled: true,
    petRoutineEnabled: true,
    petSize: 'auto',
    petOpacity: DEFAULT_PET_OPACITY,
    petGhostOpacity: DEFAULT_PET_GHOST_OPACITY,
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
    launchAtLogin: false
  });

  let petState = $state<DesktopPetStateDto>({
    x: 0,
    y: 0,
    facing: 'right',
    surface: 'floor',
    pose: 'sit',
    anim: 'none',
    chasingCursor: false,
    sleeping: false,
    bubbleText: null,
    ballActive: false,
    ballX: 78,
    ballY: 120,
    mood: 'cozy',
    affection: 20,
    bubbleKind: 'chat',
    anchoredZmemoType: null,
    spriteWidth: 68,
    windowSize: 180,
    dragTiltDeg: 0,
    landingImpact: 0,
    typingPace: 'normal',
    bowlState: 'none',
    companionDays: 1,
    activeProps: [],
    expeditionActive: false,
    hookState: null,
    hookSummary: null,
    activeMicroEvent: null,
    activeToy: null,
    sceneBadge: null,
    skitProp: null
  });
  let companionDaysOverride = $state<number | null>(null);
  let focusMode = $state<PetFocusMode>('normal');
  let previewPetOpacity = $state<number | null>(null);
  let previewPetGhostOpacity = $state<number | null>(null);
  let rpgState = $state<PetRpgStateDto | null>(null);
  let purchasableSnacks = $state<PetCatalogItemDto[]>([]);
  let snackCatalogLoaded = false;
  let pendingBoxesCount = $state(0);
  let pomodoroActiveFlag = $state(false);
  let expeditionActiveFlag = $state(false);
  let completedPomodoroNote = $state<{ id: string; title: string } | null>(null);
  let localBubbleText = $state<string | null>(null);
  let localBubbleKind = $state<PetBubbleKind>('care');
  let isDropTarget = $state(false);

  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  let menuOpen = $state(false);
  let menuLayout = $state<PetMenuLayoutDto | null>(null);
  let isDragging = $state(false);
  let actorHovered = $state(false);
  let dangleTilt = $state(0);
  let showHearts = $state(false);
  let heartsKey = $state(0);
  let showSnackBurst = $state(false);
  let snackBurstKey = $state(0);
  let emoteKey = $state(0);
  let localTypingActive = $state(false);
  let localPerkActive = $state(false);
  let visualPose = $state<PetPose>('sit');
  let xiaomanClip = $state<ClipId>('sit');
  let cursorNear = $state(false);
  let cursorRelDx = $state(0);
  let cursorRelDy = $state(0);
  let dragStretchY = $state(1);

  // Smooth exit / transition states (finite, zero idle CPU)
  let turnAnimClass = $state('');
  let renderedBubbleText = $state<string | null>(null);
  let renderedBubbleKind = $state<PetBubbleKind>('chat');
  let bubbleLeaving = $state(false);
  let bubbleTextKey = $state(0);
  let renderedEmoteSymbol = $state<'!' | '?'>('?');
  let renderedEmoteMischief = $state(false);
  let emoteVisible = $state(false);
  let emoteLeaving = $state(false);
  let ballVisible = $state(false);
  let ballLeaving = $state(false);
  let lastBallX = $state(78);
  let lastBallY = $state(120);
  let zzzVisible = $state(false);
  let zzzLeaving = $state(false);

  const PET_INTERACTIVE_OVERLAY_SELECTOR = [
    '.desktop-bubble.is-interactive',
    '.desktop-emote.is-interactive',
    '.pet-mini-menu',
    '.desktop-mystery-box',
    '.desktop-pomo-pill',
    '.desktop-expedition-pill',
    '.desktop-pomo-done-wrap',
    '.desktop-hook-badge',
    '.desktop-coin-badge',
    '.desktop-toy-target',
    '.desktop-skit-box',
    '.desktop-gift-badge',
    '.desktop-taxi',
    '.desktop-taxi-sign',
    '.pet-prop-slot',
    '.pet-bowl-wrap'
  ].join(', ');
  const PET_HIT_PAD_PX = 2;
  const PET_HIT_EPSILON = 0.5;

  let stageEl = $state<HTMLDivElement | null>(null);
  let actorEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);
  let topPillsHeight = $state(0);
  let bubbleHeight = $state(0);
  let hookBadgeHeight = $state(0);
  let pomoDoneHeight = $state(0);
  let perchTipHeight = $state(0);

  // Non-reactive timers & rAF handles
  let dragRaf: number | null = null;
  let dblClickBallTimer: ReturnType<typeof setTimeout> | null = null;
  let heartTimer: ReturnType<typeof setTimeout> | null = null;
  let snackTimer: ReturnType<typeof setTimeout> | null = null;
  let typingTimer: ReturnType<typeof setTimeout> | null = null;
  let perkTimer: ReturnType<typeof setTimeout> | null = null;
  let turnTimer: ReturnType<typeof setTimeout> | null = null;
  let bubbleLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let localBubbleTimer: ReturnType<typeof setTimeout> | null = null;
  let emoteLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let ballLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let zzzLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let openingMysteryBox = false;
  let claimingMicroEvent = false;
  let completingPomodoroNote = false;
  let quickFeeding = false;
  let interactingToy = false;
  let jumpingHookAgent = false;

  let lastHeartsTriggerAt = 0;
  let lastSnackBurstAt = 0;
  let lastActorClickAt = 0;
  let fastClickStreak = 0;
  let prevFacingLeft: boolean | null = null;
  let turnToggle = false;
  let prevBubbleRaw: string | null = null;
  let prevEmoteShown = false;
  let prevBallShown = false;
  let prevZzzShown = false;

  let pointerDownActive = false;
  let pointerIdActive = -1;
  let downClientX = 0;
  let downClientY = 0;
  let lastDragClientX = 0;
  let didDragThisPointer = false;

  // Head-stroke petting & face-front cursor tease state
  let strokeLastX: number | null = null;
  let strokeDir: -1 | 0 | 1 = 0;
  let strokeSegDist = 0;
  let strokeTotalDist = 0;
  let strokeReversals = 0;
  let strokeWindowStart = 0;
  let lastSoftStrokeAt = 0;
  let lastPettedSentAt = 0;
  let lastTeaseSentAt = 0;
  let livePetting = $state(false);
  let petHandBias = $state(0);
  let petHandLift = $state(0);
  let livePettingTimer: ReturnType<typeof setTimeout> | null = null;
  let lastCursorTurnAt = 0;
  let lastCursorGreetAt = 0;
  let prevCursorNear = false;
  let prevDragStateY: number | null = null;

  let reportedMenuOpen = false;
  let lastMenuStageSize = 0;
  let menuSyncSeq = 0;
  let lastReportedHitRegions: PetHitRegion[] | null = null;
  let lastReportedHitDpr = 0;
  let scheduleHitRegionsImpl: (() => void) | null = null;
  let cancelPendingHitRegionsImpl: (() => void) | null = null;

  const isDesktopPetMode = $derived(settings.petMode === 'desktop');
  const isPetHitRegionsActive = $derived(
    runtimeKind === 'tauri' &&
      (settings.resolvedPlatform === 'windows' || settings.resolvedPlatform === 'macos')
  );
  const resolvedSkin = $derived(resolveSkinId(settings.skinId, settings.resolvedPlatform));
  const customPack = $derived(getCustomPetPackByPetId(settings.petId));
  const species = $derived.by((): PetSpecies | null => {
    if (settings.petId === 'none') return null;
    return resolvePetSpecies(settings.petId, resolvedSkin, customPack?.habitProfile) ?? 'puppy';
  });
  const speciesLabel = $derived(
    customPack ? customPack.name : species ? SPECIES_SHORT_LABELS[species] : '小狗'
  );
  const currentPetSize = $derived<PetSize>(normalizePetSize(settings.petSize));
  // Mirrors the in-window pet: with interaction off it only rests quietly.
  const petInteractive = $derived(settings.petInteractive !== false);
  const spriteWidth = $derived(
    Math.round(
      petState.spriteWidth ??
        resolvePetSpriteWidth(settings.petSize, settings.petId, customPack?.defaultWidth)
    )
  );

  $effect(() => {
    if (isCustomPetId(settings.petId)) {
      void ensureCustomPetPacksLoaded().catch(() => {});
    }
  });
  const stageSize = $derived(
    Math.round(petState.windowSize ?? resolvePetWindowSize(spriteWidth))
  );
  const bubblePlacement = $derived<PetBubblePlacement>(
    petState.bubblePlacement ?? 'top'
  );
  const visibleTopInStage = $derived(
    Math.max(0, Math.min(stageSize, Number(petState.visibleTopInStage ?? 0)))
  );
  const bubbleWingLeft = $derived(
    menuLayout ? 0 : Math.max(0, Math.round(Number(petState.bubbleWingLeft ?? 0)))
  );
  const bubbleWingRight = $derived(
    menuLayout ? 0 : Math.max(0, Math.round(Number(petState.bubbleWingRight ?? 0)))
  );
  const bubbleWingBottom = $derived(
    menuLayout ? 0 : Math.max(0, Math.round(Number(petState.bubbleWingBottom ?? 0)))
  );
  const rootWidth = $derived(
    menuLayout ? menuLayout.windowWidth : stageSize + bubbleWingLeft + bubbleWingRight
  );
  const rootHeight = $derived(
    menuLayout ? menuLayout.windowHeight : stageSize + bubbleWingBottom
  );
  const stageOffsetX = $derived(menuLayout ? menuLayout.stageOffsetX : bubbleWingLeft);
  const stageOffsetY = $derived(menuLayout ? menuLayout.stageOffsetY : 0);

  const effectiveDragging = $derived(isDragging || petState.surface === 'drag');
  const effectiveTilt = $derived(
    typeof petState.dragTiltDeg === 'number' && Number.isFinite(petState.dragTiltDeg)
      ? petState.dragTiltDeg
      : dangleTilt
  );
  const isClimbingSurface = $derived(
    petState.surface === 'climb-left' || petState.surface === 'climb-right'
  );
  // Wall side inside the pet canvas is determined by which way the pet faces toward the gripped wall!
  const wallOnLeft = $derived(isClimbingSurface && petState.facing === 'left');
  const wallOnRight = $derived(isClimbingSurface && petState.facing === 'right');

  const effectivePose = $derived.by((): PetPose => {
    if (effectiveDragging) return 'dangle';
    if (normalizePetAnim(petState.anim) === 'mantle') return 'climb';
    if (isClimbingSurface) return 'climb';
    // Cursor pursuit uses the air surface above the floor but still walks/runs.
    // A physical jump or drop has its own fall pose.
    if (petState.surface === 'air' && !petState.chasingCursor && petState.pose !== 'walk') return 'fall';
    if (localTypingActive && (petState.pose === 'sit' || petState.pose === 'stand' || petState.pose === 'lie')) {
      return 'sit';
    }
    return petState.pose;
  });

  const effectiveAnim = $derived.by((): PetAnim => {
    const backendAnim = normalizePetAnim(petState.anim);
    if (effectiveDragging) {
      return backendAnim === 'pickup' ? 'pickup' : 'dangle';
    }
    if (backendAnim === 'mantle') return 'mantle';
    if (isClimbingSurface) {
      // During `ScreenEdgePause` the pet clings calmly to the edge (`pose !== 'climb'`); stop pedaling paws!
      return petState.pose === 'climb' || backendAnim === 'climb' ? 'climb' : 'none';
    }
    if (backendAnim !== 'none') return backendAnim;
    if (localTypingActive) return 'type';
    if (localPerkActive) return 'perk';
    return 'none';
  });

  const isSleeping = $derived(
    (petState.sleeping &&
      effectivePose === 'sleep' &&
      effectiveAnim === 'none' &&
      !effectiveDragging &&
      !menuOpen) ||
      docHidden
  );

  const safeMood = $derived<PetMoodKind>(petState.mood ?? 'cozy');
  const moodMeta = $derived(getMoodMeta(safeMood));
  const safeAffection = $derived(
    Math.max(0, Math.min(100, Math.round(Number(petState.affection ?? 20))))
  );
  const companionDays = $derived(
    Math.max(1, Math.round(Number(companionDaysOverride ?? petState.companionDays ?? 1)))
  );
  const companionDaysText = $derived(formatCompanionDaysLabel(companionDays));
  const affectionTier = $derived(getAffectionTierLabel(safeAffection));
  const affectionHearts = $derived(getAffectionHearts(safeAffection));
  const effectiveBowlState = $derived.by(() => {
    if (
      settings.petRoutineEnabled === false ||
      isSleeping ||
      effectiveDragging ||
      isClimbingSurface ||
      petState.surface === 'air'
    ) {
      return 'none' as const;
    }
    return normalizeBowlState(petState.bowlState);
  });

  const safeBubbleKind = $derived<PetBubbleKind>(petState.bubbleKind ?? 'chat');
  const rpgEnabled = $derived(settings.petRpgEnabled !== false);
  const doubleClickAction = $derived<PetDoubleClickAction>(
    normalizeDoubleClickAction(settings.petDoubleClickAction)
  );
  const isGhostFocus = $derived(focusMode === 'ghost');
  const isMutedFocus = $derived(focusMode === 'muted');
  const isHiddenFocus = $derived(focusMode === 'hidden');
  const effectivePetOpacity = $derived(
    normalizePetOpacity(previewPetOpacity ?? settings.petOpacity, DEFAULT_PET_OPACITY)
  );
  const effectivePetGhostOpacity = $derived(
    normalizePetGhostOpacity(
      previewPetGhostOpacity ?? settings.petGhostOpacity,
      DEFAULT_PET_GHOST_OPACITY
    )
  );
  const isOpacityPreviewing = $derived(
    previewPetOpacity !== null || previewPetGhostOpacity !== null
  );
  const petVisualOpacity = $derived(
    resolvePetEffectiveOpacity(focusMode, effectivePetOpacity, effectivePetGhostOpacity)
  );
  const showPomodoroCompletePrompt = $derived(
    completedPomodoroNote !== null &&
      !menuOpen &&
      !isSleeping &&
      !isGhostFocus &&
      focusMode !== 'hidden' &&
      !isMutedFocus
  );
  const showPomodoroPill = $derived(
    pomodoroActiveFlag &&
      !menuOpen &&
      !isSleeping &&
      !isGhostFocus &&
      focusMode !== 'hidden' &&
      !showPomodoroCompletePrompt
  );
  const showExpeditionPill = $derived(
    expeditionActiveFlag &&
      !menuOpen &&
      !isSleeping &&
      !isGhostFocus &&
      focusMode !== 'hidden' &&
      !showPomodoroCompletePrompt
  );
  const hasTopStatusPill = $derived(showPomodoroPill || showExpeditionPill);
  const compactTopOverlay = $derived(hasTopStatusPill && stageSize <= 190);
  const effectiveActiveProps = $derived<string[]>(
    petState.activeProps !== undefined ? petState.activeProps : (rpgState?.activeProps ?? [])
  );
  const isTaxiRiding = $derived(
    petState.skitProp === 'taxi-ride-a' || petState.skitProp === 'taxi-ride-b'
  );
  const isTaxiInCar = $derived(isTaxiRiding || petState.skitProp === 'taxi-board');
  const isTaxiBounce = $derived(petState.skitProp === 'taxi-ride-b');
  const isTaxiActive = $derived(isTaxiInCar || petState.skitProp === 'taxi-hail');
  const taxiRiderStyle = $derived.by((): string | undefined => {
    if (!isTaxiInCar) return undefined;
    const taxiW = Math.round(Math.max(118, Math.min(spriteWidth * 1.62, stageSize - 4)));
    const taxiH = Math.round(taxiW * 0.5375);
    const shiftX = Math.round(taxiW * 0.047 * (facingLeft ? -1 : 1));
    const liftPx =
      species === 'xiaoman' ? Math.round(taxiH * 0.35) : Math.round(taxiH * 0.31);
    const scale = species === 'xiaoman' ? 0.25 : 0.34;
    return `--taxi-shift-x:${shiftX}px;--taxi-lift:${liftPx}px;--taxi-scale:${scale};`;
  });
  const showPropOverlay = $derived(
    rpgEnabled &&
      effectiveActiveProps.length > 0 &&
      !isClimbingSurface &&
      !isTaxiActive &&
      petState.surface !== 'air' &&
      !effectiveDragging &&
      focusMode !== 'hidden'
  );
  const skitHighlightedProp = $derived.by((): string | null => {
    switch (petState.skitProp) {
      case 'coffee-sniff':
        return 'prop-coffee-mug';
      case 'plant-poke':
        return 'prop-mini-plant';
      case 'lamp-cozy':
        return 'prop-night-lamp';
      case 'book-read':
        return 'prop-story-book';
      default:
        return null;
    }
  });
  const skitHiddenProp = $derived(
    petState.skitProp === 'box-hide' || petState.skitProp === 'box-pop'
      ? 'prop-cardboard-box'
      : null
  );
  const skitLampLit = $derived(petState.skitProp === 'lamp-cozy');
  const hitRegionToyClickable = $derived(
    Boolean(petState.activeToy?.visible && petState.activeToy?.clickable && !petState.activeToy?.caught)
  );
  const hitRegionToyX = $derived(hitRegionToyClickable ? (petState.activeToy?.x ?? null) : null);
  const hitRegionToyY = $derived(hitRegionToyClickable ? (petState.activeToy?.y ?? null) : null);
  const hitRegionToyCount = $derived(
    hitRegionToyClickable ? (petState.activeToy?.count ?? null) : null
  );
  const hitRegionSkitProp = $derived(petState.skitProp ?? null);
  const hitRegionSceneBadge = $derived(petState.sceneBadge ?? null);
  const xiaomanPeekMode = $derived(
    species === 'xiaoman' &&
      (petState.skitProp === 'box-hide' ||
        petState.skitProp === 'peek-edge' ||
        isTaxiInCar)
  );
  const xiaomanBoxHideTuck = $derived(
    species === 'xiaoman' &&
      petState.skitProp === 'box-hide' &&
      !isClimbingSurface &&
      !effectiveDragging
  );
  const svgBoxHideTuck = $derived(
    species !== 'xiaoman' &&
      petState.skitProp === 'box-hide' &&
      !isClimbingSurface &&
      !effectiveDragging
  );
  const svgPeekEdge = $derived(
    species !== 'xiaoman' &&
      petState.skitProp === 'peek-edge' &&
      !isClimbingSurface &&
      !effectiveDragging
  );
  const throwToyMeta = $derived.by(() => {
    if (species === 'puppy') return { icon: '🥏', label: '飞盘' };
    if (species === 'pixel') return { icon: '🛸', label: '飞碟' };
    return { icon: '✈️', label: '纸飞机' };
  });
  const normalizedHookState = $derived((petState.hookState ?? '').trim().toLowerCase());
  const trimmedHookSummary = $derived((petState.hookSummary ?? '').trim());
  const showHookBadge = $derived(
    Boolean(normalizedHookState && normalizedHookState !== 'idle' && trimmedHookSummary) &&
      !menuOpen &&
      !isSleeping &&
      !isMutedFocus &&
      !isGhostFocus &&
      focusMode !== 'hidden' &&
      !showPomodoroCompletePrompt &&
      !petState.bubbleText &&
      !renderedBubbleText &&
      !localBubbleText
  );
  const hookBadgeTone = $derived.by(() => {
    if (normalizedHookState === 'needs_attention') return 'attention';
    if (normalizedHookState === 'error') return 'error';
    if (normalizedHookState === 'success') return 'success';
    return 'working';
  });
  const firstOwnedSnack = $derived.by((): { id: string; name: string; icon: string; count: number } | null => {
    const inv = rpgState?.inventory;
    if (!inv) return null;
    if (purchasableSnacks.length > 0) {
      for (const item of purchasableSnacks) {
        const count = inv[item.id] ?? 0;
        if (count > 0) {
          return { id: item.id, name: item.name, icon: item.icon, count };
        }
      }
      return null;
    }
    const fallbackOrder: readonly { id: string; name: string; icon: string }[] = [
      { id: 'dried-fish', name: '小鱼干冻干', icon: '🐟' },
      { id: 'cream-puff', name: '奶油小泡芙', icon: '🧁' },
      { id: 'iced-coffee', name: '冰美式回神', icon: '🧋' },
      { id: 'lucky-cookie', name: '幸运饼干', icon: '🥠' }
    ];
    for (const item of fallbackOrder) {
      const count = inv[item.id] ?? 0;
      if (count > 0) {
        return { ...item, count };
      }
    }
    return null;
  });
  const showMysteryBox = $derived(
    rpgEnabled &&
      pendingBoxesCount > 0 &&
      !isGhostFocus &&
      focusMode !== 'hidden' &&
      !isSleeping &&
      !menuOpen &&
      !effectiveDragging
  );
  const activeCoinMicroEvent = $derived(
    petState.activeMicroEvent && petState.activeMicroEvent.kind === 'coin'
      ? petState.activeMicroEvent
      : null
  );
  const showMicroEventCoinBadge = $derived(
    rpgEnabled &&
      activeCoinMicroEvent !== null &&
      focusMode !== 'ghost' &&
      focusMode !== 'muted' &&
      focusMode !== 'hidden' &&
      !isSleeping &&
      !menuOpen &&
      !effectiveDragging
  );
  const perchLabel = $derived(getZmemoPerchLabel(petState.anchoredZmemoType));
  const isPerchedOnZmemo = $derived(petState.anchoredZmemoType !== null);

  const isOnekoAlert = $derived(effectiveAnim === 'alert');
  const showEmoteBadge = $derived(
    !isSleeping &&
      !menuOpen &&
      !effectiveDragging &&
      !isOnekoAlert &&
      (safeMood === 'needy' || safeMood === 'mischief')
  );
  const emoteSymbol = $derived(
    safeMood === 'mischief' ? '!' : '?'
  );

  const showPerchTooltip = $derived(
    isPerchedOnZmemo &&
      perchLabel !== null &&
      actorHovered &&
      !petState.bubbleText &&
      !localBubbleText &&
      !isMutedFocus &&
      !showPomodoroCompletePrompt &&
      !menuOpen &&
      !effectiveDragging &&
      !isSleeping
  );

  const actorTitle = $derived.by(() => {
    if (perchLabel) {
      return `${perchLabel} · ${moodMeta.emoji} ${moodMeta.label}（亲密度 ${safeAffection}）`;
    }
    return `${moodMeta.emoji} ${moodMeta.label} · 亲密度 ${safeAffection}（单击互动、${DOUBLE_CLICK_HINTS[doubleClickAction]}、拖拽抛投、右键菜单）`;
  });

  const facingLeft = $derived.by(() => {
    if (isClimbingSurface) return wallOnLeft;
    return petState.facing === 'left';
  });
  const mysteryBoxOnLeft = $derived(
    wallOnRight || (!wallOnLeft && !facingLeft && effectiveBowlState !== 'none')
  );
  // While climbing a wall, NEVER place the coin badge on the wall side (overflow: hidden clips it);
  // stack both badges vertically on the open side instead.
  const microEventCoinOnLeft = $derived(
    wallOnRight
      ? true
      : wallOnLeft
        ? false
        : showMysteryBox
          ? !mysteryBoxOnLeft
          : !facingLeft && effectiveBowlState !== 'none'
  );
  const microEventCoinStacked = $derived(
    showMysteryBox && microEventCoinOnLeft === mysteryBoxOnLeft
  );

  const landImpactVars = $derived.by(() => {
    const impact = Math.max(0.15, Math.min(1, Number(petState.landingImpact ?? 0.4)));
    const sx = (1 + 0.24 * impact).toFixed(3);
    const sy = (1 - 0.22 * impact).toFixed(3);
    const rx = (1 - 0.05 * impact).toFixed(3);
    const ry = (1 + 0.07 * impact).toFixed(3);
    return `--land-sx:${sx};--land-sy:${sy};--land-rx:${rx};--land-ry:${ry};`;
  });

  const clampedBallX = $derived(
    Math.max(10, Math.min(stageSize - 18, Math.round(petState.ballX)))
  );
  const clampedBallY = $derived(
    Math.max(10, Math.min(stageSize - 18, Math.round(petState.ballY)))
  );
  const bubbleMaxWidth = $derived(Math.max(142, stageSize - 12));
  const petSpriteHeight = $derived(Math.round((spriteWidth * 52) / 60));
  const petHeadTop = $derived(
    stageSize -
      (isClimbingSurface ? PET_CLIMB_BOTTOM_OFFSET_PX : 0) -
      (petSpriteHeight + PET_ACTOR_VERTICAL_PADDING_PX)
  );
  const topPillsTop = $derived(Math.max(TOP_PILLS_TOP_PX, Math.ceil(visibleTopInStage) + 4));
  const topPillsBottom = $derived(
    hasTopStatusPill
      ? topPillsTop + (topPillsHeight > 0 ? topPillsHeight : DEFAULT_TOP_PILLS_HEIGHT_PX)
      : Math.ceil(visibleTopInStage)
  );
  const petHalfSpanPx = $derived(
    Math.round(spriteWidth * (species === 'xiaoman' ? 0.5 : 0.46))
  );
  const petLeftEdgePx = $derived(
    wallOnLeft
      ? 0
      : wallOnRight
        ? Math.max(0, stageSize - spriteWidth)
        : Math.max(0, Math.round(stageSize * 0.5 - petHalfSpanPx))
  );
  const petRightEdgePx = $derived(
    wallOnRight
      ? stageSize
      : wallOnLeft
        ? Math.min(stageSize, spriteWidth)
        : Math.min(stageSize, Math.round(stageSize * 0.5 + petHalfSpanPx))
  );
  const bubbleTop = $derived.by(() => {
    const isNote = renderedBubbleKind === 'note';
    const hasTail = renderedBubbleKind === 'chat' || renderedBubbleKind === 'mischief';
    const baseMin = hasTopStatusPill ? topPillsBottom + (isNote ? 7 : 4) : isNote ? 8 : 6;
    const minTop = Math.max(Math.ceil(visibleTopInStage) + 6, baseMin);
    return resolveAdaptiveOverlayTop({
      minTop,
      desiredShift: hasTopStatusPill ? BUBBLE_SHIFT_WITH_TOP_PILL_PX : BUBBLE_SHIFT_DEFAULT_PX,
      overlayHeight: bubbleHeight,
      fallbackHeight: isNote ? 48 : 40,
      safeGap: hasTail ? 14 : isNote ? 12 : 10,
      petTop: petHeadTop
    });
  });
  const hookBadgeTop = $derived(
    resolveAdaptiveOverlayTop({
      minTop: Math.max(Math.ceil(visibleTopInStage) + 6, hasTopStatusPill ? topPillsBottom + 4 : 6),
      desiredShift: hasTopStatusPill ? BUBBLE_SHIFT_WITH_TOP_PILL_PX : BUBBLE_SHIFT_DEFAULT_PX,
      overlayHeight: hookBadgeHeight,
      fallbackHeight: 36,
      safeGap: 10,
      petTop: petHeadTop
    })
  );
  const pomoDoneTop = $derived(
    resolveAdaptiveOverlayTop({
      minTop: Math.max(Math.ceil(visibleTopInStage) + 6, 6),
      desiredShift: BUBBLE_SHIFT_DEFAULT_PX,
      overlayHeight: pomoDoneHeight,
      fallbackHeight: 40,
      safeGap: 10,
      petTop: petHeadTop
    })
  );
  const perchTipTop = $derived(
    resolveAdaptiveOverlayTop({
      minTop: Math.max(
        Math.ceil(visibleTopInStage) + 6,
        hasTopStatusPill ? topPillsBottom + 6 : 22
      ),
      desiredShift: hasTopStatusPill ? 6 : 0,
      overlayHeight: perchTipHeight,
      fallbackHeight: 22,
      safeGap: 10,
      petTop: petHeadTop
    })
  );

  function buildOverlayPlacementStyle(
    placement: PetBubblePlacement,
    overlayHeight: number,
    fallbackHeight: number,
    topPos: number
  ): string {
    if (placement === 'left') {
      const availLeft = stageOffsetX + petLeftEdgePx - 14;
      const maxW = Math.max(100, Math.min(166, availLeft));
      const rightPx =
        stageOffsetX > 0 || availLeft >= 100
          ? stageSize - petLeftEdgePx + 8
          : Math.max(6, stageSize - maxW - 6);
      const effH = overlayHeight > 0 ? overlayHeight : fallbackHeight;
      const sideTop = Math.round(
        Math.max(visibleTopInStage + 6, Math.min(stageSize - effH - 6, petHeadTop + 8))
      );
      return `max-width:${maxW}px;right:${rightPx}px;top:${sideTop}px;`;
    }
    if (placement === 'right') {
      const availRight = stageSize - petRightEdgePx + bubbleWingRight - 14;
      const maxW = Math.max(100, Math.min(166, availRight));
      const leftPx =
        bubbleWingRight > 0 || availRight >= 100
          ? petRightEdgePx + 8
          : Math.max(6, stageSize - maxW - 6);
      const effH = overlayHeight > 0 ? overlayHeight : fallbackHeight;
      const sideTop = Math.round(
        Math.max(visibleTopInStage + 6, Math.min(stageSize - effH - 6, petHeadTop + 8))
      );
      return `max-width:${maxW}px;left:${leftPx}px;top:${sideTop}px;`;
    }
    if (placement === 'bottom') {
      const effH = overlayHeight > 0 ? overlayHeight : fallbackHeight;
      const bottomTop =
        bubbleWingBottom >= 32
          ? stageSize + 8
          : Math.max(Math.ceil(visibleTopInStage) + 6, stageSize - effH - 4);
      return `max-width:${bubbleMaxWidth}px;top:${Math.round(bottomTop)}px;`;
    }
    return `max-width:${bubbleMaxWidth}px;top:${topPos}px;`;
  }

  const bubblePlacementStyle = $derived(
    buildOverlayPlacementStyle(
      bubblePlacement,
      bubbleHeight,
      renderedBubbleKind === 'note' ? 48 : 40,
      bubbleTop
    )
  );
  const hookBadgePlacementStyle = $derived(
    buildOverlayPlacementStyle(bubblePlacement, hookBadgeHeight, 36, hookBadgeTop)
  );
  const pomoDonePlacementStyle = $derived(
    buildOverlayPlacementStyle(bubblePlacement, pomoDoneHeight, 40, pomoDoneTop)
  );
  const perchTipPlacementStyle = $derived(
    buildOverlayPlacementStyle(bubblePlacement, perchTipHeight, 22, perchTipTop)
  );

  // 80px near-cursor awareness: real-time SVG eye tracking & subtle look-up lean (0 timers, 0% idle CPU)
  const cursorAwareActive = $derived(
    cursorNear &&
      petInteractive &&
      !isSleeping &&
      !docHidden &&
      !menuOpen &&
      !effectiveDragging &&
      !isGhostFocus &&
      !isHiddenFocus &&
      !isClimbingSurface &&
      !isTaxiActive
  );
  // `cursorRelDx` / `cursorRelDy` are normalized to [-1, 1] by Rust `pet_input::compute_cursor_proximity`.
  const petEyeX = $derived(
    cursorAwareActive
      ? Number(
          Math.max(-2.6, Math.min(2.6, (facingLeft ? -cursorRelDx : cursorRelDx) * 2.6)).toFixed(2)
        )
      : 0
  );
  const petEyeY = $derived(
    cursorAwareActive ? Number(Math.max(-2.0, Math.min(2.0, cursorRelDy * 2.0)).toFixed(2)) : 0
  );
  const xiaomanLookX = $derived(
    species === 'xiaoman' && cursorAwareActive
      ? Number(
          Math.max(-1, Math.min(1, facingLeft ? -cursorRelDx : cursorRelDx)).toFixed(3)
        )
      : 0
  );
  const xiaomanLookY = $derived(
    species === 'xiaoman' && cursorAwareActive
      ? Number(Math.max(-1, Math.min(1, cursorRelDy)).toFixed(3))
      : 0
  );
  const cursorLookStyle = $derived.by((): string | undefined => {
    if (!cursorAwareActive || species === 'xiaoman') return undefined;
    const leanDeg = Math.max(-3.0, Math.min(3.0, cursorRelDx * 3.0));
    const liftY = cursorRelDy < -0.15 ? -2.2 : -0.8;
    return `transform:translate3d(0, ${liftY.toFixed(1)}px, 0) rotate(${leanDeg.toFixed(2)}deg);`;
  });
  const dragWrapStyle = $derived.by((): string | undefined => {
    const swinging = effectiveDragging || Math.abs(effectiveTilt) > 0.25;
    const stretched = effectiveDragging && Math.abs(dragStretchY - 1) > 0.004;
    if (!swinging && !stretched) return undefined;
    const rot = effectiveTilt.toFixed(1);
    if (!stretched) return `transform:rotate(${rot}deg);`;
    const sy = dragStretchY;
    const sx = 1 / Math.sqrt(sy);
    return `transform:rotate(${rot}deg) scale(${sx.toFixed(3)}, ${sy.toFixed(3)});`;
  });

  function clearTransientTimers(): void {
    clearLivePetting();
    if (dragRaf !== null) {
      cancelAnimationFrame(dragRaf);
      dragRaf = null;
    }
    if (dblClickBallTimer !== null) {
      clearTimeout(dblClickBallTimer);
      dblClickBallTimer = null;
    }
    if (heartTimer !== null) {
      clearTimeout(heartTimer);
      heartTimer = null;
    }
    if (snackTimer !== null) {
      clearTimeout(snackTimer);
      snackTimer = null;
    }
    if (typingTimer !== null) {
      clearTimeout(typingTimer);
      typingTimer = null;
    }
    if (perkTimer !== null) {
      clearTimeout(perkTimer);
      perkTimer = null;
    }
    if (turnTimer !== null) {
      clearTimeout(turnTimer);
      turnTimer = null;
    }
    if (bubbleLeaveTimer !== null) {
      clearTimeout(bubbleLeaveTimer);
      bubbleLeaveTimer = null;
    }
    if (localBubbleTimer !== null) {
      clearTimeout(localBubbleTimer);
      localBubbleTimer = null;
    }
    if (emoteLeaveTimer !== null) {
      clearTimeout(emoteLeaveTimer);
      emoteLeaveTimer = null;
    }
    if (ballLeaveTimer !== null) {
      clearTimeout(ballLeaveTimer);
      ballLeaveTimer = null;
    }
    if (zzzLeaveTimer !== null) {
      clearTimeout(zzzLeaveTimer);
      zzzLeaveTimer = null;
    }
  }

  function triggerHearts(): void {
    if (docHidden) return;
    const now = Date.now();
    if (now - lastHeartsTriggerAt < 220 && showHearts) return;
    lastHeartsTriggerAt = now;
    if (heartTimer !== null) clearTimeout(heartTimer);
    showHearts = true;
    heartsKey += 1;
    heartTimer = setTimeout(() => {
      heartTimer = null;
      showHearts = false;
    }, 980);
  }

  function triggerSnackBurst(): void {
    if (docHidden) return;
    const now = Date.now();
    if (now - lastSnackBurstAt < 220 && showSnackBurst) return;
    lastSnackBurstAt = now;
    if (snackTimer !== null) clearTimeout(snackTimer);
    showSnackBurst = true;
    snackBurstKey += 1;
    snackTimer = setTimeout(() => {
      snackTimer = null;
      showSnackBurst = false;
    }, 900);
  }

  function resetTransientPointerState(): void {
    menuOpen = false;
    actorHovered = false;
    isDropTarget = false;
    isDragging = false;
    pointerDownActive = false;
    pointerIdActive = -1;
    didDragThisPointer = false;
    dangleTilt = 0;
    dragStretchY = 1;
    prevDragStateY = null;
    cursorNear = false;
    prevCursorNear = false;
    strokeLastX = null;
    strokeDir = 0;
    strokeSegDist = 0;
    strokeTotalDist = 0;
    strokeReversals = 0;
    clearLivePetting();
    if (dragRaf !== null) {
      cancelAnimationFrame(dragRaf);
      dragRaf = null;
    }
    if (dblClickBallTimer !== null) {
      clearTimeout(dblClickBallTimer);
      dblClickBallTimer = null;
    }
  }

  function applyFocusMode(nextRaw: unknown): void {
    const nextFocus = normalizeFocusMode(nextRaw);
    focusMode = nextFocus;
    if (nextFocus === 'ghost' || nextFocus === 'hidden') {
      resetTransientPointerState();
    }
    if (nextFocus === 'muted' || nextFocus === 'hidden') {
      if (localBubbleTimer !== null) {
        clearTimeout(localBubbleTimer);
        localBubbleTimer = null;
      }
      if (bubbleLeaveTimer !== null) {
        clearTimeout(bubbleLeaveTimer);
        bubbleLeaveTimer = null;
      }
      localBubbleText = null;
      renderedBubbleText = null;
      bubbleHeight = 0;
      bubbleLeaving = false;
      prevBubbleRaw = null;
    }
    if (nextFocus === 'hidden') {
      clearTransientTimers();
      showHearts = false;
      showSnackBurst = false;
      emoteVisible = false;
      emoteLeaving = false;
      ballVisible = false;
      ballLeaving = false;
      zzzVisible = false;
      zzzLeaving = false;
    }
  }

  function showLocalBubble(
    text: string,
    kind: PetBubbleKind = 'care',
    durationMs = 3600
  ): void {
    if (docHidden || isSleeping || isMutedFocus || isHiddenFocus) return;
    if (localBubbleTimer !== null) {
      clearTimeout(localBubbleTimer);
      localBubbleTimer = null;
    }
    localBubbleText = text;
    localBubbleKind = kind;
    localBubbleTimer = setTimeout(() => {
      localBubbleTimer = null;
      localBubbleText = null;
    }, durationMs);
  }

  function applyIncomingRpgState(nextRpg: PetRpgStateDto): void {
    rpgState = nextRpg;
    if (typeof nextRpg.pendingBoxes === 'number' && Number.isFinite(nextRpg.pendingBoxes)) {
      pendingBoxesCount = Math.max(0, Math.round(nextRpg.pendingBoxes));
    }
    pomodoroActiveFlag = Boolean(nextRpg.pomodoro?.active);
    if (nextRpg.activeExpedition !== undefined) {
      expeditionActiveFlag = Boolean(nextRpg.activeExpedition);
    }
    if (nextRpg.pomodoro?.justCompletedNoteId) {
      completedPomodoroNote = {
        id: nextRpg.pomodoro.justCompletedNoteId,
        title: nextRpg.pomodoro.justCompletedNoteTitle || '待办事项'
      };
    } else {
      completedPomodoroNote = null;
    }
  }

  async function ensureSnackCatalogLoaded(): Promise<void> {
    if (snackCatalogLoaded || !rpgEnabled) return;
    snackCatalogLoaded = true;
    try {
      const cat = await getPetCatalog();
      purchasableSnacks = cat.items.filter((it) => it.category === 'snack' && it.price > 0);
    } catch {
      snackCatalogLoaded = false;
    }
  }

  async function refreshRpgState(): Promise<void> {
    if (!rpgEnabled) return;
    try {
      const nextRpg = await getPetRpgState();
      applyIncomingRpgState(nextRpg);
    } catch {
      // Ignore transient RPG load failures
    }
  }

  function applyIncomingPetState(nextState: DesktopPetStateDto): void {
    const prevPose = petState.pose;
    const prevAnim = normalizePetAnim(petState.anim);
    const prevMood = petState.mood;
    const nextAnim = normalizePetAnim(nextState.anim);

    const normalizedNext: DesktopPetStateDto = {
      ...nextState,
      activeToy: nextState.activeToy ?? null,
      sceneBadge: nextState.sceneBadge ?? null,
      skitProp: nextState.skitProp ?? null
    };

    if (settings.petRpgEnabled === false && normalizedNext.activeMicroEvent?.kind === 'coin') {
      const coinBubble = normalizedNext.activeMicroEvent.bubbleText;
      petState = {
        ...normalizedNext,
        activeMicroEvent: null,
        bubbleText:
          normalizedNext.bubbleText && coinBubble && normalizedNext.bubbleText === coinBubble
            ? null
            : normalizedNext.bubbleText
      };
    } else {
      petState = normalizedNext;
    }

    if (nextState.focusMode !== undefined) {
      applyFocusMode(nextState.focusMode);
    }
    if (typeof nextState.pendingBoxes === 'number' && Number.isFinite(nextState.pendingBoxes)) {
      pendingBoxesCount = Math.max(0, Math.round(nextState.pendingBoxes));
    }
    if (typeof nextState.pomodoroActive === 'boolean') {
      pomodoroActiveFlag = nextState.pomodoroActive;
    }
    if (typeof nextState.expeditionActive === 'boolean') {
      expeditionActiveFlag = nextState.expeditionActive;
    }

    // Sync local drag flag & subtle vertical velocity inertia cushion during scruff drag
    if (nextState.surface === 'drag') {
      if (prevDragStateY !== null) {
        const dy = nextState.y - prevDragStateY;
        const targetStretch = Math.max(0.96, Math.min(1.05, 1 + dy * 0.0022));
        dragStretchY = Number((dragStretchY * 0.65 + targetStretch * 0.35).toFixed(3));
      }
      prevDragStateY = nextState.y;
    } else {
      prevDragStateY = null;
      if (dragStretchY !== 1) dragStretchY = 1;
    }

    if (nextState.surface !== 'drag' && isDragging) {
      isDragging = false;
      pointerDownActive = false;
      pointerIdActive = -1;
      dangleTilt = 0;
      if (dragRaf !== null) {
        cancelAnimationFrame(dragRaf);
        dragRaf = null;
      }
    }

    if (
      (nextState.pose === 'petted' && prevPose !== 'petted') ||
      (nextAnim === 'petted' && prevAnim !== 'petted')
    ) {
      triggerHearts();
    }
    if (
      (nextAnim === 'eat' && prevAnim !== 'eat') ||
      (nextAnim === 'pixel-charge' &&
        nextState.bowlState === 'eating' &&
        prevAnim !== 'pixel-charge')
    ) {
      triggerSnackBurst();
      triggerHearts();
    }
    if (typeof nextState.companionDays === 'number' && nextState.companionDays >= 1) {
      companionDaysOverride = nextState.companionDays;
    }
    if (
      (nextAnim === 'alert' && prevAnim !== 'alert') ||
      ((nextState.mood === 'needy' || nextState.mood === 'mischief') &&
        nextState.mood !== prevMood)
    ) {
      emoteKey += 1;
    }
  }

  function handleIncomingSignal(evt: PetSignalEvent): void {
    if (docHidden || isDragging || !petInteractive) return;
    if (evt.signal === 'typing') {
      localTypingActive = true;
      if (typingTimer !== null) clearTimeout(typingTimer);
      typingTimer = setTimeout(() => {
        typingTimer = null;
        localTypingActive = false;
      }, 380);
    } else if (
      evt.signal === 'note-completed' ||
      evt.signal === 'all-done' ||
      evt.signal === 'celebrate'
    ) {
      triggerHearts();
    } else if (evt.signal === 'note-added') {
      localPerkActive = true;
      if (perkTimer !== null) clearTimeout(perkTimer);
      perkTimer = setTimeout(() => {
        perkTimer = null;
        localPerkActive = false;
      }, 1500);
    }
  }

  // Smooth non-squashing horizontal pivot when facing flips (never interpolates scaleX through 0!)
  $effect(() => {
    const curLeft = facingLeft;
    const climbing = isClimbingSurface;
    const dragging = effectiveDragging;
    const sleepingNow = isSleeping;
    untrack(() => {
      const prev = prevFacingLeft;
      prevFacingLeft = curLeft;
      if (prev === null || prev === curLeft || climbing || dragging || sleepingNow || docHidden) {
        return;
      }
      if (turnTimer !== null) clearTimeout(turnTimer);
      turnToggle = !turnToggle;
      turnAnimClass = turnToggle ? 'is-turn-a' : 'is-turn-b';
      turnTimer = setTimeout(() => {
        turnTimer = null;
        turnAnimClass = '';
      }, 150);
    });
  });

  // Smooth bubble appear, in-place text swap, and fade-out exit
  $effect(() => {
    const suppressedCoinBubble =
      !rpgEnabled &&
      petState.activeMicroEvent?.kind === 'coin' &&
      Boolean(petState.bubbleText) &&
      petState.bubbleText === petState.activeMicroEvent.bubbleText;
    const backendBubble = suppressedCoinBubble ? null : petState.bubbleText;
    const rawText = localBubbleText ?? backendBubble;
    const nextKind = localBubbleText ? localBubbleKind : safeBubbleKind;
    const nextText =
      !menuOpen && !isSleeping && !isMutedFocus && !showPomodoroCompletePrompt ? rawText : null;
    untrack(() => {
      if (nextText) {
        if (bubbleLeaveTimer !== null) {
          clearTimeout(bubbleLeaveTimer);
          bubbleLeaveTimer = null;
        }
        const sameBox = renderedBubbleText !== null && !bubbleLeaving && renderedBubbleKind === nextKind;
        if (nextText !== prevBubbleRaw || !sameBox) {
          bubbleTextKey += 1;
        }
        renderedBubbleText = nextText;
        renderedBubbleKind = nextKind;
        bubbleLeaving = false;
        prevBubbleRaw = nextText;
      } else {
        prevBubbleRaw = null;
        if (renderedBubbleText && !bubbleLeaving) {
          if (docHidden || isSleeping || isMutedFocus) {
            renderedBubbleText = null;
            bubbleHeight = 0;
            bubbleLeaving = false;
          } else {
            bubbleLeaving = true;
            if (bubbleLeaveTimer !== null) clearTimeout(bubbleLeaveTimer);
            bubbleLeaveTimer = setTimeout(() => {
              bubbleLeaveTimer = null;
              renderedBubbleText = null;
              bubbleHeight = 0;
              bubbleLeaving = false;
            }, 170);
          }
        }
      }
    });
  });

  // Smooth mood emote badge appear & fade-out exit
  $effect(() => {
    const shown = showEmoteBadge;
    const sym = emoteSymbol;
    const mischief = isOnekoAlert || safeMood === 'mischief';
    untrack(() => {
      if (shown) {
        if (emoteLeaveTimer !== null) {
          clearTimeout(emoteLeaveTimer);
          emoteLeaveTimer = null;
        }
        renderedEmoteSymbol = sym;
        renderedEmoteMischief = mischief;
        emoteVisible = true;
        emoteLeaving = false;
        scheduleHitRegionsImpl?.();
      } else if (prevEmoteShown && emoteVisible) {
        if (docHidden || isSleeping) {
          emoteVisible = false;
          emoteLeaving = false;
          scheduleHitRegionsImpl?.();
        } else {
          emoteLeaving = true;
          scheduleHitRegionsImpl?.();
          if (emoteLeaveTimer !== null) clearTimeout(emoteLeaveTimer);
          emoteLeaveTimer = setTimeout(() => {
            emoteLeaveTimer = null;
            emoteVisible = false;
            emoteLeaving = false;
            scheduleHitRegionsImpl?.();
          }, 160);
        }
      }
      prevEmoteShown = shown;
    });
  });

  // Smooth wool ball appear & fade-out exit (suppressed in WebView when native toy window draws it)
  const showDesktopBall = $derived(
    petState.ballActive &&
      !petState.nativeToyActive &&
      effectiveAnim !== 'push-ball' &&
      effectiveAnim !== 'fetch-ball'
  );
  $effect(() => {
    const shown = showDesktopBall;
    const bx = clampedBallX;
    const by = clampedBallY;
    untrack(() => {
      if (shown) {
        if (ballLeaveTimer !== null) {
          clearTimeout(ballLeaveTimer);
          ballLeaveTimer = null;
        }
        lastBallX = bx;
        lastBallY = by;
        ballVisible = true;
        ballLeaving = false;
      } else if (prevBallShown && ballVisible) {
        if (docHidden || isSleeping) {
          ballVisible = false;
          ballLeaving = false;
        } else {
          ballLeaving = true;
          if (ballLeaveTimer !== null) clearTimeout(ballLeaveTimer);
          ballLeaveTimer = setTimeout(() => {
            ballLeaveTimer = null;
            ballVisible = false;
            ballLeaving = false;
          }, 190);
        }
      }
      prevBallShown = shown;
    });
  });

  // Smooth sleep Zzz fade-in & wake fade-out
  const showZzz = $derived(effectivePose === 'sleep' && !menuOpen);
  $effect(() => {
    const shown = showZzz;
    untrack(() => {
      if (shown) {
        if (zzzLeaveTimer !== null) {
          clearTimeout(zzzLeaveTimer);
          zzzLeaveTimer = null;
        }
        zzzVisible = true;
        zzzLeaving = false;
      } else if (prevZzzShown && zzzVisible) {
        if (docHidden) {
          zzzVisible = false;
          zzzLeaving = false;
        } else {
          zzzLeaving = true;
          if (zzzLeaveTimer !== null) clearTimeout(zzzLeaveTimer);
          zzzLeaveTimer = setTimeout(() => {
            zzzLeaveTimer = null;
            zzzVisible = false;
            zzzLeaving = false;
          }, 170);
        }
      }
      prevZzzShown = shown;
    });
  });

  // Sync skin & zero-CPU sleep attributes onto <html>
  $effect(() => {
    if (typeof document === 'undefined') return;
    applySkinAttributes(document.documentElement, {
      skinId: resolvedSkin,
      sleeping: isSleeping,
      runtime: runtimeKind,
      platform: settings.resolvedPlatform
    });
    if (isSleeping) {
      clearTransientTimers();
      localTypingActive = false;
      localPerkActive = false;
      showHearts = false;
      showSnackBurst = false;
      actorHovered = false;
      cursorNear = false;
      prevCursorNear = false;
      isDropTarget = false;
      turnAnimClass = '';
      localBubbleText = null;
      renderedBubbleText = null;
      bubbleLeaving = false;
      emoteVisible = false;
      emoteLeaving = false;
      ballVisible = false;
      ballLeaving = false;
    }
  });

  function hitRegionsEqual(
    prevDpr: number,
    prev: PetHitRegion[] | null,
    nextDpr: number,
    next: PetHitRegion[]
  ): boolean {
    if (!prev || prev.length !== next.length) return false;
    if (Math.abs(prevDpr - nextDpr) > 0.001) return false;
    for (let i = 0; i < next.length; i++) {
      const a = prev[i];
      const b = next[i];
      if (
        Math.abs(a.x - b.x) > PET_HIT_EPSILON ||
        Math.abs(a.y - b.y) > PET_HIT_EPSILON ||
        Math.abs(a.width - b.width) > PET_HIT_EPSILON ||
        Math.abs(a.height - b.height) > PET_HIT_EPSILON ||
        Math.abs(a.radius - b.radius) > PET_HIT_EPSILON
      ) {
        return false;
      }
    }
    return true;
  }

  function pushPetHitRegions(regions: PetHitRegion[]): void {
    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    if (hitRegionsEqual(lastReportedHitDpr, lastReportedHitRegions, dpr, regions)) {
      return;
    }
    lastReportedHitDpr = dpr;
    lastReportedHitRegions = regions;
    void petSetHitRegions(regions).catch((err) => {
      lastReportedHitRegions = null;
      console.warn('[ZMemo] desktop-pet hit regions sync failed:', err);
    });
  }

  // Notify Rust whenever the right-click mini menu opens, closes, or pet size changes while open
  $effect(() => {
    const nextOpen = menuOpen && isDesktopPetMode && !isGhostFocus && !isHiddenFocus;
    const curStage = stageSize;
    untrack(() => {
      if (nextOpen === reportedMenuOpen && (!nextOpen || curStage === lastMenuStageSize)) {
        return;
      }
      reportedMenuOpen = nextOpen;
      lastMenuStageSize = curStage;
      const seq = ++menuSyncSeq;
      if (!nextOpen) {
        if (previewPetOpacity !== null) {
          previewPetOpacity = null;
          void emitPetOpacityPreview({}).catch(() => {});
        }
        void petSetMenuOpen(false)
          .catch(() => {})
          .finally(() => {
            if (seq === menuSyncSeq) {
              menuLayout = null;
            }
          });
      } else {
        void petSetMenuOpen(true)
          .then((layout) => {
            if (seq === menuSyncSeq && menuOpen) {
              menuLayout = layout;
            }
          })
          .catch(() => {
            if (seq === menuSyncSeq) {
              menuLayout = null;
            }
          });
      }
    });
  });

  function computeTightPetBodyRegion(
    root: HTMLDivElement,
    stageRect: DOMRect,
    maxW: number,
    maxH: number
  ): PetHitRegion | null {
    if (customPack) {
      const canvasEl = root.querySelector<HTMLCanvasElement>('.pet-custom-wrap canvas');
      const rect = canvasEl?.getBoundingClientRect();
      if (rect && rect.width > 4 && rect.height > 4) {
        const isLowPose = visualPose === 'lie' || effectivePose === 'sleep';
        const x0 = 0.14;
        const x1 = 0.86;
        const y0 = isLowPose ? 0.36 : 0.14;
        const y1 = Math.min(1, Math.max(0.85, customPack.groundY || 0.95));
        const rx = rect.x - stageRect.x + x0 * rect.width - PET_HIT_PAD_PX;
        const ry = rect.y - stageRect.y + y0 * rect.height - PET_HIT_PAD_PX;
        const rr = rect.x - stageRect.x + x1 * rect.width + PET_HIT_PAD_PX;
        const rb = rect.y - stageRect.y + y1 * rect.height + PET_HIT_PAD_PX;
        const x = Math.max(0, rx);
        const y = Math.max(0, ry);
        const width = Math.min(maxW, rr) - x;
        const height = Math.min(maxH, rb) - y;
        if (width > 2 && height > 2) {
          const radius = Math.min(
            Math.round(Math.min(width, height) * 0.28),
            width * 0.5,
            height * 0.5
          );
          return { x, y, width, height, radius };
        }
      }
    }
    if (species === 'xiaoman') {
      const canvasEl = root.querySelector<HTMLCanvasElement>('.pet-xiaoman-wrap canvas');
      const rect = canvasEl?.getBoundingClientRect();
      if (rect && rect.width > 4 && rect.height > 4) {
        const box = getClipHitbox(xiaomanClip, facingLeft);
        const rx = rect.x - stageRect.x + box.x0 * rect.width - PET_HIT_PAD_PX;
        const ry = rect.y - stageRect.y + box.y0 * rect.height - PET_HIT_PAD_PX;
        const rr = rect.x - stageRect.x + box.x1 * rect.width + PET_HIT_PAD_PX;
        const rb = rect.y - stageRect.y + box.y1 * rect.height + PET_HIT_PAD_PX;
        const x = Math.max(0, rx);
        const y = Math.max(0, ry);
        const width = Math.min(maxW, rr) - x;
        const height = Math.min(maxH, rb) - y;
        if (width > 2 && height > 2) {
          const radius = Math.min(
            Math.round(Math.min(width, height) * 0.28),
            width * 0.5,
            height * 0.5
          );
          return { x, y, width, height, radius };
        }
      }
    }
    const actorNode = actorEl ?? root.querySelector<HTMLElement>('.desktop-actor');
    const rect = actorNode?.getBoundingClientRect();
    if (!rect || rect.width <= 2 || rect.height <= 2) return null;
    const topTrim =
      visualPose === 'lie' || effectivePose === 'sleep' ? rect.height * 0.34 : rect.height * 0.08;
    const sideTrim = rect.width * 0.08;
    const x = Math.max(0, rect.x - stageRect.x + sideTrim - PET_HIT_PAD_PX);
    const y = Math.max(0, rect.y - stageRect.y + topTrim - PET_HIT_PAD_PX);
    const right = Math.min(maxW, rect.x - stageRect.x + rect.width - sideTrim + PET_HIT_PAD_PX);
    const bottom = Math.min(maxH, rect.y - stageRect.y + rect.height + PET_HIT_PAD_PX);
    const width = right - x;
    const height = bottom - y;
    if (width <= 2 || height <= 2) return null;
    const radius = Math.min(
      Math.round(Math.min(width, height) * 0.3),
      width * 0.5,
      height * 0.5
    );
    return { x, y, width, height, radius };
  }

  // Cross-platform desktop pet tight silhouette hit-region observers (macOS + Windows, 0 idle CPU)
  $effect(() => {
    const root = stageEl;
    if (!isPetHitRegionsActive || !root) {
      scheduleHitRegionsImpl = null;
      cancelPendingHitRegionsImpl = null;
      lastReportedHitRegions = null;
      return;
    }

    let rafId = 0;
    const cancelPending = (): void => {
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
    };

    const measureAndPush = (): void => {
      rafId = 0;
      if (
        effectiveDragging ||
        ballVisible ||
        isGhostFocus ||
        isHiddenFocus ||
        !isDesktopPetMode ||
        !species
      ) {
        pushPetHitRegions([]);
        return;
      }
      const stageRect = root.getBoundingClientRect();
      const maxW = stageRect.width > 0 ? stageRect.width : rootWidth;
      const maxH = stageRect.height > 0 ? stageRect.height : rootHeight;
      const regions: PetHitRegion[] = [];
      // Always place the tight pet body silhouette FIRST (`regions[0]`) so native 80px cursor
      // proximity measures distance from the real cat body rather than an unrelated UI overlay!
      const bodyRegion = computeTightPetBodyRegion(root, stageRect, maxW, maxH);
      if (bodyRegion) {
        regions.push(bodyRegion);
      }
      const nodes = Array.from(
        root.querySelectorAll<HTMLElement>(PET_INTERACTIVE_OVERLAY_SELECTOR)
      );
      for (const el of nodes) {
        const rect = el.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) continue;
        const x = Math.max(0, rect.x - stageRect.x - PET_HIT_PAD_PX);
        const y = Math.max(0, rect.y - stageRect.y - PET_HIT_PAD_PX);
        const right = Math.min(maxW, rect.x - stageRect.x + rect.width + PET_HIT_PAD_PX);
        const bottom = Math.min(maxH, rect.y - stageRect.y + rect.height + PET_HIT_PAD_PX);
        const width = right - x;
        const height = bottom - y;
        if (width <= 0 || height <= 0) continue;
        const rawRadius = parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0;
        const radius = Math.min(
          rawRadius > 0 ? rawRadius + PET_HIT_PAD_PX : 0,
          width * 0.5,
          height * 0.5
        );
        regions.push({ x, y, width, height, radius });
      }
      pushPetHitRegions(regions);
    };

    const schedule = (): void => {
      if (!rafId) {
        rafId = requestAnimationFrame(measureAndPush);
      }
    };

    scheduleHitRegionsImpl = schedule;
    cancelPendingHitRegionsImpl = cancelPending;

    const resizeObserver =
      typeof ResizeObserver !== 'undefined' ? new ResizeObserver(schedule) : null;
    resizeObserver?.observe(root);

    const mutationObserver =
      typeof MutationObserver !== 'undefined' ? new MutationObserver(schedule) : null;
    mutationObserver?.observe(root, { childList: true, subtree: true });

    root.addEventListener('transitionend', schedule);
    root.addEventListener('animationend', schedule);
    window.addEventListener('resize', schedule);
    schedule();

    return () => {
      cancelPending();
      scheduleHitRegionsImpl = null;
      cancelPendingHitRegionsImpl = null;
      lastReportedHitRegions = null;
      resizeObserver?.disconnect();
      mutationObserver?.disconnect();
      root.removeEventListener('transitionend', schedule);
      root.removeEventListener('animationend', schedule);
      window.removeEventListener('resize', schedule);
    };
  });

  // Re-sync desktop pet tight hit regions on reactive state changes; unclip immediately during drag/ball/ghost
  $effect(() => {
    if (!isPetHitRegionsActive || !stageEl) return;
    const unclipNow =
      effectiveDragging ||
      ballVisible ||
      isGhostFocus ||
      isHiddenFocus ||
      !isDesktopPetMode ||
      !species;
    void [
      customPack?.id,
      customPack?.updatedAtMs,
      stageSize,
      rootWidth,
      rootHeight,
      spriteWidth,
      menuOpen,
      menuLayout,
      bubblePlacement,
      bubbleWingLeft,
      bubbleWingRight,
      bubbleWingBottom,
      visibleTopInStage,
      isSleeping,
      focusMode,
      renderedBubbleText,
      renderedBubbleKind,
      bubbleLeaving,
      bubbleHeight,
      topPillsHeight,
      hookBadgeHeight,
      pomoDoneHeight,
      ballVisible,
      showMysteryBox,
      showPomodoroPill,
      showExpeditionPill,
      showPomodoroCompletePrompt,
      showHookBadge,
      showMicroEventCoinBadge,
      showPropOverlay,
      hitRegionToyClickable,
      hitRegionToyX,
      hitRegionToyY,
      hitRegionToyCount,
      hitRegionSkitProp,
      hitRegionSceneBadge,
      effectiveBowlState,
      isClimbingSurface,
      wallOnLeft,
      wallOnRight,
      facingLeft,
      visualPose,
      xiaomanClip
    ];
    if (unclipNow) {
      cancelPendingHitRegionsImpl?.();
      pushPetHitRegions([]);
    } else {
      scheduleHitRegionsImpl?.();
    }
  });

  // Bootstrap state & subscribe to Tauri events
  $effect(() => {
    let active = true;
    const unlisteners: UnlistenFn[] = [];

    const onVisibility = (): void => {
      docHidden = document.hidden;
      if (document.hidden) {
        menuOpen = false;
        actorHovered = false;
        isDropTarget = false;
      }
    };
    const onBlur = (): void => {
      menuOpen = false;
      actorHovered = false;
      isDropTarget = false;
    };
    document.addEventListener('visibilitychange', onVisibility);
    window.addEventListener('blur', onBlur);

    void (async () => {
      try {
        let gotSettingsEvent = false;
        let gotPetStateEvent = false;

        // Subscribe BEFORE initial fetches so startup settings / pet-state / dismiss events are never missed.
        const [u1, u2, u3, u4, u5, u6, u7, u8, u9] = await Promise.all([
          onDesktopPetState((nextState) => {
            if (!active) return;
            gotPetStateEvent = true;
            applyIncomingPetState(nextState);
          }),
          onSettingsChanged((nextSettings) => {
            if (!active) return;
            gotSettingsEvent = true;
            settings = nextSettings;
            previewPetOpacity = null;
            previewPetGhostOpacity = null;
            if (nextSettings.petMode !== 'desktop') {
              resetTransientPointerState();
              clearTransientTimers();
            }
            if (nextSettings.petFocusMode !== undefined) {
              applyFocusMode(nextSettings.petFocusMode);
            }
            if (nextSettings.petInteractive === false) {
              actorHovered = false;
            }
            if (nextSettings.petRpgEnabled === false && petState.activeMicroEvent?.kind === 'coin') {
              const coinBubble = petState.activeMicroEvent.bubbleText;
              petState = {
                ...petState,
                activeMicroEvent: null,
                bubbleText:
                  petState.bubbleText && coinBubble && petState.bubbleText === coinBubble
                    ? null
                    : petState.bubbleText
              };
            }
          }),
          onPetSignal((evt) => {
            if (!active) return;
            handleIncomingSignal(evt);
          }),
          onPetMemoryChanged((summary) => {
            if (!active) return;
            if (species && summary.species === species) {
              companionDaysOverride = summary.companionDays;
            }
          }),
          onPetRpgChanged((nextRpg) => {
            if (!active) return;
            applyIncomingRpgState(nextRpg);
          }),
          onPetFocusChanged((payload) => {
            if (!active) return;
            applyFocusMode(payload.focusMode);
          }),
          onPetOpacityPreview((payload) => {
            if (!active) return;
            if (payload.petOpacity === undefined && payload.petGhostOpacity === undefined) {
              previewPetOpacity = null;
              previewPetGhostOpacity = null;
              return;
            }
            if (payload.petOpacity !== undefined) {
              previewPetOpacity = normalizePetOpacity(payload.petOpacity, DEFAULT_PET_OPACITY);
            }
            if (payload.petGhostOpacity !== undefined) {
              previewPetGhostOpacity = normalizePetGhostOpacity(
                payload.petGhostOpacity,
                DEFAULT_PET_GHOST_OPACITY
              );
            }
          }),
          onPetMenuDismiss(() => {
            if (!active) return;
            menuOpen = false;
          }),
          onPetCursorProximity((payload: PetCursorProximityEvent) => {
            if (!active) return;
            handleCursorProximity(payload);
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
          return;
        }
        unlisteners.push(u1, u2, u3, u4, u5, u6, u7, u8, u9);

        const [initialSettings, initialPetState, initialMem] = await Promise.all([
          getSettings(),
          getDesktopPetState(),
          getPetMemorySummary().catch(() => null)
        ]);
        if (!active) return;
        if (!gotSettingsEvent) {
          settings = initialSettings;
          if (initialSettings.petMode !== 'desktop') {
            resetTransientPointerState();
            clearTransientTimers();
          }
        }
        if (initialMem) {
          companionDaysOverride = initialMem.companionDays;
        }
        if (!gotPetStateEvent) {
          applyFocusMode(initialPetState.focusMode ?? settings.petFocusMode);
          applyIncomingPetState(initialPetState);
        }
        if (
          !isTauriRuntime() &&
          settings.petRpgEnabled !== false &&
          initialPetState.pendingBoxes === undefined
        ) {
          void refreshRpgState();
        }
      } catch (err) {
        console.error('[ZMemo] desktop-pet init failed:', err);
      }
    })();

    return () => {
      active = false;
      document.removeEventListener('visibilitychange', onVisibility);
      window.removeEventListener('blur', onBlur);
      unlisteners.forEach((fn) => fn());
      clearTransientTimers();
      if (reportedMenuOpen) {
        reportedMenuOpen = false;
        void petSetMenuOpen(false).catch(() => {});
      }
    };
  });

  function handleCursorProximity(payload: PetCursorProximityEvent): void {
    if (
      !isDesktopPetMode ||
      !petInteractive ||
      docHidden ||
      isSleeping ||
      menuOpen ||
      effectiveDragging ||
      isGhostFocus ||
      isHiddenFocus
    ) {
      cursorNear = false;
      prevCursorNear = false;
      return;
    }
    const nowNear = Boolean(payload.near);
    cursorNear = nowNear;
    if (nowNear) {
      cursorRelDx = Number.isFinite(payload.dx) ? payload.dx : 0;
      cursorRelDy = Number.isFinite(payload.dy) ? payload.dy : 0;
      const nowWall = Date.now();
      const grounded = petState.surface === 'floor' || petState.surface === 'window-top';
      if (grounded && !isClimbingSurface && !isTaxiActive) {
        // Gentle debounced head-turn toward nearby cursor when clearly on the behind side (normalized [-1, 1])
        const wantedLeft = cursorRelDx < -0.32;
        const wantedRight = cursorRelDx > 0.32;
        if (
          ((wantedLeft && !facingLeft) || (wantedRight && facingLeft)) &&
          nowWall - lastCursorTurnAt >= CURSOR_TURN_COOLDOWN_MS
        ) {
          lastCursorTurnAt = nowWall;
          void petTriggerAction(wantedLeft ? 'look-left' : 'look-right')
            .then((nextState) => applyIncomingPetState(nextState))
            .catch(() => {});
        }
        // Subtle silent micro-greeting on first entry into the 80px zone
        if (!prevCursorNear && nowWall - lastCursorGreetAt >= CURSOR_GREET_COOLDOWN_MS) {
          lastCursorGreetAt = nowWall;
          void petTriggerAction('hover-greet')
            .then((nextState) => applyIncomingPetState(nextState))
            .catch(() => {});
        }
      }
    }
    prevCursorNear = nowNear;
  }

  function resolvePointerBodyFraction(clientX: number, clientY: number): {
    frontFrac: number;
    ny: number;
  } | null {
    const root = stageEl;
    if (!root) return null;
    const stageRect = root.getBoundingClientRect();
    const maxW = stageRect.width > 0 ? stageRect.width : rootWidth;
    const maxH = stageRect.height > 0 ? stageRect.height : rootHeight;
    const body = computeTightPetBodyRegion(root, stageRect, maxW, maxH);
    if (!body || body.width <= 4 || body.height <= 4) return null;
    const lx = clientX - stageRect.x;
    const ly = clientY - stageRect.y;
    const nx = Math.max(0, Math.min(1, (lx - body.x) / body.width));
    const ny = Math.max(0, Math.min(1, (ly - body.y) / body.height));
    const frontFrac = facingLeft ? 1 - nx : nx;
    return { frontFrac, ny };
  }

  function clampAnchor(v: number): number {
    return Math.max(0, Math.min(stageSize, Math.round(v)));
  }

  function clearLivePetting(): void {
    if (livePettingTimer !== null) {
      clearTimeout(livePettingTimer);
      livePettingTimer = null;
    }
    livePetting = false;
    petHandBias = 0;
    petHandLift = 0;
  }

  function engageLivePetting(clientX: number, clientY: number): void {
    if (
      isSleeping ||
      isDragging ||
      effectiveDragging ||
      menuOpen ||
      !petInteractive ||
      isClimbingSurface
    ) {
      return;
    }
    const frac = resolvePointerBodyFraction(clientX, clientY);
    if (frac) {
      const localBias = (frac.frontFrac - 0.5) * 2;
      petHandBias = Math.max(-1, Math.min(1, Number(localBias.toFixed(2))));
      petHandLift = Math.max(-1, Math.min(1, Number(((frac.ny - 0.42) * 2).toFixed(2))));
    }
    livePetting = true;
    if (livePettingTimer !== null) {
      clearTimeout(livePettingTimer);
    }
    livePettingTimer = setTimeout(() => {
      livePettingTimer = null;
      livePetting = false;
      petHandBias = 0;
      petHandLift = 0;
    }, LIVE_PETTING_HOLD_MS);
  }

  function handleActorPointerEnter(): void {
    if (!isDesktopPetMode || !petInteractive || isGhostFocus || isHiddenFocus) return;
    actorHovered = true;
  }

  function handleActorPointerDown(event: PointerEvent): void {
    // Dragging stays available with interaction off so the pet can always be moved out of the way.
    if (!isDesktopPetMode || event.button !== 0 || isGhostFocus || isHiddenFocus) return;
    clearLivePetting();
    if (menuOpen) {
      menuOpen = false;
      return;
    }

    pointerDownActive = true;
    pointerIdActive = event.pointerId;
    didDragThisPointer = false;
    downClientX = event.clientX;
    downClientY = event.clientY;
    lastDragClientX = event.clientX;

    try {
      actorEl?.setPointerCapture(event.pointerId);
    } catch {
      // Ignore synthetic capture errors
    }
  }

  function handleActorPointerMove(event: PointerEvent): void {
    if (!isDesktopPetMode || isGhostFocus || isHiddenFocus) return;
    // 1. Cross-screen Shimeji drag streaming via rAF
    if (pointerDownActive && event.pointerId === pointerIdActive) {
      const dx = event.clientX - downClientX;
      const dy = event.clientY - downClientY;

      if (!isDragging && Math.hypot(dx, dy) > 4) {
        isDragging = true;
        didDragThisPointer = true;
        if (dblClickBallTimer !== null) {
          clearTimeout(dblClickBallTimer);
          dblClickBallTimer = null;
        }
        const anchorX = clampAnchor(downClientX - stageOffsetX);
        const anchorY = clampAnchor(downClientY - stageOffsetY);
        void petDragStart(anchorX, anchorY)
          .then((nextState) => {
            applyIncomingPetState(nextState);
          })
          .catch(() => {});
      }

      if (isDragging) {
        const moveDx = event.clientX - lastDragClientX;
        lastDragClientX = event.clientX;
        if (Math.abs(moveDx) > 0.5) {
          dangleTilt = Math.max(-24, Math.min(24, Number((-moveDx * 1.4).toFixed(1))));
        }

        if (dragRaf === null) {
          dragRaf = requestAnimationFrame(() => {
            dragRaf = null;
            if (!isDragging) return;
            void petDragMove().catch(() => {});
          });
        }
      }
      return;
    }

    // 2. Progressive head-stroke petting & face-front cursor tease without button pressed
    if (event.buttons === 0 && !isDragging && !menuOpen && petInteractive) {
      const now = performance.now();
      if (now - strokeWindowStart > 950 || strokeLastX === null) {
        strokeWindowStart = now;
        strokeLastX = event.clientX;
        strokeDir = 0;
        strokeSegDist = 0;
        strokeTotalDist = 0;
        strokeReversals = 0;
        return;
      }

      const delta = event.clientX - strokeLastX;
      strokeLastX = event.clientX;
      if (Math.abs(delta) < 1.2) return;

      const curDir: -1 | 1 = delta > 0 ? 1 : -1;
      if (strokeDir !== 0 && curDir !== strokeDir && strokeSegDist >= 6) {
        strokeReversals += 1;
        strokeSegDist = 0;
      }
      strokeDir = curDir;
      strokeSegDist += Math.abs(delta);
      strokeTotalDist += Math.abs(delta);

      const nowWall = Date.now();
      const frac = resolvePointerBodyFraction(event.clientX, event.clientY);

      // Instant real-time hand-following purr as soon as gentle stroking starts (>= 8px)
      if (
        strokeTotalDist >= STROKE_LIVE_PX &&
        !isSleeping &&
        !isClimbingSurface &&
        (!isBigActionAnim(effectiveAnim) || effectiveAnim === 'petted')
      ) {
        engageLivePetting(event.clientX, event.clientY);
      }

      // Face-front teasing wave -> playful paw swat (`bat-edge` / `bat_paw`)
      if (
        frac &&
        frac.frontFrac >= 0.64 &&
        frac.ny >= 0.16 &&
        frac.ny <= 0.74 &&
        strokeReversals >= 2 &&
        strokeTotalDist >= 30 &&
        nowWall - lastTeaseSentAt >= TEASE_COOLDOWN_MS &&
        !isSleeping &&
        !isBigActionAnim(effectiveAnim)
      ) {
        lastTeaseSentAt = nowWall;
        strokeTotalDist = 0;
        strokeReversals = 0;
        clearLivePetting();
        void petTriggerAction('tease-paw')
          .then((nextState) => {
            applyIncomingPetState(nextState);
          })
          .catch(() => {});
        return;
      }

      // Stage 1 gentle brush feedback: instant soft perk/hearts without spamming Rust
      if (
        strokeTotalDist >= STROKE_SOFT_PX &&
        nowWall - lastSoftStrokeAt >= 900 &&
        nowWall - lastPettedSentAt >= 1100
      ) {
        lastSoftStrokeAt = nowWall;
        triggerHearts();
      }

      // Stage 2 full back-and-forth petting stroke -> full purr reaction
      if (strokeReversals >= 1 && strokeTotalDist >= STROKE_TRIGGER_PX) {
        if (nowWall - lastPettedSentAt >= 1100) {
          lastPettedSentAt = nowWall;
          triggerHearts();
          void petTriggerAction('petted')
            .then((nextState) => {
              applyIncomingPetState(nextState);
            })
            .catch(() => {});
        }
        strokeTotalDist = 0;
        strokeReversals = 0;
      }
    }
  }

  function handleActorPointerUp(event: PointerEvent): void {
    if (!pointerDownActive || event.pointerId !== pointerIdActive) return;
    pointerDownActive = false;
    pointerIdActive = -1;

    try {
      actorEl?.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore capture release errors
    }

    if (!isDragging) return;
    isDragging = false;
    dangleTilt = 0;
    if (dragRaf !== null) {
      cancelAnimationFrame(dragRaf);
      dragRaf = null;
    }

    void petDragEnd()
      .then((nextState) => {
        applyIncomingPetState(nextState);
      })
      .catch(() => {});
  }

  function handleActorPointerCancel(event: PointerEvent): void {
    if (!pointerDownActive || event.pointerId !== pointerIdActive) return;
    // Crossing 2x <-> 1x monitors can fire WKWebView `pointercancel` while mouse is still down!
    // Keep Rust's 60fps drag engine running; it detects actual mouse-up natively via NSEvent/GetAsyncKeyState.
    pointerDownActive = false;
    pointerIdActive = -1;
    try {
      actorEl?.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore capture release errors
    }
    if (dragRaf !== null) {
      cancelAnimationFrame(dragRaf);
      dragRaf = null;
    }
  }

  function handleActorPointerLeave(): void {
    actorHovered = false;
    strokeLastX = null;
    strokeDir = 0;
    strokeSegDist = 0;
    strokeTotalDist = 0;
    strokeReversals = 0;
    clearLivePetting();
  }

  function resolveClickZoneAction(event?: MouseEvent): DesktopPetAction {
    if (!event || isClimbingSurface || effectiveDragging) return 'click';
    const frac = resolvePointerBodyFraction(event.clientX, event.clientY);
    if (!frac) return 'click';
    if (frac.ny < 0.44 && frac.frontFrac >= 0.36) return 'click-head';
    if (frac.frontFrac < 0.28 && frac.ny >= 0.22) return 'click-tail';
    if (frac.ny >= 0.46 && frac.frontFrac >= 0.28 && frac.frontFrac <= 0.8) {
      return 'click-belly';
    }
    return 'click';
  }

  function dispatchImmediateClick(event?: MouseEvent): void {
    const action = resolveClickZoneAction(event);
    if (action !== 'click-tail') {
      triggerHearts();
    }
    void petTriggerAction(action)
      .then((nextState) => {
        applyIncomingPetState(nextState);
      })
      .catch(() => {});
  }

  function runConfiguredDoubleClick(): void {
    const action = doubleClickAction;
    if (action === 'ball') {
      void petTriggerAction('ball')
        .then((nextState) => {
          applyIncomingPetState(nextState);
        })
        .catch(() => {});
      return;
    }
    if (action === 'hub') {
      void petOpenHub('status').catch((err) => {
        console.error('[ZMemo] desktop-pet open hub failed:', err);
      });
      return;
    }
    if (action === 'pomodoro') {
      if (pomodoroActiveFlag) {
        void petOpenHub('status').catch((err) => {
          console.error('[ZMemo] desktop-pet open hub failed:', err);
        });
      } else {
        void petStartPomodoro(25)
          .then((nextRpg) => {
            applyIncomingRpgState(nextRpg);
            showLocalBubble('🍅 25 分钟专注开始啦，我陪你～', 'care', 3200);
          })
          .catch((err) => {
            console.error('[ZMemo] desktop-pet start pomodoro failed:', err);
          });
      }
      return;
    }
    if (action === 'ghost') {
      const nextMode: PetFocusMode = isGhostFocus ? 'normal' : 'ghost';
      void petSetFocusMode(nextMode)
        .then((updated) => {
          settings = updated;
          applyFocusMode(updated.petFocusMode ?? nextMode);
          if (focusMode === 'normal') {
            showLocalBubble('已恢复正常陪伴模式～', 'care', 2400);
          }
        })
        .catch((err) => {
          console.error('[ZMemo] desktop-pet toggle ghost mode failed:', err);
        });
    }
  }

  function handleActorClick(event: MouseEvent): void {
    if (!isDesktopPetMode || !petInteractive || isGhostFocus || isHiddenFocus) return;
    if (menuOpen) {
      menuOpen = false;
      return;
    }
    if (didDragThisPointer) {
      didDragThisPointer = false;
      return;
    }

    const now = Date.now();
    const gap = now - lastActorClickAt;
    lastActorClickAt = now;

    if (gap <= 220) {
      fastClickStreak += 1;
    } else {
      fastClickStreak = 1;
    }

    // 3rd+ rapid click cancels any pending double-click action so spam clicking stays in click combo
    if (dblClickBallTimer !== null) {
      clearTimeout(dblClickBallTimer);
      dblClickBallTimer = null;
      dispatchImmediateClick(event);
      return;
    }

    // A deliberate 2-click tap from calm state (not mid-big-action) arms the double-click action window
    const canDoubleClick =
      fastClickStreak === 2 &&
      !isBigActionAnim(effectiveAnim) &&
      (doubleClickAction !== 'ball' || !petState.ballActive);
    if (canDoubleClick) {
      triggerHearts();
      dblClickBallTimer = setTimeout(() => {
        dblClickBallTimer = null;
        fastClickStreak = 0;
        runConfiguredDoubleClick();
      }, 170);
      return;
    }

    // Immediate <16ms zone-aware click reaction (no 195ms input lag!)
    dispatchImmediateClick(event);
  }

  function handleActorDragOver(event: DragEvent): void {
    if (!isDesktopPetMode || isGhostFocus || isSleeping) return;
    event.preventDefault();
    if (event.dataTransfer) {
      event.dataTransfer.dropEffect = 'copy';
    }
    isDropTarget = true;
  }

  function handleActorDragLeave(): void {
    isDropTarget = false;
  }

  async function handleActorDrop(event: DragEvent): Promise<void> {
    event.preventDefault();
    event.stopPropagation();
    isDropTarget = false;
    if (!isDesktopPetMode || isGhostFocus || isSleeping) return;
    const rawText = event.dataTransfer?.getData('text/plain') ?? '';
    const trimmed = rawText.trim();
    if (!trimmed) return;
    try {
      await petQuickNoteFromDrop(trimmed);
      triggerHearts();
      triggerSnackBurst();
      showLocalBubble('记好啦！已存进备忘录～', 'care', 3600);
    } catch (err) {
      console.error('[ZMemo] desktop-pet quick note drop failed:', err);
    }
  }

  async function handleMysteryBoxClick(event: MouseEvent): Promise<void> {
    event.stopPropagation();
    if (openingMysteryBox || isGhostFocus || isSleeping) return;
    openingMysteryBox = true;
    try {
      const reward = await petOpenMysteryBox();
      applyIncomingRpgState(reward.state);
      triggerSnackBurst();
      triggerHearts();
      showLocalBubble(`🎁 开启盲盒：${reward.rewardLabel}！`, 'care', 4200);
    } catch (err) {
      console.error('[ZMemo] desktop-pet mystery box failed:', err);
    } finally {
      openingMysteryBox = false;
    }
  }

  async function handleMicroEventCoinClick(event: MouseEvent): Promise<void> {
    event.stopPropagation();
    const target = activeCoinMicroEvent;
    if (!rpgEnabled || claimingMicroEvent || !target || isGhostFocus || isMutedFocus || isSleeping) {
      return;
    }
    claimingMicroEvent = true;
    try {
      const nextRpg = await petClaimMicroEvent(target.id);
      applyIncomingRpgState(nextRpg);
      petState = { ...petState, activeMicroEvent: null };
      triggerSnackBurst();
      triggerHearts();
      if (isTauriRuntime()) {
        // Let the Rust backend's accurate energized reward bubble on petState.bubbleText display directly
        if (localBubbleTimer !== null) {
          clearTimeout(localBubbleTimer);
          localBubbleTimer = null;
        }
        localBubbleText = null;
      } else {
        const baseReward =
          typeof target.coinReward === 'number' &&
          Number.isFinite(target.coinReward) &&
          target.coinReward > 0
            ? Math.round(target.coinReward)
            : 8;
        const shownReward = nextRpg.energized ? Math.round(baseReward * 1.25) : baseReward;
        showLocalBubble(`🪙 捡到 +${shownReward} 小鱼干！真好运～`, 'care', 3200);
      }
    } catch (err) {
      console.error('[ZMemo] desktop-pet claim micro event failed:', err);
    } finally {
      claimingMicroEvent = false;
    }
  }

  function handlePomodoroPillClick(event: MouseEvent): void {
    event.stopPropagation();
    void petOpenHub('status').catch((err) => {
      console.error('[ZMemo] desktop-pet open hub from pomodoro pill failed:', err);
    });
  }

  function handleExpeditionPillClick(event: MouseEvent): void {
    event.stopPropagation();
    void petOpenHub('postcards').catch((err) => {
      console.error('[ZMemo] desktop-pet open postcards from expedition pill failed:', err);
    });
  }

  async function handleHookBadgeClick(event: MouseEvent): Promise<void> {
    event.stopPropagation();
    if (jumpingHookAgent) return;
    jumpingHookAgent = true;
    try {
      const res = await petJumpToHookAgent();
      if (res.jumped) {
        const target = res.targetName?.trim() || '来源窗口';
        showLocalBubble(`已切回 ${target}`, 'care', 2000);
      } else if (res.fallbackToHub) {
        void petOpenHub('links').catch((err) => {
          console.error('[ZMemo] desktop-pet fallback open links from hook badge failed:', err);
        });
      } else if (res.message) {
        showLocalBubble(res.message, 'care', 2000);
      }
    } catch (err) {
      console.error('[ZMemo] desktop-pet jump to hook agent failed:', err);
      void petOpenHub('links').catch((openErr) => {
        console.error('[ZMemo] desktop-pet open links after jump error failed:', openErr);
      });
    } finally {
      jumpingHookAgent = false;
    }
  }

  function handleHookBadgeContextMenu(event: MouseEvent): void {
    event.preventDefault();
    event.stopPropagation();
    void petOpenHub('links').catch((err) => {
      console.error('[ZMemo] desktop-pet open links from hook badge context menu failed:', err);
    });
  }

  async function handleCompletePomodoroNote(event: MouseEvent): Promise<void> {
    event.stopPropagation();
    if (completingPomodoroNote) return;
    completingPomodoroNote = true;
    try {
      const updated = await petCompletePomodoroNote();
      applyIncomingRpgState(updated);
      triggerHearts();
      triggerSnackBurst();
      showLocalBubble('🎉 太棒啦！已帮你打勾完成～', 'care', 3400);
    } catch (err) {
      console.error('[ZMemo] desktop-pet complete pomodoro note failed:', err);
    } finally {
      completingPomodoroNote = false;
    }
  }

  function handleDismissPomodoroPrompt(event: MouseEvent): void {
    event.stopPropagation();
    completedPomodoroNote = null;
  }

  async function handleCapsuleFeed(): Promise<void> {
    menuOpen = false;
    if (quickFeeding) return;
    quickFeeding = true;
    triggerSnackBurst();
    triggerHearts();
    try {
      if (!rpgEnabled) {
        applyIncomingPetState(await petTriggerAction('feed'));
        return;
      }
      if (!rpgState) {
        await refreshRpgState();
      }
      const snack = firstOwnedSnack;
      const nextRpg = await petFeedItem(snack ? snack.id : null);
      applyIncomingRpgState(nextRpg);
      showLocalBubble(
        snack ? `咔嚓咔嚓～吃了${snack.name}！` : '咔嚓咔嚓～免费小饼干真香！',
        'care',
        3000
      );
    } catch (err) {
      console.error('[ZMemo] desktop-pet capsule feed failed:', err);
    } finally {
      quickFeeding = false;
    }
  }

  async function handleCapsuleFocus(): Promise<void> {
    menuOpen = false;
    try {
      if (pomodoroActiveFlag) {
        await petOpenHub('status');
      } else {
        const nextRpg = await petStartPomodoro(25);
        applyIncomingRpgState(nextRpg);
        showLocalBubble('🍅 25 分钟专注开始啦，我陪你～', 'care', 3200);
      }
    } catch (err) {
      console.error('[ZMemo] desktop-pet capsule focus failed:', err);
    }
  }

  async function handleCapsuleExplore(): Promise<void> {
    menuOpen = false;
    try {
      await petOpenHub('postcards');
    } catch (err) {
      console.error('[ZMemo] desktop-pet open postcards failed:', err);
    }
  }

  async function handleCapsuleHub(): Promise<void> {
    menuOpen = false;
    try {
      await petOpenHub('status');
    } catch (err) {
      console.error('[ZMemo] desktop-pet open hub failed:', err);
    }
  }

  async function selectFocusModeFromMenu(nextMode: PetFocusMode): Promise<void> {
    if (nextMode === 'ghost' || nextMode === 'hidden') {
      menuOpen = false;
    }
    if (nextMode === focusMode) return;
    try {
      const updated = await petSetFocusMode(nextMode);
      settings = updated;
      applyFocusMode(updated.petFocusMode ?? nextMode);
      if (nextMode === 'normal') {
        showLocalBubble('已恢复正常陪伴模式～', 'care', 2200);
      }
    } catch (err) {
      console.error('[ZMemo] desktop-pet focus mode update failed:', err);
    }
  }

  function handleMenuOpacityInput(event: Event): void {
    const target = event.currentTarget as HTMLInputElement;
    const nextOpacity = normalizePetOpacity(Number(target.value), DEFAULT_PET_OPACITY);
    previewPetOpacity = nextOpacity;
    void emitPetOpacityPreview({ petOpacity: nextOpacity }).catch(() => {});
  }

  async function handleMenuOpacityCommit(event: Event): Promise<void> {
    const target = event.currentTarget as HTMLInputElement;
    const nextOpacity = normalizePetOpacity(Number(target.value), DEFAULT_PET_OPACITY);
    try {
      settings = await updateSettings({ petOpacity: nextOpacity });
    } catch (err) {
      console.error('[ZMemo] desktop-pet opacity update failed:', err);
    } finally {
      previewPetOpacity = null;
      void emitPetOpacityPreview({}).catch(() => {});
    }
  }

  function handleInteractiveBubbleClick(event: MouseEvent): void {
    event.stopPropagation();
    if (!petInteractive) return;
    if (menuOpen) {
      menuOpen = false;
      return;
    }
    triggerHearts();
    void petTriggerAction('petted')
      .then((nextState) => {
        applyIncomingPetState(nextState);
      })
      .catch(() => {});
  }

  function handleEmoteBadgeClick(event: MouseEvent): void {
    event.stopPropagation();
    if (!petInteractive || isGhostFocus || emoteLeaving) return;
    if (menuOpen) {
      menuOpen = false;
      return;
    }
    triggerHearts();
    void petTriggerAction('petted')
      .then((nextState) => {
        applyIncomingPetState(nextState);
      })
      .catch(() => {});
  }

  async function handleToyInteract(): Promise<void> {
    if (interactingToy || isGhostFocus || isHiddenFocus || isSleeping || menuOpen) return;
    interactingToy = true;
    const wasGift = Boolean(petState.sceneBadge && petState.sceneBadge.startsWith('gift-'));
    const wasBoxHide = petState.skitProp === 'box-hide';
    const wasClickableToy = Boolean(
      petState.activeToy &&
        petState.activeToy.visible &&
        petState.activeToy.clickable &&
        !petState.activeToy.caught
    );
    try {
      const nextState = await petTriggerAction('toy-interact');
      applyIncomingPetState(nextState);
      const gotToyCatch =
        wasClickableToy &&
        (Boolean(nextState.activeToy?.caught) || !nextState.activeToy?.visible);
      if (wasGift) {
        triggerSnackBurst();
        triggerHearts();
      } else if (wasBoxHide || gotToyCatch || nextState.sceneBadge === 'confetti') {
        triggerHearts();
      }
    } catch (err) {
      console.error('[ZMemo] desktop-pet toy interact failed:', err);
    } finally {
      interactingToy = false;
    }
  }

  function handleContextMenu(event: MouseEvent): void {
    event.preventDefault();
    // The right-click menu stays available with interaction off (explicit user commands).
    if (!isDesktopPetMode || isDragging || isGhostFocus || isHiddenFocus) return;
    const target = event.target as Node | null;
    if (menuOpen && target && menuEl?.contains(target)) {
      return;
    }
    const nextOpen = !menuOpen;
    menuOpen = nextOpen;
    if (nextOpen && rpgEnabled) {
      void refreshRpgState();
      void ensureSnackCatalogLoaded();
    }
  }

  async function selectPetSize(nextSize: PetSize): Promise<void> {
    if (nextSize === currentPetSize) return;
    try {
      settings = await updateSettings({ petSize: nextSize });
    } catch (err) {
      console.error('[ZMemo] desktop-pet size update failed:', err);
    }
  }

  async function runMenuAction(action: MenuActionId): Promise<void> {
    if (action !== 'toggle-mischief') {
      menuOpen = false;
    }
    try {
      if (action === 'toggle-chase') {
        applyIncomingPetState(await petSetChaseCursor(!petState.chasingCursor));
        return;
      }
      if (action === 'toggle-mischief') {
        settings = await updateSettings({
          petMischiefEnabled: !settings.petMischiefEnabled
        });
        return;
      }
      if (action === 'switch-pet') {
        const curSpecies = species ?? 'puppy';
        const curIdx = SPECIES_CYCLE.indexOf(curSpecies);
        const nextSpecies: PetId = SPECIES_CYCLE[(curIdx + 1) % SPECIES_CYCLE.length];
        settings = await updateSettings({ petId: nextSpecies });
        triggerHearts();
        return;
      }
      if (action === 'feed') {
        triggerSnackBurst();
        triggerHearts();
      }
      applyIncomingPetState(await petTriggerAction(action));
    } catch (err) {
      console.error('[ZMemo] desktop-pet menu action failed:', err);
    }
  }

  function handleWindowKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && menuOpen) {
      menuOpen = false;
    }
  }

  function handleStageMouseDown(event: MouseEvent): void {
    if (!menuOpen) return;
    const target = event.target as Node | null;
    if (target && menuEl?.contains(target)) return;
    menuOpen = false;
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={stageEl}
  class="desktop-pet-stage"
  class:is-menu-open={menuOpen && isDesktopPetMode && !isGhostFocus && !isHiddenFocus}
  class:is-focus-ghost={isGhostFocus}
  class:is-focus-muted={isMutedFocus}
  class:is-focus-hidden={isHiddenFocus || !isDesktopPetMode}
  style={`width:${rootWidth}px;height:${rootHeight}px;${PET_CURSOR_VARS_STYLE}`}
  data-surface={petState.surface}
  data-pose={effectivePose}
  data-anim={effectiveAnim}
  data-mood={safeMood}
  data-anchored={petState.anchoredZmemoType ?? 'none'}
  data-focus-mode={focusMode}
  data-sleeping={isSleeping ? 'true' : 'false'}
  data-bubble-placement={bubblePlacement}
  data-cursor-near={cursorAwareActive ? 'true' : 'false'}
  onmousedown={handleStageMouseDown}
  oncontextmenu={handleContextMenu}
>
  {#if isDesktopPetMode && species && !isHiddenFocus}
    <div
      class="desktop-pet-viewport"
      style={`left:${stageOffsetX}px;top:${stageOffsetY}px;width:${stageSize}px;height:${stageSize}px;`}
    >
    <div
      class="desktop-pet-visual"
      class:is-previewing={isOpacityPreviewing}
      style={`opacity:${petVisualOpacity};`}
    >
    <!-- Bouncing Wool Ball (smooth pop-in & fade-out, hidden when sprite renders bespoke ball habit) -->
    {#if ballVisible}
      <div
        class="desktop-ball"
        class:is-leaving={ballLeaving}
        style={`transform:translate3d(${ballLeaving ? lastBallX : clampedBallX}px, ${ballLeaving ? lastBallY : clampedBallY}px, 0);`}
        aria-hidden="true"
      >
        <img
          class="desktop-ball-svg"
          src={toyYarnBallUrl}
          width="18"
          height="18"
          alt=""
          draggable="false"
          decoding="async"
        />
      </div>
    {/if}

    <!-- Calm Static Top Status Pills (Pomodoro & Expedition, zero ticking timers, 0% idle CPU/GPU) -->
    {#if hasTopStatusPill}
      <div
        class="desktop-top-pills"
        bind:offsetHeight={topPillsHeight}
        style={`top:${topPillsTop}px;`}
      >
        {#if showPomodoroPill}
          <button
            type="button"
            class="desktop-pomo-pill"
            title="番茄专注中 · 点击打开养成中心查看进度"
            aria-label="番茄专注中，点击打开养成中心"
            onclick={handlePomodoroPillClick}
          >
            <span aria-hidden="true">🍅</span>
            <span>专注中</span>
          </button>
        {/if}
        {#if showExpeditionPill}
          <button
            type="button"
            class="desktop-expedition-pill"
            title="宠物探险中 · 点击查看探险进度与明信片"
            aria-label="宠物探险中，点击打开探险明信片"
            onclick={handleExpeditionPillClick}
          >
            <span aria-hidden="true">🧭</span>
            <span>探险中</span>
          </button>
        {/if}
      </div>
    {/if}

    <!-- Crisp Color-Coded Multi-Agent Hook Status Badge (zero infinite animations) -->
    {#if showHookBadge}
      <button
        type="button"
        class="desktop-hook-badge"
        class:has-top-pill={hasTopStatusPill}
        class:is-clamped={compactTopOverlay}
        class:is-place-left={bubblePlacement === 'left'}
        class:is-place-right={bubblePlacement === 'right'}
        class:is-place-bottom={bubblePlacement === 'bottom'}
        class:is-hook-attention={hookBadgeTone === 'attention'}
        class:is-hook-error={hookBadgeTone === 'error'}
        class:is-hook-success={hookBadgeTone === 'success'}
        class:is-hook-working={hookBadgeTone === 'working'}
        bind:offsetHeight={hookBadgeHeight}
        style={hookBadgePlacementStyle}
        title={`${trimmedHookSummary} · 左键跳回来源窗口，右键打开联动面板`}
        aria-label={`${trimmedHookSummary} · 左键跳回来源窗口，右键打开联动面板`}
        onclick={handleHookBadgeClick}
        oncontextmenu={handleHookBadgeContextMenu}
      >
        <span class="hook-badge-dot" aria-hidden="true"></span>
        <span class="hook-badge-text">{trimmedHookSummary}</span>
      </button>
    {/if}

    <!-- Pomodoro Bound-Note Completion Interactive Bubble -->
    {#if showPomodoroCompletePrompt && completedPomodoroNote}
      <div
        class="desktop-pomo-done-wrap"
        class:is-place-left={bubblePlacement === 'left'}
        class:is-place-right={bubblePlacement === 'right'}
        class:is-place-bottom={bubblePlacement === 'bottom'}
        bind:offsetHeight={pomoDoneHeight}
        style={pomoDonePlacementStyle}
        role="status"
        aria-live="polite"
      >
        <button
          type="button"
          class="desktop-pomo-done-btn"
          title={`专注完成！点击打勾《${completedPomodoroNote.title}》`}
          onclick={handleCompletePomodoroNote}
        >
          专注完成！打勾《{formatShortTitle(completedPomodoroNote.title)}》?
        </button>
        <button
          type="button"
          class="desktop-pomo-dismiss"
          title="暂不打勾"
          aria-label="关闭专注完成提示"
          onclick={handleDismissPomodoroPrompt}
        >
          ×
        </button>
      </div>
    {/if}

    <!-- Multi-Kind Speech Bubbles (4-way anti-overflow, smooth fade-out & in-place text swap) -->
    {#if renderedBubbleText && !menuOpen}
      {@const bubbleIsInteractive = renderedBubbleKind === 'note' || renderedBubbleKind === 'mischief'}
      {#key renderedBubbleKind}
        {#if bubbleIsInteractive}
          <button
            type="button"
            class="desktop-bubble is-interactive"
            class:has-pomo-pill={hasTopStatusPill}
            class:is-clamped={compactTopOverlay}
            class:is-place-left={bubblePlacement === 'left'}
            class:is-place-right={bubblePlacement === 'right'}
            class:is-place-bottom={bubblePlacement === 'bottom'}
            class:is-note={renderedBubbleKind === 'note'}
            class:is-mischief={renderedBubbleKind === 'mischief'}
            class:is-leaving={bubbleLeaving}
            bind:offsetHeight={bubbleHeight}
            style={bubblePlacementStyle}
            title={renderedBubbleKind === 'note' ? '点一下收起小纸条并摸摸头' : '点一下安抚并摸摸头'}
            aria-label={renderedBubbleKind === 'note'
              ? `小纸条：${renderedBubbleText}，点击收起并摸摸头`
              : `${renderedBubbleText}，点击安抚宠物`}
            onclick={handleInteractiveBubbleClick}
          >
            {#if renderedBubbleKind === 'note'}
              <span class="note-pin" aria-hidden="true"></span>
            {/if}
            {#key bubbleTextKey}
              <span class="bubble-text">{renderedBubbleText}</span>
            {/key}
          </button>
        {:else}
          <div
            class="desktop-bubble"
            class:has-pomo-pill={hasTopStatusPill}
            class:is-clamped={compactTopOverlay}
            class:is-place-left={bubblePlacement === 'left'}
            class:is-place-right={bubblePlacement === 'right'}
            class:is-place-bottom={bubblePlacement === 'bottom'}
            class:is-chat={renderedBubbleKind === 'chat'}
            class:is-care={renderedBubbleKind === 'care'}
            class:is-leaving={bubbleLeaving}
            bind:offsetHeight={bubbleHeight}
            style={bubblePlacementStyle}
            role="status"
            aria-live="polite"
          >
            {#if renderedBubbleKind === 'care'}
              <span class="care-sparkle-dot" aria-hidden="true"></span>
            {/if}
            {#key bubbleTextKey}
              <span class="bubble-text">{renderedBubbleText}</span>
            {/key}
          </div>
        {/if}
      {/key}
    {:else if showPerchTooltip && !showHookBadge}
      <div
        class="desktop-perch-tip"
        class:has-pomo-pill={hasTopStatusPill}
        class:is-place-left={bubblePlacement === 'left'}
        class:is-place-right={bubblePlacement === 'right'}
        class:is-place-bottom={bubblePlacement === 'bottom'}
        bind:offsetHeight={perchTipHeight}
        style={perchTipPlacementStyle}
        role="status"
      >
        <span class="perch-tip-dot" aria-hidden="true"></span>
        <span>{perchLabel}</span>
      </div>
    {/if}

    <!-- Static Ground-Level Desktop Prop Overlay (strictly beside pet & behind Xiaoman) -->
    {#if showPropOverlay}
      <PetPropOverlay
        activeProps={effectiveActiveProps}
        highlightedProp={skitHighlightedProp}
        hiddenProp={skitHiddenProp}
        lampLit={skitLampLit}
      />
    {/if}

    <!-- Wave 11 Toys, Skit Props, Comic Emotes & Clickable Gifts (back z-index:4, front z-index:6) -->
    <PetSceneOverlay
      activeToy={petState.nativeToyActive ? null : (petState.activeToy ?? null)}
      sceneBadge={petState.sceneBadge ?? null}
      skitProp={petState.skitProp ?? null}
      activeProps={showPropOverlay ? effectiveActiveProps : []}
      {stageSize}
      {spriteWidth}
      {facingLeft}
      {menuOpen}
      isClimbing={isClimbingSurface}
      isDragging={effectiveDragging}
      {isSleeping}
      {isGhostFocus}
      oninteract={handleToyInteract}
    />

    <!-- Pet Anchor Wrapper -->
    <div
      class="desktop-pet-anchor"
      class:is-xiaoman={species === 'xiaoman'}
      class:is-climb-left={wallOnLeft}
      class:is-climb-right={wallOnRight}
      class:is-perched={isPerchedOnZmemo}
      class:is-pose-lie={visualPose === 'lie'}
      class:is-skit-box-hide={svgBoxHideTuck || xiaomanBoxHideTuck}
      class:is-skit-peek-left={svgPeekEdge && facingLeft}
      class:is-skit-peek-right={svgPeekEdge && !facingLeft}
      class:is-taxi-rider={isTaxiInCar}
      class:is-taxi-bounce={isTaxiBounce}
      style={species === 'xiaoman' && isClimbingSurface
        ? `--xiaoman-climb-pad:${Math.max(8, Math.ceil(spriteWidth * 0.06))}px;`
        : taxiRiderStyle}
    >
      {#if zzzVisible}
        <div class="desktop-zzz" class:is-leaving={zzzLeaving} aria-hidden="true">
          <span class="zzz-char is-z1">z</span>
          <span class="zzz-char is-z2">z</span>
          <span class="zzz-char is-z3">Z</span>
        </div>
      {/if}

      {#if emoteVisible}
        {#key `${renderedEmoteMischief ? 'm' : 'n'}-${emoteKey}`}
          <button
            type="button"
            class="desktop-emote"
            class:is-needy={!renderedEmoteMischief}
            class:is-mischief={renderedEmoteMischief}
            class:is-interactive={petInteractive && !isGhostFocus && !emoteLeaving}
            class:is-leaving={emoteLeaving}
            disabled={!petInteractive || isGhostFocus || emoteLeaving}
            title={renderedEmoteMischief
              ? '小家伙在捣蛋！点一下安抚摸摸头'
              : '好久没理它啦！点一下回应并摸摸头'}
            aria-label={renderedEmoteMischief
              ? '宠物正在捣蛋，点击安抚摸摸头'
              : '宠物正在求关注，点击回应并摸摸头'}
            onpointerdown={(e) => e.stopPropagation()}
            onclick={handleEmoteBadgeClick}
          >
            {renderedEmoteSymbol}
          </button>
        {/key}
      {/if}

      {#if showHearts}
        {#key heartsKey}
          <div class="desktop-hearts" aria-hidden="true">
            <svg class="heart-item is-h1" viewBox="0 0 14 12" width="12" height="10">
              <path
                d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                fill="#FF6B93"
              />
            </svg>
            <svg class="heart-item is-h2" viewBox="0 0 14 12" width="10" height="9">
              <path
                d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                fill="var(--accent, #ff84aa)"
              />
            </svg>
          </div>
        {/key}
      {/if}

      {#if showSnackBurst}
        {#key snackBurstKey}
          <div class="pet-snack-burst" aria-hidden="true">
            <span class="snack-crumb is-c1"></span>
            <span class="snack-crumb is-c2"></span>
            <span class="snack-crumb is-c3"></span>
            <svg class="snack-star is-s1" viewBox="0 0 12 12" width="10" height="10">
              <path
                d="M6 0.5 L7.4 4.6 L11.5 6 L7.4 7.4 L6 11.5 L4.6 7.4 L0.5 6 L4.6 4.6 Z"
                fill="#FFC857"
              />
            </svg>
            <svg class="snack-star is-s2" viewBox="0 0 12 12" width="8" height="8">
              <path
                d="M6 0.5 L7.4 4.6 L11.5 6 L7.4 7.4 L6 11.5 L4.6 7.4 L0.5 6 L4.6 4.6 Z"
                fill="#FF9F68"
              />
            </svg>
          </div>
        {/key}
      {/if}

      {#if effectiveBowlState !== 'none' && !(species === 'xiaoman' && effectiveAnim === 'eat' && effectiveBowlState === 'eating')}
        <PetBowl
          {species}
          bowlState={effectiveBowlState}
          side={facingLeft ? 'left' : 'right'}
          {spriteWidth}
          context="desktop"
        />
      {/if}

      {#if showMysteryBox}
        <button
          type="button"
          class="desktop-mystery-box"
          class:is-left={mysteryBoxOnLeft}
          class:has-props={showPropOverlay}
          title={`待开启惊喜盲盒 ×${pendingBoxesCount} · 点击拆开`}
          aria-label={`有 ${pendingBoxesCount} 个惊喜盲盒，点击开启`}
          onclick={handleMysteryBoxClick}
        >
          <svg class="mystery-box-svg" viewBox="0 0 22 22" width="18" height="18" fill="none" aria-hidden="true">
            <rect x="3" y="9" width="16" height="10" rx="2.5" fill="#FDE68A" stroke="#D97706" stroke-width="1.4" />
            <rect x="2" y="6" width="18" height="4" rx="1.6" fill="#FBBF24" stroke="#D97706" stroke-width="1.3" />
            <path d="M11 6 V19" stroke="#F43F5E" stroke-width="2.2" />
            <path d="M11 6 C9.5 3.2 6.5 3.2 7.2 5.4 C7.7 6.3 9.5 6.2 11 6 Z" fill="#F43F5E" />
            <path d="M11 6 C12.5 3.2 15.5 3.2 14.8 5.4 C14.3 6.3 12.5 6.2 11 6 Z" fill="#FB7185" />
          </svg>
          {#if pendingBoxesCount > 1}
            <span class="mystery-box-count">{pendingBoxesCount}</span>
          {/if}
        </button>
      {/if}

      {#if showMicroEventCoinBadge && activeCoinMicroEvent}
        {#key activeCoinMicroEvent.id}
          <button
            type="button"
            class="desktop-coin-badge"
            class:is-left={microEventCoinOnLeft}
            class:is-stacked={microEventCoinStacked}
            class:has-props={showPropOverlay}
            title={activeCoinMicroEvent.coinReward > 0
              ? `${activeCoinMicroEvent.title}（+${activeCoinMicroEvent.coinReward} 小鱼干）· 点击拾取`
              : `${activeCoinMicroEvent.title} · 点击拾取`}
            aria-label={`拾取微事件奖励：${activeCoinMicroEvent.title}`}
            onclick={handleMicroEventCoinClick}
          >
            🪙 +小鱼干
          </button>
        {/key}
      {/if}

      <button
        bind:this={actorEl}
        type="button"
        class="desktop-actor"
        class:is-dragging={effectiveDragging}
        class:is-petting={livePetting && !effectiveDragging}
        class:is-perched={isPerchedOnZmemo}
        class:is-drop-target={isDropTarget}
        class:is-anim-land={effectiveAnim === 'land' && species !== 'xiaoman' && !customPack}
        style={landImpactVars}
        title={actorTitle}
        aria-label="ZMemo 全桌面宠物，拖拽抛投、单击互动、双击快捷动作、拖入文本快记、右键打开菜单"
        onpointerenter={handleActorPointerEnter}
        onpointerdown={handleActorPointerDown}
        onpointermove={handleActorPointerMove}
        onpointerup={handleActorPointerUp}
        onpointercancel={handleActorPointerCancel}
        onpointerleave={handleActorPointerLeave}
        ondragover={handleActorDragOver}
        ondragleave={handleActorDragLeave}
        ondrop={handleActorDrop}
        onclick={handleActorClick}
      >
        <span
          class="desktop-tilt-wrap"
          class:is-swinging={effectiveDragging || Math.abs(effectiveTilt) > 0.25}
          class:is-pickup-lift={effectiveDragging && effectiveAnim === 'pickup'}
          style={dragWrapStyle}
        >
          <span
            class="desktop-look-wrap"
            class:is-cursor-near={cursorAwareActive && species !== 'xiaoman'}
            style={cursorLookStyle}
          >
            <span
              class={`desktop-turn-wrap ${turnAnimClass}`}
              class:is-xiaoman-turn={species === 'xiaoman'}
            >
              <span class="desktop-flip" class:is-facing-left={facingLeft && !customPack}>
                <PetSprite
                  {species}
                  {customPack}
                  {facingLeft}
                  pose={effectivePose}
                  anim={effectiveAnim}
                  eyeX={petEyeX}
                  eyeY={petEyeY}
                  lookX={xiaomanLookX}
                  lookY={xiaomanLookY}
                  size={spriteWidth}
                  walkCycles="infinite"
                  moveSpeed={petState.moveSpeed}
                  dragTiltDeg={effectiveTilt}
                  petting={livePetting}
                  petBias={petHandBias}
                  petLift={petHandLift}
                  typingPace={petState.typingPace ?? 'normal'}
                  sleeping={isSleeping}
                  dormant={docHidden}
                  peek={xiaomanPeekMode ||
                    (Boolean(customPack) &&
                      (petState.skitProp === 'box-hide' ||
                        petState.skitProp === 'peek-edge' ||
                        isTaxiInCar))}
                  onvisualpose={(p) => {
                    visualPose = p;
                  }}
                  onxiaomanclip={(c) => {
                    xiaomanClip = c;
                  }}
                />
              </span>
            </span>
          </span>
        </span>
      </button>
    </div>
    </div>
    </div>

    <!-- Spacious Side-by-Side Right-Click Menu (0% pet occlusion, outside opacity layer!) -->
    {#if menuOpen && menuLayout && !isGhostFocus}
      <div
        class="pet-menu-slot"
        class:is-align-bottom={menuLayout.stageOffsetY > 0}
        style={`left:${menuLayout.menuLeft}px;top:${menuLayout.menuTop}px;width:${menuLayout.menuWidth}px;height:${menuLayout.menuMaxHeight}px;`}
      >
      <div
        bind:this={menuEl}
        class="pet-mini-menu"
        class:is-side-left={menuLayout.side === 'left'}
        role="menu"
        aria-label="桌面宠物快捷菜单"
      >
        <div class="pet-menu-header">
          <div class="pet-menu-header-top">
            <span class="pet-mood-label">
              <span class="pet-mood-emoji" aria-hidden="true">{moodMeta.emoji}</span>
              <span>{moodMeta.label}</span>
            </span>
            <span class="pet-tier-pill">{affectionTier}</span>
          </div>
          <div class="pet-menu-header-bottom">
            <span class="pet-affection-score">亲密度 {safeAffection}</span>
            <span
              class="pet-heart-meter"
              aria-label={`亲密度 ${affectionHearts} 颗心，共 5 颗`}
            >
              {#each HEART_SLOTS as slot}
                <svg
                  class="meter-heart"
                  class:is-filled={slot <= affectionHearts}
                  viewBox="0 0 12 11"
                  width="10"
                  height="9"
                  aria-hidden="true"
                >
                  <path
                    d="M6 10.2 C6 10.2 0.8 6.9 0.8 3.4 C0.8 1.6 2.2 0.5 3.8 0.5 C4.8 0.5 5.6 1.0 6 1.9 C6.4 1.0 7.2 0.5 8.2 0.5 C9.8 0.5 11.2 1.6 11.2 3.4 C11.2 6.9 6 10.2 6 10.2 Z"
                  />
                </svg>
              {/each}
            </span>
          </div>
          <div class="pet-menu-meta-row">
            <span class="pet-companion-days">{companionDaysText}</span>
            {#if rpgEnabled && rpgState}
              <span
                class="pet-rpg-summary"
                title={`等级 Lv.${rpgState.level} · 小鱼干 ${rpgState.coins}`}
              >
                <span class="pet-rpg-lv">Lv.{rpgState.level}</span>
                <span class="pet-rpg-coins">🐟 {rpgState.coins}</span>
              </span>
            {/if}
          </div>
        </div>

        <!-- Top Quick Capsule Bar (single unified feed entry + RPG shortcuts when enabled) -->
        <div
          class="pet-capsule-bar"
          class:is-compact={!rpgEnabled}
          role="group"
          aria-label="快捷操作胶囊"
        >
          <button
            type="button"
            class="pet-capsule-btn"
            title={rpgEnabled
              ? firstOwnedSnack
                ? `喂食：${firstOwnedSnack.icon} ${firstOwnedSnack.name}（库存 ×${firstOwnedSnack.count}）`
                : '喂食（免费小饼干）'
              : '喂小零食'}
            aria-label="喂食"
            onclick={() => void handleCapsuleFeed()}
          >
            <span class="capsule-icon" aria-hidden="true">
              {rpgEnabled && firstOwnedSnack ? firstOwnedSnack.icon : '🍪'}
            </span>
            <span class="capsule-text">喂食</span>
          </button>
          {#if rpgEnabled}
            <button
              type="button"
              class="pet-capsule-btn"
              class:is-active={pomodoroActiveFlag}
              title={pomodoroActiveFlag ? '专注进行中 · 点击查看养成中心' : '开启 25 分钟番茄专注'}
              aria-label="专注"
              onclick={() => void handleCapsuleFocus()}
            >
              <span class="capsule-icon" aria-hidden="true">🍅</span>
              <span class="capsule-text">专注</span>
            </button>
            <button
              type="button"
              class="pet-capsule-btn"
              title="打开探险明信片"
              aria-label="探险"
              onclick={() => void handleCapsuleExplore()}
            >
              <span class="capsule-icon" aria-hidden="true">📮</span>
              <span class="capsule-text">探险</span>
            </button>
            <button
              type="button"
              class="pet-capsule-btn"
              title="打开宠物养成中心"
              aria-label="养成中心"
              onclick={() => void handleCapsuleHub()}
            >
              <span class="capsule-icon" aria-hidden="true">🏠</span>
              <span class="capsule-text">中心</span>
            </button>
          {/if}
        </div>

        <!-- Direct Focus/DND Mode & Live Opacity Controls -->
        <div class="pet-control-card" role="group" aria-label="防打扰与透明度">
          <div class="pet-control-head">
            <span class="pet-control-title">防打扰模式</span>
          </div>
          <div class="pet-focus-grid">
            {#each FOCUS_MODE_OPTIONS as opt (opt.id)}
              <button
                type="button"
                class="pet-focus-pill"
                class:is-active={focusMode === opt.id}
                title={opt.title}
                aria-pressed={focusMode === opt.id}
                onclick={() => void selectFocusModeFromMenu(opt.id)}
              >
                <span class="pet-focus-icon" aria-hidden="true">{opt.icon}</span>
                <span>{opt.label}</span>
              </button>
            {/each}
          </div>

          <label class="pet-opacity-control">
            <span class="pet-control-head">
              <span class="pet-control-title">宠物透明度</span>
              <span class="pet-control-val">{effectivePetOpacity}%</span>
            </span>
            <input
              type="range"
              class="pet-opacity-slider"
              min="10"
              max="100"
              step="5"
              value={effectivePetOpacity}
              aria-label="宠物透明度"
              oninput={handleMenuOpacityInput}
              onchange={(e) => void handleMenuOpacityCommit(e)}
            />
          </label>
        </div>

        <div class="pet-menu-list">
          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            class:is-active={isPerchedOnZmemo}
            onclick={() => void runMenuAction('jump-to-zmemo')}
          >
            <span class="menu-dot is-perch" aria-hidden="true"></span>
            <span class="menu-label">跳上便签/输入框</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            onclick={() => void runMenuAction('mischief-now')}
          >
            <span class="menu-dot is-mischief" aria-hidden="true"></span>
            <span class="menu-label">逗它捣乱看看</span>
          </button>

          <div class="pet-toy-section" role="group" aria-label="桌面玩具">
            <span class="pet-toy-title">桌面玩具</span>
            <div class="pet-toy-grid">
              <button
                type="button"
                role="menuitem"
                class="pet-toy-btn"
                onclick={() => void runMenuAction('ball')}
              >
                <span aria-hidden="true">🧶</span>
                <span>毛线球</span>
              </button>
              <button
                type="button"
                role="menuitem"
                class="pet-toy-btn"
                onclick={() => void runMenuAction('toy-laser')}
              >
                <span aria-hidden="true">🔴</span>
                <span>激光笔</span>
              </button>
              <button
                type="button"
                role="menuitem"
                class="pet-toy-btn"
                onclick={() => void runMenuAction('toy-butterfly')}
              >
                <span aria-hidden="true">🦋</span>
                <span>蝴蝶泡泡</span>
              </button>
              <button
                type="button"
                role="menuitem"
                class="pet-toy-btn"
                onclick={() => void runMenuAction('toy-throw')}
              >
                <span aria-hidden="true">{throwToyMeta.icon}</span>
                <span>{throwToyMeta.label}</span>
              </button>
            </div>
            <div class="pet-menu-split">
              <button
                type="button"
                role="menuitem"
                class="pet-skit-btn"
                onclick={() => void runMenuAction('skit-now')}
              >
                <span aria-hidden="true">🎭</span>
                <span>演小剧场</span>
              </button>
              <button
                type="button"
                role="menuitem"
                class="pet-skit-btn"
                onclick={() => void runMenuAction('trick')}
              >
                <span aria-hidden="true">✨</span>
                <span>秀个动作</span>
              </button>
            </div>
          </div>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            class:is-active={petState.chasingCursor}
            onclick={() => void runMenuAction('toggle-chase')}
          >
            <span class="menu-dot is-chase" aria-hidden="true"></span>
            <span class="menu-label">{petState.chasingCursor ? '停止追鼠标' : '追鼠标玩'}</span>
          </button>

          <div class="pet-menu-split">
            <button
              type="button"
              role="menuitem"
              class="pet-menu-btn is-half"
              title="爬到旁边窗口边缘"
              onclick={() => void runMenuAction('climb-nearest')}
            >
              <span class="menu-dot is-climb" aria-hidden="true"></span>
              <span class="menu-label">爬窗</span>
            </button>
            <button
              type="button"
              role="menuitem"
              class="pet-menu-btn is-half"
              title="全屏也能爬屏幕边缘"
              onclick={() => void runMenuAction('climb-edge')}
            >
              <span class="menu-dot is-edge" aria-hidden="true"></span>
              <span class="menu-label">爬屏边</span>
            </button>
          </div>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            onclick={() => void runMenuAction('dodge-corner')}
          >
            <span class="menu-dot is-dodge" aria-hidden="true"></span>
            <span class="menu-label">躲到角落不挡路</span>
          </button>

          <div class="pet-size-section" role="group" aria-label="宠物大小">
            <span class="pet-size-title">宠物大小</span>
            <div class="pet-size-pills">
              {#each PET_SIZE_OPTIONS as opt (opt.id)}
                <button
                  type="button"
                  class="pet-size-pill"
                  class:is-active={currentPetSize === opt.id}
                  title={opt.title}
                  aria-pressed={currentPetSize === opt.id}
                  onclick={() => void selectPetSize(opt.id)}
                >
                  {opt.label}
                </button>
              {/each}
            </div>
          </div>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn is-toggle"
            onclick={() => void runMenuAction('toggle-mischief')}
          >
            <span class="menu-dot is-toggle-dot" aria-hidden="true"></span>
            <span class="menu-label">久不理我轻捣乱</span>
            <span
              class="menu-status-pill"
              class:is-on={settings.petMischiefEnabled}
            >
              {settings.petMischiefEnabled ? '开' : '关'}
            </span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            onclick={() => void runMenuAction('switch-pet')}
          >
            <span class="menu-dot is-switch" aria-hidden="true"></span>
            <span class="menu-label">切换宠物</span>
            <span class="menu-meta-tag">{speciesLabel}</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn is-offwork"
            onclick={() => void runMenuAction('off-work')}
          >
            <span class="menu-dot is-offwork" aria-hidden="true"></span>
            <span class="menu-label">下班啦 · 打车回家</span>
            <span class="menu-meta-tag" aria-hidden="true">🚕</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn is-return"
            onclick={() => void runMenuAction('return-to-window')}
          >
            <span class="menu-dot is-return" aria-hidden="true"></span>
            <span class="menu-label">回到窗口内</span>
          </button>
        </div>
      </div>
      </div>
    {/if}
  {/if}
</div>

<style>
  .desktop-pet-stage {
    position: relative;
    width: 180px;
    height: 180px;
    overflow: hidden;
    background: transparent;
    font-family: var(--font-sans);
    color: var(--text-primary);
    pointer-events: none;
    opacity: 1;
  }

  .desktop-pet-stage.is-focus-hidden {
    display: none;
  }

  .desktop-pet-viewport {
    position: absolute;
    pointer-events: none;
  }

  .desktop-pet-visual {
    position: relative;
    width: 100%;
    height: 100%;
    pointer-events: none;
    opacity: 1;
    transition: opacity 180ms ease;
  }

  .desktop-pet-visual.is-previewing {
    transition-duration: 0ms;
  }

  .desktop-pet-stage.is-menu-open {
    pointer-events: auto;
  }

  .desktop-pet-stage.is-focus-ghost {
    pointer-events: none;
  }

  .desktop-pet-stage.is-focus-ghost .desktop-actor,
  .desktop-pet-stage.is-focus-ghost .desktop-bubble.is-interactive,
  .desktop-pet-stage.is-focus-ghost .desktop-mystery-box,
  .desktop-pet-stage.is-focus-ghost .desktop-coin-badge,
  .desktop-pet-stage.is-focus-ghost .desktop-pomo-pill,
  .desktop-pet-stage.is-focus-ghost .desktop-expedition-pill,
  .desktop-pet-stage.is-focus-ghost .desktop-hook-badge,
  .desktop-pet-stage.is-focus-ghost .desktop-pomo-done-wrap,
  .desktop-pet-stage.is-focus-ghost .pet-mini-menu {
    pointer-events: none;
  }

  .desktop-ball {
    position: absolute;
    left: 0;
    top: 0;
    width: 18px;
    height: 18px;
    pointer-events: none;
    z-index: 6;
  }

  .desktop-ball-svg {
    display: block;
    width: 18px;
    height: 18px;
    object-fit: contain;
    user-select: none;
    -webkit-user-drag: none;
    animation: zm-dp-ball-in 160ms cubic-bezier(0.34, 1.45, 0.64, 1) 1;
  }

  .desktop-ball.is-leaving .desktop-ball-svg {
    animation: zm-dp-ball-out 180ms ease-in 1 forwards;
  }

  /* ============================================================
   * Calm Static Top Status Pills & Multi-Agent Hook Badge (0% idle CPU)
   * ============================================================ */
  .desktop-top-pills {
    position: absolute;
    top: 4px;
    left: 50%;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    max-width: calc(100% - 8px);
    pointer-events: none;
    z-index: 13;
  }

  .desktop-pomo-pill,
  .desktop-expedition-pill {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 2px 7px;
    margin: 0;
    border-radius: 999px;
    box-shadow: 0 3px 10px rgba(15, 23, 42, 0.14);
    font-size: 9.5px;
    font-weight: 600;
    line-height: 1.3;
    white-space: nowrap;
    cursor: pointer;
    pointer-events: auto;
    outline: none;
    transition: transform 130ms ease, box-shadow 130ms ease;
  }

  .desktop-pomo-pill {
    background: var(--pomo-bg);
    border: 1px solid var(--pomo-border);
    color: var(--pomo-text);
  }

  .desktop-expedition-pill {
    background: var(--exp-bg);
    border: 1px solid var(--exp-border);
    color: var(--exp-text);
  }

  .desktop-pomo-pill:hover,
  .desktop-expedition-pill:hover {
    transform: translateY(-1px);
  }

  .desktop-pomo-pill:active,
  .desktop-expedition-pill:active {
    transform: scale(0.96);
  }

  .desktop-hook-badge {
    position: absolute;
    top: 22px;
    left: 50%;
    transform: translateX(-50%);
    width: max-content;
    margin: 0;
    padding: 5px 9px;
    border-radius: 12px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    font-size: 10px;
    font-weight: 600;
    line-height: 1.32;
    text-align: left;
    white-space: normal;
    word-break: break-word;
    cursor: pointer;
    pointer-events: auto;
    z-index: 12;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    box-shadow: var(--shadow-popover);
    transition: transform 130ms ease;
    animation: zm-dp-bubble-in 170ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-hook-badge.has-top-pill {
    top: 36px;
  }

  .desktop-hook-badge:hover {
    transform: translateX(-50%) translateY(-1px);
  }

  .desktop-hook-badge:active {
    transform: translateX(-50%) scale(0.97);
  }

  .desktop-hook-badge.is-hook-attention {
    background: var(--hook-attn-bg);
    border: 1px solid var(--hook-attn-border);
    color: var(--hook-attn-text);
  }

  .desktop-hook-badge.is-hook-error {
    background: var(--hook-err-bg);
    border: 1px solid var(--hook-err-border);
    color: var(--hook-err-text);
  }

  .desktop-hook-badge.is-hook-success {
    background: var(--hook-ok-bg);
    border: 1px solid var(--hook-ok-border);
    color: var(--hook-ok-text);
  }

  .desktop-hook-badge.is-hook-working {
    background: var(--hook-work-bg);
    border: 1px solid var(--hook-work-border);
    color: var(--hook-work-text);
  }

  .hook-badge-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .desktop-hook-badge.is-hook-attention .hook-badge-dot {
    background: var(--hook-attn-dot);
  }

  .desktop-hook-badge.is-hook-error .hook-badge-dot {
    background: var(--hook-err-dot);
  }

  .desktop-hook-badge.is-hook-success .hook-badge-dot {
    background: var(--hook-ok-dot);
  }

  .desktop-hook-badge.is-hook-working .hook-badge-dot {
    background: var(--hook-work-dot);
  }

  .hook-badge-text {
    display: inline-block;
    min-width: 0;
  }

  .desktop-hook-badge.is-clamped .hook-badge-text,
  .desktop-bubble.is-clamped .bubble-text {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    min-width: 0;
  }

  .desktop-pomo-done-wrap {
    position: absolute;
    top: 22px;
    left: 50%;
    transform: translateX(-50%);
    width: max-content;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 6px 4px 8px;
    border-radius: 11px;
    background: var(--pomo-done-bg);
    border: 1px solid var(--pomo-done-border);
    color: var(--pomo-done-text);
    box-shadow: var(--shadow-popover);
    pointer-events: auto;
    z-index: 14;
    animation: zm-dp-bubble-in 180ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-pomo-done-btn {
    border: 0;
    margin: 0;
    padding: 0;
    background: transparent;
    color: inherit;
    font-size: 10px;
    font-weight: 600;
    line-height: 1.3;
    text-align: left;
    cursor: pointer;
    white-space: normal;
    word-break: break-word;
  }

  .desktop-pomo-done-btn:hover {
    text-decoration: underline;
  }

  .desktop-pomo-dismiss {
    flex-shrink: 0;
    width: 16px;
    height: 16px;
    border: 0;
    border-radius: 999px;
    background: rgba(15, 23, 42, 0.08);
    color: inherit;
    font-size: 11px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
  }

  .desktop-pomo-dismiss:hover {
    background: rgba(15, 23, 42, 0.16);
  }

  /* ============================================================
   * Multi-Kind Speech Bubbles (all strictly finite entrance!)
   * ============================================================ */
  .desktop-bubble {
    position: absolute;
    top: 22px;
    left: 50%;
    transform: translateX(-50%);
    max-width: 146px;
    width: max-content;
    margin: 0;
    padding: 5px 9px;
    border-radius: 11px;
    background: var(--bg-popover);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    font-size: 10.5px;
    line-height: 1.35;
    font-weight: 500;
    text-align: center;
    white-space: normal;
    word-break: break-word;
    pointer-events: none;
    z-index: 12;
    animation: zm-dp-bubble-in 180ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-bubble.has-pomo-pill {
    top: 36px;
  }

  .desktop-bubble.is-interactive {
    pointer-events: auto;
    cursor: pointer;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    transition: transform 130ms ease, box-shadow 130ms ease;
  }

  .desktop-bubble.is-interactive:hover {
    transform: translateX(-50%) translateY(-1px);
  }

  .desktop-bubble.is-interactive:active {
    transform: translateX(-50%) scale(0.97);
  }

  .bubble-text {
    display: inline-block;
    animation: zm-dp-text-swap 140ms ease-out 1;
  }

  .desktop-bubble.is-leaving {
    pointer-events: none;
    animation: zm-dp-bubble-out 160ms ease-in 1 forwards;
  }

  .desktop-bubble.is-note.is-leaving {
    animation: zm-dp-note-out 160ms ease-in 1 forwards;
  }

  /* 1. Chat bubble: translucent pill with subtle downward tail */
  .desktop-bubble.is-chat::after {
    content: '';
    position: absolute;
    left: 50%;
    bottom: -4px;
    width: 7px;
    height: 7px;
    margin-left: -3.5px;
    background: var(--bg-popover);
    border-right: 1px solid var(--border-subtle);
    border-bottom: 1px solid var(--border-subtle);
    transform: rotate(45deg);
    pointer-events: none;
  }

  /* 2. Care bubble: warm amber/cream wellness pill with sparkle dot */
  .desktop-bubble.is-care {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 5px 10px;
    border-radius: 13px;
    background: var(--bubble-care-bg);
    border: 1px solid var(--bubble-care-border);
    color: var(--bubble-care-text);
    box-shadow: 0 6px 16px rgba(180, 120, 24, 0.16);
  }

  .care-sparkle-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--bubble-care-dot);
    box-shadow: 0 0 0 2px rgba(245, 158, 11, 0.22);
  }

  /* 3. Note bubble: Desktop Goose-inspired mini cream sticky note */
  .desktop-bubble.is-note {
    top: 24px;
    transform: translateX(-50%) rotate(-1.6deg);
    padding: 9px 10px 8px;
    border-radius: 4px 4px 10px 4px;
    background: linear-gradient(165deg, var(--bubble-note-bg) 0%, var(--bubble-note-bg-end) 100%);
    border: 1px solid var(--bubble-note-border);
    color: var(--bubble-note-text);
    font-weight: 600;
    box-shadow: 0 5px 14px rgba(82, 58, 20, 0.24), 0 1px 0 rgba(255, 255, 255, 0.85) inset;
    animation: zm-dp-note-in 240ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-bubble.is-note.has-pomo-pill {
    top: 39px;
  }

  .desktop-bubble.is-note:hover {
    transform: translateX(-50%) rotate(-0.5deg) translateY(-1px);
    box-shadow: 0 7px 16px rgba(82, 58, 20, 0.28), 0 1px 0 rgba(255, 255, 255, 0.9) inset;
  }

  .desktop-bubble.is-note:active {
    transform: translateX(-50%) rotate(-1.6deg) scale(0.97);
  }

  .desktop-bubble.is-note::after {
    content: '';
    position: absolute;
    right: 0;
    bottom: 0;
    width: 10px;
    height: 10px;
    background: linear-gradient(135deg, var(--bubble-note-fold) 50%, rgba(255, 255, 255, 0.18) 50%);
    border-top-left-radius: 3px;
    pointer-events: none;
  }

  .note-pin {
    position: absolute;
    top: -3.5px;
    left: 50%;
    width: 7px;
    height: 7px;
    margin-left: -3.5px;
    border-radius: 50%;
    background: var(--bubble-note-pin);
    border: 1px solid rgba(140, 32, 32, 0.32);
    box-shadow: 0 1px 3px rgba(120, 24, 24, 0.35), 1px 1px 0 rgba(255, 255, 255, 0.55) inset;
    pointer-events: none;
  }

  /* 4. Mischief bubble: playful coral-pink teasing bubble with finite wiggle entrance */
  .desktop-bubble.is-mischief {
    padding: 5px 9px;
    border-radius: 12px;
    background: var(--bubble-mischief-bg);
    border: 1px solid var(--bubble-mischief-border);
    color: var(--bubble-mischief-text);
    font-weight: 600;
    box-shadow: 0 6px 16px rgba(214, 40, 81, 0.2);
    animation: zm-dp-mischief-in 420ms cubic-bezier(0.34, 1.4, 0.64, 1) 1 backwards;
  }

  .desktop-bubble.is-mischief::after {
    content: '';
    position: absolute;
    left: 50%;
    bottom: -4px;
    width: 7px;
    height: 7px;
    margin-left: -3.5px;
    background: var(--bubble-mischief-bg);
    border-right: 1px solid var(--bubble-mischief-border);
    border-bottom: 1px solid var(--bubble-mischief-border);
    transform: rotate(45deg);
    pointer-events: none;
  }

  /* Joyful ZMemo perch hover tooltip */
  .desktop-perch-tip {
    position: absolute;
    top: 22px;
    left: 50%;
    transform: translateX(-50%);
    max-width: 142px;
    width: max-content;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--bubble-perch-bg);
    border: 1px solid var(--bubble-perch-border);
    color: var(--bubble-perch-text);
    box-shadow: 0 4px 12px rgba(15, 23, 42, 0.14);
    font-size: 9.5px;
    font-weight: 500;
    line-height: 1.3;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
    pointer-events: none;
    z-index: 11;
    animation: zm-dp-bubble-in 150ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-perch-tip.has-pomo-pill {
    top: 36px;
  }

  /* ============================================================
   * 4-Way Anti-Overflow Placement (left / right / bottom wings)
   * ============================================================ */
  .desktop-bubble.is-place-left,
  .desktop-hook-badge.is-place-left,
  .desktop-pomo-done-wrap.is-place-left,
  .desktop-perch-tip.is-place-left {
    left: auto;
    transform: none;
    text-align: left;
    animation: zm-dp-bubble-side-in 170ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-bubble.is-place-right,
  .desktop-hook-badge.is-place-right,
  .desktop-pomo-done-wrap.is-place-right,
  .desktop-perch-tip.is-place-right {
    right: auto;
    transform: none;
    text-align: left;
    animation: zm-dp-bubble-side-in 170ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-bubble.is-note.is-place-left,
  .desktop-bubble.is-note.is-place-right {
    transform: rotate(-1.2deg);
    animation: zm-dp-bubble-side-in 210ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-bubble.is-place-left.is-leaving,
  .desktop-bubble.is-place-right.is-leaving {
    animation: zm-dp-bubble-side-out 150ms ease-in 1 forwards;
  }

  .desktop-bubble.is-interactive.is-place-left:hover,
  .desktop-bubble.is-interactive.is-place-right:hover,
  .desktop-hook-badge.is-place-left:hover,
  .desktop-hook-badge.is-place-right:hover {
    transform: translateY(-1px);
  }

  .desktop-bubble.is-interactive.is-place-left:active,
  .desktop-bubble.is-interactive.is-place-right:active,
  .desktop-hook-badge.is-place-left:active,
  .desktop-hook-badge.is-place-right:active {
    transform: scale(0.97);
  }

  /* Directional tails pointing right (left bubble), left (right bubble), or up (bottom bubble) */
  .desktop-bubble.is-chat.is-place-left::after,
  .desktop-bubble.is-mischief.is-place-left::after {
    left: auto;
    right: -4px;
    top: 50%;
    bottom: auto;
    margin-left: 0;
    margin-top: -3.5px;
    border-left: 0;
    border-bottom: 0;
    border-right: 1px solid var(--border-subtle);
    border-top: 1px solid var(--border-subtle);
    transform: rotate(45deg);
  }

  .desktop-bubble.is-mischief.is-place-left::after {
    border-right-color: var(--bubble-mischief-border);
    border-top-color: var(--bubble-mischief-border);
  }

  .desktop-bubble.is-chat.is-place-right::after,
  .desktop-bubble.is-mischief.is-place-right::after {
    left: -4px;
    right: auto;
    top: 50%;
    bottom: auto;
    margin-left: 0;
    margin-top: -3.5px;
    border-right: 0;
    border-top: 0;
    border-left: 1px solid var(--border-subtle);
    border-bottom: 1px solid var(--border-subtle);
    transform: rotate(45deg);
  }

  .desktop-bubble.is-mischief.is-place-right::after {
    border-left-color: var(--bubble-mischief-border);
    border-bottom-color: var(--bubble-mischief-border);
  }

  .desktop-bubble.is-chat.is-place-bottom::after,
  .desktop-bubble.is-mischief.is-place-bottom::after {
    top: -4px;
    bottom: auto;
    left: 50%;
    margin-left: -3.5px;
    border-right: 0;
    border-bottom: 0;
    border-left: 1px solid var(--border-subtle);
    border-top: 1px solid var(--border-subtle);
    transform: rotate(45deg);
  }

  .desktop-bubble.is-mischief.is-place-bottom::after {
    border-left-color: var(--bubble-mischief-border);
    border-top-color: var(--bubble-mischief-border);
  }

  .perch-tip-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--accent);
    flex-shrink: 0;
  }

  /* ============================================================
   * Pet Anchor & Interactive Actor
   * ============================================================ */
  .desktop-pet-anchor {
    position: absolute;
    left: 50%;
    bottom: 0px;
    transform: translateX(-50%);
    z-index: 5;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    pointer-events: none;
    transition: left 160ms cubic-bezier(0.22, 1, 0.36, 1),
      bottom 160ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  /* Numeric left + translateX so climbing onto either wall or mantling off interpolates smoothly (zero teleport!) */
  .desktop-pet-anchor.is-climb-right {
    left: 100%;
    bottom: 24px;
    transform: translateX(-100%);
  }

  .desktop-pet-anchor.is-climb-left {
    left: 0%;
    bottom: 24px;
    transform: translateX(0%);
  }

  .desktop-pet-anchor.is-climb-right .desktop-actor {
    padding-right: 0;
  }

  .desktop-pet-anchor.is-climb-left .desktop-actor {
    padding-left: 0;
  }

  /* Keep Xiaoman's 1.3x overscan front paw swing (~3.5px) strictly inside the climbing edge */
  .desktop-pet-anchor.is-xiaoman.is-climb-right .desktop-actor {
    padding-right: var(--xiaoman-climb-pad, 6px);
  }

  .desktop-pet-anchor.is-xiaoman.is-climb-left .desktop-actor {
    padding-left: var(--xiaoman-climb-pad, 6px);
  }

  .desktop-pet-anchor.is-pose-lie .desktop-hearts {
    top: 0px;
  }

  .desktop-pet-anchor.is-pose-lie .desktop-emote {
    top: 4px;
  }

  .desktop-pet-anchor.is-pose-lie .pet-snack-burst {
    top: 20px;
  }

  /* SVG pet subtle positioning for cardboard box hide & edge peek skits */
  .desktop-pet-anchor.is-skit-box-hide .desktop-actor {
    transform: translate3d(0, 4px, 0);
  }

  /* Xiaoman's 1.16x overscan peek bust must tuck cleanly inside the cardboard box width */
  .desktop-pet-anchor.is-xiaoman.is-skit-box-hide .desktop-actor {
    transform: translate3d(0, -10px, 0) scale(0.68);
    transform-origin: center bottom;
  }

  .desktop-pet-anchor.is-skit-peek-left .desktop-actor {
    transform: translate3d(-10px, 0, 0) rotate(-6deg);
  }

  .desktop-pet-anchor.is-skit-peek-right .desktop-actor {
    transform: translate3d(10px, 0, 0) rotate(6deg);
  }

  /* Off-work yellow taxi rider framing: center pet horizontally inside the open front passenger
     window, keep head/ears cleanly beneath the yellow roofline, and clip lower legs inside the door */
  .desktop-pet-anchor.is-taxi-rider .desktop-actor {
    transform: translate3d(var(--taxi-shift-x, 0px), calc(-1 * var(--taxi-lift, 26px)), 0)
      scale(var(--taxi-scale, 0.46));
    transform-origin: center bottom;
    -webkit-clip-path: inset(-6px 8% 24% 8%);
    clip-path: inset(-6px 8% 24% 8%);
    transition: none;
  }

  .desktop-pet-anchor.is-taxi-rider.is-taxi-bounce .desktop-actor {
    transform: translate3d(var(--taxi-shift-x, 0px), calc(-1 * var(--taxi-lift, 26px) - 1.5px), 0)
      scale(var(--taxi-scale, 0.46));
  }

  .desktop-pet-anchor.is-xiaoman.is-taxi-rider .desktop-actor {
    transform: translate3d(var(--taxi-shift-x, 0px), calc(-1 * var(--taxi-lift, 33px)), 0)
      scale(var(--taxi-scale, 0.25));
    transform-origin: center bottom;
    -webkit-clip-path: inset(0% 4% 12% 4%);
    clip-path: inset(0% 4% 12% 4%);
    transition: none;
  }

  .desktop-pet-anchor.is-xiaoman.is-taxi-rider.is-taxi-bounce .desktop-actor {
    transform: translate3d(var(--taxi-shift-x, 0px), calc(-1 * var(--taxi-lift, 33px) - 1.5px), 0)
      scale(var(--taxi-scale, 0.25));
  }

  .desktop-actor {
    position: relative;
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    padding: 4px 4px 1px;
    margin: 0;
    border: 0;
    background: transparent;
    cursor: var(--pet-cursor-hover, grab);
    touch-action: none;
    outline: none;
    pointer-events: auto;
    -webkit-tap-highlight-color: transparent;
    transition: transform 150ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .desktop-actor.is-petting {
    cursor: var(--pet-cursor-stroke, grab);
  }

  .desktop-actor.is-perched:hover {
    transform: translate3d(0, -2px, 0);
  }

  .desktop-actor.is-dragging {
    cursor: var(--pet-cursor-grab, grabbing);
  }

  .desktop-actor.is-drop-target {
    transform: scale(1.06);
    outline: 2px solid var(--drop-ring);
    outline-offset: 2px;
    border-radius: 16px;
  }

  /* Static Clickable Desktop Mystery Box (strictly finite 2s entrance pop, 0 infinite animations!) */
  .desktop-mystery-box {
    position: absolute;
    right: -24px;
    bottom: 6px;
    width: 26px;
    height: 26px;
    padding: 0;
    margin: 0;
    border-radius: 9px;
    border: 1px solid var(--box-border);
    background: var(--box-bg);
    box-shadow: var(--box-shadow);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    pointer-events: auto;
    z-index: 11;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    transition: transform 140ms ease, box-shadow 140ms ease;
    animation: zm-dp-box-pop 2000ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .desktop-mystery-box.is-left {
    right: auto;
    left: -24px;
  }

  .desktop-mystery-box.has-props {
    bottom: 36px;
  }

  .desktop-mystery-box:hover {
    transform: translate3d(0, -2px, 0) scale(1.08);
  }

  .desktop-mystery-box:active {
    transform: scale(0.94);
  }

  .mystery-box-svg {
    display: block;
  }

  .mystery-box-count {
    position: absolute;
    top: -5px;
    right: -5px;
    min-width: 14px;
    height: 14px;
    padding: 0 3px;
    border-radius: 999px;
    background: var(--box-count-bg);
    color: #ffffff;
    font-size: 8.5px;
    font-weight: 700;
    line-height: 14px;
    text-align: center;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.25);
  }

  /* P2 Clickable Micro-Event Coin Badge (strictly finite 1.6s pop entrance, 0 infinite, 0 backdrop-filter) */
  .desktop-coin-badge {
    position: absolute;
    right: -22px;
    bottom: 42px;
    max-width: 76px;
    padding: 3px 6px;
    margin: 0;
    border-radius: 999px;
    border: 1px solid var(--coin-badge-border);
    background: var(--coin-badge-bg);
    color: var(--coin-badge-text);
    box-shadow: var(--coin-badge-shadow);
    font-size: 9.5px;
    font-weight: 700;
    line-height: 1.25;
    white-space: nowrap;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
    cursor: pointer;
    pointer-events: auto;
    z-index: 12;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    transition: transform 140ms ease, box-shadow 140ms ease;
    animation: zm-dp-coin-pop 1600ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .desktop-coin-badge.is-left {
    right: auto;
    left: -22px;
  }

  .desktop-coin-badge.is-stacked {
    bottom: 44px;
  }

  .desktop-coin-badge.is-stacked.has-props {
    bottom: 68px;
  }

  .desktop-coin-badge:hover {
    transform: translate3d(0, -2px, 0) scale(1.06);
  }

  .desktop-coin-badge:active {
    transform: scale(0.94);
  }

  .desktop-tilt-wrap {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center top;
    transition: transform 95ms ease-out;
  }

  .desktop-tilt-wrap.is-swinging {
    transition: transform 48ms ease-out;
  }

  .desktop-tilt-wrap.is-pickup-lift {
    animation: zm-dp-pickup-lift 180ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  /* Subtle 80px near-cursor look-up & curious lean (zero timers, 0% idle CPU) */
  .desktop-look-wrap {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
    transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  /* Crisp non-squashing pivot turn (130ms finite settle, width never dips below 92%) */
  .desktop-turn-wrap {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
  }

  .desktop-turn-wrap.is-turn-a {
    animation: zm-dp-turn-a 130ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .desktop-turn-wrap.is-turn-b {
    animation: zm-dp-turn-b 130ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .desktop-turn-wrap.is-xiaoman-turn.is-turn-a {
    animation: zm-dp-turn-xm-a 115ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .desktop-turn-wrap.is-xiaoman-turn.is-turn-b {
    animation: zm-dp-turn-xm-b 115ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  /* Instant facing flip: never interpolates scaleX through 0 (no paper-cutout squash!) */
  .desktop-flip {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
    transform: scaleX(1);
  }

  .desktop-flip.is-facing-left {
    transform: scaleX(-1);
  }

  /* ============================================================
   * Spacious Non-Occluding Side-by-Side Right-Click Menu
   * ============================================================ */
  .pet-menu-slot {
    position: absolute;
    z-index: 25;
    display: flex;
    flex-direction: column;
    justify-content: flex-start;
    pointer-events: none;
  }

  .pet-menu-slot.is-align-bottom {
    justify-content: flex-end;
  }

  .pet-mini-menu {
    position: relative;
    width: 100%;
    max-height: 100%;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    padding: 8px;
    border-radius: 14px;
    background: var(--bg-popover);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    display: flex;
    flex-direction: column;
    gap: 5px;
    pointer-events: auto;
    animation: zm-dp-menu-in 140ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .pet-mini-menu::-webkit-scrollbar {
    width: 4px;
  }

  .pet-mini-menu::-webkit-scrollbar-track {
    background: transparent;
  }

  .pet-mini-menu::-webkit-scrollbar-thumb {
    background: var(--scrollbar-thumb);
    border-radius: 4px;
  }

  .pet-menu-header {
    padding: 6px 8px;
    border-radius: 10px;
    background: var(--bg-menu-header);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex-shrink: 0;
  }

  .pet-menu-header-top,
  .pet-menu-header-bottom {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .pet-mood-label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-primary);
    line-height: 1.25;
  }

  .pet-mood-emoji {
    font-size: 12px;
    line-height: 1;
  }

  .pet-tier-pill {
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 10px;
    font-weight: 600;
    line-height: 1.35;
    flex-shrink: 0;
  }

  .pet-affection-score {
    font-size: 10.5px;
    font-weight: 500;
    color: var(--text-secondary);
    line-height: 1.2;
  }

  .pet-menu-meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: nowrap;
    gap: 6px;
    min-width: 0;
  }

  .pet-companion-days {
    font-size: 10px;
    font-weight: 500;
    color: var(--text-muted);
    line-height: 1.25;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .pet-rpg-summary {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--rpg-pill-bg);
    color: var(--rpg-pill-text);
    font-size: 9.5px;
    font-weight: 700;
    line-height: 1.3;
    flex-shrink: 0;
  }

  .pet-rpg-lv,
  .pet-rpg-coins {
    white-space: nowrap;
  }

  /* Top Quick Capsule Bar */
  .pet-capsule-bar {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 3px;
    padding: 3px;
    border-radius: 10px;
    background: var(--capsule-bg);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .pet-capsule-bar.is-compact {
    grid-template-columns: minmax(0, 1fr);
  }

  .pet-capsule-btn {
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-secondary);
    padding: 5px 2px;
    margin: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    cursor: pointer;
    min-width: 0;
    transition: background-color 120ms ease, color 120ms ease, transform 120ms ease;
  }

  .pet-capsule-btn:hover {
    background: var(--capsule-btn-hover);
    color: var(--accent);
  }

  .pet-capsule-btn:active {
    transform: scale(0.95);
  }

  .pet-capsule-btn.is-active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .capsule-icon {
    font-size: 13px;
    line-height: 1.1;
  }

  .capsule-text {
    font-size: 10px;
    line-height: 1.15;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }

  /* Focus Mode & Live Opacity Controls */
  .pet-control-card {
    padding: 6px 8px;
    border-radius: 10px;
    background: var(--bg-menu-header);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex-shrink: 0;
  }

  .pet-control-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .pet-control-title {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-secondary);
    line-height: 1.2;
  }

  .pet-control-val {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--accent);
    font-variant-numeric: tabular-nums;
  }

  .pet-focus-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 3px;
  }

  .pet-focus-pill {
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: transparent;
    color: var(--text-secondary);
    padding: 4px 2px;
    margin: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    font-size: 9.5px;
    font-weight: 500;
    line-height: 1.2;
    cursor: pointer;
    transition: background-color 120ms ease, color 120ms ease, border-color 120ms ease;
  }

  .pet-focus-icon {
    font-size: 11px;
    line-height: 1;
  }

  .pet-focus-pill:hover {
    background: var(--accent-soft);
    color: var(--accent);
    border-color: var(--accent);
  }

  .pet-focus-pill.is-active {
    background: var(--accent);
    border-color: var(--accent);
    color: #ffffff;
    font-weight: 600;
  }

  .pet-opacity-control {
    display: flex;
    flex-direction: column;
    gap: 4px;
    cursor: pointer;
  }

  .pet-opacity-slider {
    width: 100%;
    height: 16px;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .pet-heart-meter {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .meter-heart {
    display: block;
    fill: var(--heart-empty);
  }

  .meter-heart.is-filled {
    fill: var(--heart-filled);
  }

  .pet-menu-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .pet-menu-split {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .pet-menu-btn {
    width: 100%;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-primary);
    font-size: 12px;
    font-weight: 500;
    line-height: 1.3;
    padding: 6px 8px;
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    text-align: left;
    transition: background-color 120ms ease, color 120ms ease;
  }

  .pet-menu-btn.is-half {
    width: 50%;
    padding: 6px 7px;
    justify-content: flex-start;
  }

  .pet-menu-btn:hover {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .pet-menu-btn.is-active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .pet-menu-btn.is-return {
    border-top: 1px solid var(--border-subtle);
    border-radius: 0 0 8px 8px;
    margin-top: 3px;
    padding-top: 7px;
  }

  .menu-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .menu-status-pill {
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--menu-pill-off-bg);
    color: var(--menu-pill-off-text);
    font-size: 10px;
    font-weight: 600;
    line-height: 1.35;
    flex-shrink: 0;
  }

  .menu-status-pill.is-on {
    background: var(--menu-pill-on-bg);
    color: var(--menu-pill-on-text);
  }

  .menu-meta-tag {
    font-size: 10.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .menu-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--accent);
  }

  .menu-dot.is-perch {
    background: #38bdf8;
  }

  .menu-dot.is-mischief {
    background: #ff6b8a;
  }

  .pet-toy-section {
    padding: 6px 7px 7px;
    margin: 2px 0;
    border-radius: 9px;
    background: var(--bg-menu-header);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .pet-toy-title {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-secondary);
    line-height: 1.2;
  }

  .pet-toy-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px;
  }

  .pet-toy-btn,
  .pet-skit-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.25;
    padding: 5px 6px;
    margin: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    white-space: nowrap;
    cursor: pointer;
    min-width: 0;
    transition: background-color 120ms ease, color 120ms ease, border-color 120ms ease;
  }

  .pet-skit-btn {
    flex: 1;
    padding: 5.5px 6px;
    font-weight: 600;
  }

  .pet-toy-btn:hover,
  .pet-skit-btn:hover {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .pet-toy-btn:active,
  .pet-skit-btn:active {
    transform: scale(0.96);
  }

  .menu-dot.is-chase {
    background: #5ac8fa;
  }

  .menu-dot.is-climb {
    background: #34c759;
  }

  .menu-dot.is-edge {
    background: #2dd4bf;
  }

  .menu-dot.is-dodge {
    background: #60a5fa;
  }

  .pet-size-section {
    padding: 4px 5px 5px;
    margin: 2px 0;
    border-radius: 7px;
    background: var(--bg-menu-header);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pet-size-title {
    font-size: 9.5px;
    font-weight: 600;
    color: var(--text-secondary);
    line-height: 1.2;
  }

  .pet-size-pills {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .pet-size-pill {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 9px;
    font-weight: 500;
    line-height: 1.2;
    padding: 3px 2px;
    text-align: center;
    cursor: pointer;
    transition: background-color 120ms ease, color 120ms ease, border-color 120ms ease;
  }

  .pet-size-pill:hover {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .pet-size-pill.is-active {
    background: var(--accent);
    border-color: var(--accent);
    color: #ffffff;
    font-weight: 600;
  }

  .menu-dot.is-toggle-dot {
    background: #f97316;
  }

  .menu-dot.is-switch {
    background: #af82ff;
  }

  .menu-dot.is-offwork {
    background: #f59e0b;
  }

  .menu-dot.is-return {
    background: #ff9f43;
  }

  /* ============================================================
   * Finite Emotional Indicators & Particle Bursts
   * ============================================================ */

  /* Playful "!" / "?" emote badge (1-shot pop, zero idle CPU, clickable to calm) */
  .desktop-emote {
    position: absolute;
    top: -7px;
    right: -5px;
    min-width: 20px;
    height: 20px;
    padding: 0 5px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-family: inherit;
    font-size: 12px;
    font-weight: 800;
    line-height: 1;
    appearance: none;
    outline: none;
    pointer-events: none;
    z-index: 9;
    box-shadow: 0 2px 6px rgba(15, 23, 42, 0.18);
    transition:
      top 220ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 140ms ease,
      box-shadow 140ms ease,
      filter 140ms ease;
    animation: zm-dp-emote-pop 460ms cubic-bezier(0.34, 1.56, 0.64, 1) 1 backwards;
  }

  .desktop-emote.is-interactive {
    pointer-events: auto;
    cursor: pointer;
  }

  .desktop-emote.is-interactive:hover {
    transform: translateY(-1px) scale(1.12);
    box-shadow: 0 4px 10px rgba(15, 23, 42, 0.24);
    filter: brightness(1.06);
  }

  .desktop-emote.is-interactive:active {
    transform: scale(0.94);
  }

  .desktop-emote.is-interactive:focus-visible {
    box-shadow:
      0 0 0 2px var(--accent, #5ac8fa),
      0 3px 8px rgba(15, 23, 42, 0.22);
  }

  .desktop-emote.is-needy {
    background: var(--emote-needy-bg);
    border: 1px solid var(--emote-needy-border);
    color: var(--emote-needy-text);
  }

  .desktop-emote.is-mischief {
    background: var(--emote-mischief-bg);
    border: 1px solid var(--emote-mischief-border);
    color: var(--emote-mischief-text);
  }

  .desktop-emote.is-leaving {
    animation: zm-dp-emote-out 150ms ease-in 1 forwards;
  }

  /* Sleeping Zzz (finite 3 cycles + smooth fade-in / wake fade-out) */
  .desktop-zzz {
    position: absolute;
    top: -10px;
    right: -2px;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    pointer-events: none;
    font-weight: 700;
    color: var(--accent);
    animation: zm-dp-zzz-fade-in 180ms ease-out 1;
  }

  .desktop-zzz.is-leaving {
    animation: zm-dp-zzz-fade-out 160ms ease-in 1 forwards;
  }

  .zzz-char {
    display: inline-block;
    line-height: 1;
    opacity: 0.72;
    animation: zm-dp-zzz 1500ms ease-in-out 3 forwards;
  }

  .zzz-char.is-z1 {
    font-size: 9px;
  }

  .zzz-char.is-z2 {
    font-size: 11px;
    animation-delay: 240ms;
  }

  .zzz-char.is-z3 {
    font-size: 13px;
    animation-delay: 480ms;
  }

  /* Floating hearts (finite 1-shot) */
  .desktop-hearts {
    position: absolute;
    top: -10px;
    left: 50%;
    width: 34px;
    height: 24px;
    margin-left: -17px;
    pointer-events: none;
    z-index: 10;
    transition: top 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .heart-item {
    position: absolute;
    bottom: 0;
    opacity: 0;
  }

  .heart-item.is-h1 {
    left: 4px;
    animation: zm-dp-heart-a 900ms ease-out 1 forwards;
  }

  .heart-item.is-h2 {
    right: 3px;
    animation: zm-dp-heart-b 900ms ease-out 140ms 1 forwards;
  }

  /* Snack crumb & sparkle burst (finite 850ms 1-shot) */
  .pet-snack-burst {
    position: absolute;
    top: 12px;
    left: 50%;
    width: 48px;
    height: 30px;
    margin-left: -24px;
    pointer-events: none;
    z-index: 10;
    transition: top 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .snack-crumb {
    position: absolute;
    left: 50%;
    top: 52%;
    width: 4.5px;
    height: 4.5px;
    margin-left: -2.25px;
    margin-top: -2.25px;
    border-radius: 2px;
    opacity: 0;
  }

  .snack-crumb.is-c1 {
    background: #e9a94b;
    animation: zm-dp-crumb-a 850ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .snack-crumb.is-c2 {
    background: #d9822b;
    width: 4px;
    height: 4px;
    animation: zm-dp-crumb-b 850ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .snack-crumb.is-c3 {
    background: #f6c967;
    width: 3.5px;
    height: 3.5px;
    border-radius: 50%;
    animation: zm-dp-crumb-c 850ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .snack-star {
    position: absolute;
    left: 50%;
    top: 44%;
    margin-left: -5px;
    margin-top: -5px;
    opacity: 0;
  }

  .snack-star.is-s1 {
    animation: zm-dp-sparkle-a 850ms ease-out 1 forwards;
  }

  .snack-star.is-s2 {
    animation: zm-dp-sparkle-b 850ms ease-out 1 forwards;
  }

  /* Actor organic animations (strictly finite) */
  .desktop-actor.is-anim-land {
    transform-origin: center bottom;
    animation: zm-dp-land 340ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  @keyframes zm-dp-turn-a {
    0% {
      transform: translate3d(0, -1.5px, 0) scale(0.92, 1.04);
    }
    58% {
      transform: translate3d(0, 0.5px, 0) scale(1.03, 0.98);
    }
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-dp-turn-b {
    0% {
      transform: translate3d(0, -1.5px, 0) scale(0.92, 1.04);
    }
    58% {
      transform: translate3d(0, 0.5px, 0) scale(1.03, 0.98);
    }
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-dp-turn-xm-a {
    0% {
      transform: translate3d(0, -0.5px, 0) scale(0.96, 1.02);
    }
    60% {
      transform: translate3d(0, 0, 0) scale(1.01, 0.99);
    }
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-dp-turn-xm-b {
    0% {
      transform: translate3d(0, -0.5px, 0) scale(0.96, 1.02);
    }
    60% {
      transform: translate3d(0, 0, 0) scale(1.01, 0.99);
    }
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-dp-ball-in {
    0% {
      opacity: 0;
      transform: scale(0.35);
    }
    68% {
      opacity: 1;
      transform: scale(1.1);
    }
    100% {
      opacity: 1;
      transform: scale(1);
    }
  }

  @keyframes zm-dp-ball-out {
    from {
      opacity: 1;
      transform: scale(1);
    }
    to {
      opacity: 0;
      transform: scale(0.45);
    }
  }

  @keyframes zm-dp-text-swap {
    from {
      opacity: 0.25;
      transform: translate3d(0, 2px, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  @keyframes zm-dp-bubble-out {
    from {
      opacity: 1;
      transform: translateX(-50%) translateY(0);
    }
    to {
      opacity: 0;
      transform: translateX(-50%) translateY(-3px);
    }
  }

  @keyframes zm-dp-note-out {
    from {
      opacity: 1;
      transform: translateX(-50%) rotate(-1.6deg) scale(1);
    }
    to {
      opacity: 0;
      transform: translateX(-50%) rotate(-3deg) translateY(-3px) scale(0.94);
    }
  }

  @keyframes zm-dp-emote-out {
    from {
      opacity: 1;
      transform: scale(1);
    }
    to {
      opacity: 0;
      transform: translate3d(0, -3px, 0) scale(0.7);
    }
  }

  @keyframes zm-dp-zzz-fade-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes zm-dp-zzz-fade-out {
    from {
      opacity: 1;
    }
    to {
      opacity: 0;
    }
  }

  @keyframes zm-dp-bubble-in {
    from {
      opacity: 0;
      transform: translateX(-50%) translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateX(-50%) translateY(0);
    }
  }

  @keyframes zm-dp-bubble-side-in {
    from {
      opacity: 0;
      transform: translate3d(0, 3px, 0) scale(0.96);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  @keyframes zm-dp-bubble-side-out {
    from {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
    to {
      opacity: 0;
      transform: translate3d(0, -2px, 0) scale(0.96);
    }
  }

  @keyframes zm-dp-pickup-lift {
    0% {
      transform: scale(1.04, 0.94);
    }
    45% {
      transform: scale(0.94, 1.07);
    }
    100% {
      transform: scale(1, 1);
    }
  }

  @keyframes zm-dp-note-in {
    0% {
      opacity: 0;
      transform: translateX(-50%) translateY(-6px) rotate(-4deg) scale(0.92);
    }
    70% {
      opacity: 1;
      transform: translateX(-50%) translateY(1px) rotate(-1deg) scale(1.02);
    }
    100% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) rotate(-1.6deg) scale(1);
    }
  }

  @keyframes zm-dp-mischief-in {
    0% {
      opacity: 0;
      transform: translateX(-50%) translateY(4px) scale(0.88) rotate(0deg);
    }
    32% {
      opacity: 1;
      transform: translateX(-50%) translateY(-1px) scale(1.04) rotate(-3.2deg);
    }
    62% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) scale(1.01) rotate(2.8deg);
    }
    82% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) scale(1) rotate(-1.4deg);
    }
    100% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) scale(1) rotate(0deg);
    }
  }

  @keyframes zm-dp-emote-pop {
    0% {
      opacity: 0;
      transform: translate3d(0, 6px, 0) scale(0.45) rotate(-10deg);
    }
    58% {
      opacity: 1;
      transform: translate3d(0, -3px, 0) scale(1.18) rotate(6deg);
    }
    82% {
      opacity: 1;
      transform: translate3d(0, 1px, 0) scale(0.95) rotate(-2deg);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1) rotate(0deg);
    }
  }

  @keyframes zm-dp-menu-in {
    from {
      opacity: 0;
      transform: translateX(-50%) scale(0.95);
    }
    to {
      opacity: 1;
      transform: translateX(-50%) scale(1);
    }
  }

  @keyframes zm-dp-zzz {
    0% {
      opacity: 0.35;
      transform: translate3d(0, 3px, 0) scale(0.9);
    }
    50% {
      opacity: 0.95;
      transform: translate3d(2px, -4px, 0) scale(1.06);
    }
    100% {
      opacity: 0.72;
      transform: translate3d(1px, -1px, 0) scale(1);
    }
  }

  @keyframes zm-dp-heart-a {
    0% {
      opacity: 0;
      transform: translate3d(0, 4px, 0) scale(0.5);
    }
    28% {
      opacity: 1;
      transform: translate3d(-2px, -6px, 0) scale(1.12);
    }
    100% {
      opacity: 0;
      transform: translate3d(-5px, -20px, 0) scale(0.85);
    }
  }

  @keyframes zm-dp-heart-b {
    0% {
      opacity: 0;
      transform: translate3d(0, 4px, 0) scale(0.45);
    }
    28% {
      opacity: 1;
      transform: translate3d(3px, -5px, 0) scale(1.08);
    }
    100% {
      opacity: 0;
      transform: translate3d(6px, -18px, 0) scale(0.82);
    }
  }

  @keyframes zm-dp-crumb-a {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.4) rotate(0deg);
    }
    22% {
      opacity: 1;
      transform: translate3d(-12px, -11px, 0) scale(1.05) rotate(-35deg);
    }
    100% {
      opacity: 0;
      transform: translate3d(-22px, 5px, 0) scale(0.6) rotate(-110deg);
    }
  }

  @keyframes zm-dp-crumb-b {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.4) rotate(0deg);
    }
    25% {
      opacity: 1;
      transform: translate3d(13px, -10px, 0) scale(1.08) rotate(40deg);
    }
    100% {
      opacity: 0;
      transform: translate3d(23px, 6px, 0) scale(0.55) rotate(125deg);
    }
  }

  @keyframes zm-dp-crumb-c {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.5);
    }
    26% {
      opacity: 1;
      transform: translate3d(2px, -15px, 0) scale(1.1);
    }
    100% {
      opacity: 0;
      transform: translate3d(5px, -2px, 0) scale(0.5);
    }
  }

  @keyframes zm-dp-sparkle-a {
    0% {
      opacity: 0;
      transform: translate3d(-4px, 0, 0) scale(0.35) rotate(0deg);
    }
    30% {
      opacity: 1;
      transform: translate3d(-17px, -16px, 0) scale(1.12) rotate(45deg);
    }
    100% {
      opacity: 0;
      transform: translate3d(-22px, -22px, 0) scale(0.45) rotate(90deg);
    }
  }

  @keyframes zm-dp-sparkle-b {
    0% {
      opacity: 0;
      transform: translate3d(4px, 0, 0) scale(0.35) rotate(0deg);
    }
    32% {
      opacity: 1;
      transform: translate3d(16px, -15px, 0) scale(1.06) rotate(-40deg);
    }
    100% {
      opacity: 0;
      transform: translate3d(21px, -21px, 0) scale(0.45) rotate(-85deg);
    }
  }

  @keyframes zm-dp-land {
    0% {
      transform: scale(0.94, 1.08);
    }
    36% {
      transform: scale(var(--land-sx, 1.14), var(--land-sy, 0.86));
    }
    72% {
      transform: scale(var(--land-rx, 0.97), var(--land-ry, 1.04));
    }
    100% {
      transform: scale(1, 1);
    }
  }

  @keyframes zm-dp-box-pop {
    0% {
      opacity: 0;
      transform: translate3d(0, 8px, 0) scale(0.45) rotate(-8deg);
    }
    24% {
      opacity: 1;
      transform: translate3d(0, -4px, 0) scale(1.12) rotate(5deg);
    }
    46% {
      opacity: 1;
      transform: translate3d(0, 1px, 0) scale(0.96) rotate(-3deg);
    }
    68% {
      opacity: 1;
      transform: translate3d(0, -2px, 0) scale(1.03) rotate(1.5deg);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1) rotate(0deg);
    }
  }

  @keyframes zm-dp-coin-pop {
    0% {
      opacity: 0;
      transform: translate3d(0, 7px, 0) scale(0.5);
    }
    28% {
      opacity: 1;
      transform: translate3d(0, -4px, 0) scale(1.1);
    }
    54% {
      opacity: 1;
      transform: translate3d(0, 1px, 0) scale(0.97);
    }
    76% {
      opacity: 1;
      transform: translate3d(0, -1.5px, 0) scale(1.02);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .desktop-pet-stage,
    .desktop-pet-anchor,
    .desktop-flip,
    .desktop-tilt-wrap,
    .desktop-look-wrap,
    .desktop-actor,
    .desktop-mystery-box,
    .desktop-coin-badge,
    .desktop-pomo-pill,
    .desktop-expedition-pill,
    .desktop-hook-badge,
    .desktop-emote,
    .desktop-hearts,
    .pet-snack-burst,
    .desktop-bubble.is-interactive,
    .pet-capsule-btn,
    .pet-menu-btn,
    .pet-toy-btn,
    .pet-skit-btn {
      transition-duration: 0ms !important;
    }

    .desktop-turn-wrap.is-turn-a,
    .desktop-turn-wrap.is-turn-b,
    .desktop-tilt-wrap.is-pickup-lift,
    .desktop-ball-svg,
    .desktop-bubble,
    .desktop-bubble.is-note,
    .desktop-bubble.is-mischief,
    .desktop-hook-badge,
    .desktop-pomo-done-wrap,
    .desktop-mystery-box,
    .desktop-coin-badge,
    .desktop-perch-tip,
    .desktop-emote,
    .pet-mini-menu,
    .zzz-char,
    .heart-item,
    .snack-crumb,
    .snack-star,
    .desktop-actor.is-anim-land {
      animation: none !important;
    }

    .bubble-text {
      animation: zm-dp-zzz-fade-in 90ms linear 1 !important;
    }

    .desktop-bubble.is-leaving,
    .desktop-bubble.is-note.is-leaving,
    .desktop-emote.is-leaving,
    .desktop-ball.is-leaving .desktop-ball-svg,
    .desktop-zzz.is-leaving {
      animation: zm-dp-zzz-fade-out 100ms linear 1 forwards !important;
    }
  }
</style>
