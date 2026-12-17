import type { PetAnim, PetPose } from '../species';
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

/**
 * 小满: real photographs, bent at runtime. Every texture shares one 78x67.6-unit canvas around the
 * 60x52-unit sprite box (1.3x, bottom aligned), so poses swap without re-layout.
 * All coordinates below are 0..1 in that canvas, y pointing down. Every photo faces right.
 */
export type ClipId =
  | 'stand'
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
  /** Separate layer drawn behind the body; only the `tail` rotor moves it. */
  back?: string;
  /** cx, cy, rx, ry, slope */
  eyes: readonly (readonly [number, number, number, number, number])[];
  /** cx, cy, rx, ry of the rib cage */
  chest: readonly [number, number, number, number];
  head?: Rotor;
  tail?: Rotor;
  paw?: Rotor;
  ear?: Rotor;
}

export const CLIPS: Readonly<Record<ClipId, Clip>> = {
  stand: {
    src: stand,
    lid: standLid,
    back: standTail,
    eyes: [
      [0.637, 0.4763, 0.0252, 0.0252, 0.1209],
      [0.7298, 0.4992, 0.0227, 0.0198, 0.0846]
    ],
    chest: [0.45, 0.6, 0.24, 0.24],
    head: { pivot: [0.645, 0.594], center: [0.695, 0.41], radius: [0.23, 0.23], bend: 0 },
    ear: { pivot: [0.607, 0.357], center: [0.6, 0.323], radius: [0.05, 0.06], bend: 0 },
    tail: { pivot: [0.335, 0.49], center: [0.23, 0.28], radius: [0.6, 0.6], bend: 0.4 }
  },
  sit: {
    src: sit,
    lid: sitLid,
    eyes: [[0.604, 0.2865, 0.018, 0.0155, 0.05]],
    chest: [0.66, 0.58, 0.2, 0.25],
    head: { pivot: [0.6, 0.41], center: [0.6, 0.3], radius: [0.14, 0.14], bend: 0 },
    ear: { pivot: [0.52, 0.34], center: [0.51, 0.31], radius: [0.04, 0.05], bend: 0 },
    tail: { pivot: [0.4, 0.83], center: [0.2, 0.84], radius: [0.17, 0.17], bend: 0.22 }
  },
  loaf: {
    src: loaf,
    lid: loafLid,
    eyes: [
      [0.711, 0.681, 0.022, 0.015, 0.1],
      [0.79, 0.6775, 0.02, 0.0165, -0.25]
    ],
    chest: [0.38, 0.74, 0.26, 0.18],
    head: { pivot: [0.74, 0.8], center: [0.755, 0.66], radius: [0.15, 0.14], bend: 0 },
    ear: { pivot: [0.82, 0.6], center: [0.83, 0.565], radius: [0.035, 0.045], bend: 0 }
  },
  sleep: {
    src: sleep,
    eyes: [],
    chest: [0.5, 0.55, 0.24, 0.22],
    head: { pivot: [0.66, 0.55], center: [0.78, 0.62], radius: [0.16, 0.18], bend: 0 },
    tail: { pivot: [0.25, 0.52], center: [0.16, 0.54], radius: [0.11, 0.14], bend: 0.16 }
  },
  stretch: {
    src: stretch,
    eyes: [],
    chest: [0.5, 0.74, 0.22, 0.18],
    head: { pivot: [0.8, 0.74], center: [0.81, 0.61], radius: [0.12, 0.12], bend: 0 },
    tail: { pivot: [0.33, 0.77], center: [0.15, 0.76], radius: [0.18, 0.14], bend: 0.26 }
  },
  lick: {
    src: lick,
    lid: lickLid,
    eyes: [[0.578, 0.3, 0.018, 0.0155, 0.05]],
    chest: [0.58, 0.64, 0.18, 0.22],
    head: { pivot: [0.6, 0.42], center: [0.59, 0.31], radius: [0.13, 0.14], bend: 0 },
    paw: { pivot: [0.71, 0.53], center: [0.84, 0.53], radius: [0.13, 0.16], bend: 0.14 },
    tail: { pivot: [0.43, 0.87], center: [0.25, 0.9], radius: [0.17, 0.12], bend: 0.22 }
  },
  climb: {
    src: climb,
    lid: climbLid,
    eyes: [[0.6785, 0.1185, 0.0175, 0.015, 0.05]],
    chest: [0.68, 0.55, 0.16, 0.24],
    head: { pivot: [0.655, 0.25], center: [0.66, 0.13], radius: [0.11, 0.14], bend: 0 },
    paw: { pivot: [0.79, 0.27], center: [0.84, 0.13], radius: [0.07, 0.16], bend: 0.15 },
    tail: { pivot: [0.52, 0.73], center: [0.37, 0.88], radius: [0.17, 0.16], bend: 0.26 }
  },
  dangle: {
    src: dangle,
    lid: dangleLid,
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
    eyes: [],
    chest: [0.45, 0.45, 0.22, 0.2],
    head: { pivot: [0.7, 0.56], center: [0.81, 0.63], radius: [0.13, 0.17], bend: 0 },
    paw: { pivot: [0.55, 0.66], center: [0.54, 0.77], radius: [0.08, 0.1], bend: 0 },
    tail: { pivot: [0.22, 0.7], center: [0.28, 0.88], radius: [0.16, 0.18], bend: 0.28 }
  },
  roll: {
    src: roll,
    eyes: [],
    chest: [0.45, 0.42, 0.22, 0.2],
    head: { pivot: [0.69, 0.47], center: [0.8, 0.53], radius: [0.13, 0.18], bend: 0 },
    paw: { pivot: [0.61, 0.59], center: [0.64, 0.71], radius: [0.09, 0.1], bend: 0 },
    tail: { pivot: [0.2, 0.64], center: [0.28, 0.85], radius: [0.18, 0.2], bend: 0.3 }
  },
  peek: {
    src: peek,
    lid: peekLid,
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

/** Which photo tells the story best. Poses the camera never caught fall back to the nearest one. */
export function resolveClip({ pose, anim, peek }: SceneInput): ClipId {
  if (pose === 'dangle' || pose === 'fall' || anim === 'dangle' || anim === 'pickup') return 'dangle';
  if (pose === 'climb' || anim === 'climb' || anim === 'mantle') return 'climb';
  // The bust has no legs, so any jump over the edge uses the whole cat.
  if (peek && anim !== 'hop' && anim !== 'celebrate' && anim !== 'land' && anim !== 'walk') return 'peek';
  if (pose === 'sleep') return 'sleep';
  if (pose === 'petted') return 'roll';
  if (pose === 'lie' && anim === 'none') return 'loaf';
  switch (anim) {
    case 'lick-paw':
    case 'eat':
    case 'push-ball':
      return 'lick';
    case 'stretch':
      return 'stretch';
    case 'roll':
      return 'belly';
    case 'petted':
      return 'roll';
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
    case 'perk':
      return 'sit';
    case 'walk':
    case 'run':
    case 'scratch':
    case 'tilt':
    case 'nod':
    case 'shy':
    case 'pat':
    case 'worried-shake':
      return 'stand';
  }
  if (pose === 'sit') return 'sit';
  if (pose === 'worried') return 'loaf';
  return 'stand';
}

export interface Motion {
  breath: number;
  blink: number;
  head: number;
  ear: number;
  paw: number;
  tailAmp: number;
  tailPhase: number;
  /** Whole-cat transform around the feet: degrees, canvas fractions, scale. */
  rotate: number;
  shiftX: number;
  shiftY: number;
  scaleX: number;
  scaleY: number;
}

const TAU = Math.PI * 2;
const smooth = (a: number, b: number, x: number): number => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};
const bump = (t: number, a: number, b: number, c: number, d: number): number =>
  smooth(a, b, t) * (1 - smooth(c, d, t));
const wave = (t: number, hz: number): number => Math.sin(TAU * hz * t);

/** Continuous physical states keep moving; everything else settles so an idle pet costs nothing. */
export function isContinuous({ pose, anim }: SceneInput): boolean {
  return (
    pose === 'walk' ||
    pose === 'dangle' ||
    pose === 'fall' ||
    pose === 'climb' ||
    pose === 'petted' ||
    anim === 'walk' ||
    anim === 'type' ||
    anim === 'petted'
  );
}

/** Seconds of motion after a pose change before the pet settles (two full breaths). */
export const SETTLE_SECONDS = 6.4;

/**
 * All motion as a pure function of time so it can be unit-checked and never drifts.
 * `t` is seconds since the scene started; amplitudes are degrees unless noted.
 */
export function motionAt(scene: SceneInput, clip: ClipId, t: number): Motion {
  const m: Motion = {
    breath: 0.5 - 0.5 * Math.cos((TAU * t) / 3.2),
    blink: Math.max(bump(t, 1.1, 1.2, 1.24, 1.4), bump(t, 4.2, 4.45, 4.7, 5.0)),
    head: 0,
    ear: 13 * (bump(t, 0.5, 0.57, 0.59, 0.7) + 0.7 * bump(t, 0.74, 0.8, 0.82, 0.94)),
    paw: 0,
    tailAmp: 7,
    tailPhase: (TAU * t) / 3.2,
    rotate: 0,
    shiftX: 0,
    shiftY: 0,
    scaleX: 1,
    scaleY: 1
  };
  const { pose, anim } = scene;

  switch (clip) {
    case 'stand':
      m.tailAmp = 13;
      m.head = 5 * bump(t, 1.8, 2.5, 3.3, 4.1);
      if (pose === 'walk' || anim === 'walk') {
        // Gentle shuffle: one photo cannot step, so weight shifts instead.
        const s = wave(t, 1);
        m.breath = 0.5;
        m.head = 1.6 * s;
        m.shiftY = -0.016 * Math.abs(s);
        m.rotate = 1.7 * s;
        m.scaleY = 1 + 0.018 * (Math.abs(s) - 0.5);
        m.tailAmp = 9;
        m.tailPhase = TAU * t;
      } else if (pose === 'happy') {
        m.tailAmp = 17;
        m.tailPhase = (TAU * t) / 1.1;
      }
      if (anim === 'tilt') m.head = 9 * bump(t, 0, 0.3, 1.1, 1.5);
      if (anim === 'scratch') m.head = 5 * bump(t, 0, 0.2, 1.3, 1.6) + 2.2 * wave(t, 7) * bump(t, 0.1, 0.3, 1.2, 1.5);
      if (anim === 'nod') m.head = 4 * Math.abs(wave(t, 1)) * bump(t, 0, 0.1, 1.2, 1.6);
      if (anim === 'worried-shake') m.head = 4 * wave(t, 3) * bump(t, 0, 0.1, 0.8, 1.2);
      if (anim === 'pat' || anim === 'shy') {
        m.head = 6 * bump(t, 0, 0.25, 0.9, 1.4);
        m.blink = bump(t, 0, 0.2, 1.1, 1.4);
      }
      break;
    case 'sit':
      m.head = -4 * bump(t, 1.8, 2.4, 3.4, 4.1);
      m.tailAmp = 6;
      if (anim === 'alert' || anim === 'perk') {
        m.scaleY = 1 + 0.035 * bump(t, 0, 0.12, 0.9, 1.4);
        m.head = -5 * bump(t, 0, 0.12, 0.9, 1.4);
        m.ear = 14 * wave(t, 4) * bump(t, 0, 0.05, 0.5, 0.8);
        m.blink = 0;
      }
      break;
    case 'loaf':
      m.head = 2.5 * bump(t, 1.8, 2.6, 3.4, 4.2);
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
      const s = bump(t, 0, 0.5, 1.1, 1.7);
      m.scaleX = 1 + 0.05 * s;
      m.scaleY = 1 - 0.05 * s;
      m.head = -5 * s;
      m.tailAmp = 11;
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
        // Head dips to the paw again and again, eyes half shut: the way it grooms.
        const s = 0.5 - 0.5 * Math.cos(TAU * 1.5 * t);
        m.head = 6 * s;
        m.paw = -9 * s;
        m.blink = anim === 'eat' ? 0 : 0.75 * s;
      }
      break;
    case 'climb':
      m.tailAmp = 9;
      m.tailPhase = (TAU * t) / 1.4;
      if (anim === 'pounce') {
        const leap = bump(t, 0.35, 0.6, 0.8, 1.25);
        m.scaleY = 1 - 0.08 * bump(t, 0, 0.2, 0.3, 0.45);
        m.rotate = 24 * leap;
        // This photo hugs the right edge for climbing; off the wall it needs room to lunge.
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
      if (pose === 'sleep') m.blink = 1;
      else if (anim === 'type') m.head = 1.6 * wave(t, 2.4);
      else if (anim !== 'none') m.head = 5 * wave(t, 0.8) * bump(t, 0, 0.2, 1.4, 2);
      if (anim === 'lick-paw' || anim === 'loaf' || anim === 'petted' || anim === 'pat' || anim === 'knead') {
        m.blink = bump(t, 0.1, 0.4, 1.4, 1.8);
      }
      break;
  }
  if (clip === 'peek' && pose === 'petted') m.blink = 1;

  if (!isContinuous(scene)) {
    // Ease every sway back to rest so the final frame is exactly the still photo.
    const k = 1 - smooth(SETTLE_SECONDS - 0.9, SETTLE_SECONDS, t);
    m.tailAmp *= k;
    m.head *= k;
    m.paw *= k;
    m.rotate *= k;
  }
  return m;
}

/** Tiny one-off life signs between settles. `t` in seconds, returns null when finished. */
export type IdleKind = 'blink' | 'ear' | 'tail' | 'breathe';
export const IDLE_SECONDS: Readonly<Record<IdleKind, number>> = {
  blink: 0.32,
  ear: 0.5,
  tail: 1.8,
  breathe: 4.2
};

export function idleMotionAt(scene: SceneInput, clip: ClipId, kind: IdleKind, t: number): Motion {
  const m = motionAt(scene, clip, SETTLE_SECONDS);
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
