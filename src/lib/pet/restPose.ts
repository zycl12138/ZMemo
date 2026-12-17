import type { HabitTimeBand } from './habits';
import type { HabitProfile, PetAnim } from './species';

export type RestPose = 'stand' | 'sit' | 'lie';

export type RestSettleKind =
  | 'preserve'
  | 'after-move'
  | 'explicit-sit'
  | 'enter-lie'
  | 'natural';

export const REST_DWELL_MIN_MS = 60_000;
export const REST_DWELL_MAX_MS = 180_000;
export const AFTER_MOVE_STAND_MIN_MS = 5_000;
export const AFTER_MOVE_STAND_MAX_MS = 15_000;
export const RECENT_INTERACTION_WINDOW_MS = 60_000;

/** Dual hysteresis thresholds for in-window ball chase (`walk` <-> `run`, logical px/s). */
export const INWINDOW_RUN_ENTER_SPEED = 132;
export const INWINDOW_RUN_EXIT_SPEED = 100;

export interface RestPoseWeights {
  stand: number;
  sit: number;
  lie: number;
}

export interface RestPoseProfileSpec {
  byTime: Readonly<Record<HabitTimeBand, RestPoseWeights>>;
  /** Multipliers applied when the user just returned or recently interacted. */
  recentScale: RestPoseWeights;
}

export interface RestPoseContext {
  profile: HabitProfile;
  timeBand: HabitTimeBand;
  recentInteraction: boolean;
  recentReturn: boolean;
  allowLie: boolean;
}

/**
 * Data-driven species rest-pose instinct table (mirrors Rust `pet_physics::rest_pose`).
 * - Cat (`cat`, `xiaoman`): loves lying down, then sitting, rarely stands; even lazier midday & late-night, livelier morning & evening.
 * - Puppy: sits & lies plenty, stands noticeably more than cats; leans stand/sit right after user return or interaction.
 * - Pixel: primarily stands, occasionally sits, rarely folds into compact standby (`lie`).
 */
export const REST_POSE_TABLE: Readonly<Record<HabitProfile, RestPoseProfileSpec>> = {
  cat: {
    byTime: {
      morning: { stand: 18, sit: 42, lie: 40 },
      daytime: { stand: 6, sit: 28, lie: 66 },
      evening: { stand: 18, sit: 42, lie: 40 },
      'late-night': { stand: 4, sit: 20, lie: 76 }
    },
    recentScale: { stand: 1.15, sit: 1.1, lie: 0.9 }
  },
  puppy: {
    byTime: {
      morning: { stand: 28, sit: 40, lie: 32 },
      daytime: { stand: 22, sit: 40, lie: 38 },
      evening: { stand: 26, sit: 40, lie: 34 },
      'late-night': { stand: 14, sit: 36, lie: 50 }
    },
    recentScale: { stand: 1.85, sit: 1.35, lie: 0.25 }
  },
  pixel: {
    byTime: {
      morning: { stand: 70, sit: 22, lie: 8 },
      daytime: { stand: 70, sit: 22, lie: 8 },
      evening: { stand: 68, sit: 24, lie: 8 },
      'late-night': { stand: 56, sit: 28, lie: 16 }
    },
    recentScale: { stand: 1.15, sit: 1.0, lie: 0.5 }
  }
};

function clampUnit(v: number): number {
  if (!Number.isFinite(v)) return 0.5;
  return Math.max(0, Math.min(0.999999, v));
}

function restPoseOrder(pose: RestPose): number {
  if (pose === 'stand') return 0;
  if (pose === 'sit') return 1;
  return 2;
}

export function isRestPose(pose: string): pose is RestPose {
  return pose === 'stand' || pose === 'sit' || pose === 'lie';
}

export function isAdjacentRestTransition(from: RestPose, to: RestPose): boolean {
  return Math.abs(restPoseOrder(from) - restPoseOrder(to)) === 1;
}

export function resolveRestPoseWeights(ctx: RestPoseContext): RestPoseWeights {
  const spec = REST_POSE_TABLE[ctx.profile];
  const base = spec.byTime[ctx.timeBand];
  const boosted = ctx.recentInteraction || ctx.recentReturn;

  const scale = (value: number, factor: number): number => {
    if (value <= 0) return 0;
    return boosted ? Math.max(1, Math.round(value * factor)) : value;
  };

  return {
    stand: scale(base.stand, spec.recentScale.stand),
    sit: scale(base.sit, spec.recentScale.sit),
    lie: ctx.allowLie ? scale(base.lie, spec.recentScale.lie) : 0
  };
}

/**
 * Advance one step along the adjacent chain `stand <-> sit <-> lie`.
 * Never jumps directly between `stand` and `lie`.
 */
export function pickNextRestPose(
  current: RestPose,
  ctx: RestPoseContext,
  afterMoveStand: boolean,
  randFloat: number = Math.random()
): RestPose {
  if (afterMoveStand && current === 'stand') {
    return 'sit';
  }
  if (current === 'stand' || current === 'lie') {
    return 'sit';
  }
  if (!ctx.allowLie) {
    return 'stand';
  }
  const weights = resolveRestPoseWeights(ctx);
  const total = weights.stand + weights.lie;
  if (total <= 0) {
    return 'lie';
  }
  const cursor = clampUnit(randFloat) * total;
  return cursor < weights.stand ? 'stand' : 'lie';
}

/**
 * Pick a species-appropriate rest pose after non-locomotion activities or initialization.
 * If `fromPose` is provided, avoids jumping directly between `stand` and `lie`.
 */
export function pickNaturalRestPose(
  ctx: RestPoseContext,
  fromPose: RestPose | null = null,
  randFloat: number = Math.random()
): RestPose {
  const weights = resolveRestPoseWeights(ctx);
  const total = weights.stand + weights.sit + weights.lie;
  let picked: RestPose = 'sit';
  if (total > 0) {
    let cursor = clampUnit(randFloat) * total;
    if (cursor < weights.stand) {
      picked = 'stand';
    } else {
      cursor -= weights.stand;
      picked = cursor < weights.sit ? 'sit' : 'lie';
    }
  }
  if (!ctx.allowLie && picked === 'lie') {
    picked = 'sit';
  }
  if (fromPose !== null && Math.abs(restPoseOrder(fromPose) - restPoseOrder(picked)) > 1) {
    return 'sit';
  }
  return picked;
}

/**
 * Compute dwell duration before the next rest-pose transition.
 * - Right after walking/running (`afterMoveStand`): 5..=15 seconds in `stand`.
 * - Normal idle rest: 60..=180 seconds (1..=3 minutes), biased longer for species-favored poses.
 */
export function pickRestDwellMs(
  pose: RestPose,
  ctx: RestPoseContext,
  afterMoveStand: boolean,
  randFloat: number = Math.random()
): number {
  const r = clampUnit(randFloat);
  if (afterMoveStand && pose === 'stand') {
    return Math.round(
      AFTER_MOVE_STAND_MIN_MS + r * (AFTER_MOVE_STAND_MAX_MS - AFTER_MOVE_STAND_MIN_MS)
    );
  }
  const weights = resolveRestPoseWeights(ctx);
  const total = Math.max(1, weights.stand + weights.sit + weights.lie);
  const share = Math.max(0, Math.min(1, weights[pose] / total));
  const minMs = REST_DWELL_MIN_MS + Math.round(share * 60_000);
  const maxMs = Math.max(minMs, 75_000 + Math.round(share * 105_000));
  const raw = minMs + Math.round(r * (maxMs - minMs));
  return Math.max(REST_DWELL_MIN_MS, Math.min(REST_DWELL_MAX_MS, raw));
}

/**
 * Hysteresis classifier for `walk` vs `run` animation based on horizontal/2D movement speed.
 */
export function resolveLocomotionAnim(
  currentAnim: PetAnim | string,
  speedPxPerSec: number,
  enterSpeed: number = INWINDOW_RUN_ENTER_SPEED,
  exitSpeed: number = INWINDOW_RUN_EXIT_SPEED
): 'walk' | 'run' {
  const speed = Number.isFinite(speedPxPerSec) ? Math.abs(speedPxPerSec) : 0;
  if (currentAnim === 'run') {
    return speed < exitSpeed ? 'walk' : 'run';
  }
  return speed >= enterSpeed ? 'run' : 'walk';
}
