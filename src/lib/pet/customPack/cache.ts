/**
 * Lazy LRU decoded-image cache for local custom pet packs.
 * - Hard LRU ceiling: `MAX_CUSTOM_PACK_IMAGES = 5` (<= 10 MB decoded RGBA bitmaps).
 * - Shares the global 5-atlas memory budget with Xiaoman via a cycle-free mutual eviction bridge:
 *   - Loading a custom pack image evicts all decoded Xiaoman atlases.
 *   - Loading a Xiaoman atlas evicts all decoded custom pack images.
 * - Zero top-level DOM/asset imports so Node regression tests can directly verify LRU eviction.
 */

export const MAX_CUSTOM_PACK_IMAGES = 5;

export interface CustomPackCacheEntryMeta {
  lastUsedMs: number;
  lastTouchSeq: number;
  estimatedBytes: number;
}

export interface CustomPackCacheStats {
  loadedCount: number;
  loadedUrls: string[];
  pendingCount: number;
  /** Approximate decoded RGBA bitmap memory in MB (<= 10 MB ceiling). */
  estimatedMemoryMb: number;
}

export type CustomPackImageLoader = (url: string) => Promise<HTMLImageElement>;

const cachedImages = new Map<string, HTMLImageElement>();
const pendingImages = new Map<string, Promise<HTMLImageElement>>();
const entryMeta = new Map<string, CustomPackCacheEntryMeta>();
let touchSeq = 0;

type ExternalEvictor = () => void;
let xiaomanEvictor: ExternalEvictor | null = null;

/**
 * Bind mutual eviction with `xiaoman/renderer.ts` without creating a circular module import.
 * Invoked once from `CustomPetSprite.svelte` module initialization.
 */
export function bindXiaomanAtlasEviction(evictXiaoman: ExternalEvictor): void {
  xiaomanEvictor = evictXiaoman;
}

function evictXiaomanCache(): void {
  if (!xiaomanEvictor) return;
  try {
    xiaomanEvictor();
  } catch {
    // Keep custom pack loading resilient even if an external evictor throws.
  }
}

function estimateImageBytes(img: HTMLImageElement): number {
  const w = Number(img.naturalWidth || img.width || 256);
  const h = Number(img.naturalHeight || img.height || 256);
  if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) {
    return 256 * 256 * 4;
  }
  return w * h * 4;
}

function touchUrl(url: string, img?: HTMLImageElement): void {
  touchSeq += 1;
  const prev = entryMeta.get(url);
  entryMeta.set(url, {
    lastUsedMs: Date.now(),
    lastTouchSeq: touchSeq,
    estimatedBytes: img ? estimateImageBytes(img) : (prev?.estimatedBytes ?? 256 * 256 * 4)
  });
}

function enforceCustomPackCacheLimit(protectedUrl?: string): void {
  while (cachedImages.size > MAX_CUSTOM_PACK_IMAGES) {
    let oldestUrl: string | null = null;
    let oldestSeq = Infinity;
    for (const url of cachedImages.keys()) {
      if (url === protectedUrl) continue;
      const seq = entryMeta.get(url)?.lastTouchSeq ?? 0;
      if (seq < oldestSeq) {
        oldestSeq = seq;
        oldestUrl = url;
      }
    }
    if (!oldestUrl) break;
    cachedImages.delete(oldestUrl);
    entryMeta.delete(oldestUrl);
  }
}

function defaultBrowserImageLoader(url: string): Promise<HTMLImageElement> {
  return new Promise<HTMLImageElement>((resolve, reject) => {
    if (typeof Image === 'undefined') {
      reject(new Error(`Image constructor unavailable for custom pack asset: ${url}`));
      return;
    }
    const img = new Image();
    img.decoding = 'async';
    img.onload = () => {
      const done = (): void => resolve(img);
      if (typeof img.decode === 'function') {
        void img.decode().then(done, done);
      } else {
        done();
      }
    };
    img.onerror = () => {
      reject(new Error(`cannot load custom pet pack asset: ${url}`));
    };
    img.src = url;
  });
}

export function getCachedCustomPackImage(url: string): HTMLImageElement | null {
  if (!url) return null;
  const img = cachedImages.get(url) ?? null;
  if (img) {
    touchUrl(url, img);
  }
  return img;
}

export async function loadCustomPackImage(
  url: string,
  loader: CustomPackImageLoader = defaultBrowserImageLoader
): Promise<HTMLImageElement> {
  if (!url) {
    throw new Error('empty custom pet pack asset URL');
  }

  // Enforce global 5-atlas budget across Xiaoman and custom packs before decoding.
  evictXiaomanCache();

  const cached = cachedImages.get(url);
  if (cached) {
    touchUrl(url, cached);
    return cached;
  }

  let pending = pendingImages.get(url);
  if (!pending) {
    pending = loader(url)
      .then((img) => {
        pendingImages.delete(url);
        evictXiaomanCache();
        cachedImages.set(url, img);
        touchUrl(url, img);
        enforceCustomPackCacheLimit(url);
        return img;
      })
      .catch((err) => {
        pendingImages.delete(url);
        throw err;
      });
    pendingImages.set(url, pending);
  }
  return pending;
}

/**
 * Evict decoded custom pack images that are not in `keepUrls` and have been idle for `minIdleMs`.
 */
export function evictUnusedCustomPackImages(
  keepUrls: ReadonlySet<string>,
  minIdleMs = 0
): number {
  const now = Date.now();
  let evicted = 0;
  for (const url of Array.from(cachedImages.keys())) {
    if (keepUrls.has(url)) continue;
    const lastUsed = entryMeta.get(url)?.lastUsedMs ?? 0;
    if (minIdleMs > 0 && now - lastUsed < minIdleMs) continue;
    cachedImages.delete(url);
    entryMeta.delete(url);
    evicted += 1;
  }
  return evicted;
}

/**
 * Release all cached custom pack images (called on last instance unmount or when Xiaoman activates).
 */
export function releaseAllCustomPackImages(): void {
  cachedImages.clear();
  pendingImages.clear();
  entryMeta.clear();
}

export function getCustomPackCacheStats(): CustomPackCacheStats {
  const loadedUrls = Array.from(cachedImages.keys());
  let bytes = 0;
  for (const url of loadedUrls) {
    bytes += entryMeta.get(url)?.estimatedBytes ?? 256 * 256 * 4;
  }
  return {
    loadedCount: loadedUrls.length,
    loadedUrls,
    pendingCount: pendingImages.size,
    estimatedMemoryMb: Number((bytes / (1024 * 1024)).toFixed(2))
  };
}
