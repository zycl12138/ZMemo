<script module lang="ts">
  // Track mounted Xiaoman instances so cached atlas bitmaps are released when the last one unmounts.
  let activeXiaomanInstances = 0;
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { PetAnim, PetPose } from '../species';
  import {
    CLIPS,
    LOAF_BLINK_FRAMES,
    MICRO_STEP_MS,
    PEEK_BLINK_DURATIONS,
    PEEK_BLINK_FRAMES,
    QUICK_BLINK_DURATIONS,
    SIT_BLINK_FRAMES,
    SLOW_KISS_BLINK_DURATIONS,
    SMOOTH_TWEEN_CLIPS,
    STAND_BLINK_FRAMES,
    TWEEN_SUBSTEP_MS,
    computeLocomotionFrameMs,
    idlePartMotionAt,
    idlePartMotionDurationMs,
    isContinuousClip,
    isInPlaceMicroAnim,
    isLocomotionClip,
    isRestClip,
    landMotionAt,
    microAnimDurationMs,
    microPartMotionAt,
    resolveClip,
    type AtlasId,
    type ClipId,
    type IdlePartMotionKind,
    type PartMotionPose,
    type RestClipId,
    type SceneInput
  } from './clips';
  import {
    collectPlanAtlases,
    planInterruptTransition,
    planTransition,
    type TransitionPlan,
    type TransitionSegment
  } from './morph';
  import {
    NEUTRAL_PART_DEFORM,
    addPartDeforms,
    isNeutralPartDeform,
    rigIdForClip,
    type PartDeformParams,
    type PartRigId
  } from './partMesh';
  import {
    drawAtlasFrame,
    drawFrameBlend,
    drawOpaqueBridge,
    drawPartDeformedBlend,
    drawPartDeformedFrame,
    evictUnusedAtlases,
    getAtlasCacheStats,
    getCachedAtlas,
    loadAtlas,
    preloadAtlases,
    releaseAllAtlases,
    type DrawTransform
  } from './renderer';

  interface Props {
    pose: PetPose;
    anim: PetAnim;
    width: number;
    height: number;
    /** Host window is dormant: hold settled frame, run zero timers. */
    paused?: boolean;
    peek?: boolean;
    /** Actual horizontal/2D movement speed in logical px/s for slip-free walk/trot cadence. */
    moveSpeed?: number;
    /** Current drag pendulum angle in degrees for swing-responsive dangle cadence. */
    dragTiltDeg?: number;
    /** True while user cursor is actively stroking Xiaoman (real-time hand-following purr). */
    petting?: boolean;
    /** Normalized local horizontal cursor bias [-1, 1] while petting (tilts head toward hand). */
    petBias?: number;
    /** Normalized local vertical cursor bias [-1, 1] while petting (negative = above head). */
    petLift?: number;
    /** Normalized local horizontal cursor look vector [-1, 1] (positive = in front of nose). */
    lookX?: number;
    /** Normalized vertical cursor look vector [-1, 1] (negative = above head). */
    lookY?: number;
    /** Reports currently displayed clip so desktop hit-testing tightens to exact cat silhouette. */
    onclipchange?: (clip: ClipId) => void;
  }

  let {
    pose,
    anim,
    width,
    height,
    paused = false,
    peek = false,
    moveSpeed,
    dragTiltDeg = 0,
    petting = false,
    petBias = 0,
    petLift = 0,
    lookX = 0,
    lookY = 0,
    onclipchange
  }: Props = $props();

  const IDLE_SIGN_MIN_MS = 4_500;
  const IDLE_SIGN_RANGE_MS = 4_000;
  const PET_STEP_MS = 45;
  const LOOK_STEP_MS = 40;
  const EVICT_IDLE_MS = 45_000;
  const EVICT_DORMANT_MS = 15_000;

  let canvas: HTMLCanvasElement | null = $state(null);
  let displayedClip = $state<ClipId>('stand');
  let transitionTag = $state<string>('');
  let loopActive = $state<boolean>(false);
  let hasQueuedScene = $state<boolean>(false);
  let livePettingActive = $state<boolean>(false);

  const scene = $derived<SceneInput>({ pose, anim, peek });
  const showBall = $derived(anim === 'push-ball' && displayedClip === 'bat_paw');
  // Square 1:1 canvas keeps 256x256 studio frames 100% undistorted.
  const canvasCssSize = $derived(Math.round(Math.max(width, height) * 1.16));
  const groundPadPx = $derived(peek ? 0 : Math.round(canvasCssSize * 0.045));
  const canvasLeftPx = $derived(Math.round((width - canvasCssSize) / 2));

  type PlayMode = 'settled' | 'transition' | 'clip' | 'micro' | 'idle-sign' | 'petting';
  type IdleSignKind =
    | 'clip'
    | 'stand-blink'
    | 'sit-blink'
    | 'loaf-blink'
    | 'peek-blink'
    | IdlePartMotionKind;

  interface ActiveTransitionState {
    fromClip: ClipId | '_live_';
    toClip: ClipId;
    plan: TransitionPlan;
    segIdx: number;
    stepIdx: number;
    bridgeSnapReady: boolean;
  }

  // Strictly non-reactive engine state (zero Svelte reactivity overhead; 100% discrete setTimeout!)
  let mode: PlayMode = 'settled';
  let curClip: ClipId | null = null;
  let curAtlas: AtlasId = 'stand_idle';
  let curFrame = 0;
  let curClipStepIdx = 0;
  let curClipSubStep = 0;
  let curScene: SceneInput = { pose: 'sit', anim: 'none', peek: false };
  let curSpeed: number | undefined = undefined;
  let curDragTiltDeg = 0;
  let curWidth = 140;
  let lastReportedClip: ClipId | null = null;
  let lastRestClip: RestClipId = 'stand';

  let activeTransition: ActiveTransitionState | null = null;
  let pendingScene: SceneInput | null = null;
  let loadingTargetClip: ClipId | null = null;
  let microAnim: PetAnim = 'none';
  let microElapsedMs = 0;
  let idleSignKind: IdleSignKind = 'clip';
  let idleSignVariant: -1 | 1 = 1;
  let idleSignStep = 0;
  let idleSignElapsedMs = 0;
  let idleBlinkDurations: readonly number[] = QUICK_BLINK_DURATIONS;
  let idleBlinkDoublePending = false;

  // Real-time near-cursor anatomical look-up spring state (0 timers once converged!)
  let targetLookX = 0;
  let targetLookY = 0;
  let curLookX = 0;
  let curLookY = 0;
  let lookTimer: ReturnType<typeof setTimeout> | undefined;

  // Real-time hand-following live petting state
  let curPetting = false;
  let curPetBias = 0;
  let curPetLift = 0;
  let petBlend = 0;
  let petSmoothedBias = 0;
  let petSmoothedLift = 0;
  let petPhaseMs = 0;
  let petNuzzleMix = 0;
  let petNuzzleTarget: 0 | 1 = 1;
  let petAtlas: AtlasId = 'blink_purr';
  let petFrames: readonly [number, number, number, number] = [4, 5, 6, 7];

  let snapA: HTMLCanvasElement | null = null;
  let stepTimer: ReturnType<typeof setTimeout> | undefined;
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  let evictTimer: ReturnType<typeof setTimeout> | undefined;
  let evictTimerFast = false;
  let loadSeq = 0;
  let reducedMotion = false;
  let isPaused = false;
  let destroyed = false;

  function isDormant(): boolean {
    return destroyed || isPaused || (typeof document !== 'undefined' && document.hidden);
  }

  function isImmediateInterruptClip(clip: ClipId): boolean {
    return (
      clip === 'dangle' ||
      clip === 'airborne' ||
      clip === 'climb' ||
      clip === 'peek' ||
      clip === 'walk' ||
      clip === 'trot'
    );
  }

  function isFiniteActionClip(clip: ClipId | null, s: SceneInput): boolean {
    if (!clip || isRestClip(clip) || clip === 'sleep') return false;
    return !isContinuousClip(clip, s);
  }

  function isRestSettleScene(s: SceneInput): boolean {
    if (s.anim !== 'none') return false;
    const clip = resolveClip(s, lastRestClip);
    return isRestClip(clip) || clip === 'sleep';
  }

  function scenesEqual(a: SceneInput, b: SceneInput): boolean {
    return a.pose === b.pose && a.anim === b.anim && a.peek === b.peek;
  }

  function setPendingScene(next: SceneInput | null): void {
    pendingScene = next;
    hasQueuedScene = next !== null;
  }

  function flushPendingScene(): boolean {
    if (!pendingScene || isDormant()) {
      setPendingScene(null);
      return false;
    }
    const next = pendingScene;
    setPendingScene(null);
    void applySceneChange(next, false);
    return true;
  }

  function clearStepTimer(): void {
    if (stepTimer !== undefined) {
      clearTimeout(stepTimer);
      stepTimer = undefined;
    }
    loopActive = false;
  }

  function clearIdleTimer(): void {
    if (idleTimer !== undefined) {
      clearTimeout(idleTimer);
      idleTimer = undefined;
    }
  }

  function clearLookTimer(): void {
    if (lookTimer !== undefined) {
      clearTimeout(lookTimer);
      lookTimer = undefined;
    }
  }

  function clearEvictTimer(): void {
    if (evictTimer !== undefined) {
      clearTimeout(evictTimer);
      evictTimer = undefined;
    }
    evictTimerFast = false;
  }

  function clearAllTimers(): void {
    clearStepTimer();
    clearIdleTimer();
    clearLookTimer();
    clearEvictTimer();
  }

  function clearSnapA(): void {
    if (snapA) {
      snapA.width = 0;
      snapA.height = 0;
      snapA = null;
    }
  }

  function captureLiveToSnapA(): boolean {
    if (!canvas || canvas.width <= 0 || canvas.height <= 0) return false;
    if (!snapA) snapA = document.createElement('canvas');
    if (snapA.width !== canvas.width || snapA.height !== canvas.height) {
      snapA.width = canvas.width;
      snapA.height = canvas.height;
    }
    const ctx = snapA.getContext('2d');
    if (!ctx) return false;
    ctx.clearRect(0, 0, snapA.width, snapA.height);
    ctx.drawImage(canvas, 0, 0, snapA.width, snapA.height);
    return true;
  }

  function activeAtlasSet(): Set<AtlasId> {
    const keep = new Set<AtlasId>(['stand_idle', 'sleep', 'blink_purr']);
    keep.add(curAtlas);
    if (curClip) keep.add(CLIPS[curClip].atlas);
    if (activeTransition) {
      for (const a of collectPlanAtlases(activeTransition.plan, activeTransition.toClip)) {
        keep.add(a);
      }
    }
    return keep;
  }

  function scheduleAtlasEviction(fast = false): void {
    if (destroyed) return;
    if (evictTimer !== undefined) {
      if (!fast || evictTimerFast) return;
      clearEvictTimer();
    }
    evictTimerFast = fast;
    const delay = fast ? EVICT_DORMANT_MS : EVICT_IDLE_MS;
    evictTimer = setTimeout(() => {
      evictTimer = undefined;
      evictTimerFast = false;
      if (destroyed) return;
      evictUnusedAtlases(activeAtlasSet(), fast ? 0 : EVICT_IDLE_MS - 1000);
    }, delay);
  }

  function clampRange(v: number, lo: number, hi: number): number {
    return v < lo ? lo : v > hi ? hi : v;
  }

  function computeLookDeform(rigId: PartRigId, lx: number, ly: number): PartDeformParams {
    if (Math.abs(lx) < 0.01 && Math.abs(ly) < 0.01) {
      return NEUTRAL_PART_DEFORM;
    }
    if (rigId === 'peek') {
      return {
        headTiltDeg: clampRange(lx * 6.2, -7.5, 7.5),
        headDx: clampRange(lx * 0.016, -0.018, 0.018),
        headDy: clampRange(ly * 0.017, -0.02, 0.014),
        earLTwitch: clampRange(
          (lx < -0.1 ? -lx * 0.36 : 0) + (ly < -0.15 ? -ly * 0.22 : 0),
          0,
          0.58
        ),
        earRTwitch: clampRange(
          (lx > 0.1 ? lx * 0.36 : 0) + (ly < -0.15 ? -ly * 0.22 : 0),
          0,
          0.58
        ),
        tailSway: 0,
        tailLift: 0,
        breathe: 0
      };
    }
    return {
      headTiltDeg: clampRange(ly * 6.0 - lx * 1.8, -7.8, 7.2),
      headDx: clampRange(lx * 0.014, -0.015, 0.016),
      headDy: clampRange(ly * 0.016, -0.018, 0.014),
      earLTwitch: clampRange(
        (lx < -0.15 ? (-lx - 0.15) * 0.55 : 0) + (ly < -0.2 ? (-ly - 0.2) * 0.22 : 0),
        0,
        0.65
      ),
      earRTwitch: clampRange(
        (lx > 0.15 ? (lx - 0.15) * 0.45 : 0) + (ly < -0.2 ? (-ly - 0.2) * 0.28 : 0),
        0,
        0.65
      ),
      tailSway: 0,
      tailLift: clampRange(-ly * 0.18, 0, 0.22),
      breathe: 0
    };
  }

  function canApplyCursorLook(): boolean {
    if (isDormant() || reducedMotion || !curClip) return false;
    if (curScene.pose === 'sleep' || curClip === 'sleep') return false;
    return rigIdForClip(curClip) !== null;
  }

  function currentLookDeformForRig(rigId: PartRigId): PartDeformParams {
    if (!canApplyCursorLook()) return NEUTRAL_PART_DEFORM;
    return computeLookDeform(rigId, curLookX, curLookY);
  }

  function drawCurrentStatic(transform?: DrawTransform): void {
    if (!canvas) return;
    const img = getCachedAtlas(curAtlas);
    if (!img) return;
    drawAtlasFrame(canvas, curAtlas, img, curFrame, transform);
  }

  function drawCurrentWithLook(): void {
    if (!canvas) return;
    const img = getCachedAtlas(curAtlas);
    if (!img) return;
    const rig = canApplyCursorLook() ? rigIdForClip(curClip) : null;
    if (rig) {
      const lookDeform = computeLookDeform(rig, curLookX, curLookY);
      if (!isNeutralPartDeform(lookDeform)) {
        drawPartDeformedFrame(canvas, curAtlas, img, curFrame, rig, lookDeform);
        return;
      }
    }
    drawAtlasFrame(canvas, curAtlas, img, curFrame);
  }

  function ensureLookStep(): void {
    if (lookTimer !== undefined) return;
    if (mode !== 'settled' || !canApplyCursorLook()) return;
    if (
      Math.abs(targetLookX - curLookX) <= 0.008 &&
      Math.abs(targetLookY - curLookY) <= 0.008
    ) {
      return;
    }
    lookTimer = setTimeout(stepCursorLook, LOOK_STEP_MS);
  }

  function stepCursorLook(): void {
    lookTimer = undefined;
    if (mode !== 'settled' || !canApplyCursorLook() || !canvas) {
      return;
    }
    curLookX += (targetLookX - curLookX) * 0.34;
    curLookY += (targetLookY - curLookY) * 0.34;

    const settled =
      Math.abs(targetLookX - curLookX) < 0.01 &&
      Math.abs(targetLookY - curLookY) < 0.01;
    if (settled) {
      curLookX = targetLookX;
      curLookY = targetLookY;
    }

    drawCurrentWithLook();

    if (!settled) {
      lookTimer = setTimeout(stepCursorLook, LOOK_STEP_MS);
    }
  }

  function drawPartMotion(
    atlas: AtlasId,
    baseFrame: number,
    rig: PartRigId | null,
    motion: PartMotionPose
  ): void {
    if (!canvas) return;
    let useAtlas = atlas;
    let frame = baseFrame;
    if (motion.frameOverride !== undefined) {
      if (motion.atlasOverride && getCachedAtlas(motion.atlasOverride)) {
        useAtlas = motion.atlasOverride;
        frame = motion.frameOverride;
      } else if (!motion.atlasOverride) {
        frame = motion.frameOverride;
      }
    }
    const img = getCachedAtlas(useAtlas);
    if (!img) return;
    if (rig && !isNeutralPartDeform(motion.deform)) {
      drawPartDeformedFrame(canvas, useAtlas, img, frame, rig, motion.deform);
      return;
    }
    drawAtlasFrame(canvas, useAtlas, img, frame);
  }

  function drawLandTransform(
    atlas: AtlasId,
    baseFrame: number,
    motion: ReturnType<typeof landMotionAt>
  ): void {
    if (!canvas) return;
    const img = getCachedAtlas(atlas);
    if (!img) return;
    drawAtlasFrame(canvas, atlas, img, baseFrame, {
      scaleX: motion.scaleX,
      scaleY: motion.scaleY,
      rotateDeg: motion.rotateDeg,
      dxPx: motion.dxFrac * canvas.width,
      dyPx: motion.dyFrac * canvas.height
    });
  }

  function resolvePettingRig(clip: ClipId): {
    atlas: AtlasId;
    frames: readonly [number, number, number, number];
  } | null {
    if (clip === 'stand') {
      if (getCachedAtlas('blink_purr')) {
        return { atlas: 'blink_purr', frames: [0, 1, 2, 3] };
      }
      if (getCachedAtlas('stand_idle')) {
        return { atlas: 'stand_idle', frames: [0, 3, 4, 4] };
      }
      return null;
    }
    if (clip === 'sit' || clip === 'pet_purr') {
      if (getCachedAtlas('blink_purr')) {
        return { atlas: 'blink_purr', frames: [4, 5, 6, 7] };
      }
      return null;
    }
    if (clip === 'loaf') {
      if (getCachedAtlas('sleep')) {
        return { atlas: 'sleep', frames: [2, 3, 4, 5] };
      }
      return null;
    }
    if (clip === 'peek') {
      if (getCachedAtlas('peek')) {
        return { atlas: 'peek', frames: [0, 0, 2, 1] };
      }
      return null;
    }
    return null;
  }

  function canEnterLivePetting(): boolean {
    if (isDormant() || reducedMotion || !curClip) return false;
    if (curScene.pose === 'sleep' || curClip === 'sleep') return false;
    if (
      curClip !== 'stand' &&
      curClip !== 'sit' &&
      curClip !== 'loaf' &&
      curClip !== 'peek' &&
      curClip !== 'pet_purr'
    ) {
      return false;
    }
    if (mode === 'petting') return true;
    if (mode === 'settled' || mode === 'idle-sign' || mode === 'micro') return true;
    return mode === 'clip' && (curClip === 'stand' || curClip === 'peek' || curClip === 'pet_purr');
  }

  function startLivePetting(): void {
    if (!curClip || !canEnterLivePetting()) return;
    const rig = resolvePettingRig(curClip);
    if (!rig) return;
    clearStepTimer();
    clearIdleTimer();
    clearLookTimer();
    activeTransition = null;
    transitionTag = '';
    petAtlas = rig.atlas;
    petFrames = rig.frames;
    if (mode !== 'petting') {
      petPhaseMs = 0;
      petBlend = Math.max(petBlend, 0.08);
      petNuzzleMix = 0;
      petNuzzleTarget = 1;
      petSmoothedBias = curPetBias * 0.4;
      petSmoothedLift = curPetLift * 0.4;
    }
    mode = 'petting';
    livePettingActive = true;
    loopActive = true;
    stepLivePetting();
  }

  function stepLivePetting(): void {
    stepTimer = undefined;
    if (isDormant() || mode !== 'petting' || !curClip || !canvas) {
      livePettingActive = false;
      petBlend = 0;
      clearStepTimer();
      return;
    }

    const img = getCachedAtlas(petAtlas);
    if (!img) {
      livePettingActive = false;
      petBlend = 0;
      settleNow();
      return;
    }

    if (curPetting) {
      petBlend = Math.min(1, petBlend + PET_STEP_MS / 190);
    } else if (petNuzzleMix > 0.01) {
      // Return cleanly from tilted nuzzle (`F7`) to upright closed (`F6`) in ~90ms before opening eyes
      petNuzzleMix = Math.max(0, petNuzzleMix - 0.5);
    } else {
      petBlend = Math.max(0, petBlend - PET_STEP_MS / 210);
      if (petBlend <= 0.01) {
        livePettingActive = false;
        petBlend = 0;
        petNuzzleMix = 0;
        settleNow();
        return;
      }
    }

    petSmoothedBias += (curPetBias - petSmoothedBias) * 0.28;
    petSmoothedLift += (curPetLift - petSmoothedLift) * 0.24;
    petPhaseMs += PET_STEP_MS;

    const breathe = Math.sin((petPhaseMs / 1450) * Math.PI * 2);
    const purrHum = Math.sin((petPhaseMs / 360) * Math.PI * 2);
    const upLift = Math.max(0, -petSmoothedLift);
    const rig: PartRigId = rigIdForClip(curClip) ?? 'sit';

    // Pure anatomical head-nuzzle + chest-purr + happy tail-swish (paws 100% floor-pinned!)
    const petDeform: PartDeformParams = {
      headTiltDeg: clampRange(
        (-3.2 * upLift + petSmoothedBias * 5.2 + breathe * 1.35) * petBlend,
        -8.2,
        8.2
      ),
      headDx: clampRange(petSmoothedBias * 0.015 * petBlend, -0.02, 0.02),
      headDy: clampRange(
        (-0.013 * upLift + 0.004 * (1 - upLift) + purrHum * 0.002) * petBlend,
        -0.02,
        0.018
      ),
      earLTwitch: clampRange(
        (0.22 + 0.16 * Math.max(0, -petSmoothedBias)) * petBlend,
        0,
        0.65
      ),
      earRTwitch: clampRange(
        (0.22 + 0.16 * Math.max(0, petSmoothedBias)) * petBlend,
        0,
        0.65
      ),
      tailSway: clampRange(Math.sin((petPhaseMs / 920) * Math.PI * 2) * 0.78 * petBlend, -1, 1),
      tailLift: clampRange((0.46 + 0.22 * breathe) * petBlend, -1, 1),
      breathe: clampRange((0.62 * breathe + 0.2 * purrHum) * petBlend, -1, 1)
    };

    const [fOpen, fHalf, fClosed, fNuzzle] = petFrames;
    if (petBlend < 0.36) {
      const t = petBlend / 0.36;
      curAtlas = petAtlas;
      curFrame = t < 0.5 ? fOpen : fHalf;
      drawPartDeformedBlend(canvas, petAtlas, img, fOpen, fHalf, t, rig, petDeform);
    } else if (petBlend < 0.72) {
      const t = (petBlend - 0.36) / 0.36;
      curAtlas = petAtlas;
      curFrame = t < 0.5 ? fHalf : fClosed;
      drawPartDeformedBlend(canvas, petAtlas, img, fHalf, fClosed, t, rig, petDeform);
    } else {
      // Hold razor-sharp single-photo `fClosed` (0.0) or `fNuzzle` (1.0) with snappy ~90ms crossover
      // so head/ear silhouette never lingers as a double-exposure ghost!
      if (curPetting) {
        const cycleMs = petPhaseMs % 1500;
        const activeHand = Math.abs(petSmoothedBias) > 0.22 || upLift > 0.2;
        petNuzzleTarget = activeHand || cycleMs < 950 ? 1 : 0;
        if (petNuzzleTarget === 1) {
          petNuzzleMix = Math.min(1, petNuzzleMix + 0.5);
        } else {
          petNuzzleMix = Math.max(0, petNuzzleMix - 0.5);
        }
      }
      curAtlas = petAtlas;
      curFrame = petNuzzleMix >= 0.5 ? fNuzzle : fClosed;
      drawPartDeformedBlend(canvas, petAtlas, img, fClosed, fNuzzle, petNuzzleMix, rig, petDeform);
    }

    stepTimer = setTimeout(stepLivePetting, PET_STEP_MS);
  }

  function scheduleIdleSign(): void {
    clearIdleTimer();
    if (isDormant() || reducedMotion || !curClip) return;
    if (curScene.pose === 'sleep' || curClip === 'sleep') return;
    if (curClip !== 'stand' && curClip !== 'sit' && curClip !== 'loaf' && curClip !== 'peek') {
      return;
    }
    idleTimer = setTimeout(
      () => {
        idleTimer = undefined;
        if (
          isDormant() ||
          reducedMotion ||
          mode !== 'settled' ||
          !curClip ||
          curScene.pose === 'sleep' ||
          curClip === 'sleep'
        ) {
          return;
        }
        startIdleSign();
      },
      IDLE_SIGN_MIN_MS + Math.random() * IDLE_SIGN_RANGE_MS
    );
  }

  function settleNow(skipRedraw = false): void {
    clearStepTimer();
    clearLookTimer();
    activeTransition = null;
    transitionTag = '';
    curClipSubStep = 0;
    livePettingActive = false;
    petBlend = 0;
    petNuzzleMix = 0;
    mode = 'settled';
    if (curClip) {
      const def = CLIPS[curClip];
      curAtlas = def.atlas;
      curFrame = def.settleFrame;
      displayedClip = curClip;
      if (!skipRedraw) drawCurrentWithLook();
    }
    if (pendingScene && !isDormant()) {
      flushPendingScene();
      return;
    }
    if (curPetting && canEnterLivePetting()) {
      startLivePetting();
      return;
    }
    const sleeping = curScene.pose === 'sleep' || curClip === 'sleep';
    if (isDormant() || sleeping) {
      clearIdleTimer();
      scheduleAtlasEviction(true);
    } else {
      ensureLookStep();
      scheduleIdleSign();
      scheduleAtlasEviction(false);
    }
  }

  function startIdleSign(): void {
    if (!curClip || isDormant()) return;
    clearIdleTimer();
    clearLookTimer();
    idleBlinkDoublePending = false;
    idleSignVariant = Math.random() < 0.5 ? -1 : 1;
    idleBlinkDurations =
      Math.random() < 0.18 ? SLOW_KISS_BLINK_DURATIONS : QUICK_BLINK_DURATIONS;

    if (curClip === 'stand') {
      const roll = Math.random();
      if (getCachedAtlas('blink_purr') && roll < 0.46) {
        mode = 'idle-sign';
        idleSignKind = 'stand-blink';
        idleSignStep = 0;
        idleBlinkDoublePending =
          idleBlinkDurations === QUICK_BLINK_DURATIONS && Math.random() < 0.2;
        loopActive = true;
        stepIdleSign();
        return;
      }
      if (roll < 0.68) {
        mode = 'idle-sign';
        idleSignKind = 'idle-tail-breathe';
        idleSignElapsedMs = 0;
        loopActive = true;
        stepIdleSign();
        return;
      }
      if (roll < 0.82) {
        mode = 'idle-sign';
        idleSignKind = 'idle-ear-twitch';
        idleSignElapsedMs = 0;
        loopActive = true;
        stepIdleSign();
        return;
      }
      if (getCachedAtlas('stand_idle') && roll < 0.91) {
        mode = 'idle-sign';
        idleSignKind = 'clip';
        idleSignStep = 0;
        loopActive = true;
        stepIdleSign();
        return;
      }
      mode = 'idle-sign';
      idleSignKind = 'sit-curious';
      idleSignElapsedMs = 0;
      loopActive = true;
      stepIdleSign();
      return;
    }

    if (curClip === 'peek') {
      if (!getCachedAtlas('peek')) {
        scheduleIdleSign();
        return;
      }
      const roll = Math.random();
      mode = 'idle-sign';
      if (roll < 0.46) {
        idleSignKind = 'peek-blink';
        idleSignStep = 0;
      } else if (roll < 0.68) {
        idleSignKind = 'idle-ear-twitch';
        idleSignElapsedMs = 0;
      } else if (roll < 0.86) {
        idleSignKind = 'sit-curious';
        idleSignElapsedMs = 0;
      } else {
        idleSignKind = 'clip';
        idleSignStep = 0;
      }
      loopActive = true;
      stepIdleSign();
      return;
    }

    if (curClip === 'loaf') {
      const roll = Math.random();
      mode = 'idle-sign';
      if (getCachedAtlas('sleep') && roll < 0.48) {
        idleSignKind = 'loaf-blink';
        idleSignStep = 0;
        idleBlinkDoublePending =
          idleBlinkDurations === QUICK_BLINK_DURATIONS && Math.random() < 0.18;
      } else if (roll < 0.72) {
        idleSignKind = 'idle-tail-breathe';
        idleSignElapsedMs = 0;
      } else if (roll < 0.88) {
        idleSignKind = 'idle-ear-twitch';
        idleSignElapsedMs = 0;
      } else {
        idleSignKind = 'sit-curious';
        idleSignElapsedMs = 0;
      }
      loopActive = true;
      stepIdleSign();
      return;
    }

    if (curClip === 'sit') {
      const roll = Math.random();
      mode = 'idle-sign';
      if (getCachedAtlas('blink_purr') && roll < 0.46) {
        idleSignKind = 'sit-blink';
        idleSignStep = 0;
        idleBlinkDoublePending =
          idleBlinkDurations === QUICK_BLINK_DURATIONS && Math.random() < 0.2;
      } else if (roll < 0.68) {
        idleSignKind = 'idle-tail-breathe';
        idleSignElapsedMs = 0;
      } else if (roll < 0.84) {
        idleSignKind = 'idle-ear-twitch';
        idleSignElapsedMs = 0;
      } else {
        idleSignKind = 'sit-curious';
        idleSignElapsedMs = 0;
      }
      loopActive = true;
      stepIdleSign();
    }
  }

  function stepIdleSign(): void {
    stepTimer = undefined;
    if (isDormant() || mode !== 'idle-sign' || !curClip) {
      clearStepTimer();
      return;
    }

    // Keep cursor look-up smoothly tracking during idle signs with zero extra timers
    curLookX += (targetLookX - curLookX) * 0.28;
    curLookY += (targetLookY - curLookY) * 0.28;
    if (Math.abs(targetLookX - curLookX) < 0.01) curLookX = targetLookX;
    if (Math.abs(targetLookY - curLookY) < 0.01) curLookY = targetLookY;

    if (idleSignKind === 'stand-blink' || idleSignKind === 'sit-blink' || idleSignKind === 'loaf-blink') {
      const frames =
        idleSignKind === 'stand-blink'
          ? STAND_BLINK_FRAMES
          : idleSignKind === 'sit-blink'
            ? SIT_BLINK_FRAMES
            : LOAF_BLINK_FRAMES;
      const atlas: AtlasId = idleSignKind === 'loaf-blink' ? 'sleep' : 'blink_purr';
      if (idleSignStep >= frames.length) {
        if (idleBlinkDoublePending) {
          idleBlinkDoublePending = false;
          idleSignStep = 0;
          stepTimer = setTimeout(stepIdleSign, 130);
          return;
        }
        settleNow();
        return;
      }
      curAtlas = atlas;
      curFrame = frames[idleSignStep] ?? frames[0];
      drawCurrentWithLook();
      const dur = idleBlinkDurations[idleSignStep] ?? 42;
      idleSignStep += 1;
      stepTimer = setTimeout(stepIdleSign, dur);
      return;
    }

    if (idleSignKind === 'peek-blink') {
      if (idleSignStep >= PEEK_BLINK_FRAMES.length) {
        settleNow();
        return;
      }
      curAtlas = 'peek';
      curFrame = PEEK_BLINK_FRAMES[idleSignStep] ?? 0;
      drawCurrentWithLook();
      const dur = PEEK_BLINK_DURATIONS[idleSignStep] ?? 45;
      idleSignStep += 1;
      stepTimer = setTimeout(stepIdleSign, dur);
      return;
    }

    if (idleSignKind === 'clip') {
      const def = CLIPS[curClip];
      if (idleSignStep >= def.frames.length) {
        settleNow();
        return;
      }
      curAtlas = def.atlas;
      curFrame = def.frames[idleSignStep] ?? def.settleFrame;
      drawCurrentStatic();
      const dur = def.durations[idleSignStep] ?? 160;
      idleSignStep += 1;
      stepTimer = setTimeout(stepIdleSign, dur);
      return;
    }

    const totalMs = idlePartMotionDurationMs(idleSignKind);
    if (idleSignElapsedMs >= totalMs) {
      settleNow();
      return;
    }
    const def = CLIPS[curClip];
    const rig = rigIdForClip(curClip);
    let deform = idlePartMotionAt(idleSignKind, idleSignElapsedMs, idleSignVariant);
    if (rig) {
      const lookDeform = currentLookDeformForRig(rig);
      if (!isNeutralPartDeform(lookDeform)) {
        deform = addPartDeforms(deform, lookDeform);
      }
    }
    drawPartMotion(def.atlas, def.settleFrame, rig, { deform });
    idleSignElapsedMs += MICRO_STEP_MS;
    stepTimer = setTimeout(stepIdleSign, MICRO_STEP_MS);
  }

  function startMicroReaction(animKind: PetAnim): void {
    if (!curClip) return;
    clearStepTimer();
    clearIdleTimer();
    clearLookTimer();
    activeTransition = null;
    transitionTag = '';

    const def = CLIPS[curClip];
    curAtlas = def.atlas;
    curFrame = def.settleFrame;
    displayedClip = curClip;

    if (isDormant() || (reducedMotion && animKind !== 'type')) {
      settleNow();
      return;
    }

    mode = 'micro';
    microAnim = animKind;
    microElapsedMs = 0;
    loopActive = true;
    stepMicroReaction();
  }

  function stepMicroReaction(): void {
    stepTimer = undefined;
    if (isDormant() || mode !== 'micro' || !curClip) {
      clearStepTimer();
      return;
    }
    const def = CLIPS[curClip];
    const dur = microAnimDurationMs(microAnim);
    if (microAnim !== 'type' && microElapsedMs >= dur) {
      settleNow();
      return;
    }
    if (microAnim === 'land') {
      // Genuine foot-anchored downward landing cushion
      drawLandTransform(def.atlas, def.settleFrame, landMotionAt(microElapsedMs));
    } else {
      const rig = rigIdForClip(curClip);
      const motion = microPartMotionAt(microAnim, curClip, microElapsedMs);
      drawPartMotion(def.atlas, def.settleFrame, rig, motion);
    }
    microElapsedMs += MICRO_STEP_MS;
    stepTimer = setTimeout(stepMicroReaction, MICRO_STEP_MS);
  }

  function startClipPlayback(clip: ClipId, startIdx = 0, playEvenIfRest = true): void {
    clearStepTimer();
    clearIdleTimer();
    clearLookTimer();
    activeTransition = null;
    transitionTag = '';

    const def = CLIPS[clip];
    curClip = clip;
    curAtlas = def.atlas;
    displayedClip = clip;

    const continuous = isContinuousClip(clip, curScene);
    const locomotionStopped =
      isLocomotionClip(clip) && curSpeed !== undefined && Number.isFinite(curSpeed) && curSpeed <= 1;
    const climbPaused = clip === 'climb' && !continuous;
    if (isDormant() || locomotionStopped || climbPaused || (reducedMotion && !continuous)) {
      curFrame = def.settleFrame;
      settleNow();
      return;
    }

    // Single-frame rest clips (`sit`, `loaf`) settle immediately (0 timers!) unless an in-place micro anim is active
    if (def.frames.length <= 1 && !continuous) {
      curFrame = def.settleFrame;
      if (isInPlaceMicroAnim(curScene.anim)) {
        startMicroReaction(curScene.anim);
      } else {
        settleNow();
      }
      return;
    }

    // If entering rest clip (`stand` / `peek`) with an in-place micro-reaction, run the micro-reaction directly
    if ((clip === 'stand' || clip === 'peek') && isInPlaceMicroAnim(curScene.anim)) {
      curFrame = def.settleFrame;
      startMicroReaction(curScene.anim);
      return;
    }

    if (!playEvenIfRest && !continuous) {
      curFrame = def.settleFrame;
      settleNow();
      return;
    }

    mode = 'clip';
    curClipStepIdx = Math.max(0, Math.min(def.frames.length - 1, startIdx));
    curClipSubStep = 0;
    loopActive = true;
    stepClipPlayback();
  }

  function stepClipPlayback(): void {
    stepTimer = undefined;
    if (isDormant() || mode !== 'clip' || !curClip) {
      clearStepTimer();
      return;
    }

    const def = CLIPS[curClip];
    const continuous = isContinuousClip(curClip, curScene);

    if (curClipStepIdx >= def.frames.length) {
      if (continuous) {
        curClipStepIdx = 0;
        curClipSubStep = 0;
      } else {
        settleNow();
        return;
      }
    }

    curAtlas = def.atlas;
    curFrame = def.frames[curClipStepIdx] ?? def.settleFrame;

    const baseMs = def.durations[curClipStepIdx] ?? 160;
    const waitMs =
      curClip === 'walk' || curClip === 'trot'
        ? computeLocomotionFrameMs(curClip, baseMs, curSpeed, curWidth)
        : curClip === 'dangle'
          ? Math.round(
              Math.max(135, Math.min(275, 255 - Math.min(18, Math.abs(curDragTiltDeg)) * 6.5))
            )
          : baseMs;

    // Sub-frame opaque-overlap optical micro-tweening for slow expressive clips (~18-20fps, 0 rAF)
    const nextIdx =
      curClipStepIdx + 1 < def.frames.length
        ? curClipStepIdx + 1
        : continuous
          ? 0
          : -1;
    const nextFrame = nextIdx >= 0 ? (def.frames[nextIdx] ?? curFrame) : curFrame;
    const img = getCachedAtlas(def.atlas);

    if (
      !reducedMotion &&
      SMOOTH_TWEEN_CLIPS.has(curClip) &&
      waitMs >= 115 &&
      nextFrame !== curFrame &&
      img &&
      canvas
    ) {
      const subCount = Math.min(4, Math.max(2, Math.round(waitMs / TWEEN_SUBSTEP_MS)));
      const subMs = Math.max(30, Math.round(waitMs / subCount));
      const u = curClipSubStep / subCount;
      const blendT = curClipSubStep === 0 ? 0 : Math.max(0, (u - 0.28) / 0.72);
      if (curClip === 'pet_purr') {
        const chestBreath = Math.sin(Math.PI * u) * 0.35;
        drawPartDeformedBlend(canvas, def.atlas, img, curFrame, nextFrame, blendT, 'sit', {
          ...NEUTRAL_PART_DEFORM,
          breathe: chestBreath
        });
      } else {
        const breathe = Math.sin(Math.PI * u) * 0.0045;
        const transform: DrawTransform | undefined =
          curClip === 'belly_roll'
            ? { scaleX: 1 + breathe, scaleY: 1 - breathe }
            : undefined;
        drawFrameBlend(canvas, def.atlas, img, curFrame, nextFrame, blendT, transform);
      }

      curClipSubStep += 1;
      if (curClipSubStep < subCount) {
        stepTimer = setTimeout(stepClipPlayback, subMs);
        return;
      }

      curClipSubStep = 0;
      curClipStepIdx += 1;
      stepTimer = setTimeout(stepClipPlayback, subMs);
      return;
    }

    drawCurrentStatic();
    curClipSubStep = 0;
    curClipStepIdx += 1;

    // For finite non-looping clips, settle cleanly after showing the final frame
    if (!continuous && curClipStepIdx >= def.frames.length) {
      stepTimer = setTimeout(() => {
        stepTimer = undefined;
        if (isDormant() || mode !== 'clip') return;
        settleNow();
      }, waitMs);
      return;
    }

    stepTimer = setTimeout(stepClipPlayback, waitMs);
  }

  function startTransition(fromClip: ClipId | '_live_', toClip: ClipId, plan: TransitionPlan): void {
    clearStepTimer();
    clearIdleTimer();
    clearLookTimer();

    if (plan.segments.length === 0 || isDormant()) {
      if (plan.skipsTargetPlay) {
        curClip = toClip;
        curAtlas = CLIPS[toClip].atlas;
        curFrame = CLIPS[toClip].settleFrame;
        displayedClip = toClip;
        settleNow();
      } else {
        startClipPlayback(toClip, plan.targetStartIdx, true);
      }
      return;
    }

    mode = 'transition';
    activeTransition = {
      fromClip,
      toClip,
      plan,
      segIdx: 0,
      stepIdx: 0,
      bridgeSnapReady: false
    };
    displayedClip = toClip;
    transitionTag = `${fromClip}->${toClip}`;
    loopActive = true;
    stepTransition();
  }

  function advanceTransitionSegment(tr: ActiveTransitionState): void {
    tr.segIdx += 1;
    tr.stepIdx = 0;
    tr.bridgeSnapReady = false;
    if (tr.segIdx >= tr.plan.segments.length) {
      const destClip = tr.toClip;
      const skips = tr.plan.skipsTargetPlay;
      const startIdx = tr.plan.targetStartIdx;
      activeTransition = null;
      transitionTag = '';
      if (skips) {
        curClip = destClip;
        curAtlas = CLIPS[destClip].atlas;
        curFrame = CLIPS[destClip].settleFrame;
        displayedClip = destClip;
        settleNow();
      } else if (
        pendingScene &&
        !isDormant() &&
        !(isFiniteActionClip(destClip, curScene) && isRestSettleScene(pendingScene))
      ) {
        // Transition finished into a rest clip (or user requested a new action): hand off via full
        // pose-graph transition instead of cutting mid-transition.
        const destDef = CLIPS[destClip];
        curClip = destClip;
        curAtlas = destDef.atlas;
        curFrame = destDef.frames[startIdx] ?? destDef.settleFrame;
        displayedClip = destClip;
        mode = 'settled';
        flushPendingScene();
      } else {
        startClipPlayback(destClip, startIdx, true);
      }
      return;
    }
    stepTransition();
  }

  function stepTransition(): void {
    stepTimer = undefined;
    const tr = activeTransition;
    if (isDormant() || mode !== 'transition' || !tr) {
      clearStepTimer();
      return;
    }

    const seg: TransitionSegment | undefined = tr.plan.segments[tr.segIdx];
    if (!seg) {
      advanceTransitionSegment(tr);
      return;
    }

    if (seg.kind === 'frames') {
      if (tr.stepIdx >= seg.frames.length) {
        advanceTransitionSegment(tr);
        return;
      }
      const frame = seg.frames[tr.stepIdx] ?? 0;
      const img = getCachedAtlas(seg.atlas);
      if (img && canvas) {
        curAtlas = seg.atlas;
        curFrame = frame;
        drawAtlasFrame(canvas, seg.atlas, img, frame);
      }
      tr.stepIdx += 1;
      if (tr.stepIdx >= seg.frames.length) {
        stepTimer = setTimeout(() => {
          stepTimer = undefined;
          if (activeTransition === tr && mode === 'transition' && !isDormant()) {
            advanceTransitionSegment(tr);
          }
        }, seg.frameMs);
      } else {
        stepTimer = setTimeout(stepTransition, seg.frameMs);
      }
      return;
    }

    // Optical opaque-overlap 2D bridge segment
    const imgB = getCachedAtlas(seg.toAtlas);
    if (!imgB || !canvas) {
      advanceTransitionSegment(tr);
      return;
    }

    if (!tr.bridgeSnapReady) {
      if (!captureLiveToSnapA()) {
        // Canvas wasn't painted yet -> draw target frame directly
        curAtlas = seg.toAtlas;
        curFrame = seg.toFrame;
        drawAtlasFrame(canvas, seg.toAtlas, imgB, seg.toFrame);
        advanceTransitionSegment(tr);
        return;
      }
      tr.bridgeSnapReady = true;
    }

    const totalSteps = Math.max(1, seg.steps);
    const stepMs = Math.max(16, Math.round(seg.durationMs / totalSteps));
    const stepNum = tr.stepIdx + 1;
    const progress = stepNum / totalSteps;

    if (stepNum >= totalSteps) {
      curAtlas = seg.toAtlas;
      curFrame = seg.toFrame;
      drawAtlasFrame(canvas, seg.toAtlas, imgB, seg.toFrame);
      // Hand off smoothly to next segment or destination clip after one final beat
      const hasMoreSegments = tr.segIdx + 1 < tr.plan.segments.length;
      if (hasMoreSegments) {
        stepTimer = setTimeout(() => {
          stepTimer = undefined;
          if (activeTransition === tr && mode === 'transition' && !isDormant()) {
            advanceTransitionSegment(tr);
          }
        }, stepMs);
      } else {
        advanceTransitionSegment(tr);
      }
      return;
    }

    if (snapA) {
      drawOpaqueBridge(canvas, snapA, imgB, seg.toAtlas, seg.toFrame, progress, seg.style);
    }
    tr.stepIdx += 1;
    stepTimer = setTimeout(stepTransition, stepMs);
  }

  async function applySceneChange(nextScene: SceneInput, forceSnap = false): Promise<void> {
    if (destroyed || !canvas) return;
    const dormant = isDormant();
    const targetClip = resolveClip(nextScene, lastRestClip);
    const immediate = isImmediateInterruptClip(targetClip);

    // 1. First mount, forced snap, or dormant/hidden -> draw target directly with zero transition
    if (!curClip || forceSnap || dormant) {
      setPendingScene(null);
      loadingTargetClip = null;
      curScene = nextScene;
      if (isRestClip(targetClip)) {
        lastRestClip = targetClip;
      }
      const seq = ++loadSeq;
      const targetDef = CLIPS[targetClip];
      try {
        await loadAtlas(targetDef.atlas);
        if (destroyed || seq !== loadSeq) return;
        curClip = targetClip;
        curAtlas = targetDef.atlas;
        displayedClip = targetClip;
        activeTransition = null;
        transitionTag = '';

        const sleeping = nextScene.pose === 'sleep' || targetClip === 'sleep';
        if (dormant || reducedMotion) {
          curFrame = targetDef.settleFrame;
          settleNow();
          if (typeof document !== 'undefined' && document.hidden) {
            clearEvictTimer();
            evictUnusedAtlases(activeAtlasSet(), 0);
          }
          return;
        }
        if (sleeping) {
          // On initial mount/snap while already asleep, show settled curled sleep (0 timers!)
          curFrame = targetDef.settleFrame;
          settleNow();
          return;
        }
        if (isInPlaceMicroAnim(nextScene.anim) && (isRestClip(targetClip) || targetClip === 'peek')) {
          startMicroReaction(nextScene.anim);
          return;
        }
        // On first mount or snap into a rest pose, settle cleanly (for stand/peek, play 1 welcoming cycle if not forced)
        startClipPlayback(targetClip, 0, !forceSnap);
      } catch (err) {
        console.error('[ZMemo] xiaoman atlas failed to load:', err);
      }
      return;
    }

    // 1b. While real-time hand-following petting is active, keep it smooth when Rust acknowledges
    //     the stroke (`pet_purr`) or sends a neutral rest update; only break out for a genuinely new
    //     action (e.g. `belly_roll` streak reward, `walk`, `dangle`, `sleep`, etc.).
    if (mode === 'petting' && curPetting && !immediate) {
      if (
        targetClip === 'pet_purr' ||
        (isRestSettleScene(nextScene) && (targetClip === curClip || isRestClip(targetClip)))
      ) {
        curScene = nextScene;
        if (isRestClip(targetClip)) {
          lastRestClip = targetClip;
        }
        return;
      }
      livePettingActive = false;
      petBlend = 0;
      petNuzzleMix = 0;
    }

    // 2. Graceful Finish-Then-Transition Queue:
    //    Non-urgent scene changes NEVER chop an in-flight finite action clip, finite micro-reaction,
    //    or active pose-graph transition in half. They wait for the current action/transition to
    //    reach its natural final frame and then transition cleanly via full `planTransition`.
    if (!immediate && !reducedMotion) {
      // Async atlas preload in flight for a finite action clip when a rest settle arrives early
      if (
        loadingTargetClip &&
        !isRestClip(loadingTargetClip) &&
        loadingTargetClip !== 'sleep' &&
        isRestSettleScene(nextScene)
      ) {
        setPendingScene(nextScene);
        return;
      }

      if (mode === 'transition' && activeTransition) {
        if (
          activeTransition.toClip === targetClip &&
          scenesEqual(nextScene, curScene) &&
          pendingScene === null
        ) {
          return;
        }
        setPendingScene(nextScene);
        return;
      }

      if (mode === 'clip' && isFiniteActionClip(curClip, curScene)) {
        if (scenesEqual(nextScene, curScene)) {
          return;
        }
        setPendingScene(nextScene);
        return;
      }

      if (mode === 'micro' && microAnim !== 'type') {
        if (scenesEqual(nextScene, curScene)) {
          return;
        }
        if (targetClip === curClip && nextScene.anim === 'none' && pendingScene === null) {
          // Let the active micro-reaction finish cleanly back to neutral before settling
          curScene = nextScene;
          return;
        }
        setPendingScene(nextScene);
        return;
      }
    }

    if (immediate) {
      setPendingScene(null);
    }

    const prevScene = curScene;
    curScene = nextScene;
    if (isRestClip(targetClip)) {
      lastRestClip = targetClip;
    }

    // 3. Same clip while NOT transitioning -> handle in-place micro-reactions or calm stay
    if (mode !== 'transition' && curClip === targetClip) {
      loadSeq += 1;
      loadingTargetClip = null;
      const animChanged = prevScene.anim !== nextScene.anim || prevScene.pose !== nextScene.pose;
      if (!animChanged) return;

      if (isInPlaceMicroAnim(nextScene.anim) && (isRestClip(targetClip) || targetClip === 'peek')) {
        startMicroReaction(nextScene.anim);
        return;
      }

      if (nextScene.anim === 'none' && mode === 'micro') {
        settleNow();
        return;
      }

      if (
        nextScene.anim === 'none' &&
        isContinuousClip(targetClip, prevScene) &&
        !isContinuousClip(targetClip, nextScene)
      ) {
        settleNow();
        return;
      }

      // Replay finite action clip if re-triggered with a fresh non-none anim
      if (nextScene.anim !== 'none' && !isRestClip(targetClip) && targetClip !== 'sleep') {
        startClipPlayback(targetClip, 0, true);
        return;
      }

      if (nextScene.pose === 'sleep' || targetClip === 'sleep') {
        settleNow();
      }
      return;
    }

    // 4. Clip changed (or urgent physical interrupt) -> preload route atlases and run pose-graph plan!
    const seq = ++loadSeq;
    loadingTargetClip = targetClip;
    const isInterrupting = mode === 'transition' && activeTransition !== null;
    if (isInterrupting && activeTransition?.toClip === targetClip) {
      loadingTargetClip = null;
      return;
    }

    const plan = isInterrupting
      ? planInterruptTransition(targetClip, reducedMotion)
      : planTransition(curClip, curFrame, targetClip, reducedMotion);

    const neededAtlases = collectPlanAtlases(plan, targetClip);
    try {
      await preloadAtlases(neededAtlases);
      if (destroyed || seq !== loadSeq) return;
      loadingTargetClip = null;

      const fromTag: ClipId | '_live_' =
        mode === 'transition' ? '_live_' : curClip ?? '_live_';
      startTransition(fromTag, targetClip, plan);
    } catch (err) {
      loadingTargetClip = null;
      console.error('[ZMemo] xiaoman transition atlas failed to load:', err);
    }
  }

  // Sync dragTiltDeg non-reactively for swing-responsive dangle cadence
  $effect(() => {
    curDragTiltDeg = Number.isFinite(dragTiltDeg) ? dragTiltDeg : 0;
  });

  // Sync live hand-following petting state non-reactively (0 timers when not petting!)
  $effect(() => {
    const nextPetting = Boolean(petting);
    const nextBias = Number.isFinite(petBias) ? Math.max(-1, Math.min(1, petBias)) : 0;
    const nextLift = Number.isFinite(petLift) ? Math.max(-1, Math.min(1, petLift)) : 0;
    untrack(() => {
      curPetBias = nextBias;
      curPetLift = nextLift;
      const prevPetting = curPetting;
      curPetting = nextPetting;
      if (nextPetting && mode !== 'petting' && canEnterLivePetting()) {
        startLivePetting();
      } else if (!nextPetting && prevPetting && mode === 'petting') {
        // `stepLivePetting` will ramp `petBlend` smoothly down to 0 and settle with 0 timers.
      }
    });
  });

  // Sync near-cursor anatomical look-up target non-reactively (0 timers when cursor stops!)
  $effect(() => {
    const nextLx = Number.isFinite(lookX) ? clampRange(lookX, -1, 1) : 0;
    const nextLy = Number.isFinite(lookY) ? clampRange(lookY, -1, 1) : 0;
    untrack(() => {
      targetLookX = nextLx;
      targetLookY = nextLy;
      if (mode === 'settled' && canApplyCursorLook()) {
        ensureLookStep();
      }
    });
  });

  // Notify host whenever Xiaoman's displayed clip changes so silhouette hit regions stay tight
  $effect(() => {
    const clip = displayedClip;
    untrack(() => {
      if (clip !== lastReportedClip) {
        lastReportedClip = clip;
        onclipchange?.(clip);
      }
    });
  });

  // Keep moveSpeed & width synced non-reactively without interrupting playback!
  // Mirror PetSvgLayer's moveSpeed <= 1 locomotion pause so zero timers run while halted in walk/trot.
  $effect(() => {
    const nextSpeed = moveSpeed;
    const nextWidth = width;
    untrack(() => {
      const prevSpeed = curSpeed;
      curSpeed = nextSpeed;
      curWidth = nextWidth;
      if (!curClip || !isLocomotionClip(curClip) || mode === 'transition' || isDormant()) return;
      const nowStopped = nextSpeed !== undefined && Number.isFinite(nextSpeed) && nextSpeed <= 1;
      const wasStopped = prevSpeed !== undefined && Number.isFinite(prevSpeed) && prevSpeed <= 1;
      if (nowStopped && mode === 'clip') {
        curFrame = CLIPS[curClip].settleFrame;
        settleNow();
      } else if (!nowStopped && (wasStopped || mode === 'settled')) {
        startClipPlayback(curClip, 0, true);
      }
    });
  });

  // Keep backing canvas crisp at square 1:1 DPR without resetting active playback.
  $effect(() => {
    const el = canvas;
    const cssSize = canvasCssSize;
    if (!el) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const px = Math.max(1, Math.round(cssSize * dpr));
    if (el.width !== px || el.height !== px) {
      el.width = px;
      el.height = px;
      untrack(() => {
        if (mode !== 'transition') {
          drawCurrentWithLook();
        }
      });
    }
  });

  // React to scene / paused changes cleanly.
  $effect(() => {
    const nextScene = scene;
    const nextPaused = paused;
    const el = canvas;
    if (!el) return;
    untrack(() => {
      const wasPaused = isPaused;
      isPaused = nextPaused;
      if (nextPaused) {
        clearStepTimer();
        clearIdleTimer();
        clearLookTimer();
        curLookX = 0;
        curLookY = 0;
        scheduleAtlasEviction(true);
        void applySceneChange(nextScene, true);
        return;
      }
      if (wasPaused && !nextPaused) {
        void applySceneChange(nextScene, true);
        return;
      }
      void applySceneChange(nextScene, false);
    });
  });

  onMount(() => {
    destroyed = false;
    activeXiaomanInstances += 1;
    const media = window.matchMedia('(prefers-reduced-motion: reduce)');
    reducedMotion = media.matches;

    const onMedia = (): void => {
      reducedMotion = media.matches;
      void applySceneChange(curScene, true);
    };
    const onVisibility = (): void => {
      if (document.hidden) {
        setPendingScene(null);
        loadingTargetClip = null;
        clearStepTimer();
        clearIdleTimer();
        clearLookTimer();
        clearEvictTimer();
        curLookX = 0;
        curLookY = 0;
        activeTransition = null;
        transitionTag = '';
        livePettingActive = false;
        petBlend = 0;
        petNuzzleMix = 0;
        mode = 'settled';
        evictUnusedAtlases(activeAtlasSet(), 0);
      } else if (!isPaused) {
        void applySceneChange(curScene, true);
      }
    };

    media.addEventListener('change', onMedia);
    document.addEventListener('visibilitychange', onVisibility);
    // Warm the core blink/purr sheet asynchronously so first blink & first pet stroke have 0ms delay.
    void loadAtlas('blink_purr').catch(() => {});

    // Dev-only read-only diagnostics hook (tree-shaken in production build!)
    if (import.meta.env.DEV) {
      const w = window as unknown as Record<string, unknown>;
      w.__zmemoXiaomanDebug = {
        getAtlasCacheStats,
        evictUnusedAtlases: () => evictUnusedAtlases(activeAtlasSet(), 0),
        releaseAllAtlases,
        getState: () => ({
          mode,
          curClip,
          curAtlas,
          curFrame,
          displayedClip,
          transitionTag,
          loopActive,
          livePettingActive,
          idleSignKind,
          hasPendingScene: pendingScene !== null,
          hasStepTimer: stepTimer !== undefined,
          hasIdleTimer: idleTimer !== undefined,
          hasLookTimer: lookTimer !== undefined,
          hasEvictTimer: evictTimer !== undefined
        })
      };
    }

    return () => {
      destroyed = true;
      setPendingScene(null);
      loadingTargetClip = null;
      clearAllTimers();
      clearSnapA();
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
      }
      media.removeEventListener('change', onMedia);
      document.removeEventListener('visibilitychange', onVisibility);
      activeXiaomanInstances = Math.max(0, activeXiaomanInstances - 1);
      if (activeXiaomanInstances === 0) {
        releaseAllAtlases();
      }
    };
  });
</script>

<span
  class="xiaoman"
  style={`width:${width}px;height:${height}px;`}
  data-clip={displayedClip}
  data-transition={transitionTag || undefined}
  data-active={loopActive ? 'true' : 'false'}
  data-petting={livePettingActive ? 'true' : undefined}
  data-queued={hasQueuedScene ? 'true' : undefined}
  aria-hidden="true"
>
  <canvas
    bind:this={canvas}
    style={`width:${canvasCssSize}px;height:${canvasCssSize}px;left:${canvasLeftPx}px;bottom:${-groundPadPx}px;`}
  ></canvas>
  {#if showBall}
    <svg class="yarn" viewBox="0 0 20 20" width={width * 0.17} height={width * 0.17}>
      <circle cx="10" cy="10" r="9" fill="#d9788a" />
      <path
        d="M2.5 7 C7 4 13 4 17.5 7 M1.6 11 C7 7.5 13 7.5 18.4 11 M3.5 15 C8 11.5 12 11.5 16.5 15 M6 2.2 C4 8 5 14 9 18.6 M13 1.8 C16 7 15.5 13 12 18.6"
        fill="none"
        stroke="#f3b9c3"
        stroke-width="1.1"
        stroke-linecap="round"
      />
    </svg>
  {/if}
</span>

<style>
  .xiaoman {
    position: relative;
    display: block;
    flex: none;
  }

  canvas {
    position: absolute;
    bottom: 0;
    max-width: none;
    pointer-events: none;
  }

  .yarn {
    position: absolute;
    right: -4%;
    bottom: 1%;
    pointer-events: none;
    animation: xiaoman-yarn 1.45s ease-out both;
  }

  @keyframes xiaoman-yarn {
    0%,
    24% {
      transform: translateX(0) rotate(0);
      opacity: 1;
    }
    85% {
      transform: translateX(150%) rotate(420deg);
      opacity: 1;
    }
    100% {
      transform: translateX(165%) rotate(450deg);
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .yarn {
      animation: none;
    }
  }
</style>
