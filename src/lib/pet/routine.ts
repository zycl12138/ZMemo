import type { PetBowlState } from '../ipc/types';
import type { PetSpecies } from './species';

export type MealSlot = 'breakfast' | 'lunch' | 'dinner';

export const MEAL_WAIT_DURATION_MS = 20 * 60 * 1000;
export const LATE_NIGHT_IDLE_SLEEP_MS = 95_000;
export const DEFAULT_IDLE_SLEEP_MS = 240_000;

export const MEAL_WINDOWS: Readonly<Record<MealSlot, readonly [number, number]>> = {
  breakfast: [7 * 60 + 45, 9 * 60],
  lunch: [11 * 60 + 45, 13 * 60],
  dinner: [17 * 60 + 45, 19 * 60]
};

export function normalizeBowlState(raw: string | null | undefined): PetBowlState {
  if (raw === 'waiting' || raw === 'eating') return raw;
  return 'none';
}

export function getActiveMealSlot(date: Date = new Date()): MealSlot | null {
  const mins = date.getHours() * 60 + date.getMinutes();
  for (const slot of ['breakfast', 'lunch', 'dinner'] as const) {
    const [start, end] = MEAL_WINDOWS[slot];
    if (mins >= start && mins < end) return slot;
  }
  return null;
}

export function isMorningStretchWindow(date: Date = new Date()): boolean {
  const h = date.getHours();
  return h >= 5 && h <= 11;
}

export function isLateNightRoutineWindow(date: Date = new Date()): boolean {
  const h = date.getHours();
  return h >= 23 || h < 5;
}

/** Resolve idle sleep delay so late-night drowsiness reuses existing sleep flow smoothly. */
export function resolveIdleSleepDelayMs(
  routineEnabled: boolean,
  date: Date = new Date()
): number {
  if (routineEnabled && isLateNightRoutineWindow(date)) {
    return LATE_NIGHT_IDLE_SLEEP_MS;
  }
  return DEFAULT_IDLE_SLEEP_MS;
}

/** Milliseconds until next routine boundary (capped to keep idle CPU at 0%). */
export function msUntilNextRoutineCheck(
  routineEnabled: boolean,
  date: Date = new Date()
): number {
  const DEFAULT_MS = 10 * 60 * 1000;
  const MIN_MS = 30_000;
  if (!routineEnabled) return DEFAULT_MS;

  const nowSecs = date.getHours() * 3600 + date.getMinutes() * 60 + date.getSeconds();
  let best: number | null = null;
  for (const slot of ['breakfast', 'lunch', 'dinner'] as const) {
    const [startMin] = MEAL_WINDOWS[slot];
    const targetSecs = startMin * 60;
    if (targetSecs > nowSecs) {
      const diff = targetSecs - nowSecs;
      best = best === null ? diff : Math.min(best, diff);
    }
  }
  if (best === null) return DEFAULT_MS;
  return Math.max(MIN_MS, Math.min(DEFAULT_MS, best * 1000));
}

export function resolveFeedAnimForSpecies(species: PetSpecies): 'eat' | 'pixel-charge' {
  return species === 'pixel' ? 'pixel-charge' : 'eat';
}

export interface BowlGeometry {
  width: number;
  height: number;
  /** Bottom offset (px) above container ground so bowl base aligns flush with species feet. */
  bottomOffset: number;
  /** Horizontal protrusion (px) beyond the pet sprite edge on the facing side. */
  protrudeX: number;
}

/**
 * Pure geometry calculator for PetBowl across all 4 species and all 5 size tiers.
 * Guarantees:
 * - Feet and bowl share the exact same ground line (no floating, no sinking).
 * - Never clips inside desktop stage (`stageSize = spriteWidth + 88`, 44px margin per side).
 * - Never squashes or shifts when the pet morphs poses (`stand` / `sit` / `lie` / `eat`).
 */
export function computeBowlGeometry(
  species: PetSpecies,
  spriteWidth: number,
  context: 'desktop' | 'drawer' | 'sticky'
): BowlGeometry {
  const safeW = Math.max(40, Math.min(200, spriteWidth));
  const spriteHeight = Math.round((safeW * 52) / 60);
  const desktopPadBottom = context === 'desktop' ? 1 : 0;

  // Bowl scales proportionally with pet size while staying compact enough to fit inside the 44px desktop side margin.
  let width: number;
  let height: number;
  let bottomOffset: number;
  let protrudeX: number;

  if (species === 'xiaoman') {
    // Photo cat has 1.3x overscan; paws rest near y=0 (bottom edge) and slightly inward from canvas edge.
    width = Math.round(Math.max(24, Math.min(44, safeW * 0.30)));
    height = Math.round(width * 0.62);
    bottomOffset = desktopPadBottom;
    // Tuck bowl cleanly beside Xiaoman's front paws so even at 180px xlarge, protrusion <= 30px (< 40px margin).
    protrudeX = Math.round(width * 0.54);
  } else if (species === 'pixel') {
    // Retro 8-bit charging dock sits flush on pixel shadow baseline (~5% above sprite box bottom).
    width = Math.round(Math.max(20, Math.min(38, safeW * 0.36)));
    height = Math.round(width * 0.68);
    bottomOffset = desktopPadBottom + Math.round(spriteHeight * 0.045);
    protrudeX = Math.round(width * 0.72);
  } else {
    // Cat & Puppy SVG pets share viewBox 0 0 60 52 with shadow at cy=48.5 (~5.8% above box bottom).
    width = Math.round(Math.max(20, Math.min(40, safeW * 0.34)));
    height = Math.round(width * 0.62);
    bottomOffset = desktopPadBottom + Math.round(spriteHeight * 0.055);
    protrudeX = Math.round(width * 0.70);
  }

  // Strictly guarantee zero clipping inside desktop window side margin (40px usable side clearance).
  if (context === 'desktop') {
    protrudeX = Math.min(34, protrudeX);
  }

  return { width, height, bottomOffset, protrudeX };
}
