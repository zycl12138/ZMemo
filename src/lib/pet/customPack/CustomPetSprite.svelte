<script module lang="ts">
  import { registerExternalAtlasEvictor, releaseAllAtlases } from '../xiaoman/renderer';
  import { bindXiaomanAtlasEviction, releaseAllCustomPackImages } from './cache';

  // Share the strict 5-atlas decoded bitmap ceiling across Xiaoman and local custom packs.
  bindXiaomanAtlasEviction(releaseAllAtlases);
  registerExternalAtlasEvictor(releaseAllCustomPackImages);

  // Release all decoded custom pack bitmaps when the last mounted instance unmounts.
  let activeCustomPetInstances = 0;
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { resolvePetPackAssetUrl } from '../../ipc';
  import type { CustomPetPackDto, PetPackStateSpecDto } from '../../ipc/types';
  import type { PetAnim, PetPose } from '../species';
  import {
    evictUnusedCustomPackImages,
    getCachedCustomPackImage,
    loadCustomPackImage
  } from './cache';
  import {
    CUSTOM_BRIDGE_STEP_MS,
    CUSTOM_INTERACTIVE_MIN_STEP_MS,
    pickCustomIdleMicroState,
    resolveCustomPackState,
    resolveCustomStateStepMs,
    resolveCustomTransitionState
  } from './resolver';

  interface Props {
    pack: CustomPetPackDto;
    pose: PetPose;
    anim?: PetAnim;
    width: number;
    height: number;
    /** Whether the pet is currently facing left on screen. */
    facingLeft?: boolean;
    /** Host window is dormant/hidden: hold current frame and run zero timers. */
    paused?: boolean;
    peek?: boolean;
    sleeping?: boolean;
    /** Actual movement speed in logical px/s for slip-free walk/trot/run cadence. */
    moveSpeed?: number;
  }

  let {
    pack,
    pose,
    anim = 'none',
    width,
    height,
    facingLeft = false,
    paused = false,
    peek = false,
    sleeping = false,
    moveSpeed
  }: Props = $props();

  const IDLE_MICRO_MIN_MS = 18_000;
  const IDLE_MICRO_RANGE_MS = 10_000;
  const IDLE_MICRO_STATIC_HOLD_MS = 900;
  const EVICT_IDLE_MS = 20_000;
  const EVICT_DORMANT_MS = 5_000;
  const BRIDGE_PROGRESS: readonly number[] = [0.28, 0.62, 1.0];

  let canvas = $state<HTMLCanvasElement | null>(null);
  let displayedState = $state<string>('idle');

  const safeGroundY = $derived(
    Number.isFinite(pack.groundY) ? Math.max(0.5, Math.min(1, pack.groundY)) : 0.95
  );
  const canvasCssSize = $derived(Math.round(Math.max(width, height) * 1.14));
  const groundPadPx = $derived(peek ? 0 : Math.round(canvasCssSize * (1 - safeGroundY)));
  const canvasLeftPx = $derived(Math.round((width - canvasCssSize) / 2));

  type PlayMode = 'settled' | 'bridge' | 'playing' | 'micro';

  interface ActiveSpecRun {
    stateKey: string;
    spec: PetPackStateSpecDto;
    url: string;
    isIdleLike: boolean;
    loop: boolean;
    onComplete?: () => void;
  }

  // Strictly non-reactive engine state (zero Svelte reactivity overhead; 100% discrete setTimeout)
  let playMode: PlayMode = 'settled';
  let curPack: CustomPetPackDto | null = null;
  let curRun: ActiveSpecRun | null = null;
  let curFrameIdx = 0;
  let curSubStep = 0;
  let curMoveSpeed: number | undefined = undefined;
  let curFacingLeft = false;
  let curSleeping = false;
  let curPaused = false;
  let reducedMotion = false;
  let destroyed = false;
  let hasRenderedFrame = false;

  let loadSeq = 0;
  let bridgeStepIdx = 0;
  let bridgeTargetRun: ActiveSpecRun | null = null;
  let bridgeTargetImg: HTMLImageElement | null = null;
  let snapCanvas: HTMLCanvasElement | null = null;

  let stepTimer: ReturnType<typeof setTimeout> | undefined;
  let idleMicroTimer: ReturnType<typeof setTimeout> | undefined;
  let evictTimer: ReturnType<typeof setTimeout> | undefined;
  let evictTimerFast = false;

  function isDormant(): boolean {
    return destroyed || curPaused || (typeof document !== 'undefined' && document.hidden);
  }

  function clamp01(v: number): number {
    return v <= 0 ? 0 : v >= 1 ? 1 : v;
  }

  function smoothstep(edge0: number, edge1: number, x: number): number {
    const t = clamp01((x - edge0) / (edge1 - edge0));
    return t * t * (3 - 2 * t);
  }

  function shouldMirrorArtwork(p: CustomPetPackDto): boolean {
    return (p.facing === 'left') !== curFacingLeft;
  }

  function assetUrlFor(p: CustomPetPackDto, spec: PetPackStateSpecDto): string {
    const resolved = resolvePetPackAssetUrl(p.id, spec.src, p.updatedAtMs);
    if (resolved) return resolved;
    if (spec.src === p.previewSrc && p.previewUrl) return p.previewUrl;
    return '';
  }

  function clearStepTimer(): void {
    if (stepTimer !== undefined) {
      clearTimeout(stepTimer);
      stepTimer = undefined;
    }
  }

  function clearIdleMicroTimer(): void {
    if (idleMicroTimer !== undefined) {
      clearTimeout(idleMicroTimer);
      idleMicroTimer = undefined;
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
    clearIdleMicroTimer();
    clearEvictTimer();
  }

  function clearSnapCanvas(): void {
    if (snapCanvas) {
      snapCanvas.width = 0;
      snapCanvas.height = 0;
      snapCanvas = null;
    }
  }

  function captureLiveSnapshot(): boolean {
    if (!canvas || !hasRenderedFrame || canvas.width <= 0 || canvas.height <= 0) return false;
    if (!snapCanvas) snapCanvas = document.createElement('canvas');
    if (snapCanvas.width !== canvas.width || snapCanvas.height !== canvas.height) {
      snapCanvas.width = canvas.width;
      snapCanvas.height = canvas.height;
    }
    const ctx = snapCanvas.getContext('2d');
    if (!ctx) return false;
    ctx.clearRect(0, 0, snapCanvas.width, snapCanvas.height);
    ctx.drawImage(canvas, 0, 0, snapCanvas.width, snapCanvas.height);
    return true;
  }

  function ensureCanvasBackingSize(cssSize: number): boolean {
    if (!canvas) return false;
    const dpr =
      typeof window !== 'undefined' ? Math.min(2, Math.max(1, window.devicePixelRatio || 1)) : 1;
    const px = Math.max(16, Math.round(cssSize * dpr));
    if (canvas.width !== px || canvas.height !== px) {
      canvas.width = px;
      canvas.height = px;
      return true;
    }
    return false;
  }

  function tileMetrics(
    img: HTMLImageElement,
    spec: PetPackStateSpecDto,
    frameIdx: number,
    canvasW: number,
    canvasH: number
  ): {
    sx: number;
    sy: number;
    sw: number;
    sh: number;
    dx: number;
    dy: number;
    dw: number;
    dh: number;
  } | null {
    const nw = img.naturalWidth || img.width;
    const nh = img.naturalHeight || img.height;
    if (!nw || !nh) return null;
    const cols = Math.max(1, Math.round(spec.cols || 1));
    const rows = Math.max(1, Math.round(spec.rows || 1));
    const frameCount = Math.max(1, Math.min(cols * rows, Math.round(spec.frameCount || 1)));
    const safeIdx = ((frameIdx % frameCount) + frameCount) % frameCount;
    const sw = nw / cols;
    const sh = nh / rows;
    if (sw <= 0 || sh <= 0) return null;
    const col = safeIdx % cols;
    const row = Math.floor(safeIdx / cols);
    const scale = Math.min(canvasW / sw, canvasH / sh);
    const dw = sw * scale;
    const dh = sh * scale;
    const dx = (canvasW - dw) * 0.5;
    const dy = canvasH - dh;
    return {
      sx: col * sw,
      sy: row * sh,
      sw,
      sh,
      dx,
      dy,
      dw,
      dh
    };
  }

  function drawTransformed(
    ctx: CanvasRenderingContext2D,
    w: number,
    h: number,
    groundY: number,
    mirror: boolean,
    scaleX: number,
    scaleY: number,
    dyPx: number,
    drawFn: () => void
  ): void {
    const hasCushion =
      Math.abs(scaleX - 1) > 1e-4 || Math.abs(scaleY - 1) > 1e-4 || Math.abs(dyPx) > 1e-3;
    if (!mirror && !hasCushion) {
      drawFn();
      return;
    }
    const ax = w * 0.5;
    const ay = h * groundY;
    ctx.save();
    if (hasCushion) {
      ctx.translate(ax, ay + dyPx);
      ctx.scale(scaleX, scaleY);
      ctx.translate(-ax, -ay);
    }
    if (mirror) {
      ctx.translate(ax, 0);
      ctx.scale(-1, 1);
      ctx.translate(-ax, 0);
    }
    drawFn();
    ctx.restore();
  }

  function drawSingleFrame(
    p: CustomPetPackDto,
    spec: PetPackStateSpecDto,
    img: HTMLImageElement,
    frameIdx: number
  ): boolean {
    if (!canvas || canvas.width <= 0 || canvas.height <= 0) return false;
    const ctx = canvas.getContext('2d');
    if (!ctx) return false;
    const m = tileMetrics(img, spec, frameIdx, canvas.width, canvas.height);
    if (!m) return false;

    const mirror = shouldMirrorArtwork(p);
    const groundY = Number.isFinite(p.groundY) ? Math.max(0.5, Math.min(1, p.groundY)) : 0.95;

    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.globalAlpha = 1;
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';

    drawTransformed(ctx, canvas.width, canvas.height, groundY, mirror, 1, 1, 0, () => {
      ctx.drawImage(img, m.sx, m.sy, m.sw, m.sh, m.dx, m.dy, m.dw, m.dh);
    });
    hasRenderedFrame = true;
    return true;
  }

  function drawSameAtlasBlend(
    p: CustomPetPackDto,
    spec: PetPackStateSpecDto,
    img: HTMLImageElement,
    frameA: number,
    frameB: number,
    t: number
  ): boolean {
    if (!canvas || canvas.width <= 0 || canvas.height <= 0) return false;
    const ctx = canvas.getContext('2d');
    if (!ctx) return false;
    const mA = tileMetrics(img, spec, frameA, canvas.width, canvas.height);
    const mB = tileMetrics(img, spec, frameB, canvas.width, canvas.height);
    if (!mA || !mB) return false;

    const alphaA = 1 - smoothstep(0.55, 1.0, t);
    const alphaB = smoothstep(0.0, 0.95, t);
    const mirror = shouldMirrorArtwork(p);
    const groundY = Number.isFinite(p.groundY) ? Math.max(0.5, Math.min(1, p.groundY)) : 0.95;

    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';

    drawTransformed(ctx, canvas.width, canvas.height, groundY, mirror, 1, 1, 0, () => {
      if (alphaA > 0.004) {
        ctx.globalAlpha = alphaA;
        ctx.drawImage(img, mA.sx, mA.sy, mA.sw, mA.sh, mA.dx, mA.dy, mA.dw, mA.dh);
      }
      if (alphaB > 0.004) {
        ctx.globalAlpha = alphaB;
        ctx.drawImage(img, mB.sx, mB.sy, mB.sw, mB.sh, mB.dx, mB.dy, mB.dw, mB.dh);
      }
    });
    ctx.globalAlpha = 1;
    hasRenderedFrame = true;
    return true;
  }

  function drawOpaqueBridgeStep(
    p: CustomPetPackDto,
    specB: PetPackStateSpecDto,
    imgB: HTMLImageElement,
    progress: number
  ): boolean {
    if (!canvas || !snapCanvas || canvas.width <= 0 || canvas.height <= 0) return false;
    const ctx = canvas.getContext('2d');
    if (!ctx) return false;
    const mB = tileMetrics(imgB, specB, 0, canvas.width, canvas.height);
    if (!mB) return false;

    const pNorm = clamp01(progress);
    const alphaA = 1 - smoothstep(0.55, 1.0, pNorm);
    const alphaB = smoothstep(0.0, 0.95, pNorm);
    const groundY = Number.isFinite(p.groundY) ? Math.max(0.5, Math.min(1, p.groundY)) : 0.95;
    const mirror = shouldMirrorArtwork(p);

    const scaleAmp = 0.016;
    const dyPxMax = Math.min(2, canvas.height * 0.007);
    const exitK = smoothstep(0.0, 0.85, pNorm);
    const entryRem = 1 - smoothstep(0.15, 1.0, pNorm);

    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';

    // Snap A already reflects previous facing orientation -> draw without extra mirror
    if (alphaA > 0.004) {
      ctx.globalAlpha = alphaA;
      drawTransformed(
        ctx,
        canvas.width,
        canvas.height,
        groundY,
        false,
        1 + scaleAmp * exitK,
        1 - scaleAmp * exitK,
        dyPxMax * exitK,
        () => {
          if (snapCanvas) {
            ctx.drawImage(
              snapCanvas,
              0,
              0,
              snapCanvas.width,
              snapCanvas.height,
              0,
              0,
              canvas!.width,
              canvas!.height
            );
          }
        }
      );
    }

    if (alphaB > 0.004) {
      ctx.globalAlpha = alphaB;
      drawTransformed(
        ctx,
        canvas.width,
        canvas.height,
        groundY,
        mirror,
        1 + scaleAmp * entryRem,
        1 - scaleAmp * entryRem,
        dyPxMax * entryRem,
        () => {
          ctx.drawImage(imgB, mB.sx, mB.sy, mB.sw, mB.sh, mB.dx, mB.dy, mB.dw, mB.dh);
        }
      );
    }

    ctx.globalAlpha = 1;
    hasRenderedFrame = true;
    return true;
  }

  function activeKeepUrls(): Set<string> {
    const keep = new Set<string>();
    if (curRun?.url) keep.add(curRun.url);
    if (bridgeTargetRun?.url) keep.add(bridgeTargetRun.url);
    if (curPack?.states?.idle) {
      const idleUrl = assetUrlFor(curPack, curPack.states.idle);
      if (idleUrl) keep.add(idleUrl);
    }
    return keep;
  }

  function scheduleCacheEviction(fast: boolean): void {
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
      evictUnusedCustomPackImages(activeKeepUrls(), fast ? 0 : EVICT_IDLE_MS - 1000);
    }, delay);
  }

  function scheduleIdleMicroAction(): void {
    clearIdleMicroTimer();
    if (!curPack || !curRun || isDormant() || reducedMotion || curSleeping) return;
    if (!curPack.idleMicroActions || !curRun.isIdleLike) return;
    // Only schedule if the pack actually defines at least one micro action state.
    if (!pickCustomIdleMicroState(curPack, 0)) return;

    const waitMs = IDLE_MICRO_MIN_MS + Math.random() * IDLE_MICRO_RANGE_MS;
    idleMicroTimer = setTimeout(() => {
      idleMicroTimer = undefined;
      if (!curPack || !curRun || isDormant() || reducedMotion || curSleeping) return;
      if (!curRun.isIdleLike || playMode !== 'settled') return;
      const microKey = pickCustomIdleMicroState(curPack);
      if (!microKey) return;
      const microSpec = curPack.states[microKey];
      if (!microSpec) return;

      const returnRun = curRun;
      const microRun: ActiveSpecRun = {
        stateKey: microKey,
        spec: microSpec,
        url: assetUrlFor(curPack, microSpec),
        isIdleLike: false,
        loop: false,
        onComplete: () => {
          if (destroyed) return;
          void activateRun(curPack!, returnRun, true);
        }
      };
      void activateRun(curPack, microRun, true, 'micro');
    }, waitMs);
  }

  function beginRunPlayback(
    p: CustomPetPackDto,
    run: ActiveSpecRun,
    img: HTMLImageElement,
    modeOverride?: PlayMode
  ): void {
    clearStepTimer();
    curRun = run;
    curFrameIdx = 0;
    curSubStep = 0;
    displayedState = run.stateKey;

    drawSingleFrame(p, run.spec, img, 0);

    if (isDormant()) {
      playMode = 'settled';
      scheduleCacheEviction(true);
      return;
    }

    const stepMs = resolveCustomStateStepMs(
      run.stateKey,
      run.spec,
      curMoveSpeed,
      p.walkSpeedRef
    );

    if (stepMs <= 0) {
      if (modeOverride === 'micro' && run.onComplete) {
        playMode = 'micro';
        stepTimer = setTimeout(() => {
          stepTimer = undefined;
          run.onComplete?.();
        }, IDLE_MICRO_STATIC_HOLD_MS);
        return;
      }
      playMode = 'settled';
      scheduleIdleMicroAction();
      scheduleCacheEviction(false);
      return;
    }

    playMode = modeOverride ?? 'playing';
    scheduleNextPlaybackStep(p, run, img);
  }

  function scheduleNextPlaybackStep(
    p: CustomPetPackDto,
    run: ActiveSpecRun,
    img: HTMLImageElement
  ): void {
    clearStepTimer();
    if (isDormant() || !curRun || curRun !== run) {
      playMode = 'settled';
      return;
    }

    const stepMs = resolveCustomStateStepMs(
      run.stateKey,
      run.spec,
      curMoveSpeed,
      p.walkSpeedRef
    );
    if (stepMs <= 0) {
      playMode = 'settled';
      scheduleIdleMicroAction();
      return;
    }

    const frameCount = Math.max(1, run.spec.frameCount);
    const useSmoothMidBlend =
      p.smoothTransition && !reducedMotion && !run.isIdleLike && stepMs >= 110;
    const delayMs = useSmoothMidBlend
      ? Math.max(CUSTOM_INTERACTIVE_MIN_STEP_MS, Math.round(stepMs * 0.5))
      : stepMs;

    stepTimer = setTimeout(() => {
      stepTimer = undefined;
      if (isDormant() || !curRun || curRun !== run || !curPack) {
        playMode = 'settled';
        return;
      }

      const nextIdx = curFrameIdx + 1;
      const atEnd = nextIdx >= frameCount;

      if (useSmoothMidBlend && curSubStep === 0 && (!atEnd || run.loop)) {
        curSubStep = 1;
        const targetIdx = atEnd ? 0 : nextIdx;
        drawSameAtlasBlend(p, run.spec, img, curFrameIdx, targetIdx, 0.5);
        scheduleNextPlaybackStep(p, run, img);
        return;
      }

      curSubStep = 0;

      if (atEnd) {
        if (!run.loop) {
          playMode = 'settled';
          if (run.onComplete) {
            run.onComplete();
          } else {
            scheduleIdleMicroAction();
            scheduleCacheEviction(false);
          }
          return;
        }
        curFrameIdx = 0;
      } else {
        curFrameIdx = nextIdx;
      }

      drawSingleFrame(p, run.spec, img, curFrameIdx);
      scheduleNextPlaybackStep(p, run, img);
    }, delayMs);
  }

  function stepOpticalBridge(p: CustomPetPackDto, modeAfterBridge?: PlayMode): void {
    clearStepTimer();
    if (isDormant() || !bridgeTargetRun || !bridgeTargetImg) {
      clearSnapCanvas();
      const target = bridgeTargetRun;
      const img = bridgeTargetImg;
      bridgeTargetRun = null;
      bridgeTargetImg = null;
      if (target && img) {
        beginRunPlayback(p, target, img, modeAfterBridge);
      }
      return;
    }

    const progress = BRIDGE_PROGRESS[bridgeStepIdx] ?? 1.0;
    drawOpaqueBridgeStep(p, bridgeTargetRun.spec, bridgeTargetImg, progress);
    bridgeStepIdx += 1;

    if (bridgeStepIdx >= BRIDGE_PROGRESS.length) {
      clearSnapCanvas();
      const target = bridgeTargetRun;
      const img = bridgeTargetImg;
      bridgeTargetRun = null;
      bridgeTargetImg = null;
      beginRunPlayback(p, target, img, modeAfterBridge);
      return;
    }

    stepTimer = setTimeout(() => {
      stepTimer = undefined;
      stepOpticalBridge(p, modeAfterBridge);
    }, CUSTOM_BRIDGE_STEP_MS);
  }

  async function activateRun(
    p: CustomPetPackDto,
    run: ActiveSpecRun,
    allowBridge: boolean,
    modeOverride?: PlayMode
  ): Promise<void> {
    if (!run.url) return;
    const seq = ++loadSeq;
    clearIdleMicroTimer();

    let img = getCachedCustomPackImage(run.url);
    if (!img) {
      try {
        img = await loadCustomPackImage(run.url);
      } catch {
        return;
      }
    }
    if (destroyed || seq !== loadSeq || !canvas) return;

    const canBridge =
      allowBridge &&
      p.smoothTransition &&
      !reducedMotion &&
      !isDormant() &&
      hasRenderedFrame &&
      curRun?.stateKey !== run.stateKey &&
      captureLiveSnapshot();

    if (canBridge) {
      clearStepTimer();
      playMode = 'bridge';
      bridgeStepIdx = 0;
      bridgeTargetRun = run;
      bridgeTargetImg = img;
      displayedState = run.stateKey;
      stepOpticalBridge(p, modeOverride);
      return;
    }

    clearSnapCanvas();
    bridgeTargetRun = null;
    bridgeTargetImg = null;
    beginRunPlayback(p, run, img, modeOverride);
  }

  function redrawCurrentImmediate(): void {
    if (!curPack || !curRun || !canvas) return;
    const img = getCachedCustomPackImage(curRun.url);
    if (!img) return;
    drawSingleFrame(curPack, curRun.spec, img, curFrameIdx);
  }

  // React to canvas size changes
  $effect(() => {
    const cssSize = canvasCssSize;
    const el = canvas;
    untrack(() => {
      if (!el) return;
      if (ensureCanvasBackingSize(cssSize)) {
        redrawCurrentImmediate();
      }
    });
  });

  // React to facing / movement speed changes without resetting animation state
  $effect(() => {
    const nextFacingLeft = Boolean(facingLeft);
    const nextMoveSpeed = moveSpeed;
    untrack(() => {
      const facingChanged = curFacingLeft !== nextFacingLeft;
      curFacingLeft = nextFacingLeft;
      curMoveSpeed = nextMoveSpeed;
      if (facingChanged && playMode !== 'bridge') {
        redrawCurrentImmediate();
      }
    });
  });

  // React to dormant/paused toggle
  $effect(() => {
    const nextPaused = Boolean(paused);
    untrack(() => {
      const wasPaused = curPaused;
      curPaused = nextPaused;
      if (nextPaused && !wasPaused) {
        clearStepTimer();
        clearIdleMicroTimer();
        clearSnapCanvas();
        bridgeTargetRun = null;
        bridgeTargetImg = null;
        playMode = 'settled';
        scheduleCacheEviction(true);
      } else if (!nextPaused && wasPaused && curPack && curRun) {
        clearEvictTimer();
        const img = getCachedCustomPackImage(curRun.url);
        if (img) {
          beginRunPlayback(curPack, curRun, img);
        } else {
          void activateRun(curPack, curRun, false);
        }
      }
    });
  });

  // React to pack / pose / anim / peek / sleeping state changes
  $effect(() => {
    const p = pack;
    const nextPose = pose;
    const nextAnim = anim;
    const nextPeek = Boolean(peek);
    const nextSleeping = Boolean(sleeping);
    const el = canvas;

    untrack(() => {
      if (!el) return;
      ensureCanvasBackingSize(canvasCssSize);

      const packChanged = !curPack || curPack.id !== p.id || curPack.updatedAtMs !== p.updatedAtMs;
      const prevStateKey = packChanged ? null : (curRun?.stateKey ?? null);
      curPack = p;
      curSleeping = nextSleeping;

      const resolved = resolveCustomPackState(p, {
        pose: nextPose,
        anim: nextAnim,
        peek: nextPeek,
        sleeping: nextSleeping
      });

      const targetRun: ActiveSpecRun = {
        stateKey: resolved.stateKey,
        spec: resolved.spec,
        url: assetUrlFor(p, resolved.spec),
        isIdleLike: resolved.isIdleLike,
        loop: resolved.spec.loop
      };

      // Avoid restarting an already-running identical state unless pack changed
      if (!packChanged && curRun && curRun.stateKey === targetRun.stateKey && curRun.url === targetRun.url) {
        if (playMode === 'settled' && !isDormant() && !curSleeping) {
          scheduleIdleMicroAction();
        }
        return;
      }

      if (packChanged) {
        hasRenderedFrame = false;
      }

      // Support optional `stand_to_lie` transitional state on multi-action packs
      const transitionKey =
        !packChanged && !reducedMotion && !isDormant()
          ? resolveCustomTransitionState(p, prevStateKey, targetRun.stateKey)
          : null;

      if (transitionKey && p.states[transitionKey]) {
        const transSpec = p.states[transitionKey];
        const transRun: ActiveSpecRun = {
          stateKey: transitionKey,
          spec: transSpec,
          url: assetUrlFor(p, transSpec),
          isIdleLike: false,
          loop: false,
          onComplete: () => {
            if (destroyed || !curPack || curPack.id !== p.id) return;
            void activateRun(p, targetRun, true);
          }
        };
        void activateRun(p, transRun, true);
        return;
      }

      void activateRun(p, targetRun, !packChanged);
    });
  });

  onMount(() => {
    activeCustomPetInstances += 1;

    const mq =
      typeof window !== 'undefined' && window.matchMedia
        ? window.matchMedia('(prefers-reduced-motion: reduce)')
        : null;
    reducedMotion = Boolean(mq?.matches);

    const onReducedChange = (e: MediaQueryListEvent): void => {
      reducedMotion = e.matches;
      if (reducedMotion) {
        clearIdleMicroTimer();
      }
    };
    mq?.addEventListener?.('change', onReducedChange);

    const onVisibilityChange = (): void => {
      if (typeof document === 'undefined') return;
      if (document.hidden) {
        clearStepTimer();
        clearIdleMicroTimer();
        clearSnapCanvas();
        bridgeTargetRun = null;
        bridgeTargetImg = null;
        playMode = 'settled';
        scheduleCacheEviction(true);
      } else if (!curPaused && curPack && curRun) {
        clearEvictTimer();
        const img = getCachedCustomPackImage(curRun.url);
        if (img) {
          beginRunPlayback(curPack, curRun, img);
        } else {
          void activateRun(curPack, curRun, false);
        }
      }
    };
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVisibilityChange);
    }

    return () => {
      destroyed = true;
      loadSeq += 1;
      clearAllTimers();
      clearSnapCanvas();
      bridgeTargetRun = null;
      bridgeTargetImg = null;
      mq?.removeEventListener?.('change', onReducedChange);
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', onVisibilityChange);
      }
      activeCustomPetInstances = Math.max(0, activeCustomPetInstances - 1);
      if (activeCustomPetInstances === 0) {
        releaseAllCustomPackImages();
      }
    };
  });
</script>

<span
  class="custom-pet-host"
  data-custom-pack={pack.id}
  data-custom-state={displayedState}
>
  <canvas
    bind:this={canvas}
    class="custom-pet-canvas"
    style={`left:${canvasLeftPx}px;bottom:${-groundPadPx}px;width:${canvasCssSize}px;height:${canvasCssSize}px;`}
    aria-hidden="true"
  ></canvas>
</span>

<style>
  .custom-pet-host {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: none;
  }

  .custom-pet-canvas {
    position: absolute;
    display: block;
    pointer-events: none;
    user-select: none;
    -webkit-user-select: none;
  }
</style>
