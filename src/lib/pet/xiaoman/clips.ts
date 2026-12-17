import type { PetAnim, PetPose, PetSpecies } from '../species';
import belly from './assets/belly.webp';
import climb from './assets/climb.webp';
import climbLid from './assets/climb-lid.webp';
import dangle from './assets/dangle.webp';
import dangleLid from './assets/dangle-lid.webp';
import lick from './assets/lick.webp';
import lickLid from './assets/lick-lid.webp';
import loaf from './assets/loaf.webp';
import loafLid from './assets/loaf-lid.webp';
import peek from './assets/peek.webp';
import peekLid from './assets/peek-lid.webp';
import roll from './assets/roll.webp';
import sit from './assets/sit.webp';
import sitLid from './assets/sit-lid.webp';
import sleep from './assets/sleep.webp';
import stand from './assets/stand.webp';
import standLid from './assets/stand-lid.webp';
import standTail from './assets/stand-tail.webp';
import stretch from './assets/stretch.webp';
import walk00 from './assets/walk/walk_00.webp';
import walk01 from './assets/walk/walk_01.webp';
import walk02 from './assets/walk/walk_02.webp';
import walk03 from './assets/walk/walk_03.webp';
import walk04 from './assets/walk/walk_04.webp';
import walk05 from './assets/walk/walk_05.webp';
import walk06 from './assets/walk/walk_06.webp';
import walk07 from './assets/walk/walk_07.webp';
import walk08 from './assets/walk/walk_08.webp';
import walk09 from './assets/walk/walk_09.webp';
import walk10 from './assets/walk/walk_10.webp';
import walk11 from './assets/walk/walk_11.webp';
import walk12 from './assets/walk/walk_12.webp';
import walk13 from './assets/walk/walk_13.webp';
import walk14 from './assets/walk/walk_14.webp';
import walk15 from './assets/walk/walk_15.webp';
import walk16 from './assets/walk/walk_16.webp';
import walk17 from './assets/walk/walk_17.webp';
import walk18 from './assets/walk/walk_18.webp';
import walk19 from './assets/walk/walk_19.webp';
import walk20 from './assets/walk/walk_20.webp';
import walk21 from './assets/walk/walk_21.webp';
import walk22 from './assets/walk/walk_22.webp';

/**
 * Single switch controlling Xiaoman's supine roll / belly-up photos (`roll.webp`, `belly.webp`).
 * Keep `false` until real rolling video frames are captured; flip to `true` (and mirror in Rust
 * `pet.rs::XIAOMAN_ROLL_ENABLED`) to re-enable roll across clicks, menus, and petting.
 * Assets (`roll.webp`, `belly.webp`) remain in the repo untouched.
 */
export const XIAOMAN_ROLL_ENABLED = false;

/** Returns whether supine rolling (`roll`/`belly`) is enabled for the given pet species. */
export function isRollAllowedForSpecies(species: PetSpecies | null | undefined): boolean {
  if (species === 'xiaoman') return XIAOMAN_ROLL_ENABLED;
  return true;
}

/**
 * 小满: real photographs + 23-frame real walking cycle, bent at runtime via WebGL1.
 * Every texture shares one 78x67.6-unit canvas around the 60x52-unit sprite box (1.3x, bottom aligned),
 * with all grounded poses aligned to `GROUND_Y = 0.9734` so paws & belly rest flush on the floor
 * with >=2.66% transparent bottom safety margin and zero flat bottom clipping.
 */
export type ClipId =
  | 'stand'
  | 'walk'
  | 'trot'
  | 'sit'
  | 'loaf'
  | 'sleep'
  | 'stretch'
  | 'lick'
  | 'climb'
  | 'dangle'
  | 'belly'
  | 'roll'
  | 'peek';

export type RestClipId = 'stand' | 'sit' | 'loaf';

/** Canonical normalized floor line inside the 1.3x overscan canvas (65.8 / 67.6 = 0.9734). */
export const GROUND_Y = 0.9734;
export const CANVAS_ASP_H_W = 52 / 60;

/** Measured real stride per full 23-frame gait cycle: 31.0px @ 60px width = 0.517 * spriteWidth. */
export const WALK_STRIDE_RATIO = 0.517;
export const TROT_MAX_HZ = 4.8;
export const WALK_FRAME_COUNT = 23;
/** Compact leg-stance frames used when starting/stopping locomotion cleanly. */
export const WALK_COMPACT_FRAME = 5;
export const WALK_COMPACT_FRAMES: readonly [number, number] = [5, 17];

/**
 * URL strings for the 23 real-video walk frames (`walk_00.webp` .. `walk_22.webp`, 433.1 KB total).
 * Importing URL strings alone costs zero image decode and zero GPU VRAM until `loadWalkFrames()` runs.
 */
export const WALK_FRAME_SRCS: readonly string[] = [
  walk00,
  walk01,
  walk02,
  walk03,
  walk04,
  walk05,
  walk06,
  walk07,
  walk08,
  walk09,
  walk10,
  walk11,
  walk12,
  walk13,
  walk14,
  walk15,
  walk16,
  walk17,
  walk18,
  walk19,
  walk20,
  walk21,
  walk22
];

/** A soft region that rotates around a pivot. `bend` > 0 makes the far end swing more (tails). */
export interface Rotor {
  pivot: readonly [number, number];
  center: readonly [number, number];
  radius: readonly [number, number];
  bend: number;
}

export interface Clip {
  src: string;
  lid?: string;
  /** Separate layer drawn behind the body; only the `tail` rotor + `tailDroop` move it. */
  back?: string;
  /** Vertical offset (normalized canvas units, negative = lift upward) aligning lowest fur/paw to GROUND_Y. */
  liftY: number;
  /** True for bust-only `peek`: skip bottom 2% hard canvas fade (CSS soft mask handles bottom edge). */
  noBottomClip?: boolean;
  /** cx, cy, rx, ry, slope */
  eyes: readonly (readonly [number, number, number, number, number])[];
  /** cx, cy, rx, ry of the rib cage */
  chest: readonly [number, number, number, number];
  head?: Rotor;
  tail?: Rotor;
  paw?: Rotor;
  ear?: Rotor;
}

// Lowest non-transparent row across the 23 walking frames ends at 501/512.
const WALK_LIFT_Y = GROUND_Y - 501 / 512;
const WALK_ROTORS = {
  chest: [0.5026, 0.7334, 0.22, 0.16] as const,
  head: { pivot: [0.8274, 0.6578], center: [0.893, 0.5702], radius: [0.18, 0.22], bend: 0 } as Rotor,
  tail: { pivot: [0.2421, 0.527], center: [0.2152, 0.358], radius: [0.22, 0.34], bend: 0.38 } as Rotor
};

export const CLIPS: Readonly<Record<ClipId, Clip>> = {
  stand: {
    src: stand,
    lid: standLid,
    back: standTail,
    liftY: GROUND_Y - 0.9922,
    eyes: [
      [0.637, 0.4763, 0.0252, 0.0252, 0.1209],
      [0.7298, 0.4992, 0.0227, 0.0198, 0.0846]
    ],
    chest: [0.45, 0.6, 0.24, 0.24],
    head: { pivot: [0.645, 0.594], center: [0.695, 0.41], radius: [0.23, 0.23], bend: 0 },
    ear: { pivot: [0.607, 0.357], center: [0.6, 0.323], radius: [0.05, 0.06], bend: 0 },
    tail: { pivot: [0.335, 0.49], center: [0.23, 0.28], radius: [0.6, 0.6], bend: 0.4 }
  },
  walk: {
    src: walk05,
    liftY: WALK_LIFT_Y,
    eyes: [],
    chest: WALK_ROTORS.chest,
    head: WALK_ROTORS.head,
    tail: WALK_ROTORS.tail
  },
  trot: {
    src: walk05,
    liftY: WALK_LIFT_Y,
    eyes: [],
    chest: WALK_ROTORS.chest,
    head: WALK_ROTORS.head,
    tail: WALK_ROTORS.tail
  },
  sit: {
    src: sit,
    lid: sitLid,
    liftY: GROUND_Y - 0.9941,
    eyes: [[0.604, 0.2865, 0.018, 0.0155, 0.05]],
    chest: [0.66, 0.58, 0.2, 0.25],
    head: { pivot: [0.6, 0.41], center: [0.6, 0.3], radius: [0.14, 0.14], bend: 0 },
    ear: { pivot: [0.52, 0.34], center: [0.51, 0.31], radius: [0.04, 0.05], bend: 0 },
    tail: { pivot: [0.4, 0.83], center: [0.2, 0.84], radius: [0.17, 0.17], bend: 0.22 }
  },
  loaf: {
    src: loaf,
    lid: loafLid,
    liftY: GROUND_Y - 0.9961,
    eyes: [
      [0.711, 0.681, 0.022, 0.015, 0.1],
      [0.79, 0.6775, 0.02, 0.0165, -0.25]
    ],
    chest: [0.38, 0.74, 0.26, 0.18],
    head: { pivot: [0.74, 0.8], center: [0.755, 0.66], radius: [0.15, 0.14], bend: 0 },
    ear: { pivot: [0.82, 0.6], center: [0.83, 0.565], radius: [0.035, 0.045], bend: 0 },
    tail: { pivot: [0.38, 0.9], center: [0.22, 0.91], radius: [0.16, 0.08], bend: 0.18 }
  },
  sleep: {
    src: sleep,
    liftY: GROUND_Y - 0.9922,
    eyes: [],
    chest: [0.5, 0.55, 0.24, 0.22],
    head: { pivot: [0.66, 0.55], center: [0.78, 0.62], radius: [0.16, 0.18], bend: 0 },
    tail: { pivot: [0.25, 0.52], center: [0.16, 0.54], radius: [0.11, 0.14], bend: 0.16 }
  },
  stretch: {
    src: stretch,
    liftY: GROUND_Y - 0.9961,
    eyes: [],
    chest: [0.5, 0.74, 0.22, 0.18],
    head: { pivot: [0.8, 0.74], center: [0.81, 0.61], radius: [0.12, 0.12], bend: 0 },
    tail: { pivot: [0.33, 0.77], center: [0.15, 0.76], radius: [0.18, 0.14], bend: 0.26 }
  },
  lick: {
    src: lick,
    lid: lickLid,
    liftY: GROUND_Y - 0.9961,
    eyes: [[0.578, 0.3, 0.018, 0.0155, 0.05]],
    chest: [0.58, 0.64, 0.18, 0.22],
    head: { pivot: [0.6, 0.42], center: [0.59, 0.31], radius: [0.13, 0.14], bend: 0 },
    paw: { pivot: [0.71, 0.53], center: [0.84, 0.53], radius: [0.13, 0.16], bend: 0.14 },
    tail: { pivot: [0.43, 0.87], center: [0.25, 0.9], radius: [0.17, 0.12], bend: 0.22 }
  },
  climb: {
    src: climb,
    lid: climbLid,
    liftY: GROUND_Y - 0.9824,
    eyes: [[0.6785, 0.1185, 0.0175, 0.015, 0.05]],
    chest: [0.68, 0.55, 0.16, 0.24],
    head: { pivot: [0.655, 0.25], center: [0.66, 0.13], radius: [0.11, 0.14], bend: 0 },
    paw: { pivot: [0.79, 0.27], center: [0.84, 0.13], radius: [0.07, 0.16], bend: 0.15 },
    tail: { pivot: [0.52, 0.73], center: [0.37, 0.88], radius: [0.17, 0.16], bend: 0.26 }
  },
  dangle: {
    src: dangle,
    lid: dangleLid,
    liftY: 0,
    eyes: [
      [0.478, 0.148, 0.0145, 0.0135, 0],
      [0.534, 0.132, 0.0135, 0.014, -0.15]
    ],
    chest: [0.53, 0.42, 0.17, 0.2],
    // The whole lower body swings below the scruff.
    head: { pivot: [0.52, 0.2], center: [0.52, 0.66], radius: [0.4, 0.5], bend: 0.7 },
    paw: { pivot: [0.62, 0.25], center: [0.67, 0.2], radius: [0.06, 0.08], bend: 0 },
    tail: { pivot: [0.45, 0.86], center: [0.63, 0.91], radius: [0.2, 0.12], bend: 0.28 }
  },
  belly: {
    src: belly,
    liftY: GROUND_Y - 0.998,
    eyes: [],
    chest: [0.45, 0.45, 0.22, 0.2],
    head: { pivot: [0.7, 0.56], center: [0.81, 0.63], radius: [0.13, 0.17], bend: 0 },
    paw: { pivot: [0.55, 0.66], center: [0.54, 0.77], radius: [0.08, 0.1], bend: 0 },
    tail: { pivot: [0.22, 0.7], center: [0.28, 0.88], radius: [0.16, 0.18], bend: 0.28 }
  },
  roll: {
    src: roll,
    liftY: GROUND_Y - 0.9961,
    eyes: [],
    chest: [0.45, 0.42, 0.22, 0.2],
    head: { pivot: [0.69, 0.47], center: [0.8, 0.53], radius: [0.13, 0.18], bend: 0 },
    paw: { pivot: [0.61, 0.59], center: [0.64, 0.71], radius: [0.09, 0.1], bend: 0 },
    tail: { pivot: [0.2, 0.64], center: [0.28, 0.85], radius: [0.18, 0.2], bend: 0.3 }
  },
  peek: {
    src: peek,
    lid: peekLid,
    liftY: 0,
    noBottomClip: true,
    eyes: [
      [0.3854, 0.448, 0.029, 0.028, 0.12],
      [0.513, 0.4646, 0.0275, 0.0265, -0.05]
    ],
    chest: [0.5, 0.86, 0.28, 0.2],
    head: { pivot: [0.46, 0.72], center: [0.45, 0.44], radius: [0.24, 0.28], bend: 0 },
    ear: { pivot: [0.33, 0.35], center: [0.32, 0.3], radius: [0.05, 0.06], bend: 0 }
  }
};

export interface SceneInput {
  pose: PetPose;
  anim: PetAnim;
  /** Perched behind an edge (compose box): show the bust only. */
  peek: boolean;
}

export function isLocomotionClip(id: ClipId): boolean {
  return id === 'walk' || id === 'trot';
}

export function isRestClip(id: ClipId): id is RestClipId {
  return id === 'stand' || id === 'sit' || id === 'loaf';
}

function restClipForPose(pose: PetPose, fallback: RestClipId): RestClipId {
  if (pose === 'sit') return 'sit';
  if (pose === 'lie' || pose === 'worried') return 'loaf';
  if (pose === 'stand') return 'stand';
  return fallback;
}

/**
 * Which photo tells the story best.
 * - In-place micro-reactions (`tilt`, `perk`, `nod`, `shy`, `pat`) preserve the current rest pose photo.
 * - When `XIAOMAN_ROLL_ENABLED` is `false`, `roll` and `petted` NEVER resolve to `roll` or `belly`.
 */
export function resolveClip(
  { pose, anim, peek }: SceneInput,
  fallbackRestClip: RestClipId = 'stand'
): ClipId {
  if (pose === 'dangle' || pose === 'fall' || anim === 'dangle' || anim === 'pickup') return 'dangle';
  if (pose === 'climb' || anim === 'climb' || anim === 'mantle') return 'climb';
  // The bust has no legs, so any jump over the edge uses the whole cat.
  if (peek && anim !== 'hop' && anim !== 'celebrate' && anim !== 'land' && anim !== 'walk' && anim !== 'run') {
    return 'peek';
  }
  if (pose === 'sleep') return 'sleep';
  if (anim === 'run') return 'trot';
  if (pose === 'walk' || anim === 'walk') return 'walk';

  if (pose === 'petted' || anim === 'petted') {
    if (XIAOMAN_ROLL_ENABLED) return 'roll';
    return restClipForPose(pose, fallbackRestClip);
  }

  switch (anim) {
    case 'lick-paw':
    case 'eat':
    case 'push-ball':
      return 'lick';
    case 'stretch':
      return 'stretch';
    case 'roll':
      return XIAOMAN_ROLL_ENABLED ? 'belly' : 'stretch';
    case 'bat-edge':
    case 'wave':
    case 'pounce':
      return 'climb';
    case 'knead':
    case 'loaf':
    case 'wait-lie':
    case 'type':
    case 'yawn':
    case 'snub':
    case 'pout':
      return 'loaf';
    case 'alert':
      return 'sit';
    // In-place small reactions MUST keep the active rest pose photo (`stand`/`sit`/`loaf`)!
    case 'tilt':
    case 'perk':
    case 'nod':
    case 'shy':
    case 'pat':
      return restClipForPose(pose, fallbackRestClip);
    case 'scratch':
    case 'worried-shake':
      return restClipForPose(pose, 'stand');
  }
  if (pose === 'lie') return 'loaf';
  if (pose === 'sit') return 'sit';
  if (pose === 'worried') return 'loaf';
  return 'stand';
}

/**
 * Match gait frequency (cycles/sec) to actual movement speed (logical px/s) and sprite width (px).
 * Stride per cycle = `0.517 * spriteWidth`; trot is capped at `TROT_MAX_HZ = 4.8` Hz.
 */
export function computeWalkCadenceHz(
  clip: ClipId,
  moveSpeedPx: number | undefined,
  spriteWidthPx: number
): number {
  const safeW = Math.max(36, spriteWidthPx || 60);
  const stridePx = WALK_STRIDE_RATIO * safeW;
  const isTrot = clip === 'trot';
  const fallbackSpeed = isTrot ? 165 : 88;
  const speed =
    typeof moveSpeedPx === 'number' && Number.isFinite(moveSpeedPx) && moveSpeedPx > 4
      ? moveSpeedPx
      : fallbackSpeed;
  const rawHz = speed / stridePx;
  if (isTrot) {
    return Math.max(1.8, Math.min(TROT_MAX_HZ, rawHz));
  }
  return Math.max(0.85, Math.min(3.8, rawHz));
}

export interface Motion {
  breath: number;
  blink: number;
  head: number;
  ear: number;
  paw: number;
  tailAmp: number;
  tailPhase: number;
  /** Physical droop angle (degrees, negative = swing down behind back) applied ONLY to separate `stand-tail.webp`. */
  tailDroop: number;
  /** Whole-cat transform around the feet: degrees, canvas fractions, scale. */
  rotate: number;
  shiftX: number;
  shiftY: number;
  scaleX: number;
  scaleY: number;
}

export function defaultMotion(): Motion {
  return {
    breath: 0,
    blink: 0,
    head: 0,
    ear: 0,
    paw: 0,
    tailAmp: 0,
    tailPhase: 0,
    tailDroop: 0,
    rotate: 0,
    shiftX: 0,
    shiftY: 0,
    scaleX: 1,
    scaleY: 1
  };
}

export function dampMotion(m: Motion | null, factor: number): Motion {
  if (!m || factor <= 0.001) return defaultMotion();
  return {
    breath: m.breath * factor,
    blink: m.blink * factor,
    head: m.head * factor,
    ear: m.ear * factor,
    paw: m.paw * factor,
    tailAmp: m.tailAmp * factor,
    tailPhase: m.tailPhase,
    tailDroop: m.tailDroop,
    rotate: m.rotate * factor,
    shiftX: m.shiftX * factor,
    shiftY: m.shiftY * factor,
    scaleX: 1 + (m.scaleX - 1) * factor,
    scaleY: 1 + (m.scaleY - 1) * factor
  };
}

const TAU = Math.PI * 2;
const smooth = (a: number, b: number, x: number): number => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};
const bump = (t: number, a: number, b: number, c: number, d: number): number =>
  smooth(a, b, t) * (1 - smooth(c, d, t));
const wave = (t: number, hz: number): number => Math.sin(TAU * hz * t);

/** Continuous physical states keep moving; everything else settles so an idle pet costs 0 CPU. */
export function isContinuous({ pose, anim }: SceneInput): boolean {
  return (
    pose === 'walk' ||
    pose === 'dangle' ||
    pose === 'fall' ||
    pose === 'climb' ||
    anim === 'walk' ||
    anim === 'run' ||
    anim === 'type'
  );
}

/** Seconds of motion after a pose change before the pet settles (two full breaths). */
export const SETTLE_SECONDS = 6.4;

const IN_PLACE_MICRO_DUR: Readonly<Partial<Record<PetAnim, number>>> = {
  tilt: 1.45,
  perk: 1.35,
  nod: 1.5,
  shy: 1.4,
  pat: 1.4,
  petted: 2.35
};

/** Finite playback length (seconds) for the current non-continuous scene before returning to 0 fps. */
export function sceneSettleSeconds(scene: SceneInput): number {
  const d = IN_PLACE_MICRO_DUR[scene.anim];
  if (d !== undefined) return d;
  if (scene.pose === 'petted') return 2.35;
  if (scene.anim === 'stretch') return 1.9;
  if (scene.anim === 'lick-paw' || scene.anim === 'eat' || scene.anim === 'push-ball') return 1.95;
  if (scene.anim === 'land') return 0.42;
  return SETTLE_SECONDS;
}

/** Apply smooth in-place small reactions (`tilt`/`perk`/`nod`/`shy`/`pat`) and `petted` purr on any rest clip. */
function applyInPlaceReaction(m: Motion, clip: ClipId, anim: PetAnim, pose: PetPose, t: number): boolean {
  const effectiveAnim: PetAnim =
    pose === 'petted' && anim === 'none' ? 'petted' : anim;

  if (effectiveAnim === 'petted') {
    const d = 2.35;
    const env = bump(t, 0, 0.22, d - 0.35, d);
    const rub = wave(t, 1.55) * env;
    const purrBreath = (0.5 - 0.5 * Math.cos(TAU * 1.15 * t)) * env;
    m.breath = 0.25 + 0.75 * purrBreath;
    m.blink = 0.94 * bump(t, 0.05, 0.22, d - 0.35, d - 0.05);
    m.head = (clip === 'sit' ? 4.8 : 5.6) * env + 2.6 * rub;
    m.ear = -5 * env;
    m.rotate = 1.45 * rub;
    m.scaleY = 1 - 0.015 * env;
    m.scaleX = 1 + 0.01 * env;
    m.tailAmp = (clip === 'stand' ? 15 : clip === 'sit' ? 11 : 10) * env;
    m.tailPhase = TAU * 1.35 * t;
    return true;
  }

  if (effectiveAnim === 'tilt') {
    const d = 1.45;
    const env = bump(t, 0, 0.22, d - 0.28, d);
    m.head = (clip === 'sit' ? -7.5 : clip === 'loaf' ? 7.5 : 8.8) * env;
    m.ear = 10 * bump(t, 0.06, 0.18, 0.52, 0.85);
    m.rotate = 1.1 * env;
    m.tailAmp = (clip === 'stand' ? 11 : 8) * env;
    m.tailPhase = TAU * 1.05 * t;
    return true;
  }
  if (effectiveAnim === 'perk') {
    const d = 1.35;
    const env = bump(t, 0, 0.14, d - 0.28, d);
    m.scaleY = 1 + 0.032 * env;
    m.scaleX = 1 - 0.014 * env;
    m.head = (clip === 'loaf' ? -5.8 : -5.2) * env;
    m.ear = 14 * wave(t, 4.2) * bump(t, 0.03, 0.12, 0.62, 0.95);
    m.blink = 0;
    m.tailAmp = (clip === 'stand' ? 13 : 9) * env;
    m.tailPhase = TAU * 1.55 * t;
    return true;
  }
  if (effectiveAnim === 'nod') {
    const d = 1.5;
    const env = bump(t, 0, 0.16, d - 0.26, d);
    const nods = Math.abs(Math.sin(Math.PI * 2 * Math.min(1, t / d)));
    m.head = (clip === 'sit' ? 5.2 : 5.8) * nods * env;
    m.blink = 0.68 * bump(t, 0.18, 0.34, 0.64, 0.86);
    m.scaleY = 1 - 0.014 * nods * env;
    m.tailAmp = 8 * env;
    m.tailPhase = TAU * 0.9 * t;
    return true;
  }
  if (effectiveAnim === 'shy') {
    const d = 1.4;
    const env = bump(t, 0, 0.2, d - 0.28, d);
    m.head = 6.2 * env;
    m.blink = 0.94 * bump(t, 0.06, 0.22, d - 0.32, d - 0.06);
    m.scaleY = 1 - 0.018 * env;
    m.scaleX = 1 + 0.012 * env;
    m.tailAmp = 8 * env;
    m.tailPhase = TAU * 0.7 * t;
    return true;
  }
  if (effectiveAnim === 'pat') {
    const d = 1.4;
    const env = bump(t, 0, 0.18, d - 0.26, d);
    const purr = wave(t, 2.0) * env;
    m.head = 5.4 * env + 1.6 * purr;
    m.blink = 0.92 * bump(t, 0.05, 0.2, d - 0.3, d - 0.06);
    m.rotate = 1.35 * purr;
    m.scaleY = 1 - 0.015 * env;
    m.tailAmp = (clip === 'stand' ? 14 : 9) * env;
    m.tailPhase = TAU * 1.45 * t;
    return true;
  }
  return false;
}

/**
 * All motion as a pure function of time so it can be unit-checked and never drifts.
 * `t` is seconds since the scene started; `walkPhase` is normalized gait cycle phase in [0, 1).
 */
export function motionAt(scene: SceneInput, clip: ClipId, t: number, walkPhase = 0): Motion {
  const m: Motion = {
    breath: 0.5 - 0.5 * Math.cos((TAU * t) / 3.2),
    blink: Math.max(bump(t, 1.1, 1.2, 1.24, 1.4), bump(t, 4.2, 4.45, 4.7, 5.0)),
    head: 0,
    ear: 13 * (bump(t, 0.5, 0.57, 0.59, 0.7) + 0.7 * bump(t, 0.74, 0.8, 0.82, 0.94)),
    paw: 0,
    tailAmp: 7,
    tailPhase: (TAU * t) / 3.2,
    tailDroop: 0,
    rotate: 0,
    shiftX: 0,
    shiftY: 0,
    scaleX: 1,
    scaleY: 1
  };
  const { pose, anim } = scene;

  if (clip === 'walk' || clip === 'trot') {
    const ph = walkPhase * TAU;
    const isTrot = clip === 'trot';
    const s2 = Math.sin(ph * 2);
    m.breath = 0.25;
    m.blink = 0;
    m.ear = 0;
    m.tailAmp = isTrot ? 6.0 : 3.8;
    m.tailPhase = ph + 0.5;
    if (isTrot) {
      const bounce = Math.abs(Math.sin(ph));
      m.rotate = 2.4 + 0.7 * s2;
      m.shiftY = -0.013 * bounce;
      m.scaleY = 1.0 + 0.015 * (bounce - 0.5);
      m.scaleX = 1.0 - 0.008 * (bounce - 0.5);
      m.head = -1.4 + 0.9 * s2;
    } else {
      m.head = 0.7 * s2;
    }
    return m;
  }

  switch (clip) {
    case 'stand':
      m.tailAmp = 13;
      m.head = 5 * bump(t, 1.8, 2.5, 3.3, 4.1);
      if (applyInPlaceReaction(m, 'stand', anim, pose, t)) break;
      if (pose === 'happy') {
        m.tailAmp = 17;
        m.tailPhase = (TAU * t) / 1.1;
      }
      if (anim === 'scratch') {
        m.head = 5 * bump(t, 0, 0.2, 1.3, 1.6) + 2.2 * wave(t, 7) * bump(t, 0.1, 0.3, 1.2, 1.5);
      }
      if (anim === 'worried-shake') m.head = 4 * wave(t, 3) * bump(t, 0, 0.1, 0.8, 1.2);
      break;
    case 'sit':
      m.head = -4 * bump(t, 1.8, 2.4, 3.4, 4.1);
      m.tailAmp = 6;
      if (applyInPlaceReaction(m, 'sit', anim, pose, t)) break;
      if (anim === 'alert') {
        m.scaleY = 1 + 0.035 * bump(t, 0, 0.12, 0.9, 1.4);
        m.head = -5 * bump(t, 0, 0.12, 0.9, 1.4);
        m.ear = 14 * wave(t, 4) * bump(t, 0, 0.05, 0.5, 0.8);
        m.blink = 0;
      } else if (anim === 'scratch') {
        m.head = 4 * bump(t, 0, 0.2, 1.3, 1.6) + 2.0 * wave(t, 7) * bump(t, 0.1, 0.3, 1.2, 1.5);
      } else if (anim === 'worried-shake') {
        m.head = 4 * wave(t, 3) * bump(t, 0, 0.1, 0.8, 1.2);
      }
      break;
    case 'loaf':
      m.head = 2.5 * bump(t, 1.8, 2.6, 3.4, 4.2);
      m.tailAmp = 5;
      if (applyInPlaceReaction(m, 'loaf', anim, pose, t)) break;
      if (anim === 'knead') {
        m.rotate = 1.1 * wave(t, 1.3);
        m.shiftY = -0.006 * Math.abs(wave(t, 1.3));
        m.blink = bump(t, 0.2, 0.6, 1.6, 2);
      } else if (anim === 'type') {
        m.head = 2.2 * wave(t, 2.4);
      } else if (anim === 'yawn') {
        m.head = -8 * bump(t, 0.1, 0.6, 1.2, 1.9);
        m.blink = bump(t, 0.1, 0.5, 1.5, 2.1);
      } else if (anim === 'snub' || anim === 'pout') {
        m.head = 7 * bump(t, 0, 0.3, 1.2, 1.7);
        m.blink = bump(t, 0.1, 0.35, 1.2, 1.6);
      } else if (anim === 'loaf' || anim === 'wait-lie') {
        m.blink = bump(t, 0.6, 1.1, 2.0, 2.5);
      } else if (anim === 'worried-shake') {
        m.head = 4 * wave(t, 3) * bump(t, 0, 0.1, 0.8, 1.2);
      } else if (pose === 'worried') {
        m.head = 4 * wave(t, 0.5) * bump(t, 0, 0.3, 2.5, 3.2);
      }
      break;
    case 'sleep':
      m.breath = 0.5 - 0.5 * Math.cos((TAU * t) / SETTLE_SECONDS);
      m.tailAmp = 4;
      m.tailPhase = (TAU * t) / SETTLE_SECONDS;
      break;
    case 'stretch': {
      const s = bump(t, 0, 0.45, 1.15, 1.75);
      m.scaleX = 1 + 0.05 * s;
      m.scaleY = 1 - 0.05 * s;
      m.head = -5 * s;
      m.tailAmp = 11 * s;
      m.tailPhase = (TAU * t) / 1.6;
      break;
    }
    case 'lick':
      m.tailAmp = 6;
      if (anim === 'push-ball') {
        const push = bump(t, 0.35, 0.55, 0.7, 1.1);
        m.rotate = 5 * push;
        m.paw = 16 * push;
        m.blink = 0;
      } else {
        const env = bump(t, 0, 0.18, 1.55, 1.9);
        const s = 0.5 - 0.5 * Math.cos(TAU * 1.5 * t);
        m.head = 6 * s * env;
        m.paw = -9 * s * env;
        m.blink = anim === 'eat' ? 0 : 0.75 * s * env;
      }
      break;
    case 'climb':
      m.tailAmp = 9;
      m.tailPhase = (TAU * t) / 1.4;
      if (anim === 'pounce') {
        const leap = bump(t, 0.35, 0.6, 0.8, 1.25);
        m.scaleY = 1 - 0.08 * bump(t, 0, 0.2, 0.3, 0.45);
        m.rotate = 24 * leap;
        m.shiftX = -0.17 - 0.1 * leap;
        m.shiftY = -0.02 * leap;
        m.tailAmp = 5;
        m.paw = -8 * leap;
        m.blink = 0;
      } else if (anim === 'bat-edge' || anim === 'wave') {
        m.paw = 14 * Math.max(0, wave(t, anim === 'wave' ? 2 : 3)) * bump(t, 0, 0.1, 1.2, 1.5);
        m.tailAmp = 5;
        if (anim === 'wave') m.shiftX = -0.15;
      } else {
        const s = wave(t, 1.2);
        m.paw = 7 * s;
        m.rotate = 0.9 * s;
        m.shiftY = -0.012 * Math.abs(s);
      }
      break;
    case 'dangle': {
      const flail = pose === 'fall' ? 2.6 : 1;
      m.head = 4.5 * wave(t, 0.7 * flail);
      m.paw = 12 * wave(t, 1.3 * flail);
      m.tailAmp = 14;
      m.tailPhase = TAU * 0.9 * flail * t;
      m.blink = bump(t % 4, 1.4, 1.5, 1.55, 1.7);
      break;
    }
    case 'belly':
      m.shiftY = -0.02;
      m.rotate = 1.6 * wave(t, 0.9) * bump(t, 0, 0.2, 1.6, 2.2);
      m.paw = 12 * wave(t, 1.8) * bump(t, 0, 0.2, 1.8, 2.4);
      m.head = 5 * wave(t, 0.9) * bump(t, 0, 0.2, 1.8, 2.4);
      m.tailAmp = 5;
      m.tailPhase = (TAU * t) / 1.6;
      break;
    case 'roll':
      m.shiftY = -0.02;
      m.breath = 0.5 - 0.5 * Math.cos(TAU * 0.6 * t);
      m.head = 4 * wave(t, 0.6);
      m.paw = 9 * wave(t, 1.2);
      m.tailAmp = 5;
      m.tailPhase = TAU * 0.6 * t;
      break;
    case 'peek':
      m.head = 4 * bump(t, 1.8, 2.5, 3.3, 4.1);
      if (pose === 'sleep') {
        m.blink = 1;
      } else if (anim === 'type') {
        m.head = 1.6 * wave(t, 2.4);
      } else if (applyInPlaceReaction(m, 'peek', anim, pose, t)) {
        // handled smoothly in place
      } else if (anim !== 'none') {
        m.head = 5 * wave(t, 0.8) * bump(t, 0, 0.2, 1.4, 2);
      }
      if (anim === 'lick-paw' || anim === 'loaf' || anim === 'knead') {
        m.blink = bump(t, 0.1, 0.4, 1.4, 1.8);
      }
      break;
  }

  if (!isContinuous(scene)) {
    const settleLen = sceneSettleSeconds(scene);
    const k = 1 - smooth(settleLen - 0.6, settleLen, t);
    m.tailAmp *= k;
    m.head *= k;
    m.paw *= k;
    m.rotate *= k;
  }
  return m;
}

/** Tiny one-off life signs between settles. `t` in seconds. */
export type IdleKind = 'blink' | 'ear' | 'tail' | 'breathe';
export const IDLE_SECONDS: Readonly<Record<IdleKind, number>> = {
  blink: 0.32,
  ear: 0.5,
  tail: 1.8,
  breathe: 4.2
};

export function idleMotionAt(scene: SceneInput, clip: ClipId, kind: IdleKind, t: number): Motion {
  const m = motionAt(scene, clip, sceneSettleSeconds(scene));
  const d = IDLE_SECONDS[kind];
  if (kind === 'blink') m.blink = Math.max(m.blink, bump(t, 0, 0.1, 0.14, 0.32));
  if (kind === 'ear') m.ear = 13 * (bump(t, 0, 0.07, 0.09, 0.2) + 0.7 * bump(t, 0.24, 0.3, 0.32, 0.45));
  if (kind === 'tail') {
    m.tailAmp = 11 * Math.sin((Math.PI * t) / d);
    m.tailPhase = (TAU * t) / d;
  }
  if (kind === 'breathe') m.breath = 0.5 - 0.5 * Math.cos((TAU * t) / d);
  return m;
}
