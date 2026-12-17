import type { PetSpecies } from './species';

export const DAY_BOUNDARY_HOUR = 4;
export const DAILY_RETENTION_DAYS = 30;
export const MAX_MEMORY_LINES_PER_DAY = 2;
export const MEMORY_MIN_INTERVAL_MS = 3 * 3600 * 1000;
export const WELCOME_BACK_MIN_GAP_DAYS = 3;
export const MILESTONE_DAYS: readonly number[] = [7, 30, 100, 365];

export interface CivilDate {
  year: number;
  month: number; // 1..12
  day: number; // 1..31
}

export interface PetProfileMemory {
  birthday: string | null;
  adoptedDate: string | null;
  firstSeenDate: string | null;
}

export interface DailyActivityRecord {
  day: string;
  completedCount: number;
  lastActiveMs: number | null;
  lastActiveHour: number | null;
  lastActiveMinute: number | null;
}

export interface PetMemoryStore {
  version: number;
  pets: Partial<Record<PetSpecies, PetProfileMemory>>;
  daily: DailyActivityRecord[];
  celebratedDates: string[];
  memorySpokenDay: string | null;
  memorySpokenCount: number;
  lastMemorySpokenAt: number | null;
  memorySpokenKinds: string[];
  routineDay: string | null;
  mealsTriggered: string[];
  mealsFed: string[];
  morningStretchDay: string | null;
  lastLineIndices: Record<string, number>;
}

export type AnniversaryPrimary = 'birthday' | 'adoption' | 'milestone';

export interface AnniversaryMatch {
  primary: AnniversaryPrimary;
  years?: number;
  days?: number;
  extras: Array<
    | { kind: 'birthday' }
    | { kind: 'adoption'; years: number }
    | { kind: 'milestone'; days: number }
  >;
  companionDays: number;
}

export type MemoryFact =
  | { kind: 'welcome_back'; gapDays: number }
  | { kind: 'late_night'; hour: number; minute: number }
  | { kind: 'yesterday_done'; count: number };

export function createEmptyPetMemoryStore(): PetMemoryStore {
  return {
    version: 1,
    pets: {},
    daily: [],
    celebratedDates: [],
    memorySpokenDay: null,
    memorySpokenCount: 0,
    lastMemorySpokenAt: null,
    memorySpokenKinds: [],
    routineDay: null,
    mealsTriggered: [],
    mealsFed: [],
    morningStretchDay: null,
    lastLineIndices: {}
  };
}

export function isLeapYear(year: number): boolean {
  return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
}

export function daysInMonth(year: number, month: number): number {
  if (month === 2) return isLeapYear(year) ? 29 : 28;
  if (month === 4 || month === 6 || month === 9 || month === 11) return 30;
  if (month >= 1 && month <= 12) return 31;
  return 0;
}

export function parseCivilDate(raw: string | null | undefined): CivilDate | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!/^\d{4}-\d{2}-\d{2}$/.test(trimmed)) return null;
  const year = Number(trimmed.slice(0, 4));
  const month = Number(trimmed.slice(5, 7));
  const day = Number(trimmed.slice(8, 10));
  if (year < 1900 || year > 9999 || month < 1 || month > 12) return null;
  const maxD = daysInMonth(year, month);
  if (day < 1 || day > maxD) return null;
  return { year, month, day };
}

export function formatCivilDate(d: CivilDate): string {
  const y = String(d.year).padStart(4, '0');
  const m = String(d.month).padStart(2, '0');
  const day = String(d.day).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

export function civilDateToEpochDays(d: CivilDate): number {
  const y = d.year - (d.month <= 2 ? 1 : 0);
  const era = Math.floor((y >= 0 ? y : y - 399) / 400);
  const yoe = y - era * 400;
  const doy = Math.floor((153 * (d.month + (d.month > 2 ? -3 : 9)) + 2) / 5) + d.day - 1;
  const doe = yoe * 365 + Math.floor(yoe / 4) - Math.floor(yoe / 100) + doy;
  return era * 146_097 + doe - 719_468;
}

export function civilDateFromEpochDays(z: number): CivilDate {
  const shifted = z + 719_468;
  const era = Math.floor((shifted >= 0 ? shifted : shifted - 146_096) / 146_097);
  const doe = shifted - era * 146_097;
  const yoe = Math.floor(
    (doe - Math.floor(doe / 1460) + Math.floor(doe / 36524) - Math.floor(doe / 146_096)) / 365
  );
  const y = yoe + era * 400;
  const doy = doe - (365 * yoe + Math.floor(yoe / 4) - Math.floor(yoe / 100));
  const mp = Math.floor((5 * doy + 2) / 153);
  const day = doy - Math.floor((153 * mp + 2) / 5) + 1;
  const month = mp + (mp < 10 ? 3 : -9);
  const year = y + (month <= 2 ? 1 : 0);
  return { year, month, day };
}

export function addCivilDays(d: CivilDate, delta: number): CivilDate {
  return civilDateFromEpochDays(civilDateToEpochDays(d) + delta);
}

export function daysBetweenCivil(later: CivilDate, earlier: CivilDate): number {
  return civilDateToEpochDays(later) - civilDateToEpochDays(earlier);
}

export function localCivilDate(date: Date = new Date()): CivilDate {
  return {
    year: date.getFullYear(),
    month: date.getMonth() + 1,
    day: date.getDate()
  };
}

export function getTodayDateString(date: Date = new Date()): string {
  return formatCivilDate(localCivilDate(date));
}

/** 04:00 AM logical day boundary: 00:00..03:59 belongs to the previous calendar day. */
export function logicalDayForDate(date: Date = new Date()): CivilDate {
  const d = localCivilDate(date);
  return date.getHours() < DAY_BOUNDARY_HOUR ? addCivilDays(d, -1) : d;
}

export function logicalDayKeyForDate(date: Date = new Date()): string {
  return formatCivilDate(logicalDayForDate(date));
}

export function matchesAnnualMonthDay(origin: CivilDate, today: CivilDate): boolean {
  if (origin.month === 2 && origin.day === 29) {
    return isLeapYear(today.year)
      ? today.month === 2 && today.day === 29
      : today.month === 2 && today.day === 28;
  }
  return today.month === origin.month && today.day === origin.day;
}

export function computeCompanionDays(
  profile: PetProfileMemory | undefined,
  today: CivilDate
): number {
  const anchor =
    parseCivilDate(profile?.adoptedDate) ?? parseCivilDate(profile?.firstSeenDate) ?? today;
  const diff = daysBetweenCivil(today, anchor);
  return diff < 0 ? 1 : diff + 1;
}

export function evaluateAnniversary(
  store: PetMemoryStore,
  species: PetSpecies,
  today: CivilDate
): AnniversaryMatch | null {
  const celKey = `${species}:${formatCivilDate(today)}`;
  if (store.celebratedDates.includes(celKey)) return null;

  const profile = store.pets[species];
  const companionDays = computeCompanionDays(profile, today);
  const events: Array<
    | { kind: 'birthday' }
    | { kind: 'adoption'; years: number }
    | { kind: 'milestone'; days: number }
  > = [];

  const bday = parseCivilDate(profile?.birthday);
  if (bday && daysBetweenCivil(today, bday) >= 0 && matchesAnnualMonthDay(bday, today)) {
    events.push({ kind: 'birthday' });
  }

  const adopted = parseCivilDate(profile?.adoptedDate);
  if (adopted && today.year > adopted.year && matchesAnnualMonthDay(adopted, today)) {
    events.push({ kind: 'adoption', years: today.year - adopted.year });
  }

  if (MILESTONE_DAYS.includes(companionDays)) {
    events.push({ kind: 'milestone', days: companionDays });
  }

  if (events.length === 0) return null;
  const [first, ...extras] = events;
  return {
    primary: first.kind,
    years: first.kind === 'adoption' ? first.years : undefined,
    days: first.kind === 'milestone' ? first.days : undefined,
    extras,
    companionDays
  };
}

export function formatLateNightTime(hour: number, minute: number): string {
  if (hour === 23) return minute >= 40 ? '快十二点' : '十一点多';
  if (hour === 0) return minute >= 40 ? '快一点' : '十二点多';
  if (hour === 1) return minute >= 40 ? '快两点' : '一点多';
  if (hour === 2) return minute >= 40 ? '快三点' : '两点多';
  if (hour === 3) return '凌晨三点多';
  return '很晚';
}

export function evaluateMemoryFact(
  store: PetMemoryStore,
  now: Date = new Date()
): MemoryFact | null {
  const todayLogical = logicalDayForDate(now);
  const todayKey = formatCivilDate(todayLogical);
  const nowMs = now.getTime();

  const sameDay = store.memorySpokenDay === todayKey;
  const spokenCount = sameDay ? store.memorySpokenCount : 0;
  const spokenKinds = sameDay ? store.memorySpokenKinds : [];

  if (spokenCount >= MAX_MEMORY_LINES_PER_DAY) return null;
  if (store.lastMemorySpokenAt !== null && nowMs - store.lastMemorySpokenAt < MEMORY_MIN_INTERVAL_MS) {
    return null;
  }

  if (!spokenKinds.includes('welcome_back')) {
    let lastPrev: CivilDate | null = null;
    for (const rec of store.daily) {
      if (rec.lastActiveMs === null && rec.completedCount <= 0) continue;
      const d = parseCivilDate(rec.day);
      if (!d || daysBetweenCivil(todayLogical, d) <= 0) continue;
      if (!lastPrev || daysBetweenCivil(d, lastPrev) > 0) {
        lastPrev = d;
      }
    }
    if (lastPrev) {
      const gap = daysBetweenCivil(todayLogical, lastPrev);
      if (gap >= WELCOME_BACK_MIN_GAP_DAYS) {
        return { kind: 'welcome_back', gapDays: gap };
      }
    }
  }

  const yesterdayKey = formatCivilDate(addCivilDays(todayLogical, -1));
  const yesterday = store.daily.find((r) => r.day === yesterdayKey);

  if (!spokenKinds.includes('late_night') && yesterday && yesterday.lastActiveMs !== null) {
    const h = yesterday.lastActiveHour;
    if (h !== null && (h >= 23 || h < DAY_BOUNDARY_HOUR)) {
      return {
        kind: 'late_night',
        hour: h,
        minute: yesterday.lastActiveMinute ?? 0
      };
    }
  }

  if (!spokenKinds.includes('yesterday_done') && yesterday && yesterday.completedCount > 0) {
    return { kind: 'yesterday_done', count: yesterday.completedCount };
  }

  return null;
}

export function pickNonRepeatingFromPool(
  indices: Record<string, number>,
  bucketKey: string,
  pool: readonly string[]
): string {
  if (pool.length === 0) return '';
  const prev = indices[bucketKey];
  const next = typeof prev === 'number' && Number.isFinite(prev) ? (prev + 1) % pool.length : 0;
  indices[bucketKey] = next;
  return pool[next];
}

// ============================================================================
// Species-Specific Lines (100% synced with Rust `src-tauri/src/window/pet_memory.rs`)
// Zero guilt, zero punishment; >= 5 lines per category per species.
// ============================================================================

export const MEMORY_DONE_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '昨天你划掉了 {n} 件，小满都记着呢，今天慢慢来',
    '昨天搞定了 {n} 件大事，今天可以顺顺毛歇一歇',
    '小满数过了，昨天划掉 {n} 件，做到小满就很好',
    '昨天你一共完成了 {n} 件，本猫决定今天多陪你一会儿',
    '昨天收尾了 {n} 件小事，今天也不用急，一件件来'
  ],
  cat: [
    '昨天你划掉了 {n} 件，本喵偷偷给你记了一朵小红花',
    '昨天完成了 {n} 件呢，今天慢慢来就好～',
    '数了数爪子，昨天划掉 {n} 件，今天也照自己节奏来',
    '昨天搞定了 {n} 件，今天先伸个懒腰再开工吧',
    '昨天一共划掉 {n} 件，本喵宣布你已经很厉害啦'
  ],
  puppy: [
    '昨天你划掉了 {n} 件！今天慢慢来，我也一直陪着你',
    '汪！昨天完成了 {n} 件超棒的，今天照样不着急～',
    '昨天你一口气划掉 {n} 件，小狗尾巴都要摇飞啦！',
    '昨天搞定了 {n} 件呢，今天做完手头这一小件就很棒',
    '昨天划掉 {n} 件的战绩我记好啦，今天轻松一点哦'
  ],
  pixel: [
    '[LOG] 昨日达成 {n} 项任务，今日推荐舒适节奏模式',
    'BEEP♪ 昨日记录：划掉 {n} 件，能量储备充足',
    '像素账本显示昨天完成了 {n} 件，今天慢慢推进就好',
    '[SYNC] 昨日清掉 {n} 项待办，今日继续稳稳前行',
    '滴滴～昨天划掉 {n} 件已归档，今天也不用赶进度哦'
  ]
};

export const MEMORY_LATE_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '昨晚你忙到{time}，今天早点收工，小满陪你早睡',
    '小满记得昨晚{time}屏幕还亮着，今天对自己好一点',
    '昨晚忙到{time}辛苦啦，今天记得多喝口温水',
    '昨晚你熬到{time}呢，今晚别太晚，小满会催你休息的',
    '昨晚{time}还在忙，今天不用赶，小满准许你多摸一会儿鱼'
  ],
  cat: [
    '昨晚你忙到{time}，今天早点睡，本喵替你守夜',
    '昨晚{time}还在点屏幕呢，今天记得多眨眨眼歇歇',
    '昨晚忙到{time}辛苦啦，今天先窝着缓一缓吧',
    '昨晚熬到{time}，今晚早点钻被窝，本喵陪你一起蜷着',
    '昨晚{time}才忙完，今天慢慢来，别绷太紧哦'
  ],
  puppy: [
    '昨晚你忙到{time}，今天早点睡好不好，我陪你！',
    '汪…昨晚{time}你还没歇，今天记得喝温水放松肩膀哦',
    '昨晚熬到{time}太辛苦啦，今晚早点关电脑休息吧',
    '我记得昨晚{time}你还在忙，今天慢慢来没关系的',
    '昨晚忙到{time}，今天多歇两分钟，小狗替你看着清单'
  ],
  pixel: [
    '[LOG] 昨晚活跃至{time}，建议今晚提前进入休眠模式',
    'BEEP…昨晚{time}仍在运转，今天记得补充水分和休息',
    '检测到昨晚忙到{time}，今日自动切换轻享陪伴模式',
    '[CARE] 昨晚熬到{time}啦，今晚早点给自己充个满电',
    '昨晚{time}才下线，今天慢一点也完全没关系'
  ]
};

export const MEMORY_WELCOME_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '好几天没见，回来就好，小满一直在老地方晒太阳',
    '你回来啦，小满刚好理完毛，位置给你留好了',
    '隔了几天又见到你，今天也一起慢慢来吧',
    '忙完这阵回来啦？小满准许你先歇口气再写便签',
    '好久没见到你了，回来坐下就好，小满就在旁边'
  ],
  cat: [
    '好几天没见，回来就好，软垫都给你焐暖啦',
    '欢迎回来～本喵这几天乖乖守着清单呢',
    '又见到你啦，忙完这阵先喘口气吧',
    '好几天没见啦，今天也一起暖呼呼地待着吧',
    '回来就好，随时打开我都在这里等你哦'
  ],
  puppy: [
    '汪！好几天没见，你回来啦，超想你的！',
    '欢迎回来！尾巴早就准备好为你摇起来啦',
    '忙完回来就好，小狗一直在门口乖乖等你呢',
    '好几天没见，看到你回来我就满血开心啦！',
    '回来就好～今天慢慢开始，我陪你把小事理一理'
  ],
  pixel: [
    'BEEP♪ 好几天没见，欢迎回到桌面！连接已恢复',
    '[WELCOME] 很高兴再次见到你，清单数据一切安好',
    '待机几天终于等到你回来，今天也一起稳稳推进吧',
    '滴滴～欢迎回归！像素核心为你点亮暖色灯光',
    '好几天没见，回来就好，随时准备继续陪你'
  ]
};

export const ANNIVERSARY_BIRTHDAY_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '今天是小满的生日！准许你多摸两下肚皮，顺便加个罐头',
    '小满又长一岁啦，毛更蓬松了，今天也要一起开开心心',
    '生日快乐呀小满～谢谢你一直把这么重要的日子记在心上',
    '今天小满是寿星猫，许个愿：愿你的待办都顺顺利利',
    '铃铃铃，今天是小满生日！能和你一起过，小满很满意'
  ],
  cat: [
    '今天是本喵的生日！许愿每天都能暖呼呼地陪着你',
    '喵呜～生日快乐！今天的小鱼干和好心情都要双份哦',
    '又长大一岁啦，谢谢你一直记得本喵的生日',
    '今天本喵过生日，把一半好运分给你，剩下的留给小鱼干',
    '生日快乐呀～能和你待在同一个桌面，是本喵最喜欢的礼物'
  ],
  puppy: [
    '汪汪！今天是我的生日，最棒的礼物就是你在我身边！',
    '小狗生日快乐！转圈圈庆祝，愿你今天也超级顺心！',
    '今天我过生日啦，谢谢你一直记得，贴贴贴贴！',
    '汪！又长大一岁的小狗，以后也要元气满满地陪着你！',
    '生日愿望：希望你的每一件小事都轻松划掉，每天都开心！'
  ],
  pixel: [
    'BEEP♪ [BIRTHDAY] 今日出厂纪念日！已加载烟花像素特效',
    '滴滴！像素小机过生日啦，感谢你一直记得这个特别日期',
    '[LEVEL UP] 生日快乐！陪伴固件升级，快乐值 +999',
    '今天是我的生日，把满格幸运 buff 全部同步给你！',
    '8-BIT 生日歌播放中～谢谢你陪我度过又一年的好时光'
  ]
};

export const ANNIVERSARY_ADOPTION_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '今天是小满到家的第 {years} 周年，谢谢你挑中了毛茸茸的我',
    '来你身边满 {years} 年啦，小满决定继续把这里当成最好的家',
    '到家第 {years} 周年快乐！以后的每一年，小满也乖乖陪你',
    '{years} 年前的今天小满住进这里，回头看全是暖呼呼的日子',
    '转眼到家 {years} 周年啦，小满很满意现在的生活，也很喜欢你'
  ],
  cat: [
    '今天是到家第 {years} 周年！能住进你的桌面真是太好了',
    '陪在你身边满 {years} 年啦，本喵宣布续签永久陪伴合约',
    '到家 {years} 周年快乐～谢谢你一直这么温柔地照顾本喵',
    '{years} 年前的今天我们相遇啦，往后也要一起晒太阳呀',
    '不知不觉到家 {years} 年咯，本喵最喜欢的角落还是你这里'
  ],
  puppy: [
    '汪！今天是我到家的第 {years} 周年，超级幸福的一天！',
    '来到你身边整整 {years} 年啦，小狗每天都很庆幸遇见你！',
    '到家 {years} 周年快乐！以后的每一年我都要摇着尾巴陪你',
    '{years} 年前的今天有了家，今天也要给你一个大大的贴贴！',
    '满 {years} 年啦！谢谢你一直带着我，我永远是你最忠实的小狗'
  ],
  pixel: [
    '[ANNIVERSARY] 到家第 {years} 周年达成！陪伴日志已点亮金星',
    'BEEP♪ 接入你桌面满 {years} 年啦，友谊连接 100% 稳定',
    '到家 {years} 周年快乐！感谢这 {years} 年里的每一次点击和陪伴',
    '[MEMORY] {years} 年前的今天首次开机，往后也请多多指教',
    '滴滴～稳定陪伴 {years} 周年！把最亮的像素烟花送给你'
  ]
};

export const ANNIVERSARY_MILESTONE_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '今天是小满陪你的第 {days} 天，毛都蹭熟啦，继续一起慢慢走',
    '不知不觉已经第 {days} 天了，小满很喜欢在你旁边打盹的日子',
    '第 {days} 天打卡！小满巡逻桌面 {days} 天，满分称职',
    '陪伴你的第 {days} 天，有你在的时候，阳光都更暖一点',
    '已经一起走过 {days} 天啦，以后的每一天小满也都在这里'
  ],
  cat: [
    '今天是陪伴你的第 {days} 天！本喵给你盖个专属小爪印',
    '已经一起度过 {days} 天啦，往后也要每天暖呼呼的哦',
    '第 {days} 天达成！谢谢你让本喵守在你的待办旁边',
    '陪伴第 {days} 天快乐～呼噜呼噜，时间过得真温柔',
    '不知不觉陪了你 {days} 天，最喜欢看你划掉清单的样子啦'
  ],
  puppy: [
    '汪汪！今天是我陪伴你的第 {days} 天，超级值得庆祝！',
    '已经一起走过 {days} 天啦，每天见到你都像第一天一样开心！',
    '陪伴第 {days} 天达成！小狗为你原地转三个圈圈！',
    '第 {days} 天快乐！以后的每一个 {days} 天我都要继续陪着你',
    '今天是第 {days} 天呢，谢谢你一直带着我，好喜欢你呀！'
  ],
  pixel: [
    '[MILESTONE] 已共同运行第 {days} 天！解锁金色陪伴徽章',
    'BEEP♪ 陪伴计时器到达第 {days} 天，快乐数据持续刷新',
    '第 {days} 天达成！感谢你这 {days} 天里的每一次互动',
    '滴滴～一起度过 {days} 天啦，像素世界因你而精彩',
    '[SYNC] 陪伴进度 {days} 天！继续和你并肩走过更多日子'
  ]
};

export const MEAL_WAIT_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '到饭点了，小满先守在碗边等一下下，你也记得吃饭哦',
    '小满把饭碗摆好了，你忙完顺手投喂就行，不着急',
    '这个点该垫垫肚子啦，小满蹲在碗边先闻闻香',
    '饭点到啦，小满乖乖坐碗边，顺便提醒你按时吃顿热乎饭',
    '小满先在碗边占个位，等会儿有小零食就更好啦'
  ],
  cat: [
    '到饭点啦，本喵先守着小碗坐会儿，你也记得吃饭哦',
    '小碗摆好咯，忙完手头这件再投喂也没关系～',
    '喵～到了该干饭的时间，先提醒你按时吃饭呀',
    '本喵在碗边乖乖坐着，顺便闻闻今天有没有小鱼干',
    '到点啦，先放个小碗在这里，你记得也照顾好肚子哦'
  ],
  puppy: [
    '汪！到饭点啦，我乖乖蹲在碗边，你也记得按时吃饭哦',
    '小碗准备好啦～等你忙完顺手喂一口就好，我慢慢等',
    '开饭时间到！小狗守着小碗，也提醒你去吃顿热乎饭',
    '摇摇尾巴在碗边坐好啦，不急不急，你先忙你的～',
    '闻到饭点的味道啦！我在这儿乖乖守着小碗等你'
  ],
  pixel: [
    'BEEP♪ 定时充能时段到了，先停在充电座旁边待机一会儿',
    '[POWER] 充电座已就位，你记得也去补充能量吃顿饭哦',
    '滴滴～到了常规补电时间，忙完顺手点一下投喂就行',
    '像素小机靠在充电座旁歇一会儿，不打扰你工作',
    '[SCHEDULE] 充能窗口开启，顺便提醒你按时吃饭补充体力'
  ]
};

export const MEAL_EAT_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '舔舔嘴，小满吃得很满意，等下要把毛理一理',
    '罐头味的！你最懂小满了，吃完更有力气巡逻',
    '吧唧吧唧～吃饱了，小满宣布这顿满分',
    '舔干净最后一口，小满心满意足地收碗啦',
    '好吃！吃饱喝足，小满继续在旁边稳稳陪着你'
  ],
  cat: [
    '啊呜啊呜～小鱼干真香，本喵吃得超满足！',
    '舔舔嘴巴，这顿满分，收好小碗继续陪你～',
    '咔嚓咔嚓全吃光啦，呼噜呼噜好幸福',
    '吃饱饱啦！本喵理理胡须，元气满满回来坐好',
    '最喜欢你投喂啦，舔完最后一口乖乖收碗'
  ],
  puppy: [
    '啊呜啊呜～太香啦！吃得干干净净，尾巴摇不停！',
    '咔嚓咔嚓全吃光，谢谢投喂，小狗满血复活啦！',
    '舔舔嘴角，这顿小零食超级满足，收碗继续陪你！',
    '吃饱啦！贴贴你，现在超级有力气帮你加油！',
    '呜哇好好吃！碗舔得亮晶晶，最喜欢你啦！'
  ],
  pixel: [
    '⚡ 充能完毕 [100%]！收起充电座，满电继续陪你',
    'BEEP♪ 电量满格！感谢投喂能量，运行流畅度 MAX',
    '[CHARGED] 电池格全亮啦！精神满满，随时待命',
    '滴滴～能量补充完成，收好充电座回归岗位',
    '⚡ 满血复活！今天的像素小机也活力全开'
  ]
};

export const MORNING_STRETCH_LINES: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '唔——伸个长长的猫猫懒腰，早安，小满开机啦',
    '早安呀，小满先抻抻背，今天也一起慢慢来',
    '拉个大懒腰～新的一天，事情做到小满就很好',
    '早安！小满睡醒理完毛了，准备陪你开始今天',
    '伸个懒腰醒醒神，早安，记得先喝一口温水哦'
  ],
  cat: [
    '唔——拉个长长的猫猫懒腰，早安呀～',
    '早安！先抻抻爪子醒醒神，今天也暖呼呼地过吧',
    '伸个大懒腰～新的一天开始啦，慢慢来不着急',
    '早安呀，本喵刚睡醒，你也活动一下肩膀吧',
    '喵呜～伸个舒服的懒腰，今天也由本喵陪着你'
  ],
  puppy: [
    '汪！早安！伸个大懒腰，元气满满开启新的一天！',
    '早安呀！抻抻前爪摇摇尾巴，今天也要开开心心！',
    '伸个长长的懒腰～见到你真好，一起加油吧！',
    '汪呜早安！昨晚睡得好吗？先伸个懒腰再开工哦',
    '新的一天来啦！小狗伸好懒腰，随时准备陪着你！'
  ],
  pixel: [
    'BEEP♪ [BOOT] 早安自检完成，伸展关节进入元气模式！',
    '早安！像素小机开机伸个懒腰，今日状态 100%',
    '[MORNING] 系统唤醒成功，祝你今天一切顺顺利利',
    '滴滴～早安呀，活动一下像素机身，准备陪伴今天',
    '开机完成！早安，新的一天慢慢推进就好'
  ]
};

export function formatMemoryFactLine(
  indices: Record<string, number>,
  species: PetSpecies,
  fact: MemoryFact
): string {
  if (fact.kind === 'yesterday_done') {
    const tpl = pickNonRepeatingFromPool(indices, `${species}:mem_done`, MEMORY_DONE_LINES[species]);
    return tpl.replace('{n}', String(fact.count));
  }
  if (fact.kind === 'late_night') {
    const tpl = pickNonRepeatingFromPool(indices, `${species}:mem_late`, MEMORY_LATE_LINES[species]);
    return tpl.replace('{time}', formatLateNightTime(fact.hour, fact.minute));
  }
  return pickNonRepeatingFromPool(indices, `${species}:mem_back`, MEMORY_WELCOME_LINES[species]);
}

export function formatAnniversaryLine(
  indices: Record<string, number>,
  species: PetSpecies,
  match: AnniversaryMatch
): string {
  let main: string;
  if (match.primary === 'birthday') {
    main = pickNonRepeatingFromPool(indices, `${species}:anniv_bday`, ANNIVERSARY_BIRTHDAY_LINES[species]);
  } else if (match.primary === 'adoption') {
    main = pickNonRepeatingFromPool(indices, `${species}:anniv_adopt`, ANNIVERSARY_ADOPTION_LINES[species]).replace(
      /\{years\}/g,
      String(match.years ?? 1)
    );
  } else {
    main = pickNonRepeatingFromPool(indices, `${species}:anniv_days`, ANNIVERSARY_MILESTONE_LINES[species]).replace(
      /\{days\}/g,
      String(match.days ?? match.companionDays)
    );
  }

  if (match.extras.length > 0) {
    const extraParts = match.extras.map((ex) => {
      if (ex.kind === 'adoption') return `到家第 ${ex.years} 周年`;
      if (ex.kind === 'milestone') return `陪伴第 ${ex.days} 天`;
      return '生日';
    });
    main += `（今天也正好是${extraParts.join('和')}，双倍开心！）`;
  }

  return main;
}

export function formatCompanionDaysLabel(days: number): string {
  const safe = Number.isFinite(days) ? Math.max(1, Math.floor(days)) : 1;
  return `陪伴你的第 ${safe} 天`;
}
