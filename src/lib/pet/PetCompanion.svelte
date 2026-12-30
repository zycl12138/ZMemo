<script lang="ts">
  import { untrack } from 'svelte';
  import {
    bumpPetAffection,
    consumePetMealFeed,
    emitPetOpacityPreview,
    getPetAffection,
    getPetMemorySummary,
    getPetRpgState,
    getSettings,
    isTauriRuntime,
    onPetFocusChanged,
    onPetMemoryChanged,
    onPetOpacityPreview,
    onPetRpgChanged,
    onPetSignal,
    onSettingsChanged,
    petCompletePomodoroNote,
    petOpenHub,
    petOpenMysteryBox,
    petQuickNoteFromDrop,
    petSetFocusMode,
    petStartPomodoro,
    pollPetLifeEvent,
    updateSettings
  } from '../ipc';
  import type {
    InWindowPetTargetDto,
    InWindowPetTargetKind,
    PetBowlState,
    PetDoubleClickAction,
    PetFocusMode,
    PetLifeEventDto,
    PetRpgStateDto,
    PetSize,
    UnlistenFn
  } from '../ipc/types';
  import type { ConcreteSkinId } from '../skins/types';
  import PetSprite from './PetSprite.svelte';
  import PetBowl from './PetBowl.svelte';
  import toyYarnBallUrl from './props/assets/toy_yarn_ball.webp';
  import { PET_CURSOR_VARS_STYLE } from './cursors';
  import {
    ANNIVERSARY_ADOPTION_LINES,
    ANNIVERSARY_BIRTHDAY_LINES,
    ANNIVERSARY_MILESTONE_LINES,
    MEAL_EAT_LINES,
    MEAL_WAIT_LINES,
    formatCompanionDaysLabel
  } from './memory';
  import {
    computeBowlGeometry,
    resolveFeedAnimForSpecies,
    resolveIdleSleepDelayMs,
    type MealSlot
  } from './routine';
  import { isRollAllowedForSpecies } from './xiaoman/clips';
  import {
    clearPetInstanceActive,
    setPetInstanceActive
  } from './active.svelte';
  import { onPet, type PetEvent } from './bus';
  import { getHabitTimeBand, selectInWindowHabit } from './habits';
  import {
    ALL_DONE_LINES,
    EMPTY_STATE_TEXT,
    FEED_LINES,
    LATE_NIGHT_LINE,
    NEEDY_LINES,
    OVERDUE_SIGN_TEXT,
    PETTED_LINES,
    WARM_LINES,
    XIAOMAN_FEED_LINES,
    XIAOMAN_PETTED_LINES,
    XIAOMAN_WARM_LINES,
    getAffectionHearts,
    getAffectionTierLabel,
    pickRandomLine
  } from './lines';
  import { getDialogueProvider } from './dialogueProvider';
  import {
    DEFAULT_PET_GHOST_OPACITY,
    DEFAULT_PET_OPACITY,
    PET_SIZE_OPTIONS,
    isCustomPetId,
    isLateNight,
    normalizePetAnim,
    normalizePetGhostOpacity,
    normalizePetOpacity,
    normalizePetSize,
    resolveHabitProfile,
    resolveInWindowPetWidth,
    resolvePetEffectiveOpacity,
    resolvePetSpecies,
    type PetAnim,
    type PetContext,
    type PetPose
  } from './species';
  import {
    ensureCustomPetPacksLoaded,
    getCustomPetPackByPetId
  } from './customPack/store.svelte';
  import {
    RECENT_INTERACTION_WINDOW_MS,
    isRestPose,
    pickNaturalRestPose,
    pickNextRestPose,
    pickRestDwellMs,
    resolveLocomotionAnim,
    type RestPose,
    type RestPoseContext,
    type RestSettleKind
  } from './restPose';
  import {
    createClickState,
    evaluateProgressiveClick,
    isBigActionAnim,
    resolveAnimDurationMs
  } from './clickReaction';
  import {
    formatReminderBubble,
    shouldSuppressOverdueAfterReminder
  } from './reminderReaction';

  interface Props {
    petId: string;
    skinId: ConcreteSkinId;
    context: PetContext;
    interactive: boolean;
    sleeping: boolean;
    composeCompact?: boolean;
    windowLabel?: string;
    arrivalSeq?: number;
    arrivalFromKind?: InWindowPetTargetKind | null;
    arrivalReason?: string;
    shuttleTargets?: InWindowPetTargetDto[];
    todoStats?: { active: number; done: number };
    onshuttle?: (targetLabel: string | null, reason: string) => void;
    onoverdueclick?: () => void;
  }

  let {
    petId,
    skinId,
    context,
    interactive,
    sleeping,
    composeCompact = false,
    windowLabel = 'drawer',
    arrivalSeq = 0,
    arrivalFromKind = null,
    arrivalReason = 'init',
    shuttleTargets = [],
    todoStats = { active: 0, done: 0 },
    onshuttle,
    onoverdueclick
  }: Props = $props();

  const MISCHIEF_COOLDOWN_MS = 14_000;
  const MISCHIEF_CHANCE = 0.45;
  const IDLE_WANDER_MIN_MS = 32_000;
  const IDLE_WANDER_RANGE_MS = 32_000;
  const IDLE_NEEDY_MS = 150_000;
  const STICKY_COMPOSE_IDLE_SLEEP_MS = 90_000;
  const AUTONOMOUS_SHUTTLE_MIN_MS = 38_000;
  const AUTONOMOUS_SHUTTLE_RANGE_MS = 22_000;
  const EYE_TRACK_RADIUS = 92;
  const TEASE_COOLDOWN_MS = 2000;
  const STROKE_LIVE_PX = 8;
  const STROKE_TRIGGER_PX = 22;
  const LIVE_PETTING_HOLD_MS = 520;
  const GRAVITY_PX_S2 = 1520;
  const HEART_SLOTS = [1, 2, 3, 4, 5] as const;

  let instanceId = `pet-${Math.random().toString(36).slice(2, 10)}`;

  let petSize = $state<PetSize>('auto');
  let petOpacity = $state<number>(DEFAULT_PET_OPACITY);
  let petGhostOpacity = $state<number>(DEFAULT_PET_GHOST_OPACITY);
  let previewPetOpacity = $state<number | null>(null);
  let previewPetGhostOpacity = $state<number | null>(null);
  let localOpacityPreviewActive = false;
  let prevMenuOpen = false;
  let petMischiefEnabled = $state(true);
  let petRoutineEnabled = $state(true);
  let petRpgEnabled = $state(true);
  let petDoubleClickAction = $state<PetDoubleClickAction>('ball');
  let petFocusMode = $state<PetFocusMode>('normal');
  let rpgState = $state<PetRpgStateDto | null>(null);
  let isDropTarget = $state(false);
  let companionDays = $state(1);
  let bowlState = $state<PetBowlState>('none');
  let typingPace = $state<'normal' | 'fast'>('normal');
  let livePetting = $state(false);
  let petHandBias = $state(0);
  let petHandLift = $state(0);
  let livePettingTimer: ReturnType<typeof setTimeout> | null = null;

  function clearLivePetting(): void {
    if (livePettingTimer !== null) {
      livePettingTimer = cancelTimer(livePettingTimer);
    }
    livePetting = false;
    petHandBias = 0;
    petHandLift = 0;
  }

  function engageLivePetting(clientX: number, clientY: number): void {
    if (
      !interactive ||
      effectiveSleeping ||
      petAsleep ||
      isDragging ||
      isAirborne ||
      menuOpen ||
      isGhostFocus ||
      isHiddenFocus
    ) {
      return;
    }
    if (actorEl) {
      const rect = actorEl.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        const nx = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
        const ny = Math.max(0, Math.min(1, (clientY - rect.top) / rect.height));
        const rawBias = (nx - 0.5) * 2;
        const localBias = facing === 'left' ? -rawBias : rawBias;
        petHandBias = Math.max(-1, Math.min(1, Number(localBias.toFixed(2))));
        petHandLift = Math.max(-1, Math.min(1, Number(((ny - 0.42) * 2).toFixed(2))));
      }
    }
    livePetting = true;
    livePettingTimer = cancelTimer(livePettingTimer);
    livePettingTimer = scheduleTimer(() => {
      livePettingTimer = null;
      livePetting = false;
      petHandBias = 0;
      petHandLift = 0;
    }, LIVE_PETTING_HOLD_MS);
  }

  function normalizeDoubleClickAction(raw: unknown): PetDoubleClickAction {
    if (raw === 'hub' || raw === 'pomodoro' || raw === 'ghost') return raw;
    return 'ball';
  }

  function normalizeFocusMode(raw: unknown): PetFocusMode {
    if (raw === 'ghost' || raw === 'hidden' || raw === 'muted') return raw;
    return 'normal';
  }

  const customPack = $derived(getCustomPetPackByPetId(petId));
  const species = $derived(resolvePetSpecies(petId, skinId, customPack?.habitProfile));
  const habitProfile = $derived(resolveHabitProfile(petId, skinId, customPack?.habitProfile));
  const petWidth = $derived(
    resolveInWindowPetWidth(context, petSize, petId, customPack?.defaultWidth)
  );
  const petHeight = $derived(Math.round((petWidth * 52) / 60));

  $effect(() => {
    if (isCustomPetId(petId)) {
      void ensureCustomPetPacksLoaded().catch(() => {});
    }
  });
  const isStageContext = $derived(context === 'drawer' || context === 'sticky');
  const otherShuttleTargets = $derived(
    shuttleTargets.filter((t) => t.label !== windowLabel)
  );

  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  let menuOpen = $state(false);
  const isHiddenFocus = $derived(context !== 'empty' && petFocusMode === 'hidden');
  const isGhostFocus = $derived(context !== 'empty' && petFocusMode === 'ghost');
  const isMutedFocus = $derived(context !== 'empty' && petFocusMode === 'muted');
  const effectivePetOpacity = $derived(
    normalizePetOpacity(previewPetOpacity ?? petOpacity, DEFAULT_PET_OPACITY)
  );
  const effectivePetGhostOpacity = $derived(
    normalizePetGhostOpacity(
      previewPetGhostOpacity ?? petGhostOpacity,
      DEFAULT_PET_GHOST_OPACITY
    )
  );
  const isOpacityPreviewing = $derived(
    previewPetOpacity !== null || previewPetGhostOpacity !== null
  );
  const petVisualOpacity = $derived(
    resolvePetEffectiveOpacity(
      context === 'empty' ? 'normal' : petFocusMode,
      effectivePetOpacity,
      effectivePetGhostOpacity
    )
  );
  const effectiveSleeping = $derived((sleeping && !menuOpen) || docHidden || isHiddenFocus);

  // Core presentation state
  let pose = $state<PetPose>('sit');
  let visualPose = $state<PetPose>('sit');
  let anim = $state<PetAnim>('none');
  let facing = $state<'left' | 'right'>('right');
  let petX = $state(244);
  let petBottom = $state(14);
  let moveDurationMs = $state(0);
  let walkCycles = $state(6);
  let moveSpeedPx = $state(0);

  let eyeX = $state(0);
  let eyeY = $state(0);
  let lookingUp = $state(false);
  const xiaomanLookX = $derived(
    species === 'xiaoman' ? Number(Math.max(-1, Math.min(1, eyeX / 1.8)).toFixed(3)) : 0
  );
  const xiaomanLookY = $derived(
    species === 'xiaoman' ? Number(Math.max(-1, Math.min(1, eyeY / 1.4)).toFixed(3)) : 0
  );
  let petAsleep = $state(false);
  let mischiefActive = $state(false);
  let showPatPuff = $state(false);
  let overdueCount = $state(0);
  let affection = $state(20);
  let showSnackCrumbs = $state(false);
  let snackBurstKey = $state(0);
  let isShuttleDeparting = $state(false);
  let isShuttleArriving = $state(false);
  let turnAnimClass = $state('');

  const affectionTier = $derived(getAffectionTierLabel(affection));
  const affectionHearts = $derived(getAffectionHearts(affection));
  const companionDaysText = $derived(formatCompanionDaysLabel(companionDays));
  const effectiveBowlState = $derived.by((): PetBowlState => {
    if (
      !isStageContext ||
      !petRoutineEnabled ||
      effectiveSleeping ||
      petAsleep ||
      isDragging ||
      isAirborne ||
      ballActive ||
      isShuttleDeparting ||
      overdueCount > 0
    ) {
      return 'none';
    }
    return bowlState;
  });
  const safeBowlSide = $derived.by((): 'left' | 'right' => {
    if (!species) return facing;
    const geom = computeBowlGeometry(species, petWidth, context === 'sticky' ? 'sticky' : 'drawer');
    const pad = geom.protrudeX + 4;
    if (facing === 'right' && petX + petWidth + pad > stageWidth) {
      return 'left';
    }
    if (facing === 'left' && petX - pad < 0) {
      return 'right';
    }
    return facing;
  });

  // Shimeji drag, dangle & throw physics state
  let isDragging = $state(false);
  let isAirborne = $state(false);
  let dangleTilt = $state(0);

  // Bouncing wool ball state (with smooth fade-out exit)
  let ballActive = $state(false);
  let ballLeaving = $state(false);
  let ballX = $state(120);
  let ballBottom = $state(30);
  let ballRot = $state(0);

  // Speech bubble, overdue sign, Zzz & hearts (with smooth finite exits)
  let bubbleText = $state('');
  let bubbleLeaving = $state(false);
  let bubbleKey = $state(0);
  let overdueVisible = $state(false);
  let overdueLeaving = $state(false);
  let zzzVisible = $state(false);
  let zzzLeaving = $state(false);
  let heartsKey = $state(0);
  let showHearts = $state(false);
  let activeTimerCount = $state(0);

  let stageEl = $state<HTMLDivElement | null>(null);
  let actorEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);
  let stageWidth = $state(348);

  const pendingBoxesCount = $derived(
    petRpgEnabled ? Math.max(0, Math.round(Number(rpgState?.pendingBoxes ?? 0))) : 0
  );
  const showInWindowMysteryBox = $derived(
    isStageContext &&
      pendingBoxesCount > 0 &&
      !isGhostFocus &&
      !isHiddenFocus &&
      !effectiveSleeping &&
      !petAsleep &&
      !menuOpen &&
      !isDragging &&
      !isAirborne &&
      !isShuttleDeparting
  );
  const showComposeMysteryBox = $derived(
    context === 'compose' &&
      pendingBoxesCount > 0 &&
      !isGhostFocus &&
      !isHiddenFocus &&
      !effectiveSleeping &&
      !petAsleep &&
      !menuOpen &&
      !bubbleText &&
      !isShuttleDeparting
  );
  const mysteryBoxOnLeft = $derived(
    effectiveBowlState !== 'none'
      ? safeBowlSide === 'right'
      : petX + petWidth + 28 > stageWidth
  );

  // Non-reactive timers & rAF handles
  const trackedTimers = new Set<ReturnType<typeof setTimeout>>();
  let wanderTimer: ReturnType<typeof setTimeout> | null = null;
  let habitTimer: ReturnType<typeof setTimeout> | null = null;
  let restPoseTimer: ReturnType<typeof setTimeout> | null = null;
  let needyTimer: ReturnType<typeof setTimeout> | null = null;
  let sleepTimer: ReturnType<typeof setTimeout> | null = null;
  let shuttleTimer: ReturnType<typeof setTimeout> | null = null;
  let shuttleDepartTimer: ReturnType<typeof setTimeout> | null = null;
  let shuttleArriveTimer: ReturnType<typeof setTimeout> | null = null;
  let actionTimer: ReturnType<typeof setTimeout> | null = null;
  let stepTimer: ReturnType<typeof setTimeout> | null = null;
  let bubbleTimer: ReturnType<typeof setTimeout> | null = null;
  let bubbleLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let overdueLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let zzzLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let ballLeaveTimer: ReturnType<typeof setTimeout> | null = null;
  let turnTimer: ReturnType<typeof setTimeout> | null = null;
  let heartTimer: ReturnType<typeof setTimeout> | null = null;
  let snackTimer: ReturnType<typeof setTimeout> | null = null;
  let mischiefTimer: ReturnType<typeof setTimeout> | null = null;
  let typingTimer: ReturnType<typeof setTimeout> | null = null;
  let pettedTimer: ReturnType<typeof setTimeout> | null = null;
  let dblClickBallTimer: ReturnType<typeof setTimeout> | null = null;
  let lifeCheckTimer: ReturnType<typeof setTimeout> | null = null;
  let mealExpireTimer: ReturnType<typeof setTimeout> | null = null;
  let activeMealSlot: MealSlot | null = null;
  let mealExpiresAtMs: number | null = null;
  let lifeEventCooldownUntil = 0;
  let openingMysteryBox = false;

  let physicsRaf: number | null = null;
  let ballRaf: number | null = null;

  // Interaction bookkeeping
  let lastActivityAt = Date.now();
  let lastExplicitInteractionAt = 0;
  let lastRestPose: RestPose = 'sit';
  let pendingSitAfterMove = false;
  let restPoseDeferred = false;
  let restPoseInitProfile: string | null = null;
  let lastMouseActivityAt = 0;
  let lastTypingAt = 0;
  let typingStamps: number[] = [];
  let pettedStreak = 0;
  let lastPettedStreakAt = 0;
  let pendingReturnGreeting = false;
  const habitCooldowns = new Map<string, number>();
  let lastHabitId: string | null = null;
  let lastMischiefAt = -MISCHIEF_COOLDOWN_MS;
  let lastTeaseAt = 0;
  let lastPettedQuoteAt = 0;
  let lastWarmLineIdx = -1;
  let lastPettedLineIdx = -1;
  let lastAllDoneLineIdx = -1;
  let lastFeedLineIdx = -1;
  let lastNeedyLineIdx = -1;
  const clickState = createClickState();
  let lastActorClickAt = 0;
  let fastClickStreak = 0;
  let prevFacing: 'left' | 'right' | null = null;
  let turnToggle = false;
  let prevOverdueShown = false;
  let prevZzzShown = false;
  let yawnedThisOpen = false;
  let stickyInitialized = false;
  let lastHandledArrivalSeq = -1;
  let lastReminderSignalAt = 0;
  let pendingReminder: {
    count: number;
    message?: string;
    isAdvance: boolean;
    expiresAt: number;
  } | null = null;

  // Pointer drag tracking
  let pointerDownActive = false;
  let pointerIdActive = -1;
  let dragStartClientX = 0;
  let dragStartClientY = 0;
  let dragStartPetX = 0;
  let dragStartPetBottom = 0;
  let didDragThisPointer = false;
  let dragSamples: Array<{ x: number; bottom: number; t: number }> = [];

  // Head-stroke petting tracking
  let strokeLastX: number | null = null;
  let strokeDir: -1 | 0 | 1 = 0;
  let strokeSegDist = 0;
  let strokeTotalDist = 0;
  let strokeReversals = 0;
  let strokeWindowStart = 0;
  let isBeingPetted = false;

  function prefersReducedMotion(): boolean {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function scheduleTimer(fn: () => void, ms: number): ReturnType<typeof setTimeout> {
    const id = setTimeout(() => {
      trackedTimers.delete(id);
      activeTimerCount = trackedTimers.size;
      fn();
    }, ms);
    trackedTimers.add(id);
    activeTimerCount = trackedTimers.size;
    return id;
  }

  function cancelTimer(id: ReturnType<typeof setTimeout> | null): null {
    if (id !== null) {
      clearTimeout(id);
      trackedTimers.delete(id);
      activeTimerCount = trackedTimers.size;
    }
    return null;
  }

  function stopPhysicsLoops(): void {
    if (physicsRaf !== null) {
      cancelAnimationFrame(physicsRaf);
      physicsRaf = null;
    }
    if (ballRaf !== null) {
      cancelAnimationFrame(ballRaf);
      ballRaf = null;
    }
    isAirborne = false;
    ballActive = false;
    ballLeaving = false;
    dangleTilt = 0;
  }

  function finishBallSmoothly(): void {
    ballRaf = null;
    if (!ballActive) return;
    ballActive = false;
    if (effectiveSleeping || docHidden) {
      ballLeaving = false;
      return;
    }
    ballLeaving = true;
    ballLeaveTimer = cancelTimer(ballLeaveTimer);
    ballLeaveTimer = scheduleTimer(() => {
      ballLeaveTimer = null;
      ballLeaving = false;
    }, 190);
  }

  function clearAllTimers(): void {
    stopPhysicsLoops();
    trackedTimers.forEach((id) => clearTimeout(id));
    trackedTimers.clear();
    wanderTimer = null;
    habitTimer = null;
    restPoseTimer = null;
    needyTimer = null;
    sleepTimer = null;
    shuttleTimer = null;
    shuttleDepartTimer = null;
    shuttleArriveTimer = null;
    actionTimer = null;
    stepTimer = null;
    bubbleTimer = null;
    bubbleLeaveTimer = null;
    overdueLeaveTimer = null;
    zzzLeaveTimer = null;
    ballLeaveTimer = null;
    turnTimer = null;
    heartTimer = null;
    snackTimer = null;
    mischiefTimer = null;
    typingTimer = null;
    pettedTimer = null;
    livePettingTimer = null;
    livePetting = false;
    petHandBias = 0;
    petHandLift = 0;
    dblClickBallTimer = null;
    lifeCheckTimer = null;
    mealExpireTimer = null;
    isShuttleDeparting = false;
    isShuttleArriving = false;
    bubbleLeaving = false;
    overdueLeaving = false;
    zzzLeaving = false;
    ballLeaving = false;
    turnAnimClass = '';
    clickState.bigActionUntil = 0;
    clickState.smallLockUntil = 0;
    pendingReminder = null;
    activeTimerCount = 0;
  }

  function clearMealBowl(): void {
    mealExpireTimer = cancelTimer(mealExpireTimer);
    bowlState = 'none';
    activeMealSlot = null;
    mealExpiresAtMs = null;
  }

  function armMealExpireTimer(): void {
    mealExpireTimer = cancelTimer(mealExpireTimer);
    if (bowlState !== 'waiting' || mealExpiresAtMs === null) return;
    const remaining = mealExpiresAtMs - Date.now();
    if (remaining <= 0) {
      // Gently stow the bowl after 20 min (or after computer sleep) — zero guilt, zero penalty.
      clearMealBowl();
      if (!petAsleep && !effectiveSleeping && isRestPose(pose)) {
        settleToRestPose('natural');
        scheduleIdleCycle();
      }
      return;
    }
    mealExpireTimer = scheduleTimer(() => {
      mealExpireTimer = null;
      if (bowlState === 'waiting') {
        clearMealBowl();
        if (!petAsleep && !effectiveSleeping) {
          settleToRestPose('natural');
          scheduleIdleCycle();
        }
      }
    }, Math.min(remaining, 21_600_000));
  }

  function applyInWindowLifeEvent(ev: PetLifeEventDto): void {
    if (!species || effectiveSleeping) return;
    companionDays = Math.max(1, ev.companionDays);
    lifeEventCooldownUntil = Date.now() + 20_000;
    wakeIfAsleep();
    actionTimer = cancelTimer(actionTimer);
    typingTimer = cancelTimer(typingTimer);

    if (ev.kind === 'anniversary') {
      clearMealBowl();
      const dur = resolveAnimDurationMs('celebrate', species);
      clickState.bigActionUntil = Date.now() + dur;
      pose = 'happy';
      anim = 'celebrate';
      triggerHearts();
      showSpeechBubble(ev.text, 5400);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        if (!petAsleep) settleToRestPose('natural');
      }, dur);
      return;
    }

    if (ev.kind === 'meal-wait' && isStageContext && petRoutineEnabled) {
      // Ensure pet faces inward with clearance so the bowl sits right in front without edge clipping.
      const geom = computeBowlGeometry(species, petWidth, context === 'sticky' ? 'sticky' : 'drawer');
      const pad = geom.protrudeX + 6;
      if (facing === 'right' && petX + petWidth + pad > stageWidth) {
        facing = 'left';
      } else if (facing === 'left' && petX - pad < 0) {
        facing = 'right';
      }
      bowlState = 'waiting';
      activeMealSlot = ev.mealSlot ?? null;
      mealExpiresAtMs = ev.mealExpiresAtMs ?? Date.now() + 20 * 60 * 1000;
      armMealExpireTimer();
      const dur = resolveAnimDurationMs('perk', species);
      pose = isRestPose(pose) ? pose : lastRestPose;
      anim = 'perk';
      showSpeechBubble(ev.text, 4800);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        if (!petAsleep) settleToRestPose('preserve');
      }, dur);
      return;
    }

    if (ev.kind === 'morning-stretch' && petRoutineEnabled) {
      const dur = resolveAnimDurationMs('stretch', species);
      clickState.bigActionUntil = Date.now() + dur;
      pose = context === 'compose' ? 'sit' : 'stand';
      anim = 'stretch';
      showSpeechBubble(ev.text, 4200);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        if (!petAsleep) settleToRestPose('natural');
      }, dur);
      return;
    }

    // Memory line
    const dur = resolveAnimDurationMs('perk', species);
    pose = isRestPose(pose) ? pose : lastRestPose;
    anim = 'perk';
    showSpeechBubble(ev.text, 5000);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      if (!petAsleep) settleToRestPose('preserve');
    }, dur);
  }

  function scheduleLifeEventCheck(delayMs: number): void {
    lifeCheckTimer = cancelTimer(lifeCheckTimer);
    if (
      context === 'empty' ||
      !interactive ||
      effectiveSleeping ||
      !species ||
      readBrowserPreviewOverride() !== null
    ) {
      return;
    }
    const clamped = Math.max(1200, Math.min(10 * 60 * 1000, Math.round(delayMs)));
    lifeCheckTimer = scheduleTimer(() => {
      lifeCheckTimer = null;
      void runLifeEventPoll();
    }, clamped);
  }

  async function runLifeEventPoll(): Promise<void> {
    if (context === 'empty' || !interactive || effectiveSleeping || !species) return;
    if (readBrowserPreviewOverride() !== null) return;

    // Catch up expired meal waiting first (e.g. after computer sleep).
    if (bowlState === 'waiting' && mealExpiresAtMs !== null && Date.now() >= mealExpiresAtMs) {
      clearMealBowl();
      if (!petAsleep) settleToRestPose('natural');
    }

    const now = Date.now();
    const userTyping = now - lastTypingAt < 8000;
    const busy =
      menuOpen ||
      isDragging ||
      isAirborne ||
      ballActive ||
      isBeingPetted ||
      isShuttleDeparting ||
      mischiefActive ||
      bowlState !== 'none' ||
      bubbleText !== '' ||
      overdueCount > 0 ||
      pendingReminder !== null ||
      shouldSuppressOverdueAfterReminder(lastReminderSignalAt, now) ||
      now < clickState.bigActionUntil ||
      now < lifeEventCooldownUntil ||
      (petAsleep && isLateNight());

    if (busy) {
      scheduleLifeEventCheck(18_000);
      return;
    }

    try {
      const res = await pollPetLifeEvent(species, isStageContext, userTyping);
      if (effectiveSleeping || !species) return;
      companionDays = Math.max(1, res.companionDays);
      if (res.event) {
        applyInWindowLifeEvent(res.event);
        scheduleLifeEventCheck(Math.max(25_000, res.nextCheckMs));
      } else {
        scheduleLifeEventCheck(res.nextCheckMs);
      }
    } catch {
      scheduleLifeEventCheck(60_000);
    }
  }

  function addAffection(delta: number): void {
    affection = Math.max(0, Math.min(100, affection + delta));
    void bumpPetAffection(delta)
      .then((next) => {
        affection = next;
      })
      .catch(() => {});
  }

  function triggerSnackBurst(): void {
    snackTimer = cancelTimer(snackTimer);
    showSnackCrumbs = true;
    snackBurstKey += 1;
    snackTimer = scheduleTimer(() => {
      snackTimer = null;
      showSnackCrumbs = false;
    }, 950);
  }

  function getDockSide(): 'left' | 'right' {
    if (typeof document === 'undefined') return 'right';
    return document.documentElement.getAttribute('data-dock-side') === 'left' ? 'left' : 'right';
  }

  function measurePromenade(): { width: number; height: number; floorBottom: number } {
    const defaultW = context === 'sticky' ? 280 : 348;
    const defaultH = context === 'sticky' ? 300 : 580;
    const width = stageEl?.clientWidth || defaultW;
    const height = stageEl?.clientHeight || defaultH;
    stageWidth = width;
    if (context === 'sticky') {
      const floorBottom = skinId === 'pixel-pet' ? 8 : 4;
      return { width, height, floorBottom };
    }
    const shell =
      stageEl?.closest<HTMLElement>('.drawer-shell, .sticky-card') ?? stageEl?.parentElement;
    const footer = shell?.querySelector('.drawer-footer') as HTMLElement | null;
    const footerH = footer ? footer.offsetHeight : 0;
    const bezelOffset = skinId === 'pixel-pet' ? 8 : 2;
    const floorBottom = Math.max(footerH, 4) + bezelOffset;
    return { width, height, floorBottom };
  }

  function clampPromenadeX(x: number, width: number): number {
    const padLeft = skinId === 'pixel-pet' ? 14 : 8;
    const padRight =
      context === 'sticky' && skinId === 'craft-paper'
        ? 22
        : skinId === 'pixel-pet'
          ? 14
          : 8;
    const maxX = Math.max(padLeft, width - petWidth - padRight);
    return Math.max(padLeft, Math.min(maxX, Math.round(x)));
  }

  function dismissSpeechBubble(immediate = false): void {
    bubbleTimer = cancelTimer(bubbleTimer);
    bubbleLeaveTimer = cancelTimer(bubbleLeaveTimer);
    if (!bubbleText) {
      bubbleLeaving = false;
      return;
    }
    if (immediate || docHidden || effectiveSleeping) {
      bubbleText = '';
      bubbleLeaving = false;
      resumeDeferredRestRotation();
      return;
    }
    bubbleLeaving = true;
    bubbleLeaveTimer = scheduleTimer(() => {
      bubbleLeaveTimer = null;
      bubbleText = '';
      bubbleLeaving = false;
      resumeDeferredRestRotation();
    }, 170);
  }

  function applyFocusMode(nextRaw: unknown): void {
    const nextFocus = normalizeFocusMode(nextRaw);
    petFocusMode = nextFocus;
    if (context === 'empty') return;
    if (nextFocus === 'ghost' || nextFocus === 'hidden') {
      menuOpen = false;
      isDropTarget = false;
      isBeingPetted = false;
      dblClickBallTimer = cancelTimer(dblClickBallTimer);
      strokeLastX = null;
      strokeDir = 0;
      strokeSegDist = 0;
      strokeTotalDist = 0;
      strokeReversals = 0;
      if (isDragging || pointerDownActive) {
        if (pointerIdActive >= 0) {
          try {
            actorEl?.releasePointerCapture(pointerIdActive);
          } catch {
            // Ignore capture release errors
          }
        }
        pointerDownActive = false;
        pointerIdActive = -1;
        didDragThisPointer = false;
        isDragging = false;
        dangleTilt = 0;
        if (isStageContext && stageEl) {
          const { width, floorBottom } = measurePromenade();
          petBottom = floorBottom;
          petX = clampPromenadeX(petX, width);
        }
        if (pose === 'dangle') {
          pose = lastRestPose;
          anim = 'none';
        }
      }
    }
    if (nextFocus === 'muted' || nextFocus === 'hidden') {
      dismissSpeechBubble(true);
      overdueLeaving = false;
      overdueVisible = false;
    }
    if (nextFocus === 'hidden') {
      clearAllTimers();
      clearPetInstanceActive(instanceId);
      showHearts = false;
      showSnackCrumbs = false;
      showPatPuff = false;
      zzzVisible = false;
      zzzLeaving = false;
      mischiefActive = false;
    }
  }

  function showSpeechBubble(text: string, durationMs = 3400): void {
    if (isMutedFocus || isHiddenFocus) return;
    bubbleTimer = cancelTimer(bubbleTimer);
    bubbleLeaveTimer = cancelTimer(bubbleLeaveTimer);
    bubbleLeaving = false;
    if (bubbleText !== text) {
      bubbleKey += 1;
    }
    bubbleText = text;
    bubbleTimer = scheduleTimer(() => {
      bubbleTimer = null;
      dismissSpeechBubble(false);
    }, durationMs);
  }

  function triggerHearts(): void {
    heartTimer = cancelTimer(heartTimer);
    showHearts = true;
    heartsKey += 1;
    heartTimer = scheduleTimer(() => {
      heartTimer = null;
      showHearts = false;
    }, 1050);
  }

  function buildRestPoseContext(): RestPoseContext {
    const now = Date.now();
    const recentInteraction =
      lastExplicitInteractionAt > 0 && now - lastExplicitInteractionAt < RECENT_INTERACTION_WINDOW_MS;
    return {
      profile: habitProfile,
      timeBand: getHabitTimeBand(),
      recentInteraction,
      recentReturn: pendingReturnGreeting,
      allowLie: context !== 'compose' && context !== 'empty'
    };
  }

  function markExplicitInteraction(): void {
    lastExplicitInteractionAt = Date.now();
  }

  function canRotateRestPoseNow(): boolean {
    if (
      context === 'empty' ||
      context === 'compose' ||
      !interactive ||
      effectiveSleeping ||
      !species ||
      petAsleep ||
      menuOpen ||
      isShuttleDeparting ||
      isDragging ||
      isAirborne ||
      ballActive ||
      isBeingPetted ||
      mischiefActive ||
      anim !== 'none' ||
      bubbleText !== '' ||
      (overdueCount > 0 && context === 'drawer') ||
      pose === 'worried' ||
      pose === 'sleep' ||
      !isRestPose(pose)
    ) {
      return false;
    }
    return true;
  }

  function scheduleRestPoseRotation(forceAfterMove = false): void {
    restPoseTimer = cancelTimer(restPoseTimer);
    restPoseDeferred = false;

    if (
      context === 'empty' ||
      context === 'compose' ||
      !interactive ||
      effectiveSleeping ||
      !species ||
      petAsleep ||
      menuOpen ||
      isShuttleDeparting ||
      (overdueCount > 0 && context === 'drawer')
    ) {
      return;
    }

    const curRest: RestPose = isRestPose(pose) ? pose : lastRestPose;
    const afterMove = forceAfterMove || pendingSitAfterMove;
    const dwellMs = pickRestDwellMs(curRest, buildRestPoseContext(), afterMove);

    // If already lying down in drawer and sleep is about to arrive, stay cozy until sleepTimer takes over.
    if (context === 'drawer' && curRest === 'lie' && !afterMove) {
      const sleepThreshold = resolveIdleSleepDelayMs(petRoutineEnabled);
      const remainingToSleep = sleepThreshold - (Date.now() - lastActivityAt);
      if (remainingToSleep <= dwellMs + 10_000) {
        return;
      }
    }

    restPoseTimer = scheduleTimer(() => {
      restPoseTimer = null;
      handleRestPoseTimerFired();
    }, dwellMs);
  }

  function handleRestPoseTimerFired(): void {
    if (!canRotateRestPoseNow()) {
      restPoseDeferred = true;
      return;
    }

    if (
      context === 'drawer' &&
      pose === 'lie' &&
      bowlState === 'none' &&
      Date.now() - lastActivityAt >= resolveIdleSleepDelayMs(petRoutineEnabled)
    ) {
      enterSleepPose();
      return;
    }

    const curRest = pose as RestPose;
    const ctx = buildRestPoseContext();
    const nextPose = pickNextRestPose(curRest, ctx, pendingSitAfterMove);
    pendingSitAfterMove = false;
    pose = nextPose;
    lastRestPose = nextPose;
    scheduleRestPoseRotation(false);
  }

  function resumeDeferredRestRotation(): void {
    if (!canRotateRestPoseNow()) return;
    if (restPoseDeferred) {
      restPoseDeferred = false;
      handleRestPoseTimerFired();
    } else if (restPoseTimer === null) {
      scheduleRestPoseRotation(false);
    }
  }

  function readBrowserPreviewOverride(): {
    pose: PetPose;
    anim: PetAnim;
    facing?: 'left' | 'right';
    bowl?: PetBowlState;
    celebrate?: 'birthday' | 'adoption' | 'milestone';
    days?: number;
  } | null {
    if (isTauriRuntime() || typeof window === 'undefined') return null;
    try {
      const params = new URLSearchParams(window.location.search);
      const rawPose = params.get('petPose')?.trim().toLowerCase();
      const rawAnim = params.get('petAnim')?.trim().toLowerCase();
      const rawFacing = params.get('petFacing')?.trim().toLowerCase();
      const rawBowl = params.get('petBowl')?.trim().toLowerCase();
      const rawCelebrate = params.get('petCelebrate')?.trim().toLowerCase();
      const rawDays = Number(params.get('petDays') ?? '');
      if (!rawPose && !rawAnim && !rawBowl && !rawCelebrate) return null;
      const validPoses: readonly PetPose[] = [
        'sit',
        'stand',
        'lie',
        'walk',
        'sleep',
        'happy',
        'worried',
        'dangle',
        'climb',
        'fall',
        'petted'
      ];
      const bowl: PetBowlState | undefined =
        rawBowl === 'waiting' || rawBowl === 'eating' ? rawBowl : undefined;
      const celebrate =
        rawCelebrate === 'birthday' || rawCelebrate === 'adoption' || rawCelebrate === 'milestone'
          ? rawCelebrate
          : undefined;
      const fallbackPose: PetPose = celebrate || bowl === 'eating' ? 'happy' : 'sit';
      const nextPose: PetPose =
        rawPose && validPoses.includes(rawPose as PetPose) ? (rawPose as PetPose) : fallbackPose;
      const fallbackAnim: PetAnim = celebrate
        ? 'celebrate'
        : bowl === 'eating'
          ? species
            ? resolveFeedAnimForSpecies(species)
            : 'eat'
          : 'none';
      const nextAnim: PetAnim = rawAnim ? normalizePetAnim(rawAnim) : fallbackAnim;
      return {
        pose: nextPose,
        anim: nextAnim,
        facing: rawFacing === 'left' || rawFacing === 'right' ? rawFacing : undefined,
        bowl,
        celebrate,
        days: Number.isFinite(rawDays) && rawDays >= 1 ? Math.floor(rawDays) : undefined
      };
    } catch {
      return null;
    }
  }

  function settleToRestPose(kind: RestSettleKind = 'preserve'): void {
    anim = 'none';
    typingPace = 'normal';
    moveDurationMs = 0;
    lookingUp = false;
    showPatPuff = false;
    isBeingPetted = false;
    clickState.bigActionUntil = 0;
    clickState.smallLockUntil = 0;
    if (
      overdueCount > 0 &&
      interactive &&
      context === 'drawer' &&
      !shouldSuppressOverdueAfterReminder(lastReminderSignalAt, Date.now())
    ) {
      pose = 'worried';
      pendingSitAfterMove = false;
      restPoseTimer = cancelTimer(restPoseTimer);
      return;
    }
    if (context === 'compose' || context === 'empty') {
      pose = 'sit';
      lastRestPose = 'sit';
      pendingSitAfterMove = false;
      restPoseTimer = cancelTimer(restPoseTimer);
      return;
    }

    const ctx = buildRestPoseContext();
    let next: RestPose;
    if (kind === 'after-move') {
      next = 'stand';
      pendingSitAfterMove = true;
    } else if (kind === 'explicit-sit') {
      next = 'sit';
      pendingSitAfterMove = false;
    } else if (kind === 'enter-lie') {
      next = 'lie';
      pendingSitAfterMove = false;
    } else if (kind === 'natural') {
      const fromPose: RestPose | null = isRestPose(pose) ? pose : lastRestPose;
      next = pickNaturalRestPose(ctx, fromPose);
      pendingSitAfterMove = false;
    } else {
      next = lastRestPose;
    }

    pose = next;
    lastRestPose = next;
    if (kind !== 'preserve' || restPoseTimer === null) {
      scheduleRestPoseRotation(kind === 'after-move');
    } else if (restPoseDeferred && canRotateRestPoseNow()) {
      restPoseDeferred = false;
      scheduleRestPoseRotation(false);
    }
    if (pendingReminder && !isDragging && !isAirborne) {
      const queued = pendingReminder;
      pendingReminder = null;
      if (Date.now() <= queued.expiresAt) {
        scheduleTimer(() => {
          triggerReminderReaction(queued.count, queued.message, queued.isAdvance);
        }, 80);
      }
    }
  }

  function wakeIfAsleep(): void {
    if (petAsleep) {
      petAsleep = false;
      settleToRestPose('natural');
    }
  }

  function scheduleIdleCycle(): void {
    wanderTimer = cancelTimer(wanderTimer);
    habitTimer = cancelTimer(habitTimer);
    needyTimer = cancelTimer(needyTimer);
    sleepTimer = cancelTimer(sleepTimer);
    shuttleTimer = cancelTimer(shuttleTimer);

    if (
      context === 'empty' ||
      !interactive ||
      effectiveSleeping ||
      !species ||
      petAsleep ||
      menuOpen ||
      isShuttleDeparting
    ) {
      return;
    }

    // Species-specific finite idle habit cycle (drawer, sticky, compose; 0% idle CPU between wakes!)
    const habitDelay = Math.round(18_000 + Math.random() * 18_000);
    habitTimer = scheduleTimer(() => {
      habitTimer = null;
      runInWindowSpeciesHabit();
    }, habitDelay);

    // Autonomous cross-window shuttle when multiple ZMemo windows are visible (0% idle CPU)
    if (onshuttle && otherShuttleTargets.length > 0) {
      const shuttleDelay = Math.round(
        AUTONOMOUS_SHUTTLE_MIN_MS + Math.random() * AUTONOMOUS_SHUTTLE_RANGE_MS
      );
      shuttleTimer = scheduleTimer(() => {
        shuttleTimer = null;
        if (
          effectiveSleeping ||
          menuOpen ||
          isDragging ||
          isAirborne ||
          ballActive ||
          petAsleep ||
          otherShuttleTargets.length === 0
        ) {
          return;
        }
        const nextTarget =
          otherShuttleTargets[Math.floor(Math.random() * otherShuttleTargets.length)];
        triggerShuttleDeparture(nextTarget.label, nextTarget.title, 'autonomy');
      }, shuttleDelay);
    }

    if (context !== 'drawer') {
      if (restPoseTimer === null && canRotateRestPoseNow()) {
        scheduleRestPoseRotation(false);
      }
      const elapsed = Date.now() - lastActivityAt;
      const remainingToSleep = Math.max(1000, STICKY_COMPOSE_IDLE_SLEEP_MS - elapsed);
      sleepTimer = scheduleTimer(() => {
        sleepTimer = null;
        if (bowlState === 'none') {
          enterSleepPose();
        }
      }, remainingToSleep);
      return;
    }

    if (restPoseTimer === null && canRotateRestPoseNow()) {
      scheduleRestPoseRotation(false);
    }

    const elapsed = Date.now() - lastActivityAt;
    const sleepThreshold = resolveIdleSleepDelayMs(petRoutineEnabled);
    const remainingToNeedy = IDLE_NEEDY_MS - elapsed;
    if (remainingToNeedy > 4000 && remainingToNeedy < sleepThreshold - 8000) {
      needyTimer = scheduleTimer(() => {
        needyTimer = null;
        if (
          effectiveSleeping ||
          petAsleep ||
          menuOpen ||
          isDragging ||
          isAirborne ||
          ballActive ||
          bowlState !== 'none' ||
          overdueCount > 0
        ) {
          return;
        }
        pose = 'worried';
        anim = 'pout';
        const picked = pickRandomLine(NEEDY_LINES, lastNeedyLineIdx);
        lastNeedyLineIdx = picked.index;
        showSpeechBubble(picked.text, 4000);
        actionTimer = cancelTimer(actionTimer);
        actionTimer = scheduleTimer(() => {
          actionTimer = null;
          if (!petAsleep) settleToRestPose();
        }, 1800);
      }, remainingToNeedy);
    }

    const remainingToSleep = Math.max(1000, sleepThreshold - elapsed);

    sleepTimer = scheduleTimer(() => {
      sleepTimer = null;
      if (bowlState === 'none') {
        enterSleepPose();
      }
    }, remainingToSleep);

    const wanderDelay = Math.round(IDLE_WANDER_MIN_MS + Math.random() * IDLE_WANDER_RANGE_MS);
    if (wanderDelay + 3500 < remainingToSleep) {
      wanderTimer = scheduleTimer(() => {
        wanderTimer = null;
        startIdleWander();
      }, wanderDelay);
    }
  }

  function runInWindowSpeciesHabit(): void {
    if (
      context === 'empty' ||
      !interactive ||
      effectiveSleeping ||
      petAsleep ||
      menuOpen ||
      isDragging ||
      isAirborne ||
      ballActive ||
      isBeingPetted ||
      mischiefActive ||
      bowlState !== 'none' ||
      anim !== 'none' ||
      overdueCount > 0
    ) {
      return;
    }

    const now = Date.now();
    const userTyping = now - lastTypingAt < 8000;
    const picked = selectInWindowHabit(
      {
        profile: habitProfile,
        context,
        idleMs: Math.max(0, now - lastActivityAt),
        affection,
        timeBand: getHabitTimeBand(),
        mischiefEnabled: petMischiefEnabled,
        userTyping,
        recentReturn: pendingReturnGreeting
      },
      now,
      habitCooldowns,
      lastHabitId
    );

    if (!picked) {
      // Quietly schedule next species check if still awake
      if (!effectiveSleeping && interactive && !petAsleep) {
        habitTimer = cancelTimer(habitTimer);
        habitTimer = scheduleTimer(() => {
          habitTimer = null;
          runInWindowSpeciesHabit();
        }, 26_000);
      }
      return;
    }

    habitCooldowns.set(picked.id, now);
    lastHabitId = picked.id;
    if (picked.requiresRecentReturn) {
      pendingReturnGreeting = false;
    }

    const line =
      picked.lines.length > 0
        ? picked.lines[Math.floor(Math.random() * picked.lines.length)]
        : '';

    if (picked.effect === 'toss-ball' && isStageContext) {
      if (line) showSpeechBubble(line, 2600);
      tossWoolBall();
      return;
    }

    if (picked.effect === 'nap') {
      pose = pose === 'lie' ? 'lie' : 'sit';
      anim = 'yawn';
      if (line) showSpeechBubble(line, 2800);
      actionTimer = cancelTimer(actionTimer);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        enterSleepPose();
      }, 2150);
      return;
    }

    // Small in-place habit (`tilt`) keeps the current rest pose (`stand`/`sit`/`lie`)
    pose = picked.anim === 'tilt' && isRestPose(pose) ? pose : picked.pose;
    anim = picked.anim;
    if (isBigActionAnim(picked.anim)) {
      clickState.bigActionUntil = Date.now() + picked.durationMs;
    }
    if (line) showSpeechBubble(line, Math.max(2400, picked.durationMs + 800));
    const habitSettleKind: RestSettleKind =
      (picked.anim === 'loaf' || picked.anim === 'wait-lie') && context !== 'compose'
        ? 'enter-lie'
        : 'preserve';
    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      if (!petAsleep) {
        settleToRestPose(habitSettleKind);
        if (!effectiveSleeping && interactive) {
          habitTimer = cancelTimer(habitTimer);
          habitTimer = scheduleTimer(() => {
            habitTimer = null;
            runInWindowSpeciesHabit();
          }, Math.round(22_000 + Math.random() * 18_000));
        }
      }
    }, picked.durationMs);
  }

  const INWINDOW_FOCUS_OPTIONS: ReadonlyArray<{
    id: PetFocusMode;
    icon: string;
    label: string;
    title: string;
  }> = [
    { id: 'normal', icon: '🔔', label: '正常', title: '正常陪伴，显示气泡并可互动' },
    { id: 'muted', icon: '🔇', label: '静音', title: '暂停对话气泡，安静陪伴' },
    { id: 'ghost', icon: '👻', label: '穿透', title: '半透明点击穿透（托盘可恢复）' },
    { id: 'hidden', icon: '🙈', label: '隐藏', title: '隐藏宠物（托盘可唤回）' }
  ];

  async function selectInWindowPetSize(nextSize: PetSize): Promise<void> {
    if (nextSize === petSize) return;
    petSize = nextSize;
    try {
      await updateSettings({ petSize: nextSize });
    } catch {
      // Ignore transient errors in preview mode
    }
  }

  async function selectInWindowFocusMode(nextMode: PetFocusMode): Promise<void> {
    if (nextMode === 'ghost' || nextMode === 'hidden') {
      menuOpen = false;
    }
    if (nextMode === petFocusMode) return;
    try {
      const updated = await petSetFocusMode(nextMode);
      const next = updated.petFocusMode ?? nextMode;
      petFocusMode = next === 'ghost' || next === 'hidden' || next === 'muted' ? next : 'normal';
    } catch {
      // Ignore transient errors in preview mode
    }
  }

  function clearLocalOpacityPreview(): void {
    const shouldClear = localOpacityPreviewActive || (prevMenuOpen && previewPetOpacity !== null);
    localOpacityPreviewActive = false;
    if (shouldClear) {
      previewPetOpacity = null;
      void emitPetOpacityPreview({}).catch(() => {});
    }
  }

  function handleInWindowOpacityInput(event: Event): void {
    const target = event.currentTarget as HTMLInputElement;
    const nextOpacity = normalizePetOpacity(Number(target.value), DEFAULT_PET_OPACITY);
    localOpacityPreviewActive = true;
    previewPetOpacity = nextOpacity;
    void emitPetOpacityPreview({ petOpacity: nextOpacity }).catch(() => {});
  }

  async function handleInWindowOpacityCommit(event: Event): Promise<void> {
    const target = event.currentTarget as HTMLInputElement;
    const nextOpacity = normalizePetOpacity(Number(target.value), DEFAULT_PET_OPACITY);
    const prevOpacity = petOpacity;
    petOpacity = nextOpacity;
    try {
      await updateSettings({ petOpacity: nextOpacity });
    } catch {
      petOpacity = prevOpacity;
    } finally {
      localOpacityPreviewActive = false;
      previewPetOpacity = null;
      void emitPetOpacityPreview({}).catch(() => {});
    }
  }

  async function switchToDesktopMode(): Promise<void> {
    menuOpen = false;
    try {
      await updateSettings({ petMode: 'desktop' });
    } catch {
      // Ignore transient errors in preview mode
    }
  }

  function openPetHub(): void {
    menuOpen = false;
    void petOpenHub('status').catch(() => {
      // Ignore transient errors in preview mode
    });
  }

  async function handleCompletePomodoroNoteFromMenu(): Promise<void> {
    menuOpen = false;
    if (effectiveSleeping || !petRpgEnabled) return;
    try {
      const updated = await petCompletePomodoroNote();
      rpgState = updated;
      if (Number.isFinite(updated.bond)) {
        affection = Math.max(0, Math.min(100, Math.round(updated.bond)));
      }
      triggerHearts();
      triggerSnackBurst();
      showSpeechBubble('🎉 已顺手把番茄待办打勾完成！', 3400);
    } catch {
      void petOpenHub('status').catch(() => {});
    }
  }

  async function handleMysteryBoxClick(event: MouseEvent): Promise<void> {
    event.stopPropagation();
    if (openingMysteryBox || effectiveSleeping || isGhostFocus || isHiddenFocus || !petRpgEnabled) {
      return;
    }
    openingMysteryBox = true;
    try {
      const reward = await petOpenMysteryBox();
      rpgState = reward.state;
      markExplicitInteraction();
      if (context === 'drawer') {
        markUserActivity();
      } else {
        wakeIfAsleep();
      }
      triggerSnackBurst();
      triggerHearts();
      showSpeechBubble(`🎁 开启盲盒：${reward.rewardLabel}！`, 4200);
    } catch {
      // Ignore transient mystery box errors
    } finally {
      openingMysteryBox = false;
    }
  }

  function handleActorDragOver(event: DragEvent): void {
    if (!interactive || effectiveSleeping || isGhostFocus || isHiddenFocus) return;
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
    if (!interactive || effectiveSleeping || isGhostFocus || isHiddenFocus) return;
    const rawText = event.dataTransfer?.getData('text/plain') ?? '';
    const trimmed = rawText.trim();
    if (!trimmed) return;
    try {
      await petQuickNoteFromDrop(trimmed);
      markExplicitInteraction();
      if (context === 'drawer') {
        markUserActivity();
      } else {
        wakeIfAsleep();
      }
      actionTimer = cancelTimer(actionTimer);
      typingTimer = cancelTimer(typingTimer);
      pose = 'happy';
      anim = 'hop';
      triggerHearts();
      triggerSnackBurst();
      showSpeechBubble('记好啦！已存进备忘录～', 3600);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose('natural');
      }, 1050);
    } catch {
      // Ignore transient quick-note errors
    }
  }

  function triggerShuttleDeparture(
    targetLabel: string | null,
    targetTitle: string | null,
    reason: string
  ): void {
    if (!onshuttle || isShuttleDeparting) return;
    menuOpen = false;
    clearMealBowl();
    isShuttleDeparting = true;
    stopPhysicsLoops();
    actionTimer = cancelTimer(actionTimer);
    stepTimer = cancelTimer(stepTimer);
    shuttleDepartTimer = cancelTimer(shuttleDepartTimer);
    pose = 'happy';
    anim = 'wave';
    showPatPuff = true;
    showSpeechBubble(
      targetTitle ? `我去「${targetTitle}」串门啦～ ✨` : '我去其他窗口逛逛～ ✨',
      900
    );
    shuttleDepartTimer = scheduleTimer(() => {
      shuttleDepartTimer = null;
      showPatPuff = false;
      isShuttleDeparting = false;
      onshuttle(targetLabel, reason);
    }, 320);
  }

  function buildArrivalGreeting(
    fromKind: InWindowPetTargetKind | null,
    reason: string
  ): string {
    if (reason === 'summon') return '叫我啦？咻～闪现到位！💖';
    if (reason === 'note-added') return '听到你记新事啦，跑来点赞 ✨';
    if (reason === 'note-completed') return '划掉一条！跑来给你鼓掌 👏';
    if (reason === 'evacuate') {
      if (fromKind === 'drawer') return '抽屉收起啦，我躲来这里陪你～';
      return '那边收起啦，我跳回这边陪你！';
    }
    if (fromKind === 'compose') return '从速记栏跳过来串门啦～ ✨';
    if (fromKind === 'drawer') return '从主列表溜过来陪你啦～ ✨';
    if (fromKind === 'note' || fromKind === 'list' || fromKind === 'group') {
      return '从便签溜回来啦，想我没？✨';
    }
    return '咻～我来这里陪你啦 ✨';
  }

  function playShuttleArrival(
    fromKind: InWindowPetTargetKind | null,
    reason: string
  ): void {
    if (context === 'empty') return;
    petAsleep = false;
    isShuttleDeparting = false;
    showPatPuff = false;
    isShuttleArriving = true;
    shuttleArriveTimer = cancelTimer(shuttleArriveTimer);
    shuttleArriveTimer = scheduleTimer(() => {
      shuttleArriveTimer = null;
      isShuttleArriving = false;
    }, 380);
    lastActivityAt = Date.now();
    if (isStageContext && stageEl) {
      const { width, floorBottom } = measurePromenade();
      petBottom = floorBottom;
      petX = clampPromenadeX(
        context === 'drawer' ? width - petWidth - 52 : width - petWidth - 10,
        width
      );
    }
    pose = 'happy';
    anim = 'land';
    triggerHearts();
    showSpeechBubble(buildArrivalGreeting(fromKind, reason), 3000);
    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose('natural');
      scheduleIdleCycle();
    }, 820);
  }

  function enterSleepPose(): void {
    if (context === 'empty' || !interactive || effectiveSleeping || !species) return;
    clearAllTimers();
    clearMealBowl();

    if (isStageContext) {
      const { width, floorBottom } = measurePromenade();
      petBottom = floorBottom;
      petX = clampPromenadeX(petX, width);
    }
    mischiefActive = false;
    isDragging = false;
    isBeingPetted = false;
    clearLivePetting();
    menuOpen = false;

    petAsleep = true;
    pose = 'sleep';
    anim = 'none';
    moveDurationMs = 0;
    eyeX = 0;
    eyeY = 0;
    lookingUp = false;
    showPatPuff = false;
    bubbleText = '';
  }

  function feedSnack(): void {
    if (!interactive || effectiveSleeping || !species) return;
    menuOpen = false;
    markExplicitInteraction();
    markUserActivity();
    addAffection(4);
    actionTimer = cancelTimer(actionTimer);
    typingTimer = cancelTimer(typingTimer);

    const wasWaiting = bowlState === 'waiting' && petRoutineEnabled;
    const slotToConsume = wasWaiting ? activeMealSlot : null;
    const feedAnim = resolveFeedAnimForSpecies(species);
    const dur = Math.max(2200, resolveAnimDurationMs(feedAnim, species));

    clickState.bigActionUntil = Date.now() + dur;
    pose = 'happy';
    anim = feedAnim;
    if (wasWaiting) {
      mealExpireTimer = cancelTimer(mealExpireTimer);
      mealExpiresAtMs = null;
      bowlState = 'eating';
    } else {
      clearMealBowl();
    }
    triggerSnackBurst();
    triggerHearts();

    const pool = MEAL_EAT_LINES[species] ?? (species === 'xiaoman' ? XIAOMAN_FEED_LINES : FEED_LINES);
    const fallbackPicked = pickRandomLine(pool, lastFeedLineIdx);
    lastFeedLineIdx = fallbackPicked.index;
    showSpeechBubble(`${fallbackPicked.text} (+4 💖)`, 3400);

    void consumePetMealFeed(species, slotToConsume)
      .then((res) => {
        if (!effectiveSleeping && res.line) {
          showSpeechBubble(`${res.line} (+4 💖)`, 3400);
        }
      })
      .catch(() => {});

    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      clearMealBowl();
      settleToRestPose('natural');
    }, dur);
  }

  function doTummyRoll(): void {
    if (!interactive || effectiveSleeping || !species) return;
    menuOpen = false;
    markExplicitInteraction();
    markUserActivity();
    addAffection(2);
    actionTimer = cancelTimer(actionTimer);
    typingTimer = cancelTimer(typingTimer);
    if (!isRollAllowedForSpecies(species)) {
      const actionAnim: PetAnim = context === 'compose' ? 'pat' : 'stretch';
      const dur = resolveAnimDurationMs(actionAnim, species ?? 'xiaoman');
      clickState.bigActionUntil = Date.now() + dur;
      pose = context === 'compose' ? 'sit' : 'stand';
      anim = actionAnim;
      triggerHearts();
      showSpeechBubble(
        context === 'compose' ? '眯眼蹭蹭你～今天也要顺利呀 💖' : '唔——拉个长长的猫猫懒腰～ ✨',
        2800
      );
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose(context === 'compose' ? 'preserve' : 'natural');
      }, dur);
      return;
    }
    const dur = resolveAnimDurationMs('roll', species ?? 'cat');
    clickState.bigActionUntil = Date.now() + dur;
    pose = 'happy';
    anim = 'roll';
    triggerHearts();
    showSpeechBubble('打个滚卖个萌～给你加满元气 ✨', 2800);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose('natural');
    }, dur);
  }

  function sayEncouragement(): void {
    if (!interactive || effectiveSleeping) return;
    menuOpen = false;
    markExplicitInteraction();
    markUserActivity();
    addAffection(1);
    actionTimer = cancelTimer(actionTimer);
    typingTimer = cancelTimer(typingTimer);
    const activeSpecies = species ?? 'puppy';
    const dur = resolveAnimDurationMs('wave', activeSpecies);
    clickState.bigActionUntil = Date.now() + dur;
    pose = context === 'compose' ? 'sit' : 'stand';
    anim = 'wave';

    let lastPostcardTitle: string | null = null;
    if (rpgState && Array.isArray(rpgState.postcards) && rpgState.postcards.length > 0) {
      let newest = rpgState.postcards[0];
      for (const card of rpgState.postcards) {
        if ((card.createdAtMs || 0) > (newest.createdAtMs || 0)) {
          newest = card;
        }
      }
      lastPostcardTitle = newest?.title ?? null;
    }

    let line = '';
    try {
      line = getDialogueProvider().speak({
        species: activeSpecies,
        hunger: rpgState?.hunger ?? 75,
        moodScore: rpgState?.moodScore ?? 75,
        energized: rpgState?.energized ?? false,
        energy: rpgState?.energy ?? 75,
        level: rpgState?.level ?? 1,
        bond: rpgState?.bond ?? affection,
        companionDays,
        lastPostcardTitle,
        activeHookSummary: null,
        pomodoroActive: Boolean(rpgState?.pomodoro?.active),
        hourOfDay: new Date().getHours(),
        pendingTodoCount: todoStats.active
      });
    } catch {
      const picked = pickRandomLine(
        activeSpecies === 'xiaoman' ? XIAOMAN_WARM_LINES : WARM_LINES,
        lastWarmLineIdx
      );
      lastWarmLineIdx = picked.index;
      line = picked.text;
    }

    if (!line.trim()) {
      const picked = pickRandomLine(
        activeSpecies === 'xiaoman' ? XIAOMAN_WARM_LINES : WARM_LINES,
        lastWarmLineIdx
      );
      lastWarmLineIdx = picked.index;
      line = picked.text;
    }

    if (petRpgEnabled && !rpgState) {
      void getPetRpgState()
        .then((next) => {
          rpgState = next;
        })
        .catch(() => {});
    }

    showSpeechBubble(line, 3800);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose('preserve');
    }, dur);
  }

  function toggleManualNap(): void {
    menuOpen = false;
    if (petAsleep) {
      markExplicitInteraction();
      markUserActivity();
      pose = 'sit';
      anim = 'yawn';
      showSpeechBubble('伸个懒腰～睡醒继续陪你！☀️', 2600);
      actionTimer = cancelTimer(actionTimer);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose('natural');
      }, 2150);
    } else {
      enterSleepPose();
    }
  }

  function handleActorContextMenu(event: MouseEvent): void {
    if (!interactive || docHidden || context === 'empty' || isGhostFocus || isHiddenFocus) return;
    event.preventDefault();
    event.stopPropagation();
    dblClickBallTimer = cancelTimer(dblClickBallTimer);
    const nextOpen = !menuOpen;
    menuOpen = nextOpen;
    if (nextOpen && petRpgEnabled && !rpgState) {
      void getPetRpgState()
        .then((next) => {
          rpgState = next;
        })
        .catch(() => {});
    }
  }

  function walkToX(targetRawX: number, speedPxPerSec = 78, onArrived?: () => void): void {
    const { width, floorBottom } = measurePromenade();
    const targetX = clampPromenadeX(targetRawX, width);
    const dist = Math.abs(targetX - petX);
    if (dist < 4) {
      petBottom = floorBottom;
      onArrived?.();
      return;
    }
    const duration = prefersReducedMotion()
      ? 0
      : Math.max(320, Math.min(2600, Math.round((dist / speedPxPerSec) * 1000)));
    facing = targetX >= petX ? 'right' : 'left';
    petBottom = floorBottom;
    walkCycles = Math.max(2, Math.min(9, Math.ceil(duration / 310)));
    moveSpeedPx = duration > 0 ? Math.round((dist / duration) * 1000) : 0;
    pose = 'walk';
    anim = 'walk';
    moveDurationMs = duration;
    petX = targetX;

    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      moveSpeedPx = 0;
      if (onArrived) {
        onArrived();
      } else {
        settleToRestPose('after-move');
      }
    }, Math.max(50, duration + 35));
  }

  function triggerManualStroll(): void {
    menuOpen = false;
    if (!interactive || effectiveSleeping || !isStageContext) return;
    clearMealBowl();
    markExplicitInteraction();
    markUserActivity();
    stopPhysicsLoops();
    const { width } = measurePromenade();
    const minX = skinId === 'pixel-pet' ? 16 : 14;
    const maxX = Math.max(minX + 10, width - petWidth - (skinId === 'pixel-pet' ? 16 : 14));
    const targetX = petX > (minX + maxX) / 2 ? minX + 12 : maxX - 12;
    walkToX(targetX, 92, () => {
      settleToRestPose('after-move');
      scheduleIdleCycle();
    });
  }

  function startIdleWander(): void {
    if (
      context !== 'drawer' ||
      !interactive ||
      effectiveSleeping ||
      petAsleep ||
      mischiefActive ||
      isDragging ||
      isAirborne ||
      ballActive ||
      isBeingPetted ||
      bowlState !== 'none' ||
      anim !== 'none' ||
      overdueCount > 0
    ) {
      return;
    }

    const { width } = measurePromenade();
    const minX = skinId === 'pixel-pet' ? 16 : 14;
    const maxX = Math.max(minX + 10, width - petWidth - (skinId === 'pixel-pet' ? 16 : 14));
    let targetX = minX + Math.random() * (maxX - minX);
    if (Math.abs(targetX - petX) < 42) {
      targetX = petX > (minX + maxX) / 2 ? minX + 18 : maxX - 18;
    }

    walkToX(targetX, 72, () => {
      settleToRestPose('after-move');
      const remainingToSleep =
        resolveIdleSleepDelayMs(petRoutineEnabled) - (Date.now() - lastActivityAt);
      if (!effectiveSleeping && interactive && !petAsleep && remainingToSleep > 50_000) {
        const nextDelay = Math.round(IDLE_WANDER_MIN_MS + Math.random() * IDLE_WANDER_RANGE_MS);
        if (nextDelay + 3500 < remainingToSleep) {
          wanderTimer = cancelTimer(wanderTimer);
          wanderTimer = scheduleTimer(() => {
            wanderTimer = null;
            startIdleWander();
          }, nextDelay);
        }
      }
    });
  }

  function markUserActivity(): void {
    lastActivityAt = Date.now();
    wakeIfAsleep();
    scheduleIdleCycle();
  }

  function runDrawerOpenedWalkIn(): void {
    const { width, floorBottom } = measurePromenade();
    const side = getDockSide();
    // Always start cleanly inside visible viewport bounds so interrupted timers can never strand the pet off-screen!
    const startX =
      side === 'right'
        ? clampPromenadeX(width - petWidth - 10, width)
        : clampPromenadeX(10, width);
    const restX =
      side === 'right'
        ? clampPromenadeX(width - petWidth - 52, width)
        : clampPromenadeX(48, width);

    stopPhysicsLoops();
    clearMealBowl();
    actionTimer = cancelTimer(actionTimer);
    stepTimer = cancelTimer(stepTimer);
    mischiefTimer = cancelTimer(mischiefTimer);
    mischiefActive = false;
    isDragging = false;
    isBeingPetted = false;
    showPatPuff = false;
    petAsleep = false;
    petBottom = floorBottom;
    facing = side === 'right' ? 'left' : 'right';

    if (prefersReducedMotion()) {
      moveDurationMs = 0;
      petX = restX;
      settleToRestPose('after-move');
      maybeLateNightYawn();
      return;
    }

    moveDurationMs = 0;
    petX = startX;
    walkCycles = 4;
    moveSpeedPx = Math.round((Math.abs(restX - startX) / 760) * 1000);
    pose = 'walk';
    anim = 'walk';

    stepTimer = scheduleTimer(() => {
      stepTimer = null;
      moveDurationMs = 760;
      petX = restX;

      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        moveSpeedPx = 0;
        settleToRestPose('after-move');
        maybeLateNightYawn();
      }, 790);
    }, 30);
  }

  function maybeLateNightYawn(): void {
    if (yawnedThisOpen || !interactive || effectiveSleeping) return;
    if (!isLateNight()) return;
    yawnedThisOpen = true;
    pose = pose === 'lie' ? 'lie' : 'sit';
    anim = 'yawn';
    showSpeechBubble(LATE_NIGHT_LINE, 3800);
    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose('preserve');
    }, 2150);
  }

  function triggerTypingReaction(): void {
    if (
      !interactive ||
      effectiveSleeping ||
      isDragging ||
      isAirborne ||
      ballActive ||
      isBeingPetted ||
      anim === 'celebrate' ||
      anim === 'hop'
    ) {
      return;
    }
    const now = Date.now();
    lastTypingAt = now;
    typingStamps = typingStamps.filter((t) => now - t <= 1200);
    typingStamps.push(now);
    typingPace = typingStamps.length >= 4 ? 'fast' : 'normal';
    markUserActivity();
    pose = 'sit';
    anim = 'type';
    typingTimer = cancelTimer(typingTimer);
    typingTimer = scheduleTimer(() => {
      typingTimer = null;
      if (anim === 'type') {
        settleToRestPose('preserve');
      }
    }, 460);
  }

  function triggerNoteAddedReaction(): void {
    if (!interactive || effectiveSleeping || isDragging || isAirborne) return;
    wakeIfAsleep();
    typingTimer = cancelTimer(typingTimer);
    actionTimer = cancelTimer(actionTimer);
    if (context === 'compose') {
      pose = 'happy';
      anim = 'hop';
      triggerHearts();
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
      }, 1050);
      return;
    }
    pose = isRestPose(pose) ? pose : 'stand';
    anim = 'perk';
    lookingUp = true;
    eyeX = 0;
    eyeY = -1.9;
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      lookingUp = false;
      eyeX = 0;
      eyeY = 0;
      settleToRestPose('preserve');
    }, 1500);
  }

  function triggerNoteCompletedReaction(): void {
    if (effectiveSleeping) return;
    triggerHearts();
    if (!interactive || isDragging || isAirborne) return;

    markExplicitInteraction();
    wakeIfAsleep();
    typingTimer = cancelTimer(typingTimer);
    mischiefTimer = cancelTimer(mischiefTimer);
    mischiefActive = false;
    showPatPuff = false;
    actionTimer = cancelTimer(actionTimer);
    pose = 'happy';
    anim = 'hop';
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose('natural');
    }, 1050);
  }

  function triggerAllDoneCelebration(): void {
    if (effectiveSleeping) return;
    overdueCount = 0;
    triggerHearts();
    if (!interactive || isDragging || isAirborne) return;

    markExplicitInteraction();
    wakeIfAsleep();
    typingTimer = cancelTimer(typingTimer);
    mischiefTimer = cancelTimer(mischiefTimer);
    stepTimer = cancelTimer(stepTimer);
    mischiefActive = false;
    showPatPuff = false;

    actionTimer = cancelTimer(actionTimer);
    pose = 'happy';
    anim = 'celebrate';
    const picked = pickRandomLine(ALL_DONE_LINES, lastAllDoneLineIdx);
    lastAllDoneLineIdx = picked.index;
    showSpeechBubble(picked.text, 3800);

    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose('natural');
    }, 1150);
  }

  // Grounded promenade trot + upward glance/paw wave (always respects gravity & petMischiefEnabled!)
  function triggerRowHoverMischief(_top: number, left: number, _height: number): void {
    if (
      context !== 'drawer' ||
      !interactive ||
      !petMischiefEnabled ||
      effectiveSleeping ||
      Date.now() - lastTypingAt < 8000 ||
      mischiefActive ||
      isDragging ||
      isAirborne ||
      ballActive ||
      isBeingPetted ||
      bowlState !== 'none' ||
      anim !== 'none'
    ) {
      return;
    }

    const now = Date.now();
    if (now - lastMischiefAt < MISCHIEF_COOLDOWN_MS) return;
    if (Math.random() >= MISCHIEF_CHANCE) return;

    lastMischiefAt = now;
    wakeIfAsleep();

    const { width } = measurePromenade();
    const targetX = clampPromenadeX(left + 8, width);

    mischiefActive = true;
    showPatPuff = false;
    mischiefTimer = cancelTimer(mischiefTimer);

    walkToX(targetX, 115, () => {
      pose = 'stand';
      anim = 'pat';
      lookingUp = true;
      eyeX = 0;
      eyeY = -1.9;
      showPatPuff = true;

      mischiefTimer = scheduleTimer(() => {
        mischiefTimer = null;
        showPatPuff = false;
        mischiefActive = false;
        lookingUp = false;
        eyeX = 0;
        eyeY = 0;
        settleToRestPose('after-move');
      }, 1500);
    });
  }

  function handleOverdueEvent(count: number): void {
    const nextCount = Math.max(0, count);
    const prevCount = overdueCount;
    overdueCount = nextCount;
    if (context !== 'drawer') return;

    if (nextCount === 0) {
      if (pose === 'worried') {
        if (anim === 'worried-shake') {
          actionTimer = cancelTimer(actionTimer);
        }
        settleToRestPose('preserve');
      }
      return;
    }

    if (!interactive || effectiveSleeping) return;
    if (shouldSuppressOverdueAfterReminder(lastReminderSignalAt, Date.now())) return;

    wakeIfAsleep();
    clearMealBowl();
    if (mischiefActive || isDragging || isAirborne || ballActive || anim === 'walk' || anim === 'run') return;
    if (prevCount === 0 || pose !== 'worried') {
      actionTimer = cancelTimer(actionTimer);
      restPoseTimer = cancelTimer(restPoseTimer);
      pose = 'worried';
      anim = 'worried-shake';
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        anim = 'none';
        if (overdueCount > 0 && !petAsleep) {
          pose = 'worried';
        }
      }, 1250);
    }
  }

  function triggerReminderReaction(
    count: number,
    customMessage?: string,
    isAdvance = false
  ): void {
    if (!species || context === 'empty' || !interactive || effectiveSleeping) return;
    const now = Date.now();
    if (!isAdvance) {
      lastReminderSignalAt = now;
    }
    if (isDragging || isAirborne) {
      pendingReminder = {
        count,
        message: customMessage,
        isAdvance,
        expiresAt: now + 25_000
      };
      return;
    }

    pendingReminder = null;
    ballActive = false;
    isBeingPetted = false;
    clickState.bigActionUntil = 0;
    clearMealBowl();
    wakeIfAsleep();
    actionTimer = cancelTimer(actionTimer);
    restPoseTimer = cancelTimer(restPoseTimer);
    stepTimer = cancelTimer(stepTimer);
    moveDurationMs = 0;

    pose = isAdvance ? 'stand' : 'happy';
    anim = isAdvance ? 'alert' : 'perk';
    const bubble = customMessage?.trim() || formatReminderBubble(count);
    showSpeechBubble(bubble, 6500);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      if (!petAsleep) {
        settleToRestPose('natural');
      }
    }, 2000);
  }

  function pickClickBubbleLine(isBig: boolean, actionAnim: PetAnim): string {
    if (isBig) {
      if (actionAnim === 'stretch') return '唔——拉个长长的懒腰～ ✨';
      if (actionAnim === 'lick-paw') return '舔舔小爪子，保持蓬松优雅～';
      if (actionAnim === 'roll') return '打个滚卖个萌～给你加满元气 ✨';
      if (actionAnim === 'chase-tail') return '转圈圈追尾巴——好开心！';
      if (actionAnim === 'pixel-beep') return 'BEEP♪ 收到指令！元气满格';
      if (actionAnim === 'pixel-scan') return '[SCAN] 今日专注能量扫描完成 ✓';
      if (actionAnim === 'wag') return '尾巴摇成小风扇啦！💖';
    }
    if (species === 'xiaoman') {
      const picked = pickRandomLine(XIAOMAN_WARM_LINES, lastWarmLineIdx);
      lastWarmLineIdx = picked.index;
      return picked.text;
    }
    if (habitProfile === 'puppy') {
      return '汪！叫我干嘛呀～';
    }
    if (habitProfile === 'pixel') {
      return 'BEEP♪ 随时待命！';
    }
    const picked = pickRandomLine(WARM_LINES, lastWarmLineIdx);
    lastWarmLineIdx = picked.index;
    return picked.text;
  }

  // Progressive non-PPT single-click flow:
  // Clicks 1..4 stay in current stand/sit/lie with small reactions (perk/tilt/pat/shy/nod);
  // Click 5 triggers one full non-interruptible big action, then returns cleanly to the prior rest pose.
  function runProgressiveSingleClick(): void {
    if (!interactive || effectiveSleeping || isDragging || isAirborne || !species) return;
    menuOpen = false;
    markExplicitInteraction();
    markUserActivity();

    const now = Date.now();
    if (isRestPose(pose)) {
      lastRestPose = pose;
    }

    const res = evaluateProgressiveClick(clickState, {
      now,
      profile: habitProfile,
      species,
      currentPose: pose,
      currentAnim: anim,
      lastRestPose,
      composeMode: context === 'compose'
    });

    addAffection(res.affectionDelta);
    if (res.shouldEmitHearts) {
      triggerHearts();
    }

    if (res.kind === 'busy-big') {
      if (res.shouldUpdateBubble) {
        showSpeechBubble(pickClickBubbleLine(false, res.anim), 2400);
      }
      return;
    }

    if (res.kind === 'throttled-small') {
      return;
    }

    actionTimer = cancelTimer(actionTimer);
    typingTimer = cancelTimer(typingTimer);
    pettedTimer = cancelTimer(pettedTimer);
    isBeingPetted = false;

    pose = res.pose;
    anim = res.anim;

    if (res.shouldUpdateBubble) {
      showSpeechBubble(
        pickClickBubbleLine(res.kind === 'big', res.anim),
        Math.max(2400, res.durationMs + 700)
      );
    }

    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose('preserve');
    }, res.durationMs);
  }

  // Double-click bouncing wool ball chase (vscode-pets style, 0% idle CPU after settle)
  function tossWoolBall(): void {
    if (!interactive || effectiveSleeping || isDragging || isAirborne) return;
    markExplicitInteraction();
    markUserActivity();

    if (!isStageContext || prefersReducedMotion()) {
      pose = 'happy';
      anim = 'celebrate';
      triggerHearts();
      actionTimer = cancelTimer(actionTimer);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose('natural');
      }, 1150);
      return;
    }

    stopPhysicsLoops();
    clearMealBowl();
    actionTimer = cancelTimer(actionTimer);
    stepTimer = cancelTimer(stepTimer);
    mischiefTimer = cancelTimer(mischiefTimer);
    typingTimer = cancelTimer(typingTimer);
    pettedTimer = cancelTimer(pettedTimer);
    mischiefActive = false;
    isBeingPetted = false;

    const { width, floorBottom } = measurePromenade();
    const minBallX = 12;
    const maxBallX = Math.max(minBallX + 40, width - 26);

    // Throw away from current pet corner so pet gets a lively full-width chase
    const throwRight = petX < width * 0.48;
    let bx = Math.max(minBallX, Math.min(maxBallX, petX + (throwRight ? petWidth - 4 : 4)));
    let by = floorBottom + 16;
    let bvx = (throwRight ? 1 : -1) * (225 + Math.random() * 90);
    let bvy = 250 + Math.random() * 75;
    let bRot = 0;

    ballActive = true;
    ballX = Math.round(bx);
    ballBottom = Math.round(by);
    ballRot = 0;

    let petPosX = petX;
    let batCount = 0;
    const maxBats = 2;
    let ballPatting = false;
    let smoothedSpeed = 0;
    let settledFrames = 0;
    let prevTs = performance.now();

    moveDurationMs = 0;
    pose = 'walk';
    anim = 'walk';
    walkCycles = 12;
    facing = throwRight ? 'right' : 'left';

    const tick = (ts: number): void => {
      if (effectiveSleeping || isDragging || !ballActive) {
        ballRaf = null;
        ballActive = false;
        return;
      }

      const dt = Math.min(0.036, Math.max(0.004, (ts - prevTs) / 1000));
      prevTs = ts;

      // Update yarn ball physics
      bvy -= 920 * dt;
      bx += bvx * dt;
      by += bvy * dt;

      if (bx < minBallX) {
        bx = minBallX;
        bvx = Math.abs(bvx) * 0.78;
      } else if (bx > maxBallX) {
        bx = maxBallX;
        bvx = -Math.abs(bvx) * 0.78;
      }

      if (by <= floorBottom + 2) {
        by = floorBottom + 2;
        if (Math.abs(bvy) > 55) {
          bvy = Math.abs(bvy) * 0.62;
          bvx *= 0.9;
        } else {
          bvy = 0;
          bvx *= Math.pow(0.28, dt);
        }
      }

      bRot += bvx * dt * 4.2;
      ballX = Math.round(bx);
      ballBottom = Math.round(by);
      ballRot = Math.round(bRot);

      // Pet chases ball to paw-reach (NEVER stepping on the ball or running when ball is at feet!)
      const petCenterX = petPosX + petWidth * 0.5;
      const ballCenterX = bx + 7;
      const dx = ballCenterX - petCenterX;
      const dist = Math.abs(dx);
      const pawReach = Math.round(petWidth * 0.44);
      const pawGap = dist - pawReach;
      const prevPosX = petPosX;
      if (dist > 4) {
        facing = dx >= 0 ? 'right' : 'left';
      }
      if (!ballPatting && pawGap > 10) {
        const stopX = clampPromenadeX(
          ballCenterX - Math.sign(dx) * pawReach - petWidth * 0.5,
          width
        );
        const runDx = stopX - petPosX;
        if (Math.abs(runDx) > 2) {
          const step = Math.sign(runDx) * Math.min(Math.abs(runDx), 188 * dt);
          petPosX = clampPromenadeX(petPosX + step, width);
          petX = Math.round(petPosX);
          petBottom = floorBottom;
        }
      } else if (batCount < maxBats && !ballPatting && pawGap <= 14 && by <= floorBottom + 24) {
        // Playful bat back across the promenade!
        batCount += 1;
        ballPatting = true;
        smoothedSpeed = 0;
        const batDir = bx > width * 0.5 ? -1 : 1;
        bvx = batDir * (195 + Math.random() * 55);
        bvy = 185;
        facing = batDir > 0 ? 'right' : 'left';
        pose = 'stand';
        anim = 'pat';
        showPatPuff = true;
        stepTimer = cancelTimer(stepTimer);
        stepTimer = scheduleTimer(() => {
          stepTimer = null;
          showPatPuff = false;
          ballPatting = false;
          if (ballActive) {
            pose = 'stand';
            anim = 'perk';
          }
        }, 300);
      }

      const instantSpeed = Math.abs(petPosX - prevPosX) / dt;
      smoothedSpeed = smoothedSpeed * 0.72 + instantSpeed * 0.28;
      moveSpeedPx = ballPatting ? 0 : Math.round(smoothedSpeed);
      if (!ballPatting && ballActive) {
        if (instantSpeed < 10 && pawGap <= 14) {
          // Ball is at paw reach (or bouncing high overhead) -> stand & watch, NEVER run in place!
          if (pose !== 'stand') pose = 'stand';
          if (anim !== 'perk') anim = 'perk';
        } else {
          const nextLocomotion = resolveLocomotionAnim(anim, smoothedSpeed);
          if (pose !== 'walk') pose = 'walk';
          if (anim !== nextLocomotion) anim = nextLocomotion;
        }
      }

      if (batCount >= maxBats && Math.abs(bvx) < 18 && by <= floorBottom + 3 && pawGap <= 20) {
        settledFrames += 1;
      } else {
        settledFrames = 0;
      }

      if (settledFrames > 14) {
        finishBallSmoothly();
        pose = 'happy';
        anim = 'hop';
        triggerHearts();
        actionTimer = cancelTimer(actionTimer);
        actionTimer = scheduleTimer(() => {
          actionTimer = null;
          settleToRestPose('after-move');
        }, 1050);
        return;
      }

      ballRaf = requestAnimationFrame(tick);
    };

    ballRaf = requestAnimationFrame(tick);
  }

  function runConfiguredDoubleClick(): void {
    const action = petDoubleClickAction;
    if (action === 'ball') {
      tossWoolBall();
      return;
    }
    if (action === 'hub') {
      void petOpenHub('status').catch(() => {});
      return;
    }
    if (action === 'pomodoro') {
      if (rpgState?.pomodoro?.active) {
        void petOpenHub('status').catch(() => {});
      } else {
        void petStartPomodoro(25)
          .then((next) => {
            rpgState = next;
            showSpeechBubble('🍅 25 分钟专注开始啦，我陪你～', 3200);
          })
          .catch(() => {});
      }
      return;
    }
    if (action === 'ghost') {
      const nextMode: PetFocusMode = petFocusMode === 'ghost' ? 'normal' : 'ghost';
      void petSetFocusMode(nextMode)
        .then((cfg) => {
          applyFocusMode(cfg.petFocusMode ?? nextMode);
          if (petFocusMode === 'normal') {
            showSpeechBubble('已恢复正常陪伴模式～', 2600);
          }
        })
        .catch(() => {});
    }
  }

  function handleActorClick(): void {
    if (!interactive || effectiveSleeping || isGhostFocus || isHiddenFocus || didDragThisPointer) {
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

    // 3rd+ rapid click cancels any pending double-click action so rapid clicking stays in combo
    if (dblClickBallTimer !== null) {
      dblClickBallTimer = cancelTimer(dblClickBallTimer);
      runProgressiveSingleClick();
      return;
    }

    // Deliberate double-click from calm state (not mid-big-action) arms the double-click action window
    const canDoubleClick =
      fastClickStreak === 2 &&
      now >= clickState.bigActionUntil &&
      (petDoubleClickAction === 'ball' ? isStageContext && !ballActive : true);
    if (canDoubleClick) {
      triggerHearts();
      dblClickBallTimer = scheduleTimer(() => {
        dblClickBallTimer = null;
        fastClickStreak = 0;
        runConfiguredDoubleClick();
      }, 170);
      return;
    }

    // Immediate <16ms click reaction (never delayed by 195ms!)
    runProgressiveSingleClick();
  }

  // Shimeji in-window pointer drag + dangle + throw parabolic physics
  function handleActorPointerDown(event: PointerEvent): void {
    if (
      event.button !== 0 ||
      !interactive ||
      effectiveSleeping ||
      isGhostFocus ||
      isHiddenFocus ||
      !isStageContext
    ) {
      return;
    }
    if (context === 'drawer') {
      markUserActivity();
    } else {
      wakeIfAsleep();
    }

    pointerDownActive = true;
    pointerIdActive = event.pointerId;
    clearLivePetting();
    didDragThisPointer = false;
    dragStartClientX = event.clientX;
    dragStartClientY = event.clientY;
    dragStartPetX = petX;
    dragStartPetBottom = petBottom;
    dragSamples = [{ x: petX, bottom: petBottom, t: performance.now() }];

    try {
      actorEl?.setPointerCapture(event.pointerId);
    } catch {
      // Ignore pointer capture errors on synthetic events
    }
  }

  function handleActorPointerMove(event: PointerEvent): void {
    if (!interactive || effectiveSleeping || isGhostFocus || isHiddenFocus) return;

    // 1. Active drag -> lift & dangle with horizontal velocity tilt
    if (pointerDownActive && event.pointerId === pointerIdActive && isStageContext) {
      const dx = event.clientX - dragStartClientX;
      const dy = event.clientY - dragStartClientY;

      if (!isDragging && Math.hypot(dx, dy) > 5) {
        isDragging = true;
        didDragThisPointer = true;
        clearMealBowl();
        dblClickBallTimer = cancelTimer(dblClickBallTimer);
        stopPhysicsLoops();
        actionTimer = cancelTimer(actionTimer);
        stepTimer = cancelTimer(stepTimer);
        mischiefTimer = cancelTimer(mischiefTimer);
        typingTimer = cancelTimer(typingTimer);
        pettedTimer = cancelTimer(pettedTimer);
        mischiefActive = false;
        isBeingPetted = false;
        showPatPuff = false;
        moveDurationMs = 0;
        pose = 'dangle';
        anim = 'pickup';
        stepTimer = scheduleTimer(() => {
          stepTimer = null;
          if (isDragging && pose === 'dangle' && anim === 'pickup') {
            anim = 'dangle';
          }
        }, 190);
      }

      if (isDragging) {
        const { width, height, floorBottom } = measurePromenade();
        const maxBottom = Math.max(floorBottom + 20, height - petHeight - 8);
        const nextX = clampPromenadeX(dragStartPetX + dx, width);
        const nextBottom = Math.max(floorBottom, Math.min(maxBottom, Math.round(dragStartPetBottom - dy)));

        const now = performance.now();
        dragSamples.push({ x: nextX, bottom: nextBottom, t: now });
        const cutoff = now - 90;
        while (dragSamples.length > 2 && dragSamples[0].t < cutoff) {
          dragSamples.shift();
        }

        const first = dragSamples[0];
        const dt = Math.max(0.016, (now - first.t) / 1000);
        const vx = (nextX - first.x) / dt;

        dangleTilt = Math.max(-26, Math.min(26, Number((-vx * 0.042).toFixed(1))));
        if (Math.abs(vx) > 95) {
          facing = vx > 0 ? 'right' : 'left';
        }

        petX = nextX;
        petBottom = nextBottom;
      }
      return;
    }

    // 2. VPet / vscode-pets Head-Stroke Petting (hover back-and-forth without button down)
    if (
      event.buttons === 0 &&
      !isDragging &&
      !isAirborne &&
      !ballActive &&
      !mischiefActive &&
      anim !== 'walk' &&
      anim !== 'run' &&
      anim !== 'celebrate'
    ) {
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
      if (strokeDir !== 0 && curDir !== strokeDir && strokeSegDist >= 7) {
        strokeReversals += 1;
        strokeSegDist = 0;
      }
      strokeDir = curDir;
      strokeSegDist += Math.abs(delta);
      strokeTotalDist += Math.abs(delta);

      if (strokeTotalDist >= STROKE_LIVE_PX && !petAsleep && !menuOpen) {
        engageLivePetting(event.clientX, event.clientY);
      }

      if ((strokeReversals >= 1 && strokeTotalDist >= STROKE_TRIGGER_PX) || isBeingPetted) {
        activateHeadStrokePetting();
      }
    }
  }

  function activateHeadStrokePetting(): void {
    markExplicitInteraction();
    if (context === 'drawer') {
      markUserActivity();
    } else {
      wakeIfAsleep();
    }

    const wasAlreadyPetted = isBeingPetted;
    isBeingPetted = true;
    actionTimer = cancelTimer(actionTimer);
    typingTimer = cancelTimer(typingTimer);
    if (isRestPose(pose)) {
      lastRestPose = pose;
    }
    const xiaomanInPlacePet = species === 'xiaoman' && !isRollAllowedForSpecies(species);
    let triggerXiaomanRoll = false;

    if (!wasAlreadyPetted) {
      const now = Date.now();
      if (now - lastPettedStreakAt <= 12_000) {
        pettedStreak += 1;
      } else {
        pettedStreak = 1;
      }
      lastPettedStreakAt = now;

      if (habitProfile === 'cat' && affection < 45 && pettedStreak === 1) {
        // Tsundere cat: brief aloof reaction on first stroke, purrs once stroked again!
        pose = 'sit';
        anim = 'snub';
        addAffection(1);
        showSpeechBubble('勉强让你摸一下下好了…再摸两下才呼噜哦', 2600);
      } else {
        triggerXiaomanRoll =
          species === 'xiaoman' &&
          context !== 'compose' &&
          isRollAllowedForSpecies(species) &&
          pettedStreak >= 2 &&
          affection >= 45;
        pose = xiaomanInPlacePet ? (context === 'compose' ? 'sit' : lastRestPose) : 'petted';
        anim = triggerXiaomanRoll ? 'roll' : 'petted';
        addAffection(2);
        triggerHearts();
        if (now - lastPettedQuoteAt > 3600) {
          lastPettedQuoteAt = now;
          if (species === 'xiaoman') {
            const picked = pickRandomLine(XIAOMAN_PETTED_LINES, lastPettedLineIdx);
            lastPettedLineIdx = picked.index;
            showSpeechBubble(picked.text, 2800);
          } else if (habitProfile === 'cat') {
            showSpeechBubble('呼噜呼噜…算你手法不错啦 💖', 2800);
          } else if (habitProfile === 'puppy') {
            showSpeechBubble('汪呜～最喜欢被你摸摸头啦！💖', 2800);
          } else if (habitProfile === 'pixel') {
            anim = 'pixel-charge';
            showSpeechBubble('⚡ 电量 +10%，同步率上升！', 2600);
          } else {
            const picked = pickRandomLine(PETTED_LINES, lastPettedLineIdx);
            lastPettedLineIdx = picked.index;
            showSpeechBubble(picked.text, 2800);
          }
        }
      }
    } else if (anim !== 'snub' && anim !== 'roll' && anim !== 'pixel-charge') {
      pose = xiaomanInPlacePet ? (context === 'compose' ? 'sit' : lastRestPose) : 'petted';
      anim = 'petted';
    }

    pettedTimer = cancelTimer(pettedTimer);
    pettedTimer = scheduleTimer(() => {
      pettedTimer = null;
      isBeingPetted = false;
      strokeLastX = null;
      strokeTotalDist = 0;
      strokeReversals = 0;
      if (pose === 'petted' || anim === 'petted' || anim === 'roll' || anim === 'snub') {
        settleToRestPose(anim === 'roll' ? 'natural' : 'preserve');
      }
    }, anim === 'snub' ? 1750 : triggerXiaomanRoll ? 2250 : xiaomanInPlacePet ? 1400 : species === 'xiaoman' ? 2100 : 680);
  }

  function handleActorPointerLeave(): void {
    strokeLastX = null;
    strokeDir = 0;
    strokeSegDist = 0;
    strokeTotalDist = 0;
    strokeReversals = 0;
    clearLivePetting();
  }

  function launchThrowPhysics(vxInit: number, vyInit: number): void {
    const { width, height, floorBottom } = measurePromenade();
    const minX = skinId === 'pixel-pet' ? 14 : 8;
    const maxX = Math.max(minX, width - petWidth - (skinId === 'pixel-pet' ? 14 : 8));
    const maxBottom = Math.max(floorBottom + 16, height - petHeight - 8);

    if (prefersReducedMotion()) {
      petBottom = floorBottom;
      petX = clampPromenadeX(petX, width);
      isAirborne = false;
      settleToRestPose();
      return;
    }

    let x = petX;
    let bottom = petBottom;
    let vx = Math.max(-680, Math.min(680, vxInit));
    let vy = Math.max(-220, Math.min(540, vyInit));
    let prevTs = performance.now();

    isAirborne = true;
    moveDurationMs = 0;
    pose = 'fall';
    anim = 'none';

    const tick = (ts: number): void => {
      if (effectiveSleeping || isDragging) {
        physicsRaf = null;
        isAirborne = false;
        return;
      }

      const dt = Math.min(0.036, Math.max(0.004, (ts - prevTs) / 1000));
      prevTs = ts;

      vy -= GRAVITY_PX_S2 * dt;
      x += vx * dt;
      bottom += vy * dt;

      // Side wall bounce
      if (x < minX) {
        x = minX;
        vx = Math.abs(vx) * 0.62;
        facing = 'right';
        if (Math.abs(vx) > 120) {
          showSpeechBubble('咚！弹回来啦～', 1500);
        }
      } else if (x > maxX) {
        x = maxX;
        vx = -Math.abs(vx) * 0.62;
        facing = 'left';
        if (Math.abs(vx) > 120) {
          showSpeechBubble('咚！弹回来啦～', 1500);
        }
      }

      // Ceiling clamp
      if (bottom > maxBottom) {
        bottom = maxBottom;
        vy = -Math.abs(vy) * 0.35;
      }

      // Floor landing -> immediately stop rAF (0% idle CPU) and play squash-and-stretch land!
      if (bottom <= floorBottom) {
        physicsRaf = null;
        isAirborne = false;
        petX = Math.round(x);
        petBottom = floorBottom;
        pose = 'sit';
        anim = 'land';
        actionTimer = cancelTimer(actionTimer);
        actionTimer = scheduleTimer(() => {
          actionTimer = null;
          settleToRestPose('natural');
        }, 400);
        return;
      }

      petX = Math.round(x);
      petBottom = Math.round(bottom);
      physicsRaf = requestAnimationFrame(tick);
    };

    physicsRaf = requestAnimationFrame(tick);
  }

  function handleActorPointerUp(event: PointerEvent): void {
    if (!pointerDownActive || event.pointerId !== pointerIdActive) return;
    pointerDownActive = false;
    pointerIdActive = -1;

    try {
      actorEl?.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore release errors
    }

    if (!isDragging) return;
    isDragging = false;
    dangleTilt = 0;

    // Compute release velocity over recent ~80ms window
    const now = performance.now();
    const first = dragSamples[0];
    const last = dragSamples[dragSamples.length - 1];
    let vx = 0;
    let vy = 0;
    if (first && last && last.t - first.t >= 12) {
      const dt = (last.t - first.t) / 1000;
      if (now - last.t < 90) {
        vx = (last.x - first.x) / dt;
        vy = (last.bottom - first.bottom) / dt;
      }
    }
    dragSamples = [];

    const { floorBottom } = measurePromenade();
    if (petBottom <= floorBottom + 2 && Math.abs(vx) < 40 && vy <= 20) {
      petBottom = floorBottom;
      pose = 'sit';
      anim = 'land';
      actionTimer = cancelTimer(actionTimer);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose('natural');
      }, 400);
    } else {
      launchThrowPhysics(vx, vy);
    }
  }

  function handlePetEvent(evt: PetEvent): void {
    if (!species || context === 'empty') return;

    if (evt.type === 'overdue') {
      handleOverdueEvent(evt.count);
      return;
    }

    if (effectiveSleeping) return;

    if (evt.type === 'typing') {
      triggerTypingReaction();
      return;
    }

    if (context === 'sticky' || context === 'compose') {
      if (evt.type === 'note-added') {
        markUserActivity();
        triggerNoteAddedReaction();
      } else if (evt.type === 'note-completed') {
        markUserActivity();
        triggerNoteCompletedReaction();
      } else if (evt.type === 'all-done') {
        markUserActivity();
        triggerAllDoneCelebration();
      }
      return;
    }

    // context === 'drawer'
    switch (evt.type) {
      case 'drawer-opened': {
        if (readBrowserPreviewOverride()) {
          break;
        }
        const absentMs = Date.now() - lastActivityAt;
        if (absentMs >= 90_000) {
          pendingReturnGreeting = true;
        }
        lastActivityAt = Date.now();
        yawnedThisOpen = false;
        if (interactive) {
          runDrawerOpenedWalkIn();
          scheduleIdleCycle();
          scheduleLifeEventCheck(1800);
        }
        break;
      }
      case 'note-added':
        markUserActivity();
        triggerNoteAddedReaction();
        break;
      case 'note-completed':
        markUserActivity();
        triggerNoteCompletedReaction();
        break;
      case 'all-done':
        markUserActivity();
        triggerAllDoneCelebration();
        break;
      case 'note-deleted':
        markUserActivity();
        break;
      case 'row-hover':
        markUserActivity();
        triggerRowHoverMischief(evt.top, evt.left, evt.height);
        break;
      case 'onboarding':
        if (interactive) {
          markUserActivity();
          actionTimer = cancelTimer(actionTimer);
          pose = 'happy';
          anim = 'hop';
          actionTimer = scheduleTimer(() => {
            actionTimer = null;
            settleToRestPose();
          }, 1050);
        }
        break;
    }
  }

  // Smooth non-squashing horizontal pivot when facing flips (never interpolates scaleX through 0!)
  $effect(() => {
    const curFacing = facing;
    const draggingNow = isDragging;
    const sleepingNow = effectiveSleeping;
    untrack(() => {
      const prev = prevFacing;
      prevFacing = curFacing;
      if (prev === null || prev === curFacing || draggingNow || sleepingNow || docHidden) {
        return;
      }
      turnTimer = cancelTimer(turnTimer);
      turnToggle = !turnToggle;
      turnAnimClass = turnToggle ? 'is-turn-a' : 'is-turn-b';
      turnTimer = scheduleTimer(() => {
        turnTimer = null;
        turnAnimClass = '';
      }, 150);
    });
  });

  // Smooth fade-out for overdue signboard & sleep Zzz
  const showOverdueSign = $derived(!menuOpen && !bubbleText && pose === 'worried' && overdueCount > 0);
  $effect(() => {
    const shown = showOverdueSign;
    untrack(() => {
      if (shown) {
        overdueLeaveTimer = cancelTimer(overdueLeaveTimer);
        overdueVisible = true;
        overdueLeaving = false;
      } else if (prevOverdueShown && overdueVisible) {
        if (docHidden || effectiveSleeping) {
          overdueVisible = false;
          overdueLeaving = false;
        } else {
          overdueLeaving = true;
          overdueLeaveTimer = cancelTimer(overdueLeaveTimer);
          overdueLeaveTimer = scheduleTimer(() => {
            overdueLeaveTimer = null;
            overdueVisible = false;
            overdueLeaving = false;
          }, 160);
        }
      }
      prevOverdueShown = shown;
    });
  });

  const showSleepZzz = $derived(pose === 'sleep');
  $effect(() => {
    const shown = showSleepZzz;
    untrack(() => {
      if (shown) {
        zzzLeaveTimer = cancelTimer(zzzLeaveTimer);
        zzzVisible = true;
        zzzLeaving = false;
      } else if (prevZzzShown && zzzVisible) {
        if (docHidden) {
          zzzVisible = false;
          zzzLeaving = false;
        } else {
          zzzLeaving = true;
          zzzLeaveTimer = cancelTimer(zzzLeaveTimer);
          zzzLeaveTimer = scheduleTimer(() => {
            zzzLeaveTimer = null;
            zzzVisible = false;
            zzzLeaving = false;
          }, 170);
        }
      }
      prevZzzShown = shown;
    });
  });

  // Register active pet presence before paint so SkinHeaderAccent / SkinDecorations deduplicate cleanly
  $effect.pre(() => {
    const curContext = context;
    const curSpecies = species;
    untrack(() => {
      if (curContext === 'drawer' || curContext === 'sticky' || curContext === 'compose') {
        setPetInstanceActive(instanceId, curSpecies);
      } else if (curContext === 'empty') {
        clearPetInstanceActive(instanceId);
      }
    });
  });

  // Clean up registry entries on unmount
  $effect.pre(() => {
    return () => {
      untrack(() => {
        clearPetInstanceActive(instanceId);
      });
    };
  });

  // Load persisted affection & live petSize / opacity / focusMode / routine settings
  $effect(() => {
    if (context === 'empty') return;
    let alive = true;
    let unlistenSettings: UnlistenFn | null = null;
    let unlistenFocus: UnlistenFn | null = null;
    let unlistenOpacityPreview: UnlistenFn | null = null;
    void Promise.all([getPetAffection(), getSettings()])
      .then(([score, cfg]) => {
        if (!alive) return;
        if (Number.isFinite(score)) {
          affection = Math.max(0, Math.min(100, Math.round(score)));
        }
        petSize = normalizePetSize(cfg.petSize);
        petOpacity = normalizePetOpacity(cfg.petOpacity, DEFAULT_PET_OPACITY);
        petGhostOpacity = normalizePetGhostOpacity(cfg.petGhostOpacity, DEFAULT_PET_GHOST_OPACITY);
        petMischiefEnabled = cfg.petMischiefEnabled !== false;
        petRoutineEnabled = cfg.petRoutineEnabled !== false;
        petRpgEnabled = cfg.petRpgEnabled !== false;
        petDoubleClickAction = normalizeDoubleClickAction(cfg.petDoubleClickAction);
        applyFocusMode(cfg.petFocusMode);
        if (!petRoutineEnabled) clearMealBowl();
      })
      .catch(() => {});
    void onSettingsChanged((cfg) => {
      if (!alive) return;
      petSize = normalizePetSize(cfg.petSize);
      petOpacity = normalizePetOpacity(cfg.petOpacity, DEFAULT_PET_OPACITY);
      petGhostOpacity = normalizePetGhostOpacity(cfg.petGhostOpacity, DEFAULT_PET_GHOST_OPACITY);
      previewPetOpacity = null;
      previewPetGhostOpacity = null;
      petMischiefEnabled = cfg.petMischiefEnabled !== false;
      petRpgEnabled = cfg.petRpgEnabled !== false;
      petDoubleClickAction = normalizeDoubleClickAction(cfg.petDoubleClickAction);
      applyFocusMode(cfg.petFocusMode);
      const nextRoutine = cfg.petRoutineEnabled !== false;
      petRoutineEnabled = nextRoutine;
      if (!nextRoutine) {
        clearMealBowl();
      } else if (!effectiveSleeping && interactive) {
        scheduleLifeEventCheck(2000);
      }
    })
      .then((fn) => {
        if (!alive) {
          fn();
        } else {
          unlistenSettings = fn;
        }
      })
      .catch(() => {});
    void onPetFocusChanged((payload) => {
      if (!alive) return;
      applyFocusMode(payload.focusMode);
    })
      .then((fn) => {
        if (!alive) {
          fn();
        } else {
          unlistenFocus = fn;
        }
      })
      .catch(() => {});
    void onPetOpacityPreview((payload) => {
      if (!alive) return;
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
    })
      .then((fn) => {
        if (!alive) {
          fn();
        } else {
          unlistenOpacityPreview = fn;
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlistenSettings?.();
      unlistenFocus?.();
      unlistenOpacityPreview?.();
      clearLocalOpacityPreview();
    };
  });

  // Load companion days and keep in sync when user updates dates in Settings
  $effect(() => {
    const sp = species;
    if (context === 'empty' || !sp) return;
    let alive = true;
    let unlistenMem: UnlistenFn | null = null;
    void getPetMemorySummary(sp)
      .then((summary) => {
        if (alive) companionDays = Math.max(1, summary.companionDays);
      })
      .catch(() => {});
    void onPetMemoryChanged((summary) => {
      if (!alive || summary.species !== sp) return;
      companionDays = Math.max(1, summary.companionDays);
      if (!effectiveSleeping && interactive) {
        scheduleLifeEventCheck(1200);
      }
    })
      .then((fn) => {
        if (alive) {
          unlistenMem = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlistenMem?.();
    };
  });

  // Subscribe cleanly to RPG changes when mounted (unlisten on unmount, zero polling!)
  $effect(() => {
    const sp = species;
    const enabled = petRpgEnabled;
    if (context === 'empty' || !sp || !enabled) {
      if (!enabled) rpgState = null;
      return;
    }
    let alive = true;
    let unlistenRpg: UnlistenFn | null = null;

    const syncIncomingRpg = (next: PetRpgStateDto): void => {
      rpgState = next;
      if (Number.isFinite(next.bond)) {
        affection = Math.max(0, Math.min(100, Math.round(next.bond)));
      }
    };

    void getPetRpgState()
      .then((next) => {
        if (alive) syncIncomingRpg(next);
      })
      .catch(() => {});
    void onPetRpgChanged((next) => {
      if (alive) syncIncomingRpg(next);
    })
      .then((fn) => {
        if (alive) {
          unlistenRpg = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlistenRpg?.();
    };
  });

  // Close interactive right-click menu on outside click or Escape
  $effect(() => {
    if (!menuOpen || typeof window === 'undefined') return;
    const onPointerDown = (event: PointerEvent): void => {
      const target = event.target as Node | null;
      if (!target) return;
      if (menuEl?.contains(target) || actorEl?.contains(target)) return;
      menuOpen = false;
    };
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        menuOpen = false;
      }
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('keydown', onKeyDown);
    };
  });

  // Resume deferred rest-pose rotation and clear uncommitted opacity preview when right-click menu closes
  $effect(() => {
    const isMenuOpen = menuOpen;
    if (context === 'empty') return;
    untrack(() => {
      const wasMenuOpen = prevMenuOpen;
      prevMenuOpen = isMenuOpen;
      if (!isMenuOpen) {
        if (wasMenuOpen && (localOpacityPreviewActive || previewPetOpacity !== null)) {
          localOpacityPreviewActive = false;
          previewPetOpacity = null;
          void emitPetOpacityPreview({}).catch(() => {});
        }
        resumeDeferredRestRotation();
      }
    });
  });

  // React to shuttle arrivals into this window
  $effect(() => {
    const seq = arrivalSeq;
    const fromKind = arrivalFromKind;
    const reason = arrivalReason;
    const curSpecies = species;
    if (context === 'empty' || !curSpecies || seq <= 0 || seq === lastHandledArrivalSeq) return;
    lastHandledArrivalSeq = seq;
    untrack(() => {
      playShuttleArrival(fromKind, reason);
    });
  });

  // Track document visibility so background tabs immediately clear all timers & rAF loops
  // and resume life-event checks upon wake / computer sleep resume.
  $effect(() => {
    if (typeof document === 'undefined' || context === 'empty') return;
    const onVisibility = (): void => {
      docHidden = document.hidden;
      if (!document.hidden && interactive && !sleeping && species) {
        armMealExpireTimer();
        scheduleLifeEventCheck(1500);
      }
    };
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      document.removeEventListener('visibilitychange', onVisibility);
    };
  });

  // Subscribe to PetEvent bus when mounted and active
  $effect(() => {
    if (context === 'empty' || !species) return;
    return onPet(handlePetEvent);
  });

  // Subscribe to cross-window reminder & Pomodoro completion signals for drawer/sticky/compose pets
  $effect(() => {
    const sp = species;
    if (context === 'empty' || !sp) return;
    let active = true;
    let unlisten: UnlistenFn | null = null;
    void onPetSignal((evt) => {
      if (!active) return;
      if (evt.signal === 'reminder' || evt.signal === 'reminder-soon') {
        triggerReminderReaction(evt.count ?? 1, evt.message, evt.signal === 'reminder-soon');
        return;
      }
      if (
        evt.signal === 'pomodoro-completed' &&
        petRpgEnabled &&
        !effectiveSleeping &&
        interactive &&
        petFocusMode !== 'muted'
      ) {
        markExplicitInteraction();
        if (context === 'drawer') {
          markUserActivity();
        } else {
          wakeIfAsleep();
        }
        actionTimer = cancelTimer(actionTimer);
        typingTimer = cancelTimer(typingTimer);
        pose = 'happy';
        anim = 'celebrate';
        triggerHearts();
        triggerSnackBurst();
        const completedNoteId = rpgState?.pomodoro?.justCompletedNoteId ?? null;
        if (completedNoteId) {
          const rawTitle = (rpgState?.pomodoro?.justCompletedNoteTitle ?? '').trim();
          const shortTitle = rawTitle.length > 12 ? `${rawTitle.slice(0, 12)}…` : rawTitle;
          showSpeechBubble(
            shortTitle
              ? `🍅 番茄完成！右键或进养成中心顺手打勾「${shortTitle}」✨`
              : '🍅 番茄专注完成！右键或进养成中心顺手打勾待办 ✨',
            5200
          );
        } else {
          showSpeechBubble('🍅 番茄专注完成啦！辛苦啦，喝口水歇一会儿 ✨', 4600);
        }
        const dur = resolveAnimDurationMs('celebrate', sp);
        actionTimer = scheduleTimer(() => {
          actionTimer = null;
          settleToRestPose('natural');
        }, dur);
      }
    })
      .then((fn) => {
        if (active) {
          unlisten = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  });

  // React to sleeping, interactive, species, petWidth, stage mount, shuttle targets, and skin layout changes
  $effect(() => {
    const curSpecies = species;
    const curSleeping = effectiveSleeping;
    const curInteractive = interactive;
    const curSkin = skinId;
    const curStageEl = stageEl;
    const curTargetCount = otherShuttleTargets.length;
    const curPetWidth = petWidth;
    void curStageEl;
    void curTargetCount;
    void curPetWidth;

    if (context === 'empty') return;

    untrack(() => {
      if (!curSpecies || curSleeping) {
        clearAllTimers();
        menuOpen = false;
        isDragging = false;
        isDropTarget = false;
        isBeingPetted = false;
        pointerDownActive = false;
        anim = 'none';
        moveDurationMs = 0;
        eyeX = 0;
        eyeY = 0;
        lookingUp = false;
        showHearts = false;
        showSnackCrumbs = false;
        showPatPuff = false;
        bubbleText = '';
        mischiefActive = false;
        if (curSleeping) {
          yawnedThisOpen = false;
        }
        if (isStageContext && stageEl) {
          const { width, floorBottom } = measurePromenade();
          petBottom = floorBottom;
          petX = clampPromenadeX(petX, width);
        }
        if (context === 'compose') {
          pose = 'sit';
        }
        return;
      }

      const previewOverride = context !== 'compose' ? readBrowserPreviewOverride() : null;
      if (previewOverride) {
        if (isStageContext && stageEl) {
          const { width, floorBottom } = measurePromenade();
          if (!stickyInitialized && context === 'sticky') {
            stickyInitialized = true;
            petX = clampPromenadeX(width - petWidth - (curSkin === 'craft-paper' ? 22 : 8), width);
          } else if (context === 'drawer') {
            const side = getDockSide();
            // Leave comfortable room for preview bowl beside the pet
            petX = clampPromenadeX(side === 'right' ? width - petWidth - 58 : 54, width);
          } else {
            petX = clampPromenadeX(petX, width);
          }
          petBottom = floorBottom;
        }
        if (previewOverride.facing) {
          facing = previewOverride.facing;
        } else if (previewOverride.bowl) {
          facing = 'left';
        }
        if (previewOverride.days) {
          companionDays = previewOverride.days;
        }
        pose = previewOverride.pose;
        anim = previewOverride.anim;
        if (previewOverride.bowl) {
          bowlState = previewOverride.bowl;
          bubbleText =
            previewOverride.bowl === 'eating'
              ? MEAL_EAT_LINES[curSpecies][0]
              : MEAL_WAIT_LINES[curSpecies][0];
          if (previewOverride.bowl === 'eating') {
            showHearts = true;
          }
        } else if (previewOverride.celebrate) {
          bowlState = 'none';
          showHearts = true;
          bubbleText =
            previewOverride.celebrate === 'birthday'
              ? ANNIVERSARY_BIRTHDAY_LINES[curSpecies][0]
              : previewOverride.celebrate === 'adoption'
                ? ANNIVERSARY_ADOPTION_LINES[curSpecies][0].replace(/\{years\}/g, '1')
                : ANNIVERSARY_MILESTONE_LINES[curSpecies][0].replace(
                    /\{days\}/g,
                    String(previewOverride.days ?? 100)
                  );
        }
        if (isRestPose(previewOverride.pose)) {
          lastRestPose = previewOverride.pose;
        }
        if (curInteractive && !previewOverride.bowl && !previewOverride.celebrate) {
          lastActivityAt = Date.now();
          scheduleIdleCycle();
        }
        return;
      }

      if (context === 'drawer') {
        const { width, floorBottom } = measurePromenade();
        if (!isDragging && !isAirborne) {
          petBottom = floorBottom;
          petX = clampPromenadeX(petX, width);
        }

        if (!curInteractive) {
          clearAllTimers();
          petAsleep = false;
          mischiefActive = false;
          isDragging = false;
          isBeingPetted = false;
          pose = lastRestPose;
          anim = 'none';
          moveDurationMs = 0;
          eyeX = 0;
          eyeY = 0;
          lookingUp = false;
          bubbleText = '';
          showPatPuff = false;
          overdueCount = 0;
          petBottom = floorBottom;
          return;
        }

        const profileKey = `${context}:${curSpecies}`;
        if (restPoseInitProfile !== profileKey) {
          restPoseInitProfile = profileKey;
          if (isRestPose(pose) && anim === 'none') {
            const initPose = pickNaturalRestPose(buildRestPoseContext(), null);
            pose = initPose;
            lastRestPose = initPose;
          }
        }

        lastActivityAt = Date.now();
        scheduleIdleCycle();
        armMealExpireTimer();
        scheduleLifeEventCheck(2400);
      } else if (context === 'sticky') {
        const { width, floorBottom } = measurePromenade();
        if (!stickyInitialized) {
          stickyInitialized = true;
          petX = clampPromenadeX(width - petWidth - (curSkin === 'craft-paper' ? 22 : 8), width);
        } else {
          petX = clampPromenadeX(petX, width);
        }
        if (!isDragging && !isAirborne) {
          petBottom = floorBottom;
        }
        if (!curInteractive) {
          clearAllTimers();
          pose = lastRestPose;
          anim = 'none';
          bubbleText = '';
        } else {
          const profileKey = `${context}:${curSpecies}`;
          if (restPoseInitProfile !== profileKey) {
            restPoseInitProfile = profileKey;
            if (isRestPose(pose) && anim === 'none') {
              const initPose = pickNaturalRestPose(buildRestPoseContext(), null);
              pose = initPose;
              lastRestPose = initPose;
            }
          }
          lastActivityAt = Date.now();
          scheduleIdleCycle();
          armMealExpireTimer();
          scheduleLifeEventCheck(2800);
        }
      } else if (context === 'compose') {
        if (!curInteractive) {
          clearAllTimers();
          pose = 'sit';
          anim = 'none';
          bubbleText = '';
        } else {
          lastActivityAt = Date.now();
          scheduleIdleCycle();
        }
      }
    });

    void curSkin;
  });

  // Shell listeners: rAF-throttled eye tracking + Oneko promenade cursor tease & trot (only when awake!)
  $effect(() => {
    if (!isStageContext || !species || effectiveSleeping || !stageEl) return;
    const shell =
      stageEl.closest<HTMLElement>('.drawer-shell, .sticky-card') ?? stageEl.parentElement;
    if (!shell) return;

    let moveRafId: number | null = null;
    let pendingClientX = 0;
    let pendingClientY = 0;
    let cachedShellRect: DOMRect | null = null;
    let cachedActorRect: DOMRect | null = null;
    let cachedActorKey = '';

    const invalidateRectCache = (): void => {
      cachedShellRect = null;
      cachedActorRect = null;
    };

    const resizeObserver =
      typeof ResizeObserver !== 'undefined'
        ? new ResizeObserver(() => {
            invalidateRectCache();
          })
        : null;
    resizeObserver?.observe(shell);

    const processMouseMove = (): void => {
      moveRafId = null;
      const clientX = pendingClientX;
      const clientY = pendingClientY;
      const now = Date.now();
      if (context === 'drawer' && interactive && now - lastMouseActivityAt > 2000) {
        lastMouseActivityAt = now;
        markUserActivity();
      }

      if (
        !interactive ||
        petAsleep ||
        isDragging ||
        isAirborne ||
        isBeingPetted ||
        prefersReducedMotion() ||
        !actorEl
      ) {
        return;
      }

      if (!cachedShellRect) {
        cachedShellRect = shell.getBoundingClientRect();
      }
      const shellRect = cachedShellRect;
      const distFromBottom = shellRect.bottom - clientY;
      const localX = clientX - shellRect.left;

      // Oneko cursor tease & trot along bottom promenade (never blocks todo items above!)
      if (
        context === 'drawer' &&
        !ballActive &&
        !mischiefActive &&
        bowlState === 'none' &&
        anim === 'none' &&
        overdueCount === 0 &&
        distFromBottom >= 4 &&
        distFromBottom <= 78 &&
        now - lastTeaseAt >= TEASE_COOLDOWN_MS
      ) {
        const petCenterX = petX + petWidth * 0.5;
        const hDist = localX - petCenterX;
        if (Math.abs(hDist) >= 42 && Math.abs(hDist) <= 220) {
          lastTeaseAt = now;
          const sitOffset = hDist > 0 ? -(petWidth + 8) : 10;
          const targetX = clampPromenadeX(localX + sitOffset, shellRect.width);
          walkToX(targetX, 118, () => {
            facing = localX >= targetX + petWidth * 0.5 ? 'right' : 'left';
            settleToRestPose('after-move');
          });
          return;
        }
      }

      if (lookingUp || pose === 'happy' || pose === 'sleep' || pose === 'petted') {
        return;
      }

      const actorKey = `${petX}:${petBottom}:${petWidth}:${petHeight}:${moveDurationMs > 0 ? 1 : 0}`;
      if (!cachedActorRect || cachedActorKey !== actorKey || moveDurationMs > 0) {
        cachedActorRect = actorEl.getBoundingClientRect();
        cachedActorKey = actorKey;
      }
      const rect = cachedActorRect;
      const cx = rect.left + rect.width * 0.5;
      const cy = rect.top + rect.height * (pose === 'lie' ? 0.58 : 0.36);
      const dx = clientX - cx;
      const dy = clientY - cy;
      const dist = Math.hypot(dx, dy);

      if (dist <= EYE_TRACK_RADIUS && dist > 1) {
        const ratio = Math.min(1, dist / EYE_TRACK_RADIUS);
        const rawX = (dx / dist) * 1.8 * Math.max(0.35, ratio);
        const rawY = (dy / dist) * 1.4 * Math.max(0.35, ratio);
        eyeX = Number((facing === 'left' ? -rawX : rawX).toFixed(2));
        eyeY = Number(rawY.toFixed(2));
      } else if (eyeX !== 0 || eyeY !== 0) {
        eyeX = 0;
        eyeY = 0;
      }
    };

    const handleMouseMove = (event: MouseEvent): void => {
      pendingClientX = event.clientX;
      pendingClientY = event.clientY;
      if (moveRafId !== null) return;
      moveRafId = requestAnimationFrame(processMouseMove);
    };

    const handleMouseLeave = (): void => {
      if (moveRafId !== null) {
        cancelAnimationFrame(moveRafId);
        moveRafId = null;
      }
      if (!lookingUp && (eyeX !== 0 || eyeY !== 0)) {
        eyeX = 0;
        eyeY = 0;
      }
    };

    const handleInteract = (): void => {
      if ((context === 'drawer' || context === 'sticky') && interactive) {
        markUserActivity();
      }
    };

    shell.addEventListener('mousemove', handleMouseMove, { passive: true });
    shell.addEventListener('mouseleave', handleMouseLeave, { passive: true });
    shell.addEventListener('pointerdown', handleInteract, { passive: true });
    shell.addEventListener('keydown', handleInteract, { passive: true });
    window.addEventListener('resize', invalidateRectCache, { passive: true });

    return () => {
      if (moveRafId !== null) {
        cancelAnimationFrame(moveRafId);
        moveRafId = null;
      }
      resizeObserver?.disconnect();
      shell.removeEventListener('mousemove', handleMouseMove);
      shell.removeEventListener('mouseleave', handleMouseLeave);
      shell.removeEventListener('pointerdown', handleInteract);
      shell.removeEventListener('keydown', handleInteract);
      window.removeEventListener('resize', invalidateRectCache);
    };
  });

  // Final cleanup on unmount
  $effect(() => {
    return () => {
      clearAllTimers();
    };
  });

  const bubbleAlign = $derived.by(() => {
    if (context === 'compose') return 'right';
    // Bubbles are up to 214px wide (178px on stickies) and centered on the pet, whatever its size.
    const center = petX + petWidth * 0.5;
    const half = (context === 'sticky' ? 178 : 214) * 0.5 + 6;
    if (center < half) return 'left';
    if (center > stageWidth - half) return 'right';
    return 'center';
  });
</script>

{#if species && !isHiddenFocus}
  {#if context === 'empty'}
    <div
      class="pet-empty-box"
      data-pet={petId}
      data-species={species}
      data-ctx="empty"
      data-active-timers="0"
    >
      <PetSprite {species} {customPack} pose="sit" mode="empty" sleeping={effectiveSleeping} dormant={effectiveSleeping} />
      <p class="pet-empty-caption">{EMPTY_STATE_TEXT}</p>
    </div>
  {:else if context === 'compose'}
    <!-- Dedicated peeking-edge perch on top of pinned quick-compose capsule -->
    <div
      class="pet-compose-stage"
      class:is-compose-compact={composeCompact}
      class:is-focus-ghost={isGhostFocus}
      class:is-focus-muted={isMutedFocus}
      style={`width:${petWidth}px;height:${petHeight}px;top:${-(petHeight - 9)}px;`}
      data-pet={petId}
      data-species={species}
      data-ctx="compose"
      data-pose={pose}
      data-anim={anim}
      data-focus-mode={petFocusMode}
      data-sleeping={effectiveSleeping ? 'true' : 'false'}
      data-active-timers={activeTimerCount}
      aria-hidden={isGhostFocus ? 'true' : undefined}
    >
      {#if menuOpen && !isGhostFocus}
        <div
          bind:this={menuEl}
          class="pet-compose-menu"
          role="menu"
          aria-label="桌面宠物快捷互动"
        >
          <button
            type="button"
            class="pet-compose-menu-btn"
            role="menuitem"
            title={`喂小零食 (+4 💖 · 当前 ${affection})`}
            onclick={feedSnack}
          >
            🍪
          </button>
          <button
            type="button"
            class="pet-compose-menu-btn"
            role="menuitem"
            title={isRollAllowedForSpecies(species) ? '打滚卖萌 (+2 💖)' : '撒娇蹭蹭 (+2 💖)'}
            onclick={doTummyRoll}
          >
            {isRollAllowedForSpecies(species) ? '🤸' : '🐾'}
          </button>
          <button
            type="button"
            class="pet-compose-menu-btn"
            role="menuitem"
            title="讲句悄悄话"
            onclick={sayEncouragement}
          >
            💬
          </button>
          <button
            type="button"
            class="pet-compose-menu-btn"
            role="menuitem"
            title="打开宠物养成中心"
            onclick={openPetHub}
          >
            🏠
          </button>
          {#if otherShuttleTargets.length > 0 && onshuttle}
            <button
              type="button"
              class="pet-compose-menu-btn is-shuttle"
              role="menuitem"
              title={`穿梭去「${otherShuttleTargets[0].title}」`}
              onclick={() =>
                triggerShuttleDeparture(
                  otherShuttleTargets[0].label,
                  otherShuttleTargets[0].title,
                  'menu'
                )}
            >
              ✨
            </button>
          {/if}
        </div>
      {/if}

      <div
        class="pet-visual-layer"
        class:is-previewing={isOpacityPreviewing}
        style={`opacity:${petVisualOpacity};`}
      >
        {#if bubbleText && !menuOpen && !isMutedFocus}
          <div
            class="pet-bubble is-compose-bubble"
            class:is-leaving={bubbleLeaving}
            role="status"
            aria-live="polite"
          >
            {#key bubbleKey}
              <span class="pet-bubble-text">{bubbleText}</span>
            {/key}
          </div>
        {/if}

        {#if showComposeMysteryBox}
          <button
            type="button"
            class="pet-mystery-box is-compose-box"
            title={`待开启惊喜盲盒 ×${pendingBoxesCount} · 点击拆开`}
            aria-label={`有 ${pendingBoxesCount} 个惊喜盲盒，点击开启`}
            onclick={handleMysteryBoxClick}
          >
            <svg class="pet-mystery-svg" viewBox="0 0 22 22" width="14" height="14" fill="none" aria-hidden="true">
              <rect x="3" y="9" width="16" height="10" rx="2.5" fill="#FDE68A" stroke="#D97706" stroke-width="1.5" />
              <rect x="2" y="6" width="18" height="4" rx="1.6" fill="#FBBF24" stroke="#D97706" stroke-width="1.4" />
              <path d="M11 6 V19" stroke="#F43F5E" stroke-width="2.2" />
              <path d="M11 6 C9.5 3.2 6.5 3.2 7.2 5.4 C7.7 6.3 9.5 6.2 11 6 Z" fill="#F43F5E" />
              <path d="M11 6 C12.5 3.2 15.5 3.2 14.8 5.4 C14.3 6.3 12.5 6.2 11 6 Z" fill="#FB7185" />
            </svg>
            {#if pendingBoxesCount > 1}
              <span class="pet-mystery-count">{pendingBoxesCount}</span>
            {/if}
          </button>
        {/if}

        {#if showSnackCrumbs}
          {#key snackBurstKey}
            <div class="pet-snacks is-compose-snacks" aria-hidden="true">
              <span class="pet-crumb is-c1"></span>
              <span class="pet-crumb is-c2"></span>
              <span class="pet-crumb is-c3"></span>
            </div>
          {/key}
        {/if}

        {#if showHearts}
          {#key heartsKey}
            <div class="pet-hearts is-compose-hearts" aria-hidden="true">
              <svg class="pet-heart-item is-h1" viewBox="0 0 14 12" width="11" height="10">
                <path
                  d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                  fill="#FF6B93"
                />
              </svg>
              <svg class="pet-heart-item is-h2" viewBox="0 0 14 12" width="9" height="8">
                <path
                  d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                  fill="var(--accent, #ff84aa)"
                />
              </svg>
            </div>
          {/key}
        {/if}

        <button
          bind:this={actorEl}
          type="button"
          class="pet-actor is-compose-actor"
          style={`width:${petWidth}px;height:${petHeight}px;${PET_CURSOR_VARS_STYLE}`}
          class:is-petting={livePetting}
          class:is-noninteractive={!interactive || isGhostFocus}
          class:is-drop-target={isDropTarget}
          class:is-departing={isShuttleDeparting}
          class:is-arriving={isShuttleArriving}
          aria-label="桌面宠物，单击互动、摸头撒娇、拖入文本快记、右键打开互动菜单"
          tabindex={interactive && !isGhostFocus ? 0 : -1}
          onpointermove={handleActorPointerMove}
          onpointerleave={handleActorPointerLeave}
          ondragover={handleActorDragOver}
          ondragleave={handleActorDragLeave}
          ondrop={handleActorDrop}
          onclick={handleActorClick}
          oncontextmenu={handleActorContextMenu}
        >
          <PetSprite
            {species}
            {customPack}
            {pose}
            {anim}
            size={petWidth}
            {typingPace}
            compact={true}
            petting={livePetting}
            petBias={petHandBias}
            petLift={petHandLift}
            lookX={xiaomanLookX}
            lookY={xiaomanLookY}
            sleeping={effectiveSleeping || petAsleep}
            dormant={effectiveSleeping}
            peek={true}
          />
        </button>
      </div>
    </div>
  {:else}
    <!-- Full interactive promenade stage for both 'drawer' and 'sticky' -->
    <div
      bind:this={stageEl}
      class="pet-drawer-stage"
      class:is-sticky-stage={context === 'sticky'}
      class:is-focus-ghost={isGhostFocus}
      class:is-focus-muted={isMutedFocus}
      data-pet={petId}
      data-species={species}
      data-ctx={context}
      data-pose={pose}
      data-anim={anim}
      data-focus-mode={petFocusMode}
      data-sleeping={effectiveSleeping ? 'true' : 'false'}
      data-interactive={interactive && !isGhostFocus ? 'true' : 'false'}
      data-active-timers={activeTimerCount}
      aria-hidden={isGhostFocus ? 'true' : undefined}
    >
      {#if (ballActive || ballLeaving) && anim !== 'push-ball' && anim !== 'fetch-ball'}
        <div
          class="pet-wool-ball"
          class:is-leaving={ballLeaving}
          style={`transform:translate3d(${ballX}px, ${-ballBottom}px, 0) rotate(${ballRot}deg);opacity:${petVisualOpacity};`}
          aria-hidden="true"
        >
          <img
            class="pet-wool-ball-svg"
            src={toyYarnBallUrl}
            width="16"
            height="16"
            alt=""
            draggable="false"
            decoding="async"
          />
        </div>
      {/if}

      <div
        class="pet-mover"
        class:is-sticky-mover={context === 'sticky'}
        class:is-dragging={isDragging}
        class:is-moving={moveDurationMs > 0}
        class:is-pose-lie={visualPose === 'lie'}
        style={`width:${petWidth}px;height:${petHeight}px;transform:translate3d(${petX}px, ${-petBottom}px, 0);transition-duration:${moveDurationMs}ms, 180ms, 180ms;`}
      >
        <!-- Interactive context menu (outside opacity layer so menu never dims!) -->
        {#if menuOpen && !isGhostFocus}
          <div
            bind:this={menuEl}
            class="pet-menu"
            class:is-align-left={bubbleAlign === 'left'}
            class:is-align-center={bubbleAlign === 'center'}
            class:is-align-right={bubbleAlign === 'right'}
            role="menu"
            aria-label="桌面宠物互动菜单"
          >
            <div class="pet-menu-header">
              <div class="pet-menu-mood">
                <span class="pet-menu-tier">{affectionTier}</span>
                <span class="pet-menu-score">💖 {affection}</span>
              </div>
              <div class="pet-menu-hearts" aria-hidden="true">
                {#each HEART_SLOTS as slot}
                  <span class="pet-menu-heart" class:is-filled={slot <= affectionHearts}>♥</span>
                {/each}
              </div>
              <div class="pet-menu-days-row">
                <span class="pet-menu-days">{companionDaysText}</span>
                {#if petRpgEnabled && rpgState}
                  <span
                    class="pet-menu-rpg-pill"
                    title={`等级 Lv.${rpgState.level} · 小鱼干 ${rpgState.coins}`}
                  >
                    Lv.{rpgState.level} · 🐟 {rpgState.coins}
                  </span>
                {/if}
              </div>
            </div>

            <div class="pet-menu-divider"></div>

            {#if petRpgEnabled && rpgState?.pomodoro?.justCompletedNoteId}
              <button
                type="button"
                class="pet-menu-item"
                role="menuitem"
                onclick={() => void handleCompletePomodoroNoteFromMenu()}
              >
                <span class="pet-menu-icon">✅</span>
                <span class="pet-menu-label">完成番茄待办</span>
              </button>
            {/if}

            <button type="button" class="pet-menu-item" role="menuitem" onclick={feedSnack}>
              <span class="pet-menu-icon">🍪</span>
              <span class="pet-menu-label">喂小零食</span>
              <span class="pet-menu-badge">+4</span>
            </button>
            <button type="button" class="pet-menu-item" role="menuitem" onclick={doTummyRoll}>
              <span class="pet-menu-icon">{isRollAllowedForSpecies(species) ? '🤸' : '🐾'}</span>
              <span class="pet-menu-label">{isRollAllowedForSpecies(species) ? '打滚卖萌' : '伸个懒腰'}</span>
              <span class="pet-menu-badge">+2</span>
            </button>
            <button type="button" class="pet-menu-item" role="menuitem" onclick={sayEncouragement}>
              <span class="pet-menu-icon">💬</span>
              <span class="pet-menu-label">讲句悄悄话</span>
            </button>
            <button
              type="button"
              class="pet-menu-item"
              role="menuitem"
              onclick={() => {
                menuOpen = false;
                tossWoolBall();
              }}
            >
              <span class="pet-menu-icon">🧶</span>
              <span class="pet-menu-label">抛毛线球</span>
            </button>

            <div class="pet-menu-divider"></div>

            {#if otherShuttleTargets.length > 0 && onshuttle}
              {#each otherShuttleTargets.slice(0, 2) as target (target.label)}
                <button
                  type="button"
                  class="pet-menu-item is-shuttle"
                  role="menuitem"
                  onclick={() => triggerShuttleDeparture(target.label, target.title, 'menu')}
                >
                  <span class="pet-menu-icon">✨</span>
                  <span class="pet-menu-label">去「{target.title}」</span>
                </button>
              {/each}
            {:else}
              <button
                type="button"
                class="pet-menu-item"
                role="menuitem"
                onclick={triggerManualStroll}
              >
                <span class="pet-menu-icon">🐾</span>
                <span class="pet-menu-label">散步巡逻</span>
              </button>
            {/if}

            <div class="pet-menu-size-box" role="group" aria-label="宠物大小">
              <span class="pet-menu-size-title">宠物大小</span>
              <div class="pet-menu-size-row">
                {#each PET_SIZE_OPTIONS as opt (opt.id)}
                  <button
                    type="button"
                    class="pet-menu-size-pill"
                    class:is-active={petSize === opt.id}
                    title={opt.title}
                    aria-pressed={petSize === opt.id}
                    onclick={() => void selectInWindowPetSize(opt.id)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
            </div>

            <div class="pet-menu-size-box" role="group" aria-label="防打扰与透明度">
              <span class="pet-menu-size-title">防打扰模式</span>
              <div class="pet-menu-size-row">
                {#each INWINDOW_FOCUS_OPTIONS as opt (opt.id)}
                  <button
                    type="button"
                    class="pet-menu-size-pill"
                    class:is-active={petFocusMode === opt.id}
                    title={opt.title}
                    aria-pressed={petFocusMode === opt.id}
                    onclick={() => void selectInWindowFocusMode(opt.id)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
              <label class="pet-menu-opacity-wrap">
                <span class="pet-menu-opacity-head">
                  <span class="pet-menu-size-title">透明度</span>
                  <span class="pet-menu-opacity-val">{effectivePetOpacity}%</span>
                </span>
                <input
                  type="range"
                  class="pet-menu-opacity-slider"
                  min="10"
                  max="100"
                  step="5"
                  value={effectivePetOpacity}
                  aria-label="宠物透明度"
                  oninput={handleInWindowOpacityInput}
                  onchange={(e) => void handleInWindowOpacityCommit(e)}
                />
              </label>
            </div>

            <button
              type="button"
              class="pet-menu-item is-shuttle"
              role="menuitem"
              onclick={openPetHub}
            >
              <span class="pet-menu-icon">🏠</span>
              <span class="pet-menu-label">养成中心</span>
            </button>

            <button
              type="button"
              class="pet-menu-item is-shuttle"
              role="menuitem"
              onclick={() => void switchToDesktopMode()}
            >
              <span class="pet-menu-icon">🖥️</span>
              <span class="pet-menu-label">放出来全桌面溜达</span>
            </button>

            <button type="button" class="pet-menu-item" role="menuitem" onclick={toggleManualNap}>
              <span class="pet-menu-icon">{petAsleep ? '☀️' : '💤'}</span>
              <span class="pet-menu-label">{petAsleep ? '叫醒宠物' : '打个小盹'}</span>
            </button>
          </div>
        {/if}

        <div
          class="pet-visual-layer"
          class:is-previewing={isOpacityPreviewing}
          style={`opacity:${petVisualOpacity};`}
        >
        {#if !menuOpen && bubbleText && !isMutedFocus}
          <div
            class="pet-bubble"
            class:is-sticky-bubble={context === 'sticky'}
            class:is-leaving={bubbleLeaving}
            class:is-align-left={bubbleAlign === 'left'}
            class:is-align-center={bubbleAlign === 'center'}
            class:is-align-right={bubbleAlign === 'right'}
            role="status"
            aria-live="polite"
          >
            {#key bubbleKey}
              <span class="pet-bubble-text">{bubbleText}</span>
            {/key}
          </div>
        {:else if !menuOpen && overdueVisible && !isMutedFocus}
          <button
            type="button"
            class="pet-overdue-sign"
            class:is-leaving={overdueLeaving}
            class:is-align-left={bubbleAlign === 'left'}
            class:is-align-center={bubbleAlign === 'center'}
            class:is-align-right={bubbleAlign === 'right'}
            disabled={overdueLeaving}
            title="点击查看已到期的提醒待办"
            aria-label="有已到期的提醒待办，点击查看"
            onpointerdown={(e) => e.stopPropagation()}
            onclick={(e) => {
              e.stopPropagation();
              if (overdueLeaving) return;
              onoverdueclick?.();
            }}
          >
            <span class="overdue-badge-dot" aria-hidden="true">!</span>
            <span>{OVERDUE_SIGN_TEXT}</span>
            <span class="overdue-stick" aria-hidden="true"></span>
          </button>
        {/if}

        <!-- Sleeping Zzz bubble (finite 3-cycle float + smooth wake fade-out) -->
        {#if zzzVisible}
          <div class="pet-zzz" class:is-leaving={zzzLeaving} aria-hidden="true">
            <span class="zzz-char is-z1">z</span>
            <span class="zzz-char is-z2">z</span>
            <span class="zzz-char is-z3">Z</span>
          </div>
        {/if}

        <!-- Snack crumb burst (finite 1 iteration) -->
        {#if showSnackCrumbs}
          {#key snackBurstKey}
            <div class="pet-snacks" aria-hidden="true">
              <span class="pet-crumb is-c1"></span>
              <span class="pet-crumb is-c2"></span>
              <span class="pet-crumb is-c3"></span>
            </div>
          {/key}
        {/if}

        <!-- Floating hearts -->
        {#if showHearts}
          {#key heartsKey}
            <div class="pet-hearts" aria-hidden="true">
              <svg class="pet-heart-item is-h1" viewBox="0 0 14 12" width="12" height="10">
                <path
                  d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                  fill="#FF6B93"
                />
              </svg>
              <svg class="pet-heart-item is-h2" viewBox="0 0 14 12" width="10" height="9">
                <path
                  d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                  fill="var(--accent, #ff84aa)"
                />
              </svg>
            </div>
          {/key}
        {/if}

        <!-- Playful paw-pat sparkle indicator -->
        {#if showPatPuff}
          <span class="pet-pat-puff" aria-hidden="true">✦</span>
        {/if}

        <!-- Meal bowl / pixel charging dock (outside PetSprite morph wrapper so pose swaps never deform it) -->
        {#if effectiveBowlState !== 'none' && !(species === 'xiaoman' && anim === 'eat' && effectiveBowlState === 'eating')}
          <PetBowl
            {species}
            bowlState={effectiveBowlState}
            side={safeBowlSide}
            spriteWidth={petWidth}
            context={context === 'sticky' ? 'sticky' : 'drawer'}
          />
        {/if}

        <!-- Static Clickable Mystery Box Badge (finite 2s pop ONLY, 0 infinite animations) -->
        {#if showInWindowMysteryBox}
          <button
            type="button"
            class="pet-mystery-box"
            class:is-left={mysteryBoxOnLeft}
            title={`待开启惊喜盲盒 ×${pendingBoxesCount} · 点击拆开`}
            aria-label={`有 ${pendingBoxesCount} 个惊喜盲盒，点击开启`}
            onclick={handleMysteryBoxClick}
          >
            <svg class="pet-mystery-svg" viewBox="0 0 22 22" width="16" height="16" fill="none" aria-hidden="true">
              <rect x="3" y="9" width="16" height="10" rx="2.5" fill="#FDE68A" stroke="#D97706" stroke-width="1.5" />
              <rect x="2" y="6" width="18" height="4" rx="1.6" fill="#FBBF24" stroke="#D97706" stroke-width="1.4" />
              <path d="M11 6 V19" stroke="#F43F5E" stroke-width="2.2" />
              <path d="M11 6 C9.5 3.2 6.5 3.2 7.2 5.4 C7.7 6.3 9.5 6.2 11 6 Z" fill="#F43F5E" />
              <path d="M11 6 C12.5 3.2 15.5 3.2 14.8 5.4 C14.3 6.3 12.5 6.2 11 6 Z" fill="#FB7185" />
            </svg>
            {#if pendingBoxesCount > 1}
              <span class="pet-mystery-count">{pendingBoxesCount}</span>
            {/if}
          </button>
        {/if}

        <button
          bind:this={actorEl}
          type="button"
          class="pet-actor"
          style={`width:${petWidth}px;height:${petHeight}px;${PET_CURSOR_VARS_STYLE}`}
          class:is-sticky-actor={context === 'sticky'}
          class:is-noninteractive={!interactive || isGhostFocus}
          class:is-dragging={isDragging}
          class:is-petting={livePetting && !isDragging}
          class:is-drop-target={isDropTarget}
          class:is-departing={isShuttleDeparting}
          class:is-arriving={isShuttleArriving}
          class:is-anim-land={anim === 'land' && !isShuttleArriving && species !== 'xiaoman' && !customPack}
          class:is-anim-yawn={anim === 'yawn' && species !== 'xiaoman' && !customPack}
          aria-label="桌面宠物，单击互动、双击快捷动作、拖动拎起、摸头撒娇、拖入文本快记、右键打开菜单"
          tabindex={interactive && !isGhostFocus ? 0 : -1}
          onpointerdown={handleActorPointerDown}
          onpointermove={handleActorPointerMove}
          onpointerup={handleActorPointerUp}
          onpointercancel={handleActorPointerUp}
          onpointerleave={handleActorPointerLeave}
          ondragover={handleActorDragOver}
          ondragleave={handleActorDragLeave}
          ondrop={handleActorDrop}
          onclick={handleActorClick}
          oncontextmenu={handleActorContextMenu}
        >
          <span
            class="pet-tilt-wrap"
            style={isDragging ? `transform:rotate(${dangleTilt}deg);` : undefined}
          >
            <span class={`pet-turn-wrap ${turnAnimClass}`}>
              <span class="pet-flip" class:is-facing-left={facing === 'left' && !customPack}>
                <PetSprite
                  {species}
                  {customPack}
                  facingLeft={facing === 'left'}
                  {pose}
                  {anim}
                  size={petWidth}
                  {typingPace}
                  compact={context === 'sticky'}
                  {eyeX}
                  {eyeY}
                  lookX={xiaomanLookX}
                  lookY={xiaomanLookY}
                  {walkCycles}
                  moveSpeed={moveSpeedPx}
                  petting={livePetting}
                  petBias={petHandBias}
                  petLift={petHandLift}
                  sleeping={effectiveSleeping || petAsleep}
                  dormant={effectiveSleeping}
                  onvisualpose={(p) => {
                    visualPose = p;
                  }}
                />
              </span>
            </span>
          </span>
        </button>
        </div>
      </div>
    </div>
  {/if}
{/if}

<style>
  /* Full-overlay promenade stage: strictly pointer-events: none outside pet body, below popovers */
  .pet-drawer-stage {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 12;
    pointer-events: none;
    overflow: hidden;
  }

  .pet-visual-layer {
    position: relative;
    width: 100%;
    height: 100%;
    pointer-events: none;
    transition: opacity 160ms ease;
  }

  .pet-visual-layer.is-previewing {
    transition-duration: 0ms;
  }

  .pet-drawer-stage.is-focus-ghost,
  .pet-drawer-stage.is-focus-ghost .pet-mover,
  .pet-drawer-stage.is-focus-ghost .pet-actor,
  .pet-drawer-stage.is-focus-ghost .pet-mystery-box,
  .pet-drawer-stage.is-focus-ghost .pet-menu,
  .pet-compose-stage.is-focus-ghost,
  .pet-compose-stage.is-focus-ghost .pet-actor,
  .pet-compose-stage.is-focus-ghost .pet-mystery-box,
  .pet-compose-stage.is-focus-ghost .pet-compose-menu {
    pointer-events: none !important;
  }

  .pet-drawer-stage.is-sticky-stage {
    z-index: 6;
  }

  .pet-wool-ball {
    position: absolute;
    left: 0;
    bottom: 0;
    width: 14px;
    height: 14px;
    pointer-events: none;
  }

  .pet-wool-ball-svg {
    display: block;
    animation: zm-pet-ball-in 160ms cubic-bezier(0.34, 1.45, 0.64, 1) 1;
  }

  .pet-wool-ball.is-leaving .pet-wool-ball-svg {
    animation: zm-pet-ball-out 180ms ease-in 1 forwards;
  }

  .pet-mover {
    position: absolute;
    left: 0;
    bottom: 0;
    width: 52px;
    height: 45px;
    pointer-events: none;
    transition: transform 0ms cubic-bezier(0.25, 0.85, 0.35, 1),
      width 180ms cubic-bezier(0.22, 1, 0.36, 1),
      height 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .pet-mover.is-sticky-mover {
    width: 42px;
    height: 36px;
  }

  .pet-mover.is-moving,
  .pet-mover.is-dragging {
    will-change: transform;
  }

  .pet-mover.is-dragging {
    z-index: 16;
    transition-duration: 0ms !important;
  }

  .pet-mover.is-pose-lie .pet-bubble,
  .pet-mover.is-pose-lie .pet-overdue-sign {
    bottom: calc(100% - 2px);
  }

  .pet-mover.is-pose-lie .pet-hearts {
    top: -4px;
  }

  .pet-mover.is-pose-lie .pet-snacks {
    top: 10px;
  }

  .pet-actor {
    position: relative;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    width: 52px;
    height: 45px;
    padding: 0;
    margin: 0;
    border: 0;
    background: transparent;
    cursor: var(--pet-cursor-hover, grab);
    pointer-events: auto;
    touch-action: none;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    transition: opacity 280ms ease,
      transform 280ms cubic-bezier(0.22, 1, 0.36, 1),
      width 180ms cubic-bezier(0.22, 1, 0.36, 1),
      height 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .pet-actor.is-departing {
    opacity: 0;
    transform: translate3d(0, -14px, 0) scale(0.76);
  }

  .pet-actor.is-arriving {
    transform-origin: center bottom;
    animation: zm-pet-arrive-in 360ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .pet-actor.is-petting {
    cursor: var(--pet-cursor-stroke, grab);
  }

  .pet-actor.is-dragging {
    cursor: var(--pet-cursor-grab, grabbing);
  }

  .pet-actor.is-drop-target {
    transform: scale(1.06);
  }

  /* Static Clickable Mystery Box Badge (strictly finite 2s entrance pop, 0 infinite animations) */
  .pet-mystery-box {
    position: absolute;
    right: -24px;
    bottom: 4px;
    width: 24px;
    height: 24px;
    padding: 0;
    margin: 0;
    border-radius: 8px;
    border: 1px solid rgba(245, 158, 11, 0.56);
    background: var(--bg-popover, rgba(255, 248, 235, 0.96));
    box-shadow: 0 3px 10px rgba(180, 108, 18, 0.22);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    pointer-events: auto;
    z-index: 14;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    transition: transform 140ms ease, box-shadow 140ms ease;
    animation: zm-pet-box-pop 2000ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .pet-mystery-box.is-left {
    right: auto;
    left: -24px;
  }

  .pet-mystery-box.is-compose-box {
    right: auto;
    left: -22px;
    bottom: 3px;
    width: 20px;
    height: 20px;
    border-radius: 7px;
  }

  .pet-mystery-box:hover {
    transform: translate3d(0, -2px, 0) scale(1.08);
  }

  .pet-mystery-box:active {
    transform: scale(0.94);
  }

  .pet-mystery-svg {
    display: block;
  }

  .pet-mystery-count {
    position: absolute;
    top: -5px;
    right: -5px;
    min-width: 13px;
    height: 13px;
    padding: 0 3px;
    border-radius: 999px;
    background: #ef4444;
    color: #ffffff;
    font-size: 8px;
    font-weight: 700;
    line-height: 13px;
    text-align: center;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.25);
  }

  .pet-actor.is-sticky-actor {
    width: 42px;
    height: 36px;
  }

  .pet-actor.is-noninteractive {
    pointer-events: none;
    cursor: default;
  }

  .pet-actor:focus-visible {
    border-radius: 10px;
    box-shadow: 0 0 0 2px var(--accent);
  }

  .pet-tilt-wrap {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center top;
    transition: transform 95ms ease-out;
  }

  /* Crisp non-squashing pivot turn (130ms finite settle, width never dips below 92%) */
  .pet-turn-wrap {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
  }

  .pet-turn-wrap.is-turn-a {
    animation: zm-pet-turn-a 130ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .pet-turn-wrap.is-turn-b {
    animation: zm-pet-turn-b 130ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  /* Instant facing flip: never interpolates scaleX through 0 (no paper-cutout squash!) */
  .pet-flip {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
    transform: scaleX(1);
  }

  .pet-flip.is-facing-left {
    transform: scaleX(-1);
  }

  /* Pinned Quick Compose Capsule top-edge perch (clear of left dots & right toolbar) */
  .pet-compose-stage {
    position: absolute;
    top: -27px;
    right: 102px;
    z-index: 8;
    width: 42px;
    height: 36px;
    pointer-events: none;
    transform: translate3d(0, 0, 0);
    transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .pet-compose-stage.is-compose-compact {
    transform: translate3d(0, 35px, 0);
  }

  .pet-actor.is-compose-actor {
    width: 42px;
    height: 36px;
    cursor: pointer;
  }

  /* Empty state static illustration */
  .pet-empty-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 6px 8px 4px;
    pointer-events: none;
  }

  .pet-empty-caption {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--text-muted);
    text-align: center;
  }

  /* Speech Bubble */
  .pet-bubble {
    position: absolute;
    bottom: calc(100% + 6px);
    max-width: 214px;
    width: max-content;
    padding: 5px 9px;
    border-radius: 10px;
    background: var(--bg-popover);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    font-size: 11px;
    line-height: 1.4;
    font-weight: 500;
    white-space: normal;
    word-break: break-word;
    pointer-events: none;
    transition: bottom 220ms cubic-bezier(0.22, 1, 0.36, 1);
    animation: zm-pet-bubble-in 200ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .pet-bubble.is-leaving {
    animation: zm-pet-bubble-out 160ms ease-in 1 forwards;
  }

  .pet-bubble-text {
    display: inline-block;
    animation: zm-pet-text-swap 140ms ease-out 1;
  }

  .pet-bubble.is-sticky-bubble {
    max-width: 178px;
    font-size: 10.5px;
    padding: 4px 8px;
  }

  .pet-bubble.is-compose-bubble {
    bottom: auto;
    top: 2px;
    right: calc(100% + 6px);
    left: auto;
    max-width: 196px;
    font-size: 10.5px;
    padding: 3px 8px;
    white-space: nowrap;
  }

  .pet-bubble.is-align-left,
  .pet-overdue-sign.is-align-left,
  .pet-menu.is-align-left {
    left: 0;
    right: auto;
  }

  .pet-bubble.is-align-center,
  .pet-overdue-sign.is-align-center,
  .pet-menu.is-align-center {
    left: 50%;
    transform: translateX(-50%);
  }

  .pet-bubble.is-align-right,
  .pet-overdue-sign.is-align-right,
  .pet-menu.is-align-right {
    right: 0;
    left: auto;
  }

  /* Interactive In-Window Context Menu (Drawer & Sticky) */
  .pet-menu {
    position: absolute;
    bottom: calc(100% + 10px);
    z-index: 25;
    width: 204px;
    max-height: 360px;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    padding: 7px;
    border-radius: 13px;
    background: var(--bg-popover, rgba(255, 255, 255, 0.94));
    color: var(--text-primary);
    border: 1px solid var(--border-subtle, rgba(0, 0, 0, 0.1));
    box-shadow: var(--shadow-popover, 0 10px 28px rgba(0, 0, 0, 0.16));
    pointer-events: auto;
    display: flex;
    flex-direction: column;
    gap: 3px;
    animation: zm-pet-bubble-in 160ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .pet-menu-opacity-wrap {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin-top: 2px;
    cursor: pointer;
  }

  .pet-menu-opacity-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
  }

  .pet-menu-opacity-val {
    font-size: 9.5px;
    font-weight: 600;
    color: var(--accent, #0a84ff);
    font-variant-numeric: tabular-nums;
  }

  .pet-menu-opacity-slider {
    width: 100%;
    height: 15px;
    margin: 0;
    accent-color: var(--accent, #0a84ff);
    cursor: pointer;
  }

  .pet-menu-header {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 3px 6px 4px;
  }

  .pet-menu-mood {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 10.5px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .pet-menu-score {
    font-size: 10px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .pet-menu-hearts {
    display: flex;
    align-items: center;
    gap: 3px;
    line-height: 1;
  }

  .pet-menu-heart {
    font-size: 10px;
    color: var(--border-strong, rgba(128, 128, 128, 0.3));
  }

  .pet-menu-heart.is-filled {
    color: #ff6b93;
  }

  .pet-menu-days-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px;
  }

  .pet-menu-days {
    font-size: 9.5px;
    font-weight: 500;
    color: var(--text-muted);
    line-height: 1.25;
  }

  .pet-menu-rpg-pill {
    padding: 1px 5px;
    border-radius: 999px;
    background: var(--accent-soft, rgba(245, 158, 11, 0.16));
    color: var(--accent, #b45309);
    font-size: 8.5px;
    font-weight: 700;
    line-height: 1.3;
    white-space: nowrap;
  }

  .pet-menu-divider {
    height: 1px;
    margin: 2px 4px;
    background: var(--border-subtle, rgba(0, 0, 0, 0.08));
  }

  .pet-menu-item {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 5px 7px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 11.5px;
    font-weight: 500;
    line-height: 1.2;
    text-align: left;
    cursor: pointer;
    transition: background-color 120ms ease;
  }

  .pet-menu-item:hover {
    background: var(--bg-surface-hover, rgba(0, 0, 0, 0.06));
  }

  .pet-menu-item.is-shuttle {
    color: var(--accent, #0a84ff);
    font-weight: 600;
  }

  .pet-menu-size-box {
    padding: 4px 5px 5px;
    margin: 2px 0;
    border-radius: 7px;
    background: var(--bg-surface-hover, rgba(0, 0, 0, 0.04));
    border: 1px solid var(--border-subtle, rgba(0, 0, 0, 0.08));
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pet-menu-size-title {
    font-size: 9.5px;
    font-weight: 600;
    color: var(--text-secondary);
    line-height: 1.2;
  }

  .pet-menu-size-row {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .pet-menu-size-pill {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--border-subtle, rgba(0, 0, 0, 0.1));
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

  .pet-menu-size-pill:hover {
    background: var(--accent-soft, rgba(10, 132, 255, 0.14));
    color: var(--accent, #0a84ff);
  }

  .pet-menu-size-pill.is-active {
    background: var(--accent, #0a84ff);
    border-color: var(--accent, #0a84ff);
    color: #ffffff;
    font-weight: 600;
  }

  .pet-menu-icon {
    flex-shrink: 0;
    font-size: 12px;
    line-height: 1;
  }

  .pet-menu-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pet-menu-badge {
    flex-shrink: 0;
    font-size: 9.5px;
    font-weight: 700;
    padding: 1px 5px;
    border-radius: 999px;
    background: var(--accent-soft, rgba(255, 107, 147, 0.14));
    color: var(--accent, #ff6b93);
  }

  /* Compact Horizontal Pill Menu for 112px Quick Compose Capsule */
  .pet-compose-menu {
    position: absolute;
    top: 3px;
    right: calc(100% + 6px);
    z-index: 25;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 3px 5px;
    border-radius: 999px;
    background: var(--bg-popover, rgba(255, 255, 255, 0.94));
    border: 1px solid var(--border-subtle, rgba(0, 0, 0, 0.1));
    box-shadow: var(--shadow-popover, 0 8px 20px rgba(0, 0, 0, 0.14));
    pointer-events: auto;
    animation: zm-pet-bubble-in 150ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .pet-compose-menu-btn {
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    font-size: 12px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 120ms ease, transform 120ms ease;
  }

  .pet-compose-menu-btn:hover {
    background: var(--bg-surface-hover, rgba(0, 0, 0, 0.08));
    transform: scale(1.1);
  }

  .pet-compose-menu-btn.is-shuttle {
    background: var(--accent-soft, rgba(10, 132, 255, 0.14));
  }

  /* Snack Crumb Particles (FINITE 1 iteration) */
  .pet-snacks {
    position: absolute;
    top: 2px;
    left: 50%;
    width: 28px;
    height: 18px;
    margin-left: -14px;
    pointer-events: none;
    transition: top 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .pet-snacks.is-compose-snacks {
    top: 4px;
  }

  .pet-crumb {
    position: absolute;
    bottom: 2px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: #e9a34e;
    opacity: 0;
  }

  .pet-crumb.is-c1 {
    left: 6px;
    animation: zm-pet-crumb-l 780ms ease-out 1 forwards;
  }

  .pet-crumb.is-c2 {
    left: 12px;
    background: #f5c372;
    animation: zm-pet-crumb-c 780ms ease-out 70ms 1 forwards;
  }

  .pet-crumb.is-c3 {
    right: 5px;
    background: #d9823c;
    animation: zm-pet-crumb-r 780ms ease-out 120ms 1 forwards;
  }

  /* Overdue Mini Signboard (clickable to jump straight to earliest overdue reminder) */
  .pet-overdue-sign {
    position: absolute;
    bottom: calc(100% + 7px);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    width: max-content;
    padding: 3px 8px;
    border-radius: 7px;
    background: var(--bg-popover);
    color: var(--danger);
    border: 1.5px solid var(--danger);
    box-shadow: var(--shadow-popover);
    font-family: inherit;
    font-size: 10.5px;
    font-weight: 700;
    line-height: 1.3;
    white-space: nowrap;
    appearance: none;
    outline: none;
    pointer-events: auto;
    cursor: pointer;
    transition:
      bottom 180ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 140ms ease,
      filter 140ms ease;
    animation: zm-pet-bubble-in 220ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .pet-overdue-sign:not(.is-leaving):hover {
    bottom: calc(100% + 9px);
    filter: brightness(1.04);
    box-shadow: 0 5px 14px rgba(239, 68, 68, 0.24);
  }

  .pet-overdue-sign:not(.is-leaving):active {
    bottom: calc(100% + 6px);
  }

  .pet-overdue-sign:focus-visible {
    box-shadow:
      0 0 0 2px var(--danger),
      var(--shadow-popover);
  }

  .pet-overdue-sign.is-leaving {
    pointer-events: none;
    animation: zm-pet-bubble-out 150ms ease-in 1 forwards;
  }

  .overdue-badge-dot {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--danger);
    color: #ffffff;
    font-size: 9px;
    font-weight: 800;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .overdue-stick {
    position: absolute;
    left: 50%;
    bottom: -7px;
    width: 2.5px;
    height: 7px;
    margin-left: -1.25px;
    border-radius: 1px;
    background: var(--danger);
  }

  /* Sleeping Zzz (FINITE 3 cycles) */
  .pet-zzz {
    position: absolute;
    top: -12px;
    right: -4px;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    pointer-events: none;
    font-family: var(--font-sans);
    font-weight: 700;
    color: var(--accent);
    animation: zm-pet-zzz-fade-in 180ms ease-out 1;
  }

  .pet-zzz.is-leaving {
    animation: zm-pet-zzz-fade-out 160ms ease-in 1 forwards;
  }

  .zzz-char {
    display: inline-block;
    line-height: 1;
    opacity: 0.72;
    animation: zm-pet-zzz-finite 1500ms ease-in-out 3 forwards;
  }

  .zzz-char.is-z1 {
    font-size: 9px;
    animation-delay: 0ms;
  }

  .zzz-char.is-z2 {
    font-size: 11px;
    animation-delay: 240ms;
  }

  .zzz-char.is-z3 {
    font-size: 13px;
    animation-delay: 480ms;
  }

  /* Floating hearts (FINITE 1 iteration) */
  .pet-hearts {
    position: absolute;
    top: -12px;
    left: 50%;
    width: 30px;
    height: 22px;
    margin-left: -15px;
    pointer-events: none;
    transition: top 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .pet-hearts.is-compose-hearts {
    top: -6px;
  }

  .pet-heart-item {
    position: absolute;
    bottom: 0;
    opacity: 0;
  }

  .pet-heart-item.is-h1 {
    left: 3px;
    animation: zm-pet-heart-rise 900ms ease-out 1 forwards;
  }

  .pet-heart-item.is-h2 {
    right: 2px;
    animation: zm-pet-heart-rise-b 900ms ease-out 140ms 1 forwards;
  }

  /* Playful paw pat puff */
  .pet-pat-puff {
    position: absolute;
    right: -8px;
    top: 20px;
    font-size: 12px;
    line-height: 1;
    color: var(--accent);
    pointer-events: none;
    animation: zm-pet-puff 420ms ease-out 2 forwards;
  }

  /* Organic squash-and-stretch actor animations (no robotic 360-degree spins!) */
  .pet-actor.is-anim-land {
    transform-origin: center bottom;
    animation: zm-pet-land 340ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .pet-actor.is-anim-yawn {
    transform-origin: center bottom;
    animation: zm-pet-yawn 1100ms ease-in-out 1;
  }

  @keyframes zm-pet-turn-a {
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

  @keyframes zm-pet-turn-b {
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

  @keyframes zm-pet-ball-in {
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

  @keyframes zm-pet-ball-out {
    from {
      opacity: 1;
      transform: scale(1);
    }
    to {
      opacity: 0;
      transform: scale(0.45);
    }
  }

  @keyframes zm-pet-arrive-in {
    0% {
      opacity: 0;
      transform: translate3d(0, -14px, 0) scale(0.84, 1.12);
    }
    52% {
      opacity: 1;
      transform: translate3d(0, 1px, 0) scale(1.12, 0.88);
    }
    78% {
      opacity: 1;
      transform: translate3d(0, -1px, 0) scale(0.97, 1.03);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-pet-bubble-out {
    from {
      opacity: 1;
      margin-bottom: 0;
    }
    to {
      opacity: 0;
      margin-bottom: 4px;
    }
  }

  @keyframes zm-pet-text-swap {
    from {
      opacity: 0.25;
      transform: translate3d(0, 2px, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  @keyframes zm-pet-zzz-fade-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes zm-pet-zzz-fade-out {
    from {
      opacity: 1;
    }
    to {
      opacity: 0;
    }
  }

  @keyframes zm-pet-bubble-in {
    from {
      opacity: 0;
      margin-bottom: -4px;
    }
    to {
      opacity: 1;
      margin-bottom: 0;
    }
  }

  @keyframes zm-pet-zzz-finite {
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

  @keyframes zm-pet-heart-rise {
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

  @keyframes zm-pet-heart-rise-b {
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

  @keyframes zm-pet-puff {
    0% {
      opacity: 0;
      transform: scale(0.5);
    }
    45% {
      opacity: 1;
      transform: translate3d(3px, -2px, 0) scale(1.15);
    }
    100% {
      opacity: 0;
      transform: translate3d(6px, -4px, 0) scale(0.8);
    }
  }

  @keyframes zm-pet-crumb-l {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.6);
    }
    25% {
      opacity: 1;
      transform: translate3d(-6px, -9px, 0) scale(1.1);
    }
    100% {
      opacity: 0;
      transform: translate3d(-12px, 4px, 0) scale(0.7);
    }
  }

  @keyframes zm-pet-crumb-c {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.6);
    }
    25% {
      opacity: 1;
      transform: translate3d(0, -12px, 0) scale(1.15);
    }
    100% {
      opacity: 0;
      transform: translate3d(2px, 3px, 0) scale(0.7);
    }
  }

  @keyframes zm-pet-crumb-r {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.6);
    }
    25% {
      opacity: 1;
      transform: translate3d(6px, -9px, 0) scale(1.1);
    }
    100% {
      opacity: 0;
      transform: translate3d(12px, 4px, 0) scale(0.7);
    }
  }

  @keyframes zm-pet-land {
    0% {
      transform: scale(0.92, 1.1);
    }
    36% {
      transform: scale(1.18, 0.82);
    }
    72% {
      transform: scale(0.96, 1.05);
    }
    100% {
      transform: scale(1, 1);
    }
  }

  @keyframes zm-pet-yawn {
    0%,
    100% {
      transform: scale(1, 1);
    }
    40% {
      transform: scale(1.04, 1.07);
    }
    70% {
      transform: scale(1.02, 1.05);
    }
  }

  @keyframes zm-pet-box-pop {
    0% {
      opacity: 0;
      transform: translate3d(0, 7px, 0) scale(0.45) rotate(-8deg);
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

  @media (prefers-reduced-motion: reduce) {
    .pet-mover,
    .pet-actor,
    .pet-mystery-box,
    .pet-flip,
    .pet-tilt-wrap,
    .pet-bubble,
    .pet-overdue-sign,
    .pet-hearts,
    .pet-snacks,
    .pet-compose-stage {
      transition-duration: 0ms !important;
    }

    .pet-turn-wrap.is-turn-a,
    .pet-turn-wrap.is-turn-b,
    .pet-wool-ball-svg,
    .pet-bubble,
    .pet-menu,
    .pet-compose-menu,
    .pet-mystery-box,
    .pet-crumb,
    .pet-overdue-sign,
    .zzz-char,
    .pet-heart-item,
    .pet-pat-puff,
    .pet-actor.is-anim-land,
    .pet-actor.is-anim-yawn {
      animation: none !important;
    }

    .pet-actor.is-arriving,
    .pet-bubble-text {
      animation: zm-pet-zzz-fade-in 100ms linear 1 !important;
    }

    .pet-bubble.is-leaving,
    .pet-overdue-sign.is-leaving,
    .pet-zzz.is-leaving,
    .pet-wool-ball.is-leaving .pet-wool-ball-svg {
      animation: zm-pet-zzz-fade-out 100ms linear 1 forwards !important;
    }

    .pet-heart-item.is-h1 {
      opacity: 1;
      transform: translate3d(0, -6px, 0);
    }
  }
</style>
