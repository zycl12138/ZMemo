import { ATLASES, CORE_ATLASES, GROUND_Y, type AtlasId } from './clips';
import type { BridgeStyle } from './morph';
import {
  drawPartDeformedBlend as drawPartDeformedBlendCore,
  drawPartDeformedFrame as drawPartDeformedFrameCore,
  evictPartMeshTileCacheForAtlas,
  getPartMeshCacheBytes,
  isNeutralPartDeform,
  releasePartMeshScratch,
  type PartDeformParams,
  type PartRigId
} from './partMesh';

/**
 * Pure 2D `<canvas>` multi-frame sprite renderer & lazy LRU atlas cache.
 * - ZERO WebGL contexts, ZERO shaders, ZERO GPU context limits!
 * - Lazy-loads 256x256 RGBA WebP atlases on demand with a hard LRU cap (`MAX_CACHED_ATLASES = 5`,
 *   <= 10 MB decoded atlases + <= 2.25 MB pixel-warp cache = <= 12.25 MB < 20 MB redline).
 * - Opaque-overlap 2D optical bridge keeps the overlapping body 95%-100% solid opaque (zero ghosting).
 */

export const MAX_CACHED_ATLASES = 5;

type ExternalAtlasEvictor = () => void;
const externalAtlasEvictors = new Set<ExternalAtlasEvictor>();

/**
 * Register a cycle-free callback to release decoded images from external pet renderers
 * (such as local custom pet packs) whenever Xiaoman loads an atlas so total decoded
 * atlas memory across the app strictly stays <= 5 atlases (< 12 MB).
 */
export function registerExternalAtlasEvictor(evictor: ExternalAtlasEvictor): () => void {
  externalAtlasEvictors.add(evictor);
  return () => {
    externalAtlasEvictors.delete(evictor);
  };
}

function evictExternalAtlases(): void {
  for (const evictor of externalAtlasEvictors) {
    try {
      evictor();
    } catch {
      // Never allow an external evictor error to block Xiaoman rendering.
    }
  }
}

const atlasImages = new Map<AtlasId, HTMLImageElement>();
const atlasPending = new Map<AtlasId, Promise<HTMLImageElement>>();
const atlasLastUsed = new Map<AtlasId, number>();

function enforceAtlasCacheLimit(protectedId?: AtlasId): void {
  while (atlasImages.size > MAX_CACHED_ATLASES) {
    let oldestId: AtlasId | null = null;
    let oldestTs = Infinity;
    for (const id of atlasImages.keys()) {
      if (CORE_ATLASES.has(id) || id === protectedId) continue;
      const ts = atlasLastUsed.get(id) ?? 0;
      if (ts < oldestTs) {
        oldestTs = ts;
        oldestId = id;
      }
    }
    if (!oldestId) break;
    atlasImages.delete(oldestId);
    atlasLastUsed.delete(oldestId);
    evictPartMeshTileCacheForAtlas(oldestId);
  }
}

export function getCachedAtlas(id: AtlasId): HTMLImageElement | null {
  const img = atlasImages.get(id) ?? null;
  if (img) atlasLastUsed.set(id, Date.now());
  return img;
}

export function isAtlasLoaded(id: AtlasId): boolean {
  return atlasImages.has(id);
}

export async function loadAtlas(id: AtlasId): Promise<HTMLImageElement> {
  evictExternalAtlases();
  const cached = atlasImages.get(id);
  if (cached) {
    atlasLastUsed.set(id, Date.now());
    return cached;
  }
  let pending = atlasPending.get(id);
  if (!pending) {
    const def = ATLASES[id];
    pending = new Promise<HTMLImageElement>((resolve, reject) => {
      const img = new Image();
      img.decoding = 'async';
      img.onload = () => {
        const done = (): void => {
          atlasPending.delete(id);
          evictExternalAtlases();
          atlasImages.set(id, img);
          atlasLastUsed.set(id, Date.now());
          enforceAtlasCacheLimit(id);
          resolve(img);
        };
        if (typeof img.decode === 'function') {
          void img.decode().then(done, done);
        } else {
          done();
        }
      };
      img.onerror = () => {
        atlasPending.delete(id);
        reject(new Error(`cannot load xiaoman atlas: ${id}`));
      };
      img.src = def.src;
    });
    atlasPending.set(id, pending);
  }
  return pending;
}

export async function preloadAtlases(ids: readonly AtlasId[]): Promise<void> {
  const unique = Array.from(new Set(ids));
  await Promise.all(unique.map((id) => loadAtlas(id)));
}

/**
 * Evict decoded non-core atlases that are not currently active.
 * Always retains `stand_idle`, `sleep`, and every atlas in `keepIds`.
 */
export function evictUnusedAtlases(
  keepIds: ReadonlySet<AtlasId>,
  minIdleMs = 0
): number {
  const now = Date.now();
  let evicted = 0;
  for (const id of Array.from(atlasImages.keys())) {
    if (CORE_ATLASES.has(id) || keepIds.has(id)) continue;
    const lastUsed = atlasLastUsed.get(id) ?? 0;
    if (minIdleMs > 0 && now - lastUsed < minIdleMs) continue;
    atlasImages.delete(id);
    atlasLastUsed.delete(id);
    evictPartMeshTileCacheForAtlas(id);
    evicted += 1;
  }
  return evicted;
}

/**
 * Release ALL cached atlas references (called when the last XiaomanSprite unmounts).
 */
export function releaseAllAtlases(): void {
  atlasImages.clear();
  atlasPending.clear();
  atlasLastUsed.clear();
  releasePartMeshScratch();
}

export interface AtlasCacheStats {
  loadedCount: number;
  loadedAtlases: AtlasId[];
  pendingCount: number;
  /** Approximate decoded RGBA bitmap + warp tile pixel cache memory in MB (< 12.5 MB ceiling). */
  estimatedMemoryMb: number;
}

export function getAtlasCacheStats(): AtlasCacheStats {
  const loaded = Array.from(atlasImages.keys());
  let bytes = getPartMeshCacheBytes();
  for (const id of loaded) {
    const def = ATLASES[id];
    bytes += def.cols * def.tileSize * (def.rows * def.tileSize) * 4;
  }
  return {
    loadedCount: loaded.length,
    loadedAtlases: loaded,
    pendingCount: atlasPending.size,
    estimatedMemoryMb: Number((bytes / (1024 * 1024)).toFixed(2))
  };
}

export interface DrawTransform {
  scaleX?: number;
  scaleY?: number;
  rotateDeg?: number;
  dxPx?: number;
  dyPx?: number;
  /** Normalized vertical anchor (default `GROUND_Y = 0.955` so paws stay planted). */
  anchorY?: number;
}

function clamp01(v: number): number {
  return v <= 0 ? 0 : v >= 1 ? 1 : v;
}

export function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = clamp01((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

function tileRect(atlasId: AtlasId, frameIndex: number): { sx: number; sy: number; size: number } {
  const def = ATLASES[atlasId];
  const safeIdx = ((frameIndex % def.frameCount) + def.frameCount) % def.frameCount;
  const col = safeIdx % def.cols;
  const row = Math.floor(safeIdx / def.cols);
  return {
    sx: col * def.tileSize,
    sy: row * def.tileSize,
    size: def.tileSize
  };
}

function drawWithFootTransform(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  transform: DrawTransform | undefined,
  drawFn: () => void
): void {
  const sx = transform?.scaleX ?? 1;
  const sy = transform?.scaleY ?? 1;
  const rot = transform?.rotateDeg ?? 0;
  const dx = transform?.dxPx ?? 0;
  const dy = transform?.dyPx ?? 0;
  const hasTransform =
    Math.abs(sx - 1) > 1e-4 ||
    Math.abs(sy - 1) > 1e-4 ||
    Math.abs(rot) > 1e-3 ||
    Math.abs(dx) > 1e-3 ||
    Math.abs(dy) > 1e-3;

  if (!hasTransform) {
    drawFn();
    return;
  }

  const ax = w * 0.5;
  const ay = h * (transform?.anchorY ?? GROUND_Y);
  ctx.save();
  ctx.translate(ax + dx, ay + dy);
  if (Math.abs(rot) > 1e-3) {
    ctx.rotate((rot * Math.PI) / 180);
  }
  if (Math.abs(sx - 1) > 1e-4 || Math.abs(sy - 1) > 1e-4) {
    ctx.scale(sx, sy);
  }
  ctx.translate(-ax, -ay);
  drawFn();
  ctx.restore();
}

/**
 * Draw a single crisp 256x256 atlas frame onto `target` with high-quality 2D resampling.
 */
export function drawAtlasFrame(
  target: HTMLCanvasElement,
  atlasId: AtlasId,
  img: HTMLImageElement,
  frameIndex: number,
  transform?: DrawTransform
): boolean {
  const ctx = target.getContext('2d');
  if (!ctx) return false;
  const { width, height } = target;
  if (width <= 0 || height <= 0) return false;

  atlasLastUsed.set(atlasId, Date.now());
  const { sx, sy, size } = tileRect(atlasId, frameIndex);

  ctx.clearRect(0, 0, width, height);
  ctx.globalAlpha = 1;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';

  drawWithFootTransform(ctx, width, height, transform, () => {
    ctx.drawImage(img, sx, sy, size, size, 0, 0, width, height);
  });
  return true;
}

/**
 * Lightweight same-atlas opaque-overlap optical blend between `frameA` and `frameB` at `t` in `[0, 1]`.
 * Overlapping fur stays 95%-100% solid opaque (zero ghosting) and requires zero offscreen snapshot copy.
 */
export function drawFrameBlend(
  target: HTMLCanvasElement,
  atlasId: AtlasId,
  img: HTMLImageElement,
  frameA: number,
  frameB: number,
  t: number,
  transform?: DrawTransform
): boolean {
  const p = clamp01(t);
  if (p <= 0.004 || frameA === frameB) {
    return drawAtlasFrame(target, atlasId, img, frameA, transform);
  }
  if (p >= 0.996) {
    return drawAtlasFrame(target, atlasId, img, frameB, transform);
  }

  const ctx = target.getContext('2d');
  if (!ctx) return false;
  const { width, height } = target;
  if (width <= 0 || height <= 0) return false;

  atlasLastUsed.set(atlasId, Date.now());
  const alphaA = 1 - smoothstep(0.55, 1.0, p);
  const alphaB = smoothstep(0.0, 0.95, p);
  const rectA = tileRect(atlasId, frameA);
  const rectB = tileRect(atlasId, frameB);

  ctx.clearRect(0, 0, width, height);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';

  drawWithFootTransform(ctx, width, height, transform, () => {
    if (alphaA > 0.004) {
      ctx.globalAlpha = alphaA;
      ctx.drawImage(img, rectA.sx, rectA.sy, rectA.size, rectA.size, 0, 0, width, height);
    }
    if (alphaB > 0.004) {
      ctx.globalAlpha = alphaB;
      ctx.drawImage(img, rectB.sx, rectB.sy, rectB.size, rectB.size, 0, 0, width, height);
    }
  });

  ctx.globalAlpha = 1;
  return true;
}

/**
 * Zero-ghosting opaque-overlap 2D optical bridge between `snapA` (exact previous canvas snapshot)
 * and target tile `(atlasB, frameB)` at normalized progress `t` in `[0, 1]`.
 *
 * Math guarantee:
 *   alphaA = 1 - smoothstep(0.55, 1.0, t)
 *   alphaB = smoothstep(0.0, 0.95, t)
 * Overlapping cat body stays 95%-100% solid opaque across the entire bridge while unmatched
 * limbs/tails dissolve smoothly in ~90-150ms with matching foot-anchored cushion transforms.
 */
export function drawOpaqueBridge(
  target: HTMLCanvasElement,
  snapA: HTMLCanvasElement,
  imgB: HTMLImageElement,
  atlasB: AtlasId,
  frameB: number,
  t: number,
  style: BridgeStyle
): boolean {
  const ctx = target.getContext('2d');
  if (!ctx) return false;
  const { width, height } = target;
  if (width <= 0 || height <= 0 || snapA.width <= 0 || snapA.height <= 0) return false;

  atlasLastUsed.set(atlasB, Date.now());
  const p = clamp01(t);
  const alphaA = 1 - smoothstep(0.55, 1.0, p);
  const alphaB = smoothstep(0.0, 0.95, p);

  const scaleAmp = style === 'snappy' ? 0.015 : style === 'settle' ? 0.012 : 0.022;
  const dyPxMax = Math.min(2, height * (style === 'snappy' ? 0.006 : style === 'settle' ? 0.005 : 0.009));

  const exitK = smoothstep(0.0, 0.85, p);
  const entryRem = 1 - smoothstep(0.15, 1.0, p);

  const transformA: DrawTransform = {
    scaleX: 1 + scaleAmp * exitK,
    scaleY: 1 - scaleAmp * exitK,
    dyPx: dyPxMax * exitK,
    anchorY: GROUND_Y
  };
  const transformB: DrawTransform = {
    scaleX: 1 + scaleAmp * entryRem,
    scaleY: 1 - scaleAmp * entryRem,
    dyPx: dyPxMax * entryRem,
    anchorY: GROUND_Y
  };

  const { sx, sy, size } = tileRect(atlasB, frameB);

  ctx.clearRect(0, 0, width, height);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';

  if (alphaA > 0.004) {
    ctx.globalAlpha = alphaA;
    drawWithFootTransform(ctx, width, height, transformA, () => {
      ctx.drawImage(snapA, 0, 0, snapA.width, snapA.height, 0, 0, width, height);
    });
  }

  if (alphaB > 0.004) {
    ctx.globalAlpha = alphaB;
    drawWithFootTransform(ctx, width, height, transformB, () => {
      ctx.drawImage(imgB, sx, sy, size, size, 0, 0, width, height);
    });
  }

  ctx.globalAlpha = 1;
  return true;
}

/**
 * Draw a single frame with localized 2D anatomical soft-mesh deformation (`partMesh.ts`).
 * Fast-paths straight to `drawAtlasFrame` when params are neutral (0 mesh overhead).
 */
export function drawPartDeformedFrame(
  target: HTMLCanvasElement,
  atlasId: AtlasId,
  img: HTMLImageElement,
  frameIndex: number,
  rigId: PartRigId,
  params: PartDeformParams
): boolean {
  atlasLastUsed.set(atlasId, Date.now());
  if (isNeutralPartDeform(params)) {
    return drawAtlasFrame(target, atlasId, img, frameIndex);
  }
  return drawPartDeformedFrameCore(target, atlasId, img, frameIndex, rigId, params);
}

/**
 * Draw an opaque-overlap two-frame blend with synchronized 2D anatomical soft-mesh deformation.
 * Fast-paths straight to `drawFrameBlend` when params are neutral.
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
  atlasLastUsed.set(atlasId, Date.now());
  if (isNeutralPartDeform(params)) {
    return drawFrameBlend(target, atlasId, img, frameA, frameB, t);
  }
  return drawPartDeformedBlendCore(target, atlasId, img, frameA, frameB, t, rigId, params);
}
