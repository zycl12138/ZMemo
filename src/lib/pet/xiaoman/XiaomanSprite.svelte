<script module lang="ts">
  // Track mounted Xiaoman instances so shared WebGL1 GPU resources are released when the last one unmounts.
  let activeXiaomanInstances = 0;
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { PetAnim, PetPose } from '../species';
  import {
    CLIPS,
    GROUND_Y,
    IDLE_SECONDS,
    WALK_COMPACT_FRAME,
    WALK_COMPACT_FRAMES,
    WALK_FRAME_COUNT,
    computeWalkCadenceHz,
    dampMotion,
    defaultMotion,
    idleMotionAt,
    isContinuous,
    isLocomotionClip,
    isRestClip,
    motionAt,
    resolveClip,
    sceneSettleSeconds,
    type ClipId,
    type IdleKind,
    type Motion,
    type RestClipId,
    type SceneInput
  } from './clips';
  import {
    CLIP_KEYPOINTS,
    cloneKeypoints,
    easeInOutSine,
    hopDurationMs,
    interpolateKeypoints,
    pairTpsLambda,
    planClipRoute,
    rotateStandTailKeypoints,
    standDroopFactor,
    standDroopTargetDeg,
    useTightOuterBlend,
    type KeypointSet
  } from './morph';
  import {
    drawClip,
    drawMeshMorph,
    getCachedClip,
    getVramEstimate,
    isWalkFramesReady,
    loadClip,
    loadWalkFrames,
    releaseWalkTextures,
    releaseXiaomanGpuResources,
    type LoadedClip
  } from './renderer';

  interface Props {
    pose: PetPose;
    anim: PetAnim;
    width: number;
    height: number;
    /** Host window is dormant: hold a still photo, run no frames and no timers. */
    paused?: boolean;
    peek?: boolean;
    /** Actual horizontal/2D movement speed in logical px/s for slip-free walk/trot cadence. */
    moveSpeed?: number;
  }

  let { pose, anim, width, height, paused = false, peek = false, moveSpeed }: Props = $props();

  // The photo canvas is 1.3x the sprite box so a raised tail or paw is never cut off.
  const OVERSCAN = 1.3;
  const SETTLE_FRAME_MS = 1000 / 28;
  const WALK_VRAM_RELEASE_MS = 45_000;
  const WALK_VRAM_RELEASE_DORMANT_MS = 15_000;
  const IDLE_SIGN_MIN_MS = 22_000;
  const IDLE_SIGN_RANGE_MS = 20_000;

  let canvas: HTMLCanvasElement | null = $state(null);
  let displayedClip = $state<ClipId>('stand');
  let transitionTag = $state<string>('');
  let loopActive = $state<boolean>(false);

  const scene = $derived<SceneInput>({ pose, anim, peek });
  const showBall = $derived(anim === 'push-ball' && displayedClip === 'lick');
  const groundPadPx = $derived(peek ? 0 : Math.round((1 - GROUND_Y) * height * OVERSCAN));

  interface ActiveTransition {
    fromLiveSnap: boolean;
    snapBReady: boolean;
    nameA: ClipId | '_live_';
    loadedA: LoadedClip | null;
    kA: KeypointSet;
    nameB: ClipId;
    loadedB: LoadedClip | null;
    kB: KeypointSet;
    droopADeg: number;
    droopBDeg: number;
    initMotionA: Motion | null;
    lambda: number;
    tightOuter: boolean;
    noBottomClip: boolean;
    elapsed: number;
    dur: number;
    /** Remaining normalized walk phase to reach a compact stance frame before starting morph. */
    waitCompact: number;
  }

  // Non-reactive engine state (zero Svelte reactivity overhead during 60fps morph/walk!)
  let curClip: ClipId | null = null;
  let curLoaded: LoadedClip | null = null;
  let curScene: SceneInput = { pose: 'sit', anim: 'none', peek: false };
  let curSpeed: number | undefined = undefined;
  let curWidth = 60;
  let lastRestClip: RestClipId = 'stand';
  let curKeypoints: KeypointSet = cloneKeypoints(CLIP_KEYPOINTS.stand);

  let walkPhase = WALK_COMPACT_FRAME / WALK_FRAME_COUNT;
  let motionT = 0;
  let motionLen = 0;
  let motionContinuous = false;
  let activeIdle: IdleKind | null = null;
  let idleT = 0;

  let route: ClipId[] = [];
  let transition: ActiveTransition | null = null;
  let walkLoadRequested = false;

  let snapA: HTMLCanvasElement | null = null;
  let snapB: HTMLCanvasElement | null = null;
  let snapAVersion = 0;
  let snapBVersion = 0;

  let rafId = 0;
  let frameTimer: ReturnType<typeof setTimeout> | undefined;
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  let vramTimer: ReturnType<typeof setTimeout> | undefined;
  let vramTimerFast = false;
  let lastTickTs = 0;
  let loadSeq = 0;
  let reducedMotion = false;
  let isPaused = false;
  let destroyed = false;

  function ensureOffscreenCanvases(): boolean {
    if (!canvas) return false;
    const w = Math.max(256, canvas.width);
    const h = Math.max(256, canvas.height);
    if (!snapA) snapA = document.createElement('canvas');
    if (!snapB) snapB = document.createElement('canvas');
    if (snapA.width !== w || snapA.height !== h) {
      snapA.width = w;
      snapA.height = h;
      snapB.width = w;
      snapB.height = h;
      snapAVersion += 1;
      snapBVersion += 1;
    }
    return true;
  }

  function clearOffscreenCanvases(): void {
    if (snapA) {
      snapA.width = 0;
      snapA.height = 0;
      snapA = null;
    }
    if (snapB) {
      snapB.width = 0;
      snapB.height = 0;
      snapB = null;
    }
    snapAVersion = 0;
    snapBVersion = 0;
  }

  function clearLoopTimers(): void {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    if (frameTimer !== undefined) {
      clearTimeout(frameTimer);
      frameTimer = undefined;
    }
    loopActive = false;
  }

  function clearIdleTimer(): void {
    if (idleTimer !== undefined) {
      clearTimeout(idleTimer);
      idleTimer = undefined;
    }
  }

  function clearVramTimer(): void {
    if (vramTimer !== undefined) {
      clearTimeout(vramTimer);
      vramTimer = undefined;
    }
    vramTimerFast = false;
  }

  function stopAll(): void {
    clearLoopTimers();
    clearIdleTimer();
    clearVramTimer();
  }

  function scheduleWalkVramRelease(fast = false): void {
    // Only resuming locomotion cancels the countdown. Shorten 45s -> 15s when sleeping/paused, never postpone.
    if (!isWalkFramesReady()) return;
    if (curClip && isLocomotionClip(curClip)) return;
    if (transition && (isLocomotionClip(transition.nameB) || route.some(isLocomotionClip))) return;
    if (vramTimer !== undefined) {
      if (!fast || vramTimerFast) return;
      clearVramTimer();
    }
    vramTimerFast = fast;
    const delay = fast ? WALK_VRAM_RELEASE_DORMANT_MS : WALK_VRAM_RELEASE_MS;
    vramTimer = setTimeout(() => {
      vramTimer = undefined;
      vramTimerFast = false;
      if (destroyed) return;
      if (curClip && isLocomotionClip(curClip)) return;
      if (transition && (isLocomotionClip(transition.nameB) || route.some(isLocomotionClip))) return;
      releaseWalkTextures();
    }, delay);
  }

  function captureLiveToSnapA(): boolean {
    if (!canvas || !ensureOffscreenCanvases() || !snapA) return false;
    const ctx = snapA.getContext('2d');
    if (!ctx) return false;
    ctx.clearRect(0, 0, snapA.width, snapA.height);
    ctx.drawImage(canvas, 0, 0, snapA.width, snapA.height);
    snapAVersion += 1;
    return true;
  }

  function currentWalkFrameIdx(): number {
    return Math.floor(walkPhase * WALK_FRAME_COUNT) % WALK_FRAME_COUNT;
  }

  function renderCurrentFrame(): boolean {
    if (!canvas) return false;
    if (transition) {
      const tr = transition;
      if (tr.waitCompact > 0 && tr.loadedA && tr.nameA !== '_live_') {
        const m = motionAt(curScene, tr.nameA, 0, walkPhase);
        return drawClip(canvas, tr.loadedA, m, currentWalkFrameIdx());
      }
      if (!ensureOffscreenCanvases() || !snapA || !snapB) return false;
      const u = Math.max(0, Math.min(1, tr.elapsed / Math.max(1, tr.dur)));
      const p = easeInOutSine(u);
      let kALive: KeypointSet = tr.kA;
      let kBLive: KeypointSet = tr.kB;

      if (!reducedMotion && !tr.fromLiveSnap && tr.nameA === 'stand' && tr.loadedA && Math.abs(tr.droopADeg) > 0.1) {
        const curDroopA = tr.droopADeg * standDroopFactor(p, true);
        const mA = dampMotion(tr.initMotionA, 1 - p);
        mA.tailDroop = curDroopA;
        drawClip(snapA, tr.loadedA, mA, WALK_COMPACT_FRAME);
        snapAVersion += 1;
        kALive = rotateStandTailKeypoints(tr.kA, curDroopA);
      }
      if (!reducedMotion && tr.nameB === 'stand' && tr.loadedB && Math.abs(tr.droopBDeg) > 0.1) {
        const curDroopB = tr.droopBDeg * standDroopFactor(p, false);
        const mB = defaultMotion();
        mB.tailDroop = curDroopB;
        drawClip(snapB, tr.loadedB, mB, WALK_COMPACT_FRAME);
        snapBVersion += 1;
        kBLive = rotateStandTailKeypoints(tr.kB, curDroopB);
        tr.snapBReady = true;
      }
      if (!tr.snapBReady && tr.loadedB) {
        const idxB = isLocomotionClip(tr.nameB) ? WALK_COMPACT_FRAME : 0;
        drawClip(snapB, tr.loadedB, defaultMotion(), idxB);
        snapBVersion += 1;
        tr.snapBReady = true;
      }

      curKeypoints = interpolateKeypoints(tr.kA, tr.kB, p, tr.nameA, tr.nameB);
      return drawMeshMorph(canvas, snapA, kALive, snapB, kBLive, curKeypoints, p, {
        reduced: reducedMotion,
        lambda: tr.lambda,
        tightOuter: tr.tightOuter,
        noBottomClip: tr.noBottomClip,
        snapAVersion,
        snapBVersion
      });
    }

    if (!curClip || !curLoaded) return false;
    if (activeIdle) {
      const m = idleMotionAt(curScene, curClip, activeIdle, Math.min(idleT, IDLE_SECONDS[activeIdle]));
      return drawClip(canvas, curLoaded, m, currentWalkFrameIdx());
    }
    const t = motionContinuous ? motionT : Math.min(motionT, motionLen);
    const m = motionAt(curScene, curClip, t, walkPhase);
    return drawClip(canvas, curLoaded, m, currentWalkFrameIdx());
  }

  function scheduleIdle(): void {
    clearIdleTimer();
    if (destroyed || isPaused || (typeof document !== 'undefined' && document.hidden)) return;
    if (reducedMotion || curScene.pose === 'sleep' || !curClip || isLocomotionClip(curClip)) return;
    if (curClip === 'sleep' || curClip === 'dangle' || curClip === 'climb') return;
    idleTimer = setTimeout(
      () => {
        idleTimer = undefined;
        if (
          destroyed ||
          isPaused ||
          document.hidden ||
          transition ||
          !curClip ||
          !curLoaded ||
          curScene.pose === 'sleep' ||
          curClip === 'sleep'
        ) {
          return;
        }
        const r = Math.random();
        activeIdle = r < 0.5 ? 'blink' : r < 0.75 ? 'ear' : 'tail';
        idleT = 0;
        ensureLoopRunning();
      },
      IDLE_SIGN_MIN_MS + Math.random() * IDLE_SIGN_RANGE_MS
    );
  }

  function advanceToNextHopOrFinish(): void {
    const finished = transition;
    if (!finished) return;
    curClip = finished.nameB;
    curLoaded = finished.loadedB ?? getCachedClip(curClip);
    curKeypoints = cloneKeypoints(CLIP_KEYPOINTS[curClip]);
    displayedClip = curClip;
    transition = null;
    transitionTag = '';

    if (route.length > 0) {
      const next = route.shift()!;
      const loadedNext = getCachedClip(next);
      if (loadedNext && curLoaded) {
        beginHopSync(curClip, curLoaded, next, loadedNext, true, false);
        return;
      }
      // Async fallback if intermediate clip wasn't cached yet
      const seq = ++loadSeq;
      void loadClip(next).then((ln) => {
        if (destroyed || seq !== loadSeq || !curClip || !curLoaded) return;
        beginHopSync(curClip, curLoaded, next, ln, true, false);
        ensureLoopRunning();
      });
      return;
    }

    // Arrived at destination clip!
    motionT = 0;
    motionContinuous = isContinuous(curScene);
    motionLen = sceneSettleSeconds(curScene);
    activeIdle = null;
    if (!isLocomotionClip(curClip)) {
      scheduleWalkVramRelease(isPaused || curScene.pose === 'sleep' || curClip === 'sleep');
    }
  }

  function stepEngine(dtSec: number): boolean {
    if (transition) {
      const tr = transition;
      if (tr.waitCompact > 0 && tr.nameA !== '_live_') {
        const hz = computeWalkCadenceHz(tr.nameA, curSpeed, curWidth) * 1.15;
        const stepPh = Math.min(tr.waitCompact, dtSec * hz);
        walkPhase = (walkPhase + stepPh) % 1;
        tr.waitCompact -= stepPh;
        if (tr.waitCompact <= 0 && tr.loadedA && ensureOffscreenCanvases() && snapA) {
          drawClip(snapA, tr.loadedA, defaultMotion(), currentWalkFrameIdx());
          snapAVersion += 1;
        }
        return true;
      }
      tr.elapsed += dtSec * 1000;
      if (tr.elapsed >= tr.dur) {
        advanceToNextHopOrFinish();
      }
      return true;
    }

    if (!curClip) return false;
    if (isLocomotionClip(curClip)) {
      const hz = computeWalkCadenceHz(curClip, curSpeed, curWidth);
      walkPhase = (walkPhase + dtSec * hz) % 1;
      return true;
    }

    if (activeIdle) {
      idleT += dtSec;
      if (idleT >= IDLE_SECONDS[activeIdle]) {
        activeIdle = null;
        return false;
      }
      return true;
    }

    if (motionContinuous) {
      motionT += dtSec;
      return true;
    }

    motionT += dtSec;
    if (motionT >= motionLen) {
      motionT = motionLen;
      return false;
    }
    return true;
  }

  function ensureLoopRunning(): void {
    if (destroyed || isPaused || (typeof document !== 'undefined' && document.hidden)) return;
    if (rafId || frameTimer !== undefined) return;
    clearIdleTimer();
    loopActive = true;
    lastTickTs = performance.now();

    const tick = (now: number): void => {
      rafId = 0;
      if (destroyed || isPaused || document.hidden) {
        loopActive = false;
        return;
      }
      const dt = Math.min(0.05, Math.max(0.001, (now - lastTickTs) / 1000));
      lastTickTs = now;
      const keepRunning = stepEngine(dt);
      const animated = renderCurrentFrame();

      // If WebGL fallback returned static 2D still and no transition is active, stop spinning immediately.
      if (!animated && !transition && !(curClip && isLocomotionClip(curClip))) {
        loopActive = false;
        return;
      }

      if (!keepRunning) {
        // Render final settled frame cleanly, then stop loop (0 fps!)
        renderCurrentFrame();
        loopActive = false;
        if (isPaused || curScene.pose === 'sleep' || curClip === 'sleep') {
          clearLoopTimers();
          clearIdleTimer();
          scheduleWalkVramRelease(true);
        } else {
          scheduleIdle();
        }
        return;
      }

      // Full rAF smoothness during transitions & 23-frame walk/trot; light 28fps throttle during calm settle.
      if (transition || (curClip && isLocomotionClip(curClip))) {
        rafId = requestAnimationFrame(tick);
      } else {
        const gap = (activeIdle === 'breathe' ? SETTLE_FRAME_MS * 2 : SETTLE_FRAME_MS) - 8;
        frameTimer = setTimeout(() => {
          frameTimer = undefined;
          if (!destroyed && !isPaused && !document.hidden) {
            rafId = requestAnimationFrame(tick);
          } else {
            loopActive = false;
          }
        }, Math.max(4, gap));
      }
    };

    rafId = requestAnimationFrame(tick);
  }

  function beginHopSync(
    nameA: ClipId,
    loadedA: LoadedClip,
    nameB: ClipId,
    loadedB: LoadedClip,
    isMultiHop: boolean,
    preserveActiveMotion: boolean
  ): void {
    if (!ensureOffscreenCanvases() || !snapA || !snapB) return;
    if (isLocomotionClip(nameB)) {
      walkPhase = WALK_COMPACT_FRAME / WALK_FRAME_COUNT;
      clearVramTimer();
    }

    const dur = hopDurationMs(nameA, nameB, isMultiHop, reducedMotion);
    const urgentSnappy = nameB === 'dangle' || nameB === 'climb' || nameB === 'peek';
    let waitCompact = 0;
    if (isLocomotionClip(nameA) && !isLocomotionClip(nameB) && !urgentSnappy && !reducedMotion) {
      const curIdx = (walkPhase * WALK_FRAME_COUNT) % WALK_FRAME_COUNT;
      const d1 = (WALK_COMPACT_FRAMES[0] - curIdx + WALK_FRAME_COUNT) % WALK_FRAME_COUNT;
      const d2 = (WALK_COMPACT_FRAMES[1] - curIdx + WALK_FRAME_COUNT) % WALK_FRAME_COUNT;
      waitCompact = Math.min(d1, d2) / WALK_FRAME_COUNT;
      if (waitCompact > 0.3) waitCompact = 0;
    }

    const initMotionA =
      preserveActiveMotion && !isMultiHop && waitCompact === 0 && !isLocomotionClip(nameA)
        ? motionAt(curScene, nameA, motionContinuous ? motionT : Math.min(motionT, motionLen), walkPhase)
        : defaultMotion();

    const droopADeg = nameA === 'stand' && !reducedMotion ? standDroopTargetDeg(nameB) : 0;
    const droopBDeg = nameB === 'stand' && !reducedMotion ? standDroopTargetDeg(nameA) : 0;

    drawClip(snapA, loadedA, initMotionA, isLocomotionClip(nameA) ? currentWalkFrameIdx() : 0);
    snapAVersion += 1;
    const initMotionB = defaultMotion();
    initMotionB.tailDroop = droopBDeg;
    drawClip(snapB, loadedB, initMotionB, isLocomotionClip(nameB) ? WALK_COMPACT_FRAME : 0);
    snapBVersion += 1;

    transition = {
      fromLiveSnap: false,
      snapBReady: true,
      nameA,
      loadedA,
      kA: cloneKeypoints(CLIP_KEYPOINTS[nameA]),
      nameB,
      loadedB,
      kB: cloneKeypoints(CLIP_KEYPOINTS[nameB]),
      droopADeg,
      droopBDeg,
      initMotionA: preserveActiveMotion ? initMotionA : null,
      lambda: pairTpsLambda(nameA, nameB),
      tightOuter: useTightOuterBlend(nameA, nameB, reducedMotion),
      noBottomClip: Boolean(CLIPS[nameA].noBottomClip || CLIPS[nameB].noBottomClip),
      elapsed: 0,
      dur,
      waitCompact
    };
    curKeypoints = cloneKeypoints(CLIP_KEYPOINTS[nameA]);
    activeIdle = null;
    displayedClip = nameB;
    transitionTag = `${nameA}->${nameB}`;
  }

  function interruptTransitionTo(targetClip: ClipId, loadedTarget: LoadedClip): void {
    if (!transition) return;
    if (transition.nameB === targetClip && route.length === 0) {
      // Already transitioning straight to target!
      return;
    }
    const prevB = transition.nameB;
    const hopRoute = planClipRoute(prevB, targetClip);
    const directTarget =
      targetClip === transition.nameA || targetClip === prevB || hopRoute.length <= 1
        ? targetClip
        : hopRoute[0];
    const remaining = directTarget === targetClip ? [] : planClipRoute(directTarget, targetClip);
    const loadedDirect = directTarget === targetClip ? loadedTarget : getCachedClip(directTarget);
    if (!loadedDirect) {
      // Preload intermediate hop then re-interrupt cleanly
      const seq = ++loadSeq;
      void Promise.all([loadClip(directTarget), ...remaining.map((c) => loadClip(c))]).then(
        ([ld]) => {
          if (destroyed || seq !== loadSeq) return;
          if (transition) interruptTransitionTo(targetClip, loadedTarget);
          else if (curClip && curLoaded) {
            route = remaining;
            beginHopSync(curClip, curLoaded, directTarget, ld, remaining.length > 0, false);
            ensureLoopRunning();
          }
        }
      );
      return;
    }

    if (!captureLiveToSnapA() || !snapB) return;
    const liveK = cloneKeypoints(curKeypoints);
    route = remaining;
    const dur = hopDurationMs(prevB, directTarget, route.length > 0, reducedMotion);
    let droopBStart = 0;
    if (directTarget === 'stand' && !reducedMotion) {
      const liveTailDy = liveK[12][1] - liveK[10][1];
      droopBStart = liveTailDy > -0.15 ? -58 : -25;
    }
    if (isLocomotionClip(directTarget)) {
      walkPhase = WALK_COMPACT_FRAME / WALK_FRAME_COUNT;
      clearVramTimer();
    }
    const mB = defaultMotion();
    mB.tailDroop = droopBStart;
    drawClip(snapB, loadedDirect, mB, isLocomotionClip(directTarget) ? WALK_COMPACT_FRAME : 0);
    snapBVersion += 1;

    transition = {
      fromLiveSnap: true,
      snapBReady: true,
      nameA: '_live_',
      loadedA: null,
      kA: liveK,
      nameB: directTarget,
      loadedB: loadedDirect,
      kB: cloneKeypoints(CLIP_KEYPOINTS[directTarget]),
      droopADeg: 0,
      droopBDeg: droopBStart,
      initMotionA: null,
      lambda: pairTpsLambda(prevB, directTarget),
      tightOuter: useTightOuterBlend('_live_', directTarget, reducedMotion),
      noBottomClip: Boolean(CLIPS[directTarget].noBottomClip),
      elapsed: 0,
      dur,
      waitCompact: 0
    };
    activeIdle = null;
    displayedClip = directTarget;
    transitionTag = `_live_->${directTarget}`;
    ensureLoopRunning();
  }

  async function applySceneChange(nextScene: SceneInput, forceSnap = false): Promise<void> {
    if (destroyed || !canvas) return;
    const prevScene = curScene;
    curScene = nextScene;

    const targetClip = resolveClip(nextScene, lastRestClip);
    if (isRestClip(targetClip)) {
      lastRestClip = targetClip;
    }

    const dormant = isPaused || (typeof document !== 'undefined' && document.hidden);

    // Lazy-load 23 walk frames on first locomotion request; hold `stand` while decoding (never flash blank!)
    if (isLocomotionClip(targetClip) && !isWalkFramesReady()) {
      clearVramTimer();
      if (!curClip) {
        // Cold start directly in walk/run -> show `stand` immediately so canvas is never empty
        const standLoaded = await loadClip('stand');
        if (destroyed) return;
        curClip = 'stand';
        curLoaded = standLoaded;
        curKeypoints = cloneKeypoints(CLIP_KEYPOINTS.stand);
        displayedClip = 'stand';
        renderCurrentFrame();
      }
      if (!walkLoadRequested) {
        walkLoadRequested = true;
        // Drop any photo switch still loading; the walk below re-reads the latest scene itself.
        loadSeq += 1;
        void loadWalkFrames()
          .then(() => {
            walkLoadRequested = false;
            if (destroyed) return;
            const latestTarget = resolveClip(curScene, lastRestClip);
            if (isLocomotionClip(latestTarget)) {
              void applySceneChange(curScene, false);
            } else {
              // A short walk can end before all 23 images finish decoding.
              scheduleWalkVramRelease(isPaused || curScene.pose === 'sleep' || latestTarget === 'sleep');
            }
          })
          .catch((err) => {
            walkLoadRequested = false;
            console.error('[ZMemo] xiaoman walk frames failed to load:', err);
          });
      }
      return;
    }

    if (isLocomotionClip(targetClip)) {
      clearVramTimer();
    }

    // First mount or dormant/hidden snap -> draw directly with 0 transitions and 0 loops if dormant
    if (!curClip || !curLoaded || forceSnap || dormant) {
      const seq = ++loadSeq;
      try {
        const loadedTarget = await loadClip(targetClip);
        if (destroyed || seq !== loadSeq) return;
        transition = null;
        transitionTag = '';
        route = [];
        activeIdle = null;
        curClip = targetClip;
        curLoaded = loadedTarget;
        curKeypoints = cloneKeypoints(CLIP_KEYPOINTS[targetClip]);
        displayedClip = targetClip;
        motionContinuous = isContinuous(nextScene);
        motionLen = sceneSettleSeconds(nextScene);
        motionT = dormant || reducedMotion ? motionLen : 0;
        renderCurrentFrame();
        const isSleepClip = nextScene.pose === 'sleep' || targetClip === 'sleep';
        if (dormant) {
          clearLoopTimers();
          clearIdleTimer();
          if (!isLocomotionClip(targetClip)) {
            if (typeof document !== 'undefined' && document.hidden) {
              clearVramTimer();
              releaseWalkTextures();
            } else {
              scheduleWalkVramRelease(true);
            }
          }
        } else {
          if (!isLocomotionClip(targetClip)) scheduleWalkVramRelease(isSleepClip);
          if (reducedMotion && !motionContinuous) {
            clearLoopTimers();
          } else if (isSleepClip && motionT >= motionLen) {
            clearLoopTimers();
            clearIdleTimer();
          } else {
            ensureLoopRunning();
          }
        }
      } catch (err) {
        console.error('[ZMemo] xiaoman photo failed to load:', err);
      }
      return;
    }

    // Same clip while NOT transitioning -> in-place micro-reaction or steady rest (ZERO photo swap!)
    if (!transition && curClip === targetClip) {
      // Back to the shown photo before another one finished loading: that older request is stale.
      loadSeq += 1;
      const animChanged = prevScene.anim !== nextScene.anim || prevScene.pose !== nextScene.pose;
      motionContinuous = isContinuous(nextScene);
      motionLen = sceneSettleSeconds(nextScene);
      if (animChanged) {
        activeIdle = null;
        if (nextScene.anim === 'none' && !motionContinuous && motionT >= motionLen - 0.1) {
          // Already settled in this rest photo -> stay at 0 fps without re-waking!
          renderCurrentFrame();
          if (nextScene.pose === 'sleep' || curClip === 'sleep') {
            clearLoopTimers();
            clearIdleTimer();
            scheduleWalkVramRelease(true);
          }
          return;
        }
        motionT = reducedMotion && !motionContinuous ? motionLen : 0;
        if (reducedMotion && !motionContinuous) {
          renderCurrentFrame();
          clearLoopTimers();
        } else {
          ensureLoopRunning();
        }
      }
      return;
    }

    // Phase-locked seamless switch between walk <-> trot!
    if (!transition && isLocomotionClip(curClip) && isLocomotionClip(targetClip)) {
      const seq = ++loadSeq;
      const loadedTarget = await loadClip(targetClip);
      if (destroyed || seq !== loadSeq) return;
      curClip = targetClip;
      curLoaded = loadedTarget;
      displayedClip = targetClip;
      motionContinuous = true;
      ensureLoopRunning();
      return;
    }

    // Clip changed -> preload route clips and run smooth TPS keypoint mesh transition!
    const seq = ++loadSeq;
    try {
      if (transition) {
        const loadedTarget = await loadClip(targetClip);
        if (destroyed || seq !== loadSeq) return;
        if (transition) {
          interruptTransitionTo(targetClip, loadedTarget);
          return;
        }
      }

      const fullRoute = planClipRoute(curClip, targetClip);
      if (fullRoute.length === 0) return;
      const loadedStops = await Promise.all(fullRoute.map((id) => loadClip(id)));
      if (destroyed || seq !== loadSeq || !curClip || !curLoaded) return;

      route = fullRoute.slice(1);
      const preserveMotion = !isLocomotionClip(curClip) && (loopActive || prevScene.anim !== 'none');
      beginHopSync(curClip, curLoaded, fullRoute[0], loadedStops[0], fullRoute.length > 1, preserveMotion);
      renderCurrentFrame();
      ensureLoopRunning();
    } catch (err) {
      console.error('[ZMemo] xiaoman transition load failed:', err);
    }
  }

  // Keep moveSpeed & width synced non-reactively without restarting transitions!
  $effect(() => {
    curSpeed = moveSpeed;
    curWidth = width;
  });

  // Resize backing canvas smoothly without resetting active transitions or walk phase.
  $effect(() => {
    const el = canvas;
    const wCss = width;
    const hCss = height;
    if (!el) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(1, Math.round(wCss * OVERSCAN * dpr));
    const h = Math.max(1, Math.round(hCss * OVERSCAN * dpr));
    if (el.width !== w || el.height !== h) {
      el.width = w;
      el.height = h;
      untrack(() => {
        renderCurrentFrame();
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
        clearLoopTimers();
        clearIdleTimer();
        scheduleWalkVramRelease(true);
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
        clearLoopTimers();
        clearIdleTimer();
        clearVramTimer();
        if (!curClip || !isLocomotionClip(curClip)) {
          releaseWalkTextures();
        }
      } else if (!isPaused) {
        void applySceneChange(curScene, true);
      }
    };

    media.addEventListener('change', onMedia);
    document.addEventListener('visibilitychange', onVisibility);

    // Dev-only read-only diagnostics hook for real-page CDP verification (tree-shaken in production build!)
    if (import.meta.env.DEV) {
      const w = window as unknown as Record<string, unknown>;
      w.__zmemoXiaomanDebug = {
        getVramEstimate,
        releaseWalkTextures,
        releaseXiaomanGpuResources,
        isWalkFramesReady,
        getState: () => ({
          curClip,
          displayedClip,
          transitionTag,
          loopActive,
          walkPhase,
          hasIdleTimer: idleTimer !== undefined,
          hasFrameTimer: frameTimer !== undefined,
          hasVramTimer: vramTimer !== undefined,
          hasRaf: rafId !== 0,
          curKeypoints
        })
      };
    }

    return () => {
      destroyed = true;
      stopAll();
      clearOffscreenCanvases();
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
      }
      media.removeEventListener('change', onMedia);
      document.removeEventListener('visibilitychange', onVisibility);
      activeXiaomanInstances = Math.max(0, activeXiaomanInstances - 1);
      if (activeXiaomanInstances === 0) {
        releaseXiaomanGpuResources();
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
  aria-hidden="true"
>
  <canvas
    bind:this={canvas}
    style={`width:${width * OVERSCAN}px;height:${height * OVERSCAN}px;left:${(-width * (OVERSCAN - 1)) / 2}px;bottom:${-groundPadPx}px;`}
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

  .xiaoman[data-clip='peek'] canvas {
    -webkit-mask-image: linear-gradient(to top, transparent 2%, #000 17%);
    mask-image: linear-gradient(to top, transparent 2%, #000 17%);
  }

  .yarn {
    position: absolute;
    right: -4%;
    bottom: 1%;
    pointer-events: none;
    animation: xiaoman-yarn 1.9s ease-out both;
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
