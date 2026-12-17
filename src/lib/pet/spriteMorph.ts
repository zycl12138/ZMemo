import type { PetAnim, PetPose, PetSpecies } from './species';
import type { SvgPetSpecies } from './PetSvgLayer.svelte';

export interface VisualSnap {
  species: SvgPetSpecies;
  pose: PetPose;
  anim: PetAnim;
}

export interface SilhouetteBox {
  /** Approximate visual silhouette width in SVG viewBox units. */
  w: number;
  /** Approximate visual silhouette height from feet to crown in SVG viewBox units. */
  h: number;
  /** Vertical posture tier: 0 = lie/sleep, 1 = sit/mid, 2 = stand/happy/high. */
  rank: 0 | 1 | 2;
}

export function hasCustomSvgHabit(sp: SvgPetSpecies, p: PetPose, a: PetAnim): boolean {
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
 * Stable visual branch key identifying WHICH SVG drawing is rendered.
 * `stand`, `walk`, and `run` share one upright branch so starting/stopping walk or sprinting never triggers a swap.
 * In-place small reactions (`tilt`/`perk`/`nod`/`shy`/`pat`) stay inside the current `stand`/`sit`/`lie` branch.
 */
export function resolveSvgBranchKey(sp: SvgPetSpecies, p: PetPose, a: PetAnim): string {
  if (hasCustomSvgHabit(sp, p, a)) return `${sp}:habit:${a}`;
  if (p === 'sleep') return `${sp}:sleep`;
  if (p === 'stand' || p === 'walk') return `${sp}:stand-walk`;
  return `${sp}:${p}`;
}

export function getSilhouetteBox(sp: SvgPetSpecies, p: PetPose, a: PetAnim): SilhouetteBox {
  if (sp === 'cat') {
    if (a === 'loaf' || p === 'lie') return { w: 36, h: 27, rank: 0 };
    if (p === 'sleep') return { w: 42, h: 21, rank: 0 };
    if (a === 'stretch') return { w: 46, h: 30, rank: 2 };
    if (
      p === 'sit' ||
      p === 'petted' ||
      p === 'worried' ||
      a === 'lick-paw' ||
      a === 'knead' ||
      a === 'snub'
    ) {
      return { w: 32, h: 37, rank: 1 };
    }
    return { w: 36, h: 40, rank: 2 };
  }

  if (sp === 'puppy') {
    if (a === 'wait-lie' || p === 'lie') return { w: 42, h: 18, rank: 0 };
    if (p === 'sleep') return { w: 42, h: 20, rank: 0 };
    if (p === 'sit' || p === 'petted' || p === 'worried') {
      return { w: 34, h: 36, rank: 1 };
    }
    return { w: 38, h: 39, rank: 2 };
  }

  // pixel (viewBox 28x24)
  if (p === 'lie') return { w: 18, h: 15, rank: 0 };
  if (p === 'sleep') return { w: 18, h: 13, rank: 0 };
  if (p === 'sit' || p === 'petted' || p === 'worried' || a === 'pixel-charge') {
    return { w: 16, h: 19, rank: 1 };
  }
  return { w: 16, h: 20, rank: 2 };
}

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

export interface SwapEnvelope {
  /** Scale of OLD pose right at the squash nadir (just before swap). */
  sxOut: number;
  syOut: number;
  /** Scale of NEW pose on the exact swap frame so height & width closely match the old nadir! */
  sxIn: number;
  syIn: number;
  /** Gentle cartoon overshoot peak during rebound before settling to (1, 1). */
  overSx: number;
  overSy: number;
}

/**
 * Compute foot-anchored squash-and-swap scale factors so the old silhouette's nadir
 * matches the new silhouette's starting height and width closely on the swap frame.
 */
export function computeSwapEnvelope(from: SilhouetteBox, to: SilhouetteBox): SwapEnvelope {
  const targetH = Math.min(from.h, to.h) * 0.84;
  const syOut = clamp(targetH / from.h, 0.56, 0.88);
  const nadirH = from.h * syOut;
  const syIn = clamp(nadirH / to.h, 0.58, 1.18);

  const targetW = Math.max(from.w, to.w) * 1.08;
  const sxOut = clamp(targetW / from.w, 1.06, 1.24);
  const nadirW = from.w * sxOut;
  const sxIn = clamp(nadirW / to.w, 0.86, 1.24);

  // Rising transitions get a lively slight vertical stretch overshoot; lowering transitions get a gentle cushioned settle
  const rising = to.h >= from.h;
  const overSx = rising ? 0.96 : 1.035;
  const overSy = rising ? 1.055 : 0.965;

  return { sxOut, syOut, sxIn, syIn, overSx, overSy };
}

function isAirOrWallPose(p: PetPose, a: PetAnim): boolean {
  return (
    p === 'dangle' ||
    p === 'fall' ||
    p === 'climb' ||
    a === 'dangle' ||
    a === 'pickup' ||
    a === 'climb' ||
    a === 'mantle'
  );
}

/**
 * Build visual transition waypoint queue from `from` to `to`.
 * Large height changes (rank 2 <-> rank 0, e.g., jump/stand/stretch <-> lie/sleep)
 * ALWAYS route through an intermediate `sit` pose so the cartoon pet steps naturally
 * stand/jump -> sit -> lie (and lie -> sit -> stand/jump).
 */
export function buildMorphQueue(from: VisualSnap, to: VisualSnap): VisualSnap[] {
  if (
    from.species === to.species &&
    !isAirOrWallPose(from.pose, from.anim) &&
    !isAirOrWallPose(to.pose, to.anim)
  ) {
    const fromBox = getSilhouetteBox(from.species, from.pose, from.anim);
    const toBox = getSilhouetteBox(to.species, to.pose, to.anim);
    if (Math.abs(fromBox.rank - toBox.rank) >= 2) {
      return [
        { species: to.species, pose: 'sit', anim: 'none' },
        to
      ];
    }
  }
  return [to];
}

export function isSvgSpecies(sp: PetSpecies): sp is SvgPetSpecies {
  return sp === 'puppy' || sp === 'cat' || sp === 'pixel';
}
