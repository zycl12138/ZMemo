<script lang="ts">
  import { untrack } from 'svelte';
  import type { PetAnim, PetPose, PetSpecies } from './species';
  import PetSvgLayer, { type SvgPetSpecies } from './PetSvgLayer.svelte';
  import XiaomanSprite from './xiaoman/XiaomanSprite.svelte';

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
    walkCycles?: number;
    typingPace?: 'normal' | 'fast';
    /** Perched behind an edge: photo pets show only head and chest. */
    peek?: boolean;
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
    peek = false
  }: Props = $props();

  const renderWidth = $derived(size ?? (compact ? 42 : 52));
  const renderHeight = $derived(
    size ? Math.round((size * 52) / 60) : compact ? 36 : 45
  );

  function hasCustomSvgHabit(sp: SvgPetSpecies, p: PetPose, a: PetAnim): boolean {
    if (a === 'alert' || a === 'scratch') return true;
    if (sp === 'cat') {
      return (
        a === 'lick-paw' ||
        a === 'knead' ||
        a === 'loaf' ||
        a === 'stretch' ||
        a === 'pounce' ||
        a === 'push-ball' ||
        a === 'bat-edge' ||
        a === 'snub'
      );
    }
    if (sp === 'puppy') {
      return (
        a === 'chase-tail' ||
        a === 'dig' ||
        a === 'wait-lie' ||
        a === 'fetch-ball' ||
        a === 'greet' ||
        (a === 'wag' && p === 'happy')
      );
    }
    return a === 'pixel-beep' || a === 'pixel-scan' || a === 'pixel-charge';
  }

  /**
   * Stable visual branch key identifying WHICH rendered SVG subtree is active.
   * - `stand`, `walk`, and `run` share one standing/walking body subtree (no ghosting when starting/stopping walk or sprinting).
   * - In-place small reactions (`tilt`/`perk`/`nod`/`shy`/`pat`) keep the current `stand`/`sit`/`lie` branch intact.
   * - Entering OR leaving any custom habit SVG (`lick-paw`, `stretch`, `loaf`, `chase-tail`, etc.), changing `pose`,
   *   entering/waking `sleep`, or switching species changes the key and triggers a finite ~220ms crossfade + morph.
   */
  function resolveVisualBranchKey(
    sp: PetSpecies,
    p: PetPose,
    a: PetAnim,
    m: 'normal' | 'empty'
  ): string {
    if (m === 'empty') return `${sp}:empty`;
    if (sp === 'xiaoman') return 'xiaoman';
    if (hasCustomSvgHabit(sp, p, a)) return `${sp}:habit:${a}`;
    if (p === 'sleep') return `${sp}:sleep`;
    if (p === 'stand' || p === 'walk') return `${sp}:stand-walk`;
    return `${sp}:${p}`;
  }

  function visualHeightRank(p: PetPose, a: PetAnim): number {
    if (p === 'lie' || p === 'sleep' || a === 'loaf' || a === 'wait-lie') return 0;
    if (p === 'sit' || p === 'petted' || p === 'worried' || a === 'lick-paw' || a === 'knead') {
      return 1;
    }
    return 2;
  }

  const visualBranchKey = $derived(resolveVisualBranchKey(species, pose, anim, mode));

  interface OutgoingSnapshot {
    species: SvgPetSpecies;
    pose: PetPose;
    anim: PetAnim;
    seq: number;
  }

  let outgoingSnap = $state<OutgoingSnapshot | null>(null);
  let incomingClass = $state('');
  let speciesFadeClass = $state('');

  // Plain non-reactive tracking fields so `$effect` never self-loops (Svelte 5 safe)
  let prevState: {
    species: PetSpecies;
    pose: PetPose;
    anim: PetAnim;
    mode: 'normal' | 'empty';
    branchKey: string;
  } | null = null;
  let crossSeq = 0;
  let morphToggle = false;
  let clearOutgoingTimer: ReturnType<typeof setTimeout> | null = null;
  let clearSpeciesTimer: ReturnType<typeof setTimeout> | null = null;

  function prefersReducedMotion(): boolean {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function clearCrossTimers(): void {
    if (clearOutgoingTimer !== null) {
      clearTimeout(clearOutgoingTimer);
      clearOutgoingTimer = null;
    }
    if (clearSpeciesTimer !== null) {
      clearTimeout(clearSpeciesTimer);
      clearSpeciesTimer = null;
    }
  }

  function finishOutgoing(seq: number): void {
    if (outgoingSnap && outgoingSnap.seq === seq) {
      outgoingSnap = null;
    }
    if (clearOutgoingTimer !== null) {
      clearTimeout(clearOutgoingTimer);
      clearOutgoingTimer = null;
    }
  }

  $effect(() => {
    const curSpecies = species;
    const curPose = pose;
    const curAnim = anim;
    const curMode = mode;
    const curSleeping = sleeping;
    const curKey = visualBranchKey;

    untrack(() => {
      const hidden = typeof document !== 'undefined' && document.hidden;
      const prev = prevState;
      prevState = {
        species: curSpecies,
        pose: curPose,
        anim: curAnim,
        mode: curMode,
        branchKey: curKey
      };

      if (!prev || hidden || curMode !== 'normal' || prev.mode !== 'normal') {
        clearCrossTimers();
        outgoingSnap = null;
        incomingClass = '';
        speciesFadeClass = '';
        return;
      }

      // Switching to or from Xiaoman (canvas <-> SVG): brief smooth opacity settle
      if (prev.species !== curSpecies && (prev.species === 'xiaoman' || curSpecies === 'xiaoman')) {
        clearCrossTimers();
        outgoingSnap = null;
        incomingClass = '';
        morphToggle = !morphToggle;
        speciesFadeClass = morphToggle ? 'is-species-in-a' : 'is-species-in-b';
        const dur = prefersReducedMotion() ? 120 : 220;
        clearSpeciesTimer = setTimeout(() => {
          clearSpeciesTimer = null;
          speciesFadeClass = '';
        }, dur + 30);
        return;
      }

      if (curSpecies === 'xiaoman' || prev.species === 'xiaoman') {
        return;
      }

      // Skip transitions only if already asleep and staying asleep
      if (curSleeping && prev.pose === 'sleep' && curPose === 'sleep') {
        clearCrossTimers();
        outgoingSnap = null;
        incomingClass = '';
        return;
      }

      if (prev.branchKey !== curKey) {
        if (clearOutgoingTimer !== null) {
          clearTimeout(clearOutgoingTimer);
          clearOutgoingTimer = null;
        }

        const seq = ++crossSeq;
        outgoingSnap = {
          species: prev.species,
          pose: prev.pose,
          anim: prev.anim,
          seq
        };

        const prevRank = visualHeightRank(prev.pose, prev.anim);
        const curRank = visualHeightRank(curPose, curAnim);
        morphToggle = !morphToggle;
        if (curRank < prevRank) {
          incomingClass = morphToggle ? 'is-cross-down-a' : 'is-cross-down-b';
        } else if (curRank > prevRank) {
          incomingClass = morphToggle ? 'is-cross-up-a' : 'is-cross-up-b';
        } else {
          incomingClass = morphToggle ? 'is-cross-same-a' : 'is-cross-same-b';
        }

        const dur = prefersReducedMotion() ? 115 : 235;
        clearOutgoingTimer = setTimeout(() => {
          clearOutgoingTimer = null;
          if (outgoingSnap && outgoingSnap.seq === seq) {
            outgoingSnap = null;
          }
        }, dur + 25);
      }
    });
  });

  // Clean up any pending finite transition timer on unmount
  $effect(() => {
    return () => {
      clearCrossTimers();
    };
  });
</script>

{#if species === 'xiaoman'}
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
      paused={sleeping}
      {peek}
    />
  </span>
{:else if mode === 'empty'}
  <PetSvgLayer {species} {pose} {anim} mode="empty" {sleeping} />
{:else}
  <span
    class={`pet-sprite-stage ${speciesFadeClass}`}
    style={`width:${renderWidth}px;height:${renderHeight}px;`}
    data-visual-branch={visualBranchKey}
  >
    {#if outgoingSnap}
      {@const snap = outgoingSnap}
      {#key snap.seq}
        <span
          class="pet-sprite-layer is-outgoing"
          aria-hidden="true"
          onanimationend={() => finishOutgoing(snap.seq)}
        >
          <PetSvgLayer
            species={snap.species}
            pose={snap.pose}
            anim={snap.anim}
            mode="normal"
            size={renderWidth}
            {compact}
            sleeping={true}
            frozen={true}
          />
        </span>
      {/key}
    {/if}
    <span class={`pet-sprite-layer is-current ${incomingClass}`}>
      <PetSvgLayer
        {species}
        {pose}
        {anim}
        mode="normal"
        {eyeX}
        {eyeY}
        {compact}
        size={renderWidth}
        {sleeping}
        {walkCycles}
        {typingPace}
      />
    </span>
  </span>
{/if}

<style>
  .pet-xiaoman-wrap {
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

  .pet-sprite-layer {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    width: 100%;
    height: 100%;
    display: block;
    transform-origin: center bottom;
  }

  .pet-sprite-layer.is-outgoing {
    pointer-events: none;
    z-index: 1;
    animation: zm-sprite-cross-out 220ms cubic-bezier(0.4, 0, 1, 1) 1 forwards;
  }

  .pet-sprite-layer.is-current {
    position: relative;
    z-index: 2;
  }

  .pet-sprite-layer.is-current.is-cross-down-a {
    animation: zm-sprite-cross-down-a 235ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .pet-sprite-layer.is-current.is-cross-down-b {
    animation: zm-sprite-cross-down-b 235ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .pet-sprite-layer.is-current.is-cross-up-a {
    animation: zm-sprite-cross-up-a 235ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .pet-sprite-layer.is-current.is-cross-up-b {
    animation: zm-sprite-cross-up-b 235ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .pet-sprite-layer.is-current.is-cross-same-a {
    animation: zm-sprite-cross-same-a 220ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .pet-sprite-layer.is-current.is-cross-same-b {
    animation: zm-sprite-cross-same-b 220ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .is-species-in-a {
    animation: zm-sprite-species-in-a 210ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .is-species-in-b {
    animation: zm-sprite-species-in-b 210ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  @keyframes zm-sprite-cross-out {
    0% {
      opacity: 1;
      transform: scale(1, 1);
    }
    55% {
      opacity: 0.65;
      transform: scale(1.015, 0.985);
    }
    100% {
      opacity: 0;
      transform: scale(1.02, 0.97);
    }
  }

  @keyframes zm-sprite-cross-down-a {
    0% {
      opacity: 0.15;
      transform: translate3d(0, -1.2px, 0) scale(0.97, 1.04);
    }
    55% {
      opacity: 0.92;
      transform: translate3d(0, 0.4px, 0) scale(1.03, 0.97);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-sprite-cross-down-b {
    0% {
      opacity: 0.15;
      transform: translate3d(0, -1.2px, 0) scale(0.97, 1.04);
    }
    55% {
      opacity: 0.92;
      transform: translate3d(0, 0.4px, 0) scale(1.03, 0.97);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-sprite-cross-up-a {
    0% {
      opacity: 0.15;
      transform: translate3d(0, 1.2px, 0) scale(1.04, 0.94);
    }
    55% {
      opacity: 0.92;
      transform: translate3d(0, -0.4px, 0) scale(0.98, 1.025);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-sprite-cross-up-b {
    0% {
      opacity: 0.15;
      transform: translate3d(0, 1.2px, 0) scale(1.04, 0.94);
    }
    55% {
      opacity: 0.92;
      transform: translate3d(0, -0.4px, 0) scale(0.98, 1.025);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
  }

  @keyframes zm-sprite-cross-same-a {
    0% {
      opacity: 0.15;
      transform: scale(0.98, 1.02);
    }
    55% {
      opacity: 0.92;
      transform: scale(1.015, 0.985);
    }
    100% {
      opacity: 1;
      transform: scale(1, 1);
    }
  }

  @keyframes zm-sprite-cross-same-b {
    0% {
      opacity: 0.15;
      transform: scale(0.98, 1.02);
    }
    55% {
      opacity: 0.92;
      transform: scale(1.015, 0.985);
    }
    100% {
      opacity: 1;
      transform: scale(1, 1);
    }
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

  @keyframes zm-sprite-fade-out-reduced {
    from {
      opacity: 1;
    }
    to {
      opacity: 0;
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

    .pet-sprite-layer.is-outgoing {
      animation: zm-sprite-fade-out-reduced 110ms linear 1 forwards;
    }

    .pet-sprite-layer.is-current.is-cross-down-a,
    .pet-sprite-layer.is-current.is-cross-up-a,
    .pet-sprite-layer.is-current.is-cross-same-a,
    .is-species-in-a {
      animation: zm-sprite-fade-in-reduced-a 110ms linear 1;
    }

    .pet-sprite-layer.is-current.is-cross-down-b,
    .pet-sprite-layer.is-current.is-cross-up-b,
    .pet-sprite-layer.is-current.is-cross-same-b,
    .is-species-in-b {
      animation: zm-sprite-fade-in-reduced-b 110ms linear 1;
    }
  }
</style>
