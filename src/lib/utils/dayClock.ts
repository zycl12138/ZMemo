export interface LocalDayWatcherOptions {
  onDayRollover: (nowMs: number, dayKey: string) => void;
  onWakeCalibrate?: (nowMs: number) => void;
  /**
   * Maximum sleep interval for the single bounded one-shot timer so unfocused visible windows
   * detect OS sleep/wake or clock jumps without high-frequency polling. Defaults to 60s.
   */
  maxSliceMs?: number;
  /**
   * Wall-clock drift beyond scheduled delay treated as an OS sleep/wake or system clock jump.
   */
  wakeDriftThresholdMs?: number;
  now?: () => number;
  setTimeoutFn?: (cb: () => void, ms: number) => ReturnType<typeof setTimeout>;
  clearTimeoutFn?: (id: ReturnType<typeof setTimeout>) => void;
  subscribeWakeEvents?: (onWake: () => void) => () => void;
}

export interface LocalDayWatcherHandle {
  recalibrate: (nowOverride?: number) => void;
  destroy: () => void;
}

function localDayKeyOf(ms: number): string {
  const d = new Date(ms);
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  return `${yyyy}-${mm}-${dd}`;
}

/**
 * Milliseconds from `nowMs` until the next local calendar midnight (handles 23h/25h DST days).
 */
export function msUntilNextLocalMidnight(nowMs = Date.now()): number {
  const d = new Date(nowMs);
  const nextMidnightMs = new Date(
    d.getFullYear(),
    d.getMonth(),
    d.getDate() + 1,
    0,
    0,
    0,
    0
  ).getTime();
  return Math.max(0, nextMidnightMs - nowMs);
}

/**
 * Compute the next one-shot timer delay: exact time to local midnight (+50ms cushion)
 * when within `maxSliceMs`, otherwise capped at `maxSliceMs` for low-overhead wake calibration.
 */
export function computeNextDayCheckDelayMs(nowMs = Date.now(), maxSliceMs = 60_000): number {
  const untilMidnight = Math.max(50, msUntilNextLocalMidnight(nowMs) + 50);
  return Math.min(Math.max(1_000, maxSliceMs), untilMidnight);
}

function defaultSubscribeWakeEvents(onWake: () => void): () => void {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return () => {};
  }
  const onVisibility = (): void => {
    if (!document.hidden) onWake();
  };
  const onFocus = (): void => {
    onWake();
  };
  const onPageShow = (): void => {
    onWake();
  };
  document.addEventListener('visibilitychange', onVisibility);
  window.addEventListener('focus', onFocus);
  window.addEventListener('pageshow', onPageShow);
  return () => {
    document.removeEventListener('visibilitychange', onVisibility);
    window.removeEventListener('focus', onFocus);
    window.removeEventListener('pageshow', onPageShow);
  };
}

/**
 * Watches for local calendar midnight rollovers and OS sleep/wake clock jumps using a single
 * bounded one-shot timer plus visibility/focus wake listeners (zero high-frequency polling).
 */
export function createLocalDayWatcher(options: LocalDayWatcherOptions): LocalDayWatcherHandle {
  const nowFn = options.now ?? (() => Date.now());
  const setTimer = options.setTimeoutFn ?? ((cb, ms) => setTimeout(cb, ms));
  const clearTimer = options.clearTimeoutFn ?? ((id) => clearTimeout(id));
  const maxSliceMs = options.maxSliceMs ?? 60_000;
  const wakeDriftThresholdMs = options.wakeDriftThresholdMs ?? 15_000;
  const subscribeWake = options.subscribeWakeEvents ?? defaultSubscribeWakeEvents;

  let destroyed = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let lastDayKey = localDayKeyOf(nowFn());
  let lastScheduledAt = nowFn();
  let lastScheduledDelay = 0;

  function clearScheduled(): void {
    if (timer !== null) {
      clearTimer(timer);
      timer = null;
    }
  }

  function scheduleNext(currentMs: number): void {
    clearScheduled();
    if (destroyed) return;
    const delay = computeNextDayCheckDelayMs(currentMs, maxSliceMs);
    lastScheduledAt = currentMs;
    lastScheduledDelay = delay;
    timer = setTimer(() => {
      timer = null;
      if (destroyed) return;
      const firedAt = nowFn();
      const elapsed = firedAt - lastScheduledAt;
      const drifted =
        elapsed < 0 || Math.abs(elapsed - lastScheduledDelay) > wakeDriftThresholdMs;
      evaluateAndReschedule(firedAt, drifted);
    }, delay);
  }

  function evaluateAndReschedule(currentMs: number, wakeDetected: boolean): void {
    if (destroyed) return;
    const currentDayKey = localDayKeyOf(currentMs);
    const rolledOver = currentDayKey !== lastDayKey;
    if (rolledOver) {
      lastDayKey = currentDayKey;
      options.onDayRollover(currentMs, currentDayKey);
    } else if (wakeDetected) {
      options.onWakeCalibrate?.(currentMs);
    }
    scheduleNext(currentMs);
  }

  const unsubWake = subscribeWake(() => {
    if (destroyed) return;
    evaluateAndReschedule(nowFn(), true);
  });

  scheduleNext(nowFn());

  return {
    recalibrate(nowOverride?: number): void {
      if (destroyed) return;
      evaluateAndReschedule(nowOverride ?? nowFn(), true);
    },
    destroy(): void {
      if (destroyed) return;
      destroyed = true;
      clearScheduled();
      unsubWake();
    }
  };
}
