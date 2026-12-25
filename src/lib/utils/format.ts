const WEEKDAY_CN = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'] as const;

export interface NoteDayGroup<T extends { createdAt: number }> {
  dayKey: string;
  primary: string;
  secondary: string;
  isToday: boolean;
  items: T[];
}

export type ArchiveTimeRangeKind = 'today' | 'week' | '7d' | '30d' | 'all';

export function toLocalDayKey(ms: number): string {
  const d = new Date(ms);
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  return `${yyyy}-${mm}-${dd}`;
}

export function startOfLocalDayOffsetMs(nowMs = Date.now(), dayOffset = 0): number {
  const d = new Date(nowMs);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + dayOffset, 0, 0, 0, 0).getTime();
}

export function startOfLocalDayMs(nowMs = Date.now()): number {
  return startOfLocalDayOffsetMs(nowMs, 0);
}

export function startOfLocalWeekMs(nowMs = Date.now()): number {
  const d = new Date(nowMs);
  // Monday as start of week (0 = Sunday -> offset 6)
  const dayOffset = (d.getDay() + 6) % 7;
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() - dayOffset, 0, 0, 0, 0).getTime();
}

export function resolveArchiveRangeMinMs(
  rangeKind: ArchiveTimeRangeKind,
  nowMs = Date.now()
): number | null {
  if (rangeKind === 'today') return startOfLocalDayOffsetMs(nowMs, 0);
  if (rangeKind === 'week') return startOfLocalWeekMs(nowMs);
  if (rangeKind === '7d') return startOfLocalDayOffsetMs(nowMs, -6);
  if (rangeKind === '30d') return startOfLocalDayOffsetMs(nowMs, -29);
  return null;
}

export function isSameLocalDay(aMs: number, bMs: number): boolean {
  const a = new Date(aMs);
  const b = new Date(bMs);
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

export function isCrossDayNote(createdAtMs: number, nowMs = Date.now()): boolean {
  if (!Number.isFinite(createdAtMs)) return false;
  return !isSameLocalDay(createdAtMs, nowMs);
}

export function formatTimeHHMM(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return '';
  const date = new Date(ms);
  const hh = String(date.getHours()).padStart(2, '0');
  const mm = String(date.getMinutes()).padStart(2, '0');
  return `${hh}:${mm}`;
}

export function formatRecordedAtLabel(createdAtMs: number, nowMs = Date.now()): string {
  if (!Number.isFinite(createdAtMs)) return '';
  const date = new Date(createdAtMs);
  const now = new Date(nowMs);
  const hhmm = formatTimeHHMM(createdAtMs);
  const todayStart = startOfLocalDayOffsetMs(nowMs, 0);
  const yesterdayStart = startOfLocalDayOffsetMs(nowMs, -1);
  if (createdAtMs >= yesterdayStart && createdAtMs < todayStart) {
    return `记于 昨天 ${hhmm}`;
  }
  const month = date.getMonth() + 1;
  const day = date.getDate();
  if (date.getFullYear() === now.getFullYear()) {
    return `记于 ${month}/${day} ${hhmm}`;
  }
  return `记于 ${date.getFullYear()}/${month}/${day} ${hhmm}`;
}

export function formatDayGroupTitle(
  dayKey: string,
  nowMs = Date.now()
): { primary: string; secondary: string; isToday: boolean } {
  const parts = dayKey.split('-').map(Number);
  const year = parts[0] || new Date(nowMs).getFullYear();
  const month = parts[1] || 1;
  const day = parts[2] || 1;
  const date = new Date(year, month - 1, day, 0, 0, 0, 0);
  const weekday = WEEKDAY_CN[date.getDay()] ?? '';
  const now = new Date(nowMs);
  const todayKey = toLocalDayKey(nowMs);
  const yesterdayKey = toLocalDayKey(startOfLocalDayOffsetMs(nowMs, -1));

  if (dayKey === todayKey) {
    return { primary: '今天', secondary: `${month}月${day}日 ${weekday}`, isToday: true };
  }
  if (dayKey === yesterdayKey) {
    return { primary: '昨天', secondary: `${month}月${day}日 ${weekday}`, isToday: false };
  }
  if (year === now.getFullYear()) {
    return { primary: `${month}月${day}日`, secondary: weekday, isToday: false };
  }
  return { primary: `${year}年${month}月${day}日`, secondary: weekday, isToday: false };
}

export function groupNotesByCreatedDay<T extends { createdAt: number }>(
  items: readonly T[],
  nowMs = Date.now()
): NoteDayGroup<T>[] {
  const map = new Map<string, T[]>();
  for (const item of items) {
    const key = toLocalDayKey(item.createdAt);
    const bucket = map.get(key);
    if (bucket) {
      bucket.push(item);
    } else {
      map.set(key, [item]);
    }
  }
  const sortedKeys = Array.from(map.keys()).sort((a, b) => (a < b ? 1 : a > b ? -1 : 0));
  return sortedKeys.map((dayKey) => {
    const title = formatDayGroupTitle(dayKey, nowMs);
    return {
      dayKey,
      primary: title.primary,
      secondary: title.secondary,
      isToday: title.isToday,
      items: map.get(dayKey) ?? []
    };
  });
}

export function formatShortDateTime(ms: number | null, nowMs = Date.now()): string {
  if (ms === null || !Number.isFinite(ms)) return '';
  const date = new Date(ms);
  const now = new Date(nowMs);
  const hh = String(date.getHours()).padStart(2, '0');
  const mm = String(date.getMinutes()).padStart(2, '0');
  const isToday =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate();

  if (isToday) {
    return `今天 ${hh}:${mm}`;
  }
  const month = date.getMonth() + 1;
  const day = date.getDate();
  return `${month}/${day} ${hh}:${mm}`;
}

export function toDatetimeLocalValue(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return '';
  const d = new Date(ms);
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  const hh = String(d.getHours()).padStart(2, '0');
  const min = String(d.getMinutes()).padStart(2, '0');
  return `${yyyy}-${mm}-${dd}T${hh}:${min}`;
}

export function fromDatetimeLocalValue(value: string): number | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(trimmed);
  if (match) {
    const year = Number(match[1]);
    const month = Number(match[2]);
    const day = Number(match[3]);
    const hour = Number(match[4]);
    const minute = Number(match[5]);
    const second = match[6] ? Number(match[6]) : 0;
    const date = new Date(year, month - 1, day, hour, minute, second, 0);
    if (
      date.getFullYear() === year &&
      date.getMonth() === month - 1 &&
      date.getDate() === day &&
      date.getHours() === hour &&
      date.getMinutes() === minute
    ) {
      return date.getTime();
    }
    return null;
  }
  const parsed = Date.parse(trimmed);
  return Number.isNaN(parsed) ? null : parsed;
}

export function shortDeviceId(deviceId: string): string {
  if (!deviceId) return 'local';
  if (deviceId.length <= 14) return deviceId;
  return `${deviceId.slice(0, 6)}…${deviceId.slice(-5)}`;
}
