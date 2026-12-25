<script module lang="ts">
  // Track mounted Xiaoman instances so cached atlas bitmaps are released when the last one unmounts.
  let activeXiaomanInstances = 0;
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { PetAnim, PetPose } from '../species';
  import {
    CLIPS,
    IDLE_BREATHE_DURATION_MS,
    LOAF_SLOW_BLINK_DURATIONS,
    LOAF_SLOW_BLINK_FRAMES,
    MICRO_STEP_MS,
    SIT_CURIOUS_DURATION_MS,
    computeLocomotionFrameMs,
    idleBreatheMotionAt,
    isContinuousClip,
    isInPlaceMicroAnim,
    isLocomotionClip,
    isRestClip,
    microAnimDurationMs,
    microMotionAt,
    resolveClip,
    sitCuriousMotionAt,
    type AtlasId,
    type ClipId,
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
    drawAtlasFrame,
    drawOpaqueBridge,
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
    onclipchange
  }: Props = $props();

  const IDLE_SIGN_MIN_MS = 12_000;
  const IDLE_SIGN_RANGE_MS = 8_000;
  const EVICT_IDLE_MS = 45_000;
  const EVICT_DORMANT_MS = 15_000;

  let canvas: HTMLCanvasElement | null = $state(null);
  let displayedClip = $state<ClipId>('stand');
  let transitionTag = $state<string>('');
  let loopActive = $state<boolean>(false);
  let hasQueuedScene = $state<boolean>(false);

  const scene = $derived<SceneInput>({ pose, anim, peek });
  const showBall = $derived(anim === 'push-ball' && displayedClip === 'bat_paw');
  // Square 1:1 canvas keeps 256x256 studio frames 100% undistorted.
  const canvasCssSize = $derived(Math.round(Math.max(width, height) * 1.16));
  const groundPadPx = $derived(peek ? 0 : Math.round(canvasCssSize * 0.045));
  const canvasLeftPx = $derived(Math.round((width - canvasCssSize) / 2));

  type PlayMode = 'settled' | 'transition' | 'clip' | 'micro' | 'idle-sign';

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
  let idleSignKind: 'clip' | 'loaf-blink' | 'breathe' | 'sit-curious' = 'clip';
  let idleSignStep = 0;
  let idleSignElapsedMs = 0;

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
    const keep = new Set<AtlasId>(['stand_idle', 'sleep']);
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

  function drawCurrentStatic(transform?: DrawTransform): void {
    if (!canvas) return;
    const img = getCachedAtlas(curAtlas);
    if (!img) return;
    drawAtlasFrame(canvas, curAtlas, img, curFrame, transform);
  }

  function drawMicroTransform(
    atlas: AtlasId,
    baseFrame: number,
    motion: ReturnType<typeof microMotionAt>
  ): void {
    if (!canvas) return;
    const img = getCachedAtlas(atlas);
    if (!img) return;
    const frame = motion.frameOverride !== undefined ? motion.frameOverride : baseFrame;
    drawAtlasFrame(canvas, atlas, img, frame, {
      scaleX: motion.scaleX,
      scaleY: motion.scaleY,
      rotateDeg: motion.rotateDeg,
      dxPx: motion.dxFrac * canvas.width,
      dyPx: motion.dyFrac * canvas.height
    });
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
    activeTransition = null;
    transitionTag = '';
    mode = 'settled';
    if (curClip) {
      const def = CLIPS[curClip];
      curAtlas = def.atlas;
      curFrame = def.settleFrame;
      displayedClip = curClip;
      if (!skipRedraw) drawCurrentStatic();
    }
    if (pendingScene && !isDormant()) {
      flushPendingScene();
      return;
    }
    const sleeping = curScene.pose === 'sleep' || curClip === 'sleep';
    if (isDormant() || sleeping) {
      clearIdleTimer();
      scheduleAtlasEviction(true);
    } else {
      scheduleIdleSign();
      scheduleAtlasEviction(false);
    }
  }

  function startIdleSign(): void {
    if (!curClip || isDormant()) return;
    clearIdleTimer();
    if (curClip === 'stand' || curClip === 'peek') {
      const def = CLIPS[curClip];
      if (!getCachedAtlas(def.atlas)) {
        scheduleIdleSign();
        return;
      }
      mode = 'idle-sign';
      idleSignKind = 'clip';
      idleSignStep = 0;
      loopActive = true;
      stepIdleSign();
      return;
    }
    if (curClip === 'loaf') {
      mode = 'idle-sign';
      if (getCachedAtlas('sleep') && Math.random() < 0.65) {
        idleSignKind = 'loaf-blink';
        idleSignStep = 0;
      } else {
        idleSignKind = 'breathe';
        idleSignElapsedMs = 0;
      }
      loopActive = true;
      stepIdleSign();
      return;
    }
    if (curClip === 'sit') {
      mode = 'idle-sign';
      idleSignKind = Math.random() < 0.55 ? 'sit-curious' : 'breathe';
      idleSignElapsedMs = 0;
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
    if (idleSignKind === 'clip') {
      const def = CLIPS[curClip];
      if (idleSignStep >= def.frames.length) {
        settleNow();
        return;
      }
      curAtlas = def.atlas;
      curFrame = def.frames[idleSignStep] ?? def.settleFrame;
      drawCurrentStatic();
      const dur = def.durations[idleSignStep] ?? 220;
      idleSignStep += 1;
      stepTimer = setTimeout(stepIdleSign, dur);
      return;
    }

    if (idleSignKind === 'loaf-blink') {
      if (idleSignStep >= LOAF_SLOW_BLINK_FRAMES.length) {
        settleNow();
        return;
      }
      curAtlas = 'sleep';
      curFrame = LOAF_SLOW_BLINK_FRAMES[idleSignStep] ?? 2;
      drawCurrentStatic();
      const dur = LOAF_SLOW_BLINK_DURATIONS[idleSignStep] ?? 160;
      idleSignStep += 1;
      stepTimer = setTimeout(stepIdleSign, dur);
      return;
    }

    const totalMs =
      idleSignKind === 'sit-curious' ? SIT_CURIOUS_DURATION_MS : IDLE_BREATHE_DURATION_MS;
    if (idleSignElapsedMs >= totalMs) {
      settleNow();
      return;
    }
    const motion =
      idleSignKind === 'sit-curious'
        ? sitCuriousMotionAt(idleSignElapsedMs)
        : idleBreatheMotionAt(idleSignElapsedMs);
    const def = CLIPS[curClip];
    drawMicroTransform(def.atlas, def.settleFrame, motion);
    idleSignElapsedMs += MICRO_STEP_MS;
    stepTimer = setTimeout(stepIdleSign, MICRO_STEP_MS);
  }

  function startMicroReaction(animKind: PetAnim): void {
    if (!curClip) return;
    clearStepTimer();
    clearIdleTimer();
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
    const motion = microMotionAt(microAnim, curClip, microElapsedMs);
    drawMicroTransform(def.atlas, def.settleFrame, motion);
    microElapsedMs += MICRO_STEP_MS;
    stepTimer = setTimeout(stepMicroReaction, MICRO_STEP_MS);
  }

  function startClipPlayback(clip: ClipId, startIdx = 0, playEvenIfRest = true): void {
    clearStepTimer();
    clearIdleTimer();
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
      } else {
        settleNow();
        return;
      }
    }

    curAtlas = def.atlas;
    curFrame = def.frames[curClipStepIdx] ?? def.settleFrame;
    drawCurrentStatic();

    const baseMs = def.durations[curClipStepIdx] ?? 160;
    const waitMs =
      curClip === 'walk' || curClip === 'trot'
        ? computeLocomotionFrameMs(curClip, baseMs, curSpeed, curWidth)
        : curClip === 'dangle'
          ? Math.round(
              Math.max(135, Math.min(275, 255 - Math.min(18, Math.abs(curDragTiltDeg)) * 6.5))
            )
          : baseMs;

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
          drawCurrentStatic();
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
        clearEvictTimer();
        activeTransition = null;
        transitionTag = '';
        mode = 'settled';
        evictUnusedAtlases(activeAtlasSet(), 0);
      } else if (!isPaused) {
        void applySceneChange(curScene, true);
      }
    };

    media.addEventListener('change', onMedia);
    document.addEventListener('visibilitychange', onVisibility);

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
          hasPendingScene: pendingScene !== null,
          hasStepTimer: stepTimer !== undefined,
          hasIdleTimer: idleTimer !== undefined,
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
