import { CANVAS_ASP_H_W, CLIPS, GROUND_Y, type ClipId } from './clips';

/**
 * 17 anatomical keypoints shared across all Xiaoman photos (normalized 0..1 canvas coords, y down):
 *  0:nose, 1:eyeL, 2:eyeR, 3:earL, 4:earR,
 *  5:neck, 6:shoulder, 7:chest, 8:backMid, 9:rump,
 * 10:tailBase, 11:tailMid, 12:tailTip,
 * 13:pawFL, 14:pawFR, 15:pawHL, 16:pawHR
 */
export type Keypoint = [number, number];
export type KeypointSet = Keypoint[];

export const MESH_GRID_N = 22;
export const MESH_VERTS_COUNT = (MESH_GRID_N + 1) * (MESH_GRID_N + 1);
export const MESH_STRIDE_FLOATS = 6; // [posX, posY, uvAx, uvAy, uvBx, uvBy]

export const MESH_GRID_XY = new Float32Array(MESH_VERTS_COUNT * 2);
for (let iy = 0; iy <= MESH_GRID_N; iy++) {
  for (let ix = 0; ix <= MESH_GRID_N; ix++) {
    const i = (iy * (MESH_GRID_N + 1) + ix) * 2;
    MESH_GRID_XY[i] = ix / MESH_GRID_N;
    MESH_GRID_XY[i + 1] = iy / MESH_GRID_N;
  }
}

export const MESH_GRID_INDICES = new Uint16Array(MESH_GRID_N * MESH_GRID_N * 6);
{
  let o = 0;
  for (let iy = 0; iy < MESH_GRID_N; iy++) {
    for (let ix = 0; ix < MESH_GRID_N; ix++) {
      const a = iy * (MESH_GRID_N + 1) + ix;
      const b = a + 1;
      const c = a + (MESH_GRID_N + 1);
      const d = c + 1;
      MESH_GRID_INDICES[o++] = a;
      MESH_GRID_INDICES[o++] = b;
      MESH_GRID_INDICES[o++] = c;
      MESH_GRID_INDICES[o++] = b;
      MESH_GRID_INDICES[o++] = d;
      MESH_GRID_INDICES[o++] = c;
    }
  }
}

const BOUNDARY_ANCHORS: readonly (readonly [number, number])[] = [
  [0.0, 0.0],
  [0.5, 0.0],
  [1.0, 0.0],
  [0.0, 0.5],
  [1.0, 0.5],
  [0.0, 1.0],
  [0.5, 1.0],
  [1.0, 1.0]
];

const TAU = Math.PI * 2;
const RAD = Math.PI / 180;

const clamp = (v: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, v));
const ss = (a: number, b: number, x: number): number => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
export const easeInOutSine = (t: number): number => 0.5 - 0.5 * Math.cos(Math.PI * clamp(t, 0, 1));

/** Raw source-texture keypoints (before per-clip `liftY` normalization to GROUND_Y). */
const RAW_KEYPOINTS: Readonly<Record<Exclude<ClipId, 'trot'>, readonly (readonly [number, number])[]>> = {
  stand: [
    [0.68, 0.545], [0.635, 0.478], [0.73, 0.498], [0.595, 0.31], [0.785, 0.345],
    [0.65, 0.595], [0.5, 0.38], [0.65, 0.72], [0.365, 0.435], [0.295, 0.595],
    [0.315, 0.47], [0.24, 0.32], [0.205, 0.165],
    [0.61, 0.905], [0.53, 0.965], [0.315, 0.855], [0.365, 0.865]
  ],
  walk: [
    [0.945, 0.595], [0.905, 0.562], [0.922, 0.565], [0.872, 0.482], [0.902, 0.488],
    [0.84, 0.64], [0.715, 0.53], [0.84, 0.735], [0.48, 0.525], [0.285, 0.64],
    [0.28, 0.525], [0.215, 0.39], [0.175, 0.245],
    [0.61, 0.915], [0.785, 0.955], [0.34, 0.94], [0.375, 0.955]
  ],
  sit: [
    [0.665, 0.258], [0.604, 0.286], [0.645, 0.275], [0.505, 0.285], [0.59, 0.23],
    [0.63, 0.4], [0.51, 0.45], [0.73, 0.545], [0.445, 0.615], [0.425, 0.8],
    [0.385, 0.82], [0.27, 0.845], [0.165, 0.805],
    [0.805, 0.88], [0.7, 0.955], [0.485, 0.875], [0.535, 0.875]
  ],
  loaf: [
    [0.752, 0.72], [0.71, 0.68], [0.79, 0.678], [0.64, 0.585], [0.825, 0.56],
    [0.72, 0.795], [0.545, 0.605], [0.805, 0.855], [0.365, 0.555], [0.2, 0.725],
    [0.24, 0.84], [0.16, 0.88], [0.18, 0.94],
    [0.825, 0.915], [0.725, 0.925], [0.34, 0.925], [0.46, 0.955]
  ],
  sleep: [
    [0.82, 0.745], [0.79, 0.715], [0.855, 0.715], [0.745, 0.6], [0.865, 0.575],
    [0.705, 0.665], [0.625, 0.405], [0.66, 0.7], [0.455, 0.345], [0.265, 0.525],
    [0.245, 0.485], [0.165, 0.505], [0.105, 0.625],
    [0.56, 0.885], [0.685, 0.955], [0.185, 0.795], [0.265, 0.81]
  ],
  stretch: [
    [0.805, 0.655], [0.775, 0.618], [0.832, 0.618], [0.74, 0.535], [0.855, 0.515],
    [0.775, 0.715], [0.64, 0.555], [0.805, 0.785], [0.455, 0.605], [0.32, 0.715],
    [0.285, 0.735], [0.175, 0.755], [0.085, 0.73],
    [0.925, 0.845], [0.85, 0.885], [0.335, 0.955], [0.48, 0.935]
  ],
  lick: [
    [0.645, 0.285], [0.578, 0.3], [0.625, 0.285], [0.485, 0.315], [0.545, 0.245],
    [0.62, 0.415], [0.5, 0.46], [0.72, 0.535], [0.465, 0.635], [0.465, 0.825],
    [0.415, 0.865], [0.305, 0.91], [0.21, 0.885],
    [0.815, 0.455], [0.815, 0.605], [0.56, 0.895], [0.665, 0.88]
  ],
  climb: [
    [0.73, 0.09], [0.678, 0.118], [0.715, 0.105], [0.585, 0.135], [0.65, 0.065],
    [0.66, 0.23], [0.6, 0.3], [0.76, 0.36], [0.54, 0.54], [0.58, 0.72],
    [0.53, 0.74], [0.45, 0.87], [0.32, 0.94],
    [0.85, 0.1], [0.84, 0.24], [0.72, 0.77], [0.77, 0.67]
  ],
  dangle: [
    [0.505, 0.165], [0.478, 0.148], [0.534, 0.132], [0.445, 0.055], [0.565, 0.045],
    [0.51, 0.215], [0.44, 0.29], [0.55, 0.36], [0.44, 0.52], [0.48, 0.78],
    [0.45, 0.86], [0.54, 0.94], [0.69, 0.9],
    [0.49, 0.29], [0.65, 0.21], [0.34, 0.76], [0.59, 0.73]
  ],
  belly: [
    [0.78, 0.63], [0.755, 0.56], [0.805, 0.61], [0.825, 0.475], [0.87, 0.64],
    [0.7, 0.54], [0.66, 0.36], [0.58, 0.53], [0.42, 0.33], [0.24, 0.47],
    [0.22, 0.68], [0.27, 0.84], [0.39, 0.95],
    [0.65, 0.46], [0.54, 0.76], [0.16, 0.33], [0.28, 0.68]
  ],
  roll: [
    [0.765, 0.61], [0.742, 0.53], [0.788, 0.59], [0.805, 0.445], [0.865, 0.615],
    [0.685, 0.525], [0.655, 0.34], [0.575, 0.51], [0.41, 0.31], [0.22, 0.45],
    [0.175, 0.62], [0.23, 0.775], [0.345, 0.915],
    [0.635, 0.435], [0.62, 0.735], [0.145, 0.3], [0.255, 0.64]
  ],
  peek: [
    [0.445, 0.51], [0.385, 0.448], [0.513, 0.465], [0.335, 0.27], [0.58, 0.28],
    [0.46, 0.65], [0.34, 0.72], [0.5, 0.84], [0.3, 0.88], [0.28, 0.94],
    [0.25, 0.95], [0.22, 0.96], [0.2, 0.96],
    [0.4, 0.96], [0.56, 0.96], [0.3, 0.96], [0.62, 0.96]
  ]
};

/** Canonical canvas-space keypoints (shifted by each clip's `liftY` to match rendered pixels). */
export const CLIP_KEYPOINTS: Readonly<Record<ClipId, readonly Keypoint[]>> = (() => {
  const map = {} as Record<ClipId, Keypoint[]>;
  const ids = Object.keys(RAW_KEYPOINTS) as Exclude<ClipId, 'trot'>[];
  for (const id of ids) {
    const dy = CLIPS[id].liftY;
    const maxY = CLIPS[id].noBottomClip ? 0.98 : GROUND_Y;
    map[id] = RAW_KEYPOINTS[id].map(([x, y]) => [x, clamp(y + dy, 0.03, maxY)]);
  }
  map.trot = map.walk.map(([x, y]) => [x, y]);
  return map;
})();

export function cloneKeypoints(k: readonly Keypoint[]): KeypointSet {
  return k.map(([x, y]) => [x, y]);
}

const SNAPPY_SET = new Set<ClipId>(['dangle', 'climb', 'peek']);
const REST_SET = new Set<ClipId>(['stand', 'sit', 'loaf', 'sleep']);
const BIG_SET = new Set<ClipId>(['stretch', 'lick', 'roll', 'belly']);
const LOW_TAIL_SET = new Set<ClipId>(['sit', 'loaf', 'sleep', 'stretch', 'lick', 'roll', 'belly']);
const SUPINE_SET = new Set<ClipId>(['roll', 'belly']);

/**
 * Multi-hop waypoint routing so distant postures pass naturally through intermediate poses
 * (`stand <-> sit <-> loaf <-> sleep`), while urgent physical states (`dangle`, `climb`, `peek`)
 * ALWAYS take a direct snappy single hop so grabbing, landing, and wall-climbing feel instant.
 */
export function planClipRoute(from: ClipId, to: ClipId): ClipId[] {
  if (from === to) return [];
  if (SNAPPY_SET.has(from) || SNAPPY_SET.has(to)) return [to];
  if ((from === 'walk' && to === 'trot') || (from === 'trot' && to === 'walk')) return [to];
  if ((from === 'walk' || from === 'trot') && to !== 'stand') {
    return ['stand', ...planClipRoute('stand', to)];
  }
  if ((to === 'walk' || to === 'trot') && from !== 'stand') {
    return [...planClipRoute(from, 'stand'), to];
  }
  const table: Partial<Record<string, ClipId[]>> = {
    'stand->loaf': ['sit', 'loaf'],
    'loaf->stand': ['sit', 'stand'],
    'stand->sleep': ['sit', 'loaf', 'sleep'],
    'sleep->stand': ['loaf', 'sit', 'stand'],
    'sit->sleep': ['loaf', 'sleep'],
    'sleep->sit': ['loaf', 'sit'],
    'stand->lick': ['sit', 'lick'],
    'lick->stand': ['sit', 'stand'],
    'loaf->lick': ['sit', 'lick'],
    'lick->loaf': ['sit', 'loaf'],
    'sleep->lick': ['loaf', 'sit', 'lick'],
    'lick->sleep': ['sit', 'loaf', 'sleep'],
    'stand->roll': ['sit', 'loaf', 'roll'],
    'roll->stand': ['loaf', 'sit', 'stand'],
    'stand->belly': ['sit', 'loaf', 'belly'],
    'belly->stand': ['loaf', 'sit', 'stand'],
    'sit->roll': ['loaf', 'roll'],
    'roll->sit': ['loaf', 'sit'],
    'sit->belly': ['loaf', 'belly'],
    'belly->sit': ['loaf', 'sit'],
    'lick->roll': ['sit', 'loaf', 'roll'],
    'roll->lick': ['loaf', 'sit', 'lick'],
    'stretch->sit': ['stand', 'sit'],
    'sit->stretch': ['stand', 'stretch'],
    'stretch->lick': ['stand', 'sit', 'lick'],
    'lick->stretch': ['sit', 'stand', 'stretch'],
    'stretch->loaf': ['loaf'],
    'loaf->stretch': ['stretch'],
    'stretch->roll': ['loaf', 'roll'],
    'roll->stretch': ['loaf', 'stretch'],
    'stretch->sleep': ['loaf', 'sleep'],
    'sleep->stretch': ['loaf', 'stretch']
  };
  return table[`${from}->${to}`] ?? [to];
}

/**
 * Differentiated transition durations (ms):
 * - Pickup/land/climb/peek: snappy 160ms (responsive, never sluggish)
 * - Walk/trot start & stop: 300ms
 * - Click big actions (`stretch`, `lick`): 400ms single / 340ms multi-hop
 * - Rest pose swaps (`stand`, `sit`, `loaf`, `sleep`): 580ms single / 350ms multi-hop (~700ms total)
 * - Reduced motion: 140ms short clean crossfade
 */
export function hopDurationMs(
  from: ClipId | '_live_',
  to: ClipId,
  isMultiHop: boolean,
  reduced: boolean
): number {
  if (reduced) return 140;
  if ((from !== '_live_' && SNAPPY_SET.has(from)) || SNAPPY_SET.has(to)) return 165;
  if (from === 'walk' || from === 'trot' || to === 'walk' || to === 'trot') return 300;
  if ((from !== '_live_' && BIG_SET.has(from)) || BIG_SET.has(to)) return isMultiHop ? 340 : 400;
  if (from !== '_live_' && REST_SET.has(from) && REST_SET.has(to)) return isMultiHop ? 350 : 580;
  return 400;
}

/** Whether to use tight outer-only ghost suppression (<=2 frames on unmatched outer fringe). */
export function useTightOuterBlend(from: ClipId | '_live_', to: ClipId, reduced: boolean): boolean {
  if (reduced) return false;
  if (from !== '_live_' && (SNAPPY_SET.has(from) || SUPINE_SET.has(from))) return false;
  if (SNAPPY_SET.has(to) || SUPINE_SET.has(to)) return false;
  return true;
}

export function standDroopTargetDeg(otherPose: ClipId | '_live_'): number {
  if (otherPose === '_live_') return 0;
  return LOW_TAIL_SET.has(otherPose) ? -72 : 0;
}

/**
 * Slightly accelerate `stand` tail droop when leaving `stand` (and delay tail lift when entering `stand`)
 * so the upright tail aligns tightly with the low horizontal tail BEFORE the midpoint crossfade!
 */
export function standDroopFactor(p: number, isLeavingStand: boolean): number {
  return isLeavingStand ? ss(0.0, 0.74, p) : 1.0 - ss(0.26, 1.0, p);
}

/** Exact forward transform of `stand`'s tailMid(11) & tailTip(12) matching `POSE_FRAG` tailDroop. */
export function rotateStandTailKeypoints(kBase: readonly Keypoint[], droopDeg: number): KeypointSet {
  const out = cloneKeypoints(kBase);
  if (Math.abs(droopDeg) < 1e-3) return out;
  const droopRad = droopDeg * RAD;
  const tailRotor = CLIPS.stand.tail;
  if (!tailRotor) return out;
  const pivX = tailRotor.pivot[0];
  const pivY = tailRotor.pivot[1] + CLIPS.stand.liftY;
  const droopK = clamp(Math.abs(droopRad) / 1.35, 0, 1);
  const scaleR = 1.0 + (0.82 - 1.0) * droopK;
  const c = Math.cos(droopRad);
  const s = Math.sin(droopRad);
  for (const idx of [11, 12]) {
    const dx = (kBase[idx][0] - pivX) * scaleR;
    const dy = (kBase[idx][1] - pivY) * scaleR * CANVAS_ASP_H_W;
    const fx = c * dx - s * dy;
    const fy = s * dx + c * dy;
    out[idx] = [
      clamp(pivX + fx, 0.035, 0.965),
      clamp(pivY + fy / CANVAS_ASP_H_W, 0.035, GROUND_Y)
    ];
  }
  return out;
}

/** Adaptive TPS bending regularization: compact for upright morphs, softer for 180-deg flips / vertical grabs. */
export function pairTpsLambda(from: ClipId | '_live_', to: ClipId): number {
  if ((from !== '_live_' && SUPINE_SET.has(from)) || SUPINE_SET.has(to)) return 0.007;
  if ((from !== '_live_' && SNAPPY_SET.has(from)) || SNAPPY_SET.has(to)) return 0.0045;
  if ((from === 'sit' && to === 'loaf') || (from === 'loaf' && to === 'sit')) return 0.0022;
  if ((from === 'stand' && to === 'sit') || (from === 'sit' && to === 'stand')) return 0.0018;
  if ((from === 'loaf' && to === 'sleep') || (from === 'sleep' && to === 'loaf')) return 0.0014;
  return 0.0011;
}

/**
 * Interpolate 17 anatomical keypoints from kA -> kB at smooth progress p in [0, 1].
 * - Uses polar-arc interpolation for the tail chain (10->11->12) so tails swing behind the back cleanly.
 * - Accelerates tail tucking on `sit -> loaf` / `stand -> low-tail` so unmatched tails retract before midpoint!
 */
export function interpolateKeypoints(
  kA: readonly Keypoint[],
  kB: readonly Keypoint[],
  p: number,
  nameA: ClipId | '_live_',
  nameB: ClipId
): KeypointSet {
  const out: KeypointSet = new Array(kA.length);
  const arcSin = Math.sin(Math.PI * p);
  const snappy = (nameA !== '_live_' && SNAPPY_SET.has(nameA)) || SNAPPY_SET.has(nameB);
  const bigTurn =
    !snappy &&
    ((nameA === 'stand' && (nameB === 'walk' || nameB === 'trot' || nameB === 'sit')) ||
      (nameB === 'stand' && (nameA === 'walk' || nameA === 'trot' || nameA === 'sit')) ||
      (nameA === 'sit' && nameB === 'loaf') ||
      (nameA === 'loaf' && nameB === 'sit'));

  for (let i = 0; i < kA.length; i++) {
    let x = kA[i][0] + (kB[i][0] - kA[i][0]) * p;
    let y = kA[i][1] + (kB[i][1] - kA[i][1]) * p;
    if (!snappy && i >= 6 && i <= 9) y += 0.011 * arcSin;
    if (bigTurn && i <= 5) y += 0.02 * arcSin;
    if (!snappy && i >= 13 && i <= 16 && kA[i][1] > 0.86 && kB[i][1] > 0.86) {
      y = Math.min(GROUND_Y - 0.004, Math.max(kA[i][1], kB[i][1]) * 0.25 + y * 0.75);
    }
    const maxY = nameA === 'peek' || nameB === 'peek' ? 0.98 : GROUND_Y;
    out[i] = [clamp(x, 0.03, 0.97), clamp(y, 0.03, maxY)];
  }

  // Tail progress: synchronize with physical stand-tail droop when leaving/entering `stand`;
  // keep uniform `p` on `sit <-> loaf` so tail and rump move cohesively without mesh folding!
  let pTail = p;
  if (nameA === 'stand' && LOW_TAIL_SET.has(nameB)) {
    pTail = ss(0.0, 0.76, p);
  } else if (nameB === 'stand' && nameA !== '_live_' && LOW_TAIL_SET.has(nameA)) {
    pTail = ss(0.24, 1.0, p);
  }

  const interpPolarSeg = (
    baseA: Keypoint,
    ptA: Keypoint,
    baseB: Keypoint,
    ptB: Keypoint,
    baseCur: Keypoint
  ): Keypoint => {
    const dxA = ptA[0] - baseA[0];
    const dyA = ptA[1] - baseA[1];
    const dxB = ptB[0] - baseB[0];
    const dyB = ptB[1] - baseB[1];
    const rA = Math.hypot(dxA, dyA);
    const rB = Math.hypot(dxB, dyB);
    let aA = Math.atan2(dyA, dxA);
    let aB = Math.atan2(dyB, dxB);
    if (aA < 0) aA += TAU;
    if (aB < 0) aB += TAU;
    let da = aB - aA;
    if (da > Math.PI) da -= TAU;
    if (da < -Math.PI) da += TAU;
    const midA = (((aA + da * 0.5) % TAU) + TAU) % TAU;
    if (midA < 0.75 || midA > TAU - 0.75) {
      da = da > 0 ? da - TAU : da + TAU;
    }
    const r = rA + (rB - rA) * pTail;
    const a = aA + da * pTail;
    return [
      clamp(baseCur[0] + Math.cos(a) * r, 0.035, 0.965),
      clamp(baseCur[1] + Math.sin(a) * r, 0.035, GROUND_Y)
    ];
  };

  if (!snappy) {
    out[11] = interpPolarSeg(kA[10], kA[11], kB[10], kB[11], out[10]);
    out[12] = interpPolarSeg(kA[11], kA[12], kB[11], kB[12], out[11]);
  }
  return out;
}

const tpsU = (r2: number): number => (r2 > 1e-10 ? r2 * Math.log(r2) * 0.5 : 0.0);

// Reusable scratch buffers (zero per-frame allocations during morphs!)
const CTRL_N = 17 + BOUNDARY_ANCHORS.length; // 25
const MAT_M = CTRL_N + 3; // 28
const SCRATCH_SRC_X = new Float64Array(CTRL_N);
const SCRATCH_SRC_Y = new Float64Array(CTRL_N);
const SCRATCH_A = new Float64Array(MAT_M * MAT_M);
const SCRATCH_RHS = [
  new Float64Array(MAT_M),
  new Float64Array(MAT_M),
  new Float64Array(MAT_M),
  new Float64Array(MAT_M)
];

/** Fill interleaved identity mesh buffer `[posX, posY, posX, posY, posX, posY]` (for reduced motion). */
export function fillIdentityMeshBuffer(outBuf: Float32Array): Float32Array {
  for (let v = 0; v < MESH_VERTS_COUNT; v++) {
    const gx = MESH_GRID_XY[v * 2];
    const gy = MESH_GRID_XY[v * 2 + 1];
    const o = v * MESH_STRIDE_FLOATS;
    outBuf[o] = gx;
    outBuf[o + 1] = gy;
    outBuf[o + 2] = gx;
    outBuf[o + 3] = gy;
    outBuf[o + 4] = gx;
    outBuf[o + 5] = gy;
  }
  return outBuf;
}

/**
 * Solve regularized Thin-Plate Spline mapping `kCur -> (kA, kB)` and populate `outBuf` in-place.
 */
export function buildMorphMeshBuffer(
  outBuf: Float32Array,
  kCur: readonly Keypoint[],
  kA: readonly Keypoint[],
  kB: readonly Keypoint[],
  lambdaVal = 0.0012
): Float32Array {
  const N = kCur.length + BOUNDARY_ANCHORS.length;
  const M = N + 3;
  SCRATCH_A.fill(0);
  for (let c = 0; c < 4; c++) SCRATCH_RHS[c].fill(0);

  for (let i = 0; i < kCur.length; i++) {
    SCRATCH_SRC_X[i] = kCur[i][0];
    SCRATCH_SRC_Y[i] = kCur[i][1];
    SCRATCH_RHS[0][i] = kA[i][0];
    SCRATCH_RHS[1][i] = kA[i][1];
    SCRATCH_RHS[2][i] = kB[i][0];
    SCRATCH_RHS[3][i] = kB[i][1];
  }
  for (let j = 0; j < BOUNDARY_ANCHORS.length; j++) {
    const i = kCur.length + j;
    const [bx, by] = BOUNDARY_ANCHORS[j];
    SCRATCH_SRC_X[i] = bx;
    SCRATCH_SRC_Y[i] = by;
    SCRATCH_RHS[0][i] = bx;
    SCRATCH_RHS[1][i] = by;
    SCRATCH_RHS[2][i] = bx;
    SCRATCH_RHS[3][i] = by;
  }

  for (let i = 0; i < N; i++) {
    SCRATCH_A[i * M + i] = lambdaVal;
    for (let j = i + 1; j < N; j++) {
      const dx = SCRATCH_SRC_X[i] - SCRATCH_SRC_X[j];
      const dy = SCRATCH_SRC_Y[i] - SCRATCH_SRC_Y[j];
      const v = tpsU(dx * dx + dy * dy);
      SCRATCH_A[i * M + j] = v;
      SCRATCH_A[j * M + i] = v;
    }
    SCRATCH_A[i * M + N] = 1.0;
    SCRATCH_A[N * M + i] = 1.0;
    SCRATCH_A[i * M + N + 1] = SCRATCH_SRC_X[i];
    SCRATCH_A[(N + 1) * M + i] = SCRATCH_SRC_X[i];
    SCRATCH_A[i * M + N + 2] = SCRATCH_SRC_Y[i];
    SCRATCH_A[(N + 2) * M + i] = SCRATCH_SRC_Y[i];
  }

  // Gaussian elimination with partial pivoting
  for (let col = 0; col < M; col++) {
    let piv = col;
    let best = Math.abs(SCRATCH_A[col * M + col]);
    for (let r = col + 1; r < M; r++) {
      const val = Math.abs(SCRATCH_A[r * M + col]);
      if (val > best) {
        best = val;
        piv = r;
      }
    }
    if (piv !== col) {
      for (let k = col; k < M; k++) {
        const tmp = SCRATCH_A[col * M + k];
        SCRATCH_A[col * M + k] = SCRATCH_A[piv * M + k];
        SCRATCH_A[piv * M + k] = tmp;
      }
      for (let c = 0; c < 4; c++) {
        const tmp = SCRATCH_RHS[c][col];
        SCRATCH_RHS[c][col] = SCRATCH_RHS[c][piv];
        SCRATCH_RHS[c][piv] = tmp;
      }
    }
    const diag = SCRATCH_A[col * M + col];
    if (Math.abs(diag) < 1e-12) continue;
    for (let r = col + 1; r < M; r++) {
      const f = SCRATCH_A[r * M + col] / diag;
      if (Math.abs(f) < 1e-14) continue;
      for (let k = col + 1; k < M; k++) SCRATCH_A[r * M + k] -= f * SCRATCH_A[col * M + k];
      for (let c = 0; c < 4; c++) SCRATCH_RHS[c][r] -= f * SCRATCH_RHS[c][col];
    }
  }
  for (let r = M - 1; r >= 0; r--) {
    const diag = SCRATCH_A[r * M + r];
    if (Math.abs(diag) < 1e-12) continue;
    for (let c = 0; c < 4; c++) {
      let s = SCRATCH_RHS[c][r];
      for (let k = r + 1; k < M; k++) s -= SCRATCH_A[r * M + k] * SCRATCH_RHS[c][k];
      SCRATCH_RHS[c][r] = s / diag;
    }
  }

  const wAx = SCRATCH_RHS[0];
  const wAy = SCRATCH_RHS[1];
  const wBx = SCRATCH_RHS[2];
  const wBy = SCRATCH_RHS[3];
  for (let v = 0; v < MESH_VERTS_COUNT; v++) {
    const gx = MESH_GRID_XY[v * 2];
    const gy = MESH_GRID_XY[v * 2 + 1];
    let uAx = wAx[N] + wAx[N + 1] * gx + wAx[N + 2] * gy;
    let uAy = wAy[N] + wAy[N + 1] * gx + wAy[N + 2] * gy;
    let uBx = wBx[N] + wBx[N + 1] * gx + wBx[N + 2] * gy;
    let uBy = wBy[N] + wBy[N + 1] * gx + wBy[N + 2] * gy;
    for (let i = 0; i < N; i++) {
      const dx = gx - SCRATCH_SRC_X[i];
      const dy = gy - SCRATCH_SRC_Y[i];
      const u = tpsU(dx * dx + dy * dy);
      uAx += wAx[i] * u;
      uAy += wAy[i] * u;
      uBx += wBx[i] * u;
      uBy += wBy[i] * u;
    }
    const o = v * MESH_STRIDE_FLOATS;
    outBuf[o] = gx;
    outBuf[o + 1] = gy;
    outBuf[o + 2] = uAx;
    outBuf[o + 3] = uAy;
    outBuf[o + 4] = uBx;
    outBuf[o + 5] = uBy;
  }
  return outBuf;
}
