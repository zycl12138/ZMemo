<script lang="ts">
  import { untrack } from 'svelte';
  import type { ConcreteSkinId } from '../skins/types';
  import PetSprite from './PetSprite.svelte';
  import {
    clearPetInstanceActive,
    hasEmptyPetActive,
    setEmptyPetActive,
    setPetInstanceActive
  } from './active.svelte';
  import { onPet, type PetEvent } from './bus';
  import {
    ALL_DONE_LINES,
    EMPTY_STATE_TEXT,
    LATE_NIGHT_LINE,
    OVERDUE_SIGN_TEXT,
    PETTED_LINES,
    WARM_LINES,
    pickRandomLine
  } from './lines';
  import {
    isLateNight,
    resolvePetSpecies,
    type PetAnim,
    type PetContext,
    type PetPose
  } from './species';

  interface Props {
    petId: string;
    skinId: ConcreteSkinId;
    context: PetContext;
    interactive: boolean;
    sleeping: boolean;
    composeCompact?: boolean;
  }

  let {
    petId,
    skinId,
    context,
    interactive,
    sleeping,
    composeCompact = false
  }: Props = $props();

  const MISCHIEF_COOLDOWN_MS = 20_000;
  const MISCHIEF_CHANCE = 0.3;
  const IDLE_WANDER_MIN_MS = 45_000;
  const IDLE_WANDER_RANGE_MS = 45_000;
  const IDLE_SLEEP_MS = 180_000;
  const EYE_TRACK_RADIUS = 84;
  const TEASE_COOLDOWN_MS = 2200;
  const STROKE_TRIGGER_PX = 24;
  const GRAVITY_PX_S2 = 1520;

  let instanceId = `pet-${Math.random().toString(36).slice(2, 10)}`;

  const species = $derived(resolvePetSpecies(petId, skinId));
  const petWidth = $derived(context === 'drawer' ? 52 : 42);
  const petHeight = $derived(context === 'drawer' ? 45 : 36);
  const isStageContext = $derived(context === 'drawer' || context === 'sticky');

  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  const effectiveSleeping = $derived(sleeping || docHidden);
  const hiddenByEmpty = $derived(context === 'drawer' && hasEmptyPetActive());

  // Core presentation state
  let pose = $state<PetPose>('sit');
  let anim = $state<PetAnim>('none');
  let facing = $state<'left' | 'right'>('right');
  let petX = $state(244);
  let petBottom = $state(30);
  let moveDurationMs = $state(0);
  let walkCycles = $state(6);

  let eyeX = $state(0);
  let eyeY = $state(0);
  let lookingUp = $state(false);
  let petAsleep = $state(false);
  let mischiefActive = $state(false);
  let showPatPuff = $state(false);
  let overdueCount = $state(0);

  // Shimeji drag, dangle & throw physics state
  let isDragging = $state(false);
  let isAirborne = $state(false);
  let dangleTilt = $state(0);

  // Bouncing wool ball state
  let ballActive = $state(false);
  let ballX = $state(120);
  let ballBottom = $state(30);
  let ballRot = $state(0);

  // Speech bubble & hearts
  let bubbleText = $state('');
  let bubbleKey = $state(0);
  let heartsKey = $state(0);
  let showHearts = $state(false);
  let activeTimerCount = $state(0);

  let stageEl = $state<HTMLDivElement | null>(null);
  let actorEl = $state<HTMLButtonElement | null>(null);
  let stageWidth = $state(348);

  // Non-reactive timers & rAF handles
  const trackedTimers = new Set<ReturnType<typeof setTimeout>>();
  let wanderTimer: ReturnType<typeof setTimeout> | null = null;
  let sleepTimer: ReturnType<typeof setTimeout> | null = null;
  let actionTimer: ReturnType<typeof setTimeout> | null = null;
  let stepTimer: ReturnType<typeof setTimeout> | null = null;
  let bubbleTimer: ReturnType<typeof setTimeout> | null = null;
  let heartTimer: ReturnType<typeof setTimeout> | null = null;
  let mischiefTimer: ReturnType<typeof setTimeout> | null = null;
  let typingTimer: ReturnType<typeof setTimeout> | null = null;
  let pettedTimer: ReturnType<typeof setTimeout> | null = null;
  let clickDisambigTimer: ReturnType<typeof setTimeout> | null = null;

  let physicsRaf: number | null = null;
  let ballRaf: number | null = null;

  // Interaction bookkeeping
  let lastActivityAt = Date.now();
  let lastMouseActivityAt = 0;
  let lastMischiefAt = -MISCHIEF_COOLDOWN_MS;
  let lastTeaseAt = 0;
  let lastPettedQuoteAt = 0;
  let lastWarmLineIdx = -1;
  let lastPettedLineIdx = -1;
  let lastAllDoneLineIdx = -1;
  let clickCombo = 0;
  let lastClickAt = 0;
  let yawnedThisOpen = false;
  let stickyInitialized = false;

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
    dangleTilt = 0;
  }

  function clearAllTimers(): void {
    stopPhysicsLoops();
    trackedTimers.forEach((id) => clearTimeout(id));
    trackedTimers.clear();
    wanderTimer = null;
    sleepTimer = null;
    actionTimer = null;
    stepTimer = null;
    bubbleTimer = null;
    heartTimer = null;
    mischiefTimer = null;
    typingTimer = null;
    pettedTimer = null;
    clickDisambigTimer = null;
    activeTimerCount = 0;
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
    const footer = stageEl?.parentElement?.querySelector('.drawer-footer') as HTMLElement | null;
    const footerH = footer ? footer.offsetHeight : 24;
    const bezelOffset = skinId === 'pixel-pet' ? 8 : 2;
    const floorBottom = Math.max(footerH, 6) + bezelOffset;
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

  function showSpeechBubble(text: string, durationMs = 3400): void {
    bubbleTimer = cancelTimer(bubbleTimer);
    bubbleText = text;
    bubbleKey += 1;
    bubbleTimer = scheduleTimer(() => {
      bubbleTimer = null;
      bubbleText = '';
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

  function settleToRestPose(): void {
    anim = 'none';
    moveDurationMs = 0;
    lookingUp = false;
    showPatPuff = false;
    isBeingPetted = false;
    if (overdueCount > 0 && interactive && context === 'drawer') {
      pose = 'worried';
    } else {
      pose = 'sit';
    }
  }

  function wakeIfAsleep(): void {
    if (petAsleep) {
      petAsleep = false;
      pose = overdueCount > 0 && interactive ? 'worried' : 'sit';
      anim = 'none';
    }
  }

  function scheduleIdleCycle(): void {
    wanderTimer = cancelTimer(wanderTimer);
    sleepTimer = cancelTimer(sleepTimer);

    if (
      context !== 'drawer' ||
      !interactive ||
      effectiveSleeping ||
      !species ||
      petAsleep ||
      hiddenByEmpty
    ) {
      return;
    }

    const elapsed = Date.now() - lastActivityAt;
    const remainingToSleep = Math.max(1000, IDLE_SLEEP_MS - elapsed);

    sleepTimer = scheduleTimer(() => {
      sleepTimer = null;
      enterSleepPose();
    }, remainingToSleep);

    const wanderDelay = Math.round(IDLE_WANDER_MIN_MS + Math.random() * IDLE_WANDER_RANGE_MS);
    if (wanderDelay + 3500 < remainingToSleep) {
      wanderTimer = scheduleTimer(() => {
        wanderTimer = null;
        startIdleWander();
      }, wanderDelay);
    }
  }

  function markUserActivity(): void {
    lastActivityAt = Date.now();
    wakeIfAsleep();
    scheduleIdleCycle();
  }

  function enterSleepPose(): void {
    if (context !== 'drawer' || !interactive || effectiveSleeping || !species || hiddenByEmpty) return;
    clearAllTimers();

    const { width, floorBottom } = measurePromenade();
    mischiefActive = false;
    isDragging = false;
    isBeingPetted = false;
    petBottom = floorBottom;
    petX = clampPromenadeX(petX, width);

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
    pose = 'walk';
    anim = 'walk';
    moveDurationMs = duration;
    petX = targetX;

    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      if (onArrived) {
        onArrived();
      } else {
        settleToRestPose();
      }
    }, Math.max(50, duration + 35));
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
      settleToRestPose();
      const remainingToSleep = IDLE_SLEEP_MS - (Date.now() - lastActivityAt);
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

  function runDrawerOpenedWalkIn(): void {
    const { width, floorBottom } = measurePromenade();
    const side = getDockSide();
    const startX = side === 'right' ? width - 10 : -petWidth + 10;
    const restX =
      side === 'right'
        ? clampPromenadeX(width - petWidth - 52, width)
        : clampPromenadeX(48, width);

    stopPhysicsLoops();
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
      settleToRestPose();
      maybeLateNightYawn();
      return;
    }

    moveDurationMs = 0;
    petX = startX;
    walkCycles = 5;
    pose = 'walk';
    anim = 'walk';

    stepTimer = scheduleTimer(() => {
      stepTimer = null;
      moveDurationMs = 1320;
      petX = restX;

      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
        maybeLateNightYawn();
      }, 1350);
    }, 30);
  }

  function maybeLateNightYawn(): void {
    if (yawnedThisOpen || !interactive || effectiveSleeping) return;
    if (!isLateNight()) return;
    yawnedThisOpen = true;
    pose = 'sit';
    anim = 'yawn';
    showSpeechBubble(LATE_NIGHT_LINE, 3800);
    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose();
    }, 1150);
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
    if (context === 'drawer') {
      markUserActivity();
    } else {
      wakeIfAsleep();
    }
    pose = 'sit';
    anim = 'type';
    typingTimer = cancelTimer(typingTimer);
    typingTimer = scheduleTimer(() => {
      typingTimer = null;
      if (anim === 'type') {
        settleToRestPose();
      }
    }, 380);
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
      }, 760);
      return;
    }
    pose = 'stand';
    anim = 'perk';
    lookingUp = true;
    eyeX = 0;
    eyeY = -1.9;
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      lookingUp = false;
      eyeX = 0;
      eyeY = 0;
      settleToRestPose();
    }, 1050);
  }

  function triggerNoteCompletedReaction(): void {
    if (effectiveSleeping) return;
    triggerHearts();
    if (!interactive || isDragging || isAirborne) return;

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
      settleToRestPose();
    }, 920);
  }

  function triggerAllDoneCelebration(): void {
    if (effectiveSleeping) return;
    overdueCount = 0;
    triggerHearts();
    if (!interactive || isDragging || isAirborne) return;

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
      settleToRestPose();
    }, 1150);
  }

  // Grounded promenade trot + upward glance/paw wave (always respects gravity!)
  function triggerRowHoverMischief(_top: number, left: number, _height: number): void {
    if (
      context !== 'drawer' ||
      !interactive ||
      effectiveSleeping ||
      mischiefActive ||
      isDragging ||
      isAirborne ||
      ballActive ||
      isBeingPetted ||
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
        settleToRestPose();
      }, 1050);
    });
  }

  function handleOverdueEvent(count: number): void {
    const nextCount = Math.max(0, count);
    const prevCount = overdueCount;
    overdueCount = nextCount;
    if (context !== 'drawer') return;

    if (nextCount === 0) {
      if (pose === 'worried') {
        pose = 'sit';
        if (anim === 'worried-shake') {
          actionTimer = cancelTimer(actionTimer);
          anim = 'none';
        }
      }
      return;
    }

    if (!interactive || effectiveSleeping) return;

    wakeIfAsleep();
    if (mischiefActive || isDragging || isAirborne || ballActive || anim === 'walk') return;
    if (prevCount === 0 || pose !== 'worried') {
      actionTimer = cancelTimer(actionTimer);
      pose = 'worried';
      anim = 'worried-shake';
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        anim = 'none';
        if (overdueCount > 0 && !petAsleep) {
          pose = 'worried';
        }
      }, 680);
    }
  }

  // Progressive single-click affection: 1st wag & tilt -> 2nd bouncy hop -> 3rd shy hearts + warm quote
  function runProgressiveSingleClick(): void {
    if (!interactive || effectiveSleeping || isDragging || isAirborne) return;
    if (context === 'drawer') {
      markUserActivity();
    } else {
      wakeIfAsleep();
    }

    const now = Date.now();
    if (now - lastClickAt > 4500) {
      clickCombo = 0;
    }
    lastClickAt = now;
    const step = clickCombo % 3;
    clickCombo = (clickCombo + 1) % 3;

    actionTimer = cancelTimer(actionTimer);
    typingTimer = cancelTimer(typingTimer);
    pettedTimer = cancelTimer(pettedTimer);
    isBeingPetted = false;

    if (step === 0) {
      pose = context === 'compose' ? 'sit' : 'stand';
      anim = 'tilt';
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
      }, 820);
    } else if (step === 1) {
      pose = 'happy';
      anim = 'hop';
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
      }, 880);
    } else {
      pose = 'happy';
      anim = 'shy';
      triggerHearts();
      const picked = pickRandomLine(WARM_LINES, lastWarmLineIdx);
      lastWarmLineIdx = picked.index;
      showSpeechBubble(picked.text, 3600);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
      }, 950);
    }
  }

  // Double-click bouncing wool ball chase (vscode-pets style, 0% idle CPU after settle)
  function tossWoolBall(): void {
    if (!interactive || effectiveSleeping || isDragging || isAirborne) return;
    if (context === 'drawer') {
      markUserActivity();
    } else {
      wakeIfAsleep();
    }

    if (!isStageContext || prefersReducedMotion()) {
      pose = 'happy';
      anim = 'celebrate';
      triggerHearts();
      actionTimer = cancelTimer(actionTimer);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
      }, 950);
      return;
    }

    stopPhysicsLoops();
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

    // Throw away from current pet corner so pet gets a lively chase
    const throwRight = petX < width * 0.48;
    let bx = Math.max(minBallX, Math.min(maxBallX, petX + (throwRight ? petWidth - 4 : 4)));
    let by = floorBottom + 16;
    let bvx = (throwRight ? 1 : -1) * (175 + Math.random() * 85);
    let bvy = 235 + Math.random() * 75;
    let bRot = 0;

    ballActive = true;
    ballX = Math.round(bx);
    ballBottom = Math.round(by);
    ballRot = 0;

    let petPosX = petX;
    let battedOnce = false;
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
        bvx = Math.abs(bvx) * 0.72;
      } else if (bx > maxBallX) {
        bx = maxBallX;
        bvx = -Math.abs(bvx) * 0.72;
      }

      if (by <= floorBottom + 2) {
        by = floorBottom + 2;
        if (Math.abs(bvy) > 55) {
          bvy = Math.abs(bvy) * 0.56;
          bvx *= 0.88;
        } else {
          bvy = 0;
          bvx *= Math.pow(0.24, dt);
        }
      }

      bRot += bvx * dt * 4.2;
      ballX = Math.round(bx);
      ballBottom = Math.round(by);
      ballRot = Math.round(bRot);

      // Pet chases ball smoothly along promenade
      const petCenterX = petPosX + petWidth * 0.5;
      const dx = bx + 7 - petCenterX;
      const dist = Math.abs(dx);
      if (dist > 14) {
        facing = dx >= 0 ? 'right' : 'left';
        const step = Math.sign(dx) * Math.min(dist, 148 * dt);
        petPosX = clampPromenadeX(petPosX + step, width);
        petX = Math.round(petPosX);
        petBottom = floorBottom;
      } else if (!battedOnce && by <= floorBottom + 20) {
        // Playful bat once!
        battedOnce = true;
        const batDir = bx > width * 0.5 ? -1 : 1;
        bvx = batDir * 155;
        bvy = 160;
        facing = batDir > 0 ? 'right' : 'left';
        pose = 'stand';
        anim = 'pat';
        showPatPuff = true;
        stepTimer = cancelTimer(stepTimer);
        stepTimer = scheduleTimer(() => {
          stepTimer = null;
          showPatPuff = false;
          if (ballActive) {
            pose = 'walk';
            anim = 'walk';
          }
        }, 320);
      }

      if (battedOnce && Math.abs(bvx) < 16 && by <= floorBottom + 3 && dist <= 26) {
        settledFrames += 1;
      } else {
        settledFrames = 0;
      }

      if (settledFrames > 14) {
        ballRaf = null;
        ballActive = false;
        pose = 'happy';
        anim = 'hop';
        triggerHearts();
        actionTimer = cancelTimer(actionTimer);
        actionTimer = scheduleTimer(() => {
          actionTimer = null;
          settleToRestPose();
        }, 720);
        return;
      }

      ballRaf = requestAnimationFrame(tick);
    };

    ballRaf = requestAnimationFrame(tick);
  }

  function handleActorClick(): void {
    if (!interactive || effectiveSleeping || didDragThisPointer) {
      didDragThisPointer = false;
      return;
    }

    if (clickDisambigTimer !== null) {
      clickDisambigTimer = cancelTimer(clickDisambigTimer);
      tossWoolBall();
      return;
    }

    clickDisambigTimer = scheduleTimer(() => {
      clickDisambigTimer = null;
      runProgressiveSingleClick();
    }, 195);
  }

  // Shimeji in-window pointer drag + dangle + throw parabolic physics
  function handleActorPointerDown(event: PointerEvent): void {
    if (event.button !== 0 || !interactive || effectiveSleeping || !isStageContext) return;
    if (context === 'drawer') {
      markUserActivity();
    } else {
      wakeIfAsleep();
    }

    pointerDownActive = true;
    pointerIdActive = event.pointerId;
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
    if (!interactive || effectiveSleeping) return;

    // 1. Active drag -> lift & dangle with horizontal velocity tilt
    if (pointerDownActive && event.pointerId === pointerIdActive && isStageContext) {
      const dx = event.clientX - dragStartClientX;
      const dy = event.clientY - dragStartClientY;

      if (!isDragging && Math.hypot(dx, dy) > 5) {
        isDragging = true;
        didDragThisPointer = true;
        clickDisambigTimer = cancelTimer(clickDisambigTimer);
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
        anim = 'dangle';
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

      if ((strokeReversals >= 1 && strokeTotalDist >= STROKE_TRIGGER_PX) || isBeingPetted) {
        activateHeadStrokePetting();
      }
    }
  }

  function activateHeadStrokePetting(): void {
    if (context === 'drawer') {
      markUserActivity();
    } else {
      wakeIfAsleep();
    }

    const wasAlreadyPetted = isBeingPetted;
    isBeingPetted = true;
    actionTimer = cancelTimer(actionTimer);
    typingTimer = cancelTimer(typingTimer);
    pose = 'petted';
    anim = 'petted';

    if (!wasAlreadyPetted) {
      triggerHearts();
      const now = Date.now();
      if (now - lastPettedQuoteAt > 4800) {
        lastPettedQuoteAt = now;
        const picked = pickRandomLine(PETTED_LINES, lastPettedLineIdx);
        lastPettedLineIdx = picked.index;
        showSpeechBubble(picked.text, 2800);
      }
    }

    pettedTimer = cancelTimer(pettedTimer);
    pettedTimer = scheduleTimer(() => {
      pettedTimer = null;
      isBeingPetted = false;
      strokeLastX = null;
      strokeTotalDist = 0;
      strokeReversals = 0;
      if (pose === 'petted') {
        settleToRestPose();
      }
    }, 680);
  }

  function handleActorPointerLeave(): void {
    strokeLastX = null;
    strokeDir = 0;
    strokeSegDist = 0;
    strokeTotalDist = 0;
    strokeReversals = 0;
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
      } else if (x > maxX) {
        x = maxX;
        vx = -Math.abs(vx) * 0.62;
        facing = 'left';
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
          settleToRestPose();
        }, 340);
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
        settleToRestPose();
      }, 340);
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
        triggerNoteAddedReaction();
      } else if (evt.type === 'note-completed') {
        triggerNoteCompletedReaction();
      } else if (evt.type === 'all-done') {
        triggerAllDoneCelebration();
      }
      return;
    }

    // context === 'drawer'
    switch (evt.type) {
      case 'drawer-opened':
        lastActivityAt = Date.now();
        yawnedThisOpen = false;
        if (interactive) {
          runDrawerOpenedWalkIn();
          scheduleIdleCycle();
        }
        break;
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
          }, 750);
        }
        break;
    }
  }

  // Register active pet presence before paint so SkinHeaderAccent / SkinDecorations deduplicate cleanly
  $effect.pre(() => {
    const curContext = context;
    const curSpecies = species;
    untrack(() => {
      if (curContext === 'drawer' || curContext === 'sticky' || curContext === 'compose') {
        setPetInstanceActive(instanceId, curSpecies);
        setEmptyPetActive(instanceId, false);
      } else if (curContext === 'empty') {
        setEmptyPetActive(instanceId, curSpecies !== null);
        clearPetInstanceActive(instanceId);
      }
    });
  });

  // Clean up registry entries on unmount
  $effect.pre(() => {
    return () => {
      untrack(() => {
        clearPetInstanceActive(instanceId);
        setEmptyPetActive(instanceId, false);
      });
    };
  });

  // Track document visibility so background tabs immediately clear all timers & rAF loops
  $effect(() => {
    if (typeof document === 'undefined' || context === 'empty') return;
    const onVisibility = (): void => {
      docHidden = document.hidden;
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

  // React to sleeping, interactive, species, empty-state takeover, stage mount, and skin layout changes
  $effect(() => {
    const curSpecies = species;
    const curSleeping = effectiveSleeping;
    const curInteractive = interactive;
    const curSkin = skinId;
    const curHiddenByEmpty = hiddenByEmpty;
    const curStageEl = stageEl;
    void curStageEl;

    if (context === 'empty') return;

    untrack(() => {
      if (!curSpecies || curSleeping || curHiddenByEmpty) {
        clearAllTimers();
        isDragging = false;
        isBeingPetted = false;
        pointerDownActive = false;
        anim = 'none';
        moveDurationMs = 0;
        eyeX = 0;
        eyeY = 0;
        lookingUp = false;
        showHearts = false;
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
        if (context === 'sticky' || context === 'compose') {
          pose = 'sit';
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
          pose = 'sit';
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

        lastActivityAt = Date.now();
        scheduleIdleCycle();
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
          pose = 'sit';
          anim = 'none';
          bubbleText = '';
        }
      } else if (context === 'compose') {
        if (!curInteractive) {
          clearAllTimers();
          pose = 'sit';
          anim = 'none';
          bubbleText = '';
        }
      }
    });

    void curSkin;
  });

  // Shell listeners: eye tracking + Oneko promenade cursor tease & trot (only when awake!)
  $effect(() => {
    if (!isStageContext || !species || effectiveSleeping || hiddenByEmpty || !stageEl) return;
    const shell = stageEl.parentElement;
    if (!shell) return;

    const handleMouseMove = (event: MouseEvent): void => {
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

      const shellRect = shell.getBoundingClientRect();
      const distFromBottom = shellRect.bottom - event.clientY;
      const localX = event.clientX - shellRect.left;

      // Oneko cursor tease & trot along bottom promenade (never blocks todo items above!)
      if (
        context === 'drawer' &&
        !ballActive &&
        !mischiefActive &&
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
            settleToRestPose();
          });
          return;
        }
      }

      if (lookingUp || pose === 'happy' || pose === 'sleep' || pose === 'petted') {
        return;
      }

      const rect = actorEl.getBoundingClientRect();
      const cx = rect.left + rect.width * 0.5;
      const cy = rect.top + rect.height * 0.36;
      const dx = event.clientX - cx;
      const dy = event.clientY - cy;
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

    const handleMouseLeave = (): void => {
      if (!lookingUp && (eyeX !== 0 || eyeY !== 0)) {
        eyeX = 0;
        eyeY = 0;
      }
    };

    const handleInteract = (): void => {
      if (context === 'drawer' && interactive) {
        markUserActivity();
      }
    };

    shell.addEventListener('mousemove', handleMouseMove, { passive: true });
    shell.addEventListener('mouseleave', handleMouseLeave, { passive: true });
    shell.addEventListener('pointerdown', handleInteract, { passive: true });
    shell.addEventListener('keydown', handleInteract, { passive: true });

    return () => {
      shell.removeEventListener('mousemove', handleMouseMove);
      shell.removeEventListener('mouseleave', handleMouseLeave);
      shell.removeEventListener('pointerdown', handleInteract);
      shell.removeEventListener('keydown', handleInteract);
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
    if (petX < 84) return 'left';
    if (petX > stageWidth - 130) return 'right';
    return 'center';
  });
</script>

{#if species}
  {#if context === 'empty'}
    <div
      class="pet-empty-box"
      data-pet={petId}
      data-species={species}
      data-ctx="empty"
      data-active-timers="0"
    >
      <PetSprite {species} pose="sit" mode="empty" sleeping={effectiveSleeping} />
      <p class="pet-empty-caption">{EMPTY_STATE_TEXT}</p>
    </div>
  {:else if context === 'compose'}
    <!-- Dedicated peeking-edge perch on top of pinned quick-compose capsule -->
    <div
      class="pet-compose-stage"
      class:is-compose-compact={composeCompact}
      data-pet={petId}
      data-species={species}
      data-ctx="compose"
      data-pose={pose}
      data-anim={anim}
      data-sleeping={effectiveSleeping ? 'true' : 'false'}
      data-active-timers={activeTimerCount}
    >
      {#if bubbleText}
        {#key bubbleKey}
          <div class="pet-bubble is-compose-bubble" role="status" aria-live="polite">
            {bubbleText}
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
        class:is-noninteractive={!interactive}
        class:is-anim-hop={anim === 'hop'}
        class:is-anim-celebrate={anim === 'celebrate'}
        class:is-anim-tilt={anim === 'tilt'}
        class:is-anim-shy={anim === 'shy'}
        class:is-anim-nod={anim === 'nod'}
        aria-label="桌面伙伴，点击或摸头互动"
        tabindex={interactive ? 0 : -1}
        onpointermove={handleActorPointerMove}
        onpointerleave={handleActorPointerLeave}
        onclick={handleActorClick}
      >
        <PetSprite {species} {pose} {anim} compact={true} sleeping={effectiveSleeping} />
      </button>
    </div>
  {:else if !hiddenByEmpty}
    <!-- Full interactive promenade stage for both 'drawer' and 'sticky' -->
    <div
      bind:this={stageEl}
      class="pet-drawer-stage"
      class:is-sticky-stage={context === 'sticky'}
      data-pet={petId}
      data-species={species}
      data-ctx={context}
      data-pose={pose}
      data-anim={anim}
      data-sleeping={effectiveSleeping ? 'true' : 'false'}
      data-interactive={interactive ? 'true' : 'false'}
      data-active-timers={activeTimerCount}
    >
      {#if ballActive}
        <div
          class="pet-wool-ball"
          style={`transform:translate3d(${ballX}px, ${-ballBottom}px, 0) rotate(${ballRot}deg);`}
          aria-hidden="true"
        >
          <svg viewBox="0 0 16 16" width="14" height="14" fill="none">
            <circle cx="8" cy="8" r="6.5" fill="var(--accent, #ee8a9b)" stroke="rgba(0,0,0,0.22)" stroke-width="1" />
            <path d="M3.2 5.4 Q8 3.6 12.8 6.4" stroke="rgba(255,255,255,0.68)" stroke-width="1.2" stroke-linecap="round" />
            <path d="M2.8 9.2 Q8 7.5 13 10.2" stroke="rgba(255,255,255,0.55)" stroke-width="1.1" stroke-linecap="round" />
            <path d="M5.5 2.5 Q8.8 7.5 5.2 13.4" stroke="rgba(255,255,255,0.48)" stroke-width="1.1" stroke-linecap="round" />
          </svg>
        </div>
      {/if}

      <div
        class="pet-mover"
        class:is-sticky-mover={context === 'sticky'}
        class:is-dragging={isDragging}
        style={`transform:translate3d(${petX}px, ${-petBottom}px, 0);transition-duration:${moveDurationMs}ms;`}
      >
        <!-- Speech bubble (outside flipped container so text stays readable) -->
        {#if bubbleText}
          {#key bubbleKey}
            <div
              class="pet-bubble"
              class:is-sticky-bubble={context === 'sticky'}
              class:is-align-left={bubbleAlign === 'left'}
              class:is-align-center={bubbleAlign === 'center'}
              class:is-align-right={bubbleAlign === 'right'}
              role="status"
              aria-live="polite"
            >
              {bubbleText}
            </div>
          {/key}
        {:else if pose === 'worried' && overdueCount > 0}
          <div
            class="pet-overdue-sign"
            class:is-align-left={bubbleAlign === 'left'}
            class:is-align-center={bubbleAlign === 'center'}
            class:is-align-right={bubbleAlign === 'right'}
            role="status"
          >
            <span class="overdue-badge-dot" aria-hidden="true">!</span>
            <span>{OVERDUE_SIGN_TEXT}</span>
            <span class="overdue-stick" aria-hidden="true"></span>
          </div>
        {/if}

        <!-- Sleeping Zzz bubble (finite 3-cycle float, then rests statically) -->
        {#if pose === 'sleep'}
          <div class="pet-zzz" aria-hidden="true">
            <span class="zzz-char is-z1">z</span>
            <span class="zzz-char is-z2">z</span>
            <span class="zzz-char is-z3">Z</span>
          </div>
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

        <button
          bind:this={actorEl}
          type="button"
          class="pet-actor"
          class:is-sticky-actor={context === 'sticky'}
          class:is-noninteractive={!interactive}
          class:is-dragging={isDragging}
          class:is-anim-hop={anim === 'hop'}
          class:is-anim-celebrate={anim === 'celebrate'}
          class:is-anim-tilt={anim === 'tilt'}
          class:is-anim-shy={anim === 'shy'}
          class:is-anim-land={anim === 'land'}
          class:is-anim-nod={anim === 'nod'}
          class:is-anim-yawn={anim === 'yawn'}
          aria-label="桌面伙伴，单击互动、双击丢毛球、拖动拎起、摸头撒娇"
          tabindex={interactive ? 0 : -1}
          onpointerdown={handleActorPointerDown}
          onpointermove={handleActorPointerMove}
          onpointerup={handleActorPointerUp}
          onpointercancel={handleActorPointerUp}
          onpointerleave={handleActorPointerLeave}
          onclick={handleActorClick}
        >
          <span
            class="pet-tilt-wrap"
            style={isDragging ? `transform:rotate(${dangleTilt}deg);` : undefined}
          >
            <span class="pet-flip" class:is-facing-left={facing === 'left'}>
              <PetSprite
                {species}
                {pose}
                {anim}
                compact={context === 'sticky'}
                {eyeX}
                {eyeY}
                {walkCycles}
                sleeping={effectiveSleeping}
              />
            </span>
          </span>
        </button>
      </div>
    </div>
  {/if}
{/if}

<style>
  /* Full-overlay promenade stage: strictly pointer-events: none outside pet body, below popovers */
  .pet-drawer-stage {
    position: absolute;
    inset: 0;
    z-index: 12;
    pointer-events: none;
    overflow: hidden;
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
    will-change: transform;
    filter: drop-shadow(0 2px 3px rgba(0, 0, 0, 0.22));
  }

  .pet-mover {
    position: absolute;
    left: 0;
    bottom: 0;
    width: 52px;
    height: 45px;
    pointer-events: none;
    will-change: transform;
    transition-property: transform;
    transition-timing-function: cubic-bezier(0.25, 0.85, 0.35, 1);
  }

  .pet-mover.is-sticky-mover {
    width: 42px;
    height: 36px;
  }

  .pet-mover.is-dragging {
    z-index: 16;
    transition-duration: 0ms !important;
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
    cursor: grab;
    pointer-events: auto;
    touch-action: none;
    outline: none;
    -webkit-tap-highlight-color: transparent;
  }

  .pet-actor.is-dragging {
    cursor: grabbing;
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

  /* Organic squash-and-stretch spring flip instead of robotic snap */
  .pet-flip {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
    transform: scaleX(1);
    transition: transform 240ms cubic-bezier(0.34, 1.56, 0.64, 1);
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
    transform: translate3d(0, 24px, 0);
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
    animation: zm-pet-bubble-in 200ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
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
  .pet-overdue-sign.is-align-left {
    left: 0;
    right: auto;
  }

  .pet-bubble.is-align-center,
  .pet-overdue-sign.is-align-center {
    left: 50%;
    transform: translateX(-50%);
  }

  .pet-bubble.is-align-right,
  .pet-overdue-sign.is-align-right {
    right: 0;
    left: auto;
  }

  /* Overdue Mini Signboard */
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
    font-size: 10.5px;
    font-weight: 700;
    line-height: 1.3;
    white-space: nowrap;
    pointer-events: none;
    animation: zm-pet-bubble-in 220ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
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
  .pet-actor.is-anim-hop {
    animation: zm-pet-hop 440ms cubic-bezier(0.34, 1.56, 0.64, 1) 2;
  }

  .pet-actor.is-anim-celebrate {
    animation: zm-pet-celebrate 960ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .pet-actor.is-anim-tilt {
    transform-origin: center bottom;
    animation: zm-pet-tilt 760ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .pet-actor.is-anim-shy {
    transform-origin: center bottom;
    animation: zm-pet-shy 860ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .pet-actor.is-anim-land {
    transform-origin: center bottom;
    animation: zm-pet-land 340ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .pet-actor.is-anim-nod {
    animation: zm-pet-nod 420ms ease-in-out 2;
  }

  .pet-actor.is-anim-yawn {
    transform-origin: center bottom;
    animation: zm-pet-yawn 1100ms ease-in-out 1;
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

  @keyframes zm-pet-hop {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    20% {
      transform: translate3d(0, 1.5px, 0) scale(1.1, 0.9);
    }
    52% {
      transform: translate3d(0, -11px, 0) scale(0.94, 1.08);
    }
    82% {
      transform: translate3d(0, 1px, 0) scale(1.06, 0.94);
    }
  }

  @keyframes zm-pet-celebrate {
    0% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    18% {
      transform: translate3d(0, 2px, 0) rotate(-4deg) scale(1.12, 0.88);
    }
    42% {
      transform: translate3d(0, -14px, 0) rotate(-10deg) scale(0.94, 1.08);
    }
    64% {
      transform: translate3d(0, -9px, 0) rotate(10deg) scale(1.03, 1.02);
    }
    84% {
      transform: translate3d(0, 1.5px, 0) rotate(-2deg) scale(1.08, 0.92);
    }
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
  }

  @keyframes zm-pet-tilt {
    0%,
    100% {
      transform: rotate(0deg) scale(1, 1);
    }
    28% {
      transform: rotate(-10deg) scale(1.04, 0.97);
    }
    68% {
      transform: rotate(7deg) scale(1.02, 0.99);
    }
  }

  @keyframes zm-pet-shy {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    24% {
      transform: translate3d(-2px, 1px, 0) rotate(-6deg) scale(1.06, 0.94);
    }
    52% {
      transform: translate3d(2px, -3px, 0) rotate(6deg) scale(0.98, 1.04);
    }
    76% {
      transform: translate3d(-1px, 1px, 0) rotate(-3deg) scale(1.04, 0.96);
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

  @keyframes zm-pet-nod {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    45% {
      transform: translate3d(0, -4px, 0);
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

  @media (prefers-reduced-motion: reduce) {
    .pet-mover,
    .pet-flip,
    .pet-tilt-wrap,
    .pet-compose-stage {
      transition-duration: 0ms !important;
    }

    .pet-bubble,
    .pet-overdue-sign,
    .zzz-char,
    .pet-heart-item,
    .pet-pat-puff,
    .pet-actor.is-anim-hop,
    .pet-actor.is-anim-celebrate,
    .pet-actor.is-anim-tilt,
    .pet-actor.is-anim-shy,
    .pet-actor.is-anim-land,
    .pet-actor.is-anim-nod,
    .pet-actor.is-anim-yawn {
      animation: none !important;
    }

    .pet-heart-item.is-h1 {
      opacity: 1;
      transform: translate3d(0, -6px, 0);
    }
  }
</style>
