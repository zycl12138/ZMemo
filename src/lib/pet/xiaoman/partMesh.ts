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
 * - Per-rig 12x12 active quad bitmasks skip empty transparent cells (~99-125 quads max).
 * - Undeformed cells draw as a single seam-free proportional `drawImage` (skipping affine clip).
 * - Deformed triangles expand clip path +0.55px outward from centroid (0 hairline WebView seams).
 * - Two-frame blends render each opaque deformed frame cleanly before compositing (0 alpha-seam grids).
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

// Reusable vertex buffers (zero per-frame allocations!)
const bufSrcX = new Float32Array(VERTEX_COUNT);
const bufSrcY = new Float32Array(VERTEX_COUNT);
const bufDstX = new Float32Array(VERTEX_COUNT);
const bufDstY = new Float32Array(VERTEX_COUNT);
const bufMoved = new Uint8Array(VERTEX_COUNT);

// Reusable scratch canvas for artifact-free two-frame opaque-overlap blends
let meshScratchCanvas: HTMLCanvasElement | null = null;

export function releasePartMeshScratch(): void {
  if (meshScratchCanvas) {
    meshScratchCanvas.width = 0;
    meshScratchCanvas.height = 0;
    meshScratchCanvas = null;
  }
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

function drawTexturedTriangle(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  tileSx: number,
  tileSy: number,
  tileSize: number,
  sx0: number,
  sy0: number,
  sx1: number,
  sy1: number,
  sx2: number,
  sy2: number,
  dx0: number,
  dy0: number,
  dx1: number,
  dy1: number,
  dx2: number,
  dy2: number
): void {
  const u1 = sx1 - sx0;
  const v1 = sy1 - sy0;
  const u2 = sx2 - sx0;
  const v2 = sy2 - sy0;
  const det = u1 * v2 - u2 * v1;
  if (Math.abs(det) < 1e-6) return;

  const x1 = dx1 - dx0;
  const y1 = dy1 - dy0;
  const x2 = dx2 - dx0;
  const y2 = dy2 - dy0;
  const invDet = 1 / det;

  const a = (x1 * v2 - x2 * v1) * invDet;
  const c = (u1 * x2 - u2 * x1) * invDet;
  const b = (y1 * v2 - y2 * v1) * invDet;
  const d = (u1 * y2 - u2 * y1) * invDet;
  const e = dx0 - a * sx0 - c * sy0;
  const f = dy0 - b * sx0 - d * sy0;

  // Exact outward edge-normal miter expansion (`edgeExpand = 0.85px` perpendicular on ALL 3 edges,
  // including the 45-degree hypotenuse!) so every shared interior edge overlaps by >= 1.7px and
  // CoreGraphics/WebKit/Skia anti-aliased `ctx.clip()` can NEVER produce diagonal hairline seams.
  const orient = (dx1 - dx0) * (dy2 - dy0) - (dy1 - dy0) * (dx2 - dx0);
  if (Math.abs(orient) < 1e-4) return;
  const sign = orient > 0 ? 1 : -1;

  // Outward unit normals for edges e01 (0->1), e12 (1->2), e20 (2->0)
  const e01x = dx1 - dx0;
  const e01y = dy1 - dy0;
  const l01 = Math.hypot(e01x, e01y) || 1;
  const n01x = (sign * e01y) / l01;
  const n01y = (-sign * e01x) / l01;

  const e12x = dx2 - dx1;
  const e12y = dy2 - dy1;
  const l12 = Math.hypot(e12x, e12y) || 1;
  const n12x = (sign * e12y) / l12;
  const n12y = (-sign * e12x) / l12;

  const e20x = dx0 - dx2;
  const e20y = dy0 - dy2;
  const l20 = Math.hypot(e20x, e20y) || 1;
  const n20x = (sign * e20y) / l20;
  const n20y = (-sign * e20x) / l20;

  const edgeExpand = 0.85;
  const m0 = edgeExpand / Math.max(0.28, 1 + n20x * n01x + n20y * n01y);
  const m1 = edgeExpand / Math.max(0.28, 1 + n01x * n12x + n01y * n12y);
  const m2 = edgeExpand / Math.max(0.28, 1 + n12x * n20x + n12y * n20y);

  const px0 = dx0 + (n20x + n01x) * m0;
  const py0 = dy0 + (n20y + n01y) * m0;
  const px1 = dx1 + (n01x + n12x) * m1;
  const py1 = dy1 + (n01y + n12y) * m1;
  const px2 = dx2 + (n12x + n20x) * m2;
  const py2 = dy2 + (n12y + n20y) * m2;

  // Clamp source sub-rect tightly inside the active tile so adjacent atlas frames can NEVER bleed in
  const minX = Math.max(tileSx, Math.floor(Math.min(sx0, sx1, sx2)) - 3);
  const minY = Math.max(tileSy, Math.floor(Math.min(sy0, sy1, sy2)) - 3);
  const maxX = Math.min(tileSx + tileSize, Math.ceil(Math.max(sx0, sx1, sx2)) + 3);
  const maxY = Math.min(tileSy + tileSize, Math.ceil(Math.max(sy0, sy1, sy2)) + 3);
  const sw = maxX - minX;
  const sh = maxY - minY;
  if (sw <= 0 || sh <= 0) return;

  ctx.save();
  ctx.beginPath();
  ctx.moveTo(px0, py0);
  ctx.lineTo(px1, py1);
  ctx.lineTo(px2, py2);
  ctx.closePath();
  ctx.clip();
  ctx.transform(a, b, c, d, e, f);
  ctx.drawImage(img, minX, minY, sw, sh, minX, minY, sw, sh);
  ctx.restore();
}

function renderMeshOntoContext(
  ctx: CanvasRenderingContext2D,
  dstW: number,
  dstH: number,
  atlasId: AtlasId,
  img: HTMLImageElement,
  frameIndex: number,
  rigId: PartRigId,
  params: PartDeformParams
): void {
  const rig = PART_RIGS[rigId];
  const { sx: tileSx, sy: tileSy, size: tileSize } = getTileRect(atlasId, frameIndex);
  const { u0, v0, u1, v1 } = rig.bbox;
  const du = (u1 - u0) / PART_MESH_GRID;
  const dv = (v1 - v0) / PART_MESH_GRID;

  // 1. Evaluate 13x13 grid vertices once
  let idx = 0;
  for (let row = 0; row <= PART_MESH_GRID; row += 1) {
    const v = v0 + dv * row;
    for (let col = 0; col <= PART_MESH_GRID; col += 1) {
      const u = u0 + du * col;
      const def = deformVertex(rigId, u, v, params);
      bufSrcX[idx] = tileSx + u * tileSize;
      bufSrcY[idx] = tileSy + v * tileSize;
      bufDstX[idx] = def.u * dstW;
      bufDstY[idx] = def.v * dstH;
      bufMoved[idx] = Math.abs(def.dx) > 1e-5 || Math.abs(def.dy) > 1e-5 ? 1 : 0;
      idx += 1;
    }
  }

  ctx.clearRect(0, 0, dstW, dstH);
  ctx.globalAlpha = 1;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';

  const padDst = 0.75;

  // 2a. Render all zero-displacement quads (e.g. floor-pinned paws) in ONE single clip+full-tile
  //     drawImage pass so static paws are bit-for-bit pixel-identical to the neutral fast-path!
  let hasStaticQuads = false;
  ctx.save();
  ctx.beginPath();
  for (let row = 0; row < PART_MESH_GRID; row += 1) {
    const rowMask = rig.activeMask[row] ?? 0xfff;
    const baseA = row * VERTS_PER_SIDE;
    const baseB = (row + 1) * VERTS_PER_SIDE;
    for (let col = 0; col < PART_MESH_GRID; col += 1) {
      if ((rowMask & (1 << col)) === 0) continue;
      const i00 = baseA + col;
      const i10 = i00 + 1;
      const i01 = baseB + col;
      const i11 = i01 + 1;
      if (
        bufMoved[i00] === 0 &&
        bufMoved[i10] === 0 &&
        bufMoved[i01] === 0 &&
        bufMoved[i11] === 0
      ) {
        const dx0 = Math.max(0, bufDstX[i00] - padDst);
        const dy0 = Math.max(0, bufDstY[i00] - padDst);
        const dx1 = Math.min(dstW, bufDstX[i11] + padDst);
        const dy1 = Math.min(dstH, bufDstY[i11] + padDst);
        ctx.rect(dx0, dy0, dx1 - dx0, dy1 - dy0);
        hasStaticQuads = true;
      }
    }
  }
  if (hasStaticQuads) {
    ctx.clip();
    ctx.drawImage(img, tileSx, tileSy, tileSize, tileSize, 0, 0, dstW, dstH);
  }
  ctx.restore();

  // 2b. Render deformed quads as affine triangles with exact outward edge-normal overlap
  for (let row = 0; row < PART_MESH_GRID; row += 1) {
    const rowMask = rig.activeMask[row] ?? 0xfff;
    const baseA = row * VERTS_PER_SIDE;
    const baseB = (row + 1) * VERTS_PER_SIDE;

    for (let col = 0; col < PART_MESH_GRID; col += 1) {
      if ((rowMask & (1 << col)) === 0) continue;

      const i00 = baseA + col;
      const i10 = i00 + 1;
      const i01 = baseB + col;
      const i11 = i01 + 1;

      if (
        bufMoved[i00] === 0 &&
        bufMoved[i10] === 0 &&
        bufMoved[i01] === 0 &&
        bufMoved[i11] === 0
      ) {
        continue;
      }

      // Split quad into 2 affine triangles (TL-TR-BR and TL-BR-BL)
      drawTexturedTriangle(
        ctx,
        img,
        tileSx,
        tileSy,
        tileSize,
        bufSrcX[i00],
        bufSrcY[i00],
        bufSrcX[i10],
        bufSrcY[i10],
        bufSrcX[i11],
        bufSrcY[i11],
        bufDstX[i00],
        bufDstY[i00],
        bufDstX[i10],
        bufDstY[i10],
        bufDstX[i11],
        bufDstY[i11]
      );
      drawTexturedTriangle(
        ctx,
        img,
        tileSx,
        tileSy,
        tileSize,
        bufSrcX[i00],
        bufSrcY[i00],
        bufSrcX[i11],
        bufSrcY[i11],
        bufSrcX[i01],
        bufSrcY[i01],
        bufDstX[i00],
        bufDstY[i00],
        bufDstX[i11],
        bufDstY[i11],
        bufDstX[i01],
        bufDstY[i01]
      );
    }
  }
}

/**
 * Draw a single Xiaoman frame with localized 2D anatomical soft-mesh deformation.
 * Fast-paths directly to a crisp single `drawImage` when `isNeutralPartDeform(params)` is true.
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

  renderMeshOntoContext(ctx, width, height, atlasId, img, frameIndex, rigId, params);
  return true;
}

function ensureScratchCanvas(width: number, height: number): HTMLCanvasElement | null {
  if (typeof document === 'undefined') return null;
  if (!meshScratchCanvas) {
    meshScratchCanvas = document.createElement('canvas');
  }
  if (meshScratchCanvas.width !== width || meshScratchCanvas.height !== height) {
    meshScratchCanvas.width = width;
    meshScratchCanvas.height = height;
  }
  return meshScratchCanvas;
}

/**
 * Draw an opaque-overlap two-frame blend (`frameA -> frameB` at `t` in `[0, 1]`) with matching
 * localized anatomical soft-mesh deformation (e.g. closing eyelids smoothly while leaning head
 * into hand during live petting).
 *
 * Each deformed frame is rendered at full `globalAlpha = 1.0` before compositing so the +0.55px
 * triangle overlap NEVER produces translucent grid lines!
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

  const scratch = ensureScratchCanvas(width, height);
  const scratchCtx = scratch?.getContext('2d');
  if (!scratch || !scratchCtx) {
    return drawPartDeformedFrame(target, atlasId, img, p < 0.5 ? frameA : frameB, rigId, params);
  }

  if (alphaA >= 0.996) {
    // Fast path for t <= 0.55: frameA is 100% opaque directly on target; only frameB uses scratch!
    renderMeshOntoContext(ctx, width, height, atlasId, img, frameA, rigId, params);
    if (alphaB > 0.004) {
      renderMeshOntoContext(scratchCtx, width, height, atlasId, img, frameB, rigId, params);
      ctx.globalAlpha = alphaB;
      ctx.drawImage(scratch, 0, 0, width, height);
      ctx.globalAlpha = 1;
    }
    return true;
  }

  ctx.clearRect(0, 0, width, height);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';

  if (alphaA > 0.004) {
    renderMeshOntoContext(scratchCtx, width, height, atlasId, img, frameA, rigId, params);
    ctx.globalAlpha = alphaA;
    ctx.drawImage(scratch, 0, 0, width, height);
  }
  if (alphaB > 0.004) {
    renderMeshOntoContext(scratchCtx, width, height, atlasId, img, frameB, rigId, params);
    ctx.globalAlpha = alphaB;
    ctx.drawImage(scratch, 0, 0, width, height);
  }
  ctx.globalAlpha = 1;
  return true;
}
