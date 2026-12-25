<script lang="ts">
  import type { PetAnim, PetPose } from './species';

  export type SvgPetSpecies = 'puppy' | 'cat' | 'pixel';

  interface Props {
    species: SvgPetSpecies;
    pose: PetPose;
    anim?: PetAnim;
    mode?: 'normal' | 'empty';
    eyeX?: number;
    eyeY?: number;
    compact?: boolean;
    size?: number;
    sleeping?: boolean;
    walkCycles?: number | 'infinite';
    typingPace?: 'normal' | 'fast';
    moveSpeed?: number;
  }

  let {
    species,
    pose,
    anim = 'none',
    mode = 'normal',
    eyeX = 0,
    eyeY = 0,
    compact = false,
    size,
    sleeping = false,
    walkCycles = 8,
    typingPace = 'normal',
    moveSpeed
  }: Props = $props();

  const renderWidth = $derived(size ?? (compact ? 42 : 52));
  const renderHeight = $derived(
    size ? Math.round((size * 52) / 60) : compact ? 36 : 45
  );

  const pxEyeX = $derived(Math.max(-1, Math.min(1, Math.round(eyeX * 0.7))));
  const pxEyeY = $derived(Math.max(-1, Math.min(1, Math.round(eyeY * 0.7))));
  const isAlert = $derived(anim === 'alert');
  const isScratching = $derived(anim === 'scratch');
  const isLickingPaw = $derived(anim === 'lick-paw');
  const isStretching = $derived(anim === 'stretch');
  const isKneading = $derived(anim === 'knead');
  const isLoafing = $derived(anim === 'loaf');
  const isPouncing = $derived(anim === 'pounce');
  const isBatEdge = $derived(anim === 'bat-edge');
  const isPushBall = $derived(anim === 'push-ball');
  const isSnubbing = $derived(anim === 'snub');
  const isChasingTail = $derived(anim === 'chase-tail');
  const isDigging = $derived(anim === 'dig');
  const isWaitLying = $derived(anim === 'wait-lie');
  const isGreeting = $derived(anim === 'greet');
  const isFetchingBall = $derived(anim === 'fetch-ball');
  // Only use the big joyful seated wag SVG for big `happy + wag` actions; keep `stand`/`sit`/`lie` in-place.
  const isWagHabit = $derived(anim === 'wag' && species === 'puppy' && pose === 'happy');
  const isPixelBeep = $derived(anim === 'pixel-beep');
  const isPixelScan = $derived(anim === 'pixel-scan');
  const isPixelCharge = $derived(anim === 'pixel-charge');

  const hasCustomHabitPose = $derived(
    isAlert ||
      isScratching ||
      (species === 'cat' &&
        (isLickingPaw ||
          isKneading ||
          isLoafing ||
          isStretching ||
          isPouncing ||
          isPushBall ||
          isBatEdge ||
          isSnubbing)) ||
      (species === 'puppy' &&
        (isChasingTail ||
          isDigging ||
          isWaitLying ||
          isFetchingBall ||
          isGreeting ||
          isWagHabit)) ||
      (species === 'pixel' && (isPixelBeep || isPixelScan || isPixelCharge))
  );

  const isWalking = $derived(!sleeping && !hasCustomHabitPose && (pose === 'walk' || anim === 'walk' || anim === 'run'));
  const isRunning = $derived(isWalking && anim === 'run');
  const isWagging = $derived(
    !hasCustomHabitPose && (anim === 'wag' || anim === 'celebrate' || anim === 'hop')
  );
  const isTilting = $derived(!hasCustomHabitPose && anim === 'tilt');
  const isPerking = $derived(!hasCustomHabitPose && anim === 'perk');
  const isNodding = $derived(!hasCustomHabitPose && anim === 'nod');
  const isShy = $derived(!hasCustomHabitPose && anim === 'shy');
  const isPatting = $derived(!hasCustomHabitPose && anim === 'pat');
  const isYawning = $derived(!hasCustomHabitPose && anim === 'yawn');
  const isWorriedShake = $derived(!hasCustomHabitPose && anim === 'worried-shake');
  const isTyping = $derived(!hasCustomHabitPose && anim === 'type');
  const isTypingFast = $derived(isTyping && typingPace === 'fast');
  const isDangling = $derived(!hasCustomHabitPose && (pose === 'dangle' || anim === 'dangle'));
  const isPickup = $derived(!hasCustomHabitPose && anim === 'pickup');
  const isClimbing = $derived(!hasCustomHabitPose && (pose === 'climb' || anim === 'climb'));
  const isMantling = $derived(!hasCustomHabitPose && anim === 'mantle');
  const isFalling = $derived(!hasCustomHabitPose && pose === 'fall');
  const isPetted = $derived(!hasCustomHabitPose && (pose === 'petted' || anim === 'petted'));
  const isEating = $derived(!hasCustomHabitPose && anim === 'eat');
  const isPouting = $derived(!hasCustomHabitPose && anim === 'pout');
  const isRolling = $derived(!hasCustomHabitPose && anim === 'roll');
  const isWaving = $derived(!hasCustomHabitPose && anim === 'wave');
  const canIdleBlink = $derived(
    !sleeping &&
      !hasCustomHabitPose &&
      mode === 'normal' &&
      !isYawning &&
      !isEating &&
      !isRolling &&
      (pose === 'sit' || pose === 'stand' || pose === 'lie') &&
      anim === 'none'
  );

  type MotionMode = 'none' | 'run' | 'walk' | 'fall' | 'dangle' | 'climb' | 'petted';

  const motionMode = $derived<MotionMode>(
    sleeping || mode !== 'normal'
      ? 'none'
      : isRunning
        ? 'run'
        : isWalking
          ? 'walk'
          : isFalling
            ? 'fall'
            : isDangling
              ? 'dangle'
              : isClimbing
                ? 'climb'
                : isPetted
                  ? 'petted'
                  : 'none'
  );

  const isWalkPaused = $derived(
    (motionMode === 'walk' && moveSpeed !== undefined && moveSpeed <= 1) ||
      (motionMode === 'climb' && anim !== 'climb' && anim !== 'mantle')
  );

  let blinkShut = $state(false);
  let motionStep = $state<0 | 1 | 2 | 3>(0);

  let latestMoveSpeed: number | undefined;
  let latestRenderWidth = 52;

  $effect(() => {
    latestMoveSpeed = moveSpeed;
    latestRenderWidth = renderWidth;
  });

  function prefersReducedMotion(): boolean {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function computeStepIntervalMs(
    activeMode: MotionMode,
    speed: number | undefined,
    width: number
  ): number {
    const sizeFactor = 68 / Math.max(24, width);
    if (activeMode === 'run') {
      if (typeof speed === 'number' && Number.isFinite(speed) && speed > 1) {
        const rate = Math.max(0.65, Math.min(1.25, (speed / 185) * sizeFactor));
        return Math.max(50, Math.min(90, Math.round(60 / rate)));
      }
      return 60;
    }
    if (activeMode === 'walk') {
      if (typeof speed === 'number' && Number.isFinite(speed) && speed > 1) {
        const rate = Math.max(0.6, Math.min(1.35, (speed / 88) * sizeFactor));
        return Math.max(60, Math.min(130, Math.round(80 / rate)));
      }
      return 80;
    }
    if (activeMode === 'fall') return 75;
    if (activeMode === 'dangle') return 90;
    if (activeMode === 'climb') return 105;
    if (activeMode === 'petted') return 150;
    return 80;
  }

  // Zero-keyframes, zero-CVDisplayLink discrete single blink on entering rest pose (0 timers once settled)
  $effect(() => {
    const eligible = canIdleBlink;
    void pose;
    void species;
    void anim;

    blinkShut = false;
    if (!eligible || typeof document === 'undefined' || document.hidden || prefersReducedMotion()) {
      return;
    }

    let startTimer: ReturnType<typeof setTimeout> | null = null;
    let endTimer: ReturnType<typeof setTimeout> | null = null;

    const cleanup = () => {
      if (startTimer !== null) {
        clearTimeout(startTimer);
        startTimer = null;
      }
      if (endTimer !== null) {
        clearTimeout(endTimer);
        endTimer = null;
      }
      document.removeEventListener('visibilitychange', handleVisibility);
      blinkShut = false;
    };

    const handleVisibility = () => {
      if (document.hidden) {
        cleanup();
      }
    };

    document.addEventListener('visibilitychange', handleVisibility);
    startTimer = setTimeout(() => {
      startTimer = null;
      if (document.hidden || prefersReducedMotion()) {
        cleanup();
        return;
      }
      blinkShut = true;
      endTimer = setTimeout(() => {
        endTimer = null;
        blinkShut = false;
        document.removeEventListener('visibilitychange', handleVisibility);
      }, 130);
    }, 1600);

    return cleanup;
  });

  // Single ~12-16 FPS discrete setTimeout stepper for continuous SVG motion (zero CSS @keyframes / CVDisplayLink)
  $effect(() => {
    const activeMode = motionMode;
    const paused = isWalkPaused;
    const cycles = walkCycles;

    if (
      activeMode === 'none' ||
      paused ||
      typeof document === 'undefined' ||
      prefersReducedMotion()
    ) {
      motionStep = 0;
      return;
    }

    const maxSteps =
      activeMode === 'walk' && typeof cycles === 'number' && Number.isFinite(cycles)
        ? Math.max(0, Math.round(cycles) * 4)
        : Number.POSITIVE_INFINITY;

    if (maxSteps <= 0) {
      motionStep = 0;
      return;
    }

    let disposed = false;
    let stepCount = 0;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const stopTimer = () => {
      if (timer !== null) {
        clearTimeout(timer);
        timer = null;
      }
      motionStep = 0;
    };

    const detachVisibility = () => {
      document.removeEventListener('visibilitychange', handleVisibility);
    };

    const scheduleNext = () => {
      if (disposed || document.hidden || prefersReducedMotion()) {
        stopTimer();
        return;
      }
      if (stepCount >= maxSteps) {
        stopTimer();
        detachVisibility();
        return;
      }
      const intervalMs = computeStepIntervalMs(activeMode, latestMoveSpeed, latestRenderWidth);
      timer = setTimeout(() => {
        timer = null;
        if (disposed || document.hidden || prefersReducedMotion()) {
          motionStep = 0;
          return;
        }
        stepCount += 1;
        if (stepCount >= maxSteps) {
          motionStep = 0;
          detachVisibility();
          return;
        }
        motionStep = ((motionStep + 1) % 4) as 0 | 1 | 2 | 3;
        scheduleNext();
      }, intervalMs);
    };

    const handleVisibility = () => {
      if (document.hidden) {
        stopTimer();
      } else if (!disposed && timer === null && stepCount < maxSteps && !prefersReducedMotion()) {
        motionStep = 1;
        scheduleNext();
      }
    };

    document.addEventListener('visibilitychange', handleVisibility);
    if (!document.hidden) {
      motionStep = 1;
      scheduleNext();
    } else {
      motionStep = 0;
    }

    return () => {
      disposed = true;
      detachVisibility();
      stopTimer();
    };
  });
  const hideShadow = $derived(
    pose === 'dangle' ||
      pose === 'climb' ||
      pose === 'fall' ||
      anim === 'climb' ||
      anim === 'mantle' ||
      isChasingTail ||
      isPouncing ||
      isStretching ||
      isWaitLying ||
      isLoafing ||
      isKneading ||
      isDigging ||
      isPushBall ||
      isFetchingBall ||
      (species === 'pixel' &&
        (isAlert || isScratching || isPixelBeep || isPixelScan || isPixelCharge))
  );

  const animClassSuffix = $derived.by(() => {
    const classes: string[] = [];
    if (isTypingFast) classes.push('is-typing-fast');
    if (isPickup) classes.push('is-pickup');
    if (isMantling) classes.push('is-mantling');
    if (isAlert) classes.push('is-alert');
    if (isScratching) classes.push('is-scratching');
    if (isLickingPaw) classes.push('is-lick-paw');
    if (isStretching) classes.push('is-stretch');
    if (isKneading) classes.push('is-knead');
    if (isLoafing) classes.push('is-loaf');
    if (isPouncing) classes.push('is-pounce');
    if (isBatEdge) classes.push('is-bat-edge');
    if (isPushBall) classes.push('is-push-ball');
    if (isSnubbing) classes.push('is-snub');
    if (isChasingTail) classes.push('is-chase-tail');
    if (isDigging) classes.push('is-dig');
    if (isWaitLying) classes.push('is-wait-lie');
    if (isGreeting) classes.push('is-greet');
    if (isFetchingBall) classes.push('is-fetch-ball');
    if (isWagHabit) classes.push('is-wag-habit');
    if (isPixelBeep) classes.push('is-pixel-beep');
    if (isPixelScan) classes.push('is-pixel-scan');
    if (isPixelCharge) classes.push('is-pixel-charge');
    if (isTilting) classes.push('is-tilting');
    if (isNodding) classes.push('is-nodding');
    if (isShy) classes.push('is-shy');
    return classes.join(' ');
  });
</script>

{#if mode === 'empty'}
  {#if species === 'puppy'}
    <svg
      class="pet-svg pet-empty-svg"
      viewBox="0 0 96 74"
      width="88"
      height="68"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <ellipse cx="48" cy="67" rx="31" ry="4.5" fill="var(--text-primary, #43362b)" opacity="0.1" />
      <path
        d="M24 55 C16 53 13 46 16.5 42 C18.8 39.6 22 41.8 21 45 C20.4 47.4 22.4 49.8 26 51"
        fill="#FFFDF7"
        stroke="#46372A"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M33 21 C25 22.5 22 30 25 35.5 C27.4 38.5 33 36.2 34.5 29.8"
        fill="#F3DFC1"
        stroke="#46372A"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M63 21 C71 22.5 74 30 71 35.5 C68.6 38.5 63 36.2 61.5 29.8"
        fill="#F3DFC1"
        stroke="#46372A"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M31 38 C30.5 22 37.5 13 48 13 C58.5 13 65.5 22 65 38 Z"
        fill="#FFFDF7"
        stroke="#46372A"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <circle cx="41.5" cy="24.5" r="2.1" fill="#3E3024" />
      <circle cx="54.5" cy="24.5" r="2.1" fill="#3E3024" />
      <circle cx="40.8" cy="23.8" r="0.7" fill="#FFFDF7" />
      <circle cx="53.8" cy="23.8" r="0.7" fill="#FFFDF7" />
      <ellipse cx="36.8" cy="28.2" rx="3" ry="1.6" fill="#F7B3C0" opacity="0.85" />
      <ellipse cx="59.2" cy="28.2" rx="3" ry="1.6" fill="#F7B3C0" opacity="0.85" />
      <path d="M46 26.5 C46 25.3 50 25.3 50 26.5 C50 27.6 48 28.7 48 28.7 C48 28.7 46 27.6 46 26.5 Z" fill="#3E3024" />
      <path d="M44.8 30.2 C46 31.6 47.4 31.1 48 29.8 C48.6 31.1 50 31.6 51.2 30.2" stroke="#46372A" stroke-width="1.6" stroke-linecap="round" />
      <path
        d="M26 42 L70 42 L64.5 64 C63.8 66.2 61.8 67 59.5 67 L36.5 67 C34.2 67 32.2 66.2 31.5 64 Z"
        fill="#E9C796"
        stroke="#46372A"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <ellipse cx="48" cy="42" rx="23" ry="4.6" fill="#F4DCBA" stroke="#46372A" stroke-width="2" />
      <ellipse cx="48" cy="42" rx="17.5" ry="2.2" fill="#CFA670" opacity="0.65" />
      <path d="M30 51 Q48 54 66 51" stroke="#A67946" stroke-width="1.35" stroke-linecap="round" />
      <path d="M32 59 Q48 61.5 64 59" stroke="#A67946" stroke-width="1.35" stroke-linecap="round" />
      <path d="M39 46.5 L40.5 66" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <path d="M48 47 L48 66.5" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <path d="M57 46.5 L55.5 66" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <ellipse cx="34" cy="42.5" rx="5.2" ry="3.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
      <ellipse cx="62" cy="42.5" rx="5.2" ry="3.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
    </svg>
  {:else if species === 'cat'}
    <svg
      class="pet-svg pet-empty-svg"
      viewBox="0 0 96 74"
      width="88"
      height="68"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <ellipse cx="48" cy="67" rx="31" ry="4.5" fill="var(--text-primary, #354a66)" opacity="0.1" />
      <path
        d="M69 57 C78 56 82 49 79 44 C77 41 73.2 43 74.2 46 C75 48.5 72.5 51.5 67.5 52.5"
        fill="#FFFFFF"
        stroke="#5A7DA6"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M32 23 L29 11.5 L40 17.5 C44.5 15.8 51.5 15.8 56 17.5 L67 11.5 L64 23 C67.5 27 68 33.5 64.5 39 L31.5 39 C28 33.5 28.5 27 32 23 Z"
        fill="#FFFFFF"
        stroke="#5A7DA6"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <path d="M33 20.5 L31.8 15 L37.2 18 Z" fill="#FFD3DF" />
      <path d="M63 20.5 L64.2 15 L58.8 18 Z" fill="#FFD3DF" />
      <circle cx="41.5" cy="26.5" r="2.05" fill="#3A5372" />
      <circle cx="54.5" cy="26.5" r="2.05" fill="#3A5372" />
      <circle cx="40.8" cy="25.8" r="0.7" fill="#FFFFFF" />
      <circle cx="53.8" cy="25.8" r="0.7" fill="#FFFFFF" />
      <ellipse cx="36.2" cy="29.8" rx="3" ry="1.6" fill="#FFB8C9" opacity="0.85" />
      <ellipse cx="59.8" cy="29.8" rx="3" ry="1.6" fill="#FFB8C9" opacity="0.85" />
      <path d="M46.6 28.2 L49.4 28.2 L48 29.8 Z" fill="#F291AA" />
      <path d="M45.2 31.3 C46.4 32.4 47.4 31.9 48 30.8 C48.6 31.9 49.6 32.4 50.8 31.3" stroke="#5A7DA6" stroke-width="1.5" stroke-linecap="round" />
      <path d="M25.5 27 L31.5 28 M25.5 30.5 L31.5 30.2" stroke="#7E9EC4" stroke-width="1.2" stroke-linecap="round" />
      <path d="M70.5 27 L64.5 28 M70.5 30.5 L64.5 30.2" stroke="#7E9EC4" stroke-width="1.2" stroke-linecap="round" />
      <path
        d="M26 42 L70 42 L64.5 64 C63.8 66.2 61.8 67 59.5 67 L36.5 67 C34.2 67 32.2 66.2 31.5 64 Z"
        fill="#DCEBFF"
        stroke="#5A7DA6"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <ellipse cx="48" cy="42" rx="23" ry="4.6" fill="#EFF7FF" stroke="#5A7DA6" stroke-width="2" />
      <ellipse cx="48" cy="42" rx="17.5" ry="2.2" fill="#BDD7F5" opacity="0.75" />
      <path d="M30 51 Q48 54 66 51" stroke="#8EB1D9" stroke-width="1.35" stroke-linecap="round" />
      <path d="M32 59 Q48 61.5 64 59" stroke="#8EB1D9" stroke-width="1.35" stroke-linecap="round" />
      <path d="M40 46.5 L41 66 M48 47 L48 66.5 M56 46.5 L55 66" stroke="#8EB1D9" stroke-width="1.2" opacity="0.7" />
      <ellipse cx="34.5" cy="42.5" rx="4.9" ry="3.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" />
      <ellipse cx="61.5" cy="42.5" rx="4.9" ry="3.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" />
    </svg>
  {:else}
    <svg
      class="pet-svg pet-empty-svg"
      viewBox="0 0 38 30"
      width="84"
      height="66"
      shape-rendering="crispEdges"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <rect x="8" y="27" width="22" height="2" fill="var(--text-primary, #344640)" opacity="0.14" />
      <rect x="18" y="2" width="2" height="3" fill="#3FA877" />
      <rect x="20" y="2" width="3" height="2" fill="#63D29E" />
      <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
      <rect x="14" y="5" width="10" height="2" fill="#344640" />
      <rect x="12" y="7" width="2" height="2" fill="#344640" />
      <rect x="24" y="7" width="2" height="2" fill="#344640" />
      <rect x="11" y="9" width="2" height="7" fill="#344640" />
      <rect x="25" y="9" width="2" height="7" fill="#344640" />
      <rect x="14" y="7" width="10" height="9" fill="#FFFDF7" />
      <rect x="13" y="9" width="12" height="7" fill="#FFFDF7" />
      <rect x="15" y="10" width="2" height="2" fill="#24342F" />
      <rect x="21" y="10" width="2" height="2" fill="#24342F" />
      <rect x="13" y="12" width="2" height="1" fill="#FF84AA" />
      <rect x="23" y="12" width="2" height="1" fill="#FF84AA" />
      <rect x="18" y="12" width="2" height="1" fill="#344640" />
      <rect x="9" y="16" width="20" height="2" fill="#344640" />
      <rect x="10" y="18" width="18" height="8" fill="#E8C287" />
      <rect x="11" y="17" width="16" height="1" fill="#C9995A" />
      <rect x="9" y="18" width="2" height="8" fill="#344640" />
      <rect x="27" y="18" width="2" height="8" fill="#344640" />
      <rect x="11" y="26" width="16" height="2" fill="#344640" />
      <rect x="13" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="18" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="23" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="15" y="23" width="3" height="1" fill="#B5844A" />
      <rect x="20" y="23" width="3" height="1" fill="#B5844A" />
      <rect x="11" y="15" width="3" height="3" fill="#FFFDF7" />
      <rect x="11" y="15" width="3" height="1" fill="#344640" />
      <rect x="24" y="15" width="3" height="3" fill="#FFFDF7" />
      <rect x="24" y="15" width="3" height="1" fill="#344640" />
    </svg>
  {/if}
{:else if species === 'puppy'}
  <!-- Creamy Puppy: 11 distinct poses (stand, walk, sit, lie, sleep, happy, worried, dangle, climb, fall, petted) -->
  <svg
    class={`pet-svg ${animClassSuffix}`}
    class:is-walking={isWalking}
    class:is-running={isRunning}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    class:is-typing={isTyping}
    class:is-dangling={isDangling}
    class:is-climbing={isClimbing}
    class:is-falling={isFalling}
    class:is-petted={isPetted}
    class:is-eating={isEating}
    class:is-pouting={isPouting}
    class:is-rolling={isRolling}
    class:is-waving={isWaving}
    class:is-blink-shut={blinkShut}
    data-step={motionStep}
    viewBox="0 0 60 52"
    width={renderWidth}
    height={renderHeight}
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    {#if !hideShadow}
      <ellipse
        class="pet-shadow"
        style="transform-origin: 30px 48.5px;"
        cx="30"
        cy="48.5"
        rx={pose === 'lie' ? 21.5 : pose === 'sleep' ? 21 : pose === 'happy' ? 14 : pose === 'petted' ? 18 : 17}
        ry="2.6"
        fill="var(--text-primary, #46372a)"
        opacity={pose === 'happy' ? 0.11 : 0.13}
      />
    {/if}

    <g class="pet-pose-morph" style="transform-origin: 30px 47px;">
    {#if isAlert}
      <!-- Startled alert puppy: ears flared up, wide O_O eyes, crisp ! badge, zero clipping -->
      <g class="pet-body-group pup-alert-group" style="transform-origin: 29px 47px;">
        <g class="pet-alert-bang" style="transform-origin: 52px 15px;">
          <rect x="50.2" y="7.5" width="3.4" height="8" rx="1.7" fill="#FF6B8A" stroke="#46372A" stroke-width="1.2" />
          <circle cx="51.9" cy="18.8" r="1.85" fill="#FF6B8A" stroke="#46372A" stroke-width="1.2" />
        </g>
        <path d="M16.5 40 C10.5 36 10 27 14 23.5" fill="none" stroke="#46372A" stroke-width="2.4" stroke-linecap="round" />
        <path d="M18 45 C17 36 22 30 29.5 30 C37 30 41 36 40 45 C39.7 46.8 38 47.4 35.5 47.4 L22.5 47.4 C20 47.4 18.3 46.6 18 45 Z" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linejoin="round" />
        <path d="M23.5 32 Q29.5 34.8 35.5 32" stroke="var(--accent, #ee8a9b)" stroke-width="2.5" stroke-linecap="round" />
        <ellipse cx="25" cy="46.4" rx="3.7" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="34" cy="46.4" rx="3.7" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <g class="pet-head" style="transform-origin: 29.5px 29px;">
          <g class="pup-alert-ear-l" style="transform-origin: 19.5px 17px;">
            <path d="M19.5 17 C11 11 7.5 15.5 10.5 21.5 C12.8 24.5 17.5 23 19.8 19.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <g class="pup-alert-ear-r" style="transform-origin: 39.5px 17px;">
            <path d="M39.5 17 C47.5 11 50.5 15.5 47.8 21.5 C45.5 24.5 41.2 23 39.2 19.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <ellipse cx="29.5" cy="21" rx="11.5" ry="10.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <circle cx="24.8" cy="20.2" r="3.1" fill="#FFFFFF" stroke="#3E3024" stroke-width="1.6" />
          <circle cx="34.2" cy="20.2" r="3.1" fill="#FFFFFF" stroke="#3E3024" stroke-width="1.6" />
          <circle cx="25.2" cy="20.2" r="1.45" fill="#3E3024" />
          <circle cx="34.6" cy="20.2" r="1.45" fill="#3E3024" />
          <circle cx="24.2" cy="19.1" r="0.65" fill="#FFFFFF" />
          <circle cx="33.6" cy="19.1" r="0.65" fill="#FFFFFF" />
          <path d="M28 22.8 C28 21.9 31 21.9 31 22.8 C31 23.6 29.5 24.3 29.5 24.3 C29.5 24.3 28 23.6 28 22.8 Z" fill="#3E3024" />
          <circle cx="29.5" cy="26.8" r="1.7" fill="#F79EB0" stroke="#46372A" stroke-width="1.35" />
        </g>
      </g>
    {:else if isScratching}
      <!-- Puppy lifting hind leg behind tilted ear to scratch -->
      <g class="pet-body-group" style="transform-origin: 33px 47px;">
        <path d="M43 41 C49 40 52 35 49.5 31.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        <path d="M22 45 C21 35 26 28.5 34.5 28.5 C42 28.5 45.5 35 44.5 45 C44.2 46.8 42.5 47.4 39.5 47.4 L26 47.4 C23.5 47.4 22.2 46.6 22 45 Z" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linejoin="round" />
        <path d="M27.5 30.8 Q34.5 33.4 41 30.8" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <ellipse cx="30" cy="46.4" rx="3.7" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="39" cy="46.4" rx="3.7" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <g class="pet-scratch-head" style="transform-origin: 34px 29px;">
          <path d="M23.5 17 C17.5 19.5 16.5 25.5 19.2 29 C21.2 31 24.5 29 25.5 24" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <path d="M42.5 15 C49 16.5 51.5 22.5 49 27 C47 29.2 42.8 27.5 41.6 22.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <ellipse cx="33.5" cy="20.5" rx="11.4" ry="9.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M27 20 C28.2 18.2 30.2 18.2 31.4 20" stroke="#3E3024" stroke-width="1.75" stroke-linecap="round" />
          <path d="M35.6 19.4 C36.8 17.6 38.8 17.6 40 19.4" stroke="#3E3024" stroke-width="1.75" stroke-linecap="round" />
          <ellipse cx="26" cy="23" rx="2.4" ry="1.3" fill="#F7B3C0" opacity="0.9" />
          <ellipse cx="41" cy="22.4" rx="2.4" ry="1.3" fill="#F7B3C0" opacity="0.9" />
          <path d="M32 21.8 C32 20.9 35 20.9 35 21.8 C35 22.7 33.5 23.4 33.5 23.4 C33.5 23.4 32 22.7 32 21.8 Z" fill="#3E3024" />
          <path d="M31.2 24.8 Q33.5 27.4 35.8 24.6" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
        </g>
        <g class="pet-scratch-leg" style="transform-origin: 24px 41px;">
          <path d="M24 41 C16 40 12.5 34.5 14 27.5 C15 23.5 18.5 22 21.5 23.8 C23.8 25.2 23 29 20.5 30.8 C19 32 19.5 35.5 23.5 37.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="17.8" cy="25.5" r="1.4" fill="#F7B3C0" />
        </g>
        <g class="pet-scratch-ticks">
          <path d="M10.5 22 Q8.5 25 10.5 28" stroke="#46372A" stroke-width="1.4" stroke-linecap="round" opacity="0.6" />
          <path d="M7.5 23.5 Q6 26 7.5 28.5" stroke="#46372A" stroke-width="1.2" stroke-linecap="round" opacity="0.4" />
        </g>
      </g>
    {:else if isChasingTail}
      <!-- Puppy genuinely curved into a circular C-arc spinning around to chase its own tail -->
      <ellipse cx="30" cy="48.5" rx="18" ry="2.4" fill="var(--text-primary, #46372a)" opacity="0.11" />
      <g class="pup-chase-spin" style="transform-origin: 30px 27px;">
        <path d="M13 15 A19 19 0 0 1 36 9" stroke="#D9A875" stroke-width="1.5" stroke-linecap="round" stroke-dasharray="4 3" opacity="0.75" />
        <path d="M47 39 A19 19 0 0 1 24 45" stroke="#D9A875" stroke-width="1.5" stroke-linecap="round" stroke-dasharray="4 3" opacity="0.75" />
        <ellipse cx="44.5" cy="18.5" rx="4.2" ry="2.8" transform="rotate(35 44.5 18.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="45" cy="36.5" rx="4.2" ry="2.8" transform="rotate(-25 45 36.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="29.5" cy="43.5" rx="4.2" ry="2.7" transform="rotate(15 29.5 43.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <path d="M24 14.5 C34 11 45 17 45 28 C45 38 35 43.5 24 40.5 C19 39 18 33.5 22.5 32.5 C29 34 35.5 31.5 35.5 26.8 C35.5 22 30 19.8 25 21.5 C21 22.8 19.5 16 24 14.5 Z" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="39.5" cy="27.5" rx="3.4" ry="5.2" fill="#F3DFC1" opacity="0.85" />
        <path d="M24 16 C18 15 15 19.5 18.5 23.5 C21 26 25.5 24 25 20.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        <path d="M26 34.5 Q29 38.5 25 41" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <g transform="rotate(-28 20 33)">
          <path d="M12.5 28 C8 30 7.5 35.5 10.5 37.8 C12.5 39 15 37 15.2 33" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" stroke-linecap="round" />
          <ellipse cx="20.5" cy="33" rx="8.8" ry="7.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M27 28.5 C31 30.5 31.5 35 28.8 37 C27 38.2 25 36.5 25 33" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" stroke-linecap="round" />
          <circle cx="17.5" cy="30.5" r="1.7" fill="#3E3024" />
          <circle cx="24" cy="30.5" r="1.7" fill="#3E3024" />
          <circle cx="17" cy="29.9" r="0.55" fill="#FFFDF7" />
          <circle cx="23.5" cy="29.9" r="0.55" fill="#FFFDF7" />
          <ellipse cx="20.8" cy="26.5" rx="2.6" ry="2.4" fill="#F79EB0" stroke="#46372A" stroke-width="1.35" />
          <circle cx="20.8" cy="28.6" r="1.3" fill="#3E3024" />
        </g>
      </g>
    {:else if isDigging}
      <!-- Puppy pitched forward digging rapidly with TWO alternating paws & prominent foreground flying brown dirt clods -->
      <ellipse cx="32" cy="48.5" rx="20" ry="2.5" fill="var(--text-primary, #46372a)" opacity="0.12" />
      <path d="M31 48.4 Q41 41 52 48.4 Z" fill="#C9965B" stroke="#7A4F24" stroke-width="1.4" />
      <g class="pup-dig-body" style="transform-origin: 24px 42px;">
        <g class="pup-dig-tail" style="transform-origin: 13px 23px;">
          <path d="M13 24 C7 20 6.5 13.5 10.5 11.5 C13 10.2 15 13 13.5 16 C12.5 18 14 21 17 22.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        </g>
        <rect x="13" y="34" width="5.2" height="12.5" rx="2.6" transform="rotate(-10 15.5 40)" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        <rect x="19" y="34.5" width="5.4" height="12.5" rx="2.7" transform="rotate(-6 21.5 40)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <path d="M12.5 29 C12.5 22 18.5 19.5 26 22.5 L38.5 29 C43.5 31.8 43.5 39 38.5 41.2 L23.5 38 C16.5 36.5 12.5 34 12.5 29 Z" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="22.5" cy="27.5" rx="4.4" ry="2.8" transform="rotate(20 22.5 27.5)" fill="#F3DFC1" opacity="0.82" />
        <path d="M33.5 27.5 Q37.5 32 36.5 38.5" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <g class="pup-dig-paw-l" style="transform-origin: 36px 39px;">
          <ellipse cx="38.5" cy="43.5" rx="4.4" ry="2.8" transform="rotate(22 38.5 43.5)" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pup-dig-paw-r" style="transform-origin: 42px 39px;">
          <ellipse cx="45" cy="43.8" rx="4.5" ry="2.9" transform="rotate(-18 45 43.8)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        </g>
        <g class="pup-dig-head" style="transform-origin: 42px 32px;">
          <path d="M38 22 C33 21.5 30 26.5 32 30.5 C34 32.8 38 31 39.2 26.8" fill="#F3DFC1" stroke="#46372A" stroke-width="1.95" stroke-linecap="round" />
          <ellipse cx="45.5" cy="29.5" rx="9.8" ry="8.6" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M51 23 C55.5 24 57.5 29 55 32.8 C53.2 34.6 50.2 33 49.8 28.8" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" stroke-linecap="round" />
          <circle cx="43.2" cy="29.8" r="1.85" fill="#3E3024" />
          <circle cx="50" cy="29.8" r="1.85" fill="#3E3024" />
          <circle cx="42.7" cy="29.1" r="0.6" fill="#FFFDF7" />
          <circle cx="49.5" cy="29.1" r="0.6" fill="#FFFDF7" />
          <ellipse cx="41" cy="32.8" rx="2.1" ry="1.15" fill="#F7B3C0" opacity="0.88" />
          <path d="M45.8 31.8 C45.8 31 48.6 31 48.6 31.8 C48.6 32.6 47.2 33.3 47.2 33.3 C47.2 33.3 45.8 32.6 45.8 31.8 Z" fill="#3E3024" />
          <path d="M45.5 34.4 Q47.4 37.8 49.2 34.4 Z" fill="#F79EB0" stroke="#46372A" stroke-width="1.3" />
        </g>
      </g>
      <!-- Foreground flying brown dirt clods & spray arcs kicking clearly backward through open air! -->
      <g class="pup-dirt-1">
        <circle cx="37" cy="41" r="2.5" fill="#9C6631" stroke="#5C3A18" stroke-width="1.05" />
      </g>
      <g class="pup-dirt-2">
        <rect x="33" y="39" width="4.2" height="3.6" rx="1.3" fill="#B57B3E" stroke="#5C3A18" stroke-width="1.05" />
      </g>
      <g class="pup-dirt-3">
        <circle cx="38" cy="43" r="2.1" fill="#7A4F24" stroke="#4E3014" stroke-width="0.9" />
      </g>
      <g class="pup-dirt-4">
        <circle cx="35" cy="40" r="1.9" fill="#C9965B" stroke="#5C3A18" stroke-width="0.95" />
      </g>
    {:else if isWaitLying}
      <!-- Puppy lying flat on belly, BOTH front legs stretched clearly straight forward PAST chin, chin on floor, big eyes looking UP -->
      <ellipse cx="31" cy="48.6" rx="25.5" ry="2.4" fill="var(--text-primary, #46372a)" opacity="0.12" />
      <g class="pup-wait-body" style="transform-origin: 28px 46px;">
        <g class="pup-wait-tail" style="transform-origin: 8px 39px;">
          <path d="M8.5 40 C3.5 38.5 2 32.5 5.2 30 C7.2 28.5 9.2 31 8.2 33.8 C7.5 35.8 9 38 11 38.6" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        </g>
        <path d="M8 43.5 C7.8 34.5 14 30.5 23 31.5 C30 32.2 34 35.5 35.5 41 L35.5 46.8 L12.5 46.8 C9.4 46.8 8.2 45.5 8 43.5 Z" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="18.5" cy="37" rx="5.5" ry="3.4" fill="#F3DFC1" opacity="0.85" />
        <ellipse cx="12" cy="46.2" rx="4.6" ry="2.4" fill="#F3DFC1" stroke="#46372A" stroke-width="1.8" />
        <path d="M28.5 33.5 Q31.5 37.5 31.5 43" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <!-- Far front leg stretched straight forward clearly past chin! -->
        <rect x="38" y="42.4" width="18.5" height="4.5" rx="2.25" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        <!-- Near front leg stretched straight forward clearly past chin with paw toes! -->
        <rect x="33.5" y="43.5" width="21.5" height="4.6" rx="2.3" fill="#FFFDF7" stroke="#46372A" stroke-width="1.95" />
        <path d="M51.5 45 L51.5 47.6 M53.3 45.2 L53.3 47.4" stroke="#46372A" stroke-width="1.15" stroke-linecap="round" />
        <g class="pup-wait-head" style="transform-origin: 36px 44px;">
          <path d="M27.5 34.5 C22.5 36.5 21.5 42.5 24.5 45.2 C26.6 46.8 29.8 44.5 30.2 40" fill="#F3DFC1" stroke="#46372A" stroke-width="1.95" stroke-linecap="round" />
          <path d="M44.2 34.5 C48.8 36.2 49.5 41.5 46.8 44.2 C45 45.6 42.4 43.8 42.2 39.8" fill="#F3DFC1" stroke="#46372A" stroke-width="1.9" stroke-linecap="round" />
          <ellipse cx="36" cy="38.2" rx="10" ry="8.1" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <circle cx="32" cy="36.8" r="2.55" fill="#FFFFFF" stroke="#3E3024" stroke-width="1.4" />
          <circle cx="40" cy="36.8" r="2.55" fill="#FFFFFF" stroke="#3E3024" stroke-width="1.4" />
          <circle cx="32" cy="35.6" r="1.45" fill="#3E3024" />
          <circle cx="40" cy="35.6" r="1.45" fill="#3E3024" />
          <circle cx="31.4" cy="35" r="0.55" fill="#FFFFFF" />
          <circle cx="39.4" cy="35" r="0.55" fill="#FFFFFF" />
          <path d="M29.8 32.8 Q32 31.8 34.2 32.8" stroke="#46372A" stroke-width="1.2" stroke-linecap="round" opacity="0.65" />
          <path d="M37.8 32.8 Q40 31.8 42.2 32.8" stroke="#46372A" stroke-width="1.2" stroke-linecap="round" opacity="0.65" />
          <ellipse cx="29" cy="40.5" rx="2.1" ry="1.1" fill="#F7B3C0" opacity="0.82" />
          <ellipse cx="43" cy="40.5" rx="2.1" ry="1.1" fill="#F7B3C0" opacity="0.82" />
          <path d="M34.5 39.8 C34.5 39 37.5 39 37.5 39.8 C37.5 40.6 36 41.3 36 41.3 C36 41.3 34.5 40.6 34.5 39.8 Z" fill="#3E3024" />
          <path d="M33.8 43.1 Q36 44.3 38.2 43.1" stroke="#46372A" stroke-width="1.4" stroke-linecap="round" />
        </g>
      </g>
    {:else if isFetchingBall}
      <!-- Puppy trotting back carrying a bright ball IN ITS MOUTH, then dropping & bouncing it on the floor -->
      <ellipse cx="30" cy="48.6" rx="19" ry="2.4" fill="var(--text-primary, #46372a)" opacity="0.12" />
      <g class="pup-fetch-runner" style="transform-origin: 28px 46px;">
        <g class="pup-fetch-leg-b" style="transform-origin: 17px 36px;">
          <rect x="14.5" y="36" width="4.8" height="10.5" rx="2.4" fill="#F3DFC1" stroke="#46372A" stroke-width="1.8" />
        </g>
        <g class="pup-fetch-leg-b" style="transform-origin: 31px 36px;">
          <rect x="28.5" y="36" width="4.8" height="10.5" rx="2.4" fill="#F3DFC1" stroke="#46372A" stroke-width="1.8" />
        </g>
        <g class="pup-fetch-tail" style="transform-origin: 12px 30px;">
          <path d="M12.5 31 C6 28.5 4.5 22 8 19 C10.2 17.2 12.8 19.8 11.8 22.5 C10.8 25 12.5 27.5 15.5 28.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        </g>
        <rect x="12" y="26" width="24" height="13.5" rx="6.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <ellipse cx="19.5" cy="31" rx="4.2" ry="2.6" fill="#F3DFC1" opacity="0.78" />
        <path d="M28.5 27 Q33 30.5 35 35" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <g class="pup-fetch-leg-a" style="transform-origin: 14px 36px;">
          <rect x="12" y="36" width="5" height="10.8" rx="2.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pup-fetch-leg-a" style="transform-origin: 33px 36px;">
          <rect x="31" y="36" width="5" height="10.8" rx="2.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pup-fetch-head" style="transform-origin: 36px 26px;">
          <path d="M27.5 14.5 C22.5 16.5 21 22.5 23.6 25.8 C25.6 27.8 29 26 29.6 21.4" fill="#F3DFC1" stroke="#46372A" stroke-width="1.95" stroke-linecap="round" />
          <ellipse cx="36.5" cy="18.5" rx="10.4" ry="9.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M43.5 14.5 C48 16.5 49.2 22 47 25.2 C45.4 27 42.8 25.2 42.4 21" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" stroke-linecap="round" />
          <path d="M31.6 18 C32.6 16.2 34.4 16.2 35.4 18" stroke="#3E3024" stroke-width="1.75" stroke-linecap="round" />
          <path d="M38.8 18 C39.8 16.2 41.6 16.2 42.6 18" stroke="#3E3024" stroke-width="1.75" stroke-linecap="round" />
          <ellipse cx="31" cy="21" rx="2.1" ry="1.15" fill="#F7B3C0" opacity="0.88" />
          <ellipse cx="43.2" cy="21" rx="2.1" ry="1.15" fill="#F7B3C0" opacity="0.88" />
          <path d="M36.5 19.6 C36.5 18.8 39.3 18.8 39.3 19.6 C39.3 20.4 37.9 21.1 37.9 21.1 C37.9 21.1 36.5 20.4 36.5 19.6 Z" fill="#3E3024" />
          <path d="M35.5 23.2 Q38 25.5 40.5 23.2" stroke="#46372A" stroke-width="1.45" stroke-linecap="round" />
        </g>
        <g class="pup-fetch-ball" style="transform-origin: 46.5px 25.5px;">
          <circle cx="46.5" cy="25.5" r="4.8" fill="#FF7A90" stroke="#46372A" stroke-width="1.6" />
          <path d="M43 23.5 Q46.5 22.2 50 24.4" stroke="#FFFDF7" stroke-width="1.2" stroke-linecap="round" />
          <path d="M43.2 27.2 Q46.5 28.4 49.8 26.2" stroke="#FFFDF7" stroke-width="1.1" stroke-linecap="round" />
        </g>
      </g>
    {:else if isGreeting}
      <!-- Excited welcoming puppy standing on hind legs waving BOTH front paws + joy sparkles, ZERO clipping -->
      <g class="pup-greet-group" style="transform-origin: 30px 47px;">
        <g class="pup-greet-spark-l">
          <path d="M9.5 10 L10.7 13.3 L14 14.5 L10.7 15.7 L9.5 19 L8.3 15.7 L5 14.5 L8.3 13.3 Z" fill="#FFC857" />
        </g>
        <g class="pup-greet-spark-r">
          <path d="M51 9 L52 12 L55 13 L52 14 L51 17 L50 14 L47 13 L50 12 Z" fill="#FF7A90" />
        </g>
        <g class="pup-greet-tail" style="transform-origin: 18px 39px;">
          <path d="M18 40 C10.5 38 8 31 11.5 27.5 C13.8 25.5 16.5 28 15.2 31 C14 33.5 16 36.2 19.2 37.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        </g>
        <ellipse cx="24" cy="44.8" rx="3.5" ry="3.2" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="36" cy="44.8" rx="3.5" ry="3.2" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="30" cy="36.5" rx="10.4" ry="8.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path d="M23.5 30 Q30 32.8 36.5 30" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <g class="pup-greet-paw-l" style="transform-origin: 21px 32px;">
          <ellipse cx="16.5" cy="27.5" rx="3.2" ry="4.4" transform="rotate(-38 16.5 27.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
          <circle cx="15.5" cy="26.5" r="1" fill="#F7B3C0" />
        </g>
        <g class="pup-greet-paw-r" style="transform-origin: 39px 32px;">
          <ellipse cx="43.5" cy="27.5" rx="3.2" ry="4.4" transform="rotate(38 43.5 27.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
          <circle cx="44.5" cy="26.5" r="1" fill="#F7B3C0" />
        </g>
        <g class="pet-head" style="transform-origin: 30px 28px;">
          <g class="pup-greet-ear-l" style="transform-origin: 20.5px 16px;">
            <path d="M20.5 16.5 C13.5 15.5 10.5 20.5 13 24.8 C15 26.8 19.5 25.2 21 21.2" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <g class="pup-greet-ear-r" style="transform-origin: 39.5px 16px;">
            <path d="M39.5 16.5 C46.5 15.5 49.5 20.5 47 24.8 C45 26.8 40.5 25.2 39 21.2" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <ellipse cx="30" cy="20" rx="10.8" ry="9.4" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M24.2 19.6 C25.2 17.8 27 17.8 28 19.6" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <path d="M32 19.6 C33 17.8 34.8 17.8 35.8 19.6" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22.5" cy="22.4" rx="2.5" ry="1.35" fill="#FF8AA6" opacity="0.92" />
          <ellipse cx="37.5" cy="22.4" rx="2.5" ry="1.35" fill="#FF8AA6" opacity="0.92" />
          <path d="M28.5 21.4 C28.5 20.5 31.5 20.5 31.5 21.4 C31.5 22.3 30 23.1 30 23.1 C30 23.1 28.5 22.3 28.5 21.4 Z" fill="#3E3024" />
          <path d="M27.4 24.1 Q30 28.2 32.6 24.1 Z" fill="#F79EB0" stroke="#46372A" stroke-width="1.4" stroke-linejoin="round" />
        </g>
      </g>
    {:else if isWagHabit}
      <!-- Puppy wagging tail vigorously in clear open space on left with vivid motion arcs -->
      <g class="pet-body-group" style="transform-origin: 36px 46px;">
        <g class="pup-wag-arcs">
          <path d="M5.5 23 Q3 28.5 5.8 34" stroke="#D99B58" stroke-width="1.7" stroke-linecap="round" />
          <path d="M18.5 21 Q21.5 26 19.2 31.5" stroke="#D99B58" stroke-width="1.7" stroke-linecap="round" />
        </g>
        <g class="pup-big-wag-tail" style="transform-origin: 21px 40px;">
          <path d="M21 40.5 C12 39 7.5 30.5 11 25 C13.2 21.8 17 24.5 15.2 28.8 C14 31.8 16.5 35.8 22 37.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2.1" stroke-linecap="round" />
        </g>
        <path d="M22.5 44.5 C21.5 34.5 26.5 28 35 28 C43.5 28 47 34.5 46 44.5 C45.7 46.4 44 47.2 41.5 47.2 L26.5 47.2 C24 47.2 22.7 46.2 22.5 44.5 Z" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linejoin="round" />
        <path d="M28.5 30 Q35 32.8 41.5 30" stroke="var(--accent, #ee8a9b)" stroke-width="2.5" stroke-linecap="round" />
        <ellipse cx="31" cy="46.2" rx="3.8" ry="2.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="39.5" cy="46.2" rx="3.8" ry="2.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <g class="pup-wag-head" style="transform-origin: 35px 27px;">
          <path d="M25 15.5 C19 17 17 22.5 19.2 27 C21 29.2 25 27.5 26.2 22.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <path d="M45 15.5 C51 17 53 22.5 50.8 27 C49 29.2 45 27.5 43.8 22.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <ellipse cx="35" cy="19" rx="11.2" ry="9.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M29 18.6 C30.1 16.8 32.1 16.8 33.2 18.6" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <path d="M36.8 18.6 C37.9 16.8 39.9 16.8 41 18.6" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="27.4" cy="21.6" rx="2.4" ry="1.3" fill="#F7B3C0" opacity="0.9" />
          <ellipse cx="42.6" cy="21.6" rx="2.4" ry="1.3" fill="#F7B3C0" opacity="0.9" />
          <path d="M33.5 20.5 C33.5 19.6 36.5 19.6 36.5 20.5 C36.5 21.4 35 22.2 35 22.2 C35 22.2 33.5 21.4 33.5 20.5 Z" fill="#3E3024" />
          <path d="M32.3 23.2 Q35 27.2 37.7 23.2 Z" fill="#F79EB0" stroke="#46372A" stroke-width="1.4" stroke-linejoin="round" />
        </g>
      </g>
    {:else if pose === 'sleep'}
      <g class="pet-body-group" style="transform-origin: 30px 46px;">
        <path
          d="M11 39 C7 37 6.5 32.5 9.5 31 C11.5 30 13 32 12.2 34.2"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linecap="round"
        />
        <path
          d="M12 43 C11 33 18 28 28 29 C34 29.5 39 33 41 38 L47 41 C49 42 49 46 45 46.5 L16 46.5 C12.5 46.5 11.5 45 12 43 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <ellipse cx="23" cy="35.5" rx="6.5" ry="4" fill="#F3DFC1" opacity="0.85" />
        <path d="M33 34 C35.5 36 37 38.5 37 41" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <ellipse cx="42" cy="36" rx="10.5" ry="8.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path
          d="M35 31 C30.5 33 29.5 39 32.5 41.5 C34.8 43 37.5 40.5 37.5 36.5"
          fill="#F3DFC1"
          stroke="#46372A"
          stroke-width="1.9"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
        <path d="M38.8 36.2 C40 37.8 42.2 37.8 43.4 36.2" stroke="#3E3024" stroke-width="1.65" stroke-linecap="round" />
        <path d="M46 36.2 C47.2 37.8 49.4 37.8 50.4 36.2" stroke="#3E3024" stroke-width="1.65" stroke-linecap="round" />
        <ellipse cx="38.5" cy="39.2" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.82" />
        <ellipse cx="49.5" cy="39.2" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.82" />
        <circle cx="45.2" cy="38.4" r="1.4" fill="#3E3024" />
        <ellipse cx="45" cy="45.5" rx="4.5" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="52.5" cy="45.5" rx="3.8" ry="2.2" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
      </g>
    {:else if pose === 'dangle'}
      <!-- Lifted by scruff, kicking dangling paws, wide cute surprised eyes -->
      <g class="pet-body-group" style="transform-origin: 30px 10px;">
        <!-- Subtle scruff pinch mark at top -->
        <path d="M26.5 7.5 Q30 4 33.5 7.5" stroke="#46372A" stroke-width="1.8" stroke-linecap="round" />
        <!-- Wiggling tail -->
        <g class="pet-tail" style="transform-origin: 20px 36px;">
          <path d="M21 36 C15 37.5 13 33 16 30.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" stroke-linecap="round" />
        </g>
        <!-- Elongated dangling torso -->
        <rect x="21.5" y="23" width="17" height="19.5" rx="8.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path d="M23.5 25.5 Q30 28.5 36.5 25.5" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <!-- Dangling kicking hind paws -->
        <g class="pet-dangle-paw-a" style="transform-origin: 25.5px 41px;">
          <ellipse cx="25" cy="45.5" rx="3.3" ry="4.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 34.5px 41px;">
          <ellipse cx="35" cy="45.5" rx="3.3" ry="4.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Dangling front paws -->
        <g class="pet-dangle-paw-b" style="transform-origin: 21px 30px;">
          <ellipse cx="18.5" cy="33.5" rx="3" ry="4.1" transform="rotate(24 18.5 33.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-a" style="transform-origin: 39px 30px;">
          <ellipse cx="41.5" cy="33.5" rx="3" ry="4.1" transform="rotate(-24 41.5 33.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Head with wide cute eyes -->
        <g class="pet-head">
          <path d="M20 12.5 C13.5 14.5 12 21 15 24.8 C17.2 26.8 20.5 24.5 21.4 19.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <path d="M40 12.5 C46.5 14.5 48 21 45 24.8 C42.8 26.8 39.5 24.5 38.6 19.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <ellipse cx="30" cy="16" rx="11.2" ry="9.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <!-- Wide surprised sparkly eyes -->
          <circle cx="25.5" cy="15.5" r="2.4" fill="#3E3024" />
          <circle cx="34.5" cy="15.5" r="2.4" fill="#3E3024" />
          <circle cx="24.7" cy="14.7" r="0.9" fill="#FFFDF7" />
          <circle cx="33.7" cy="14.7" r="0.9" fill="#FFFDF7" />
          <circle cx="26.2" cy="16.4" r="0.45" fill="#FFFDF7" />
          <circle cx="35.2" cy="16.4" r="0.45" fill="#FFFDF7" />
          <ellipse cx="22" cy="18.8" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.85" />
          <ellipse cx="38" cy="18.8" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.85" />
          <path d="M28.5 17.6 C28.5 16.7 31.5 16.7 31.5 17.6 C31.5 18.5 30 19.2 30 19.2 C30 19.2 28.5 18.5 28.5 17.6 Z" fill="#3E3024" />
          <!-- Tiny surprised 'o' mouth -->
          <circle cx="30" cy="21.4" r="1.45" fill="#F79EB0" stroke="#46372A" stroke-width="1.3" />
        </g>
      </g>
    {:else if pose === 'climb' || anim === 'climb' || anim === 'mantle'}
      <!-- Flush-against-wall Shimeji climbing puppy: body turned sideways gripping right wall edge (x=57.5) -->
      <g class="pet-body-group" style="transform-origin: 54px 26px;">
        <g class="pet-tail" style="transform-origin: 36px 39px;">
          <path d="M36 39 C27 40.5 24 34.5 27.5 30.5 C30 28 33 31 31.5 33.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        </g>
        <g class="pet-climb-paw-a" style="transform-origin: 51px 37px;">
          <path d="M47 35.5 C51.5 35.2 56 36 58 38 C58.6 39.6 56.2 41.2 52.5 40.8 L46.5 40" fill="#F3DFC1" stroke="#46372A" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="56" cy="38.5" r="0.95" fill="#F7B3C0" />
        </g>
        <g class="pet-climb-paw-b" style="transform-origin: 51px 42px;">
          <path d="M46 40 C51 40 56 41 58 43.2 C58.6 45 56 46.8 52 46.2 L45.5 45" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="56" cy="43.8" r="1.05" fill="#F7B3C0" />
        </g>
        <g class="pet-climb-paw-a" style="transform-origin: 51px 22px;">
          <path d="M47 22.5 C51.5 18.5 55.5 15 58 16.2 C59 17.8 57.5 21 54 23.2 L48.5 25.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="56.4" cy="18.2" r="1.05" fill="#F7B3C0" />
        </g>
        <path d="M35.5 27 C35 22 39 19.5 45 20.5 C51.5 21.5 54 25.5 54 33 C54 40 51 44.5 45 44.8 C38.5 45 35.5 41 35.5 35 Z" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="41" cy="33" rx="3.4" ry="5.6" fill="#F3DFC1" opacity="0.82" />
        <path d="M38.5 23.8 Q46 26.8 53 24" stroke="var(--accent, #ee8a9b)" stroke-width="2.3" stroke-linecap="round" />
        <g class="pet-climb-paw-b" style="transform-origin: 50px 30px;">
          <path d="M46 29.5 C51 28.5 56 28.2 58 29.8 C58.6 31.6 56.5 33.8 52.5 33.8 L46.5 33.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="56.2" cy="31" r="1.05" fill="#F7B3C0" />
        </g>
        <g class="pet-head">
          <ellipse cx="46.2" cy="14.5" rx="9.6" ry="8.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M38 11.5 C32.5 13.5 31.5 19.8 34.4 23 C36.4 24.8 39.2 22.8 39.6 18.2" fill="#F3DFC1" stroke="#46372A" stroke-width="1.95" stroke-linecap="round" />
          <circle cx="46" cy="13.2" r="1.85" fill="#3E3024" />
          <circle cx="52.2" cy="13.2" r="1.75" fill="#3E3024" />
          <circle cx="45.5" cy="12.5" r="0.6" fill="#FFFDF7" />
          <circle cx="51.7" cy="12.5" r="0.55" fill="#FFFDF7" />
          <ellipse cx="43.8" cy="16.5" rx="2" ry="1.05" fill="#F7B3C0" opacity="0.84" />
          <path d="M51 15.6 C51 14.8 53.6 14.8 53.6 15.6 C53.6 16.4 52.3 17.1 52.3 17.1 C52.3 17.1 51 16.4 51 15.6 Z" fill="#3E3024" />
          <path d="M49 18.6 Q51.4 20 53.4 18.5" stroke="#46372A" stroke-width="1.45" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'fall'}
      <!-- Airborne cute falling puppy with flailing paws & fluttering ears -->
      <g class="pet-body-group" style="transform-origin: 30px 26px;">
        <!-- Wind speed lines -->
        <path d="M11 8 L11 14 M49 7 L49 13" stroke="var(--text-muted, #868a94)" stroke-width="1.4" stroke-linecap="round" opacity="0.55" />
        <g class="pet-tail" style="transform-origin: 17px 31px;">
          <path d="M17 31 C10 27 9 20 13 18" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        </g>
        <!-- Flailing hind paws -->
        <g class="pet-flail-a" style="transform-origin: 21px 38px;">
          <ellipse cx="17.5" cy="41.5" rx="3.4" ry="4.5" transform="rotate(34 17.5 41.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-flail-b" style="transform-origin: 39px 38px;">
          <ellipse cx="42.5" cy="41.5" rx="3.4" ry="4.5" transform="rotate(-34 42.5 41.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Airborne plump body -->
        <ellipse cx="30" cy="33" rx="11.2" ry="8.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path d="M23 26.5 Q30 29.5 37 26.5" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <!-- Outstretched flailing front paws -->
        <g class="pet-flail-b" style="transform-origin: 20px 29px;">
          <ellipse cx="15.5" cy="27" rx="3.2" ry="4.4" transform="rotate(-55 15.5 27)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-flail-a" style="transform-origin: 40px 29px;">
          <ellipse cx="44.5" cy="27" rx="3.2" ry="4.4" transform="rotate(55 44.5 27)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Head with flying ears & surprised eyes -->
        <g class="pet-head">
          <g class="pet-ear-l" style="transform-origin: 20px 13px;">
            <path d="M20 13 C12 10 9.5 14 11.8 18.8 C14 21 18.5 20 20.5 16.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 40px 13px;">
            <path d="M40 13 C48 10 50.5 14 48.2 18.8 C46 21 41.5 20 39.5 16.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <ellipse cx="30" cy="17.5" rx="11.2" ry="9.6" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <circle cx="25.5" cy="17" r="2.2" fill="#3E3024" />
          <circle cx="34.5" cy="17" r="2.2" fill="#3E3024" />
          <circle cx="24.8" cy="16.2" r="0.85" fill="#FFFDF7" />
          <circle cx="33.8" cy="16.2" r="0.85" fill="#FFFDF7" />
          <path d="M28.6 19 C28.6 18.1 31.4 18.1 31.4 19 C31.4 19.9 30 20.6 30 20.6 C30 20.6 28.6 19.9 28.6 19 Z" fill="#3E3024" />
          <ellipse cx="30" cy="22.8" rx="1.9" ry="2.2" fill="#F79EB0" stroke="#46372A" stroke-width="1.35" />
        </g>
      </g>
    {:else if pose === 'petted'}
      <!-- Blissful stroked puppy: squished happy posture, curved eyes, deeper rosy blush -->
      <g class="pet-body-group" style="transform-origin: 31px 46px;">
        <g class="pet-tail" style="transform-origin: 18px 40px;">
          <path
            d="M18 41 C10.5 39.5 7.8 33.5 10.5 29.5 C12.4 27.4 15.2 29.2 14.4 32 C13.6 34.8 15.8 37.4 19.5 38.4"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <path
          d="M17.5 44.5 C16.5 35.5 22 29 31.5 29 C40.5 29 44.5 35.5 43.5 44.5 C43.2 46.4 41.2 47 38.5 47 L22 47 C19.3 47 17.8 46.2 17.5 44.5 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M24.5 31 Q31.5 33.8 38.5 31" stroke="var(--accent, #ee8a9b)" stroke-width="2.6" stroke-linecap="round" />
        <ellipse cx="27.5" cy="45.8" rx="4" ry="2.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="36" cy="45.8" rx="4" ry="2.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <g class="pet-head" style="transform-origin: 31.5px 28px;">
          <g class="pet-ear-l" style="transform-origin: 21px 18px;">
            <path d="M21 17.5 C14 19.5 11.8 25.5 14.5 29.8 C16.6 31.8 21.2 30 22.4 24.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 42px 18px;">
            <path d="M42 17.5 C49 19.5 51.2 25.5 48.5 29.8 C46.4 31.8 41.8 30 40.6 24.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <!-- Gently squished happy head -->
          <ellipse cx="31.5" cy="20.2" rx="12.5" ry="9.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <!-- Blissful happy curved eyes -->
          <path d="M24.6 19.5 C25.8 17.4 28.2 17.4 29.4 19.5" stroke="#3E3024" stroke-width="1.85" stroke-linecap="round" />
          <path d="M33.6 19.5 C34.8 17.4 37.2 17.4 38.4 19.5" stroke="#3E3024" stroke-width="1.85" stroke-linecap="round" />
          <!-- Deeper rosy blush -->
          <ellipse cx="22.8" cy="22.5" rx="3.1" ry="1.7" fill="#FF8AA6" opacity="0.95" />
          <ellipse cx="40.2" cy="22.5" rx="3.1" ry="1.7" fill="#FF8AA6" opacity="0.95" />
          <path d="M29.8 21.4 C29.8 20.5 33.2 20.5 33.2 21.4 C33.2 22.3 31.5 23.1 31.5 23.1 C31.5 23.1 29.8 22.3 29.8 21.4 Z" fill="#3E3024" />
          <path d="M28.2 24.2 C29.5 25.8 30.8 25.2 31.5 23.9 C32.2 25.2 33.5 25.8 34.8 24.2" stroke="#46372A" stroke-width="1.65" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'sit'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 30px;' : 'transform-origin: 31px 46px;'}>
        <g class="pet-tail" style="transform-origin: 18px 39px;">
          <path
            d="M18 40 C11 39 8 33 10.5 29 C12.2 26.8 15.2 28.5 14.5 31.4 C13.8 34 15.8 36.5 19.5 37.4"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </g>
        <path
          d="M18 44 C17 34 22 27.5 31 27.5 C39.5 27.5 43.5 34.5 42.5 44 C42.2 46.2 40.5 47 38 47 L22 47 C19.5 47 18.2 46 18 44 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M21 43 C20 38 22.5 35.5 25.5 36.5" stroke="#46372A" stroke-width="1.6" stroke-linecap="round" opacity="0.65" />
        <path d="M24.5 29.5 Q31.5 32.5 38.5 29.5" stroke="var(--accent, #ee8a9b)" stroke-width="2.6" stroke-linecap="round" />
        <circle cx="31.5" cy="32.2" r="1.8" fill="var(--accent, #ee8a9b)" stroke="#46372A" stroke-width="1.1" />
        {#if isTyping}
          <!-- BongoCat alternating tapping paws -->
          <g class="pet-type-paw-l" style="transform-origin: 25px 41px;">
            <ellipse cx="24" cy="43.5" rx="4.2" ry="3" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
          <g class="pet-type-paw-r" style="transform-origin: 38px 41px;">
            <ellipse cx="39" cy="43.5" rx="4.2" ry="3" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
        {:else if isWaving}
          <ellipse cx="27.5" cy="45.8" rx="3.9" ry="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          <g class="pet-wave-paw" style="transform-origin: 41px 36px;">
            <ellipse cx="45.5" cy="30.5" rx="3.4" ry="4.4" transform="rotate(34 45.5 30.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
            <circle cx="46.2" cy="29.5" r="1.05" fill="#F7B3C0" />
          </g>
        {:else}
          <ellipse cx="27.5" cy="45.8" rx="3.9" ry="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          <g class="pet-tap-paw" style="transform-origin: 36px 46px;">
            <ellipse cx="36" cy="45.8" rx="3.9" ry="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
        {/if}
        <g class="pet-head" style="transform-origin: 31.5px 27px;">
          <g class="pet-ear-l" style="transform-origin: 21px 16px;">
            <path
              d="M21 15 C14.5 16.5 12 23 14.5 27.8 C16.6 30.2 21.2 28.4 22.4 22.8"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </g>
          <g class="pet-ear-r" style="transform-origin: 42px 16px;">
            <path
              d="M42 15 C48.5 16.5 51 23 48.5 27.8 C46.4 30.2 41.8 28.4 40.6 22.8"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </g>
          <ellipse cx="31.5" cy="18.5" rx="12" ry="10.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          {#if isYawning}
            <path d="M25.5 17.8 C26.6 16.5 28.2 16.5 29.2 17.8" stroke="#3E3024" stroke-width="1.7" stroke-linecap="round" />
            <path d="M33.8 17.8 C34.8 16.5 36.4 16.5 37.5 17.8" stroke="#3E3024" stroke-width="1.7" stroke-linecap="round" />
            <ellipse cx="31.5" cy="23.4" rx="2.6" ry="3.1" fill="#F48AA0" stroke="#3E3024" stroke-width="1.5" />
          {:else}
            <g class="pet-blink-wrap" style="transform-origin: 31.5px 18px;">
              <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
                <circle cx="27" cy="18" r="1.95" fill="#3E3024" />
                <circle cx="36" cy="18" r="1.95" fill="#3E3024" />
                <circle cx="26.4" cy="17.3" r="0.65" fill="#FFFDF7" />
                <circle cx="35.4" cy="17.3" r="0.65" fill="#FFFDF7" />
              </g>
            </g>
            <path d="M28.8 23.2 C29.8 24.4 30.9 24 31.5 22.8 C32.1 24 33.2 24.4 34.2 23.2" stroke="#46372A" stroke-width="1.55" stroke-linecap="round" />
          {/if}
          <ellipse cx="23.2" cy="21.4" rx={isPouting ? 3.2 : 2.5} ry={isPouting ? 1.85 : 1.35} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.82} />
          <ellipse cx="39.8" cy="21.4" rx={isPouting ? 3.2 : 2.5} ry={isPouting ? 1.85 : 1.35} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.82} />
          <path d="M29.8 20.1 C29.8 19.1 33.2 19.1 33.2 20.1 C33.2 21.1 31.5 22 31.5 22 C31.5 22 29.8 21.1 29.8 20.1 Z" fill="#3E3024" />
        </g>
      </g>
    {:else if pose === 'lie'}
      <!-- Relaxed static lying puppy: belly flush on floor, front paws stretched forward, gentle blink & eye tracking -->
      <g class="pet-body-group" style="transform-origin: 30px 47px;">
        <g class="pet-tail" style="transform-origin: 9px 40px;">
          <path
            d="M9.5 40.5 C4.5 39 3 33.5 6 31 C7.8 29.6 9.8 31.8 8.8 34.4 C8.1 36.2 9.5 38.2 11.5 39"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <path
          d="M9 44 C8.8 35 14.8 31 23.5 32 C30.5 32.8 34.5 36 35.8 41.2 L35.8 47.2 L13 47.2 C10 47.2 9.1 46 9 44 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <ellipse cx="19" cy="37.4" rx="5.4" ry="3.2" fill="#F3DFC1" opacity="0.82" />
        <ellipse cx="13" cy="46.4" rx="4.4" ry="2.2" fill="#F3DFC1" stroke="#46372A" stroke-width="1.8" />
        <path d="M29 33.8 Q31.8 37.8 31.8 43.2" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <!-- Far front paw resting flat on ground -->
        <rect x="38" y="42.8" width="16.5" height="4.4" rx="2.2" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        <!-- Near front paw stretched forward on ground -->
        <rect x="34" y="43.8" width="19.5" height="4.4" rx="2.2" fill="#FFFDF7" stroke="#46372A" stroke-width="1.95" />
        <path d="M50.2 45.2 L50.2 47.6 M52 45.4 L52 47.4" stroke="#46372A" stroke-width="1.15" stroke-linecap="round" />
        <g class="pet-head" style="transform-origin: 36px 43px;">
          <g class="pet-ear-l" style="transform-origin: 28px 34px;">
            <path d="M27.8 34.2 C22.8 36 21.8 42 24.8 44.6 C26.8 46.2 30 44 30.4 39.6" fill="#F3DFC1" stroke="#46372A" stroke-width="1.95" stroke-linecap="round" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 44px 34px;">
            <path d="M44.2 34.2 C48.8 35.8 49.4 41.2 46.8 43.8 C45 45.2 42.4 43.4 42.2 39.4" fill="#F3DFC1" stroke="#46372A" stroke-width="1.9" stroke-linecap="round" />
          </g>
          <ellipse cx="36" cy="37.6" rx="10" ry="8.1" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          {#if isYawning}
            <path d="M30.5 36.8 C31.6 35.6 33.1 35.6 34.1 36.8" stroke="#3E3024" stroke-width="1.65" stroke-linecap="round" />
            <path d="M37.9 36.8 C38.9 35.6 40.4 35.6 41.5 36.8" stroke="#3E3024" stroke-width="1.65" stroke-linecap="round" />
            <ellipse cx="36" cy="41.8" rx="2.3" ry="2.7" fill="#F48AA0" stroke="#3E3024" stroke-width="1.4" />
          {:else}
            <g class="pet-blink-wrap" style="transform-origin: 36px 36.6px;">
              <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
                <circle cx="32.2" cy="36.6" r="1.85" fill="#3E3024" />
                <circle cx="39.8" cy="36.6" r="1.85" fill="#3E3024" />
                <circle cx="31.6" cy="36" r="0.6" fill="#FFFDF7" />
                <circle cx="39.2" cy="36" r="0.6" fill="#FFFDF7" />
              </g>
            </g>
            <path d="M33.8 42.2 C34.7 43.2 35.5 42.9 36 41.9 C36.5 42.9 37.3 43.2 38.2 42.2" stroke="#46372A" stroke-width="1.45" stroke-linecap="round" />
          {/if}
          <ellipse cx="29.2" cy="39.8" rx={isPouting ? 2.8 : 2.1} ry={isPouting ? 1.55 : 1.15} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.84} />
          <ellipse cx="42.8" cy="39.8" rx={isPouting ? 2.8 : 2.1} ry={isPouting ? 1.55 : 1.15} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.84} />
          <path d="M34.5 39.2 C34.5 38.4 37.5 38.4 37.5 39.2 C37.5 40 36 40.7 36 40.7 C36 40.7 34.5 40 34.5 39.2 Z" fill="#3E3024" />
        </g>
      </g>
    {:else if pose === 'happy'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 28px;' : 'transform-origin: 30px 44px;'}>
        <g class="pet-tail" style="transform-origin: 16px 32px;">
          <path
            d="M16 33 C9 30 7 23 10.5 19.5 C12.8 17.5 15.5 20 14.2 22.8 C13 25.5 15 28.5 18 30"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <ellipse cx="22" cy="40.5" rx="3.4" ry="4.5" transform="rotate(18 22 40.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="36.5" cy="40.5" rx="3.4" ry="4.5" transform="rotate(-18 36.5 40.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="30" cy="32.5" rx="11.5" ry="9.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path d="M22.5 26 Q30 29 37.5 26" stroke="var(--accent, #ee8a9b)" stroke-width="2.5" stroke-linecap="round" />
        <ellipse cx="20.5" cy="27.5" rx="3.3" ry="4.3" transform="rotate(-38 20.5 27.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <g class="pet-wave-paw pet-tap-paw" style="transform-origin: 38px 30px;">
          <ellipse cx="40.5" cy="27.5" rx="3.3" ry="4.3" transform="rotate(38 40.5 27.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        </g>
        <g class="pet-head" style="transform-origin: 30px 24px;">
          <g class="pet-ear-l" style="transform-origin: 20px 12px;">
            <path d="M20 12.5 C12.5 11.5 9.5 17 12 21.5 C14.2 23.6 19 22 20.8 17.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 40px 12px;">
            <path d="M40 12.5 C47.5 11.5 50.5 17 48 21.5 C45.8 23.6 41 22 39.2 17.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <ellipse cx="30" cy="15.5" rx="11.5" ry="10" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M23.8 15.2 C24.8 13.4 26.8 13.4 27.8 15.2" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <path d="M32.2 15.2 C33.2 13.4 35.2 13.4 36.2 15.2" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22" cy="18.2" rx={isPouting ? 3.2 : 2.6} ry={isPouting ? 1.85 : 1.4} fill={isPouting ? '#FF8AA6' : '#F79EB0'} opacity={isPouting ? 0.96 : 0.9} />
          <ellipse cx="38" cy="18.2" rx={isPouting ? 3.2 : 2.6} ry={isPouting ? 1.85 : 1.4} fill={isPouting ? '#FF8AA6' : '#F79EB0'} opacity={isPouting ? 0.96 : 0.9} />
          <path d="M28.4 17.2 C28.4 16.2 31.6 16.2 31.6 17.2 C31.6 18.2 30 19 30 19 C30 19 28.4 18.2 28.4 17.2 Z" fill="#3E3024" />
          <path d="M27.2 20 Q30 24.4 32.8 20 Z" fill="#F79EB0" stroke="#46372A" stroke-width="1.45" stroke-linejoin="round" />
        </g>
      </g>
    {:else if pose === 'worried'}
      <g class="pet-body-group" style="transform-origin: 30px 46px;">
        <path d="M17 41 C12.5 41.5 11 38 13.2 36" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        <path
          d="M19 45 C18.5 34.5 23 28.5 30.5 28.5 C38 28.5 42 34.5 41.5 45 C41.2 46.6 39.5 47 37 47 L23.5 47 C21 47 19.3 46.5 19 45 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
        />
        <path d="M24 30.5 Q30.5 33 37 30.5" stroke="var(--danger, #e5484d)" stroke-width="2.4" stroke-linecap="round" />
        <ellipse cx="25" cy="36.5" rx="3.4" ry="2.7" transform="rotate(-18 25 36.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.8" />
        <ellipse cx="36" cy="36.5" rx="3.4" ry="2.7" transform="rotate(18 36 36.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.8" />
        <ellipse cx="25" cy="46.2" rx="3.6" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="36" cy="46.2" rx="3.6" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <g class="pet-head">
          <path d="M20.5 17 C14.5 19 12.5 25.5 15 29.8 C17 31.8 21 29.5 22 24" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <path d="M40.5 17 C46.5 19 48.5 25.5 46 29.8 C44 31.8 40 29.5 39 24" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <ellipse cx="30.5" cy="19.5" rx="11.5" ry="10.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M24 15 L28 16.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
          <path d="M37 15 L33 16.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
          <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
            <circle cx="26.3" cy="19" r="2.05" fill="#3E3024" />
            <circle cx="34.7" cy="19" r="2.05" fill="#3E3024" />
            <circle cx="25.7" cy="18.3" r="0.7" fill="#FFFDF7" />
            <circle cx="34.1" cy="18.3" r="0.7" fill="#FFFDF7" />
          </g>
          <path d="M29 21.1 C29 20.2 32 20.2 32 21.1 C32 22 30.5 22.8 30.5 22.8 C30.5 22.8 29 22 29 21.1 Z" fill="#3E3024" />
          <path d="M27.4 24.8 Q29 23.4 30.5 24.8 Q32 26 33.6 24.6" stroke="#46372A" stroke-width="1.55" stroke-linecap="round" />
          <path
            d="M44.5 11.2 C44.5 11.2 47.4 14.8 47.4 16.6 C47.4 18.2 46.1 19.3 44.5 19.3 C42.9 19.3 41.6 18.2 41.6 16.6 C41.6 14.8 44.5 11.2 44.5 11.2 Z"
            fill="#6CC4FF"
            stroke="#3B7BB5"
            stroke-width="1.2"
          />
        </g>
      </g>
    {:else}
      <!-- Stand & Walk poses -->
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 30px;' : 'transform-origin: 30px 46px;'}>
        <g class="pet-leg-b" style="transform-origin: 21px 36px;">
          <rect x="18" y="36" width="5.2" height="10.5" rx="2.6" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-leg-b" style="transform-origin: 36px 36px;">
          <rect x="33.5" y="36" width="5.2" height="10.5" rx="2.6" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-tail" style="transform-origin: 15px 30px;">
          <path
            d="M15.5 31 C9 29.5 6.8 23.5 9.5 20 C11.4 17.8 14.4 19.8 13.6 22.6 C12.8 25.2 14.8 27.8 18 28.8"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <rect x="14.5" y="25.5" width="26.5" height="14.5" rx="7.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <ellipse cx="22.5" cy="30.5" rx="4.5" ry="2.8" fill="#F3DFC1" opacity="0.75" />
        <path d="M32 26.5 Q37.5 30 39.8 35" stroke="var(--accent, #ee8a9b)" stroke-width="2.5" stroke-linecap="round" />
        <g class="pet-leg-a" style="transform-origin: 17px 36px;">
          <rect x="14.5" y="36" width="5.4" height="11" rx="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        </g>
        {#if isPatting}
          <g class="pet-pat-paw" style="transform-origin: 40px 33px;">
            <path
              d="M39 33 C45 31 51.5 29.5 55 31.5 C57.2 32.8 56.5 36 53.5 36.2 C49.5 36.4 44.5 36.5 39.5 36.8"
              fill="#FFFDF7"
              stroke="#46372A"
              stroke-width="1.9"
              stroke-linecap="round"
            />
            <circle cx="53.5" cy="33.8" r="1.2" fill="#F7B3C0" />
          </g>
        {:else if isWaving}
          <g class="pet-wave-paw" style="transform-origin: 40px 34px;">
            <path
              d="M39.5 34.5 C44.5 31 49.5 26 52.8 27.6 C55.2 28.8 54.4 32.4 51.4 33.4 C47.8 34.6 43.8 36 39.8 37.2"
              fill="#FFFDF7"
              stroke="#46372A"
              stroke-width="1.9"
              stroke-linecap="round"
            />
            <circle cx="51.6" cy="29.8" r="1.2" fill="#F7B3C0" />
          </g>
        {:else}
          <g class="pet-leg-a pet-tap-paw" style="transform-origin: 39px 36px;">
            <rect x="36.2" y="36" width="5.4" height="11" rx="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
        {/if}
        <g class="pet-head" style="transform-origin: 40px 26px;">
          <g class="pet-ear-l" style="transform-origin: 31px 14px;">
            <path
              d="M31 14 C25.5 16 24 22.5 26.8 26.2 C29 28.2 32.6 26.2 33.2 21.2"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </g>
          <ellipse cx="40.5" cy="18" rx="11.2" ry="9.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <g class="pet-ear-r" style="transform-origin: 48px 14px;">
            <path
              d="M48 14 C53 16 54.5 22 52 25.5 C50.2 27.5 47.4 25.5 47 20.8"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="1.9"
              stroke-linecap="round"
            />
          </g>
          <g class="pet-blink-wrap" style="transform-origin: 41.2px 17.5px;">
            <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
              <circle cx="37.2" cy="17.5" r="1.9" fill="#3E3024" />
              <circle cx="45.2" cy="17.5" r="1.9" fill="#3E3024" />
              <circle cx="36.6" cy="16.8" r="0.62" fill="#FFFDF7" />
              <circle cx="44.6" cy="16.8" r="0.62" fill="#FFFDF7" />
            </g>
          </g>
          <ellipse cx="34.2" cy="20.7" rx={isPouting ? 2.9 : 2.2} ry={isPouting ? 1.65 : 1.2} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.82} />
          <ellipse cx="48.2" cy="20.7" rx={isPouting ? 2.9 : 2.2} ry={isPouting ? 1.65 : 1.2} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.82} />
          <path d="M40.3 19.5 C40.3 18.6 43.3 18.6 43.3 19.5 C43.3 20.4 41.8 21.2 41.8 21.2 C41.8 21.2 40.3 20.4 40.3 19.5 Z" fill="#3E3024" />
          <path d="M39.2 22.5 C40.1 23.6 41.2 23.2 41.8 22.2 C42.4 23.2 43.5 23.6 44.4 22.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
        </g>
      </g>
    {/if}
    </g>
  </svg>
{:else if species === 'cat'}
  <!-- Cloud Cat: 11 distinct poses -->
  <svg
    class={`pet-svg ${animClassSuffix}`}
    class:is-walking={isWalking}
    class:is-running={isRunning}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    class:is-typing={isTyping}
    class:is-dangling={isDangling}
    class:is-climbing={isClimbing}
    class:is-falling={isFalling}
    class:is-petted={isPetted}
    class:is-eating={isEating}
    class:is-pouting={isPouting}
    class:is-rolling={isRolling}
    class:is-waving={isWaving}
    class:is-blink-shut={blinkShut}
    data-step={motionStep}
    viewBox="0 0 60 52"
    width={renderWidth}
    height={renderHeight}
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    {#if !hideShadow}
      <ellipse
        class="pet-shadow"
        style="transform-origin: 30px 48.5px;"
        cx="30"
        cy="48.5"
        rx={pose === 'lie' ? 21.5 : pose === 'sleep' ? 21 : pose === 'happy' ? 14 : pose === 'petted' ? 18 : 17}
        ry="2.6"
        fill="var(--text-primary, #354a66)"
        opacity={pose === 'happy' ? 0.11 : 0.13}
      />
    {/if}

    <g class="pet-pose-morph" style="transform-origin: 30.5px 47px;">
    {#if isAlert}
      <!-- Startled alert cat: tall perked ears, wide O_O eyes, puffed upright tail, crisp ! mark -->
      <g class="pet-body-group cat-alert-group" style="transform-origin: 29px 47px;">
        <g class="pet-alert-bang" style="transform-origin: 51px 15px;">
          <rect x="49.2" y="7.5" width="3.4" height="8" rx="1.7" fill="#FF6B8A" stroke="#5A7DA6" stroke-width="1.2" />
          <circle cx="50.9" cy="18.8" r="1.85" fill="#FF6B8A" stroke="#5A7DA6" stroke-width="1.2" />
        </g>
        <!-- Puffed vertical alarmed tail -->
        <path d="M16.5 41 C10.5 37 10 26 14 21" fill="none" stroke="#5A7DA6" stroke-width="2.5" stroke-linecap="round" />
        <path d="M18.5 45 C17.5 35.5 22.5 29.5 29.5 29.5 C36.5 29.5 40.5 35.5 39.5 45 C39.2 46.8 37.5 47.4 35 47.4 L23 47.4 C20.5 47.4 18.8 46.6 18.5 45 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="29.5" cy="40" rx="5.4" ry="4.6" fill="#E8F2FC" opacity="0.82" />
        <path d="M23.5 31.2 Q29.5 33.8 35.5 31.2" stroke="var(--accent, #6da7e8)" stroke-width="2.4" stroke-linecap="round" />
        <circle cx="29.5" cy="33.5" r="1.8" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.05" />
        <ellipse cx="25.5" cy="46.4" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="33.5" cy="46.4" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <g class="pet-head" style="transform-origin: 29.5px 29px;">
          <!-- Tall straight-up perked ears -->
          <path d="M20 17 L16.5 6.8 L25.2 13 C28 12 31 12 33.8 13 L42.5 6.8 L39 17 C41.8 19.8 42 24.8 39 28 C36 31.2 23 31.2 20 28 C17 24.8 17.2 19.8 20 17 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M20.6 15.6 L18.8 9.8 L23.8 13.4 Z" fill="#FFD3DF" />
          <path d="M38.4 15.6 L40.2 9.8 L35.2 13.4 Z" fill="#FFD3DF" />
          <!-- Wide-open startled O_O eyes -->
          <circle cx="24.8" cy="21" r="3" fill="#FFFFFF" stroke="#3A5372" stroke-width="1.6" />
          <circle cx="34.2" cy="21" r="3" fill="#FFFFFF" stroke="#3A5372" stroke-width="1.6" />
          <circle cx="25.1" cy="21" r="1.4" fill="#3A5372" />
          <circle cx="34.5" cy="21" r="1.4" fill="#3A5372" />
          <circle cx="24.1" cy="19.9" r="0.65" fill="#FFFFFF" />
          <circle cx="33.5" cy="19.9" r="0.65" fill="#FFFFFF" />
          <path d="M28.4 23.2 L30.6 23.2 L29.5 24.4 Z" fill="#F291AA" />
          <circle cx="29.5" cy="26.8" r="1.5" fill="#FFB8C9" stroke="#5A7DA6" stroke-width="1.25" />
          <path d="M13.5 21.5 L18.2 22 M13.5 24.5 L18.2 24.2" stroke="#7E9EC4" stroke-width="1.1" stroke-linecap="round" />
          <path d="M45.5 21.5 L40.8 22 M45.5 24.5 L40.8 24.2" stroke="#7E9EC4" stroke-width="1.1" stroke-linecap="round" />
        </g>
      </g>
    {:else if isScratching}
      <!-- Cat leaning head sideways & lifting hind leg up behind ear to scratch -->
      <g class="pet-body-group" style="transform-origin: 33px 47px;">
        <path d="M43 42 C49.5 41.5 52.5 36 50 31.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <path d="M22.5 45 C21.5 35 26.5 28.5 34.5 28.5 C42 28.5 45.5 35 44.5 45 C44.2 46.8 42.2 47.4 39.5 47.4 L26.5 47.4 C23.8 47.4 22.8 46.6 22.5 45 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="34.5" cy="40" rx="5.2" ry="4.5" fill="#E8F2FC" opacity="0.82" />
        <path d="M28 30.8 Q34.5 33.4 41 30.8" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <ellipse cx="30.5" cy="46.4" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="38.5" cy="46.4" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <g class="pet-scratch-head" style="transform-origin: 34px 29px;">
          <path d="M24 16.5 L21.5 8.8 L29.2 13 C32 12 35.2 12 38 13 L45.8 8.8 L43.2 16.5 C46 19.5 46 24.5 43 27.6 C40 30.6 27 30.6 24 27.6 C21 24.5 21.2 19.5 24 16.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M24.8 15.2 L23.8 11.4 L27.6 13.5 Z" fill="#FFD3DF" />
          <path d="M42.4 15.2 L43.4 11.4 L39.6 13.5 Z" fill="#FFD3DF" />
          <path d="M27.4 20.4 C28.6 18.6 30.4 18.6 31.6 20.4" stroke="#3A5372" stroke-width="1.75" stroke-linecap="round" />
          <path d="M35.8 19.8 C37 18 38.8 18 40 19.8" stroke="#3A5372" stroke-width="1.75" stroke-linecap="round" />
          <ellipse cx="26.2" cy="23.2" rx="2.3" ry="1.25" fill="#FFB8C9" opacity="0.9" />
          <ellipse cx="41" cy="22.6" rx="2.3" ry="1.25" fill="#FFB8C9" opacity="0.9" />
          <path d="M32.4 22 L34.6 22 L33.5 23.2 Z" fill="#F291AA" />
          <path d="M31 24.6 Q33.5 26.8 36 24.4" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
        </g>
        <!-- Raised left hind leg scratching behind ear -->
        <g class="pet-scratch-leg" style="transform-origin: 24px 41px;">
          <path d="M24 41 C16 40 12.5 34.5 14 27.5 C15 23.5 18.5 22 21.5 23.8 C23.8 25.2 23 29 20.5 30.8 C19 32 19.5 35.5 23.5 37.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="17.8" cy="25.5" r="1.4" fill="#FFB8C9" />
        </g>
        <g class="pet-scratch-ticks">
          <path d="M10.5 21.5 Q8.5 24.5 10.5 27.5" stroke="#5A7DA6" stroke-width="1.4" stroke-linecap="round" opacity="0.65" />
          <path d="M7.5 23 Q6 25.5 7.5 28" stroke="#5A7DA6" stroke-width="1.2" stroke-linecap="round" opacity="0.45" />
        </g>
      </g>
    {:else if isLickingPaw}
      <!-- Cat lifting front paw right to mouth, tilting head down, squinting, pink tongue licking then wiping cheek! -->
      <g class="pet-body-group" style="transform-origin: 30px 47px;">
        <path d="M18 43.5 C10.5 43.5 7.5 37 10.5 31.8 C12.5 28.5 16 30.8 14.6 34 C13.6 36.5 15.8 39.2 19.5 40" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <!-- Seated torso -->
        <path d="M18.5 44.5 C17.5 34 22.5 27.8 30.5 27.8 C38.5 27.8 43 34 42 44.5 C41.6 46.6 39.5 47.4 37 47.4 L23.5 47.4 C20.8 47.4 18.8 46.4 18.5 44.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="30.5" cy="39.5" rx="5.8" ry="5" fill="#E8F2FC" opacity="0.82" />
        <path d="M24 29.6 Q30.5 32.4 37 29.6" stroke="var(--accent, #6da7e8)" stroke-width="2.4" stroke-linecap="round" />
        <circle cx="30.5" cy="32.1" r="1.85" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.1" />
        <!-- Resting left paw on floor -->
        <ellipse cx="26.2" cy="46.2" rx="3.6" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <!-- Head tilted down toward raised paw, squinting eyes & pulsing pink tongue! -->
        <g class="cat-lick-head" style="transform-origin: 31px 28px;">
          <path d="M21 15.5 L18.6 7.8 L26.5 12 C29.5 11 32.5 11 35.5 12 L43.4 7.8 L41 15.5 C43.8 18.5 44 23.6 41 27 C37.8 30.2 24.2 30.2 21 27 C18 23.6 18.2 18.5 21 15.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M21.8 14.2 L20.8 10.4 L24.8 12.6 Z" fill="#FFD3DF" />
          <path d="M40.2 14.2 L41.2 10.4 L37.2 12.6 Z" fill="#FFD3DF" />
          <!-- Blissful squinted curved eyes -->
          <path d="M24.2 20 C25.4 18 27.6 18 28.8 20" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <path d="M33.2 20 C34.4 18 36.6 18 37.8 20" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22.8" cy="22.8" rx="2.5" ry="1.35" fill="#FFB8C9" opacity="0.92" />
          <ellipse cx="39.2" cy="22.8" rx="2.5" ry="1.35" fill="#FFB8C9" opacity="0.92" />
          <path d="M29.8 21.4 L32.2 21.4 L31 22.6 Z" fill="#F291AA" />
          <path d="M28.6 23.6 Q31 24.8 33.4 23.6" stroke="#5A7DA6" stroke-width="1.4" stroke-linecap="round" />
          <!-- Visible pink tongue licking the raised paw! -->
          <g class="cat-lick-tongue" style="transform-origin: 31.5px 24px;">
            <path d="M29.4 24.2 C29.8 28.4 33.4 29.2 35.2 26.2 C35.8 24.8 34.4 23.6 32.5 24 Z" fill="#FF6F9D" stroke="#5A7DA6" stroke-width="1.35" stroke-linejoin="round" />
          </g>
          <path d="M15 20.5 L19.6 21.3 M15 23.4 L19.6 23" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
          <path d="M47 20.5 L42.4 21.3 M47 23.4 L42.4 23" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
        </g>
        <!-- Raised round mitten paw held diagonally right next to mouth/tongue (phase 1 licks, phase 2 wipes across cheek!) -->
        <g class="cat-lick-paw" style="transform-origin: 41px 36px;">
          <path d="M40.5 36.5 C44 33.5 44.5 28.5 41.2 26.2 C38.5 24.5 35 26 35.2 29 C35.5 31.4 37.5 33.8 37.5 36.8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round" />
          <ellipse cx="38.2" cy="28.2" rx="1.75" ry="1.5" fill="#FF8EB0" />
          <circle cx="36.8" cy="26.5" r="0.65" fill="#FF8EB0" />
          <circle cx="38.6" cy="26" r="0.65" fill="#FF8EB0" />
          <circle cx="40.1" cy="27" r="0.65" fill="#FF8EB0" />
        </g>
      </g>
    {:else if isKneading}
      <!-- Cat kneading soft pastel cushion with TWO clearly alternating front paws & blissful squint -->
      <ellipse cx="31" cy="48.8" rx="22" ry="2.2" fill="var(--text-primary, #354a66)" opacity="0.1" />
      <!-- Soft pastel cushion being kneaded -->
      <g class="cat-knead-cushion" style="transform-origin: 31px 47px;">
        <path d="M13 45.5 Q31 40.5 49 45.5 C50.5 47.4 48.5 49 45.5 49 L16.5 49 C13.5 49 11.5 47.4 13 45.5 Z" fill="#FFE3EC" stroke="#D18BA3" stroke-width="1.6" stroke-linejoin="round" />
        <path d="M21 46.2 Q31 44.2 41 46.2" stroke="#F4B2C7" stroke-width="1.2" stroke-linecap="round" />
      </g>
      <g class="cat-knead-body" style="transform-origin: 31px 44px;">
        <path d="M17.5 41 C10.5 40 8 33.5 11.5 29 C13.5 26.5 16.5 29 15.2 32" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <path d="M18.5 42 C18 32 23 26.5 31 26.5 C39 26.5 43.5 32 43 42 C42.6 44 40.5 44.8 38 44.8 L23.5 44.8 C21 44.8 18.8 44 18.5 42 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="31" cy="37.5" rx="5.8" ry="4.6" fill="#E8F2FC" opacity="0.82" />
        <path d="M24.5 28.4 Q31 31 37.5 28.4" stroke="var(--accent, #6da7e8)" stroke-width="2.4" stroke-linecap="round" />
        <circle cx="31" cy="30.8" r="1.8" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.05" />
        <!-- Blissful squinting head + subtle purr marks -->
        <g class="cat-knead-head" style="transform-origin: 31px 26px;">
          <path d="M21 14.5 L18.5 7 L26.5 11 C29.5 10 32.5 10 35.5 11 L43.5 7 L41 14.5 C43.8 17.5 44 22.4 41 25.8 C37.8 29 24.2 29 21 25.8 C18 22.4 18.2 17.5 21 14.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M21.8 13.2 L20.8 9.6 L24.8 11.8 Z" fill="#FFD3DF" />
          <path d="M40.2 13.2 L41.2 9.6 L37.2 11.8 Z" fill="#FFD3DF" />
          <path d="M24 18.8 C25.2 16.8 27.4 16.8 28.6 18.8" stroke="#3A5372" stroke-width="1.85" stroke-linecap="round" />
          <path d="M33.4 18.8 C34.6 16.8 36.8 16.8 38 18.8" stroke="#3A5372" stroke-width="1.85" stroke-linecap="round" />
          <ellipse cx="22.5" cy="21.6" rx="2.8" ry="1.5" fill="#FF98B4" opacity="0.95" />
          <ellipse cx="39.5" cy="21.6" rx="2.8" ry="1.5" fill="#FF98B4" opacity="0.95" />
          <path d="M29.8 20.4 L32.2 20.4 L31 21.6 Z" fill="#F291AA" />
          <path d="M28.4 23 C29.4 24.2 30.4 23.8 31 22.6 C31.6 23.8 32.6 24.2 33.6 23" stroke="#5A7DA6" stroke-width="1.5" stroke-linecap="round" />
          <!-- Purr vibration marks -->
          <path d="M46 15 Q48.5 13.5 51 15" stroke="#FF8AA6" stroke-width="1.4" stroke-linecap="round" />
          <path d="M47 18.5 Q49 17.2 51.2 18.5" stroke="#FF8AA6" stroke-width="1.2" stroke-linecap="round" opacity="0.75" />
        </g>
        <!-- TWO prominent alternating kneading front paws pressing visibly into cushion! -->
        <g class="cat-knead-paw-l" style="transform-origin: 23px 38px;">
          <ellipse cx="23" cy="43.2" rx="4.9" ry="3.8" fill="#FFFFFF" stroke="#3A5372" stroke-width="2" />
          <ellipse cx="23" cy="43.8" rx="2.1" ry="1.5" fill="#FF8EB0" />
        </g>
        <g class="cat-knead-paw-r" style="transform-origin: 39px 38px;">
          <ellipse cx="39" cy="43.2" rx="4.9" ry="3.8" fill="#FFFFFF" stroke="#3A5372" stroke-width="2" />
          <ellipse cx="39" cy="43.8" rx="2.1" ry="1.5" fill="#FF8EB0" />
        </g>
      </g>
    {:else if isLoafing}
      <!-- Cat Loaf ("猫吐司"): ALL paws completely tucked under, unmistakable low rounded bread-loaf silhouette! -->
      <ellipse cx="30.5" cy="48.6" rx="23.5" ry="2.4" fill="var(--text-primary, #354a66)" opacity="0.13" />
      <g class="cat-loaf-body" style="transform-origin: 30.5px 47px;">
        <!-- Tail wrapped tight & flush against left flank -->
        <path d="M12 45.5 C6.5 45.2 6.2 37.5 11.2 35.8 C13.5 35 15 37.2 13.8 39.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <!-- Wide, smooth dome bread-loaf body — ZERO external legs or paws sticking out! -->
        <path d="M10.5 44 C10 29.5 18.5 23.5 31 23.5 C43.5 23.5 51.5 29.5 51 44 C50.6 46.8 47.2 47.6 43 47.6 L18 47.6 C13.8 47.6 10.9 46.8 10.5 44 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <!-- Soft blue loaf shadow contour on back -->
        <path d="M14.5 34.5 C19 28 28 26.5 37 28" stroke="#E2EEFA" stroke-width="3.2" stroke-linecap="round" />
        <!-- Tucked-underneath folded front paw crease lines (clearly showing paws tucked in!) -->
        <path d="M24.5 47.2 C25 43.2 29.8 43 31 46.2 C32.2 43 37 43.2 37.5 47.2" fill="#F2F8FE" stroke="#5A7DA6" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" />
        <!-- Collar settled into loaf chest -->
        <path d="M24.5 32.8 Q31 35.4 37.5 32.8" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <circle cx="31" cy="35.1" r="1.75" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.05" />
        <!-- Head nestled low and cozy right into the loaf shoulders -->
        <g class="cat-loaf-head" style="transform-origin: 31px 32px;">
          <path d="M21 20.5 L18.6 13 L26.5 17 C29.5 16 32.5 16 35.5 17 L43.4 13 L41 20.5 C43.6 23.2 43.8 28 40.8 31.2 C37.6 34.2 24.4 34.2 21.2 31.2 C18.2 28 18.4 23.2 21 20.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M21.8 19.2 L20.8 15.6 L24.8 17.6 Z" fill="#FFD3DF" />
          <path d="M40.2 19.2 L41.2 15.6 L37.2 17.6 Z" fill="#FFD3DF" />
          <!-- Serene half-lidded cozy eyes -->
          <path d="M24.2 24.8 Q26.6 26.2 29 24.8" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <path d="M33 24.8 Q35.4 26.2 37.8 24.8" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22.8" cy="27.4" rx="2.5" ry="1.3" fill="#FFB8C9" opacity="0.88" />
          <ellipse cx="39.2" cy="27.4" rx="2.5" ry="1.3" fill="#FFB8C9" opacity="0.88" />
          <path d="M29.8 26.2 L32.2 26.2 L31 27.4 Z" fill="#F291AA" />
          <path d="M28.8 28.8 C29.6 29.6 30.4 29.4 31 28.4 C31.6 29.4 32.4 29.6 33.2 28.8" stroke="#5A7DA6" stroke-width="1.4" stroke-linecap="round" />
          <path d="M15.2 25.5 L19.6 26.2 M15.2 28.4 L19.6 28" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
          <path d="M46.8 25.5 L42.4 26.2 M46.8 28.4 L42.4 28" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
        </g>
      </g>
    {:else if isStretching}
      <!-- Cat yoga play-bow stretch: front LOW, straight front legs extended flat, rump HIGH, tail raised tall, wide yawn! -->
      <ellipse cx="32" cy="48.8" rx="24" ry="2.2" fill="var(--text-primary, #354a66)" opacity="0.11" />
      <g class="cat-stretch-group" style="transform-origin: 18px 46px;">
        <!-- Tail raised high in an elegant vertical S-curve -->
        <g class="cat-stretch-tail" style="transform-origin: 14px 23px;">
          <path d="M14.5 23.5 C12 16 16.5 11.5 13 6.5 C11.5 4.8 9 6 10 8.5" fill="none" stroke="#5A7DA6" stroke-width="2.6" stroke-linecap="round" />
        </g>
        <!-- Back hind leg -->
        <rect x="12" y="32" width="4.8" height="15" rx="2.4" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.85" />
        <!-- Near hind leg planted straight under raised rump -->
        <rect x="17" y="32" width="5.2" height="15.2" rx="2.6" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.95" />
        <!-- Far front leg stretched STRAIGHT forward along floor -->
        <rect x="38" y="42.4" width="17.5" height="4.4" rx="2.2" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
        <!-- Swooping cat-bow spine: high rounded rump on left -> deeply dipped chest on right! -->
        <path d="M12 29 C11.5 21 19 19.5 24.5 24 C29.5 28.5 33 35.5 39 38.5 C42.5 40 43 44.5 39 45.5 L29.5 43.8 C25 42.5 22 36.5 17 35.5 C13.5 34.8 12.2 32.5 12 29 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <path d="M31.5 32.5 Q35.2 36.8 33.8 43.2" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <!-- Near front leg stretched STRAIGHT forward flat along ground -->
        <rect x="35.5" y="43.2" width="19" height="4.4" rx="2.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.95" />
        <!-- Head dipped low near outstretched front paws, squinting tight & WIDE OPEN YAWNING! -->
        <g class="cat-stretch-head" style="transform-origin: 41px 38px;">
          <path d="M34 29.5 L32.2 22.8 L39 26.8 C41.6 26 44.4 26 47 26.8 L53 22.8 L51.2 29.5 C53.6 32.2 53.6 37 50.8 40 C48 42.8 37.2 42.8 34.4 40 C31.6 37 31.6 32.2 34 29.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M34.8 28.4 L34 25.2 L37.4 27.2 Z" fill="#FFD3DF" />
          <path d="M50.4 28.4 L51.2 25.2 L47.8 27.2 Z" fill="#FFD3DF" />
          <!-- Tight squinting "> <" stretching eyes -->
          <path d="M36.8 32.6 L39.8 34 L36.8 35.4" stroke="#3A5372" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" />
          <path d="M48.4 32.6 L45.4 34 L48.4 35.4" stroke="#3A5372" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" />
          <ellipse cx="35.8" cy="36.8" rx="2.1" ry="1.1" fill="#FFB8C9" opacity="0.88" />
          <ellipse cx="49.4" cy="36.8" rx="2.1" ry="1.1" fill="#FFB8C9" opacity="0.88" />
          <!-- Wide-open pink yawn mouth! -->
          <g class="cat-stretch-yawn" style="transform-origin: 42.6px 38.2px;">
            <ellipse cx="42.6" cy="38.2" rx="3.1" ry="3.3" fill="#FF8AA6" stroke="#5A7DA6" stroke-width="1.45" />
            <path d="M40.6 39.8 Q42.6 38.2 44.6 39.8" stroke="#FFFFFF" stroke-width="1" stroke-linecap="round" opacity="0.65" />
          </g>
        </g>
      </g>
    {:else if isPouncing}
      <!-- Multi-stage Cat Pounce: crouch & butt-wiggle -> forward spring leap -> paws slam land (strictly inside 0..60 x 0..52!) -->
      <ellipse class="cat-pounce-shadow" style="transform-origin: 22px 48.8px;" cx="22" cy="48.8" rx="15" ry="2.2" fill="var(--text-primary, #354a66)" opacity="0.12" />
      <g class="cat-pounce-group" style="transform-origin: 21px 42px;">
        <g class="cat-pounce-streaks">
          <path d="M2 26 L9 28 M1.5 32 L8.5 33" stroke="#7E9EC4" stroke-width="1.4" stroke-linecap="round" />
        </g>
        <g class="cat-pounce-tail" style="transform-origin: 9.5px 35px;">
          <path d="M10 35.5 C4.5 35 3 29.5 6 26.5 C8 25 10 27.2 8.8 29.8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <ellipse cx="12.5" cy="43.5" rx="4.6" ry="3.2" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="16" cy="44.2" rx="4.5" ry="3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" />
        <path d="M9 36.5 C9 29.5 16 27.5 23 30.5 L31.5 33.8 C35.5 35.2 35.5 41.5 31.5 43 L17 43 C11.5 43 9 40.5 9 36.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <path d="M26.5 32 Q30 36.2 29 42" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <g class="cat-pounce-paws" style="transform-origin: 32px 40px;">
          <ellipse cx="37.5" cy="42.5" rx="5" ry="2.7" transform="rotate(-12 37.5 42.5)" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
          <ellipse cx="39.5" cy="44" rx="5.2" ry="2.8" transform="rotate(6 39.5 44)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.95" />
        </g>
        <g class="pet-head">
          <path d="M26.5 23.5 L24.5 16.8 L31.2 20.6 C33.8 19.8 36.8 19.8 39.4 20.6 L45.5 16.8 L43.6 23.5 C46.2 26.2 46.2 31 43.4 33.8 C40.6 36.6 29.8 36.6 27 33.8 C24.2 31 24.2 26.2 26.5 23.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M27.2 22.4 L26.4 19.2 L29.8 21.2 Z" fill="#FFD3DF" />
          <path d="M42.8 22.4 L43.6 19.2 L40.2 21.2 Z" fill="#FFD3DF" />
          <circle cx="31.8" cy="27.4" r="2.4" fill="#3A5372" />
          <circle cx="39.6" cy="27.4" r="2.4" fill="#3A5372" />
          <circle cx="31.1" cy="26.5" r="0.85" fill="#FFFFFF" />
          <circle cx="38.9" cy="26.5" r="0.85" fill="#FFFFFF" />
          <ellipse cx="29.2" cy="30.4" rx="2" ry="1.1" fill="#FFB8C9" opacity="0.85" />
          <ellipse cx="42" cy="30.4" rx="2" ry="1.1" fill="#FFB8C9" opacity="0.85" />
          <path d="M34.6 29.2 L36.8 29.2 L35.7 30.4 Z" fill="#F291AA" />
          <path d="M33.6 31.8 Q35.7 33 37.8 31.8" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
        </g>
      </g>
      <g class="cat-pounce-impact">
        <path d="M51 39 L52.2 41.8 L55 43 L52.2 44.2 L51 47 L49.8 44.2 L47 43 L49.8 41.8 Z" fill="#FFC857" />
      </g>
    {:else if isPushBall}
      <!-- Mischievous cat extending front paw to push/swat a bright coral yarn ball rolling right (strictly inside 0..60)! -->
      <ellipse cx="20" cy="48.6" rx="14" ry="2.2" fill="var(--text-primary, #354a66)" opacity="0.12" />
      <g class="pet-body-group" style="transform-origin: 20px 46px;">
        <path d="M9.5 42 C4 41.5 2.5 35.5 5.5 31.5 C7.5 29 10 31.2 8.8 34" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <path d="M10 44 C9.3 34.5 13.7 28.5 21 28.5 C28.3 28.5 32.3 34.5 31.5 44 C31.2 46.2 29.3 47 27 47 L14.5 47 C12 47 10.3 46 10 44 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="21" cy="39.5" rx="5" ry="4.5" fill="#E8F2FC" opacity="0.8" />
        <path d="M15 30.2 Q21 32.8 27 30.2" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <circle cx="21" cy="32.5" r="1.7" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1" />
        <ellipse cx="17" cy="46" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <g class="cat-push-head" style="transform-origin: 21.5px 28px;">
          <path d="M12.5 16 L10.3 8.5 L17.5 12.6 C20.3 11.6 23.3 11.6 26.1 12.6 L33.3 8.5 L31.1 16 C33.7 18.8 33.9 23.6 31 26.8 C28 30 15.5 30 12.5 26.8 C9.7 23.6 9.9 18.8 12.5 16 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M13.3 14.8 L12.3 11.2 L16.1 13.2 Z" fill="#FFD3DF" />
          <path d="M30.3 14.8 L31.3 11.2 L27.5 13.2 Z" fill="#FFD3DF" />
          <circle cx="19" cy="20.5" r="1.85" fill="#3A5372" />
          <circle cx="26.7" cy="20.5" r="1.85" fill="#3A5372" />
          <circle cx="19.5" cy="20" r="0.6" fill="#FFFFFF" />
          <circle cx="27.2" cy="20" r="0.6" fill="#FFFFFF" />
          <path d="M16.7 17.8 L20.7 18.8 M28.7 17.8 L24.7 18.8" stroke="#5A7DA6" stroke-width="1.25" stroke-linecap="round" />
          <ellipse cx="14.9" cy="23.2" rx="2.1" ry="1.15" fill="#FFB8C9" opacity="0.88" />
          <ellipse cx="29.1" cy="23.2" rx="2.1" ry="1.15" fill="#FFB8C9" opacity="0.88" />
          <path d="M21.3 22 L23.5 22 L22.4 23.1 Z" fill="#F291AA" />
          <path d="M20.3 24.6 Q22.7 26 25.3 24.2" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
        </g>
        <g class="cat-push-paw" style="transform-origin: 27.5px 39px;">
          <path d="M27 39 C32 38 36.8 38.5 38.8 40.5 C39.8 42 38.5 44.5 35.8 44.2 L28 43.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="36.8" cy="41.4" r="1.15" fill="#FFB8C9" />
        </g>
      </g>
      <!-- Bright coral yarn ball rolling cleanly inside x <= 57 -->
      <g class="cat-push-ball" style="transform-origin: 41px 42.5px;">
        <circle cx="41" cy="42.5" r="5.2" fill="#FF7A90" stroke="#5A7DA6" stroke-width="1.65" />
        <path d="M37 40.3 Q41 38.7 45 41.2" stroke="#FFFFFF" stroke-width="1.2" stroke-linecap="round" />
        <path d="M36.8 43.7 Q41 42.2 45 44.6" stroke="#FFFFFF" stroke-width="1.15" stroke-linecap="round" />
        <path d="M39.2 37.8 Q42 42.4 39 47.2" stroke="#FFFFFF" stroke-width="1.1" stroke-linecap="round" opacity="0.85" />
      </g>
      <g class="cat-push-motion">
        <path d="M36 35.5 L40.5 35.5 M37.5 33 L41.5 33" stroke="#FF7A90" stroke-width="1.35" stroke-linecap="round" />
      </g>
    {:else if isBatEdge}
      <!-- Playful cat tapping/batting a folded cream sticky-note edge on the right -->
      <g class="pet-body-group" style="transform-origin: 22px 46px;">
        <!-- Mini sticky note prop on right edge -->
        <g class="cat-bat-note" style="transform-origin: 55px 46px;">
          <path d="M45.5 28 L57.5 28 L57.5 42.5 L53 47 L45.5 47 Z" fill="#FFF3BF" stroke="#BA9242" stroke-width="1.5" stroke-linejoin="round" />
          <path d="M53 47 L53 42.5 L57.5 42.5 Z" fill="#EBD594" stroke="#BA9242" stroke-width="1.2" stroke-linejoin="round" />
          <path d="M48 33 L54.5 33 M48 37 L53.5 37" stroke="#BA9242" stroke-width="1.2" stroke-linecap="round" opacity="0.65" />
        </g>
        <path d="M11 41.5 C5 40.5 3.5 34.5 6.8 30.5 C8.8 28 11.5 30.5 10.2 33.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <rect x="11.5" y="27" width="23" height="13" rx="6.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <rect x="13" y="36.5" width="4.8" height="10.5" rx="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <rect x="27" y="36.5" width="4.8" height="10.5" rx="2.4" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
        <path d="M26.5 28 Q31 31.2 33 35.8" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <!-- Extended paw tapping the sticky note edge! -->
        <g class="cat-bat-paw" style="transform-origin: 33px 33px;">
          <path d="M33 33.5 C38 31.5 43.5 31 46 32.8 C47.5 34.2 46.5 37 43.5 37 L33.5 37.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" stroke-linecap="round" />
          <circle cx="44.2" cy="34.2" r="1.1" fill="#FFB8C9" />
        </g>
        <g class="pet-head">
          <path d="M24 14.5 L22.2 7.8 L28.8 11.8 C31.4 11 34.4 11 37 11.8 L43.2 7.8 L41.4 14.5 C44 17.4 44 22.2 41 25.4 C38 28.4 27.4 28.4 24.4 25.4 C21.4 22.2 21.4 17.4 24 14.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M24.8 13.4 L24 10 L27.6 12 Z" fill="#FFD3DF" />
          <path d="M40.6 13.4 L41.4 10 L37.8 12 Z" fill="#FFD3DF" />
          <circle cx="29.8" cy="19" r="1.8" fill="#3A5372" />
          <circle cx="37.4" cy="19" r="1.8" fill="#3A5372" />
          <circle cx="30.3" cy="18.4" r="0.58" fill="#FFFFFF" />
          <circle cx="37.9" cy="18.4" r="0.58" fill="#FFFFFF" />
          <ellipse cx="26.8" cy="21.6" rx="2" ry="1.1" fill="#FFB8C9" opacity="0.88" />
          <ellipse cx="39.8" cy="21.6" rx="2" ry="1.1" fill="#FFB8C9" opacity="0.88" />
          <path d="M32.6 20.4 L34.8 20.4 L33.7 21.5 Z" fill="#F291AA" />
          <path d="M31.6 23 Q34 24.2 36.2 22.8" stroke="#5A7DA6" stroke-width="1.4" stroke-linecap="round" />
        </g>
      </g>
    {:else if isSnubbing}
      <!-- Tsundere Cat Snub: haughtily turned away head, firmly closed aloof eyes, sharp tail flick, tiny hmph puff! -->
      <g class="pet-body-group" style="transform-origin: 31px 47px;">
        <!-- Sharp flicking tail -->
        <g class="cat-snub-tail" style="transform-origin: 19px 41px;">
          <path d="M19 42.5 C10 42 6.5 34.5 10.5 29 C12.8 26 16.2 28.8 14.5 32.2 C13.5 34.5 15.5 38 19.8 39" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2.1" stroke-linecap="round" />
        </g>
        <!-- Tall prim seated body -->
        <path d="M19.5 44.5 C18.5 34 23 27.5 31 27.5 C39 27.5 43 34 42 44.5 C41.6 46.6 39.5 47.4 37 47.4 L24 47.4 C21.5 47.4 19.8 46.4 19.5 44.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="31" cy="39.5" rx="5.5" ry="5" fill="#E8F2FC" opacity="0.8" />
        <path d="M24.5 29.4 Q31 32 37.5 29.4" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <circle cx="31" cy="31.8" r="1.8" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.05" />
        <ellipse cx="27.5" cy="46.2" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="34.5" cy="46.2" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <!-- Haughty head turned sharply away with upturned chin & firmly shut aloof eyes! -->
        <g class="cat-snub-head" style="transform-origin: 31px 27px;">
          <path d="M18.5 15.5 L16.2 7.8 L24 11.8 C27 10.8 30.2 10.8 33.2 11.8 L40.8 7.8 L38.5 15.5 C41.2 18.4 41.2 23.4 38.2 26.6 C35.2 29.8 21.8 29.8 18.8 26.6 C15.8 23.4 16 18.4 18.5 15.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M19.2 14.2 L18.2 10.4 L22.2 12.6 Z" fill="#FFD3DF" />
          <path d="M37.8 14.2 L38.8 10.4 L34.8 12.6 Z" fill="#FFD3DF" />
          <!-- Shifted-left aloof closed eyes (showing head turned sharply left away from viewer!) -->
          <path d="M19.8 19.6 L24.6 18.6" stroke="#3A5372" stroke-width="1.85" stroke-linecap="round" />
          <path d="M27.8 18.6 L32.6 19.6" stroke="#3A5372" stroke-width="1.85" stroke-linecap="round" />
          <ellipse cx="20.2" cy="22.4" rx="2.1" ry="1.15" fill="#FFB8C9" opacity="0.85" />
          <ellipse cx="32.6" cy="22.4" rx="2.1" ry="1.15" fill="#FFB8C9" opacity="0.85" />
          <path d="M24.2 20.8 L26.4 20.8 L25.3 21.9 Z" fill="#F291AA" />
          <!-- Flat haughty "hmph" mouth -->
          <path d="M23.2 24.4 Q25.3 23.4 27.6 24.6" stroke="#5A7DA6" stroke-width="1.5" stroke-linecap="round" />
          <!-- Crisp tsundere "哼" puff cloud at upper-right -->
          <g class="cat-snub-puff">
            <path d="M44 13 C46 11 49.5 11.5 50 14 C52.2 14.5 52.2 17.8 49.5 18 C47.5 19.2 44.5 18.2 44 16.4 Z" fill="#FFE6EE" stroke="#F291AA" stroke-width="1.35" stroke-linejoin="round" />
          </g>
        </g>
      </g>
    {:else if pose === 'sleep'}
      <g class="pet-body-group" style="transform-origin: 30px 46px;">
        <path
          d="M11 43 C11 32 19 27 31 28 C42 29 49 34 49 42.5 C49 45.5 46.5 46.8 43 46.8 L16.5 46.8 C12.8 46.8 11 45.5 11 43 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M16 44 C10 43 8 37.5 12 34.5 C15 32.2 18 35.5 16.2 38" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <path
          d="M32 30.5 L30.5 23 L37.2 27 C40.2 26 44.8 26 47.5 27.4 L53.5 23.5 L52 31.2 C54.5 34.2 54.5 39.5 51.5 42.8 C48 46.2 35.5 46.2 32 42.8 C29 39.5 29.5 33.8 32 30.5 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M32.6 29 L32 25.5 L35.6 27.6 Z" fill="#FFD3DF" />
        <path d="M51 29.5 L51.8 26 L48.4 28 Z" fill="#FFD3DF" />
        <path d="M36.5 36.2 C37.8 37.9 40 37.9 41.2 36.2" stroke="#3A5372" stroke-width="1.65" stroke-linecap="round" />
        <path d="M44.5 36.2 C45.8 37.9 48 37.9 49.2 36.2" stroke="#3A5372" stroke-width="1.65" stroke-linecap="round" />
        <ellipse cx="35.6" cy="39.2" rx="2.3" ry="1.2" fill="#FFB8C9" opacity="0.85" />
        <ellipse cx="49.8" cy="39.2" rx="2.3" ry="1.2" fill="#FFB8C9" opacity="0.85" />
        <path d="M41.8 38.2 L44.2 38.2 L43 39.5 Z" fill="#F291AA" />
      </g>
    {:else if pose === 'dangle'}
      <!-- Lifted kitten dangling playfully with kicking paws -->
      <g class="pet-body-group" style="transform-origin: 30px 9px;">
        <g class="pet-tail" style="transform-origin: 22px 37px;">
          <path d="M22 37 C14 39 11 33 14.5 29.5 C16.5 27.5 18.8 30 17.5 32.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.95" stroke-linecap="round" />
        </g>
        <rect x="22" y="23" width="16" height="19.5" rx="8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="30" cy="34" rx="4.6" ry="5.5" fill="#E8F2FC" opacity="0.82" />
        <path d="M24 25.2 Q30 28 36 25.2" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <g class="pet-dangle-paw-a" style="transform-origin: 25.5px 41px;">
          <ellipse cx="25" cy="45.5" rx="3" ry="4.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 34.5px 41px;">
          <ellipse cx="35" cy="45.5" rx="3" ry="4.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 21.5px 29px;">
          <ellipse cx="19" cy="32.5" rx="2.8" ry="4" transform="rotate(24 19 32.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-a" style="transform-origin: 38.5px 29px;">
          <ellipse cx="41" cy="32.5" rx="2.8" ry="4" transform="rotate(-24 41 32.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-head">
          <path
            d="M21 12.2 L18.5 5 L25.8 9.2 C28.5 8.2 31.5 8.2 34.2 9.2 L41.5 5 L39 12.2 C41.8 15 41.8 20 39 23.2 C36 26.4 24 26.4 21 23.2 C18.2 20 18.2 15 21 12.2 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M21.6 11 L20.6 7.4 L24.4 9.6 Z" fill="#FFD3DF" />
          <path d="M38.4 11 L39.4 7.4 L35.6 9.6 Z" fill="#FFD3DF" />
          <circle cx="25.5" cy="16.2" r="2.35" fill="#3A5372" />
          <circle cx="34.5" cy="16.2" r="2.35" fill="#3A5372" />
          <circle cx="24.8" cy="15.4" r="0.9" fill="#FFFFFF" />
          <circle cx="33.8" cy="15.4" r="0.9" fill="#FFFFFF" />
          <ellipse cx="22.2" cy="19.2" rx="2.2" ry="1.15" fill="#FFB8C9" opacity="0.88" />
          <ellipse cx="37.8" cy="19.2" rx="2.2" ry="1.15" fill="#FFB8C9" opacity="0.88" />
          <path d="M28.8 18 L31.2 18 L30 19.2 Z" fill="#F291AA" />
          <circle cx="30" cy="21.4" r="1.4" fill="#FFB8C9" stroke="#5A7DA6" stroke-width="1.25" />
        </g>
      </g>
    {:else if pose === 'climb' || anim === 'climb' || anim === 'mantle'}
      <!-- Flush-against-wall Shimeji climbing cat: body turned sideways gripping right wall edge (x=57.5) -->
      <g class="pet-body-group" style="transform-origin: 54px 26px;">
        <!-- Tail curved gracefully out to left for balance -->
        <g class="pet-tail" style="transform-origin: 36px 39px;">
          <path d="M36 39 C26.5 41 23 34 27 29.5 C29.5 27 32.8 30 31 33.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <!-- Far hind paw alternating flush against right wall edge x=57.5 -->
        <g class="pet-climb-paw-a" style="transform-origin: 51px 37px;">
          <path d="M47 35.5 C51.5 35.2 56 36 58 38 C58.6 39.6 56.2 41.2 52.5 40.8 L46.5 40" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="56" cy="38.5" r="0.95" fill="#FFB8C9" />
        </g>
        <!-- Lower hind paw firmly gripping right wall edge x=57.5 -->
        <g class="pet-climb-paw-b" style="transform-origin: 51px 42px;">
          <path d="M46 40 C51 40 56 41 58 43.2 C58.6 45 56 46.8 52 46.2 L45.5 45" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="56" cy="43.8" r="1.05" fill="#FFB8C9" />
        </g>
        <!-- Upper front paw reaching high & gripping right wall edge x=57.5 -->
        <g class="pet-climb-paw-a" style="transform-origin: 51px 22px;">
          <path d="M47 22.5 C51.5 18.5 55.5 15 58 16.2 C59 17.8 57.5 21 54 23.2 L48.5 25.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="56.4" cy="18.2" r="1.05" fill="#FFB8C9" />
        </g>
        <!-- Vertical clinging torso pressed flush against right wall -->
        <path d="M36 27 C35.5 22 39.5 19.5 45.5 20.5 C51.8 21.5 54 25.5 54 33 C54 40 51 44.5 45 44.8 C39 45 36 41 36 35 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <ellipse cx="42" cy="33" rx="3.4" ry="5.5" fill="#E8F2FC" opacity="0.86" />
        <path d="M39 23.8 Q46 26.5 53 24" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <!-- Second front paw gripping wall firmly at mid-chest height -->
        <g class="pet-climb-paw-b" style="transform-origin: 50px 30px;">
          <path d="M46 29.5 C51 28.5 56 28.2 58 29.8 C58.6 31.6 56.5 33.8 52.5 33.8 L46.5 33.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
          <circle cx="56.2" cy="31" r="1.05" fill="#FFB8C9" />
        </g>
        <!-- Cat head in 3/4 profile facing RIGHT & UP along the wall -->
        <g class="pet-head">
          <path d="M38 11.5 L36.2 5 L42.8 8.8 C45.4 8 48.2 8 50.6 8.8 L56 5 L54.4 11.5 C56.6 14.2 56.6 18.8 54 21.6 C51.2 24.4 41.2 24.4 38.4 21.6 C35.8 18.8 35.8 14.2 38 11.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <path d="M38.8 10.4 L38 7.4 L41.2 9.2 Z" fill="#FFD3DF" />
          <path d="M53.6 10.4 L54.4 7.4 L51.2 9.2 Z" fill="#FFD3DF" />
          <circle cx="45.8" cy="14.5" r="1.8" fill="#3A5372" />
          <circle cx="52" cy="14.5" r="1.75" fill="#3A5372" />
          <circle cx="45.3" cy="13.8" r="0.6" fill="#FFFFFF" />
          <circle cx="51.5" cy="13.8" r="0.58" fill="#FFFFFF" />
          <ellipse cx="43.5" cy="17.5" rx="1.9" ry="1.05" fill="#FFB8C9" opacity="0.88" />
          <path d="M49.5 16.5 L51.7 16.5 L50.6 17.6 Z" fill="#F291AA" />
        </g>
      </g>
    {:else if pose === 'fall'}
      <!-- Airborne falling kitten with flailing paws -->
      <g class="pet-body-group" style="transform-origin: 30px 26px;">
        <path d="M11 8 L11 14 M49 7 L49 13" stroke="var(--text-muted, #868a94)" stroke-width="1.4" stroke-linecap="round" opacity="0.55" />
        <g class="pet-tail" style="transform-origin: 17px 31px;">
          <path d="M17 31 C10 26 9 18 14 16.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <g class="pet-flail-a" style="transform-origin: 21px 38px;">
          <ellipse cx="17.5" cy="41.5" rx="3.1" ry="4.3" transform="rotate(34 17.5 41.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-flail-b" style="transform-origin: 39px 38px;">
          <ellipse cx="42.5" cy="41.5" rx="3.1" ry="4.3" transform="rotate(-34 42.5 41.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <ellipse cx="30" cy="33" rx="10.8" ry="8.6" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <path d="M23.5 26.5 Q30 29.2 36.5 26.5" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <g class="pet-flail-b" style="transform-origin: 20px 29px;">
          <ellipse cx="15.5" cy="27" rx="3" ry="4.2" transform="rotate(-55 15.5 27)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-flail-a" style="transform-origin: 40px 29px;">
          <ellipse cx="44.5" cy="27" rx="3" ry="4.2" transform="rotate(55 44.5 27)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-head">
          <path
            d="M20.5 13 L17.5 5.6 L25.5 9.8 C28.5 8.8 31.5 8.8 34.5 9.8 L42.5 5.6 L39.5 13 C42.4 16 42.4 21 39.5 24.2 C36.5 27.4 23.5 27.4 20.5 24.2 C17.6 21 17.6 16 20.5 13 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M21 11.8 L19.8 8 L24 10.4 Z" fill="#FFD3DF" />
          <path d="M39 11.8 L40.2 8 L36 10.4 Z" fill="#FFD3DF" />
          <circle cx="25.5" cy="17.2" r="2.2" fill="#3A5372" />
          <circle cx="34.5" cy="17.2" r="2.2" fill="#3A5372" />
          <circle cx="24.8" cy="16.4" r="0.85" fill="#FFFFFF" />
          <circle cx="33.8" cy="16.4" r="0.85" fill="#FFFFFF" />
          <path d="M28.8 19 L31.2 19 L30 20.2 Z" fill="#F291AA" />
          <ellipse cx="30" cy="22.8" rx="1.8" ry="2.1" fill="#FFB8C9" stroke="#5A7DA6" stroke-width="1.3" />
        </g>
      </g>
    {:else if pose === 'petted'}
      <!-- Blissful stroked kitten -->
      <g class="pet-body-group" style="transform-origin: 31px 46px;">
        <g class="pet-tail" style="transform-origin: 18px 42px;">
          <path d="M19 43 C11 43 7.5 36.5 10.5 31 C12.5 27.5 16.2 29.8 14.8 33.2 C13.8 35.8 16 38.8 20 39.6" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <path
          d="M18.5 44.5 C17.5 35 22.8 28.8 31 28.8 C39.2 28.8 44 35 43 44.5 C42.8 46.4 40.5 47 38 47 L23.5 47 C20.8 47 18.8 46.2 18.5 44.5 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <ellipse cx="31" cy="39.5" rx="6.2" ry="5" fill="#E8F2FC" opacity="0.82" />
        <path d="M24.5 30.2 Q31 33 37.5 30.2" stroke="var(--accent, #6da7e8)" stroke-width="2.4" stroke-linecap="round" />
        <circle cx="31" cy="32.6" r="1.85" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.1" />
        <ellipse cx="27.8" cy="45.8" rx="3.5" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="34.6" cy="45.8" rx="3.5" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <g class="pet-head" style="transform-origin: 31px 28px;">
          <path
            d="M20.6 17 L18 9.2 L26.2 13.4 C29.2 12.4 32.8 12.4 35.8 13.4 L44 9.2 L41.4 17 C44.2 19.8 44.4 24.5 41.2 27.8 C37.8 31 24.2 31 20.8 27.8 C17.6 24.5 17.8 19.8 20.6 17 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M21.4 15.6 L20.4 11.8 L24.6 14 Z" fill="#FFD3DF" />
          <path d="M40.6 15.6 L41.6 11.8 L37.4 14 Z" fill="#FFD3DF" />
          <path d="M24.2 20.5 C25.4 18.4 27.8 18.4 29 20.5" stroke="#3A5372" stroke-width="1.85" stroke-linecap="round" />
          <path d="M33 20.5 C34.2 18.4 36.6 18.4 37.8 20.5" stroke="#3A5372" stroke-width="1.85" stroke-linecap="round" />
          <ellipse cx="22.4" cy="23.2" rx="3" ry="1.65" fill="#FF98B4" opacity="0.95" />
          <ellipse cx="39.6" cy="23.2" rx="3" ry="1.65" fill="#FF98B4" opacity="0.95" />
          <path d="M29.8 22.1 L32.2 22.1 L31 23.4 Z" fill="#F291AA" />
          <path d="M28 24.8 C29.2 26 30.3 25.5 31 24.3 C31.7 25.5 32.8 26 34 24.8" stroke="#5A7DA6" stroke-width="1.55" stroke-linecap="round" />
          <path d="M14.8 21.2 L19.6 22 M14.8 24.2 L19.6 23.8" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
          <path d="M47.2 21.2 L42.4 22 M47.2 24.2 L42.4 23.8" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'sit'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 30px;' : 'transform-origin: 31px 46px;'}>
        <g class="pet-tail" style="transform-origin: 18px 42px;">
          <path
            d="M19 43 C11 43 7.5 36.5 10.5 31 C12.5 27.5 16.2 29.8 14.8 33.2 C13.8 35.8 16 38.8 20 39.6"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <path
          d="M19 44 C18 33.5 23 27 31 27 C39 27 43.5 33.5 42.5 44 C42.2 46.2 40 47 37.5 47 L24 47 C21.2 47 19.3 46 19 44 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <ellipse cx="31" cy="39" rx="6" ry="5.5" fill="#E8F2FC" opacity="0.8" />
        <path d="M24.5 28.8 Q31 31.6 37.5 28.8" stroke="var(--accent, #6da7e8)" stroke-width="2.4" stroke-linecap="round" />
        <circle cx="31" cy="31.3" r="1.9" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.1" />
        {#if isTyping}
          <g class="pet-type-paw-l" style="transform-origin: 25px 41px;">
            <ellipse cx="24.5" cy="43.5" rx="3.8" ry="2.8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
          <g class="pet-type-paw-r" style="transform-origin: 37px 41px;">
            <ellipse cx="37.8" cy="43.5" rx="3.8" ry="2.8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
        {:else if isWaving}
          <ellipse cx="27.8" cy="45.8" rx="3.4" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          <g class="pet-wave-paw" style="transform-origin: 40px 36px;">
            <ellipse cx="44.8" cy="30.5" rx="3.1" ry="4.2" transform="rotate(34 44.8 30.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
            <circle cx="45.4" cy="29.4" r="1.05" fill="#FFB8C9" />
          </g>
        {:else}
          <ellipse cx="27.8" cy="45.8" rx="3.4" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          <g class="pet-tap-paw" style="transform-origin: 34.6px 46px;">
            <ellipse cx="34.6" cy="45.8" rx="3.4" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
        {/if}
        <g class="pet-head" style="transform-origin: 31px 27px;">
          <path
            d="M21 15 L18.5 7 L26.5 11.4 C29.5 10.4 32.5 10.4 35.5 11.4 L43.5 7 L41 15 C43.8 18 44 23.2 41 26.8 C37.8 30.2 24.2 30.2 21 26.8 C18 23.2 18.2 18 21 15 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <g class="pet-ear-l" style="transform-origin: 22px 13px;">
            <path d="M21.8 13.6 L20.8 9.6 L25 12 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 40px 13px;">
            <path d="M40.2 13.6 L41.2 9.6 L37 12 Z" fill="#FFD3DF" />
          </g>
          {#if isYawning}
            <path d="M24.8 18.5 C26 17.2 27.6 17.2 28.6 18.5" stroke="#3A5372" stroke-width="1.7" stroke-linecap="round" />
            <path d="M33.4 18.5 C34.4 17.2 36 17.2 37.2 18.5" stroke="#3A5372" stroke-width="1.7" stroke-linecap="round" />
            <ellipse cx="31" cy="23.5" rx="2.4" ry="2.9" fill="#FF9BB5" stroke="#5A7DA6" stroke-width="1.4" />
          {:else}
            <g class="pet-blink-wrap" style="transform-origin: 31px 19px;">
              <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
                <circle cx="26.5" cy="19" r="1.9" fill="#3A5372" />
                <circle cx="35.5" cy="19" r="1.9" fill="#3A5372" />
                <circle cx="25.9" cy="18.3" r="0.65" fill="#FFFFFF" />
                <circle cx="34.9" cy="18.3" r="0.65" fill="#FFFFFF" />
              </g>
            </g>
            <path d="M28.4 23.4 C29.4 24.4 30.4 24 31 22.9 C31.6 24 32.6 24.4 33.6 23.4" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
          {/if}
          <ellipse cx="22.8" cy="22" rx={isPouting ? 3.1 : 2.4} ry={isPouting ? 1.8 : 1.3} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.85} />
          <ellipse cx="39.2" cy="22" rx={isPouting ? 3.1 : 2.4} ry={isPouting ? 1.8 : 1.3} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.85} />
          <path d="M29.8 20.8 L32.2 20.8 L31 22.1 Z" fill="#F291AA" />
          <path d="M15 20 L19.8 20.8 M15 23 L19.8 22.6" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
          <path d="M47 20 L42.2 20.8 M47 23 L42.2 22.6" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'lie'}
      <!-- Relaxed static cat loaf: paws tucked cleanly under rounded belly flush on ground, awake eyes with blink & eye tracking -->
      <g class="pet-body-group" style="transform-origin: 30.5px 47px;">
        <g class="pet-tail" style="transform-origin: 12px 44px;">
          <path d="M12 45.5 C6.5 45.2 6.2 37.5 11.2 35.8 C13.5 35 15 37.2 13.8 39.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <path d="M10.5 44 C10 29.5 18.5 23.5 31 23.5 C43.5 23.5 51.5 29.5 51 44 C50.6 46.8 47.2 47.6 43 47.6 L18 47.6 C13.8 47.6 10.9 46.8 10.5 44 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
        <path d="M14.5 34.5 C19 28 28 26.5 37 28" stroke="#E2EEFA" stroke-width="3.2" stroke-linecap="round" />
        <path d="M24.5 47.2 C25 43.2 29.8 43 31 46.2 C32.2 43 37 43.2 37.5 47.2" fill="#F2F8FE" stroke="#5A7DA6" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" />
        <path d="M24.5 32.8 Q31 35.4 37.5 32.8" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <circle cx="31" cy="35.1" r="1.75" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.05" />
        <g class="pet-head" style="transform-origin: 31px 32px;">
          <path d="M21 20.5 L18.6 13 L26.5 17 C29.5 16 32.5 16 35.5 17 L43.4 13 L41 20.5 C43.6 23.2 43.8 28 40.8 31.2 C37.6 34.2 24.4 34.2 21.2 31.2 C18.2 28 18.4 23.2 21 20.5 Z" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linejoin="round" />
          <g class="pet-ear-l" style="transform-origin: 22px 18px;">
            <path d="M21.8 19.2 L20.8 15.6 L24.8 17.6 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 40px 18px;">
            <path d="M40.2 19.2 L41.2 15.6 L37.2 17.6 Z" fill="#FFD3DF" />
          </g>
          {#if isYawning}
            <path d="M24.6 24.6 C25.8 23.4 27.4 23.4 28.4 24.6" stroke="#3A5372" stroke-width="1.7" stroke-linecap="round" />
            <path d="M33.6 24.6 C34.6 23.4 36.2 23.4 37.4 24.6" stroke="#3A5372" stroke-width="1.7" stroke-linecap="round" />
            <ellipse cx="31" cy="29.1" rx="2.2" ry="2.6" fill="#FF9BB5" stroke="#5A7DA6" stroke-width="1.35" />
          {:else}
            <g class="pet-blink-wrap" style="transform-origin: 31px 24.5px;">
              <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
                <circle cx="26.5" cy="24.5" r="1.85" fill="#3A5372" />
                <circle cx="35.5" cy="24.5" r="1.85" fill="#3A5372" />
                <circle cx="25.9" cy="23.8" r="0.62" fill="#FFFFFF" />
                <circle cx="34.9" cy="23.8" r="0.62" fill="#FFFFFF" />
              </g>
            </g>
            <path d="M28.6 28.6 C29.5 29.5 30.4 29.2 31 28.2 C31.6 29.2 32.5 29.5 33.4 28.6" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
          {/if}
          <ellipse cx="22.8" cy="27.4" rx={isPouting ? 3 : 2.4} ry={isPouting ? 1.7 : 1.3} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.88} />
          <ellipse cx="39.2" cy="27.4" rx={isPouting ? 3 : 2.4} ry={isPouting ? 1.7 : 1.3} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.88} />
          <path d="M29.8 26.2 L32.2 26.2 L31 27.4 Z" fill="#F291AA" />
          <path d="M15.2 25.5 L19.6 26.2 M15.2 28.4 L19.6 28" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
          <path d="M46.8 25.5 L42.4 26.2 M46.8 28.4 L42.4 28" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'happy'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 28px;' : 'transform-origin: 30px 44px;'}>
        <g class="pet-tail" style="transform-origin: 16px 31px;">
          <path d="M17 32 C9 29 7 21 11.5 17.5 C14.5 15.2 17.2 18.5 15 21.5 C13.5 23.5 15 27 18.5 29" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <ellipse cx="22.5" cy="40" rx="3.1" ry="4.2" transform="rotate(20 22.5 40)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="37.5" cy="40" rx="3.1" ry="4.2" transform="rotate(-20 37.5 40)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="30" cy="32.5" rx="11" ry="9" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="20.5" cy="26.8" rx="3" ry="4" transform="rotate(-38 20.5 26.8)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <g class="pet-wave-paw pet-tap-paw" style="transform-origin: 37px 29px;">
          <ellipse cx="39.5" cy="26.8" rx="3" ry="4" transform="rotate(38 39.5 26.8)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <path d="M23.5 26 Q30 28.8 36.5 26" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <g class="pet-head" style="transform-origin: 30px 24px;">
          <path
            d="M20.5 12.5 L18 5 L25.5 9.2 C28.5 8.2 31.5 8.2 34.5 9.2 L42 5 L39.5 12.5 C42.4 15.5 42.5 20.5 39.5 23.8 C36.5 27 23.5 27 20.5 23.8 C17.5 20.5 17.6 15.5 20.5 12.5 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <g class="pet-ear-l" style="transform-origin: 21px 11px;">
            <path d="M21.2 11.2 L20.2 7.5 L24.2 9.8 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 39px 11px;">
            <path d="M38.8 11.2 L39.8 7.5 L35.8 9.8 Z" fill="#FFD3DF" />
          </g>
          <path d="M23.8 16.5 C24.8 14.6 26.8 14.6 27.8 16.5" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <path d="M32.2 16.5 C33.2 14.6 35.2 14.6 36.2 16.5" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22.2" cy="19.2" rx={isPouting ? 3.1 : 2.5} ry={isPouting ? 1.85 : 1.4} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.96 : 0.92} />
          <ellipse cx="37.8" cy="19.2" rx={isPouting ? 3.1 : 2.5} ry={isPouting ? 1.85 : 1.4} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.96 : 0.92} />
          <path d="M28.8 18 L31.2 18 L30 19.3 Z" fill="#F291AA" />
          <path d="M27.2 20.6 C28.2 22 29.4 21.5 30 20.2 C30.6 21.5 31.8 22 32.8 20.6" stroke="#5A7DA6" stroke-width="1.5" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'worried'}
      <g class="pet-body-group" style="transform-origin: 30px 46px;">
        <path d="M18 41 C12.5 39 11 33 14.5 31" stroke="#5A7DA6" stroke-width="2.2" stroke-linecap="round" />
        <path
          d="M19.5 45 C19 34.5 23.5 28.5 30.5 28.5 C37.5 28.5 41.5 34.5 41 45 C40.8 46.6 39 47 36.5 47 L24 47 C21.5 47 19.8 46.5 19.5 45 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
        />
        <path d="M24.5 30.2 Q30.5 32.8 36.5 30.2" stroke="var(--danger, #e5484d)" stroke-width="2.3" stroke-linecap="round" />
        <ellipse cx="25.5" cy="36.5" rx="3.1" ry="2.5" transform="rotate(-15 25.5 36.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.8" />
        <ellipse cx="35.5" cy="36.5" rx="3.1" ry="2.5" transform="rotate(15 35.5 36.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.8" />
        <ellipse cx="25.5" cy="46.2" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.8" />
        <ellipse cx="35.5" cy="46.2" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.8" />
        <g class="pet-head">
          <path
            d="M20 17 L15 10.5 L24.5 13 C28 11.8 33 11.8 36.5 13 L46 10.5 L41 17 C43.5 20 43.2 24.8 40.5 27.8 C37.2 31 23.8 31 20.5 27.8 C17.8 24.8 17.5 20 20 17 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M20.6 15.8 L18.2 12.6 L23.2 14 Z" fill="#FFD3DF" />
          <path d="M40.4 15.8 L42.8 12.6 L37.8 14 Z" fill="#FFD3DF" />
          <path d="M24 16.5 L28 17.8" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
          <path d="M37 16.5 L33 17.8" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
          <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
            <circle cx="26.2" cy="20.4" r="2" fill="#3A5372" />
            <circle cx="34.8" cy="20.4" r="2" fill="#3A5372" />
            <circle cx="25.6" cy="19.7" r="0.68" fill="#FFFFFF" />
            <circle cx="34.2" cy="19.7" r="0.68" fill="#FFFFFF" />
          </g>
          <path d="M29.4 22.1 L31.6 22.1 L30.5 23.2 Z" fill="#F291AA" />
          <circle cx="30.5" cy="25.8" r="1.4" fill="#FFB8C9" stroke="#5A7DA6" stroke-width="1.3" />
          <path
            d="M45 11.5 C45 11.5 47.8 15 47.8 16.8 C47.8 18.3 46.5 19.4 45 19.4 C43.5 19.4 42.2 18.3 42.2 16.8 C42.2 15 45 11.5 45 11.5 Z"
            fill="#6CC4FF"
            stroke="#3B7BB5"
            stroke-width="1.2"
          />
        </g>
      </g>
    {:else}
      <!-- Stand & Walk cloud cat -->
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 30px;' : 'transform-origin: 30px 46px;'}>
        <g class="pet-leg-b" style="transform-origin: 21px 36px;">
          <rect x="18.2" y="36" width="4.8" height="10.5" rx="2.4" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
        </g>
        <g class="pet-leg-b" style="transform-origin: 35px 36px;">
          <rect x="33" y="36" width="4.8" height="10.5" rx="2.4" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
        </g>
        <g class="pet-tail" style="transform-origin: 15px 30px;">
          <path d="M15.5 31 C9 29 7 21.5 10.5 17.5 C12.8 15 16.2 17.5 14.5 20.6 C13 23.2 14.5 27.5 18 28.8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <rect x="14.5" y="25.5" width="26.5" height="14" rx="7" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="26" cy="35" rx="8" ry="3" fill="#E8F2FC" opacity="0.8" />
        <path d="M32 26.5 Q37.5 30 39.5 35" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <g class="pet-leg-a" style="transform-origin: 17px 36px;">
          <rect x="15" y="36" width="5" height="11" rx="2.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        {#if isPatting}
          <g class="pet-pat-paw" style="transform-origin: 39px 33px;">
            <path
              d="M39 33 C45 31 51.5 29.5 55 31.5 C57 32.8 56.2 35.8 53.5 36 C49.5 36.2 44.5 36.5 39.5 36.6"
              fill="#FFFFFF"
              stroke="#5A7DA6"
              stroke-width="1.85"
              stroke-linecap="round"
            />
            <circle cx="53.5" cy="33.8" r="1.2" fill="#FFB8C9" />
          </g>
        {:else if isWaving}
          <g class="pet-wave-paw" style="transform-origin: 39px 34px;">
            <path
              d="M39 34.5 C44 31 49.5 26 52.8 27.6 C55 28.8 54.2 32.2 51.2 33.4 C47.6 34.6 43.5 36 39.5 37"
              fill="#FFFFFF"
              stroke="#5A7DA6"
              stroke-width="1.85"
              stroke-linecap="round"
            />
            <circle cx="51.6" cy="29.8" r="1.2" fill="#FFB8C9" />
          </g>
        {:else}
          <g class="pet-leg-a pet-tap-paw" style="transform-origin: 38px 36px;">
            <rect x="35.8" y="36" width="5" height="11" rx="2.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
        {/if}
        <g class="pet-head" style="transform-origin: 41px 26px;">
          <path
            d="M32 13.5 L30.2 6.5 L37.2 10.6 C39.8 9.8 43.2 9.8 45.8 10.6 L52.5 6.5 L50.5 13.5 C53 16.5 53 21.5 50 24.8 C47 28 35.5 28 32.5 24.8 C29.5 21.5 29.5 16.5 32 13.5 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <g class="pet-ear-l" style="transform-origin: 33px 12px;">
            <path d="M32.8 12.2 L32 8.8 L35.8 11 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 49px 12px;">
            <path d="M49.6 12.2 L50.5 8.8 L46.8 11 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-blink-wrap" style="transform-origin: 41.5px 18px;">
            <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
              <circle cx="37.5" cy="18" r="1.85" fill="#3A5372" />
              <circle cx="45.5" cy="18" r="1.85" fill="#3A5372" />
              <circle cx="36.9" cy="17.3" r="0.6" fill="#FFFFFF" />
              <circle cx="44.9" cy="17.3" r="0.6" fill="#FFFFFF" />
            </g>
          </g>
          <ellipse cx="34.4" cy="20.8" rx={isPouting ? 2.8 : 2.1} ry={isPouting ? 1.6 : 1.15} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.85} />
          <ellipse cx="48.5" cy="20.8" rx={isPouting ? 2.8 : 2.1} ry={isPouting ? 1.6 : 1.15} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.85} />
          <path d="M40.5 19.6 L42.9 19.6 L41.7 20.8 Z" fill="#F291AA" />
          <path d="M39.3 22 C40.2 23 41.2 22.6 41.7 21.7 C42.2 22.6 43.2 23 44.1 22" stroke="#5A7DA6" stroke-width="1.4" stroke-linecap="round" />
          <path d="M51 19 L55.5 19.6 M51 21.8 L55.5 21.5" stroke="#7E9EC4" stroke-width="1.1" stroke-linecap="round" />
        </g>
      </g>
    {/if}
    </g>
  </svg>
{:else}
  <!-- Pixel Pet: 11 crisp pixel-art poses -->
  <svg
    class={`pet-svg pet-pixel-svg ${animClassSuffix}`}
    class:is-walking={isWalking}
    class:is-running={isRunning}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    class:is-typing={isTyping}
    class:is-dangling={isDangling}
    class:is-climbing={isClimbing}
    class:is-falling={isFalling}
    class:is-petted={isPetted}
    class:is-eating={isEating}
    class:is-pouting={isPouting}
    class:is-rolling={isRolling}
    class:is-waving={isWaving}
    class:is-blink-shut={blinkShut}
    data-step={motionStep}
    viewBox="0 0 28 24"
    width={renderWidth}
    height={renderHeight}
    shape-rendering="crispEdges"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    {#if !hideShadow}
      <rect
        class="pet-shadow"
        style="transform-origin: 14px 23px;"
        x={pose === 'sleep' || pose === 'lie' ? 5 : 7}
        y="22"
        width={pose === 'sleep' || pose === 'lie' ? 18 : 14}
        height="2"
        fill="var(--text-primary, #344640)"
        opacity={pose === 'happy' ? 0.08 : 0.16}
      />
    {/if}

    <g class="pet-pose-morph" style="transform-origin: 14px 22px;">
    {#if isAlert}
      <!-- Startled pixel mochi: sprout straight up, wide O_O pixel eyes, crisp coral pixel ! (100% inside 28x24!) -->
      <rect x="5" y="22" width="14" height="2" fill="var(--text-primary, #344640)" opacity="0.16" />
      <g class="pet-body-group px-alert-group" style="transform-origin: 12px 21px;">
        <g class="pet-alert-bang" style="transform-origin: 24px 10px;">
          <rect x="23" y="5" width="2" height="6" fill="#FF5D8F" />
          <rect x="23" y="13" width="2" height="2" fill="#FF5D8F" />
        </g>
        <!-- Sprout shot straight up (y=2..6, safe even at -1px hop!) -->
        <rect x="11" y="2" width="2" height="4" fill="#3FA877" />
        <rect x="9" y="2" width="2" height="2" fill="#63D29E" />
        <rect x="13" y="2" width="2" height="2" fill="#63D29E" />
        <!-- Mochi outline -->
        <rect x="7" y="6" width="10" height="2" fill="#344640" />
        <rect x="5" y="8" width="2" height="2" fill="#344640" />
        <rect x="17" y="8" width="2" height="2" fill="#344640" />
        <rect x="4" y="10" width="2" height="8" fill="#344640" />
        <rect x="18" y="10" width="2" height="8" fill="#344640" />
        <rect x="6" y="18" width="12" height="2" fill="#344640" />
        <rect x="7" y="8" width="10" height="10" fill="#FFFDF7" />
        <rect x="6" y="10" width="12" height="8" fill="#FFFDF7" />
        <rect x="7" y="16" width="10" height="2" fill="#DDF5E8" />
        <!-- Wide startled pixel O_O eyes -->
        <rect x="7" y="10" width="3" height="4" fill="#24342F" />
        <rect x="14" y="10" width="3" height="4" fill="#24342F" />
        <rect x="7" y="10" width="1" height="1" fill="#FFFDF7" />
        <rect x="14" y="10" width="1" height="1" fill="#FFFDF7" />
        <!-- Surprised pixel 'o' mouth -->
        <rect x="11" y="14" width="2" height="2" fill="#FF5D8F" />
        <!-- Planted feet -->
        <rect x="7" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="14" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else if isScratching}
      <!-- Pixel mochi lifting pink foot up to scratch cheek with pixel motion ticks -->
      <rect x="9" y="22" width="14" height="2" fill="var(--text-primary, #344640)" opacity="0.16" />
      <g class="pet-body-group" style="transform-origin: 16px 21px;">
        <g class="pet-scratch-head" style="transform-origin: 16px 17px;">
          <rect x="15" y="2" width="2" height="3" fill="#3FA877" />
          <rect x="17" y="2" width="3" height="2" fill="#63D29E" />
          <rect x="12" y="3" width="3" height="2" fill="#63D29E" />
          <rect x="11" y="5" width="10" height="2" fill="#344640" />
          <rect x="9" y="7" width="2" height="2" fill="#344640" />
          <rect x="21" y="7" width="2" height="2" fill="#344640" />
          <rect x="8" y="9" width="2" height="9" fill="#344640" />
          <rect x="22" y="9" width="2" height="9" fill="#344640" />
          <rect x="10" y="18" width="12" height="2" fill="#344640" />
          <rect x="11" y="7" width="10" height="11" fill="#FFFDF7" />
          <rect x="10" y="9" width="12" height="9" fill="#FFFDF7" />
          <rect x="11" y="16" width="10" height="2" fill="#DDF5E8" />
          <rect x="12" y="12" width="1" height="1" fill="#24342F" />
          <rect x="13" y="11" width="1" height="1" fill="#24342F" />
          <rect x="14" y="12" width="1" height="1" fill="#24342F" />
          <rect x="17" y="12" width="1" height="1" fill="#24342F" />
          <rect x="18" y="11" width="1" height="1" fill="#24342F" />
          <rect x="19" y="12" width="1" height="1" fill="#24342F" />
          <rect x="10" y="14" width="2" height="1" fill="#FF84AA" />
          <rect x="20" y="14" width="2" height="1" fill="#FF84AA" />
          <rect x="15" y="14" width="2" height="1" fill="#344640" />
        </g>
        <rect x="18" y="20" width="3" height="2" fill="#FF7EA7" />
        <g class="pet-scratch-leg" style="transform-origin: 10px 18px;">
          <rect x="5" y="12" width="4" height="3" fill="#FF7EA7" />
          <rect x="4" y="12" width="1" height="3" fill="#344640" />
          <rect x="6" y="15" width="3" height="3" fill="#FFFDF7" />
          <rect x="5" y="15" width="1" height="3" fill="#344640" />
        </g>
        <g class="pet-scratch-ticks">
          <rect x="2" y="10" width="1" height="2" fill="#344640" />
          <rect x="2" y="14" width="1" height="2" fill="#344640" />
        </g>
      </g>
    {:else if isPixelBeep}
      <!-- Retro handheld pixel beep: happy singing mochi + crisp pixel music note & sound waves -->
      <rect x="4" y="22" width="14" height="2" fill="var(--text-primary, #344640)" opacity="0.16" />
      <g class="pet-body-group px-beep-body" style="transform-origin: 11px 21px;">
        <rect x="10" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="12" y="2" width="3" height="2" fill="#63D29E" />
        <rect x="7" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="6" y="5" width="10" height="2" fill="#344640" />
        <rect x="4" y="7" width="2" height="2" fill="#344640" />
        <rect x="16" y="7" width="2" height="2" fill="#344640" />
        <rect x="3" y="9" width="2" height="9" fill="#344640" />
        <rect x="17" y="9" width="2" height="9" fill="#344640" />
        <rect x="5" y="18" width="12" height="2" fill="#344640" />
        <rect x="6" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="5" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="6" y="16" width="10" height="2" fill="#DDF5E8" />
        <rect x="7" y="11" width="1" height="1" fill="#24342F" />
        <rect x="8" y="10" width="1" height="1" fill="#24342F" />
        <rect x="9" y="11" width="1" height="1" fill="#24342F" />
        <rect x="12" y="11" width="1" height="1" fill="#24342F" />
        <rect x="13" y="10" width="1" height="1" fill="#24342F" />
        <rect x="14" y="11" width="1" height="1" fill="#24342F" />
        <rect x="5" y="13" width="2" height="1" fill="#FF84AA" />
        <rect x="15" y="13" width="2" height="1" fill="#FF84AA" />
        <rect x="10" y="13" width="2" height="3" fill="#FF5D8F" />
        <rect x="6" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="13" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
      <g class="px-beep-note">
        <rect x="22" y="4" width="2" height="6" fill="#FF5D8F" />
        <rect x="24" y="4" width="3" height="2" fill="#FF5D8F" />
        <rect x="20" y="8" width="3" height="3" fill="#FF5D8F" />
      </g>
      <g class="px-beep-wave">
        <rect x="19" y="13" width="2" height="1" fill="#FFD166" />
        <rect x="22" y="12" width="2" height="1" fill="#FFD166" />
        <rect x="22" y="14" width="2" height="1" fill="#FFD166" />
        <rect x="25" y="11" width="2" height="1" fill="#FFD166" />
        <rect x="25" y="15" width="2" height="1" fill="#FFD166" />
      </g>
    {:else if isPixelScan}
      <!-- Retro handheld pixel scan: glowing cyan pixel visor + radar sweep beam -->
      <rect x="4" y="22" width="14" height="2" fill="var(--text-primary, #344640)" opacity="0.16" />
      <g class="pet-body-group px-scan-body" style="transform-origin: 11px 21px;">
        <rect x="10" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="12" y="2" width="3" height="2" fill="#63D29E" />
        <rect x="7" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="6" y="5" width="10" height="2" fill="#344640" />
        <rect x="4" y="7" width="2" height="2" fill="#344640" />
        <rect x="16" y="7" width="2" height="2" fill="#344640" />
        <rect x="3" y="9" width="2" height="9" fill="#344640" />
        <rect x="17" y="9" width="2" height="9" fill="#344640" />
        <rect x="5" y="18" width="12" height="2" fill="#344640" />
        <rect x="6" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="5" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="6" y="16" width="10" height="2" fill="#DDF5E8" />
        <rect x="5" y="10" width="12" height="3" fill="#1E3A5F" />
        <rect x="6" y="11" width="10" height="1" fill="#22D3EE" />
        <g class="px-scan-glint">
          <rect x="7" y="11" width="3" height="1" fill="#FFFFFF" />
        </g>
        <rect x="10" y="14" width="2" height="1" fill="#344640" />
        <rect x="6" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="13" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
      <g class="px-scan-beam">
        <rect x="19" y="10" width="2" height="3" fill="#22D3EE" opacity="0.85" />
        <rect x="21" y="9" width="2" height="5" fill="#22D3EE" opacity="0.65" />
        <rect x="23" y="7" width="2" height="9" fill="#22D3EE" opacity="0.45" />
        <rect x="25" y="6" width="2" height="11" fill="#22D3EE" opacity="0.28" />
      </g>
      <g class="px-scan-dot">
        <rect x="24" y="10" width="2" height="2" fill="#FF5D8F" />
      </g>
    {:else if isPixelCharge}
      <!-- Retro handheld pixel charge: cozy charging mochi + golden lightning bolt + 3-bar pixel battery -->
      <rect x="3" y="22" width="14" height="2" fill="var(--text-primary, #344640)" opacity="0.16" />
      <g class="pet-body-group px-charge-body" style="transform-origin: 10px 21px;">
        <rect x="9" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="11" y="2" width="3" height="2" fill="#63D29E" />
        <rect x="6" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="5" y="5" width="10" height="2" fill="#344640" />
        <rect x="3" y="7" width="2" height="2" fill="#344640" />
        <rect x="15" y="7" width="2" height="2" fill="#344640" />
        <rect x="2" y="9" width="2" height="9" fill="#344640" />
        <rect x="16" y="9" width="2" height="9" fill="#344640" />
        <rect x="4" y="18" width="12" height="2" fill="#344640" />
        <rect x="5" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="4" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="5" y="16" width="10" height="2" fill="#DDF5E8" />
        <rect x="6" y="11" width="3" height="1" fill="#24342F" />
        <rect x="11" y="11" width="3" height="1" fill="#24342F" />
        <rect x="4" y="13" width="2" height="1" fill="#FF84AA" />
        <rect x="14" y="13" width="2" height="1" fill="#FF84AA" />
        <rect x="9" y="14" width="2" height="1" fill="#344640" />
        <rect x="5" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="12" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
      <g class="px-charge-bolt">
        <rect x="21" y="2" width="3" height="2" fill="#FFD166" />
        <rect x="19" y="4" width="4" height="2" fill="#F59E0B" />
        <rect x="21" y="6" width="3" height="2" fill="#FFD166" />
        <rect x="20" y="8" width="2" height="2" fill="#F59E0B" />
      </g>
      <rect x="21" y="11" width="4" height="1" fill="#344640" />
      <rect x="19" y="12" width="8" height="1" fill="#344640" />
      <rect x="19" y="13" width="1" height="7" fill="#344640" />
      <rect x="26" y="13" width="1" height="7" fill="#344640" />
      <rect x="19" y="20" width="8" height="1" fill="#344640" />
      <rect x="20" y="13" width="6" height="7" fill="#FFFDF7" />
      <rect class="px-batt-1" x="21" y="18" width="4" height="1" fill="#22C55E" />
      <rect class="px-batt-2" x="21" y="16" width="4" height="1" fill="#34D399" />
      <rect class="px-batt-3" x="21" y="14" width="4" height="1" fill="#4ADE80" />
    {:else if pose === 'sleep'}
      <g class="pet-body-group" style="transform-origin: 14px 21px;">
        <rect x="13" y="9" width="2" height="2" fill="#3FA877" />
        <rect x="15" y="8" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="9" width="3" height="2" fill="#63D29E" />
        <rect x="7" y="11" width="14" height="2" fill="#344640" />
        <rect x="5" y="13" width="2" height="2" fill="#344640" />
        <rect x="21" y="13" width="2" height="2" fill="#344640" />
        <rect x="4" y="15" width="2" height="5" fill="#344640" />
        <rect x="22" y="15" width="2" height="5" fill="#344640" />
        <rect x="6" y="20" width="16" height="2" fill="#344640" />
        <rect x="7" y="13" width="14" height="7" fill="#FFFDF7" />
        <rect x="6" y="15" width="16" height="5" fill="#FFFDF7" />
        <rect x="7" y="18" width="14" height="2" fill="#DDF5E8" />
        <rect x="9" y="16" width="3" height="1" fill="#24342F" />
        <rect x="16" y="16" width="3" height="1" fill="#24342F" />
        <rect x="7" y="17" width="2" height="1" fill="#FF84AA" />
        <rect x="19" y="17" width="2" height="1" fill="#FF84AA" />
      </g>
    {:else if pose === 'dangle'}
      <!-- Stretched dangling pixel mochi held by sprout -->
      <g class="pet-body-group" style="transform-origin: 14px 4px;">
        <rect x="13" y="1" width="2" height="4" fill="#3FA877" />
        <rect x="15" y="1" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="1" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="5" width="8" height="2" fill="#344640" />
        <rect x="8" y="7" width="2" height="11" fill="#344640" />
        <rect x="18" y="7" width="2" height="11" fill="#344640" />
        <rect x="10" y="18" width="8" height="2" fill="#344640" />
        <rect x="10" y="7" width="8" height="11" fill="#FFFDF7" />
        <rect x="10" y="16" width="8" height="2" fill="#DDF5E8" />
        <!-- Wide pixel O_O eyes -->
        <rect x="10" y="9" width="3" height="3" fill="#24342F" />
        <rect x="15" y="9" width="3" height="3" fill="#24342F" />
        <rect x="10" y="9" width="1" height="1" fill="#FFFDF7" />
        <rect x="15" y="9" width="1" height="1" fill="#FFFDF7" />
        <rect x="13" y="13" width="2" height="2" fill="#FF7EA7" />
        <!-- Dangling pixel arms & kicking feet -->
        <g class="pet-dangle-paw-a" style="transform-origin: 8px 12px;">
          <rect x="6" y="12" width="2" height="3" fill="#FFFDF7" />
          <rect x="5" y="12" width="1" height="3" fill="#344640" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 20px 12px;">
          <rect x="20" y="12" width="2" height="3" fill="#FFFDF7" />
          <rect x="22" y="12" width="1" height="3" fill="#344640" />
        </g>
        <g class="pet-dangle-paw-a" style="transform-origin: 11px 19px;">
          <rect x="10" y="20" width="2" height="3" fill="#FF7EA7" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 17px 19px;">
          <rect x="16" y="20" width="2" height="3" fill="#FF7EA7" />
        </g>
      </g>
    {:else if pose === 'climb' || anim === 'climb' || anim === 'mantle'}
      <!-- Flush-against-wall Shimeji climbing pixel mochi gripping right edge x=28 -->
      <g class="pet-body-group" style="transform-origin: 25px 12px;">
        <rect x="18" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="20" y="2" width="3" height="2" fill="#63D29E" />
        <rect x="16" y="5" width="9" height="2" fill="#344640" />
        <rect x="14" y="7" width="2" height="11" fill="#344640" />
        <rect x="25" y="7" width="2" height="11" fill="#344640" />
        <rect x="16" y="18" width="9" height="2" fill="#344640" />
        <rect x="16" y="7" width="9" height="11" fill="#FFFDF7" />
        <rect x="16" y="16" width="9" height="2" fill="#DDF5E8" />
        <!-- Looking right/up along wall -->
        <rect x="19" y="10" width="2" height="2" fill="#24342F" />
        <rect x="23" y="10" width="2" height="2" fill="#24342F" />
        <rect x="17" y="12" width="2" height="1" fill="#FF84AA" />
        <rect x="21" y="13" width="2" height="1" fill="#344640" />
        <!-- Gripping pixel paws latched flush onto right border x=28 -->
        <g class="pet-climb-paw-a" style="transform-origin: 25px 8px;">
          <rect x="25" y="6" width="3" height="3" fill="#FF7EA7" />
          <rect x="27" y="6" width="1" height="3" fill="#344640" />
        </g>
        <g class="pet-climb-paw-b" style="transform-origin: 25px 17px;">
          <rect x="25" y="15" width="3" height="3" fill="#FF7EA7" />
          <rect x="27" y="15" width="1" height="3" fill="#344640" />
        </g>
      </g>
    {:else if pose === 'fall'}
      <!-- Airborne falling pixel mochi -->
      <g class="pet-body-group" style="transform-origin: 14px 12px;">
        <rect x="4" y="3" width="1" height="4" fill="var(--text-muted, #868a94)" opacity="0.6" />
        <rect x="23" y="2" width="1" height="4" fill="var(--text-muted, #868a94)" opacity="0.6" />
        <rect x="13" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="15" y="1" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="1" width="3" height="2" fill="#63D29E" />
        <g class="pet-flail-a" style="transform-origin: 7px 10px;">
          <rect x="4" y="8" width="3" height="2" fill="#FFFDF7" />
          <rect x="4" y="7" width="3" height="1" fill="#344640" />
        </g>
        <g class="pet-flail-b" style="transform-origin: 21px 10px;">
          <rect x="21" y="8" width="3" height="2" fill="#FFFDF7" />
          <rect x="21" y="7" width="3" height="1" fill="#344640" />
        </g>
        <rect x="9" y="5" width="10" height="2" fill="#344640" />
        <rect x="7" y="7" width="2" height="9" fill="#344640" />
        <rect x="19" y="7" width="2" height="9" fill="#344640" />
        <rect x="9" y="16" width="10" height="2" fill="#344640" />
        <rect x="9" y="7" width="10" height="9" fill="#FFFDF7" />
        <rect x="9" y="14" width="10" height="2" fill="#DDF5E8" />
        <rect x="10" y="9" width="2" height="3" fill="#24342F" />
        <rect x="16" y="9" width="2" height="3" fill="#24342F" />
        <rect x="13" y="13" width="2" height="2" fill="#FF7EA7" />
        <g class="pet-flail-b" style="transform-origin: 10px 18px;">
          <rect x="8" y="18" width="3" height="2" fill="#FF7EA7" />
        </g>
        <g class="pet-flail-a" style="transform-origin: 18px 18px;">
          <rect x="17" y="18" width="3" height="2" fill="#FF7EA7" />
        </g>
      </g>
    {:else if pose === 'petted'}
      <!-- Blissful squished pixel mochi being stroked -->
      <g class="pet-body-group" style="transform-origin: 14px 21px;">
        <g class="pet-ear-l" style="transform-origin: 14px 8px;">
          <rect x="13" y="5" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="5" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="6" width="3" height="2" fill="#63D29E" />
        </g>
        <rect x="8" y="8" width="12" height="2" fill="#344640" />
        <rect x="6" y="10" width="2" height="9" fill="#344640" />
        <rect x="20" y="10" width="2" height="9" fill="#344640" />
        <rect x="8" y="19" width="12" height="2" fill="#344640" />
        <rect x="8" y="10" width="12" height="9" fill="#FFFDF7" />
        <rect x="8" y="17" width="12" height="2" fill="#DDF5E8" />
        <!-- Blissful ^ ^ pixel eyes -->
        <rect x="9" y="13" width="1" height="1" fill="#24342F" />
        <rect x="10" y="12" width="1" height="1" fill="#24342F" />
        <rect x="11" y="13" width="1" height="1" fill="#24342F" />
        <rect x="16" y="13" width="1" height="1" fill="#24342F" />
        <rect x="17" y="12" width="1" height="1" fill="#24342F" />
        <rect x="18" y="13" width="1" height="1" fill="#24342F" />
        <!-- Deeper rosy blush -->
        <rect x="7" y="14" width="3" height="2" fill="#FF6B93" />
        <rect x="18" y="14" width="3" height="2" fill="#FF6B93" />
        <rect x="13" y="15" width="2" height="1" fill="#344640" />
        <rect x="9" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="16" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else if pose === 'sit'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 14px 13px;' : 'transform-origin: 14px 21px;'}>
        <g class="pet-ear-l" style="transform-origin: 14px 6px;">
          <rect x="13" y="3" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="4" width="3" height="2" fill="#63D29E" />
        </g>
        <rect x="9" y="6" width="10" height="2" fill="#344640" />
        <rect x="7" y="8" width="2" height="2" fill="#344640" />
        <rect x="19" y="8" width="2" height="2" fill="#344640" />
        <rect x="6" y="10" width="2" height="9" fill="#344640" />
        <rect x="20" y="10" width="2" height="9" fill="#344640" />
        <rect x="8" y="19" width="12" height="2" fill="#344640" />
        <rect x="9" y="8" width="10" height="11" fill="#FFFDF7" />
        <rect x="8" y="10" width="12" height="9" fill="#FFFDF7" />
        <rect x="9" y="17" width="10" height="2" fill="#DDF5E8" />
        {#if isYawning}
          <rect x="10" y="12" width="2" height="1" fill="#24342F" />
          <rect x="16" y="12" width="2" height="1" fill="#24342F" />
          <rect x="13" y="14" width="2" height="2" fill="#FF7EA7" />
        {:else}
          <g class="pet-blink-wrap" style="transform-origin: 14px 13px;">
            <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
              <rect x="10" y="12" width="2" height="2" fill="#24342F" />
              <rect x="16" y="12" width="2" height="2" fill="#24342F" />
            </g>
          </g>
          <rect x="13" y="14" width="2" height="1" fill="#344640" />
        {/if}
        <rect x={isPouting ? 7 : 8} y="14" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="18" y="14" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        {#if isWaving}
          <g class="pet-wave-paw" style="transform-origin: 21px 14px;">
            <rect x="22" y="10" width="2" height="4" fill="#FFFDF7" />
            <rect x="22" y="9" width="2" height="1" fill="#344640" />
            <rect x="24" y="10" width="1" height="3" fill="#344640" />
            <rect x="22" y="10" width="1" height="1" fill="#FF7EA7" />
          </g>
        {/if}
        {#if isTyping}
          <g class="pet-type-paw-l" style="transform-origin: 9px 19px;">
            <rect x="7" y="19" width="4" height="3" fill="#FF7EA7" />
          </g>
          <g class="pet-type-paw-r" style="transform-origin: 19px 19px;">
            <rect x="17" y="19" width="4" height="3" fill="#FF7EA7" />
          </g>
        {:else}
          <rect x="9" y="20" width="3" height="2" fill="#FF7EA7" />
          <g class="pet-tap-paw" style="transform-origin: 17.5px 21px;">
            <rect x="16" y="20" width="3" height="2" fill="#FF7EA7" />
          </g>
        {/if}
      </g>
    {:else if pose === 'lie'}
      <!-- Compact folded standby pixel bot: lowered wide chassis resting flush on ground, retracted feet, calm awake eyes & static standby LED -->
      <g class="pet-body-group" style="transform-origin: 14px 22px;">
        <!-- Folded low antenna sprout -->
        <g class="pet-ear-l" style="transform-origin: 14px 9px;">
          <rect x="13" y="7" width="2" height="2" fill="#3FA877" />
          <rect x="15" y="7" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="7" width="3" height="2" fill="#63D29E" />
        </g>
        <!-- Compact lowered chassis flush at y=22 -->
        <rect x="7" y="9" width="14" height="2" fill="#344640" />
        <rect x="5" y="11" width="2" height="2" fill="#344640" />
        <rect x="21" y="11" width="2" height="2" fill="#344640" />
        <rect x="4" y="13" width="2" height="7" fill="#344640" />
        <rect x="22" y="13" width="2" height="7" fill="#344640" />
        <rect x="6" y="20" width="16" height="2" fill="#344640" />
        <!-- Inner cream & mint body -->
        <rect x="7" y="11" width="14" height="9" fill="#FFFDF7" />
        <rect x="6" y="13" width="16" height="7" fill="#FFFDF7" />
        <rect x="7" y="18" width="14" height="2" fill="#DDF5E8" />
        <!-- Retracted standby foot pads tucked flush into base -->
        <rect x="7" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="18" y="20" width="3" height="2" fill="#FF7EA7" />
        <!-- Static mint standby status LED (zero CPU) -->
        <rect x="13" y="18" width="2" height="1" fill="#34D399" />
        {#if isYawning}
          <rect x="9" y="14" width="3" height="1" fill="#24342F" />
          <rect x="16" y="14" width="3" height="1" fill="#24342F" />
          <rect x="13" y="15" width="2" height="2" fill="#FF7EA7" />
        {:else}
          <g class="pet-blink-wrap" style="transform-origin: 14px 14.5px;">
            <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
              <rect x="9" y="14" width="2" height="2" fill="#24342F" />
              <rect x="17" y="14" width="2" height="2" fill="#24342F" />
            </g>
          </g>
          <rect x="13" y="16" width="2" height="1" fill="#344640" />
        {/if}
        <rect x={isPouting ? 6 : 7} y="16" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="19" y="16" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
      </g>
    {:else if pose === 'happy'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 14px 12px;' : 'transform-origin: 14px 20px;'}>
        <rect x="5" y="4" width="2" height="2" fill="var(--accent, #ff5d8f)" />
        <rect x="21" y="3" width="2" height="2" fill="#FFD166" />
        <g class="pet-ear-l" style="transform-origin: 14px 4px;">
          <rect x="13" y="1" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="1" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="1" width="3" height="2" fill="#63D29E" />
        </g>
        <rect x="4" y="9" width="2" height="3" fill="#FFFDF7" />
        <rect x="4" y="8" width="2" height="1" fill="#344640" />
        <g class="pet-wave-paw pet-tap-paw" style="transform-origin: 21px 11px;">
          <rect x="22" y="9" width="2" height="3" fill="#FFFDF7" />
          <rect x="22" y="8" width="2" height="1" fill="#344640" />
        </g>
        <rect x="9" y="4" width="10" height="2" fill="#344640" />
        <rect x="7" y="6" width="2" height="2" fill="#344640" />
        <rect x="19" y="6" width="2" height="2" fill="#344640" />
        <rect x="6" y="8" width="2" height="8" fill="#344640" />
        <rect x="20" y="8" width="2" height="8" fill="#344640" />
        <rect x="8" y="16" width="12" height="2" fill="#344640" />
        <rect x="9" y="6" width="10" height="10" fill="#FFFDF7" />
        <rect x="8" y="8" width="12" height="8" fill="#FFFDF7" />
        <rect x="9" y="14" width="10" height="2" fill="#DDF5E8" />
        <rect x="10" y="10" width="1" height="1" fill="#24342F" />
        <rect x="11" y="9" width="1" height="1" fill="#24342F" />
        <rect x="12" y="10" width="1" height="1" fill="#24342F" />
        <rect x="15" y="10" width="1" height="1" fill="#24342F" />
        <rect x="16" y="9" width="1" height="1" fill="#24342F" />
        <rect x="17" y="10" width="1" height="1" fill="#24342F" />
        <rect x={isPouting ? 7 : 8} y="12" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="18" y="12" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="13" y="12" width="2" height="2" fill="#FF7EA7" />
        <rect x="8" y="18" width="3" height="2" fill="#FF7EA7" />
        <rect x="17" y="18" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else if pose === 'worried'}
      <g class="pet-body-group" style="transform-origin: 14px 21px;">
        <rect x="23" y="5" width="2" height="1" fill="#5BC0FF" />
        <rect x="22" y="6" width="3" height="3" fill="#5BC0FF" />
        <rect x="23" y="9" width="2" height="1" fill="#3B82C4" />
        <rect x="13" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="9" y="5" width="10" height="2" fill="#344640" />
        <rect x="7" y="7" width="2" height="2" fill="#344640" />
        <rect x="19" y="7" width="2" height="2" fill="#344640" />
        <rect x="6" y="9" width="2" height="9" fill="#344640" />
        <rect x="20" y="9" width="2" height="9" fill="#344640" />
        <rect x="8" y="18" width="12" height="2" fill="#344640" />
        <rect x="9" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="8" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="9" y="16" width="10" height="2" fill="#DDF5E8" />
        <rect x="9" y="9" width="2" height="1" fill="#344640" />
        <rect x="17" y="9" width="2" height="1" fill="#344640" />
        <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
          <rect x="10" y="11" width="2" height="2" fill="#24342F" />
          <rect x="16" y="11" width="2" height="2" fill="#24342F" />
        </g>
        <rect x="13" y="14" width="2" height="2" fill="#344640" />
        <rect x="9" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="16" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else}
      <!-- Stand & Walk pixel mochi -->
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 14px 13px;' : 'transform-origin: 14px 21px;'}>
        <g class="pet-ear-l" style="transform-origin: 14px 5px;">
          <rect x="13" y="2" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="2" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="3" width="3" height="2" fill="#63D29E" />
        </g>
        <g class="pet-tail" style="transform-origin: 7px 15px;">
          <rect x="4" y="14" width="2" height="2" fill="#FFFDF7" />
          <rect x="3" y="13" width="2" height="1" fill="#344640" />
          <rect x="3" y="16" width="2" height="1" fill="#344640" />
        </g>
        <rect x="9" y="5" width="10" height="2" fill="#344640" />
        <rect x="7" y="7" width="2" height="2" fill="#344640" />
        <rect x="19" y="7" width="2" height="2" fill="#344640" />
        <rect x="6" y="9" width="2" height="9" fill="#344640" />
        <rect x="20" y="9" width="2" height="9" fill="#344640" />
        <rect x="8" y="18" width="12" height="2" fill="#344640" />
        <rect x="9" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="8" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="9" y="16" width="10" height="2" fill="#DDF5E8" />
        <g class="pet-blink-wrap" style="transform-origin: 14px 12px;">
          <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
            <rect x="10" y="11" width="2" height="2" fill="#24342F" />
            <rect x="16" y="11" width="2" height="2" fill="#24342F" />
          </g>
        </g>
        <rect x={isPouting ? 7 : 8} y="13" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="18" y="13" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="13" y="13" width="2" height="1" fill="#344640" />
        {#if isPatting}
          <g class="pet-pat-paw" style="transform-origin: 21px 14px;">
            <rect x="21" y="13" width="5" height="2" fill="#FFFDF7" />
            <rect x="21" y="12" width="5" height="1" fill="#344640" />
            <rect x="21" y="15" width="5" height="1" fill="#344640" />
            <rect x="26" y="13" width="1" height="2" fill="#FF7EA7" />
          </g>
        {:else if isWaving}
          <g class="pet-wave-paw" style="transform-origin: 21px 13px;">
            <rect x="22" y="9" width="2" height="4" fill="#FFFDF7" />
            <rect x="22" y="8" width="2" height="1" fill="#344640" />
            <rect x="24" y="9" width="1" height="3" fill="#344640" />
            <rect x="22" y="9" width="1" height="1" fill="#FF7EA7" />
          </g>
        {/if}
        <g class="pet-leg-a" style="transform-origin: 10.5px 19px;">
          <rect x="9" y="19" width="3" height="3" fill="#FF7EA7" />
          <rect x="9" y="21" width="3" height="1" fill="#344640" />
        </g>
        <g class="pet-leg-b pet-tap-paw" style="transform-origin: 17.5px 19px;">
          <rect x="16" y="19" width="3" height="3" fill="#FF7EA7" />
          <rect x="16" y="21" width="3" height="1" fill="#344640" />
        </g>
      </g>
    {/if}
    </g>
  </svg>
{/if}

<style>
  .pet-svg {
    display: block;
    overflow: visible;
  }

  .pet-svg:not(.pet-empty-svg) {
    width: 100%;
    height: 100%;
  }

  .pet-shadow {
    transition: opacity 160ms ease-out;
  }

  .pet-eyes {
    transition: transform 75ms ease-out;
  }

  /* Discrete 2-frame single idle blink (zero @keyframes, zero CVDisplayLink, 0.0% idle CPU) */
  .pet-svg.is-blink-shut .pet-blink-wrap {
    transform: scaleY(0.12);
  }

  /* Discrete ~12-16 FPS walking gait poses driven by data-step (zero CSS @keyframes / CVDisplayLink) */
  .pet-svg.is-walking[data-step="1"] .pet-leg-a {
    transform: rotate(16deg);
  }

  .pet-svg.is-walking[data-step="1"] .pet-leg-b {
    transform: rotate(-16deg);
  }

  .pet-svg.is-walking[data-step="1"] .pet-body-group {
    transform: translate3d(0, -1.6px, 0);
  }

  .pet-svg.is-walking[data-step="1"] .pet-tail {
    transform: rotate(14deg);
  }

  .pet-svg.is-walking[data-step="3"] .pet-leg-a {
    transform: rotate(-16deg);
  }

  .pet-svg.is-walking[data-step="3"] .pet-leg-b {
    transform: rotate(16deg);
  }

  .pet-svg.is-walking[data-step="3"] .pet-body-group {
    transform: translate3d(0, -1.6px, 0);
  }

  .pet-svg.is-walking[data-step="3"] .pet-tail {
    transform: rotate(-13deg);
  }

  /* Fast sprint discrete poses (overrides walking with quicker stride & forward lean) */
  .pet-svg.is-running[data-step="1"] .pet-leg-a {
    transform: rotate(27deg);
  }

  .pet-svg.is-running[data-step="1"] .pet-leg-b {
    transform: rotate(-25deg);
  }

  .pet-svg.is-running[data-step="1"] .pet-body-group {
    transform: translate3d(0, -2.8px, 0) rotate(7.5deg);
  }

  .pet-svg.is-running[data-step="1"] .pet-tail {
    transform: rotate(15deg);
  }

  .pet-pixel-svg.is-running[data-step="1"] .pet-body-group {
    transform: translate3d(0, -1.6px, 0) rotate(6deg);
  }

  .pet-svg.is-running[data-step="2"] .pet-body-group {
    transform: translate3d(0, 0, 0) rotate(5.5deg);
  }

  .pet-pixel-svg.is-running[data-step="2"] .pet-body-group {
    transform: translate3d(0, 0, 0) rotate(4deg);
  }

  .pet-svg.is-running[data-step="3"] .pet-leg-a {
    transform: rotate(-25deg);
  }

  .pet-svg.is-running[data-step="3"] .pet-leg-b {
    transform: rotate(27deg);
  }

  .pet-svg.is-running[data-step="3"] .pet-body-group {
    transform: translate3d(0, -2.8px, 0) rotate(7.5deg);
  }

  .pet-svg.is-running[data-step="3"] .pet-tail {
    transform: rotate(-13deg);
  }

  .pet-pixel-svg.is-running[data-step="3"] .pet-body-group {
    transform: translate3d(0, -1.6px, 0) rotate(6deg);
  }

  /* Excited tail wag & in-place small reactions (stand / sit / lie, feet planted, strictly finite) */
  .pet-svg.is-wagging .pet-tail {
    animation: zm-pet-tail-wag 240ms ease-in-out 4;
  }

  .pet-svg.is-wagging .pet-ear-l,
  .pet-svg.is-wagging .pet-ear-r {
    animation: zm-pet-ear-bounce 280ms ease-in-out 3;
  }

  .pet-svg.is-perking .pet-head {
    animation: zm-pet-small-perk 620ms cubic-bezier(0.34, 1.45, 0.64, 1) 1;
  }

  .pet-pixel-svg.is-perking .pet-body-group {
    animation: zm-px-small-perk 620ms cubic-bezier(0.34, 1.45, 0.64, 1) 1;
  }

  .pet-svg.is-perking .pet-ear-l,
  .pet-svg.is-perking .pet-ear-r {
    animation: zm-pet-ear-bounce 300ms ease-in-out 2;
  }

  .pet-svg.is-perking .pet-tail {
    animation: zm-pet-tail-wag 280ms ease-in-out 3;
  }

  .pet-svg.is-tilting .pet-head {
    animation: zm-pet-small-tilt 920ms cubic-bezier(0.34, 1.35, 0.64, 1) 1;
  }

  .pet-pixel-svg.is-tilting .pet-body-group {
    animation: zm-px-small-tilt 920ms cubic-bezier(0.34, 1.35, 0.64, 1) 1;
  }

  .pet-svg.is-tilting .pet-ear-l,
  .pet-svg.is-tilting .pet-ear-r {
    animation: zm-pet-ear-bounce 300ms ease-in-out 2;
  }

  .pet-svg.is-tilting .pet-tail {
    animation: zm-pet-tail-wag 280ms ease-in-out 3;
  }

  .pet-svg.is-nodding .pet-head {
    animation: zm-pet-small-nod 380ms ease-in-out 2;
  }

  .pet-pixel-svg.is-nodding .pet-body-group {
    animation: zm-px-small-nod 380ms ease-in-out 2;
  }

  .pet-svg.is-nodding .pet-ear-l,
  .pet-svg.is-nodding .pet-ear-r {
    animation: zm-pet-ear-bounce 340ms ease-in-out 2;
  }

  .pet-svg.is-shy .pet-head {
    animation: zm-pet-small-shy 860ms cubic-bezier(0.34, 1.3, 0.64, 1) 1;
  }

  .pet-pixel-svg.is-shy .pet-body-group {
    animation: zm-px-small-shy 860ms cubic-bezier(0.34, 1.3, 0.64, 1) 1;
  }

  .pet-svg.is-shy .pet-tail {
    animation: zm-pet-tail-wag 260ms ease-in-out 3;
  }

  /* Playful paw patting / gentle head nuzzle in-place across stand, sit & lie */
  .pet-svg.is-patting .pet-pat-paw {
    animation: zm-pet-paw-pat 300ms ease-in-out 3;
  }

  .pet-svg.is-patting .pet-head {
    animation: zm-pet-small-pat 320ms ease-in-out 2;
  }

  .pet-pixel-svg.is-patting .pet-body-group {
    animation: zm-px-small-pat 320ms ease-in-out 2;
  }

  .pet-svg.is-patting .pet-ear-l,
  .pet-svg.is-patting .pet-ear-r {
    animation: zm-pet-ear-bounce 280ms ease-in-out 2;
  }

  .pet-svg.is-patting .pet-tail {
    animation: zm-pet-tail-wag 280ms ease-in-out 3;
  }

  /* Brief worried tremble */
  .pet-svg.is-worried-shake .pet-body-group {
    animation: zm-pet-worried-shake 220ms ease-in-out 3;
  }

  /* BongoCat alternating paw-tap while typing (finite burst, faster rhythm on rapid typing!) */
  .pet-svg.is-typing .pet-type-paw-l {
    animation: zm-pet-type-l 220ms ease-in-out 6;
  }

  .pet-svg.is-typing .pet-type-paw-r {
    animation: zm-pet-type-r 220ms ease-in-out 6;
  }

  .pet-svg.is-typing .pet-head {
    animation: zm-pet-type-bob 220ms ease-in-out 6;
  }

  .pet-svg.is-typing .pet-tail {
    animation: zm-pet-tail-wag 320ms ease-in-out 5;
  }

  .pet-svg.is-typing-fast .pet-type-paw-l {
    animation: zm-pet-type-l 118ms ease-in-out 8;
  }

  .pet-svg.is-typing-fast .pet-type-paw-r {
    animation: zm-pet-type-r 118ms ease-in-out 8;
  }

  .pet-svg.is-typing-fast .pet-head {
    animation: zm-pet-type-bob 118ms ease-in-out 8;
  }

  .pet-svg.is-typing-fast .pet-tail {
    animation: zm-pet-tail-wag 180ms ease-in-out 6;
  }

  /* Discrete dangle kicking paws (data-step driven, zero @keyframes) */
  .pet-svg.is-dangling[data-step="1"] .pet-dangle-paw-a {
    transform: rotate(-14deg);
  }

  .pet-svg.is-dangling[data-step="1"] .pet-dangle-paw-b {
    transform: rotate(16deg);
  }

  .pet-svg.is-dangling[data-step="1"] .pet-tail {
    transform: rotate(14deg);
  }

  .pet-svg.is-dangling[data-step="2"] .pet-dangle-paw-a {
    transform: rotate(2deg);
  }

  .pet-svg.is-dangling[data-step="2"] .pet-dangle-paw-b {
    transform: rotate(-2deg);
  }

  .pet-svg.is-dangling[data-step="3"] .pet-dangle-paw-a {
    transform: rotate(16deg);
  }

  .pet-svg.is-dangling[data-step="3"] .pet-dangle-paw-b {
    transform: rotate(-14deg);
  }

  .pet-svg.is-dangling[data-step="3"] .pet-tail {
    transform: rotate(-13deg);
  }

  /* Discrete Shimeji side-wall climbing grip cycle (data-step driven, zero @keyframes) */
  .pet-svg.is-climbing[data-step="1"] .pet-climb-paw-a {
    transform: translate3d(0, -3px, 0) rotate(-5deg);
  }

  .pet-svg.is-climbing[data-step="1"] .pet-climb-paw-b {
    transform: translate3d(0, 1.2px, 0) rotate(-4deg);
  }

  .pet-svg.is-climbing[data-step="1"] .pet-body-group {
    transform: translate3d(0, -1.6px, 0);
  }

  .pet-pixel-svg.is-climbing[data-step="1"] .pet-climb-paw-a {
    transform: translate3d(0, -1px, 0);
  }

  .pet-pixel-svg.is-climbing[data-step="1"] .pet-climb-paw-b {
    transform: translate3d(0, 1px, 0);
  }

  .pet-pixel-svg.is-climbing[data-step="1"] .pet-body-group {
    transform: translate3d(0, -1px, 0);
  }

  .pet-svg.is-climbing[data-step="2"] .pet-climb-paw-a {
    transform: translate3d(0, -1.5px, 0) rotate(-2deg);
  }

  .pet-svg.is-climbing[data-step="2"] .pet-climb-paw-b {
    transform: translate3d(0, -0.5px, 0) rotate(0deg);
  }

  .pet-svg.is-climbing[data-step="2"] .pet-body-group {
    transform: translate3d(0, -0.8px, 0);
  }

  .pet-pixel-svg.is-climbing[data-step="2"] .pet-climb-paw-a,
  .pet-pixel-svg.is-climbing[data-step="2"] .pet-climb-paw-b,
  .pet-pixel-svg.is-climbing[data-step="2"] .pet-body-group {
    transform: translate3d(0, 0, 0);
  }

  .pet-svg.is-climbing[data-step="3"] .pet-climb-paw-b {
    transform: translate3d(0, -2.2px, 0) rotate(4deg);
  }

  .pet-pixel-svg.is-climbing[data-step="3"] .pet-climb-paw-b {
    transform: translate3d(0, -1px, 0);
  }

  /* Discrete airborne flailing fall (data-step driven, zero @keyframes) */
  .pet-svg.is-falling[data-step="1"] .pet-flail-a {
    transform: rotate(-18deg);
  }

  .pet-svg.is-falling[data-step="1"] .pet-flail-b {
    transform: rotate(18deg);
  }

  .pet-svg.is-falling[data-step="1"] .pet-ear-l,
  .pet-svg.is-falling[data-step="1"] .pet-ear-r {
    transform: rotate(-12deg);
  }

  .pet-svg.is-falling[data-step="2"] .pet-ear-l,
  .pet-svg.is-falling[data-step="2"] .pet-ear-r {
    transform: rotate(6deg);
  }

  .pet-svg.is-falling[data-step="3"] .pet-flail-a {
    transform: rotate(18deg);
  }

  .pet-svg.is-falling[data-step="3"] .pet-flail-b {
    transform: rotate(-18deg);
  }

  .pet-svg.is-falling[data-step="3"] .pet-ear-l,
  .pet-svg.is-falling[data-step="3"] .pet-ear-r {
    transform: rotate(-12deg);
  }

  /* Discrete blissful stroked petting purr sway (data-step driven, zero @keyframes) */
  .pet-svg.is-petted[data-step="1"] .pet-head {
    transform: rotate(-2.5deg) scale(1.02, 0.98);
  }

  .pet-svg.is-petted[data-step="1"] .pet-tail {
    transform: rotate(14deg);
  }

  .pet-svg.is-petted[data-step="2"] .pet-head {
    transform: rotate(0deg) scale(1.025, 0.975);
  }

  .pet-svg.is-petted[data-step="3"] .pet-head {
    transform: rotate(2.5deg) scale(1.03, 0.97);
  }

  .pet-svg.is-petted[data-step="3"] .pet-tail {
    transform: rotate(-13deg);
  }

  /* V3 Finite Emotional Animations (strictly finite so idle WebKit CPU drops to 0.0%) */

  /* Happy munching snack animation (3 finite cycles) */
  .pet-svg.is-eating .pet-body-group {
    animation: zm-pet-eat-body 320ms ease-in-out 3;
  }

  .pet-svg.is-eating .pet-head {
    animation: zm-pet-eat-head 320ms ease-in-out 3;
  }

  .pet-svg.is-eating .pet-tail {
    animation: zm-pet-tail-wag 240ms ease-in-out 3;
  }

  .pet-svg.is-eating .pet-ear-l,
  .pet-svg.is-eating .pet-ear-r {
    animation: zm-pet-ear-bounce 320ms ease-in-out 3;
  }

  /* Cute sulky puffed-cheek tilt + paw tap (2 finite cycles) */
  .pet-svg.is-pouting .pet-body-group {
    animation: zm-pet-pout-body 540ms ease-in-out 2;
  }

  .pet-svg.is-pouting .pet-head {
    animation: zm-pet-pout-head 540ms ease-in-out 2;
  }

  .pet-svg.is-pouting .pet-ear-l,
  .pet-svg.is-pouting .pet-ear-r {
    animation: zm-pet-pout-ear 540ms ease-in-out 2;
  }

  .pet-svg.is-pouting .pet-tap-paw {
    animation: zm-pet-paw-tap 270ms ease-in-out 2;
  }

  /* Joyful playful tummy roll / spin (1 finite 520ms cycle) */
  .pet-svg.is-rolling .pet-body-group {
    animation: zm-pet-roll 520ms cubic-bezier(0.34, 1.24, 0.64, 1) 1;
  }

  .pet-svg.is-rolling .pet-shadow {
    animation: zm-pet-roll-shadow 520ms ease-in-out 1;
  }

  /* Energetic greeting paw wave + ear bounce (3 finite cycles) */
  .pet-svg.is-waving .pet-body-group {
    animation: zm-pet-wave-bob 280ms ease-in-out 3;
  }

  .pet-svg.is-waving .pet-wave-paw {
    animation: zm-pet-paw-wave 280ms ease-in-out 3;
  }

  .pet-svg.is-waving .pet-ear-l,
  .pet-svg.is-waving .pet-ear-r {
    animation: zm-pet-ear-bounce 280ms ease-in-out 3;
  }

  .pet-svg.is-waving .pet-tail {
    animation: zm-pet-tail-wag 280ms ease-in-out 3;
  }

  @keyframes zm-pet-small-perk {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    28% {
      transform: translate3d(0, -2.2px, 0) scale(1.02, 1.03);
    }
    68% {
      transform: translate3d(0, -1px, 0) scale(1.01, 1.01);
    }
  }

  @keyframes zm-px-small-perk {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    30% {
      transform: translate3d(0, -1px, 0) scale(0.96, 1.07);
    }
    68% {
      transform: translate3d(0, 0, 0) scale(1.02, 0.98);
    }
  }

  @keyframes zm-pet-small-tilt {
    0%,
    100% {
      transform: rotate(0deg);
    }
    28% {
      transform: rotate(-13deg);
    }
    68% {
      transform: rotate(5deg);
    }
  }

  @keyframes zm-px-small-tilt {
    0%,
    100% {
      transform: rotate(0deg);
    }
    28% {
      transform: rotate(-8deg);
    }
    68% {
      transform: rotate(4deg);
    }
  }

  @keyframes zm-pet-small-nod {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(0, 2.2px, 0) rotate(5deg);
    }
  }

  @keyframes zm-px-small-nod {
    0%,
    100% {
      transform: scale(1, 1);
    }
    45% {
      transform: scale(1.04, 0.94);
    }
  }

  @keyframes zm-pet-small-shy {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    28% {
      transform: translate3d(-0.8px, 1.2px, 0) rotate(-6deg);
    }
    64% {
      transform: translate3d(0.8px, 0.6px, 0) rotate(5deg);
    }
  }

  @keyframes zm-px-small-shy {
    0%,
    100% {
      transform: rotate(0deg) scale(1, 1);
    }
    28% {
      transform: rotate(-4.5deg) scale(1.03, 0.97);
    }
    64% {
      transform: rotate(4.5deg) scale(0.98, 1.02);
    }
  }

  @keyframes zm-pet-small-pat {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(0, 1.4px, 0) rotate(-5deg);
    }
  }

  @keyframes zm-px-small-pat {
    0%,
    100% {
      transform: scale(1, 1);
    }
    45% {
      transform: scale(1.05, 0.95);
    }
  }

  @keyframes zm-pet-tail-wag {
    0%,
    100% {
      transform: rotate(0deg);
    }
    25% {
      transform: rotate(15deg);
    }
    75% {
      transform: rotate(-13deg);
    }
  }

  @keyframes zm-pet-ear-bounce {
    0%,
    100% {
      transform: rotate(0deg);
    }
    45% {
      transform: rotate(-12deg);
    }
    75% {
      transform: rotate(6deg);
    }
  }

  @keyframes zm-pet-paw-pat {
    0%,
    100% {
      transform: rotate(0deg);
    }
    40% {
      transform: rotate(-18deg);
    }
    70% {
      transform: rotate(10deg);
    }
  }

  @keyframes zm-pet-worried-shake {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    25% {
      transform: translate3d(-1.5px, 0, 0);
    }
    75% {
      transform: translate3d(1.5px, 0, 0);
    }
  }

  @keyframes zm-pet-type-l {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(0, -3.5px, 0) rotate(-14deg);
    }
  }

  @keyframes zm-pet-type-r {
    0%,
    100% {
      transform: translate3d(0, -3.5px, 0) rotate(14deg);
    }
    50% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
  }

  @keyframes zm-pet-type-bob {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(-1.5deg);
    }
    50% {
      transform: translate3d(0, 1.1px, 0) rotate(1.5deg);
    }
  }

  @keyframes zm-pet-eat-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    40% {
      transform: translate3d(0, 1.4px, 0) scale(1.07, 0.93);
    }
    75% {
      transform: translate3d(0, -1.2px, 0) scale(0.96, 1.05);
    }
  }

  @keyframes zm-pet-eat-head {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    42% {
      transform: translate3d(0, 1.6px, 0) rotate(-3.5deg) scale(1.06, 0.94);
    }
    76% {
      transform: translate3d(0, -1px, 0) rotate(2.5deg) scale(0.98, 1.03);
    }
  }

  @keyframes zm-pet-pout-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    30% {
      transform: translate3d(-1px, 0.8px, 0) rotate(-5.5deg) scale(1.04, 0.96);
    }
    68% {
      transform: translate3d(1px, 0.4px, 0) rotate(4deg) scale(1.03, 0.97);
    }
  }

  @keyframes zm-pet-pout-head {
    0%,
    100% {
      transform: rotate(0deg) scale(1, 1);
    }
    32% {
      transform: rotate(-7deg) scale(1.05, 0.97);
    }
    70% {
      transform: rotate(5deg) scale(1.04, 0.98);
    }
  }

  @keyframes zm-pet-pout-ear {
    0%,
    100% {
      transform: rotate(0deg);
    }
    40% {
      transform: rotate(10deg);
    }
    75% {
      transform: rotate(-6deg);
    }
  }

  @keyframes zm-pet-paw-tap {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(0, -2.6px, 0) rotate(-14deg);
    }
    80% {
      transform: translate3d(0, 0.8px, 0) rotate(6deg);
    }
  }

  @keyframes zm-pet-roll {
    0% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    18% {
      transform: translate3d(0, -5px, 0) rotate(72deg) scale(0.94, 1.06);
    }
    52% {
      transform: translate3d(0, -8px, 0) rotate(205deg) scale(1.04, 0.96);
    }
    84% {
      transform: translate3d(0, 1.4px, 0) rotate(360deg) scale(1.12, 0.88);
    }
    100% {
      transform: translate3d(0, 0, 0) rotate(360deg) scale(1, 1);
    }
  }

  @keyframes zm-pet-roll-shadow {
    0%,
    100% {
      opacity: 0.14;
      transform: scaleX(1);
    }
    50% {
      opacity: 0.06;
      transform: scaleX(0.65);
    }
  }

  @keyframes zm-pet-wave-bob {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(0, -1.8px, 0) rotate(-3deg);
    }
    75% {
      transform: translate3d(0, 0.5px, 0) rotate(2deg);
    }
  }

  @keyframes zm-pet-paw-wave {
    0%,
    100% {
      transform: rotate(0deg);
    }
    30% {
      transform: rotate(-22deg);
    }
    68% {
      transform: rotate(16deg);
    }
  }

  /* V5 Bespoke Multi-Part Habit, Alert, Scratch & Transition Animations (strictly finite, 0% idle CPU, Safari 15 safe) */

  .pet-svg.is-pickup .pet-body-group {
    animation: zm-pet-pickup 180ms cubic-bezier(0.34, 1.4, 0.64, 1) 1;
  }

  .pet-svg.is-mantling .pet-body-group {
    animation: zm-pet-mantle 340ms cubic-bezier(0.25, 0.9, 0.35, 1) 1;
  }

  /* Alert (all species: crisp startle hop strictly inside viewBox, ears flare, ! pops) */
  .pet-svg.is-alert .pup-alert-group,
  .pet-svg.is-alert .cat-alert-group {
    animation: zm-pet-alert-hop 560ms cubic-bezier(0.34, 1.45, 0.64, 1) 1;
  }

  .pet-svg.is-alert .px-alert-group {
    animation: zm-px-alert-hop 560ms steps(4, end) 1;
  }

  .pet-svg.is-alert .pet-alert-bang {
    animation: zm-pet-alert-bang 560ms cubic-bezier(0.34, 1.4, 0.64, 1) 1;
  }

  .pet-svg.is-alert .pup-alert-ear-l {
    animation: zm-pet-alert-ear-l 560ms ease-out 1;
  }

  .pet-svg.is-alert .pup-alert-ear-r {
    animation: zm-pet-alert-ear-r 560ms ease-out 1;
  }

  /* Scratch behind ear (all species: tilted head + rapid hind-leg scratching + motion ticks) */
  .pet-svg.is-scratching .pet-scratch-head {
    animation: zm-pet-scratch-head 1320ms ease-in-out 1;
  }

  .pet-svg.is-scratching .pet-scratch-leg {
    animation: zm-pet-scratch-leg 220ms ease-in-out 6;
  }

  .pet-svg.is-scratching .pet-scratch-ticks {
    animation: zm-pet-scratch-ticks 220ms ease-in-out 6;
  }

  .pet-pixel-svg.is-scratching .pet-scratch-head {
    animation: zm-px-scratch-head 1320ms steps(2, end) 1;
  }

  .pet-pixel-svg.is-scratching .pet-scratch-leg {
    animation: zm-px-scratch-leg 220ms steps(2, end) 6;
  }

  /* Cat: lick-paw (phase 1: 3 licks on raised paw with pink tongue; phase 2: paw sweeps up wiping cheek!) */
  .pet-svg.is-lick-paw .cat-lick-head {
    animation: zm-cat-lick-head 1800ms ease-in-out 1;
  }

  .pet-svg.is-lick-paw .cat-lick-paw {
    animation: zm-cat-lick-paw 1800ms ease-in-out 1;
  }

  .pet-svg.is-lick-paw .cat-lick-tongue {
    animation: zm-cat-lick-tongue 1800ms ease-in-out 1;
  }

  /* Cat: knead (TWO alternating front paws pressing deeply into soft cushion) */
  .pet-svg.is-knead .cat-knead-paw-l {
    animation: zm-cat-knead-l 480ms ease-in-out 4;
  }

  .pet-svg.is-knead .cat-knead-paw-r {
    animation: zm-cat-knead-r 480ms ease-in-out 4;
  }

  .pet-svg.is-knead .cat-knead-cushion {
    animation: zm-cat-knead-cushion 480ms ease-in-out 4;
  }

  .pet-svg.is-knead .cat-knead-body {
    animation: zm-cat-knead-body 480ms ease-in-out 4;
  }

  .pet-svg.is-knead .cat-knead-head {
    animation: zm-cat-knead-head 960ms ease-in-out 2;
  }

  /* Cat: loaf (cozy bread-loaf gentle rise & settle) */
  .pet-svg.is-loaf .cat-loaf-body {
    animation: zm-cat-loaf-body 2200ms ease-in-out 1;
  }

  .pet-svg.is-loaf .cat-loaf-head {
    animation: zm-cat-loaf-head 2200ms ease-in-out 1;
  }

  /* Cat: stretch (front low, rump high, tail raised tall, wide open yawn) */
  .pet-svg.is-stretch .pet-body-group {
    transform-origin: center bottom;
    animation: zm-pet-generic-stretch 1800ms cubic-bezier(0.4, 0, 0.2, 1) 1;
  }

  .pet-svg.is-stretch .cat-stretch-group {
    animation: zm-cat-stretch-group 1600ms cubic-bezier(0.4, 0, 0.2, 1) 1;
  }

  .pet-svg.is-stretch .cat-stretch-tail {
    animation: zm-cat-stretch-tail 1600ms ease-in-out 1;
  }

  .pet-svg.is-stretch .cat-stretch-head {
    animation: zm-cat-stretch-head 1600ms ease-in-out 1;
  }

  .pet-svg.is-stretch .cat-stretch-yawn {
    animation: zm-cat-stretch-yawn 1600ms ease-in-out 1;
  }

  /* Cat: pounce (crouch -> butt wiggle -> forward leap -> slam land, strictly inside viewBox!) */
  .pet-svg.is-pounce .cat-pounce-group {
    animation: zm-cat-pounce-group 1300ms ease-in-out 1;
  }

  .pet-svg.is-pounce .cat-pounce-tail {
    animation: zm-cat-pounce-tail 1300ms ease-in-out 1;
  }

  .pet-svg.is-pounce .cat-pounce-paws {
    animation: zm-cat-pounce-paws 1300ms ease-in-out 1;
  }

  .pet-svg.is-pounce .cat-pounce-shadow {
    animation: zm-cat-pounce-shadow 1300ms ease-in-out 1;
  }

  .pet-svg.is-pounce .cat-pounce-streaks {
    animation: zm-cat-pounce-streaks 1300ms linear 1;
  }

  .pet-svg.is-pounce .cat-pounce-impact {
    animation: zm-cat-pounce-impact 1300ms ease-out 1;
  }

  /* Cat: push-ball (swat bright coral yarn ball rolling across right!) */
  .pet-svg.is-push-ball .cat-push-paw {
    animation: zm-cat-push-paw 1800ms ease-in-out 1;
  }

  .pet-svg.is-push-ball .cat-push-head {
    animation: zm-cat-push-head 1800ms ease-in-out 1;
  }

  .pet-svg.is-push-ball .cat-push-ball {
    animation: zm-cat-push-ball 1800ms cubic-bezier(0.22, 0.85, 0.36, 1) 1;
  }

  .pet-svg.is-push-ball .cat-push-motion {
    animation: zm-cat-push-motion 1800ms ease-out 1;
  }

  /* Cat: bat-edge (swat folded sticky-note corner) */
  .pet-svg.is-bat-edge .cat-bat-paw {
    animation: zm-cat-bat-paw 480ms ease-in-out 3;
  }

  .pet-svg.is-bat-edge .cat-bat-note {
    animation: zm-cat-bat-note 480ms ease-in-out 3;
  }

  /* Cat: snub (turn head sharply away + sharp tail flick + puff) */
  .pet-svg.is-snub .cat-snub-head {
    animation: zm-cat-snub-head 1350ms ease-in-out 1;
  }

  .pet-svg.is-snub .cat-snub-tail {
    animation: zm-cat-snub-tail 1350ms ease-in-out 1;
  }

  .pet-svg.is-snub .cat-snub-puff {
    animation: zm-cat-snub-puff 1350ms ease-out 1;
  }

  /* Puppy: chase-tail (true 360° circular C-arc spin!) */
  .pet-svg.is-chase-tail .pup-chase-spin {
    animation: zm-pup-chase-spin 1600ms cubic-bezier(0.35, 0.05, 0.65, 0.95) 1;
  }

  /* Puppy: dig (fast alternating paws + pitched body + flying brown dirt clods!) */
  .pet-svg.is-dig .pup-dig-body {
    animation: zm-pup-dig-body 240ms ease-in-out 6;
  }

  .pet-svg.is-dig .pup-dig-paw-l {
    animation: zm-pup-dig-paw-l 240ms ease-in-out 6;
  }

  .pet-svg.is-dig .pup-dig-paw-r {
    animation: zm-pup-dig-paw-r 240ms ease-in-out 6;
  }

  .pet-svg.is-dig .pup-dig-tail {
    animation: zm-pet-tail-wag 180ms ease-in-out 8;
  }

  .pet-svg.is-dig .pup-dirt-1 {
    animation: zm-pup-dirt-1 540ms ease-out 2;
  }

  .pet-svg.is-dig .pup-dirt-2 {
    animation: zm-pup-dirt-2 540ms ease-out 130ms 2;
  }

  .pet-svg.is-dig .pup-dirt-3 {
    animation: zm-pup-dirt-3 500ms ease-out 240ms 2;
  }

  .pet-svg.is-dig .pup-dirt-4 {
    animation: zm-pup-dirt-4 580ms ease-out 60ms 2;
  }

  /* Puppy: wait-lie (chin on floor, paws stretched forward, slow expectant tail wag) */
  .pet-svg.is-wait-lie .pup-wait-body {
    animation: zm-pup-wait-body 2000ms ease-in-out 1;
  }

  .pet-svg.is-wait-lie .pup-wait-tail {
    animation: zm-pup-wait-tail 500ms ease-in-out 4;
  }

  /* Puppy: fetch-ball (trot back carrying ball IN MOUTH -> drop & bounce on floor!) */
  .pet-svg.is-fetch-ball .pup-fetch-runner {
    animation: zm-pup-fetch-runner 1900ms ease-in-out 1;
  }

  .pet-svg.is-fetch-ball .pup-fetch-leg-a {
    animation: zm-pup-fetch-leg-a 1900ms ease-in-out 1;
  }

  .pet-svg.is-fetch-ball .pup-fetch-leg-b {
    animation: zm-pup-fetch-leg-b 1900ms ease-in-out 1;
  }

  .pet-svg.is-fetch-ball .pup-fetch-tail {
    animation: zm-pet-tail-wag 240ms ease-in-out 7;
  }

  .pet-svg.is-fetch-ball .pup-fetch-head {
    animation: zm-pup-fetch-head 1900ms ease-in-out 1;
  }

  .pet-svg.is-fetch-ball .pup-fetch-ball {
    animation: zm-pup-fetch-ball 1900ms ease-in-out 1;
  }

  /* Puppy: greet (excited bounce strictly within bounds + alternating waving paws + sparkles) */
  .pet-svg.is-greet .pup-greet-group {
    animation: zm-pup-greet-group 420ms cubic-bezier(0.34, 1.35, 0.64, 1) 4;
  }

  .pet-svg.is-greet .pup-greet-paw-l {
    animation: zm-pup-greet-paw-l 420ms ease-in-out 4;
  }

  .pet-svg.is-greet .pup-greet-paw-r {
    animation: zm-pup-greet-paw-r 420ms ease-in-out 4;
  }

  .pet-svg.is-greet .pup-greet-ear-l {
    animation: zm-pet-ear-bounce 420ms ease-in-out 4;
  }

  .pet-svg.is-greet .pup-greet-ear-r {
    animation: zm-pet-ear-bounce 420ms ease-in-out 4;
  }

  .pet-svg.is-greet .pup-greet-tail {
    animation: zm-pet-tail-wag 210ms ease-in-out 8;
  }

  .pet-svg.is-greet .pup-greet-spark-l {
    animation: zm-pup-greet-spark 420ms ease-in-out 4;
  }

  .pet-svg.is-greet .pup-greet-spark-r {
    animation: zm-pup-greet-spark 420ms ease-in-out 210ms 3;
  }

  /* Puppy: wag habit (big vigorous sweeping tail + motion arcs) */
  .pet-svg.is-wag-habit .pup-big-wag-tail {
    animation: zm-pup-big-wag-tail 240ms ease-in-out 6;
  }

  .pet-svg.is-wag-habit .pup-wag-arcs {
    animation: zm-pup-wag-arcs 240ms ease-in-out 6;
  }

  .pet-svg.is-wag-habit .pup-wag-head {
    animation: zm-pup-wag-head 480ms ease-in-out 3;
  }

  /* Pixel handheld habits: beep, scan, charge */
  .pet-svg.is-pixel-beep .px-beep-body {
    animation: zm-px-beep-body 340ms steps(2, end) 4;
  }

  .pet-svg.is-pixel-beep .px-beep-note {
    animation: zm-px-beep-note 680ms steps(4, end) 2;
  }

  .pet-svg.is-pixel-beep .px-beep-wave {
    animation: zm-px-beep-wave 340ms steps(2, end) 4;
  }

  .pet-svg.is-pixel-scan .px-scan-glint {
    animation: zm-px-scan-glint 720ms steps(4, end) 2;
  }

  .pet-svg.is-pixel-scan .px-scan-beam {
    animation: zm-px-scan-beam 720ms steps(3, end) 2;
  }

  .pet-svg.is-pixel-scan .px-scan-dot {
    animation: zm-px-scan-dot 360ms steps(2, end) 4;
  }

  .pet-svg.is-pixel-charge .px-charge-body {
    animation: zm-px-charge-body 500ms steps(2, end) 3;
  }

  .pet-svg.is-pixel-charge .px-charge-bolt {
    animation: zm-px-charge-bolt 500ms steps(2, end) 3;
  }

  .pet-svg.is-pixel-charge .px-batt-1 {
    animation: zm-px-batt-1 1500ms steps(1, end) 1;
  }

  .pet-svg.is-pixel-charge .px-batt-2 {
    animation: zm-px-batt-2 1500ms steps(1, end) 1;
  }

  .pet-svg.is-pixel-charge .px-batt-3 {
    animation: zm-px-batt-3 1500ms steps(1, end) 1;
  }

  @keyframes zm-pet-pickup {
    0% {
      transform: scale(1.08, 0.9);
    }
    55% {
      transform: scale(0.9, 1.14) translate3d(0, -2px, 0);
    }
    100% {
      transform: scale(1, 1);
    }
  }

  @keyframes zm-pet-mantle {
    0% {
      transform: rotate(-14deg) scale(0.95, 1.05);
    }
    48% {
      transform: rotate(7deg) translate3d(0, -2.5px, 0) scale(1.05, 0.95);
    }
    100% {
      transform: rotate(0deg) scale(1, 1);
    }
  }

  @keyframes zm-pet-alert-hop {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    24% {
      transform: translate3d(0, -1.6px, 0) scale(0.97, 1.03);
    }
    56% {
      transform: translate3d(0, 0.5px, 0) scale(1.03, 0.97);
    }
  }

  @keyframes zm-px-alert-hop {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    25% {
      transform: translate3d(0, -1px, 0);
    }
    60% {
      transform: translate3d(0, 0, 0);
    }
  }

  @keyframes zm-pet-alert-bang {
    0% {
      opacity: 0;
      transform: translate3d(0, 3px, 0) scale(0.55);
    }
    28% {
      opacity: 1;
      transform: translate3d(0, -0.5px, 0) scale(1.06);
    }
    52%,
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  @keyframes zm-px-scratch-head {
    0%,
    100% {
      transform: rotate(-4deg);
    }
    50% {
      transform: rotate(-6deg);
    }
  }

  @keyframes zm-px-scratch-leg {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    50% {
      transform: translate3d(0, -2px, 0);
    }
  }

  @keyframes zm-pet-alert-ear-l {
    0%,
    100% {
      transform: rotate(0deg);
    }
    30% {
      transform: rotate(12deg);
    }
  }

  @keyframes zm-pet-alert-ear-r {
    0%,
    100% {
      transform: rotate(0deg);
    }
    30% {
      transform: rotate(-12deg);
    }
  }

  @keyframes zm-pet-scratch-head {
    0%,
    100% {
      transform: rotate(-10deg) translate3d(-1px, 0.5px, 0);
    }
    18%,
    84% {
      transform: rotate(-15deg) translate3d(-1.5px, 1px, 0);
    }
  }

  @keyframes zm-pet-scratch-leg {
    0%,
    100% {
      transform: rotate(-12deg);
    }
    50% {
      transform: rotate(14deg);
    }
  }

  @keyframes zm-pet-scratch-ticks {
    0%,
    100% {
      opacity: 0.25;
      transform: translate3d(0, 0, 0);
    }
    50% {
      opacity: 0.95;
      transform: translate3d(-1px, -1px, 0);
    }
  }

  @keyframes zm-cat-lick-head {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    12%,
    48% {
      transform: translate3d(1.6px, 2.2px, 0) rotate(9deg);
    }
    28% {
      transform: translate3d(2px, 2.8px, 0) rotate(12deg);
    }
    62%,
    86% {
      transform: translate3d(-1.4px, 0.8px, 0) rotate(-9deg);
    }
    74% {
      transform: translate3d(-2px, 1.4px, 0) rotate(-13deg);
    }
  }

  @keyframes zm-cat-lick-paw {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    14%,
    32%,
    48% {
      transform: translate3d(-1.5px, -1.2px, 0) rotate(-8deg);
    }
    23%,
    40% {
      transform: translate3d(0.4px, 1.2px, 0) rotate(5deg);
    }
    60% {
      transform: translate3d(0.5px, -7.2px, 0) rotate(18deg);
    }
    72% {
      transform: translate3d(-1.8px, -1.8px, 0) rotate(-6deg);
    }
    82% {
      transform: translate3d(0.2px, -6.8px, 0) rotate(16deg);
    }
    92% {
      transform: translate3d(-1.2px, -1px, 0) rotate(-4deg);
    }
  }

  @keyframes zm-cat-lick-tongue {
    0%,
    100% {
      opacity: 0.9;
      transform: scale(0.85, 0.7);
    }
    14%,
    32%,
    48% {
      opacity: 1;
      transform: scale(1.1, 1.22);
    }
    23%,
    40% {
      opacity: 0.85;
      transform: scale(0.85, 0.55);
    }
    56%,
    94% {
      opacity: 0;
      transform: scale(0.6, 0.2);
    }
  }

  @keyframes zm-cat-knead-l {
    0%,
    100% {
      transform: translate3d(0, 2.4px, 0) scale(1.14, 0.8);
    }
    50% {
      transform: translate3d(-1px, -7.5px, 0) rotate(-14deg) scale(0.94, 1.08);
    }
  }

  @keyframes zm-cat-knead-r {
    0%,
    100% {
      transform: translate3d(1px, -7.5px, 0) rotate(14deg) scale(0.94, 1.08);
    }
    50% {
      transform: translate3d(0, 2.4px, 0) scale(1.14, 0.8);
    }
  }

  @keyframes zm-cat-knead-cushion {
    0%,
    100% {
      transform: scale(1.03, 0.94);
    }
    50% {
      transform: scale(1.04, 0.92);
    }
  }

  @keyframes zm-cat-knead-body {
    0%,
    100% {
      transform: translate3d(-0.8px, 0.8px, 0) rotate(-1.5deg);
    }
    50% {
      transform: translate3d(0.8px, 0.8px, 0) rotate(1.5deg);
    }
  }

  @keyframes zm-cat-knead-head {
    0%,
    100% {
      transform: rotate(-3deg);
    }
    50% {
      transform: rotate(3deg);
    }
  }

  @keyframes zm-cat-loaf-body {
    0%,
    100% {
      transform: scale(1, 1);
    }
    45% {
      transform: scale(1.035, 0.965);
    }
  }

  @keyframes zm-cat-loaf-head {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    45% {
      transform: translate3d(0, 1px, 0);
    }
  }

  @keyframes zm-pet-generic-stretch {
    0%, 100% {
      transform: scale(1, 1) translate3d(0, 0, 0);
    }
    24%, 64% {
      transform: scale(1.13, 0.87) translate3d(0, 1.5px, 0);
    }
    82% {
      transform: scale(0.97, 1.05) translate3d(0, -1px, 0);
    }
  }

  @keyframes zm-cat-stretch-group {
    0%,
    100% {
      transform: scale(1, 1) translate3d(0, 0, 0);
    }
    28%,
    68% {
      transform: scale(1.06, 0.97) translate3d(1px, 0.8px, 0);
    }
  }

  @keyframes zm-cat-stretch-tail {
    0%,
    100% {
      transform: rotate(0deg);
    }
    35% {
      transform: rotate(-9deg);
    }
    70% {
      transform: rotate(7deg);
    }
  }

  @keyframes zm-cat-stretch-head {
    0%,
    100% {
      transform: rotate(0deg) translate3d(0, 0, 0);
    }
    30%,
    66% {
      transform: rotate(-7deg) translate3d(1px, 1.4px, 0);
    }
  }

  @keyframes zm-cat-stretch-yawn {
    0%,
    100% {
      transform: scale(0.5, 0.45);
    }
    30%,
    65% {
      transform: scale(1.18, 1.2);
    }
  }

  @keyframes zm-cat-pounce-group {
    0% {
      transform: translate3d(-1.5px, 1.2px, 0) scale(1.05, 0.92);
    }
    14% {
      transform: translate3d(-2px, 2.2px, 0) rotate(-4deg) scale(1.07, 0.88);
    }
    24% {
      transform: translate3d(-1px, 2.2px, 0) rotate(4deg) scale(1.07, 0.88);
    }
    35% {
      transform: translate3d(-2px, 2.4px, 0) rotate(-4deg) scale(1.08, 0.87);
    }
    54% {
      transform: translate3d(4px, -7.5px, 0) rotate(8deg) scale(0.98, 1.05);
    }
    70% {
      transform: translate3d(5.8px, -3.5px, 0) rotate(5deg) scale(1.01, 1);
    }
    82% {
      transform: translate3d(6.2px, 1.4px, 0) rotate(0deg) scale(1.08, 0.9);
    }
    100% {
      transform: translate3d(4px, 0, 0) rotate(0deg) scale(1, 1);
    }
  }

  @keyframes zm-cat-pounce-tail {
    0%,
    38% {
      transform: rotate(12deg);
    }
    18% {
      transform: rotate(-14deg);
    }
    56% {
      transform: rotate(-22deg);
    }
    100% {
      transform: rotate(0deg);
    }
  }

  @keyframes zm-cat-pounce-paws {
    0%,
    36% {
      transform: translate3d(-1px, 0.5px, 0) rotate(4deg);
    }
    54%,
    72% {
      transform: translate3d(2.5px, -2px, 0) rotate(-14deg);
    }
    84%,
    100% {
      transform: translate3d(0.5px, 0.5px, 0) rotate(0deg);
    }
  }

  @keyframes zm-cat-pounce-shadow {
    0%,
    36% {
      opacity: 0.14;
      transform: translate3d(-2px, 0, 0) scaleX(1.06);
    }
    56% {
      opacity: 0.06;
      transform: translate3d(5px, 0, 0) scaleX(0.68);
    }
    82%,
    100% {
      opacity: 0.14;
      transform: translate3d(7px, 0, 0) scaleX(1.04);
    }
  }

  @keyframes zm-cat-pounce-streaks {
    0%,
    42%,
    74%,
    100% {
      opacity: 0;
    }
    50%,
    66% {
      opacity: 0.85;
    }
  }

  @keyframes zm-cat-pounce-impact {
    0%,
    74% {
      opacity: 0;
      transform: translate3d(0, 2px, 0);
    }
    82% {
      opacity: 1;
      transform: translate3d(0, -1px, 0);
    }
    100% {
      opacity: 0.2;
      transform: translate3d(1px, -2px, 0);
    }
  }

  @keyframes zm-cat-push-paw {
    0% {
      transform: translate3d(-2px, -1px, 0) rotate(-14deg);
    }
    20% {
      transform: translate3d(-3px, -2px, 0) rotate(-22deg);
    }
    36% {
      transform: translate3d(4.5px, 0.8px, 0) rotate(12deg);
    }
    54% {
      transform: translate3d(0, -1px, 0) rotate(-10deg);
    }
    68% {
      transform: translate3d(3.5px, 0.5px, 0) rotate(8deg);
    }
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
  }

  @keyframes zm-cat-push-head {
    0%,
    24% {
      transform: rotate(-3deg);
    }
    40%,
    84% {
      transform: rotate(7deg) translate3d(1px, 0.8px, 0);
    }
    100% {
      transform: rotate(2deg);
    }
  }

  @keyframes zm-cat-push-ball {
    0%,
    28% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    50% {
      transform: translate3d(6px, -2px, 0) rotate(135deg);
    }
    68% {
      transform: translate3d(8.5px, 0, 0) rotate(200deg);
    }
    86%,
    100% {
      transform: translate3d(10px, 0, 0) rotate(260deg);
    }
  }

  @keyframes zm-cat-push-motion {
    0%,
    26%,
    84%,
    100% {
      opacity: 0;
      transform: translate3d(0, 0, 0);
    }
    42%,
    68% {
      opacity: 0.9;
      transform: translate3d(4px, 0, 0);
    }
  }

  @keyframes zm-cat-bat-paw {
    0%,
    100% {
      transform: translate3d(-1px, -2px, 0) rotate(-16deg);
    }
    45% {
      transform: translate3d(2.5px, 1px, 0) rotate(10deg);
    }
  }

  @keyframes zm-cat-bat-note {
    0%,
    35%,
    100% {
      transform: rotate(0deg);
    }
    55% {
      transform: rotate(9deg) translate3d(0.8px, 0, 0);
    }
    78% {
      transform: rotate(-3deg);
    }
  }

  @keyframes zm-cat-snub-head {
    0% {
      transform: rotate(0deg) translate3d(0, 0, 0);
    }
    20%,
    78% {
      transform: rotate(-11deg) translate3d(-2px, -0.8px, 0);
    }
    100% {
      transform: rotate(-5deg) translate3d(-1px, 0, 0);
    }
  }

  @keyframes zm-cat-snub-tail {
    0%,
    100% {
      transform: rotate(0deg);
    }
    24% {
      transform: rotate(22deg);
    }
    50% {
      transform: rotate(-16deg);
    }
    74% {
      transform: rotate(18deg);
    }
  }

  @keyframes zm-cat-snub-puff {
    0%,
    14% {
      opacity: 0;
      transform: translate3d(-2px, 2px, 0);
    }
    30%,
    78% {
      opacity: 1;
      transform: translate3d(1px, -1px, 0);
    }
    100% {
      opacity: 0.2;
      transform: translate3d(2.5px, -2.5px, 0);
    }
  }

  @keyframes zm-pup-chase-spin {
    0% {
      transform: rotate(0deg);
    }
    50% {
      transform: rotate(360deg);
    }
    100% {
      transform: rotate(720deg);
    }
  }

  @keyframes zm-pup-dig-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    50% {
      transform: translate3d(0.8px, 1.2px, 0) rotate(2.5deg);
    }
  }

  @keyframes zm-pup-dig-paw-l {
    0%,
    100% {
      transform: translate3d(2px, -2px, 0) rotate(-24deg);
    }
    50% {
      transform: translate3d(-4px, 1.5px, 0) rotate(28deg);
    }
  }

  @keyframes zm-pup-dig-paw-r {
    0%,
    100% {
      transform: translate3d(-4px, 1.5px, 0) rotate(28deg);
    }
    50% {
      transform: translate3d(2px, -2px, 0) rotate(-24deg);
    }
  }

  @keyframes zm-pup-dirt-1 {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0);
    }
    18% {
      opacity: 1;
      transform: translate3d(-7px, -13px, 0);
    }
    62% {
      opacity: 1;
      transform: translate3d(-21px, -24px, 0);
    }
    100% {
      opacity: 0;
      transform: translate3d(-31px, -10px, 0);
    }
  }

  @keyframes zm-pup-dirt-2 {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0);
    }
    20% {
      opacity: 1;
      transform: translate3d(-6px, -16px, 0);
    }
    65% {
      opacity: 1;
      transform: translate3d(-19px, -28px, 0);
    }
    100% {
      opacity: 0;
      transform: translate3d(-28px, -12px, 0);
    }
  }

  @keyframes zm-pup-dirt-3 {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0);
    }
    22% {
      opacity: 1;
      transform: translate3d(-9px, -9px, 0);
    }
    68% {
      opacity: 1;
      transform: translate3d(-24px, -17px, 0);
    }
    100% {
      opacity: 0;
      transform: translate3d(-32px, -3px, 0);
    }
  }

  @keyframes zm-pup-dirt-4 {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0);
    }
    20% {
      opacity: 1;
      transform: translate3d(-5px, -14px, 0);
    }
    64% {
      opacity: 1;
      transform: translate3d(-15px, -26px, 0);
    }
    100% {
      opacity: 0;
      transform: translate3d(-25px, -8px, 0);
    }
  }

  @keyframes zm-pup-wait-body {
    0%,
    100% {
      transform: scale(1, 1);
    }
    50% {
      transform: scale(1.02, 0.98);
    }
  }

  @keyframes zm-pup-wait-tail {
    0%,
    100% {
      transform: rotate(-14deg);
    }
    50% {
      transform: rotate(18deg);
    }
  }

  @keyframes zm-pup-fetch-runner {
    0% {
      transform: translate3d(-4px, 0, 0);
    }
    14% {
      transform: translate3d(-2.5px, -2px, 0);
    }
    28% {
      transform: translate3d(-1px, 0, 0);
    }
    42% {
      transform: translate3d(0.5px, -2px, 0);
    }
    56%,
    100% {
      transform: translate3d(2px, 0, 0);
    }
  }

  @keyframes zm-pup-fetch-leg-a {
    0%,
    56%,
    100% {
      transform: rotate(0deg);
    }
    14%,
    42% {
      transform: rotate(18deg);
    }
    28% {
      transform: rotate(-18deg);
    }
  }

  @keyframes zm-pup-fetch-leg-b {
    0%,
    56%,
    100% {
      transform: rotate(0deg);
    }
    14%,
    42% {
      transform: rotate(-18deg);
    }
    28% {
      transform: rotate(18deg);
    }
  }

  @keyframes zm-pup-fetch-head {
    0%,
    52% {
      transform: rotate(0deg) translate3d(0, 0, 0);
    }
    64%,
    74% {
      transform: rotate(14deg) translate3d(1px, 3px, 0);
    }
    88%,
    100% {
      transform: rotate(-4deg) translate3d(0, -0.5px, 0);
    }
  }

  @keyframes zm-pup-fetch-ball {
    0%,
    54% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    66% {
      transform: translate3d(3px, 18px, 0) rotate(70deg);
    }
    75% {
      transform: translate3d(4.5px, 12.5px, 0) rotate(130deg);
    }
    85%,
    100% {
      transform: translate3d(5.5px, 18px, 0) rotate(180deg);
    }
  }

  @keyframes zm-pup-greet-group {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    38% {
      transform: translate3d(0, -3.5px, 0) scale(0.97, 1.04) rotate(-2deg);
    }
    72% {
      transform: translate3d(0, 0.8px, 0) scale(1.04, 0.96) rotate(2deg);
    }
  }

  @keyframes zm-pup-greet-paw-l {
    0%,
    100% {
      transform: rotate(-16deg);
    }
    50% {
      transform: rotate(18deg);
    }
  }

  @keyframes zm-pup-greet-paw-r {
    0%,
    100% {
      transform: rotate(18deg);
    }
    50% {
      transform: rotate(-16deg);
    }
  }

  @keyframes zm-pup-greet-spark {
    0%,
    100% {
      opacity: 0.45;
      transform: translate3d(0, 1px, 0);
    }
    50% {
      opacity: 1;
      transform: translate3d(0, -1.8px, 0);
    }
  }

  @keyframes zm-pup-big-wag-tail {
    0%,
    100% {
      transform: rotate(-24deg);
    }
    50% {
      transform: rotate(24deg);
    }
  }

  @keyframes zm-pup-wag-arcs {
    0%,
    100% {
      opacity: 0.35;
    }
    50% {
      opacity: 0.95;
    }
  }

  @keyframes zm-pup-wag-head {
    0%,
    100% {
      transform: rotate(-3deg);
    }
    50% {
      transform: rotate(3deg);
    }
  }

  @keyframes zm-px-beep-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    50% {
      transform: translate3d(0, -1px, 0);
    }
  }

  @keyframes zm-px-beep-note {
    0%,
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
    50% {
      opacity: 1;
      transform: translate3d(0, -2px, 0);
    }
  }

  @keyframes zm-px-beep-wave {
    0%,
    100% {
      opacity: 0.35;
    }
    50% {
      opacity: 1;
    }
  }

  @keyframes zm-px-scan-glint {
    0% {
      transform: translate3d(0, 0, 0);
    }
    50% {
      transform: translate3d(6px, 0, 0);
    }
    100% {
      transform: translate3d(0, 0, 0);
    }
  }

  @keyframes zm-px-scan-beam {
    0%,
    100% {
      opacity: 0.45;
    }
    50% {
      opacity: 1;
    }
  }

  @keyframes zm-px-scan-dot {
    0%,
    100% {
      opacity: 0.25;
    }
    50% {
      opacity: 1;
    }
  }

  @keyframes zm-px-charge-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    50% {
      transform: translate3d(0, -1px, 0);
    }
  }

  @keyframes zm-px-charge-bolt {
    0%,
    100% {
      opacity: 0.55;
    }
    50% {
      opacity: 1;
    }
  }

  @keyframes zm-px-batt-1 {
    0%,
    100% {
      opacity: 1;
    }
  }

  @keyframes zm-px-batt-2 {
    0%,
    28% {
      opacity: 0.15;
    }
    30%,
    100% {
      opacity: 1;
    }
  }

  @keyframes zm-px-batt-3 {
    0%,
    60% {
      opacity: 0.15;
    }
    62%,
    100% {
      opacity: 1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pet-eyes {
      transition: none;
    }

    .pet-svg.is-wagging .pet-tail,
    .pet-svg.is-wagging .pet-ear-l,
    .pet-svg.is-wagging .pet-ear-r,
    .pet-svg.is-perking .pet-head,
    .pet-pixel-svg.is-perking .pet-body-group,
    .pet-svg.is-perking .pet-ear-l,
    .pet-svg.is-perking .pet-ear-r,
    .pet-svg.is-perking .pet-tail,
    .pet-svg.is-tilting .pet-head,
    .pet-pixel-svg.is-tilting .pet-body-group,
    .pet-svg.is-tilting .pet-ear-l,
    .pet-svg.is-tilting .pet-ear-r,
    .pet-svg.is-tilting .pet-tail,
    .pet-svg.is-nodding .pet-head,
    .pet-pixel-svg.is-nodding .pet-body-group,
    .pet-svg.is-nodding .pet-ear-l,
    .pet-svg.is-nodding .pet-ear-r,
    .pet-svg.is-shy .pet-head,
    .pet-pixel-svg.is-shy .pet-body-group,
    .pet-svg.is-shy .pet-tail,
    .pet-svg.is-patting .pet-pat-paw,
    .pet-svg.is-patting .pet-head,
    .pet-pixel-svg.is-patting .pet-body-group,
    .pet-svg.is-patting .pet-ear-l,
    .pet-svg.is-patting .pet-ear-r,
    .pet-svg.is-patting .pet-tail,
    .pet-svg.is-worried-shake .pet-body-group,
    .pet-svg.is-typing .pet-type-paw-l,
    .pet-svg.is-typing .pet-type-paw-r,
    .pet-svg.is-typing .pet-head,
    .pet-svg.is-typing .pet-tail,
    .pet-svg.is-eating .pet-body-group,
    .pet-svg.is-eating .pet-head,
    .pet-svg.is-eating .pet-tail,
    .pet-svg.is-eating .pet-ear-l,
    .pet-svg.is-eating .pet-ear-r,
    .pet-svg.is-pouting .pet-body-group,
    .pet-svg.is-pouting .pet-head,
    .pet-svg.is-pouting .pet-ear-l,
    .pet-svg.is-pouting .pet-ear-r,
    .pet-svg.is-pouting .pet-tap-paw,
    .pet-svg.is-rolling .pet-body-group,
    .pet-svg.is-rolling .pet-shadow,
    .pet-svg.is-waving .pet-body-group,
    .pet-svg.is-waving .pet-wave-paw,
    .pet-svg.is-waving .pet-ear-l,
    .pet-svg.is-waving .pet-ear-r,
    .pet-svg.is-waving .pet-tail,
    .pet-svg.is-typing-fast .pet-type-paw-l,
    .pet-svg.is-typing-fast .pet-type-paw-r,
    .pet-svg.is-typing-fast .pet-head,
    .pet-svg.is-typing-fast .pet-tail,
    .pet-svg.is-pickup .pet-body-group,
    .pet-svg.is-mantling .pet-body-group,
    .pet-svg.is-alert .pup-alert-group,
    .pet-svg.is-alert .cat-alert-group,
    .pet-svg.is-alert .px-alert-group,
    .pet-svg.is-alert .pet-alert-bang,
    .pet-svg.is-alert .pup-alert-ear-l,
    .pet-svg.is-alert .pup-alert-ear-r,
    .pet-svg.is-scratching .pet-scratch-head,
    .pet-svg.is-scratching .pet-scratch-leg,
    .pet-svg.is-scratching .pet-scratch-ticks,
    .pet-svg.is-lick-paw .cat-lick-head,
    .pet-svg.is-lick-paw .cat-lick-paw,
    .pet-svg.is-lick-paw .cat-lick-tongue,
    .pet-svg.is-knead .cat-knead-paw-l,
    .pet-svg.is-knead .cat-knead-paw-r,
    .pet-svg.is-knead .cat-knead-cushion,
    .pet-svg.is-knead .cat-knead-body,
    .pet-svg.is-knead .cat-knead-head,
    .pet-svg.is-loaf .cat-loaf-body,
    .pet-svg.is-loaf .cat-loaf-head,
    .pet-svg.is-stretch .pet-body-group,
    .pet-svg.is-stretch .cat-stretch-group,
    .pet-svg.is-stretch .cat-stretch-tail,
    .pet-svg.is-stretch .cat-stretch-head,
    .pet-svg.is-stretch .cat-stretch-yawn,
    .pet-svg.is-pounce .cat-pounce-group,
    .pet-svg.is-pounce .cat-pounce-tail,
    .pet-svg.is-pounce .cat-pounce-paws,
    .pet-svg.is-pounce .cat-pounce-shadow,
    .pet-svg.is-pounce .cat-pounce-streaks,
    .pet-svg.is-pounce .cat-pounce-impact,
    .pet-svg.is-push-ball .cat-push-paw,
    .pet-svg.is-push-ball .cat-push-head,
    .pet-svg.is-push-ball .cat-push-ball,
    .pet-svg.is-push-ball .cat-push-motion,
    .pet-svg.is-bat-edge .cat-bat-paw,
    .pet-svg.is-bat-edge .cat-bat-note,
    .pet-svg.is-snub .cat-snub-head,
    .pet-svg.is-snub .cat-snub-tail,
    .pet-svg.is-snub .cat-snub-puff,
    .pet-svg.is-chase-tail .pup-chase-spin,
    .pet-svg.is-dig .pup-dig-body,
    .pet-svg.is-dig .pup-dig-paw-l,
    .pet-svg.is-dig .pup-dig-paw-r,
    .pet-svg.is-dig .pup-dig-tail,
    .pet-svg.is-dig .pup-dirt-1,
    .pet-svg.is-dig .pup-dirt-2,
    .pet-svg.is-dig .pup-dirt-3,
    .pet-svg.is-dig .pup-dirt-4,
    .pet-svg.is-wait-lie .pup-wait-body,
    .pet-svg.is-wait-lie .pup-wait-tail,
    .pet-svg.is-fetch-ball .pup-fetch-runner,
    .pet-svg.is-fetch-ball .pup-fetch-leg-a,
    .pet-svg.is-fetch-ball .pup-fetch-leg-b,
    .pet-svg.is-fetch-ball .pup-fetch-tail,
    .pet-svg.is-fetch-ball .pup-fetch-head,
    .pet-svg.is-fetch-ball .pup-fetch-ball,
    .pet-svg.is-greet .pup-greet-group,
    .pet-svg.is-greet .pup-greet-paw-l,
    .pet-svg.is-greet .pup-greet-paw-r,
    .pet-svg.is-greet .pup-greet-ear-l,
    .pet-svg.is-greet .pup-greet-ear-r,
    .pet-svg.is-greet .pup-greet-tail,
    .pet-svg.is-greet .pup-greet-spark-l,
    .pet-svg.is-greet .pup-greet-spark-r,
    .pet-svg.is-wag-habit .pup-big-wag-tail,
    .pet-svg.is-wag-habit .pup-wag-arcs,
    .pet-svg.is-wag-habit .pup-wag-head,
    .pet-svg.is-pixel-beep .px-beep-body,
    .pet-svg.is-pixel-beep .px-beep-note,
    .pet-svg.is-pixel-beep .px-beep-wave,
    .pet-svg.is-pixel-scan .px-scan-glint,
    .pet-svg.is-pixel-scan .px-scan-beam,
    .pet-svg.is-pixel-scan .px-scan-dot,
    .pet-svg.is-pixel-charge .px-charge-body,
    .pet-svg.is-pixel-charge .px-charge-bolt,
    .pet-svg.is-pixel-charge .px-batt-1,
    .pet-svg.is-pixel-charge .px-batt-2,
    .pet-svg.is-pixel-charge .px-batt-3 {
      animation: none;
    }
  }
</style>
