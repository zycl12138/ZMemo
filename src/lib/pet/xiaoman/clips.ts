import type { PetAnim, PetPose, PetSpecies } from '../species';
import { NEUTRAL_PART_DEFORM, type PartDeformParams } from './partMesh';
import alertSheet from './assets/sheets/alert.webp';
import batPawSheet from './assets/sheets/bat_paw.webp';
import bellyRollSheet from './assets/sheets/belly_roll.webp';
import blinkPurrSheet from './assets/sheets/blink_purr.webp';
import climbSheet from './assets/sheets/climb.webp';
import dangleSheet from './assets/sheets/dangle.webp';
import eatSheet from './assets/sheets/eat.webp';
import groomSheet from './assets/sheets/groom.webp';
import kneadSheet from './assets/sheets/knead.webp';
import peekSheet from './assets/sheets/peek.webp';
import pounceSheet from './assets/sheets/pounce.webp';
import poutSheet from './assets/sheets/pout.webp';
import scratchSheet from './assets/sheets/scratch.webp';
import sleepSheet from './assets/sheets/sleep.webp';
import standIdleSheet from './assets/sheets/stand_idle.webp';
import standToLieSheet from './assets/sheets/stand_to_lie.webp';
import stretchSheet from './assets/sheets/stretch.webp';
import trotSheet from './assets/sheets/trot.webp';
import walkSheet from './assets/sheets/walk.webp';
import yawnSheet from './assets/sheets/yawn.webp';

/**
 * Single switch controlling Xiaoman's supine belly roll (`belly_roll.webp`).
 * Flipped to `true` in Wave 12 now that Xiaoman has a verified 8-frame real-cat belly roll atlas.
 */
export const XIAOMAN_ROLL_ENABLED = true;

/** Returns whether supine rolling (`roll`/`belly_roll`) is enabled for the given pet species. */
export function isRollAllowedForSpecies(species: PetSpecies | null | undefined): boolean {
  if (species === 'xiaoman') return XIAOMAN_ROLL_ENABLED;
  return true;
}

export type AtlasId =
  | 'walk'
  | 'trot'
  | 'stand_idle'
  | 'blink_purr'
  | 'stand_to_lie'
  | 'sleep'
  | 'stretch'
  | 'groom'
  | 'yawn'
  | 'knead'
  | 'scratch'
  | 'eat'
  | 'bat_paw'
  | 'belly_roll'
  | 'climb'
  | 'pounce'
  | 'dangle'
  | 'peek'
  | 'alert'
  | 'pout';

export interface AtlasDef {
  id: AtlasId;
  src: string;
  cols: number;
  rows: number;
  frameCount: number;
  tileSize: number;
  /** Core resting atlases stay resident while Xiaoman is mounted to keep common transitions instant. */
  core?: boolean;
}

/**
 * All 16 studio-grade RGBA WebP sprite-sheet atlases (256x256 per frame).
 * Importing URL strings alone costs zero image decode and zero memory until `loadAtlas()` runs.
 */
export const ATLASES: Readonly<Record<AtlasId, AtlasDef>> = {
  walk: { id: 'walk', src: walkSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  trot: { id: 'trot', src: trotSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  stand_idle: {
    id: 'stand_idle',
    src: standIdleSheet,
    cols: 4,
    rows: 2,
    frameCount: 8,
    tileSize: 256,
    core: true
  },
  blink_purr: {
    id: 'blink_purr',
    src: blinkPurrSheet,
    cols: 4,
    rows: 2,
    frameCount: 8,
    tileSize: 256,
    core: true
  },
  stand_to_lie: {
    id: 'stand_to_lie',
    src: standToLieSheet,
    cols: 4,
    rows: 2,
    frameCount: 8,
    tileSize: 256
  },
  sleep: {
    id: 'sleep',
    src: sleepSheet,
    cols: 4,
    rows: 2,
    frameCount: 8,
    tileSize: 256,
    core: true
  },
  stretch: { id: 'stretch', src: stretchSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  groom: { id: 'groom', src: groomSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  yawn: { id: 'yawn', src: yawnSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  knead: { id: 'knead', src: kneadSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  scratch: { id: 'scratch', src: scratchSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  eat: { id: 'eat', src: eatSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  bat_paw: { id: 'bat_paw', src: batPawSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  belly_roll: {
    id: 'belly_roll',
    src: bellyRollSheet,
    cols: 4,
    rows: 2,
    frameCount: 8,
    tileSize: 256
  },
  climb: { id: 'climb', src: climbSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  pounce: { id: 'pounce', src: pounceSheet, cols: 4, rows: 2, frameCount: 8, tileSize: 256 },
  dangle: { id: 'dangle', src: dangleSheet, cols: 2, rows: 2, frameCount: 4, tileSize: 256 },
  peek: { id: 'peek', src: peekSheet, cols: 2, rows: 2, frameCount: 4, tileSize: 256 },
  alert: { id: 'alert', src: alertSheet, cols: 2, rows: 2, frameCount: 4, tileSize: 256 },
  pout: { id: 'pout', src: poutSheet, cols: 2, rows: 2, frameCount: 4, tileSize: 256 }
};

export const CORE_ATLASES: ReadonlySet<AtlasId> = new Set<AtlasId>([
  'stand_idle',
  'sleep',
  'blink_purr'
]);

export type ClipId =
  | 'stand'
  | 'walk'
  | 'trot'
  | 'sit'
  | 'loaf'
  | 'sleep'
  | 'pet_purr'
  | 'stretch'
  | 'groom'
  | 'yawn'
  | 'knead'
  | 'scratch'
  | 'eat'
  | 'bat_paw'
  | 'belly_roll'
  | 'climb'
  | 'pounce'
  | 'hop'
  | 'airborne'
  | 'dangle'
  | 'peek'
  | 'alert'
  | 'pout';

/** Expressive slow clips enhanced with sub-frame opaque-overlap optical tweening (~18-20fps). */
export const SMOOTH_TWEEN_CLIPS: ReadonlySet<ClipId> = new Set<ClipId>([
  'pet_purr',
  'belly_roll',
  'knead',
  'groom',
  'stretch',
  'yawn',
  'pout',
  'alert',
  'stand'
]);

export const TWEEN_SUBSTEP_MS = 52;

export type RestClipId = 'stand' | 'sit' | 'loaf';

export interface ClipDef {
  id: ClipId;
  atlas: AtlasId;
  /** Sequence of tile indices inside `atlas`. */
  frames: readonly number[];
  /** Authentic per-frame durations (ms), matching `frames.length`. */
  durations: readonly number[];
  /** Resting tile index inside `atlas` when settled (0 timers). */
  settleFrame: number;
  /** Whether the clip loops continuously until the scene changes. */
  loop: boolean;
  /** Planted 4-paw frames used when leaving locomotion cleanly. */
  compactFrames?: readonly number[];
}

/** Normalized vertical foot-anchor inside the square 256x256 tile canvas. */
export const GROUND_Y = 0.955;

const SEQ_8 = [0, 1, 2, 3, 4, 5, 6, 7] as const;
const SEQ_7 = [0, 1, 2, 3, 4, 5, 6] as const;
const SEQ_4 = [0, 1, 2, 3] as const;

export const CLIPS: Readonly<Record<ClipId, ClipDef>> = {
  walk: {
    id: 'walk',
    atlas: 'walk',
    // Frame 7 duplicates Frame 0 (MAD 12.9 vs 55.1 for 6->0); 7-frame cycle removes stride hitch.
    frames: SEQ_7,
    durations: [100, 95, 100, 95, 100, 95, 100],
    settleFrame: 0,
    loop: true,
    compactFrames: [0, 7]
  },
  trot: {
    id: 'trot',
    atlas: 'trot',
    // Frame 7 duplicates Frame 0 (MAD 9.2 vs 58.4 for 6->0); 7-frame cycle removes gallop limp.
    frames: SEQ_7,
    durations: [82, 76, 86, 82, 80, 78, 82],
    settleFrame: 7,
    loop: true,
    compactFrames: [7]
  },
  stand: {
    id: 'stand',
    atlas: 'stand_idle',
    // Symmetric crisp blink (3->4->3) during tail sway so eyes never freeze shut or snap open.
    frames: [0, 1, 2, 3, 4, 3, 5, 6, 7],
    durations: [160, 145, 140, 42, 70, 42, 140, 150, 160],
    settleFrame: 0,
    loop: false
  },
  sit: {
    id: 'sit',
    atlas: 'sleep',
    frames: [0],
    durations: [120],
    settleFrame: 0,
    loop: false
  },
  loaf: {
    id: 'loaf',
    atlas: 'sleep',
    frames: [2],
    durations: [120],
    settleFrame: 2,
    loop: false
  },
  sleep: {
    id: 'sleep',
    atlas: 'sleep',
    frames: SEQ_8,
    durations: [105, 105, 110, 110, 115, 115, 120, 140],
    settleFrame: 7,
    loop: false
  },
  pet_purr: {
    id: 'pet_purr',
    atlas: 'blink_purr',
    // Seated blissful purr & cheek-nuzzle cycle (all 4 paws anchored cleanly to sleep[0]).
    frames: [4, 5, 6, 7, 6, 7, 5, 4],
    durations: [95, 90, 150, 210, 150, 210, 110, 110],
    settleFrame: 4,
    loop: false
  },
  stretch: {
    id: 'stretch',
    atlas: 'stretch',
    frames: SEQ_8,
    durations: [260, 190, 180, 280, 480, 220, 210, 340],
    settleFrame: 7,
    loop: false
  },
  groom: {
    id: 'groom',
    atlas: 'groom',
    frames: SEQ_8,
    durations: [280, 190, 190, 200, 280, 260, 200, 340],
    settleFrame: 7,
    loop: false
  },
  yawn: {
    id: 'yawn',
    atlas: 'yawn',
    frames: SEQ_8,
    durations: [340, 210, 160, 440, 260, 280, 240, 420],
    settleFrame: 7,
    loop: false
  },
  knead: {
    id: 'knead',
    atlas: 'knead',
    frames: SEQ_8,
    durations: [240, 220, 220, 240, 320, 220, 240, 220],
    settleFrame: 7,
    loop: false
  },
  scratch: {
    id: 'scratch',
    atlas: 'scratch',
    frames: [0, 1, 2, 3, 4, 3, 4, 5, 6, 7],
    durations: [240, 140, 110, 100, 110, 100, 110, 160, 190, 320],
    settleFrame: 7,
    loop: false
  },
  eat: {
    id: 'eat',
    atlas: 'eat',
    // Keep head lowered across consecutive bites [1,3,1,3] instead of bouncing upright between bites.
    frames: [0, 1, 3, 1, 3, 4, 5, 6, 7],
    durations: [220, 260, 240, 240, 220, 250, 180, 200, 250],
    settleFrame: 7,
    loop: false
  },
  bat_paw: {
    id: 'bat_paw',
    atlas: 'bat_paw',
    frames: SEQ_8,
    durations: [220, 130, 190, 130, 200, 150, 160, 280],
    settleFrame: 7,
    loop: false
  },
  belly_roll: {
    id: 'belly_roll',
    atlas: 'belly_roll',
    frames: SEQ_8,
    durations: [180, 150, 145, 185, 270, 170, 180, 210],
    settleFrame: 7,
    loop: false
  },
  climb: {
    id: 'climb',
    atlas: 'climb',
    frames: SEQ_8,
    durations: [120, 115, 120, 115, 120, 115, 120, 115],
    settleFrame: 0,
    loop: true
  },
  pounce: {
    id: 'pounce',
    atlas: 'pounce',
    frames: SEQ_8,
    durations: [220, 160, 170, 95, 90, 100, 150, 340],
    settleFrame: 7,
    loop: false
  },
  hop: {
    id: 'hop',
    atlas: 'pounce',
    // Crisp spring-hop & 4-paw land without the long hunting crouch (finishes cleanly inside 1050ms).
    frames: [3, 4, 5, 6, 7],
    durations: [85, 95, 95, 120, 220],
    settleFrame: 7,
    loop: false
  },
  airborne: {
    id: 'airborne',
    atlas: 'pounce',
    // Real-cat righting reflex: feet-down airborne glide when jumping or falling (never scruff dangle).
    frames: [4, 5],
    durations: [130, 130],
    settleFrame: 5,
    loop: true
  },
  dangle: {
    id: 'dangle',
    atlas: 'dangle',
    frames: SEQ_4,
    durations: [240, 220, 260, 220],
    settleFrame: 0,
    loop: true
  },
  peek: {
    id: 'peek',
    atlas: 'peek',
    frames: SEQ_4,
    durations: [520, 480, 420, 520],
    settleFrame: 0,
    loop: false
  },
  alert: {
    id: 'alert',
    atlas: 'alert',
    frames: SEQ_4,
    durations: [150, 130, 180, 320],
    settleFrame: 3,
    loop: false
  },
  pout: {
    id: 'pout',
    atlas: 'pout',
    frames: SEQ_4,
    durations: [220, 210, 250, 380],
    settleFrame: 3,
    loop: false
  }
};

export interface SceneInput {
  pose: PetPose;
  anim: PetAnim;
  /** Perched behind an edge (compose box or skit peek): show bust peeking over ledge. */
  peek: boolean;
}

export function isLocomotionClip(id: ClipId): boolean {
  return id === 'walk' || id === 'trot';
}

export function isRestClip(id: ClipId): id is RestClipId {
  return id === 'stand' || id === 'sit' || id === 'loaf';
}

export function isContinuousClip(clip: ClipId, scene?: SceneInput): boolean {
  if (clip === 'climb' && scene) {
    return scene.anim === 'climb' || scene.anim === 'mantle';
  }
  return CLIPS[clip].loop;
}

function restClipForPose(pose: PetPose, fallback: RestClipId): RestClipId {
  if (pose === 'sit') return 'sit';
  if (pose === 'lie' || pose === 'worried') return 'loaf';
  if (pose === 'stand') return 'stand';
  return fallback;
}

/**
 * Resolve the logical Xiaoman clip for the current `(pose, anim, peek)` state.
 * In-place micro-reactions (`tilt`, `perk`, `nod`, `shy`, `pat`, `type`, `land`)
 * preserve the active rest clip so clicking or typing never snaps awkwardly.
 */
export function resolveClip(
  { pose, anim, peek }: SceneInput,
  fallbackRestClip: RestClipId = 'stand'
): ClipId {
  if (pose === 'dangle' || anim === 'dangle' || anim === 'pickup') {
    return 'dangle';
  }
  if (pose === 'fall') {
    return 'airborne';
  }
  if (pose === 'climb' || anim === 'climb' || anim === 'mantle') {
    return 'climb';
  }
  if (
    peek &&
    anim !== 'hop' &&
    anim !== 'celebrate' &&
    anim !== 'land' &&
    anim !== 'walk' &&
    anim !== 'run'
  ) {
    return 'peek';
  }
  if (pose === 'sleep' && anim === 'yawn') return 'yawn';
  if (pose === 'sleep') return 'sleep';
  if (anim === 'run') return 'trot';
  if (pose === 'walk' || anim === 'walk') return 'walk';

  if (anim === 'roll') {
    return XIAOMAN_ROLL_ENABLED ? 'belly_roll' : restClipForPose(pose, fallbackRestClip);
  }
  if (pose === 'petted' || anim === 'petted') {
    return 'pet_purr';
  }

  switch (anim) {
    case 'stretch':
      return 'stretch';
    case 'lick-paw':
      return 'groom';
    case 'yawn':
      return 'yawn';
    case 'knead':
      return 'knead';
    case 'scratch':
    case 'worried-shake':
      return 'scratch';
    case 'eat':
      return 'eat';
    case 'bat-edge':
    case 'wave':
    case 'push-ball':
    case 'greet':
      return 'bat_paw';
    case 'pounce':
      return 'pounce';
    case 'hop':
    case 'celebrate':
      return 'hop';
    case 'loaf':
    case 'wait-lie':
      return 'loaf';
    case 'snub':
    case 'pout':
      return 'pout';
    case 'alert':
      return 'alert';
    case 'tilt':
    case 'perk':
    case 'nod':
    case 'shy':
    case 'pat':
    case 'type':
    case 'land':
      return restClipForPose(pose, fallbackRestClip);
  }

  if (pose === 'worried') return 'pout';
  if (pose === 'lie') return 'loaf';
  if (pose === 'sit') return 'sit';
  return 'stand';
}

/**
 * Scale per-frame walk/trot duration by actual horizontal speed so paws track the floor cleanly.
 */
export function computeLocomotionFrameMs(
  clip: 'walk' | 'trot',
  baseMs: number,
  moveSpeedPx: number | undefined,
  spriteWidthPx: number
): number {
  if (typeof moveSpeedPx !== 'number' || !Number.isFinite(moveSpeedPx) || moveSpeedPx <= 4) {
    return baseMs;
  }
  const safeW = Math.max(48, spriteWidthPx || 140);
  // Natural reference speed scaled gently with sprite size
  const refSpeed = clip === 'trot' ? Math.max(145, safeW * 1.25) : Math.max(76, safeW * 0.68);
  const ratio = refSpeed / moveSpeedPx;
  const clamped = Math.max(0.62, Math.min(1.42, ratio));
  return Math.max(55, Math.round(baseMs * clamped));
}

export function isInPlaceMicroAnim(anim: PetAnim): boolean {
  return (
    anim === 'tilt' ||
    anim === 'perk' ||
    anim === 'nod' ||
    anim === 'shy' ||
    anim === 'pat' ||
    anim === 'land' ||
    anim === 'type'
  );
}

export interface MicroMotionPose {
  scaleX: number;
  scaleY: number;
  rotateDeg: number;
  dxFrac: number;
  dyFrac: number;
  /** Optional real blink/reaction frame override (`blink_purr` for zero-jitter stand/sit eyes). */
  atlasOverride?: AtlasId;
  frameOverride?: number;
}

export interface PartMotionPose {
  deform: PartDeformParams;
  /** Optional real blink/reaction frame override (`blink_purr` for zero-jitter stand/sit eyes). */
  atlasOverride?: AtlasId;
  frameOverride?: number;
}

export const MICRO_STEP_MS = 50; // 20fps smooth finite interactive micro-motion (strictly <= 30fps redline)
export const IDLE_PART_STEP_MS = 200; // 5fps calm autonomous idle sign (strictly <= 5fps idle redline)

export function microAnimDurationMs(anim: PetAnim): number {
  switch (anim) {
    case 'land':
      return 420;
    case 'perk':
      return 640;
    case 'tilt':
      return 760;
    case 'nod':
      return 780;
    case 'shy':
      return 840;
    case 'pat':
      return 860;
    case 'type':
      return 1200;
    default:
      return 640;
  }
}

const clamp01 = (v: number): number => Math.max(0, Math.min(1, v));
const smoothstep = (a: number, b: number, x: number): number => {
  const t = clamp01((x - a) / (b - a));
  return t * t * (3 - 2 * t);
};
const envBell = (u: number, riseEnd = 0.22, fallStart = 0.72): number =>
  smoothstep(0, riseEnd, u) * (1 - smoothstep(fallStart, 1, u));

function blinkOverrideForClip(
  clip: ClipId,
  u: number
): { atlasOverride?: AtlasId; frameOverride?: number } {
  // Crisp symmetric real-cat blink window (~180-200ms inside ~800ms micro reactions).
  if (clip === 'stand') {
    if (u >= 0.25 && u < 0.32) return { atlasOverride: 'blink_purr', frameOverride: 1 };
    if (u >= 0.32 && u <= 0.44) return { atlasOverride: 'blink_purr', frameOverride: 2 };
    if (u > 0.44 && u <= 0.51) return { atlasOverride: 'blink_purr', frameOverride: 1 };
  } else if (clip === 'sit' || clip === 'pet_purr') {
    if (u >= 0.25 && u < 0.32) return { atlasOverride: 'blink_purr', frameOverride: 5 };
    if (u >= 0.32 && u <= 0.44) return { atlasOverride: 'blink_purr', frameOverride: 6 };
    if (u > 0.44 && u <= 0.51) return { atlasOverride: 'blink_purr', frameOverride: 5 };
  } else if (clip === 'loaf') {
    if (u >= 0.25 && u < 0.32) return { frameOverride: 3 };
    if (u >= 0.32 && u <= 0.44) return { frameOverride: 4 };
    if (u > 0.44 && u <= 0.51) return { frameOverride: 3 };
  } else if (clip === 'peek') {
    if (u >= 0.27 && u <= 0.48) return { frameOverride: 2 };
  }
  return {};
}

/**
 * Foot-anchored physics cushion strictly for landing impact (`land`).
 */
export function landMotionAt(elapsedMs: number): MicroMotionPose {
  const dur = microAnimDurationMs('land');
  const u = clamp01(elapsedMs / dur);
  const squash = Math.sin(Math.PI * clamp01(u / 0.44));
  const rebound = u > 0.44 ? Math.sin(Math.PI * clamp01((u - 0.44) / 0.56)) : 0;
  return {
    scaleX: 1 + 0.052 * squash - 0.014 * rebound,
    scaleY: 1 - 0.058 * squash + 0.016 * rebound,
    rotateDeg: 0,
    dxFrac: 0,
    dyFrac: 0.01 * squash - 0.003 * rebound
  };
}

/**
 * Anatomical localized soft-mesh micro-motion for in-place reactions (`tilt`, `perk`, `nod`,
 * `shy`, `pat`, `type`). Paws stay 100% floor-pinned while ONLY head/ears/tail/chest move!
 */
export function microPartMotionAt(anim: PetAnim, clip: ClipId, elapsedMs: number): PartMotionPose {
  const dur = microAnimDurationMs(anim);
  const u = anim === 'type' ? (elapsedMs % dur) / dur : clamp01(elapsedMs / dur);

  switch (anim) {
    case 'tilt': {
      const e = envBell(u, 0.22, 0.7);
      const dir = clip === 'sit' ? -1 : 1;
      return {
        deform: {
          headTiltDeg: dir * 7.0 * e,
          headDx: dir * 0.005 * e,
          headDy: -0.004 * e,
          earLTwitch: (dir < 0 ? 0.5 : 0.14) * e,
          earRTwitch: (dir > 0 ? 0.5 : 0.14) * e,
          tailSway: 0.28 * dir * e,
          tailLift: 0.14 * e,
          breathe: 0
        }
      };
    }
    case 'perk': {
      const e = envBell(u, 0.16, 0.65);
      const snap = Math.sin(Math.PI * clamp01(u / 0.48));
      return {
        deform: {
          headTiltDeg: -3.2 * e,
          headDx: 0.007 * e,
          headDy: -0.018 * e - 0.005 * snap,
          earLTwitch: 0.52 * snap,
          earRTwitch: 0.52 * snap,
          tailSway: 0.18 * snap,
          tailLift: 0.68 * e,
          breathe: 0.22 * e
        }
      };
    }
    case 'nod': {
      const e = envBell(u, 0.14, 0.8);
      // Two gentle rhythmic chin nods
      const dip = (0.5 - 0.5 * Math.cos(Math.PI * 4 * u)) * e;
      return {
        deform: {
          headTiltDeg: 5.4 * dip,
          headDx: 0.006 * dip,
          headDy: 0.014 * dip,
          earLTwitch: 0.18 * dip,
          earRTwitch: 0.18 * dip,
          tailSway: 0,
          tailLift: 0,
          breathe: 0
        },
        ...blinkOverrideForClip(clip, u)
      };
    }
    case 'shy': {
      const e = envBell(u, 0.22, 0.74);
      return {
        deform: {
          headTiltDeg: 5.5 * e,
          headDx: -0.011 * e,
          headDy: 0.015 * e,
          earLTwitch: 0.42 * e,
          earRTwitch: 0.36 * e,
          tailSway: -0.68 * e,
          tailLift: -0.24 * e,
          breathe: -0.25 * e
        },
        ...blinkOverrideForClip(clip, u)
      };
    }
    case 'pat': {
      const e = envBell(u, 0.18, 0.74);
      const nuzzle = Math.sin(Math.PI * 2.5 * u) * e;
      return {
        deform: {
          headTiltDeg: -3.6 * e + 3.1 * nuzzle,
          headDx: 0.007 * e,
          headDy: -0.008 * e + 0.007 * Math.abs(nuzzle),
          earLTwitch: 0.28 * e,
          earRTwitch: 0.28 * e,
          tailSway: Math.sin(Math.PI * 3 * u) * 0.85 * e,
          tailLift: 0.56 * e,
          breathe: 0.42 * Math.sin(Math.PI * 2 * u) * e
        },
        ...blinkOverrideForClip(clip, u)
      };
    }
    case 'type': {
      const pulse = Math.sin(Math.PI * 2 * u);
      const bob = 0.5 - 0.5 * Math.cos(Math.PI * 2 * u);
      return {
        deform: {
          headTiltDeg: 2.6 * pulse,
          headDx: 0.003 * pulse,
          headDy: 0.008 * bob,
          earLTwitch: pulse > 0.62 ? Math.min(0.6, (pulse - 0.62) * 1.45) : 0,
          earRTwitch: pulse < -0.62 ? Math.min(0.6, (-pulse - 0.62) * 1.45) : 0,
          tailSway: 0.32 * pulse,
          tailLift: 0.1 * bob,
          breathe: 0
        }
      };
    }
    default:
      return { deform: NEUTRAL_PART_DEFORM };
  }
}

export const IDLE_TAIL_BREATHE_DURATION_MS = 1600;
export const IDLE_EAR_TWITCH_DURATION_MS = 260;
export const SIT_CURIOUS_DURATION_MS = 1180;

export type IdlePartMotionKind = 'idle-tail-breathe' | 'idle-ear-twitch' | 'sit-curious';

/** Zero-jitter real-eyelid blink cycles across all 3 resting postures. */
export const STAND_BLINK_FRAMES = [0, 1, 2, 1, 0] as const;
export const SIT_BLINK_FRAMES = [4, 5, 6, 5, 4] as const;
export const LOAF_BLINK_FRAMES = [2, 3, 4, 3, 2] as const;
export const PEEK_BLINK_FRAMES = [0, 2, 0] as const;
/** Crisp physiological real-cat blink (~180ms total: 38ms close -> 68ms closed -> 38ms open). */
export const QUICK_BLINK_DURATIONS = [28, 38, 68, 38, 28] as const;
/** Occasional affectionate feline slow-blink ("cat kiss", ~330ms total). */
export const SLOW_KISS_BLINK_DURATIONS = [40, 58, 126, 58, 40] as const;
export const PEEK_BLINK_DURATIONS = [32, 82, 32] as const;
export const LOAF_SLOW_BLINK_FRAMES = LOAF_BLINK_FRAMES;
export const LOAF_SLOW_BLINK_DURATIONS = QUICK_BLINK_DURATIONS;

export function idlePartMotionDurationMs(kind: IdlePartMotionKind): number {
  switch (kind) {
    case 'idle-tail-breathe':
      return IDLE_TAIL_BREATHE_DURATION_MS;
    case 'idle-ear-twitch':
      return IDLE_EAR_TWITCH_DURATION_MS;
    case 'sit-curious':
      return SIT_CURIOUS_DURATION_MS;
  }
}

/**
 * Independent awake idle micro-signs driven purely by `partMesh` (paws 100% floor-pinned!):
 * - `idle-tail-breathe` (~1.6s): gentle ribcage breath + lazy tail swish (head stays calm)
 * - `idle-ear-twitch` (~260ms): crisp feline flick of a single ear tip (body & head stay rock solid)
 * - `sit-curious` (~1.18s): neck-pivoted curious head tilt + ear perk (body & paws stay rock solid)
 */
export function idlePartMotionAt(
  kind: IdlePartMotionKind,
  elapsedMs: number,
  variant: -1 | 1 = 1
): PartDeformParams {
  if (kind === 'idle-tail-breathe') {
    const u = clamp01(elapsedMs / IDLE_TAIL_BREATHE_DURATION_MS);
    const e = envBell(u, 0.16, 0.8);
    return {
      headTiltDeg: 0,
      headDx: 0,
      headDy: 0,
      earLTwitch: 0,
      earRTwitch: 0,
      tailSway: Math.sin(Math.PI * 2 * u) * 0.78 * variant * e,
      tailLift: Math.sin(Math.PI * u) * 0.46,
      breathe: Math.sin(Math.PI * u) * 0.92
    };
  }

  if (kind === 'idle-ear-twitch') {
    const u = clamp01(elapsedMs / IDLE_EAR_TWITCH_DURATION_MS);
    const flick =
      u < 0.34
        ? smoothstep(0, 0.34, u)
        : 1 - smoothstep(0.34, 0.92, u);
    return {
      headTiltDeg: 0,
      headDx: 0,
      headDy: 0,
      earLTwitch: variant < 0 ? flick * 0.95 : 0,
      earRTwitch: variant > 0 ? flick * 0.95 : 0,
      tailSway: 0,
      tailLift: 0,
      breathe: 0
    };
  }

  // `sit-curious`: neck-pivoted head tilt + subtle ear perk
  const u = clamp01(elapsedMs / SIT_CURIOUS_DURATION_MS);
  const e = envBell(u, 0.22, 0.72);
  return {
    headTiltDeg: variant * 6.5 * e,
    headDx: variant * 0.005 * e,
    headDy: -0.007 * e,
    earLTwitch: (variant < 0 ? 0.44 : 0.1) * e,
    earRTwitch: (variant > 0 ? 0.44 : 0.1) * e,
    tailSway: Math.sin(Math.PI * u) * 0.32 * variant,
    tailLift: 0.22 * e,
    breathe: 0
  };
}

/** Normalized tight alpha silhouette bounds inside Xiaoman's square 256x256 tile (facing right). */
export interface ClipHitbox {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export const CLIP_HITBOXES: Readonly<Record<ClipId, ClipHitbox>> = {
  stand: { x0: 0.035, y0: 0.133, x1: 0.895, y1: 0.953 },
  walk: { x0: 0.07, y0: 0.109, x1: 0.93, y1: 0.953 },
  trot: { x0: 0.027, y0: 0.18, x1: 0.973, y1: 0.953 },
  sit: { x0: 0.055, y0: 0.301, x1: 0.852, y1: 0.953 },
  loaf: { x0: 0.07, y0: 0.523, x1: 0.887, y1: 0.953 },
  sleep: { x0: 0.078, y0: 0.594, x1: 0.926, y1: 0.953 },
  pet_purr: { x0: 0.031, y0: 0.199, x1: 0.852, y1: 0.953 },
  stretch: { x0: 0.07, y0: 0.098, x1: 0.93, y1: 0.953 },
  groom: { x0: 0.145, y0: 0.266, x1: 0.789, y1: 0.953 },
  yawn: { x0: 0.07, y0: 0.27, x1: 0.844, y1: 0.953 },
  knead: { x0: 0.035, y0: 0.293, x1: 0.895, y1: 0.953 },
  scratch: { x0: 0.023, y0: 0.199, x1: 0.887, y1: 0.953 },
  eat: { x0: 0.012, y0: 0.258, x1: 0.871, y1: 0.953 },
  bat_paw: { x0: 0.086, y0: 0.234, x1: 0.891, y1: 0.953 },
  belly_roll: { x0: 0.07, y0: 0.539, x1: 0.93, y1: 0.953 },
  climb: { x0: 0.344, y0: 0.07, x1: 0.988, y1: 0.93 },
  pounce: { x0: 0.07, y0: 0.23, x1: 0.93, y1: 0.953 },
  hop: { x0: 0.07, y0: 0.23, x1: 0.93, y1: 0.953 },
  airborne: { x0: 0.07, y0: 0.266, x1: 0.93, y1: 0.883 },
  dangle: { x0: 0.055, y0: 0.055, x1: 0.84, y1: 0.934 },
  peek: { x0: 0.07, y0: 0.141, x1: 0.93, y1: 1.0 },
  alert: { x0: 0.012, y0: 0.238, x1: 0.863, y1: 0.953 },
  pout: { x0: 0.039, y0: 0.508, x1: 0.891, y1: 0.953 }
};

export function getClipHitbox(clip: ClipId, facingLeft: boolean): ClipHitbox {
  const box = CLIP_HITBOXES[clip] ?? CLIP_HITBOXES.stand;
  if (!facingLeft) return box;
  return {
    x0: 1 - box.x1,
    y0: box.y0,
    x1: 1 - box.x0,
    y1: box.y1
  };
}
