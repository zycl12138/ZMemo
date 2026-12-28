import type { AtlasId, ClipId } from './clips';

/**
 * 2D Local Soft-Mesh Anatomical Micro-Motion Engine for Xiaoman.
 *
 * Replaces whole-image rigid transforms ("moving cardboard photo") with independent,
 * anatomically weighted vertex deformations over a compact 12x12 triangle mesh:
 * - Neck-pivoted head tilt & subtle cursor look-up shift (ONLY skull + ears move!)
 * - Independent left/right ear tip flicks (unmistakably feline single-ear twitches)
 * - Root-anchored wave-weighted tail swish & lift (`s^1.6` falloff, zero base tearing)
 * - Localized dorsal/flank ribcage breathing (head & paws stay 100% still)
 * - Strict C^2 `floorPin` lock on paws/haunches (`dx === 0, dy === 0` guaranteed!)
 *
 * Performance & visual quality guarantees:
 * - Zero runtime imports from `.webp` modules (directly runnable in Node unit tests).
 * - Neutral-params fast-path draws a single crisp `drawImage` (0 mesh overhead when settled).
 * - Deformed frames run an offscreen 256x256 inverse-bilinear pixel warp in typed arrays
 *   (ZERO `ctx.clip()` calls, ZERO GPU Metal stencil-pass flushes, 1 `putImageData` + 1 `drawImage`!).
 * - Zero-displacement cells (floor-pinned paws) copy 32-bit rows verbatim via `Uint32Array.set`
 *   (bit-for-bit pixel-identical to neutral drawImage, zero blur).
 * - Alpha-weighted bilinear sampling prevents dark/white edge halos and makes triangle seams
 *   mathematically impossible.
 * - Source tile pixel cache is strictly LRU-capped (`MAX_TILE_PIXEL_CACHE = 8`, <= 2.0 MB) and
 *   evicted automatically with atlas eviction / hide / sleep.
 */

export type PartRigId = 'stand' | 'sit' | 'loaf' | 'peek';

export interface PartDeformParams {
  /** Neck-pivoted head rotation in degrees (-8..+8). Negative = look up (facing right), positive = nod/tuck down. */
  headTiltDeg: number;
  /** Subtle horizontal head shift in normalized tile units (typically -0.02..+0.02). */
  headDx: number;
  /** Subtle vertical head shift in normalized tile units (negative = lift/look up, positive = tuck down). */
  headDy: number;
  /** Independent left-ear outward/downward flick in [0..1]. */
  earLTwitch: number;
  /** Independent right-ear outward/downward flick in [0..1]. */
  earRTwitch: number;
  /** Horizontal/rotational tail wave sway in [-1..+1]. */
  tailSway: number;
  /** Vertical tail lift/curl in [-1..+1] (positive = lift upward). */
  tailLift: number;
  /** Localized chest/flank ribcage breathing in [-1..+1] (head & paws stay locked). */
  breathe: number;
}

export const NEUTRAL_PART_DEFORM: Readonly<PartDeformParams> = Object.freeze({
  headTiltDeg: 0,
  headDx: 0,
  headDy: 0,
  earLTwitch: 0,
  earRTwitch: 0,
  tailSway: 0,
  tailLift: 0,
  breathe: 0
});

export interface PartWeights {
  floorPin: number;
  wHead: number;
  wEarL: number;
  wEarR: number;
  wTail: number;
  wChest: number;
}

export interface DeformedVertex {
  u: number;
  v: number;
  dx: number;
  dy: number;
}

export interface TailRigSpec {
  root: readonly [number, number];
  tip: readonly [number, number];
  halfWidth: number;
  /** X-coordinate guard where tail weight fades smoothly to 0 before entering hind leg/haunch. */
  rootGuardStartU: number;
  rootGuardEndU: number;
  swayAmpX: number;
  swayAmpY: number;
  /** Extra upward arc on sway for hanging tail pendulum motion. */
  swayArcY: number;
  liftAmpX: number;
  liftAmpY: number;
}

export interface PartRigDef {
  id: PartRigId;
  /** Tight normalized [0..1] tile bbox covering every frame used with this rig. */
  bbox: { u0: number; v0: number; u1: number; v1: number };
  /** 12-row 12-bit mask of non-empty quads (bit `col` = quad `(col, row)`). */
  activeMask: readonly number[];
  neckPivot: readonly [number, number];
  headCenter: readonly [number, number];
  headRx: number;
  headRyUp: number;
  headRyDown: number;
  headInner: number;
  headOuter: number;
  earL: readonly [number, number];
  earR: readonly [number, number];
  earRadius: number;
  earLFlick: readonly [number, number];
  earRFlick: readonly [number, number];
  chestCenter: readonly [number, number];
  chestRadius: readonly [number, number];
  tail: TailRigSpec | null;
  /** Floor-pin ramp for body/paws (exact 0 for `v >= pawPinEndV` when `u >= pawMaskEndU`). */
  pawPinStartV: number;
  pawPinEndV: number;
  /** Optional horizontal separation so left-side curled/hanging tail stays free while paws lock. */
  pawMaskStartU: number | null;
  pawMaskEndU: number | null;
  tailPinStartV: number;
  tailPinEndV: number;
}

export const PART_MESH_GRID = 12;
const VERTS_PER_SIDE = PART_MESH_GRID + 1;
const VERTEX_COUNT = VERTS_PER_SIDE * VERTS_PER_SIDE;

/**
 * Pixel-verified anatomical rigs in normalized 256x256 tile space (facing RIGHT).
 * Every coordinate and active quad bitmask was verified against the RGBA WebP sprite sheets.
 */
export const PART_RIGS: Readonly<Record<PartRigId, PartRigDef>> = {
  stand: {
    id: 'stand',
    bbox: { u0: 0.02, v0: 0.26, u1: 0.92, v1: 0.96 },
    activeMask: [
      0xf80, 0xfe0, 0xff8, 0xffc, 0xffc, 0xffe, 0xfff, 0xfff, 0x7ff, 0xfff, 0xfff, 0xfd8
    ],
    neckPivot: [0.67, 0.58],
    headCenter: [0.72, 0.45],
    headRx: 0.2,
    headRyUp: 0.2,
    headRyDown: 0.2,
    headInner: 0.88,
    headOuter: 1.24,
    earL: [0.6, 0.33],
    earR: [0.83, 0.32],
    earRadius: 0.095,
    earLFlick: [-0.024, 0.014],
    earRFlick: [0.024, 0.014],
    chestCenter: [0.46, 0.59],
    chestRadius: [0.22, 0.16],
    tail: {
      root: [0.27, 0.63],
      tip: [0.08, 0.77],
      halfWidth: 0.115,
      rootGuardStartU: 0.24,
      rootGuardEndU: 0.29,
      swayAmpX: 0.044,
      swayAmpY: 0.012,
      swayArcY: -0.014,
      liftAmpX: -0.016,
      liftAmpY: -0.048
    },
    pawPinStartV: 0.73,
    pawPinEndV: 0.79,
    pawMaskStartU: 0.2,
    pawMaskEndU: 0.245,
    tailPinStartV: 0.81,
    tailPinEndV: 0.86
  },
  sit: {
    id: 'sit',
    bbox: { u0: 0.02, v0: 0.19, u1: 0.87, v1: 0.96 },
    activeMask: [
      0x700, 0xfe0, 0xfe0, 0xfe0, 0xff0, 0xff0, 0xff8, 0xff8, 0x7f8, 0x7ff, 0x7ff, 0x7ff
    ],
    neckPivot: [0.64, 0.6],
    headCenter: [0.69, 0.48],
    headRx: 0.19,
    headRyUp: 0.28,
    headRyDown: 0.18,
    headInner: 0.88,
    headOuter: 1.24,
    earL: [0.57, 0.34],
    earR: [0.79, 0.34],
    earRadius: 0.095,
    earLFlick: [-0.024, 0.014],
    earRFlick: [0.024, 0.014],
    chestCenter: [0.52, 0.71],
    chestRadius: [0.19, 0.14],
    tail: {
      root: [0.29, 0.86],
      tip: [0.09, 0.87],
      halfWidth: 0.115,
      rootGuardStartU: 0.27,
      rootGuardEndU: 0.31,
      swayAmpX: 0.03,
      swayAmpY: -0.018,
      swayArcY: -0.008,
      liftAmpX: 0.006,
      liftAmpY: -0.038
    },
    pawPinStartV: 0.78,
    pawPinEndV: 0.85,
    pawMaskStartU: 0.28,
    pawMaskEndU: 0.32,
    tailPinStartV: 0.95,
    tailPinEndV: 0.99
  },
  loaf: {
    id: 'loaf',
    bbox: { u0: 0.05, v0: 0.5, u1: 0.94, v1: 0.96 },
    activeMask: [
      0x780, 0x7f0, 0xffc, 0xffc, 0xffc, 0xffe, 0xffe, 0xfff, 0xfff, 0xfff, 0xfff, 0xfff
    ],
    neckPivot: [0.68, 0.77],
    headCenter: [0.73, 0.67],
    headRx: 0.18,
    headRyUp: 0.18,
    headRyDown: 0.13,
    headInner: 0.88,
    headOuter: 1.24,
    earL: [0.62, 0.56],
    earR: [0.82, 0.55],
    earRadius: 0.088,
    earLFlick: [-0.022, 0.013],
    earRFlick: [0.022, 0.013],
    chestCenter: [0.44, 0.73],
    chestRadius: [0.21, 0.13],
    tail: {
      root: [0.26, 0.86],
      tip: [0.1, 0.87],
      halfWidth: 0.115,
      rootGuardStartU: 0.24,
      rootGuardEndU: 0.28,
      swayAmpX: 0.028,
      swayAmpY: -0.016,
      swayArcY: -0.006,
      liftAmpX: 0.006,
      liftAmpY: -0.034
    },
    pawPinStartV: 0.81,
    pawPinEndV: 0.87,
    pawMaskStartU: 0.26,
    pawMaskEndU: 0.3,
    tailPinStartV: 0.95,
    tailPinEndV: 0.99
  },
  peek: {
    id: 'peek',
    bbox: { u0: 0.05, v0: 0.13, u1: 0.95, v1: 1.0 },
    activeMask: [
      0x3fc, 0x7fc, 0x7fe, 0x7fe, 0x7fe, 0x7fe, 0x7fe, 0x7fe, 0xfff, 0xfff, 0xfff, 0xfff
    ],
    neckPivot: [0.5, 0.65],
    headCenter: [0.5, 0.45],
    headRx: 0.34,
    headRyUp: 0.38,
    headRyDown: 0.24,
    headInner: 0.88,
    headOuter: 1.24,
    earL: [0.3, 0.2],
    earR: [0.7, 0.2],
    earRadius: 0.145,
    earLFlick: [-0.03, 0.019],
    earRFlick: [0.03, 0.019],
    chestCenter: [0.5, 0.74],
    chestRadius: [0.28, 0.11],
    tail: null,
    pawPinStartV: 0.77,
    pawPinEndV: 0.86,
    pawMaskStartU: null,
    pawMaskEndU: null,
    tailPinStartV: 0.77,
    tailPinEndV: 0.86
  }
};

/** Tile-grid layout metadata (mirrors `ATLASES` in `clips.ts` without importing `.webp` assets). */
const ATLAS_TILE_GRID: Readonly<Record<AtlasId, { cols: number; frameCount: number; tileSize: number }>> = {
  walk: { cols: 4, frameCount: 8, tileSize: 256 },
  trot: { cols: 4, frameCount: 8, tileSize: 256 },
  stand_idle: { cols: 4, frameCount: 8, tileSize: 256 },
  blink_purr: { cols: 4, frameCount: 8, tileSize: 256 },
  stand_to_lie: { cols: 4, frameCount: 8, tileSize: 256 },
  sleep: { cols: 4, frameCount: 8, tileSize: 256 },
  stretch: { cols: 4, frameCount: 8, tileSize: 256 },
  groom: { cols: 4, frameCount: 8, tileSize: 256 },
  yawn: { cols: 4, frameCount: 8, tileSize: 256 },
  knead: { cols: 4, frameCount: 8, tileSize: 256 },
  scratch: { cols: 4, frameCount: 8, tileSize: 256 },
  eat: { cols: 4, frameCount: 8, tileSize: 256 },
  bat_paw: { cols: 4, frameCount: 8, tileSize: 256 },
  belly_roll: { cols: 4, frameCount: 8, tileSize: 256 },
  climb: { cols: 4, frameCount: 8, tileSize: 256 },
  pounce: { cols: 4, frameCount: 8, tileSize: 256 },
  dangle: { cols: 2, frameCount: 4, tileSize: 256 },
  peek: { cols: 2, frameCount: 4, tileSize: 256 },
  alert: { cols: 2, frameCount: 4, tileSize: 256 },
  pout: { cols: 2, frameCount: 4, tileSize: 256 }
};

function clamp01(v: number): number {
  return v <= 0 ? 0 : v >= 1 ? 1 : v;
}

function clamp(v: number, lo: number, hi: number): number {
  return v < lo ? lo : v > hi ? hi : v;
}

/** C^2 quintic smootherstep for crease-free organic fur deformation. */
function smootherstep(edge0: number, edge1: number, x: number): number {
  const t = clamp01((x - edge0) / (edge1 - edge0));
  return t * t * t * (t * (t * 6 - 15) + 10);
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = clamp01((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

export function isNeutralPartDeform(params: PartDeformParams | null | undefined): boolean {
  if (!params) return true;
  return (
    Math.abs(params.headTiltDeg) < 0.05 &&
    Math.abs(params.headDx) < 0.0004 &&
    Math.abs(params.headDy) < 0.0004 &&
    Math.abs(params.earLTwitch) < 0.008 &&
    Math.abs(params.earRTwitch) < 0.008 &&
    Math.abs(params.tailSway) < 0.008 &&
    Math.abs(params.tailLift) < 0.008 &&
    Math.abs(params.breathe) < 0.008
  );
}

export function rigIdForClip(clip: ClipId | string | null | undefined): PartRigId | null {
  if (clip === 'stand') return 'stand';
  if (clip === 'sit' || clip === 'pet_purr') return 'sit';
  if (clip === 'loaf') return 'loaf';
  if (clip === 'peek') return 'peek';
  return null;
}

export function addPartDeforms(a: PartDeformParams, b: PartDeformParams): PartDeformParams {
  return {
    headTiltDeg: clamp(a.headTiltDeg + b.headTiltDeg, -8.5, 8.5),
    headDx: clamp(a.headDx + b.headDx, -0.026, 0.026),
    headDy: clamp(a.headDy + b.headDy, -0.026, 0.026),
    earLTwitch: clamp(a.earLTwitch + b.earLTwitch, 0, 1),
    earRTwitch: clamp(a.earRTwitch + b.earRTwitch, 0, 1),
    tailSway: clamp(a.tailSway + b.tailSway, -1, 1),
    tailLift: clamp(a.tailLift + b.tailLift, -1, 1),
    breathe: clamp(a.breathe + b.breathe, -1, 1)
  };
}

/**
 * Compute smooth anatomical influence weights for normalized tile vertex `(u, v)`.
 * Every weight is multiplied by `floorPin`, guaranteeing zero paw/base displacement.
 */
export function evaluatePartWeights(rigId: PartRigId, u: number, v: number): PartWeights {
  const rig = PART_RIGS[rigId];

  // 1. Floor pin: exact 0 on paws/haunches/ledge-base; tail region on far left stays free on sit/loaf/stand
  const bodyFloorPin = 1 - smootherstep(rig.pawPinStartV, rig.pawPinEndV, v);
  let floorPin = bodyFloorPin;
  if (rig.pawMaskStartU !== null && rig.pawMaskEndU !== null) {
    const pawMask = smootherstep(rig.pawMaskStartU, rig.pawMaskEndU, u);
    const tailFloorPin = 1 - smootherstep(rig.tailPinStartV, rig.tailPinEndV, v);
    floorPin = (1 - pawMask) * tailFloorPin + pawMask * bodyFloorPin;
  }

  if (floorPin <= 1e-7) {
    return { floorPin: 0, wHead: 0, wEarL: 0, wEarR: 0, wTail: 0, wChest: 0 };
  }

  // 2. Head + ears solid plateau tapering smoothly across the neck into torso
  const hDx = (u - rig.headCenter[0]) / rig.headRx;
  const hRy = v < rig.headCenter[1] ? rig.headRyUp : rig.headRyDown;
  const hDy = (v - rig.headCenter[1]) / hRy;
  const dHead = Math.hypot(hDx, hDy);
  const headCore = 1 - smootherstep(rig.headInner, rig.headOuter, dHead);
  const wHead = headCore * floorPin;

  // 3. Independent ear tip local kernels (zero bleed into eyes or snout)
  const dEarL = Math.hypot((u - rig.earL[0]) / rig.earRadius, (v - rig.earL[1]) / rig.earRadius);
  const wEarL = (1 - smootherstep(0, 1, dEarL)) * floorPin;

  const dEarR = Math.hypot((u - rig.earR[0]) / rig.earRadius, (v - rig.earR[1]) / rig.earRadius);
  const wEarR = (1 - smootherstep(0, 1, dEarR)) * floorPin;

  // 4. Root-anchored tail wave weight (`s^1.6` so tail root never stretches or tears)
  let wTail = 0;
  if (rig.tail) {
    const t = rig.tail;
    const vx = t.tip[0] - t.root[0];
    const vy = t.tip[1] - t.root[1];
    const len = Math.hypot(vx, vy);
    if (len > 1e-5) {
      const tx = vx / len;
      const ty = vy / len;
      const du = u - t.root[0];
      const dv = v - t.root[1];
      const s = (du * tx + dv * ty) / len;
      if (s > 0) {
        const perp = Math.abs(du * -ty + dv * tx);
        const wTube = 1 - smootherstep(t.halfWidth * 0.45, t.halfWidth, perp);
        const rootGuard = 1 - smootherstep(t.rootGuardStartU, t.rootGuardEndU, u);
        const along = Math.pow(clamp01(s), 1.6);
        wTail = along * wTube * rootGuard * floorPin;
      }
    }
  }

  // 5. Localized chest/flank ribcage breathing (explicitly zero on head and paws!)
  const cDx = (u - rig.chestCenter[0]) / rig.chestRadius[0];
  const cDy = (v - rig.chestCenter[1]) / rig.chestRadius[1];
  const dChest = Math.hypot(cDx, cDy);
  const wChest = (1 - smootherstep(0, 1, dChest)) * (1 - headCore) * floorPin;

  return { floorPin, wHead, wEarL, wEarR, wTail, wChest };
}

/**
 * Pure deterministic vertex deformer in normalized [0..1] tile coordinates.
 */
export function deformVertex(
  rigId: PartRigId,
  u: number,
  v: number,
  params: PartDeformParams
): DeformedVertex {
  const rig = PART_RIGS[rigId];
  const w = evaluatePartWeights(rigId, u, v);
  if (w.floorPin <= 0) {
    return { u, v, dx: 0, dy: 0 };
  }

  let dx = 0;
  let dy = 0;

  // 1. Neck-pivoted head rotation + subtle shift (ONLY head & ears move!)
  if (w.wHead > 0) {
    const tiltRad = (clamp(params.headTiltDeg, -10, 10) * Math.PI) / 180;
    if (Math.abs(tiltRad) > 1e-6) {
      const a = tiltRad * w.wHead;
      const ca = Math.cos(a);
      const sa = Math.sin(a);
      const rx = u - rig.neckPivot[0];
      const ry = v - rig.neckPivot[1];
      dx += rx * ca - ry * sa - rx;
      dy += rx * sa + ry * ca - ry;
    }
    dx += clamp(params.headDx, -0.04, 0.04) * w.wHead;
    dy += clamp(params.headDy, -0.04, 0.04) * w.wHead;
  }

  // 2. Crisp independent ear flicks
  if (w.wEarL > 0 && Math.abs(params.earLTwitch) > 1e-5) {
    const k = clamp(params.earLTwitch, 0, 1) * w.wEarL;
    dx += rig.earLFlick[0] * k;
    dy += rig.earLFlick[1] * k;
  }
  if (w.wEarR > 0 && Math.abs(params.earRTwitch) > 1e-5) {
    const k = clamp(params.earRTwitch, 0, 1) * w.wEarR;
    dx += rig.earRFlick[0] * k;
    dy += rig.earRFlick[1] * k;
  }

  // 3. Wave-weighted tail swish & lift
  if (rig.tail && w.wTail > 0) {
    const sway = clamp(params.tailSway, -1, 1);
    const lift = clamp(params.tailLift, -1, 1);
    if (Math.abs(sway) > 1e-5) {
      dx += sway * rig.tail.swayAmpX * w.wTail;
      dy += (sway * rig.tail.swayAmpY + Math.abs(sway) * rig.tail.swayArcY) * w.wTail;
    }
    if (Math.abs(lift) > 1e-5) {
      dx += lift * rig.tail.liftAmpX * w.wTail;
      dy += lift * rig.tail.liftAmpY * w.wTail;
    }
  }

  // 4. Localized dorsal/flank breathing (head & paws never move!)
  if (w.wChest > 0 && Math.abs(params.breathe) > 1e-5) {
    const b = clamp(params.breathe, -1, 1);
    const relU = (u - rig.chestCenter[0]) / rig.chestRadius[0];
    const relV = (v - rig.chestCenter[1]) / rig.chestRadius[1];
    dx += relU * b * 0.011 * w.wChest;
    dy += (relV * 0.008 - 0.012) * b * w.wChest;
  }

  return {
    u: u + dx,
    v: v + dy,
    dx,
    dy
  };
}

// Pure offscreen 256x256 inverse-bilinear pixel warp buffers (ZERO Canvas2D `ctx.clip()` calls!)
const WARP_SIZE = 256;
const INV_WARP_SIZE = 1 / WARP_SIZE;
export const MAX_TILE_PIXEL_CACHE = 8; // 8 * 256*256*4 = 2.0 MB ceiling

const bufDispX = new Float32Array(VERTEX_COUNT);
const bufDispY = new Float32Array(VERTEX_COUNT);
const bufMoved = new Uint8Array(VERTEX_COUNT);
const colPxBounds = new Int32Array(VERTS_PER_SIDE);
const rowPxBounds = new Int32Array(VERTS_PER_SIDE);

interface TilePixelEntry {
  atlasId: AtlasId;
  img: HTMLImageElement;
  bytes: Uint8ClampedArray;
  u32: Uint32Array;
}

const tilePixelCache = new Map<string, TilePixelEntry>();

let extractCanvas: HTMLCanvasElement | null = null;
let extractCtx: CanvasRenderingContext2D | null = null;
let warpCanvas: HTMLCanvasElement | null = null;
let warpCtx: CanvasRenderingContext2D | null = null;
let warpOutImgData: ImageData | null = null;
let warpOutBytes: Uint8ClampedArray | null = null;
let warpOutU32: Uint32Array | null = null;

// Scratch scalar outputs for zero-allocation bilinear sampling
let tmpDispX = 0;
let tmpDispY = 0;
let tmpR = 0;
let tmpG = 0;
let tmpB = 0;
let tmpA = 0;

export function evictPartMeshTileCacheForAtlas(atlasId: AtlasId): void {
  const prefix = `${atlasId}:`;
  for (const key of Array.from(tilePixelCache.keys())) {
    if (key.startsWith(prefix)) {
      tilePixelCache.delete(key);
    }
  }
}

export function getPartMeshCacheBytes(): number {
  const tileBytes = tilePixelCache.size * WARP_SIZE * WARP_SIZE * 4;
  const outBytes = warpOutBytes ? warpOutBytes.byteLength : 0;
  return tileBytes + outBytes;
}

export function releasePartMeshScratch(): void {
  tilePixelCache.clear();
  if (extractCanvas) {
    extractCanvas.width = 0;
    extractCanvas.height = 0;
    extractCanvas = null;
    extractCtx = null;
  }
  if (warpCanvas) {
    warpCanvas.width = 0;
    warpCanvas.height = 0;
    warpCanvas = null;
    warpCtx = null;
  }
  warpOutImgData = null;
  warpOutBytes = null;
  warpOutU32 = null;
}

function getTileRect(atlasId: AtlasId, frameIndex: number): { sx: number; sy: number; size: number } {
  const def = ATLAS_TILE_GRID[atlasId];
  const safeIdx = ((frameIndex % def.frameCount) + def.frameCount) % def.frameCount;
  const col = safeIdx % def.cols;
  const row = Math.floor(safeIdx / def.cols);
  return {
    sx: col * def.tileSize,
    sy: row * def.tileSize,
    size: def.tileSize
  };
}

function ensureWarpBuffers(): boolean {
  if (typeof document === 'undefined') return false;
  if (!warpCanvas) {
    warpCanvas = document.createElement('canvas');
    warpCanvas.width = WARP_SIZE;
    warpCanvas.height = WARP_SIZE;
    warpCtx = warpCanvas.getContext('2d');
  }
  if (!warpCtx) return false;
  if (!warpOutImgData) {
    if (typeof warpCtx.createImageData !== 'function') return false;
    warpOutImgData = warpCtx.createImageData(WARP_SIZE, WARP_SIZE);
    warpOutBytes = warpOutImgData.data;
    warpOutU32 = new Uint32Array(
      warpOutBytes.buffer,
      warpOutBytes.byteOffset,
      WARP_SIZE * WARP_SIZE
    );
  }
  return Boolean(warpOutBytes && warpOutU32);
}

function getTilePixels(
  atlasId: AtlasId,
  img: HTMLImageElement,
  frameIndex: number
): TilePixelEntry | null {
  const def = ATLAS_TILE_GRID[atlasId];
  const safeIdx = ((frameIndex % def.frameCount) + def.frameCount) % def.frameCount;
  const key = `${atlasId}:${safeIdx}`;
  const existing = tilePixelCache.get(key);
  if (existing && existing.img === img) {
    // Refresh LRU recency
    tilePixelCache.delete(key);
    tilePixelCache.set(key, existing);
    return existing;
  }

  if (typeof document === 'undefined') return null;
  if (!extractCanvas) {
    extractCanvas = document.createElement('canvas');
    extractCanvas.width = WARP_SIZE;
    extractCanvas.height = WARP_SIZE;
    extractCtx = extractCanvas.getContext('2d', { willReadFrequently: true });
  }
  if (!extractCtx || typeof extractCtx.getImageData !== 'function') return null;

  const { sx, sy, size } = getTileRect(atlasId, safeIdx);
  extractCtx.clearRect(0, 0, WARP_SIZE, WARP_SIZE);
  extractCtx.globalAlpha = 1;
  extractCtx.imageSmoothingEnabled = size !== WARP_SIZE;
  extractCtx.drawImage(img, sx, sy, size, size, 0, 0, WARP_SIZE, WARP_SIZE);

  let data: Uint8ClampedArray;
  try {
    data = extractCtx.getImageData(0, 0, WARP_SIZE, WARP_SIZE).data;
  } catch {
    return null;
  }
  if (data.length < WARP_SIZE * WARP_SIZE * 4) return null;

  // Enforce strict LRU tile cache ceiling (<= 2.0 MB)
  if (tilePixelCache.has(key)) {
    tilePixelCache.delete(key);
  }
  while (tilePixelCache.size >= MAX_TILE_PIXEL_CACHE) {
    const oldest = tilePixelCache.keys().next().value;
    if (oldest === undefined) break;
    tilePixelCache.delete(oldest);
  }

  const entry: TilePixelEntry = {
    atlasId,
    img,
    bytes: data,
    u32: new Uint32Array(data.buffer, data.byteOffset, WARP_SIZE * WARP_SIZE)
  };
  tilePixelCache.set(key, entry);
  return entry;
}

function sampleGridDisp(
  u: number,
  v: number,
  wu0: number,
  wv0: number,
  invSpanU: number,
  invSpanV: number
): void {
  const gx = clamp((u - wu0) * invSpanU, 0, PART_MESH_GRID - 1e-6);
  const gy = clamp((v - wv0) * invSpanV, 0, PART_MESH_GRID - 1e-6);
  const c = gx | 0;
  const r = gy | 0;
  const fx = gx - c;
  const fy = gy - r;
  const i00 = r * VERTS_PER_SIDE + c;
  const i10 = i00 + 1;
  const i01 = i00 + VERTS_PER_SIDE;
  const i11 = i01 + 1;
  const w00 = (1 - fx) * (1 - fy);
  const w10 = fx * (1 - fy);
  const w01 = (1 - fx) * fy;
  const w11 = fx * fy;
  tmpDispX =
    bufDispX[i00] * w00 + bufDispX[i10] * w10 + bufDispX[i01] * w01 + bufDispX[i11] * w11;
  tmpDispY =
    bufDispY[i00] * w00 + bufDispY[i10] * w10 + bufDispY[i01] * w01 + bufDispY[i11] * w11;
}

/**
 * Alpha-weighted bilinear sample at normalized `(su, sv)` inside a 256x256 straight-alpha buffer.
 * Mathematically equivalent to premultiplied filtering: zero dark/white halo along fur boundaries.
 */
function sampleBilinearAlphaWeighted(src: Uint8ClampedArray, su: number, sv: number): boolean {
  const fx = su * WARP_SIZE - 0.5;
  const fy = sv * WARP_SIZE - 0.5;
  if (fx < -0.5 || fy < -0.5 || fx > WARP_SIZE - 0.5 || fy > WARP_SIZE - 0.5) {
    tmpA = 0;
    return false;
  }
  const x0 = fx < 0 ? 0 : fx >= WARP_SIZE - 1 ? WARP_SIZE - 1 : fx | 0;
  const y0 = fy < 0 ? 0 : fy >= WARP_SIZE - 1 ? WARP_SIZE - 1 : fy | 0;
  const x1 = x0 + 1 < WARP_SIZE ? x0 + 1 : x0;
  const y1 = y0 + 1 < WARP_SIZE ? y0 + 1 : y0;
  const tx = fx <= 0 ? 0 : fx >= WARP_SIZE - 1 ? 0 : fx - x0;
  const ty = fy <= 0 ? 0 : fy >= WARP_SIZE - 1 ? 0 : fy - y0;

  const row0 = y0 * WARP_SIZE;
  const row1 = y1 * WARP_SIZE;
  const o00 = (row0 + x0) << 2;
  const o10 = (row0 + x1) << 2;
  const o01 = (row1 + x0) << 2;
  const o11 = (row1 + x1) << 2;

  const a00 = src[o00 + 3];
  const a10 = src[o10 + 3];
  const a01 = src[o01 + 3];
  const a11 = src[o11 + 3];

  if ((a00 | a10 | a01 | a11) === 0) {
    tmpA = 0;
    return false;
  }

  const omx = 1 - tx;
  const omy = 1 - ty;
  const w00 = omx * omy;
  const w10 = tx * omy;
  const w01 = omx * ty;
  const w11 = tx * ty;

  if ((a00 & a10 & a01 & a11) === 255) {
    // Fast interior opaque fur path (no division needed)
    tmpR = src[o00] * w00 + src[o10] * w10 + src[o01] * w01 + src[o11] * w11;
    tmpG = src[o00 + 1] * w00 + src[o10 + 1] * w10 + src[o01 + 1] * w01 + src[o11 + 1] * w11;
    tmpB = src[o00 + 2] * w00 + src[o10 + 2] * w10 + src[o01 + 2] * w01 + src[o11 + 2] * w11;
    tmpA = 255;
    return true;
  }

  const a = w00 * a00 + w10 * a10 + w01 * a01 + w11 * a11;
  if (a < 0.5) {
    tmpA = 0;
    return false;
  }
  const wa00 = w00 * a00;
  const wa10 = w10 * a10;
  const wa01 = w01 * a01;
  const wa11 = w11 * a11;
  const invA = 1 / a;
  tmpR = (src[o00] * wa00 + src[o10] * wa10 + src[o01] * wa01 + src[o11] * wa11) * invA;
  tmpG = (src[o00 + 1] * wa00 + src[o10 + 1] * wa10 + src[o01 + 1] * wa01 + src[o11 + 1] * wa11) * invA;
  tmpB = (src[o00 + 2] * wa00 + src[o10 + 2] * wa10 + src[o01 + 2] * wa01 + src[o11 + 2] * wa11) * invA;
  tmpA = a;
  return true;
}

function buildDisplacementGrid(
  rigId: PartRigId,
  params: PartDeformParams
): { wu0: number; wv0: number; du: number; dv: number; invSpanU: number; invSpanV: number } {
  const rig = PART_RIGS[rigId];
  const wu0 = Math.max(0, rig.bbox.u0 - 0.045);
  const wv0 = Math.max(0, rig.bbox.v0 - 0.045);
  const wu1 = Math.min(1, rig.bbox.u1 + 0.045);
  const wv1 = Math.min(1, rig.bbox.v1 + 0.045);
  const spanU = wu1 - wu0;
  const spanV = wv1 - wv0;
  const du = spanU / PART_MESH_GRID;
  const dv = spanV / PART_MESH_GRID;

  let idx = 0;
  for (let row = 0; row <= PART_MESH_GRID; row += 1) {
    const v = wv0 + dv * row;
    rowPxBounds[row] = Math.max(0, Math.min(WARP_SIZE, Math.round(v * WARP_SIZE)));
    for (let col = 0; col <= PART_MESH_GRID; col += 1) {
      if (row === 0) {
        const u = wu0 + du * col;
        colPxBounds[col] = Math.max(0, Math.min(WARP_SIZE, Math.round(u * WARP_SIZE)));
      }
      const u = wu0 + du * col;
      const def = deformVertex(rigId, u, v, params);
      bufDispX[idx] = def.dx;
      bufDispY[idx] = def.dy;
      bufMoved[idx] = Math.abs(def.dx) > 1e-5 || Math.abs(def.dy) > 1e-5 ? 1 : 0;
      idx += 1;
    }
  }

  return {
    wu0,
    wv0,
    du,
    dv,
    invSpanU: PART_MESH_GRID / spanU,
    invSpanV: PART_MESH_GRID / spanV
  };
}

function warpSingleFrameToBuffer(
  src: TilePixelEntry,
  rigId: PartRigId,
  params: PartDeformParams,
  outBytes: Uint8ClampedArray,
  outU32: Uint32Array
): void {
  const { wu0, wv0, du, dv, invSpanU, invSpanV } = buildDisplacementGrid(rigId, params);
  const invDu = 1 / du;
  const invDv = 1 / dv;
  const srcBytes = src.bytes;
  const srcU32 = src.u32;

  outU32.fill(0);

  for (let row = 0; row < PART_MESH_GRID; row += 1) {
    const y0 = rowPxBounds[row];
    const y1 = rowPxBounds[row + 1];
    if (y1 <= y0) continue;
    const baseA = row * VERTS_PER_SIDE;
    const baseB = baseA + VERTS_PER_SIDE;
    const vCell0 = wv0 + dv * row;

    for (let col = 0; col < PART_MESH_GRID; col += 1) {
      const x0 = colPxBounds[col];
      const x1 = colPxBounds[col + 1];
      if (x1 <= x0) continue;

      const i00 = baseA + col;
      const i10 = i00 + 1;
      const i01 = baseB + col;
      const i11 = i01 + 1;

      if ((bufMoved[i00] | bufMoved[i10] | bufMoved[i01] | bufMoved[i11]) === 0) {
        // Zero-displacement cell (e.g. floor-pinned paws): bit-for-bit verbatim 32-bit memcpy!
        for (let py = y0; py < y1; py += 1) {
          const rowOff = py * WARP_SIZE;
          outU32.set(srcU32.subarray(rowOff + x0, rowOff + x1), rowOff + x0);
        }
        continue;
      }

      const uCell0 = wu0 + du * col;
      const dx00 = bufDispX[i00];
      const dx10 = bufDispX[i10];
      const dx01 = bufDispX[i01];
      const dx11 = bufDispX[i11];
      const dy00 = bufDispY[i00];
      const dy10 = bufDispY[i10];
      const dy01 = bufDispY[i01];
      const dy11 = bufDispY[i11];

      for (let py = y0; py < y1; py += 1) {
        const v = (py + 0.5) * INV_WARP_SIZE;
        const fy = clamp01((v - vCell0) * invDv);
        const omy = 1 - fy;
        const dxL = dx00 * omy + dx01 * fy;
        const dxR = dx10 * omy + dx11 * fy;
        const dyL = dy00 * omy + dy01 * fy;
        const dyR = dy10 * omy + dy11 * fy;
        const rowOff = py * WARP_SIZE;

        for (let px = x0; px < x1; px += 1) {
          const u = (px + 0.5) * INV_WARP_SIZE;
          const fx = clamp01((u - uCell0) * invDu);
          const dx0 = dxL + (dxR - dxL) * fx;
          const dy0 = dyL + (dyR - dyL) * fx;
          const dOff = rowOff + px;

          if (Math.abs(dx0) < 1e-6 && Math.abs(dy0) < 1e-6) {
            outU32[dOff] = srcU32[dOff];
            continue;
          }

          // 1-step fixed-point inverse refinement (< 0.06px residual on smooth anatomical rigs)
          sampleGridDisp(u - dx0, v - dy0, wu0, wv0, invSpanU, invSpanV);
          if (sampleBilinearAlphaWeighted(srcBytes, u - tmpDispX, v - tmpDispY)) {
            const bOff = dOff << 2;
            outBytes[bOff] = tmpR + 0.5;
            outBytes[bOff + 1] = tmpG + 0.5;
            outBytes[bOff + 2] = tmpB + 0.5;
            outBytes[bOff + 3] = tmpA + 0.5;
          }
        }
      }
    }
  }
}

function warpBlendedFramesToBuffer(
  srcA: TilePixelEntry,
  srcB: TilePixelEntry,
  alphaA: number,
  alphaB: number,
  rigId: PartRigId,
  params: PartDeformParams,
  outBytes: Uint8ClampedArray,
  outU32: Uint32Array
): void {
  const { wu0, wv0, du, dv, invSpanU, invSpanV } = buildDisplacementGrid(rigId, params);
  const invDu = 1 / du;
  const invDv = 1 / dv;
  const bytesA = srcA.bytes;
  const bytesB = srcB.bytes;
  const u32A = srcA.u32;

  outU32.fill(0);

  for (let row = 0; row < PART_MESH_GRID; row += 1) {
    const y0 = rowPxBounds[row];
    const y1 = rowPxBounds[row + 1];
    if (y1 <= y0) continue;
    const baseA = row * VERTS_PER_SIDE;
    const baseB = baseA + VERTS_PER_SIDE;
    const vCell0 = wv0 + dv * row;

    for (let col = 0; col < PART_MESH_GRID; col += 1) {
      const x0 = colPxBounds[col];
      const x1 = colPxBounds[col + 1];
      if (x1 <= x0) continue;

      const i00 = baseA + col;
      const i10 = i00 + 1;
      const i01 = baseB + col;
      const i11 = i01 + 1;
      const staticCell = (bufMoved[i00] | bufMoved[i10] | bufMoved[i01] | bufMoved[i11]) === 0;

      if (staticCell) {
        // Static floor-pinned cell: composite direct pixel-aligned A under B with 0 bilinear blur
        for (let py = y0; py < y1; py += 1) {
          const rowOff = py * WARP_SIZE;
          for (let px = x0; px < x1; px += 1) {
            const dOff = rowOff + px;
            const bOff = dOff << 2;
            const aB = (bytesB[bOff + 3] * alphaB) / 255;
            const aA = (bytesA[bOff + 3] * alphaA) / 255;
            if (aB <= 0.001 && aA <= 0.001) continue;
            if (aB <= 0.001 && alphaA >= 0.996) {
              outU32[dOff] = u32A[dOff];
              continue;
            }
            const invB = 1 - aB;
            const outA = aB + aA * invB;
            if (outA < 0.002) continue;
            const invOut = 1 / outA;
            const wA = aA * invB;
            outBytes[bOff] = (bytesB[bOff] * aB + bytesA[bOff] * wA) * invOut + 0.5;
            outBytes[bOff + 1] = (bytesB[bOff + 1] * aB + bytesA[bOff + 1] * wA) * invOut + 0.5;
            outBytes[bOff + 2] = (bytesB[bOff + 2] * aB + bytesA[bOff + 2] * wA) * invOut + 0.5;
            outBytes[bOff + 3] = outA * 255 + 0.5;
          }
        }
        continue;
      }

      const uCell0 = wu0 + du * col;
      const dx00 = bufDispX[i00];
      const dx10 = bufDispX[i10];
      const dx01 = bufDispX[i01];
      const dx11 = bufDispX[i11];
      const dy00 = bufDispY[i00];
      const dy10 = bufDispY[i10];
      const dy01 = bufDispY[i01];
      const dy11 = bufDispY[i11];

      for (let py = y0; py < y1; py += 1) {
        const v = (py + 0.5) * INV_WARP_SIZE;
        const fy = clamp01((v - vCell0) * invDv);
        const omy = 1 - fy;
        const dxL = dx00 * omy + dx01 * fy;
        const dxR = dx10 * omy + dx11 * fy;
        const dyL = dy00 * omy + dy01 * fy;
        const dyR = dy10 * omy + dy11 * fy;
        const rowOff = py * WARP_SIZE;

        for (let px = x0; px < x1; px += 1) {
          const u = (px + 0.5) * INV_WARP_SIZE;
          const fx = clamp01((u - uCell0) * invDu);
          const dx0 = dxL + (dxR - dxL) * fx;
          const dy0 = dyL + (dyR - dyL) * fx;
          const dOff = rowOff + px;
          const bOff = dOff << 2;

          let su = u;
          let sv = v;
          if (Math.abs(dx0) >= 1e-6 || Math.abs(dy0) >= 1e-6) {
            sampleGridDisp(u - dx0, v - dy0, wu0, wv0, invSpanU, invSpanV);
            su = u - tmpDispX;
            sv = v - tmpDispY;
          }

          let rA = 0;
          let gA = 0;
          let bA = 0;
          let aA = 0;
          if (alphaA > 0.004 && sampleBilinearAlphaWeighted(bytesA, su, sv)) {
            rA = tmpR;
            gA = tmpG;
            bA = tmpB;
            aA = (tmpA * alphaA) / 255;
          }

          let rB = 0;
          let gB = 0;
          let bB = 0;
          let aB = 0;
          if (alphaB > 0.004 && sampleBilinearAlphaWeighted(bytesB, su, sv)) {
            rB = tmpR;
            gB = tmpG;
            bB = tmpB;
            aB = (tmpA * alphaB) / 255;
          }

          if (aB <= 0.001 && aA <= 0.001) continue;
          const invB = 1 - aB;
          const outA = aB + aA * invB;
          if (outA < 0.002) continue;
          const invOut = 1 / outA;
          const wA = aA * invB;
          outBytes[bOff] = (rB * aB + rA * wA) * invOut + 0.5;
          outBytes[bOff + 1] = (gB * aB + gA * wA) * invOut + 0.5;
          outBytes[bOff + 2] = (bB * aB + bA * wA) * invOut + 0.5;
          outBytes[bOff + 3] = outA * 255 + 0.5;
        }
      }
    }
  }
}

/**
 * Draw a single Xiaoman frame with localized 2D anatomical soft-mesh deformation.
 * Fast-paths directly to a crisp single `drawImage` when `isNeutralPartDeform(params)` is true;
 * when deformed, runs the zero-clip offscreen pixel warp (0 `ctx.clip()`, 1 `drawImage`).
 */
export function drawPartDeformedFrame(
  target: HTMLCanvasElement,
  atlasId: AtlasId,
  img: HTMLImageElement,
  frameIndex: number,
  rigId: PartRigId,
  params: PartDeformParams
): boolean {
  const ctx = target.getContext('2d');
  if (!ctx) return false;
  const { width, height } = target;
  if (width <= 0 || height <= 0) return false;

  if (isNeutralPartDeform(params)) {
    const { sx, sy, size } = getTileRect(atlasId, frameIndex);
    ctx.clearRect(0, 0, width, height);
    ctx.globalAlpha = 1;
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(img, sx, sy, size, size, 0, 0, width, height);
    return true;
  }

  const src = getTilePixels(atlasId, img, frameIndex);
  if (!src || !ensureWarpBuffers() || !warpCtx || !warpCanvas || !warpOutImgData || !warpOutBytes || !warpOutU32) {
    // Graceful single-blit fallback if offscreen pixel readback is unavailable (NEVER clip-loop!)
    const { sx, sy, size } = getTileRect(atlasId, frameIndex);
    ctx.clearRect(0, 0, width, height);
    ctx.globalAlpha = 1;
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(img, sx, sy, size, size, 0, 0, width, height);
    return true;
  }

  warpSingleFrameToBuffer(src, rigId, params, warpOutBytes, warpOutU32);
  warpCtx.putImageData(warpOutImgData, 0, 0);

  ctx.clearRect(0, 0, width, height);
  ctx.globalAlpha = 1;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(warpCanvas, 0, 0, WARP_SIZE, WARP_SIZE, 0, 0, width, height);
  return true;
}

/**
 * Draw an opaque-overlap two-frame blend (`frameA -> frameB` at `t` in `[0, 1]`) with matching
 * localized anatomical soft-mesh deformation in a single zero-clip offscreen pixel pass.
 */
export function drawPartDeformedBlend(
  target: HTMLCanvasElement,
  atlasId: AtlasId,
  img: HTMLImageElement,
  frameA: number,
  frameB: number,
  t: number,
  rigId: PartRigId,
  params: PartDeformParams
): boolean {
  const p = clamp01(t);
  if (p <= 0.004 || frameA === frameB) {
    return drawPartDeformedFrame(target, atlasId, img, frameA, rigId, params);
  }
  if (p >= 0.996) {
    return drawPartDeformedFrame(target, atlasId, img, frameB, rigId, params);
  }

  const ctx = target.getContext('2d');
  if (!ctx) return false;
  const { width, height } = target;
  if (width <= 0 || height <= 0) return false;

  const alphaA = 1 - smoothstep(0.55, 1.0, p);
  const alphaB = smoothstep(0.0, 0.95, p);

  if (isNeutralPartDeform(params)) {
    const rectA = getTileRect(atlasId, frameA);
    const rectB = getTileRect(atlasId, frameB);
    ctx.clearRect(0, 0, width, height);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    if (alphaA > 0.004) {
      ctx.globalAlpha = alphaA;
      ctx.drawImage(img, rectA.sx, rectA.sy, rectA.size, rectA.size, 0, 0, width, height);
    }
    if (alphaB > 0.004) {
      ctx.globalAlpha = alphaB;
      ctx.drawImage(img, rectB.sx, rectB.sy, rectB.size, rectB.size, 0, 0, width, height);
    }
    ctx.globalAlpha = 1;
    return true;
  }

  const srcA = getTilePixels(atlasId, img, frameA);
  const srcB = getTilePixels(atlasId, img, frameB);
  if (
    !srcA ||
    !srcB ||
    !ensureWarpBuffers() ||
    !warpCtx ||
    !warpCanvas ||
    !warpOutImgData ||
    !warpOutBytes ||
    !warpOutU32
  ) {
    return drawPartDeformedFrame(target, atlasId, img, p < 0.5 ? frameA : frameB, rigId, params);
  }

  warpBlendedFramesToBuffer(
    srcA,
    srcB,
    alphaA,
    alphaB,
    rigId,
    params,
    warpOutBytes,
    warpOutU32
  );
  warpCtx.putImageData(warpOutImgData, 0, 0);

  ctx.clearRect(0, 0, width, height);
  ctx.globalAlpha = 1;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(warpCanvas, 0, 0, WARP_SIZE, WARP_SIZE, 0, 0, width, height);
  return true;
}
