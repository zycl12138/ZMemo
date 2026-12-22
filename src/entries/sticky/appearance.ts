import { setStickyRegions } from '../../lib/ipc';

export type StickyAppearance = {
  opacity: number;
  restoreOnHover: boolean;
  customOpacity?: boolean;
};

function storageKey(id: string): string {
  return 'zmemo.sticky.appearance.' + id;
}

export function hasSavedAppearance(stickyId: string): boolean {
  if (!stickyId || typeof window === 'undefined') return false;
  try {
    const raw = localStorage.getItem(storageKey(stickyId));
    if (raw === null) return false;
    const saved = JSON.parse(raw) as Partial<StickyAppearance> | null;
    if (!saved || typeof saved !== 'object') return false;
    if (typeof saved.customOpacity === 'boolean') {
      return saved.customOpacity;
    }
    return typeof saved.opacity === 'number' && Number.isFinite(saved.opacity);
  } catch {
    return false;
  }
}

export function readAppearance(id: string, defaultOpacity = 100): StickyAppearance {
  const fallbackOpacity = Number.isFinite(defaultOpacity)
    ? Math.min(100, Math.max(10, Math.round(defaultOpacity)))
    : 100;
  const defaults: StickyAppearance = {
    opacity: fallbackOpacity,
    restoreOnHover: true,
    customOpacity: false
  };
  if (!id) return defaults;
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey(id)) ?? 'null') as
      | Partial<StickyAppearance>
      | null;
    if (!saved || typeof saved !== 'object') return defaults;
    const hasCustom =
      typeof saved.customOpacity === 'boolean'
        ? saved.customOpacity
        : typeof saved.opacity === 'number' && Number.isFinite(saved.opacity);
    return {
      opacity:
        hasCustom && typeof saved.opacity === 'number' && Number.isFinite(saved.opacity)
          ? Math.min(100, Math.max(10, saved.opacity))
          : fallbackOpacity,
      restoreOnHover: saved.restoreOnHover !== false,
      customOpacity: hasCustom
    };
  } catch {
    return defaults;
  }
}

export function saveAppearance(id: string, settings: StickyAppearance): void {
  try {
    const payload: StickyAppearance = {
      opacity: settings.opacity,
      restoreOnHover: settings.restoreOnHover,
      customOpacity: Boolean(settings.customOpacity)
    };
    localStorage.setItem(storageKey(id), JSON.stringify(payload));
  } catch {
    // Restricted storage still permits changing this window for the current session.
  }
}

type RegionRect = { x: number; y: number; width: number; height: number; radius: number };

const REGION_EPSILON = 0.5;

function isDocumentSleeping(): boolean {
  return (
    typeof document !== 'undefined' &&
    (document.hidden || document.documentElement.getAttribute('data-sleeping') === 'true')
  );
}

function regionsEqual(
  prevDpr: number,
  prev: RegionRect[] | null,
  nextDpr: number,
  next: RegionRect[]
): boolean {
  if (!prev || prev.length !== next.length) return false;
  if (Math.abs(prevDpr - nextDpr) > 0.001) return false;
  for (let i = 0; i < next.length; i++) {
    const a = prev[i];
    const b = next[i];
    if (
      Math.abs(a.x - b.x) > REGION_EPSILON ||
      Math.abs(a.y - b.y) > REGION_EPSILON ||
      Math.abs(a.width - b.width) > REGION_EPSILON ||
      Math.abs(a.height - b.height) > REGION_EPSILON ||
      Math.abs(a.radius - b.radius) > REGION_EPSILON
    ) {
      return false;
    }
  }
  return true;
}

// Use layout geometry, never the alpha of individual text or background pixels.
// Empty space inside a card must remain clickable even at 10% opacity.
export function trackSurfaces(card: HTMLElement, compact: boolean): () => void {
  const root = card.parentElement!;
  const main = (compact ? card.querySelector<HTMLElement>('.compose-input-row') : null) ?? card;
  let lastRegions: RegionRect[] | null = null;
  let lastDpr = 0;
  let skippedWhileSleeping = false;
  let frame = 0;
  const measure = () => {
    frame = 0;
    if (lastRegions !== null && isDocumentSleeping()) {
      skippedWhileSleeping = true;
      return;
    }
    skippedWhileSleeping = false;
    const surfaces = [main, ...Array.from(root.querySelectorAll<HTMLElement>(
      '.pet-compose-stage, .pet-compose-menu, .is-compose-bubble, .is-compose-box, .compose-skin-strip, .group-picker-menu'
    ))];
    const regions: RegionRect[] = surfaces
      .map((el) => {
        const { x, y, width, height } = el.getBoundingClientRect();
        const radius = parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0;
        return { x, y, width, height, radius };
      })
      .filter((r) => r.width > 0 && r.height > 0);
    if (!regions.length) return;
    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    if (regionsEqual(lastDpr, lastRegions, dpr, regions)) return;
    lastDpr = dpr;
    lastRegions = regions;
    void setStickyRegions(regions).catch((error) => {
      lastRegions = null;
      console.warn('同步窗口点击范围失败', error);
    });
  };
  const schedule = () => {
    if (lastRegions !== null && isDocumentSleeping()) {
      skippedWhileSleeping = true;
      return;
    }
    if (!frame) frame = requestAnimationFrame(measure);
  };
  const flushOnWake = () => {
    if (skippedWhileSleeping && !isDocumentSleeping()) {
      skippedWhileSleeping = false;
      schedule();
    }
  };
  const resize = new ResizeObserver(schedule);
  resize.observe(card);
  if (main !== card) {
    resize.observe(main);
  }
  const pet = root.querySelector('.pet-compose-stage');
  const changes = new MutationObserver(schedule);
  if (pet) {
    resize.observe(pet);
    changes.observe(pet, { childList: true, subtree: true });
    pet.addEventListener('transitionend', schedule);
    pet.addEventListener('animationend', schedule);
  }
  // Observe html[data-sleeping] so deferred region updates flush right after Svelte
  // commits data-sleeping="false", avoiding races with synchronous focus/pointerenter.
  const sleepObserver = new MutationObserver(flushOnWake);
  sleepObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-sleeping']
  });
  window.addEventListener('resize', schedule);
  document.addEventListener('visibilitychange', flushOnWake);
  schedule();
  return () => {
    if (frame) cancelAnimationFrame(frame);
    resize.disconnect();
    changes.disconnect();
    sleepObserver.disconnect();
    pet?.removeEventListener('transitionend', schedule);
    pet?.removeEventListener('animationend', schedule);
    window.removeEventListener('resize', schedule);
    document.removeEventListener('visibilitychange', flushOnWake);
  };
}
