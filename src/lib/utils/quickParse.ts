import type { RemindRepeat } from '../ipc/types';

export interface QuickParseGroupRef {
  id: string;
  name: string;
  color: string;
}

export interface QuickParseResult {
  raw: string;
  title: string;
  groupId: string | null;
  groupName: string | null;
  groupColor: string | null;
  remindAt: number | null;
  remindRepeat: RemindRepeat | null;
  hasParsedMeta: boolean;
  remindLabel: string | null;
  repeatLabel: string | null;
}

export const REMIND_REPEAT_LABELS: Readonly<Record<RemindRepeat, string>> = {
  daily: '每天',
  weekdays: '工作日',
  weekly: '每周',
  monthly: '每月'
};

export function formatRemindRepeatLabel(repeat: RemindRepeat | null | undefined): string | null {
  if (!repeat) return null;
  return REMIND_REPEAT_LABELS[repeat] ?? null;
}

const WEEKDAY_CHAR_MAP: Readonly<Record<string, number>> = {
  一: 1,
  二: 2,
  三: 3,
  四: 4,
  五: 5,
  六: 6,
  日: 7,
  天: 7
};

function isoWeekday(d: Date): number {
  const day = d.getDay();
  return day === 0 ? 7 : day;
}

function pad2(n: number): string {
  return String(n).padStart(2, '0');
}

function formatPreviewRemindLabel(ms: number, nowMs: number): string {
  const target = new Date(ms);
  const now = new Date(nowMs);
  const hhmm = `${pad2(target.getHours())}:${pad2(target.getMinutes())}`;

  const startOfDay = (d: Date): number =>
    new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diffDays = Math.round((startOfDay(target) - startOfDay(now)) / 86_400_000);

  if (diffDays === 0) return `今天 ${hhmm}`;
  if (diffDays === 1) return `明天 ${hhmm}`;
  if (diffDays === 2) return `后天 ${hhmm}`;
  if (target.getFullYear() === now.getFullYear()) {
    return `${target.getMonth() + 1}月${target.getDate()}日 ${hhmm}`;
  }
  return `${target.getFullYear()}/${target.getMonth() + 1}/${target.getDate()} ${hhmm}`;
}

function parseClockTime(
  period: string | undefined,
  hourRaw: number,
  minuteRaw: number
): { hour: number; minute: number } | null {
  if (!Number.isInteger(hourRaw) || !Number.isInteger(minuteRaw)) return null;
  if (hourRaw < 0 || hourRaw > 23 || minuteRaw < 0 || minuteRaw > 59) return null;
  let hour = hourRaw;
  if (period) {
    if (
      (period === '下午' ||
        period === '午后' ||
        period === '晚上' ||
        period === '今晚' ||
        period === '明晚' ||
        period === '傍晚') &&
      hour >= 1 &&
      hour <= 11
    ) {
      hour += 12;
    } else if (period === '中午' && hour >= 1 && hour <= 5) {
      hour += 12;
    } else if ((period === '凌晨' || period === '半夜') && hour === 12) {
      hour = 0;
    }
  }
  if (hour > 23) return null;
  return { hour, minute: minuteRaw };
}

function extractClockFromSegment(
  seg: string,
  implicitPeriod?: string
): { hour: number; minute: number; rest: string } | null {
  // Match leading optional period + time expression:
  // "17:30", "9：30", "9点半", "下午3点20分", "8点"
  const re =
    /^\s*(早上|上午|清晨|中午|下午|午后|傍晚|晚上|凌晨)?\s*(\d{1,2})(?:[:：](\d{2})|点(?:(半)|(\d{1,2})分?)?)\s*/;
  const m = re.exec(seg);
  if (!m) return null;
  const period = m[1] || implicitPeriod;
  const hourNum = Number(m[2]);
  const minuteNum = m[3] ? Number(m[3]) : m[4] ? 30 : m[5] ? Number(m[5]) : 0;
  const parsed = parseClockTime(period, hourNum, minuteNum);
  if (!parsed) return null;
  return {
    hour: parsed.hour,
    minute: parsed.minute,
    rest: seg.slice(m[0].length)
  };
}

function makeLocalDateMs(
  year: number,
  month1: number,
  day: number,
  hour: number,
  minute: number
): number | null {
  const maxDay = new Date(year, month1, 0).getDate();
  if (month1 < 1 || month1 > 12 || day < 1 || day > maxDay) return null;
  return new Date(year, month1 - 1, day, hour, minute, 0, 0).getTime();
}

function resolveNextWeekdayDate(
  now: Date,
  targetIsoDay: number,
  weekMod: 'this' | 'next' | 'auto',
  hour: number,
  minute: number
): number {
  const curIso = isoWeekday(now);
  let delta = targetIsoDay - curIso;
  if (weekMod === 'next') {
    delta += 7;
  } else if (weekMod === 'auto') {
    if (delta < 0) {
      delta += 7;
    } else if (delta === 0) {
      const todayCandidate = new Date(
        now.getFullYear(),
        now.getMonth(),
        now.getDate(),
        hour,
        minute,
        0,
        0
      ).getTime();
      if (todayCandidate <= now.getTime()) {
        delta += 7;
      }
    }
  }
  const res = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() + delta,
    hour,
    minute,
    0,
    0
  );
  return res.getTime();
}

function resolveNextMonthlyMs(now: Date, dom: number, hour: number, minute: number): number | null {
  if (dom < 1 || dom > 31) return null;
  let y = now.getFullYear();
  let m = now.getMonth() + 1;
  for (let i = 0; i < 14; i += 1) {
    const maxDay = new Date(y, m, 0).getDate();
    const clamped = Math.min(dom, maxDay);
    const cand = new Date(y, m - 1, clamped, hour, minute, 0, 0).getTime();
    if (cand > now.getTime()) return cand;
    m += 1;
    if (m > 12) {
      m = 1;
      y += 1;
    }
  }
  return null;
}

function resolveNextDailyOrWeekdayMs(
  now: Date,
  repeat: 'daily' | 'weekdays',
  hour: number,
  minute: number
): number {
  for (let offset = 0; offset <= 7; offset += 1) {
    const d = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() + offset,
      hour,
      minute,
      0,
      0
    );
    if (d.getTime() <= now.getTime()) continue;
    if (repeat === 'weekdays' && isoWeekday(d) > 5) continue;
    return d.getTime();
  }
  return now.getTime() + 86_400_000;
}

const MIN_COUNTDOWN_MINUTES = 1;
const MAX_COUNTDOWN_MINUTES = 1440;

/**
 * Parse a spoken short countdown token into total minutes (1..1440, up to 24h).
 *
 * Supported forms:
 * - Phrases: `半小时`, `半个小时`, `一刻钟` (optional trailing `后`)
 * - Minutes: `<int>m`, `<int>min`, `<int>mins`, `<int>分钟` (optional `后`), `<int>分后`
 *   (Bare `分` without `后` is intentionally rejected to avoid score/grade false positives
 *   like `100分满分`, `5分好评`, `99分 试卷`.)
 * - Hours: `<num>h`, `<num>hr`, `<num>hrs`, `<num>小时`, `<num>个小时` (supports decimals like `1.5h`)
 */
function parseSpokenCountdownMinutes(rawToken: string): number | null {
  const token = rawToken.trim();
  if (!token) return null;

  if (/^半(?:个)?小时后?$/.test(token)) return 30;
  if (/^一刻钟后?$/.test(token)) return 15;

  // Bare `分` is allowed ONLY when immediately followed by `后` (e.g. `15分后`)
  const bareFenHou = /^(\d{1,4})\s*分后$/.exec(token);
  if (bareFenHou) {
    const mins = Number(bareFenHou[1]);
    return Number.isInteger(mins) && mins >= MIN_COUNTDOWN_MINUTES && mins <= MAX_COUNTDOWN_MINUTES
      ? mins
      : null;
  }

  const minMatch = /^(\d{1,4})(?:\s*(?:个)?分钟|(?:mins?|m))后?$/i.exec(token);
  if (minMatch) {
    const mins = Number(minMatch[1]);
    return Number.isInteger(mins) && mins >= MIN_COUNTDOWN_MINUTES && mins <= MAX_COUNTDOWN_MINUTES
      ? mins
      : null;
  }

  const hourMatch = /^(\d{1,2}(?:\.\d{1,2})?)(?:\s*(?:个)?小时|(?:hrs?|h))后?$/i.exec(token);
  if (hourMatch) {
    const hours = Number(hourMatch[1]);
    if (!Number.isFinite(hours) || hours <= 0) return null;
    const mins = Math.round(hours * 60);
    return mins >= MIN_COUNTDOWN_MINUTES && mins <= MAX_COUNTDOWN_MINUTES ? mins : null;
  }

  return null;
}

function extractLeadingSpokenCountdown(
  text: string
): { minutes: number; rest: string } | null {
  // 1. With explicit `后`: trailing whitespace is optional (e.g. `15分钟后 拿外卖`, `15分钟后拿外卖`, `15分后 拿外卖`)
  const withHouRe =
    /^(半(?:个)?小时后|一刻钟后|\d{1,4}(?:\s*(?:个)?分钟|\s*分|(?:mins?|m))后|\d{1,2}(?:\.\d{1,2})?(?:\s*(?:个)?小时|(?:hrs?|h))后)\s*/i;
  let m = withHouRe.exec(text);
  if (m) {
    const minutes = parseSpokenCountdownMinutes(m[1]);
    const rest = text.slice(m[0].length).trim();
    if (minutes !== null && rest) {
      return { minutes, rest };
    }
  }

  // 2. Without `后`: mandatory whitespace separator required and bare `分` disallowed
  //    (prevents `3分钟热度`, `半小时车程`, `99分 试卷`, `15mb 文件`)
  const withSpaceRe =
    /^(半(?:个)?小时|一刻钟|\d{1,4}(?:\s*(?:个)?分钟|(?:mins?|m))|\d{1,2}(?:\.\d{1,2})?(?:\s*(?:个)?小时|(?:hrs?|h)))\s+/i;
  m = withSpaceRe.exec(text);
  if (m) {
    const minutes = parseSpokenCountdownMinutes(m[1]);
    const rest = text.slice(m[0].length).trim();
    if (minutes !== null && rest) {
      return { minutes, rest };
    }
  }

  return null;
}

function extractTrailingSpokenCountdown(
  text: string
): { minutes: number; title: string } | null {
  // 1. Separated by whitespace (e.g. `拿外卖 15m`, `煮水 25分钟`, `开会 1小时后`, `跑步 1.5h`)
  const withSpaceRe =
    /^(.*\S)\s+(半(?:个)?小时后?|一刻钟后?|\d{1,4}(?:\s*(?:个)?分钟后?|\s*分后|(?:mins?|m)后?)|\d{1,2}(?:\.\d{1,2})?(?:\s*(?:个)?小时后?|(?:hrs?|h)后?))$/i;
  let m = withSpaceRe.exec(text);
  if (m) {
    const title = m[1].trim();
    const minutes = parseSpokenCountdownMinutes(m[2]);
    if (minutes !== null && title) {
      return { minutes, title };
    }
  }

  // 2. Compact trailing with explicit `后` right after non-ASCII-alphanumeric text (e.g. `开会1小时后`)
  const compactHouRe =
    /^(.*\S)(半(?:个)?小时后|一刻钟后|\d{1,4}(?:\s*(?:个)?分钟|\s*分|(?:mins?|m))后|\d{1,2}(?:\.\d{1,2})?(?:\s*(?:个)?小时|(?:hrs?|h))后)$/i;
  m = compactHouRe.exec(text);
  if (m) {
    const title = m[1].trim();
    const lastChar = title ? title[title.length - 1] : '';
    if (title && lastChar && !/[A-Za-z0-9._-]/.test(lastChar)) {
      const minutes = parseSpokenCountdownMinutes(m[2]);
      if (minutes !== null) {
        return { minutes, title };
      }
    }
  }

  return null;
}

/**
 * Parse natural Chinese quick-memo input into clean title + optional `#group` + `remindAt` + `remindRepeat`.
 * Strictly zero-dependency and conservative: only extracts clean leading/trailing tokens so ordinary
 * mid-sentence text is never accidentally stripped.
 */
export function parseQuickNoteInput(
  rawInput: string,
  groups: readonly QuickParseGroupRef[],
  nowMs: number = Date.now()
): QuickParseResult {
  const raw = rawInput.trim();
  const emptyResult: QuickParseResult = {
    raw,
    title: raw,
    groupId: null,
    groupName: null,
    groupColor: null,
    remindAt: null,
    remindRepeat: null,
    hasParsedMeta: false,
    remindLabel: null,
    repeatLabel: null
  };
  if (!raw) return emptyResult;

  let working = raw;
  let matchedGroup: QuickParseGroupRef | null = null;

  // 1. Extract `#group` tag (must match an existing group name case-insensitively)
  if (groups.length > 0) {
    const groupLookup = new Map<string, QuickParseGroupRef>();
    for (const g of groups) {
      groupLookup.set(g.name.trim().toLowerCase(), g);
    }
    working = working.replace(
      /(^|\s)#([\u4e00-\u9fa5A-Za-z0-9_-]{1,24})(?=\s|$)/g,
      (full, lead: string, name: string) => {
        if (matchedGroup) return full;
        const found = groupLookup.get(name.toLowerCase());
        if (!found) return full;
        matchedGroup = found;
        return lead ? ' ' : '';
      }
    );
    working = working.trim();
  }

  const now = new Date(nowMs);
  let remindAt: number | null = null;
  let remindRepeat: RemindRepeat | null = null;

  // 2. Try leading repeat prefix ("每天 ...", "工作日 ...", "每周五 ...", "每月1号 ...")
  const repeatDailyRe = /^(?:每天|每日)\s*/;
  const repeatWeekdayRe = /^(?:每个?工作日|工作日)\s*/;
  const repeatWeeklyRe = /^(?:每周|每星期)([一二三四五六日天])\s*/;
  const repeatMonthlyRe = /^每月(\d{1,2})[号日]\s*/;

  let m: RegExpExecArray | null;
  if ((m = repeatDailyRe.exec(working))) {
    const after = working.slice(m[0].length);
    const clk = extractClockFromSegment(after);
    const h = clk ? clk.hour : 9;
    const min = clk ? clk.minute : 0;
    const nextTitle = (clk ? clk.rest : after).trim();
    if (nextTitle) {
      remindRepeat = 'daily';
      remindAt = resolveNextDailyOrWeekdayMs(now, 'daily', h, min);
      working = nextTitle;
    }
  } else if ((m = repeatWeekdayRe.exec(working))) {
    const after = working.slice(m[0].length);
    const clk = extractClockFromSegment(after);
    const h = clk ? clk.hour : 9;
    const min = clk ? clk.minute : 0;
    const nextTitle = (clk ? clk.rest : after).trim();
    if (nextTitle) {
      remindRepeat = 'weekdays';
      remindAt = resolveNextDailyOrWeekdayMs(now, 'weekdays', h, min);
      working = nextTitle;
    }
  } else if ((m = repeatWeeklyRe.exec(working))) {
    const isoDay = WEEKDAY_CHAR_MAP[m[1]];
    if (isoDay) {
      const after = working.slice(m[0].length);
      const clk = extractClockFromSegment(after);
      const h = clk ? clk.hour : 9;
      const min = clk ? clk.minute : 0;
      const nextTitle = (clk ? clk.rest : after).trim();
      if (nextTitle) {
        remindRepeat = 'weekly';
        remindAt = resolveNextWeekdayDate(now, isoDay, 'auto', h, min);
        working = nextTitle;
      }
    }
  } else if ((m = repeatMonthlyRe.exec(working))) {
    const dom = Number(m[1]);
    const after = working.slice(m[0].length);
    const clk = extractClockFromSegment(after);
    const h = clk ? clk.hour : 9;
    const min = clk ? clk.minute : 0;
    const nextTitle = (clk ? clk.rest : after).trim();
    const cand = resolveNextMonthlyMs(now, dom, h, min);
    if (nextTitle && cand !== null) {
      remindRepeat = 'monthly';
      remindAt = cand;
      working = nextTitle;
    }
  }

  // 3. If no repeat prefix matched, try leading one-shot relative or date/time prefix
  if (remindAt === null) {
    // 3a. Leading spoken short countdown (1..1440 min) or multi-day offset ("3天后 ...")
    const countdown = extractLeadingSpokenCountdown(working);
    const relDaysRe = /^(\d{1,3})\s*天后\s*/;

    if (countdown) {
      remindAt = Math.ceil((nowMs + countdown.minutes * 60_000) / 60_000) * 60_000;
      working = countdown.rest;
    } else if ((m = relDaysRe.exec(working))) {
      const days = Number(m[1]);
      const nextTitle = working.slice(m[0].length).trim();
      if (nextTitle && days > 0 && days <= 366) {
        remindAt = Math.ceil((nowMs + days * 86_400_000) / 60_000) * 60_000;
        working = nextTitle;
      }
    }
  }

  // 3b. Leading day word: 今天 / 今日 / 今晚 / 今早 / 明天 / 明日 / 明早 / 明晚 / 后天 / 大后天
  if (remindAt === null) {
    const dayWordRe = /^(今天|今日|今晚|今早|明天|明日|明早|明晚|后天|大后天)\s*/;
    if ((m = dayWordRe.exec(working))) {
      const word = m[1];
      const offsetDays =
        word === '大后天'
          ? 3
          : word === '后天'
            ? 2
            : word.startsWith('明')
              ? 1
              : 0;
      const implicitPeriod =
        word === '今晚' || word === '明晚'
          ? word
          : word === '今早' || word === '明早'
            ? '早上'
            : undefined;
      const after = working.slice(m[0].length);
      const clk = extractClockFromSegment(after, implicitPeriod);
      const defaultH =
        word === '今晚' || word === '明晚' ? 20 : word === '今早' || word === '明早' ? 8 : 9;
      const defaultMin = word === '今早' || word === '明早' ? 30 : 0;
      const h = clk ? clk.hour : defaultH;
      const min = clk ? clk.minute : defaultMin;
      const nextTitle = (clk ? clk.rest : after).trim();
      if (nextTitle) {
        const cand = new Date(
          now.getFullYear(),
          now.getMonth(),
          now.getDate() + offsetDays,
          h,
          min,
          0,
          0
        ).getTime();
        if (cand > nowMs) {
          remindAt = cand;
          working = nextTitle;
        }
      }
    }
  }

  // 3c. Leading weekday: "(本|这|下)?(周|星期)[一..日天] [time]"
  if (remindAt === null) {
    const wdRe = /^(本|这|下)?(?:周|星期)([一二三四五六日天])\s*/;
    if ((m = wdRe.exec(working))) {
      const isoDay = WEEKDAY_CHAR_MAP[m[2]];
      if (isoDay) {
        const weekMod: 'this' | 'next' | 'auto' =
          m[1] === '下' ? 'next' : m[1] === '本' || m[1] === '这' ? 'this' : 'auto';
        const after = working.slice(m[0].length);
        const clk = extractClockFromSegment(after);
        const h = clk ? clk.hour : 9;
        const min = clk ? clk.minute : 0;
        const nextTitle = (clk ? clk.rest : after).trim();
        if (nextTitle) {
          const cand = resolveNextWeekdayDate(now, isoDay, weekMod, h, min);
          if (cand > nowMs) {
            remindAt = cand;
            working = nextTitle;
          }
        }
      }
    }
  }

  // 3d. Leading month-day: "12月30日 9:00 ..." or "12月30号 ..."
  if (remindAt === null) {
    const mdRe = /^(\d{1,2})月(\d{1,2})[日号]\s*/;
    if ((m = mdRe.exec(working))) {
      const month1 = Number(m[1]);
      const day = Number(m[2]);
      const after = working.slice(m[0].length);
      const clk = extractClockFromSegment(after);
      const h = clk ? clk.hour : 9;
      const min = clk ? clk.minute : 0;
      const nextTitle = (clk ? clk.rest : after).trim();
      if (nextTitle) {
        let cand = makeLocalDateMs(now.getFullYear(), month1, day, h, min);
        if (cand !== null && cand <= nowMs) {
          cand = makeLocalDateMs(now.getFullYear() + 1, month1, day, h, min);
        }
        if (cand !== null && cand > nowMs) {
          remindAt = cand;
          working = nextTitle;
        }
      }
    }
  }

  // 3e. Leading explicit clock time for today (e.g. "18:30 买菜", "晚上8点 跑步")
  if (remindAt === null) {
    const clk = extractClockFromSegment(working);
    if (clk && clk.rest.trim()) {
      const cand = new Date(
        now.getFullYear(),
        now.getMonth(),
        now.getDate(),
        clk.hour,
        clk.minute,
        0,
        0
      ).getTime();
      if (cand > nowMs) {
        remindAt = cand;
        working = clk.rest.trim();
      }
    }
  }

  // 3f. Trailing spoken short countdown (e.g. "拿外卖 15m", "煮水 25分钟", "开会 1小时后")
  if (remindAt === null) {
    const trailing = extractTrailingSpokenCountdown(working);
    if (trailing) {
      remindAt = Math.ceil((nowMs + trailing.minutes * 60_000) / 60_000) * 60_000;
      working = trailing.title;
    }
  }

  const finalTitle = working.trim();
  if (!finalTitle) {
    return emptyResult;
  }

  const hasParsedMeta = matchedGroup !== null || remindAt !== null || remindRepeat !== null;
  const resolvedGroup = matchedGroup as QuickParseGroupRef | null;
  return {
    raw,
    title: finalTitle,
    groupId: resolvedGroup?.id ?? null,
    groupName: resolvedGroup?.name ?? null,
    groupColor: resolvedGroup?.color ?? null,
    remindAt,
    remindRepeat,
    hasParsedMeta,
    remindLabel: remindAt !== null ? formatPreviewRemindLabel(remindAt, nowMs) : null,
    repeatLabel: formatRemindRepeatLabel(remindRepeat)
  };
}
