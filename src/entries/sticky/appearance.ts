import { setStickyRegions } from '../../lib/ipc';

type Appearance = { opacity: number; restoreOnHover: boolean };

function storageKey(id: string): string {
  return 'zmemo.sticky.appearance.' + id;
}

export function readAppearance(id: string): Appearance {
  const defaults = { opacity: 100, restoreOnHover: true };
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey(id)) ?? 'null');
    if (!saved) return defaults;
    return {
      opacity: Number.isFinite(saved.opacity) ? Math.min(100, Math.max(10, saved.opacity)) : 100,
      restoreOnHover: saved.restoreOnHover !== false
    };
  } catch {
    return defaults;
  }
}

export function saveAppearance(id: string, settings: Appearance): void {
  try {
    localStorage.setItem(storageKey(id), JSON.stringify(settings));
  } catch {
    // Restricted storage still permits changing this window for the current session.
  }
}

// Use layout geometry, never the alpha of individual text or background pixels.
// Empty space inside a card must remain clickable even at 10% opacity.
export function trackSurfaces(card: HTMLElement, compact: boolean): () => void {
  const root = card.parentElement!;
  const main = compact ? card.querySelector<HTMLElement>('.compose-input-row')! : card;
  let last = '';
  let frame = 0;
  const measure = () => {
    frame = 0;
    const surfaces = [main, ...Array.from(root.querySelectorAll<HTMLElement>(
      '.pet-compose-stage, .pet-compose-menu, .is-compose-bubble, .compose-skin-strip, .group-picker-menu'
    ))];
    const regions = surfaces.map((el) => {
      const { x, y, width, height } = el.getBoundingClientRect();
      const radius = parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0;
      return { x, y, width, height, radius };
    }).filter(r => r.width > 0 && r.height > 0);
    const key = JSON.stringify([devicePixelRatio, regions]);
    if (key === last || !regions.length) return;
    last = key;
    void setStickyRegions(regions).catch((error) => {
      last = '';
      console.warn('同步窗口点击范围失败', error);
    });
  };
  const schedule = () => {
    if (!frame) frame = requestAnimationFrame(measure);
  };
  const resize = new ResizeObserver(schedule);
  resize.observe(card);
  resize.observe(main);
  const pet = root.querySelector('.pet-compose-stage');
  const changes = new MutationObserver(schedule);
  if (pet) {
    resize.observe(pet);
    changes.observe(pet, { childList: true });
    pet.addEventListener('transitionend', schedule);
    pet.addEventListener('animationend', schedule);
  }
  window.addEventListener('resize', schedule);
  schedule();
  return () => {
    if (frame) cancelAnimationFrame(frame);
    resize.disconnect();
    changes.disconnect();
    pet?.removeEventListener('transitionend', schedule);
    pet?.removeEventListener('animationend', schedule);
    window.removeEventListener('resize', schedule);
  };
}
