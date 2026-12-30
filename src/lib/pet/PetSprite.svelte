<script lang="ts">
  import { untrack } from 'svelte';
  import type { CustomPetPackDto } from '../ipc/types';
  import type { PetAnim, PetPose, PetSpecies } from './species';
  import PetSvgLayer from './PetSvgLayer.svelte';
  import CustomPetSprite from './customPack/CustomPetSprite.svelte';
  import {
    buildMorphQueue,
    computeSwapEnvelope,
    getSilhouetteBox,
    isSvgSpecies,
    resolveSvgBranchKey,
    type SwapEnvelope,
    type VisualSnap
  } from './spriteMorph';
  import XiaomanSprite from './xiaoman/XiaomanSprite.svelte';
  import type { ClipId } from './xiaoman/clips';

  interface Props {
    species: PetSpecies;
    pose: PetPose;
    anim?: PetAnim;
    mode?: 'normal' | 'empty';
    eyeX?: number;
    eyeY?: number;
    compact?: boolean;
    size?: number;
    sleeping?: boolean;
    /** Host window is genuinely hidden/collapsed/dormant (pause immediately with 0 timers). */
    dormant?: boolean;
    walkCycles?: number | 'infinite';
    typingPace?: 'normal' | 'fast';
    /** Perched behind an edge: photo pets show only head and chest. */
    peek?: boolean;
    /** Actual speed in logical px/s for desktop and photo-pet cadence. */
    moveSpeed?: number;
    /** Drag swing tilt angle (deg) forwarded to Xiaoman dangle cadence. */
    dragTiltDeg?: number;
    /** Active real-time mouse stroking state forwarded to Xiaoman live petting engine. */
    petting?: boolean;
    /** Normalized local horizontal cursor bias [-1, 1] while petting. */
    petBias?: number;
    /** Normalized local vertical cursor bias [-1, 1] while petting. */
    petLift?: number;
    /** Normalized local horizontal cursor look vector [-1, 1] (positive = in front of nose). */
    lookX?: number;
    /** Normalized vertical cursor look vector [-1, 1] (negative = above head). */
    lookY?: number;
    /** Optional callback reporting the currently displayed pose so bubbles/hearts track visual height smoothly. */
    onvisualpose?: (visualPose: PetPose) => void;
    /** Optional callback reporting Xiaoman's active clip so desktop silhouette hit-testing stays tight. */
    onxiaomanclip?: (clip: ClipId) => void;
    /** Active local custom pet pack (when selected via `custom:<id>`). */
    customPack?: CustomPetPackDto | null;
    /** Horizontal facing hint for standalone/custom pack rendering. */
    facingLeft?: boolean;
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
    dormant = false,
    walkCycles = 8,
    typingPace = 'normal',
    peek = false,
    moveSpeed,
    dragTiltDeg = 0,
    petting = false,
    petBias = 0,
    petLift = 0,
    lookX = 0,
    lookY = 0,
    onvisualpose,
    onxiaomanclip,
    customPack = null,
    facingLeft = false
  }: Props = $props();

  const renderWidth = $derived(size ?? (compact ? 42 : 52));
  const renderHeight = $derived(
    size ? Math.round((size * 52) / 60) : compact ? 36 : 45
  );

  // Strictly SINGLE-LAYER displayed visual state for SVG pets (ZERO dual-layer ghosting!)
  let shownOverride = $state<VisualSnap | null>(null);
  const shown = $derived<VisualSnap>(
    shownOverride ?? {
      species: isSvgSpecies(species) ? species : 'cat',
      pose,
      anim
    }
  );
  let morphSx = $state(1);
  let morphSy = $state(1);
  let morphY = $state(0);
  let morphRot = $state(0);
  let morphOpacity = $state(1);
  let speciesFadeClass = $state('');

  // Plain non-reactive animation engine state (0% idle CPU: rAF ONLY runs during finite morph/hop!)
  type DriverMode =
    | 'idle'
    | 'land'
    | 'squash'
    | 'rebound'
    | 'reduced-out'
    | 'reduced-in'
    | 'hop'
    | 'celebrate';

  let driverMode: DriverMode = 'idle';
  let rafId: number | null = null;
  let phaseStartTs = 0;
  let phaseDurationMs = 100;
  let startSx = 1;
  let startSy = 1;
  let startY = 0;
  let startRot = 0;
  let startOpacity = 1;
  let activeEnv: SwapEnvelope = {
    sxOut: 1.14,
    syOut: 0.78,
    sxIn: 1.1,
    syIn: 0.82,
    overSx: 0.96,
    overSy: 1.05
  };
  let morphQueue: VisualSnap[] = [];
  let pendingBounceSnap: VisualSnap | null = null;
  let prevTarget: {
    species: PetSpecies;
    customPackId: string | null;
    pose: PetPose;
    anim: PetAnim;
    mode: 'normal' | 'empty';
  } | null = null;
  let lastReportedPose: PetPose | null = null;
  let fadeToggle = false;
  let clearSpeciesTimer: ReturnType<typeof setTimeout> | null = null;

  function prefersReducedMotion(): boolean {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function lerp(a: number, b: number, t: number): number {
    return a + (b - a) * t;
  }

  function easeInQuad(t: number): number {
    return t * t;
  }

  function easeOutCubic(t: number): number {
    const inv = 1 - t;
    return 1 - inv * inv * inv;
  }

  function easeInOutQuad(t: number): number {
    return t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
  }

  function reportVisualPose(p: PetPose): void {
    if (p !== lastReportedPose) {
      lastReportedPose = p;
      onvisualpose?.(p);
    }
  }

  function stopRaf(): void {
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
  }

  function clearAllPending(): void {
    stopRaf();
    if (clearSpeciesTimer !== null) {
      clearTimeout(clearSpeciesTimer);
      clearSpeciesTimer = null;
    }
    driverMode = 'idle';
    morphQueue = [];
    pendingBounceSnap = null;
  }

  function resetTransformImmediate(): void {
    morphSx = 1;
    morphSy = 1;
    morphY = 0;
    morphRot = 0;
    morphOpacity = 1;
  }

  function ensureRafRunning(): void {
    if (rafId === null) {
      rafId = requestAnimationFrame(stepFrame);
    }
  }

  function startLandBeforeMorph(ts: number): void {
    driverMode = 'land';
    phaseStartTs = ts;
    // Fast natural drop to floor before squashing into next pose (never morph in mid-air!)
    phaseDurationMs = Math.max(50, Math.min(90, Math.round(Math.abs(morphY) * 6 + 42)));
    startSx = morphSx;
    startSy = morphSy;
    startY = morphY;
    startRot = morphRot;
    ensureRafRunning();
  }

  function beginSquashTowardNext(ts: number): void {
    if (morphQueue.length === 0) {
      beginSettleToRest(ts);
      return;
    }
    const next = morphQueue[0];
    const fromBox = getSilhouetteBox(shown.species, shown.pose, shown.anim);
    const toBox = getSilhouetteBox(next.species, next.pose, next.anim);
    activeEnv = computeSwapEnvelope(fromBox, toBox);

    driverMode = 'squash';
    phaseStartTs = ts;
    startSx = morphSx;
    startSy = morphSy;
    startY = morphY;
    startRot = morphRot;

    // Scale remaining squash duration smoothly if interrupting mid-squash (no jump back to 1.0!)
    const totalDrop = Math.max(0.08, Math.abs(1 - activeEnv.syOut));
    const remainingDrop = Math.abs(morphSy - activeEnv.syOut);
    const frac = Math.max(0.45, Math.min(1, remainingDrop / totalDrop));
    const baseMs = morphQueue.length > 1 ? 125 : 135;
    phaseDurationMs = Math.round(baseMs * frac);
    ensureRafRunning();
  }

  function beginReboundAfterSwap(ts: number, hasMoreSteps: boolean): void {
    driverMode = 'rebound';
    phaseStartTs = ts;
    startSx = morphSx;
    startSy = morphSy;
    startY = 0;
    startRot = 0;
    // Pass-through `sit` waypoint rebounds cleanly (~145ms) so stand -> sit -> lie stays unhurried;
    // final destination rebounds with gentle cartoon overshoot (~210ms).
    phaseDurationMs = hasMoreSteps ? 145 : 210;
    ensureRafRunning();
  }

  function beginSettleToRest(ts: number): void {
    if (
      Math.abs(morphSx - 1) < 0.005 &&
      Math.abs(morphSy - 1) < 0.005 &&
      Math.abs(morphY) < 0.2 &&
      Math.abs(morphRot) < 0.2 &&
      Math.abs(morphOpacity - 1) < 0.01
    ) {
      resetTransformImmediate();
      driverMode = 'idle';
      stopRaf();
      return;
    }
    activeEnv = {
      sxOut: 1,
      syOut: 1,
      sxIn: morphSx,
      syIn: morphSy,
      overSx: 1,
      overSy: 1
    };
    driverMode = 'rebound';
    phaseStartTs = ts;
    startSx = morphSx;
    startSy = morphSy;
    startY = morphY;
    startRot = morphRot;
    phaseDurationMs = 140;
    ensureRafRunning();
  }

  function maybeStartGroundBounce(ts: number): boolean {
    if (prefersReducedMotion()) return false;
    if (shown.anim === 'hop') {
      driverMode = 'hop';
      phaseStartTs = ts;
      // 2 brisk finite hops (230ms x 2 = 460ms): always finishes planted on floor BEFORE 1050ms reset!
      phaseDurationMs = 460;
      ensureRafRunning();
      return true;
    }
    if (shown.anim === 'celebrate') {
      driverMode = 'celebrate';
      phaseStartTs = ts;
      // 1 joyful finite leap + wiggle (680ms): always lands cleanly BEFORE 1150ms reset!
      phaseDurationMs = 680;
      ensureRafRunning();
      return true;
    }
    return false;
  }

  function stepFrame(ts: number): void {
    rafId = null;

    if (driverMode === 'idle') {
      return;
    }

    const elapsed = Math.max(0, ts - phaseStartTs);
    const t = Math.min(1, elapsed / Math.max(1, phaseDurationMs));

    if (driverMode === 'reduced-out') {
      // Single-layer fade out (0..48ms) -> swap -> single-layer fade in (48..100ms), 0 ghosting!
      morphOpacity = Number(lerp(startOpacity, 0.08, t).toFixed(3));
      if (t >= 1) {
        const dest = morphQueue[morphQueue.length - 1];
        morphQueue = [];
        if (dest) {
          shownOverride = dest;
          reportVisualPose(dest.pose);
        }
        driverMode = 'reduced-in';
        phaseStartTs = ts;
        phaseDurationMs = 52;
        startOpacity = morphOpacity;
        ensureRafRunning();
        return;
      }
      ensureRafRunning();
      return;
    }

    if (driverMode === 'reduced-in') {
      morphOpacity = Number(lerp(startOpacity, 1, t).toFixed(3));
      if (t >= 1) {
        resetTransformImmediate();
        driverMode = 'idle';
        if (pendingBounceSnap) {
          const next = pendingBounceSnap;
          pendingBounceSnap = null;
          morphQueue = buildMorphQueue(shown, next);
          beginSquashTowardNext(ts);
        }
        return;
      }
      ensureRafRunning();
      return;
    }

    if (driverMode === 'land') {
      // Bring airborne pet smoothly down to ground y=0 with soft landing compression before morphing
      const e = easeInQuad(t);
      morphY = Number(lerp(startY, 0, e).toFixed(2));
      morphRot = Number(lerp(startRot, 0, e).toFixed(2));
      morphSx = Number(lerp(startSx, 1.08, e).toFixed(3));
      morphSy = Number(lerp(startSy, 0.9, e).toFixed(3));
      if (t >= 1) {
        morphY = 0;
        morphRot = 0;
        beginSquashTowardNext(ts);
        return;
      }
      ensureRafRunning();
      return;
    }

    if (driverMode === 'squash') {
      const e = easeInQuad(t);
      morphSx = Number(lerp(startSx, activeEnv.sxOut, e).toFixed(3));
      morphSy = Number(lerp(startSy, activeEnv.syOut, e).toFixed(3));
      morphY = Number(lerp(startY, 0, e).toFixed(2));
      morphRot = Number(lerp(startRot, 0, e).toFixed(2));
      morphOpacity = 1;

      if (t >= 1) {
        const next = morphQueue.shift();
        if (next) {
          shownOverride = next;
          reportVisualPose(next.pose);
          // Match compressed height & width closely on the exact swap frame!
          morphSx = Number(activeEnv.sxIn.toFixed(3));
          morphSy = Number(activeEnv.syIn.toFixed(3));
          morphY = 0;
          morphRot = 0;
          beginReboundAfterSwap(ts, morphQueue.length > 0);
        } else {
          beginSettleToRest(ts);
        }
        return;
      }
      ensureRafRunning();
      return;
    }

    if (driverMode === 'rebound') {
      const hasMore = morphQueue.length > 0;
      if (hasMore) {
        // Crisp pass-through into intermediate `sit` pose
        const e = easeOutCubic(t);
        morphSx = Number(lerp(startSx, 1, e).toFixed(3));
        morphSy = Number(lerp(startSy, 1, e).toFixed(3));
        morphY = Number(lerp(startY, 0, e).toFixed(2));
        morphRot = Number(lerp(startRot, 0, e).toFixed(2));
        if (t >= 1) {
          morphSx = 1;
          morphSy = 1;
          morphY = 0;
          morphRot = 0;
          beginSquashTowardNext(ts);
          return;
        }
      } else {
        // Two-part cartoon rebound: spring to gentle overshoot (0..0.55) -> settle calmly to (1,1) (0.55..1)
        if (t < 0.55) {
          const u = easeOutCubic(t / 0.55);
          morphSx = Number(lerp(startSx, activeEnv.overSx, u).toFixed(3));
          morphSy = Number(lerp(startSy, activeEnv.overSy, u).toFixed(3));
        } else {
          const u = easeInOutQuad((t - 0.55) / 0.45);
          morphSx = Number(lerp(activeEnv.overSx, 1, u).toFixed(3));
          morphSy = Number(lerp(activeEnv.overSy, 1, u).toFixed(3));
        }
        morphY = Number(lerp(startY, 0, easeOutCubic(t)).toFixed(2));
        morphRot = Number(lerp(startRot, 0, easeOutCubic(t)).toFixed(2));
        if (t >= 1) {
          resetTransformImmediate();
          if (!maybeStartGroundBounce(ts)) {
            driverMode = 'idle';
          }
          return;
        }
      }
      ensureRafRunning();
      return;
    }

    if (driverMode === 'hop') {
      // 2 organic hops (280ms each): crouch -> leap -9px -> cushioned land at y=0
      const cycle = (t * 2) % 1;
      if (t >= 1) {
        resetTransformImmediate();
        driverMode = 'idle';
        if (pendingBounceSnap) {
          const next = pendingBounceSnap;
          pendingBounceSnap = null;
          morphQueue = buildMorphQueue(shown, next);
          beginSquashTowardNext(ts);
        }
        return;
      }
      if (cycle < 0.2) {
        const u = cycle / 0.2;
        morphSx = Number(lerp(1, 1.09, u).toFixed(3));
        morphSy = Number(lerp(1, 0.91, u).toFixed(3));
        morphY = Number(lerp(0, 1, u).toFixed(2));
      } else if (cycle < 0.56) {
        const u = (cycle - 0.2) / 0.36;
        const arc = Math.sin(u * Math.PI);
        morphSx = Number(lerp(1.02, 0.94, arc).toFixed(3));
        morphSy = Number(lerp(0.98, 1.07, arc).toFixed(3));
        morphY = Number((-9.5 * arc).toFixed(2));
      } else if (cycle < 0.82) {
        const u = (cycle - 0.56) / 0.26;
        const c = Math.sin(u * Math.PI);
        morphSx = Number((1 + 0.07 * c).toFixed(3));
        morphSy = Number((1 - 0.07 * c).toFixed(3));
        morphY = Number((0.8 * c).toFixed(2));
      } else {
        const u = (cycle - 0.82) / 0.18;
        morphSx = Number(lerp(1.02, 1, u).toFixed(3));
        morphSy = Number(lerp(0.98, 1, u).toFixed(3));
        morphY = 0;
      }
      morphRot = 0;
      ensureRafRunning();
      return;
    }

    if (driverMode === 'celebrate') {
      if (t >= 1) {
        resetTransformImmediate();
        driverMode = 'idle';
        if (pendingBounceSnap) {
          const next = pendingBounceSnap;
          pendingBounceSnap = null;
          morphQueue = buildMorphQueue(shown, next);
          beginSquashTowardNext(ts);
        }
        return;
      }
      if (t < 0.18) {
        const u = t / 0.18;
        morphSx = Number(lerp(1, 1.11, u).toFixed(3));
        morphSy = Number(lerp(1, 0.89, u).toFixed(3));
        morphY = Number(lerp(0, 1.5, u).toFixed(2));
        morphRot = Number(lerp(0, -3.5, u).toFixed(2));
      } else if (t < 0.74) {
        const u = (t - 0.18) / 0.56;
        const arc = Math.sin(u * Math.PI);
        morphSx = Number((1 - 0.05 * arc).toFixed(3));
        morphSy = Number((1 + 0.07 * arc).toFixed(3));
        morphY = Number((-12.5 * arc).toFixed(2));
        morphRot = Number((Math.sin(u * Math.PI * 2) * -8).toFixed(2));
      } else {
        const u = (t - 0.74) / 0.26;
        const c = Math.sin(u * Math.PI);
        morphSx = Number((1 + 0.07 * c).toFixed(3));
        morphSy = Number((1 - 0.07 * c).toFixed(3));
        morphY = Number((0.8 * c).toFixed(2));
        morphRot = 0;
      }
      ensureRafRunning();
    }
  }

  $effect(() => {
    const curSpecies = species;
    const curCustomPackId = customPack?.id ?? null;
    const curPose = pose;
    const curAnim = anim;
    const curMode = mode;
    const curSleeping = sleeping;

    untrack(() => {
      const hidden = typeof document !== 'undefined' && document.hidden;
      const prev = prevTarget;
      prevTarget = {
        species: curSpecies,
        customPackId: curCustomPackId,
        pose: curPose,
        anim: curAnim,
        mode: curMode
      };

      // Local custom pet packs own their 2D canvas zero-ghosting transitions
      if (curCustomPackId !== null) {
        clearAllPending();
        resetTransformImmediate();
        reportVisualPose(curPose);
        if (prev && prev.customPackId !== curCustomPackId && !hidden && curMode === 'normal') {
          fadeToggle = !fadeToggle;
          speciesFadeClass = fadeToggle ? 'is-species-in-a' : 'is-species-in-b';
          const dur = prefersReducedMotion() ? 105 : 210;
          clearSpeciesTimer = setTimeout(() => {
            clearSpeciesTimer = null;
            speciesFadeClass = '';
          }, dur + 25);
        }
        return;
      }

      // Xiaoman owns its own 2D canvas transitions; keep pass-through untouched
      if (curSpecies === 'xiaoman') {
        clearAllPending();
        resetTransformImmediate();
        reportVisualPose(curPose);
        if (
          prev &&
          (prev.species !== 'xiaoman' || prev.customPackId !== null) &&
          !hidden &&
          curMode === 'normal'
        ) {
          fadeToggle = !fadeToggle;
          speciesFadeClass = fadeToggle ? 'is-species-in-a' : 'is-species-in-b';
          const dur = prefersReducedMotion() ? 105 : 210;
          clearSpeciesTimer = setTimeout(() => {
            clearSpeciesTimer = null;
            speciesFadeClass = '';
          }, dur + 25);
        }
        return;
      }

      // First mount, empty mode, or hidden tab -> snap immediately with 0 timers / 0 rAF
      if (!prev || hidden || curMode !== 'normal' || prev.mode !== 'normal') {
        clearAllPending();
        shownOverride = { species: curSpecies, pose: curPose, anim: curAnim };
        resetTransformImmediate();
        speciesFadeClass = '';
        reportVisualPose(curPose);
        return;
      }

      // Switching from Xiaoman or Custom Pack -> SVG pet: clean single-layer fade-in
      if (prev.species === 'xiaoman' || prev.customPackId !== null) {
        clearAllPending();
        shownOverride = { species: curSpecies, pose: curPose, anim: curAnim };
        resetTransformImmediate();
        reportVisualPose(curPose);
        fadeToggle = !fadeToggle;
        speciesFadeClass = fadeToggle ? 'is-species-in-a' : 'is-species-in-b';
        const dur = prefersReducedMotion() ? 105 : 210;
        clearSpeciesTimer = setTimeout(() => {
          clearSpeciesTimer = null;
          speciesFadeClass = '';
        }, dur + 25);
        return;
      }

      // Already asleep and staying asleep -> 0 CPU
      if (curSleeping && shown.pose === 'sleep' && curPose === 'sleep') {
        clearAllPending();
        shownOverride = { species: curSpecies, pose: 'sleep', anim: 'none' };
        resetTransformImmediate();
        reportVisualPose('sleep');
        return;
      }

      const targetSnap: VisualSnap = { species: curSpecies, pose: curPose, anim: curAnim };
      const curShown = shown;
      const shownKey = resolveSvgBranchKey(curShown.species, curShown.pose, curShown.anim);
      const targetKey = resolveSvgBranchKey(curSpecies, curPose, curAnim);

      // Same SVG branch (e.g. stand<->walk<->run or in-place small reaction tilt/perk/nod/shy/pat)
      if (shownKey === targetKey) {
        const animChanged = curShown.anim !== curAnim;
        shownOverride = targetSnap;
        reportVisualPose(curPose);
        morphQueue = [];

        if (driverMode === 'squash' || driverMode === 'land') {
          // Interrupted mid-squash back to the already-displayed pose: rebound smoothly from current squash!
          beginSettleToRest(performance.now());
        } else if (animChanged && (curAnim === 'hop' || curAnim === 'celebrate')) {
          maybeStartGroundBounce(performance.now());
        } else if (
          animChanged &&
          (driverMode === 'hop' || driverMode === 'celebrate') &&
          curAnim !== 'hop' &&
          curAnim !== 'celebrate' &&
          curAnim !== 'none'
        ) {
          // Only cut ground bounce early if switching to an active non-none anim;
          // settling to `none` lets the current hop/celebrate arc land naturally!
          beginSettleToRest(performance.now());
        }
        return;
      }

      // Branch changed -> run strictly single-layer transition!
      if (prefersReducedMotion()) {
        // Reduced motion: 100ms single-layer fade out -> swap -> fade in (zero ghosting, zero bounce)
        morphQueue = [targetSnap];
        driverMode = 'reduced-out';
        phaseStartTs = performance.now();
        phaseDurationMs = 48;
        startOpacity = morphOpacity;
        morphSx = 1;
        morphSy = 1;
        morphY = 0;
        morphRot = 0;
        ensureRafRunning();
        return;
      }

      // If an active hop/celebrate ground bounce is finishing and the next state is non-urgent,
      // wait for the bounce to land cleanly before starting the squash-and-morph transition.
      const isUrgentPose =
        curPose === 'dangle' || curPose === 'fall' || curPose === 'climb' || curPose === 'walk';
      if ((driverMode === 'hop' || driverMode === 'celebrate') && !isUrgentPose && !curSleeping) {
        pendingBounceSnap = targetSnap;
        return;
      }
      pendingBounceSnap = null;

      // Build single or two-step queue (stand/happy/stretch <-> sit <-> lie/sleep)
      morphQueue = buildMorphQueue(shown, targetSnap);
      const nowTs = performance.now();

      // If currently mid-air (e.g., interrupted hop/celebrate), land cleanly to y=0 FIRST before squashing!
      if (morphY < -0.6) {
        startLandBeforeMorph(nowTs);
      } else {
        // Continue seamlessly from current (morphSx, morphSy) without jumping back to 1.0!
        beginSquashTowardNext(nowTs);
      }
    });
  });

  // Cleanup any finite rAF/timer on unmount
  $effect(() => {
    return () => {
      clearAllPending();
    };
  });

  const isMorphing = $derived(
    morphSx !== 1 || morphSy !== 1 || morphY !== 0 || morphRot !== 0 || morphOpacity !== 1
  );

  const morphTransformStyle = $derived(
    !isMorphing
      ? undefined
      : `transform:translate3d(0, ${morphY}px, 0) rotate(${morphRot}deg) scale(${morphSx}, ${morphSy});opacity:${morphOpacity};`
  );

  const displayedBranchKey = $derived(
    customPack
      ? `custom:${customPack.id}`
      : species === 'xiaoman'
        ? 'xiaoman'
        : mode === 'empty'
          ? `${species}:empty`
          : resolveSvgBranchKey(shown.species, shown.pose, shown.anim)
  );
</script>

{#if customPack}
  <span
    class={`pet-custom-wrap ${speciesFadeClass}`}
    style={mode === 'empty'
      ? 'width:88px;height:76px;'
      : `width:${renderWidth}px;height:${renderHeight}px;`}
  >
    <CustomPetSprite
      pack={customPack}
      pose={mode === 'empty' ? 'sleep' : pose}
      anim={mode === 'empty' ? 'none' : anim}
      width={mode === 'empty' ? 88 : renderWidth}
      height={mode === 'empty' ? 76 : renderHeight}
      {facingLeft}
      paused={dormant}
      {peek}
      sleeping={mode === 'empty' ? true : sleeping}
      {moveSpeed}
    />
  </span>
{:else if species === 'xiaoman'}
  <span
    class={`pet-xiaoman-wrap ${speciesFadeClass}`}
    style={mode === 'empty'
      ? 'width:88px;height:76px;'
      : `width:${renderWidth}px;height:${renderHeight}px;`}
  >
    <XiaomanSprite
      pose={mode === 'empty' ? 'sleep' : pose}
      anim={mode === 'empty' ? 'none' : anim}
      width={mode === 'empty' ? 88 : renderWidth}
      height={mode === 'empty' ? 76 : renderHeight}
      paused={dormant}
      {peek}
      {moveSpeed}
      {dragTiltDeg}
      {petting}
      {petBias}
      {petLift}
      {lookX}
      {lookY}
      onclipchange={onxiaomanclip}
    />
  </span>
{:else if mode === 'empty'}
  <PetSvgLayer {species} {pose} {anim} mode="empty" {sleeping} />
{:else}
  <span
    class={`pet-sprite-stage ${speciesFadeClass}`}
    style={`width:${renderWidth}px;height:${renderHeight}px;`}
    data-visual-branch={displayedBranchKey}
    data-visual-pose={shown.pose}
    data-visual-anim={shown.anim}
  >
    <span class="pet-sprite-morph-wrap" class:is-morphing={isMorphing} style={morphTransformStyle}>
      <PetSvgLayer
        species={shown.species}
        pose={shown.pose}
        anim={shown.anim}
        mode="normal"
        {eyeX}
        {eyeY}
        {compact}
        size={renderWidth}
        {sleeping}
        {walkCycles}
        {typingPace}
        {moveSpeed}
      />
    </span>
  </span>
{/if}

<style>
  .pet-xiaoman-wrap,
  .pet-custom-wrap {
    position: relative;
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transition: width 180ms cubic-bezier(0.22, 1, 0.36, 1),
      height 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .pet-sprite-stage {
    position: relative;
    display: inline-block;
    flex-shrink: 0;
    transition: width 180ms cubic-bezier(0.22, 1, 0.36, 1),
      height 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  /* Single-layer foot-anchored cartoon squash-swap-rebound wrapper (zero dual-layer ghosting) */
  .pet-sprite-morph-wrap {
    display: block;
    width: 100%;
    height: 100%;
    transform-origin: center bottom;
  }

  .pet-sprite-morph-wrap.is-morphing {
    will-change: transform, opacity;
  }

  .is-species-in-a {
    animation: zm-sprite-species-in-a 210ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .is-species-in-b {
    animation: zm-sprite-species-in-b 210ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  @keyframes zm-sprite-species-in-a {
    0% {
      opacity: 0.1;
      transform: scale(0.94);
    }
    100% {
      opacity: 1;
      transform: scale(1);
    }
  }

  @keyframes zm-sprite-species-in-b {
    0% {
      opacity: 0.1;
      transform: scale(0.94);
    }
    100% {
      opacity: 1;
      transform: scale(1);
    }
  }

  @keyframes zm-sprite-fade-in-reduced-a {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes zm-sprite-fade-in-reduced-b {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pet-xiaoman-wrap,
    .pet-sprite-stage {
      transition-duration: 0ms;
    }

    .is-species-in-a {
      animation: zm-sprite-fade-in-reduced-a 100ms linear 1;
    }

    .is-species-in-b {
      animation: zm-sprite-fade-in-reduced-b 100ms linear 1;
    }
  }
</style>
