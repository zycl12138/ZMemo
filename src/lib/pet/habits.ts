import type { HabitProfile, PetAnim, PetContext, PetPose } from './species';

export type HabitTimeBand = 'morning' | 'daytime' | 'evening' | 'late-night';
export type HabitEffectKind = 'animate' | 'toss-ball' | 'nap' | 'pounce-hop';

export interface SpeciesHabitDef {
  id: string;
  profile: HabitProfile;
  anim: PetAnim;
  pose: PetPose;
  durationMs: number;
  weight: number;
  cooldownMs: number;
  minIdleMs: number;
  minAffection: number;
  allowedTimes: readonly HabitTimeBand[];
  allowedContexts: readonly PetContext[];
  isMischief: boolean;
  requiresRecentReturn?: boolean;
  effect: HabitEffectKind;
  lines: readonly string[];
}

export interface InWindowHabitContext {
  profile: HabitProfile;
  context: PetContext;
  idleMs: number;
  affection: number;
  timeBand: HabitTimeBand;
  mischiefEnabled: boolean;
  userTyping: boolean;
  recentReturn: boolean;
}

export function getHabitTimeBand(date: Date = new Date()): HabitTimeBand {
  const hour = date.getHours();
  if (hour >= 5 && hour <= 10) return 'morning';
  if (hour >= 11 && hour <= 17) return 'daytime';
  if (hour >= 18 && hour <= 22) return 'evening';
  return 'late-night';
}

const ALL_TIMES: readonly HabitTimeBand[] = ['morning', 'daytime', 'evening', 'late-night'];
const ALL_INWINDOW: readonly PetContext[] = ['drawer', 'sticky', 'compose'];
const STAGE_ONLY: readonly PetContext[] = ['drawer', 'sticky'];

/**
 * Species-specific habit table for in-window companions (mirrors Rust `pet_physics::habits::HABIT_TABLE`).
 * Future real-photo pet `xiaoman` automatically maps to `profile: 'cat'` via `resolveHabitProfile`.
 */
export const SPECIES_HABIT_TABLE: readonly SpeciesHabitDef[] = [
  // ---- Cat (also reused by xiaoman) ----
  {
    id: 'cat_lick_paw',
    profile: 'cat',
    anim: 'lick-paw',
    pose: 'sit',
    durationMs: 1850,
    weight: 28,
    cooldownMs: 36_000,
    minIdleMs: 16_000,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['舔舔小爪子洗洗脸，保持优雅～', '本喵先把自己理得蓬松松 ✨']
  },
  {
    id: 'cat_stretch',
    profile: 'cat',
    anim: 'stretch',
    pose: 'stand',
    durationMs: 1650,
    weight: 24,
    cooldownMs: 44_000,
    minIdleMs: 24_000,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['唔——拉个长长的猫猫懒腰～', '你也顺便活动一下肩膀吧 ✨']
  },
  {
    id: 'cat_knead',
    profile: 'cat',
    anim: 'knead',
    pose: 'sit',
    durationMs: 2050,
    weight: 22,
    cooldownMs: 52_000,
    minIdleMs: 28_000,
    minAffection: 32,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['踩踩踩～软绵绵好安心 💖', '呼噜呼噜，给你揉揉松～']
  },
  {
    id: 'cat_loaf',
    profile: 'cat',
    anim: 'loaf',
    pose: 'sit',
    durationMs: 2500,
    weight: 24,
    cooldownMs: 50_000,
    minIdleMs: 30_000,
    minAffection: 0,
    allowedTimes: ['daytime', 'evening', 'late-night'],
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['揣好两只小手，变成一只圆吐司 🍞', '安静揣手陪着你～']
  },
  {
    id: 'cat_pounce_cursor',
    profile: 'cat',
    anim: 'pounce',
    pose: 'happy',
    durationMs: 1350,
    weight: 18,
    cooldownMs: 65_000,
    minIdleMs: 26_000,
    minAffection: 10,
    allowedTimes: ['morning', 'daytime', 'evening'],
    allowedContexts: STAGE_ONLY,
    isMischief: false,
    effect: 'pounce-hop',
    lines: ['盯紧目标…咻！扑个空也要装作没事～', '发现可疑小光点，出击！']
  },
  {
    id: 'cat_nap',
    profile: 'cat',
    anim: 'yawn',
    pose: 'sleep',
    durationMs: 2200,
    weight: 20,
    cooldownMs: 75_000,
    minIdleMs: 55_000,
    minAffection: 0,
    allowedTimes: ['evening', 'late-night'],
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'nap',
    lines: ['哈欠…先蜷起来眯一会儿 zzZ', '夜深了，猫猫电量不足先打个盹 🌙']
  },
  {
    id: 'cat_bat_edge',
    profile: 'cat',
    anim: 'bat-edge',
    pose: 'stand',
    durationMs: 1500,
    weight: 16,
    cooldownMs: 70_000,
    minIdleMs: 28_000,
    minAffection: 0,
    allowedTimes: ['morning', 'daytime', 'evening'],
    allowedContexts: ALL_INWINDOW,
    isMischief: true,
    effect: 'animate',
    lines: ['啪啪～偷偷拨两下便签边角，没事我没弄乱哦', '轻轻拍两下边边刷存在感～']
  },
  {
    id: 'cat_push_ball',
    profile: 'cat',
    anim: 'push-ball',
    pose: 'happy',
    durationMs: 2100,
    weight: 15,
    cooldownMs: 85_000,
    minIdleMs: 32_000,
    minAffection: 0,
    allowedTimes: ['morning', 'daytime', 'evening'],
    allowedContexts: STAGE_ONLY,
    isMischief: true,
    effect: 'toss-ball',
    lines: ['嘿！把这颗毛球推下去看看～', '毛球滚走啦！本喵绝对不是故意的 🧶']
  },

  // ---- Puppy ----
  {
    id: 'puppy_greet',
    profile: 'puppy',
    anim: 'greet',
    pose: 'happy',
    durationMs: 1800,
    weight: 85,
    cooldownMs: 75_000,
    minIdleMs: 0,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    requiresRecentReturn: true,
    effect: 'animate',
    lines: ['汪汪！你终于回来啦，我一直在等你呢 💖', '欢迎回来！尾巴摇得停不下来啦～']
  },
  {
    id: 'puppy_wag',
    profile: 'puppy',
    anim: 'wag',
    pose: 'happy',
    durationMs: 1500,
    weight: 28,
    cooldownMs: 32_000,
    minIdleMs: 14_000,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['摇摇小尾巴，随时准备帮你加油！', '看见你在认真做事，小狗也超开心 ✨']
  },
  {
    id: 'puppy_tilt',
    profile: 'puppy',
    anim: 'tilt',
    pose: 'sit',
    durationMs: 1450,
    weight: 24,
    cooldownMs: 38_000,
    minIdleMs: 18_000,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['歪头？你在写什么好玩的事情呀？', '耳朵竖起来认真听你安排～']
  },
  {
    id: 'puppy_chase_tail',
    profile: 'puppy',
    anim: 'chase-tail',
    pose: 'happy',
    durationMs: 1650,
    weight: 22,
    cooldownMs: 52_000,
    minIdleMs: 22_000,
    minAffection: 15,
    allowedTimes: ['morning', 'daytime', 'evening'],
    allowedContexts: STAGE_ONLY,
    isMischief: false,
    effect: 'animate',
    lines: ['转圈圈追尾巴——差一点就咬到啦！', '转得晕乎乎，但超快乐！']
  },
  {
    id: 'puppy_fetch_ball',
    profile: 'puppy',
    anim: 'fetch-ball',
    pose: 'happy',
    durationMs: 2200,
    weight: 20,
    cooldownMs: 65_000,
    minIdleMs: 26_000,
    minAffection: 20,
    allowedTimes: ['morning', 'daytime', 'evening'],
    allowedContexts: STAGE_ONLY,
    isMischief: false,
    effect: 'toss-ball',
    lines: ['汪！我把球球叼回来啦，再来一局嘛 🧶', '冲刺接球！满分交差～']
  },
  {
    id: 'puppy_wait_lie',
    profile: 'puppy',
    anim: 'wait-lie',
    pose: 'sit',
    durationMs: 2400,
    weight: 22,
    cooldownMs: 55_000,
    minIdleMs: 42_000,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['乖乖趴在窗边等你，忙完记得叫我哦～', '下巴贴地乖巧守候中…']
  },
  {
    id: 'puppy_dig',
    profile: 'puppy',
    anim: 'dig',
    pose: 'stand',
    durationMs: 1550,
    weight: 16,
    cooldownMs: 72_000,
    minIdleMs: 28_000,
    minAffection: 0,
    allowedTimes: ['morning', 'daytime', 'evening'],
    allowedContexts: STAGE_ONLY,
    isMischief: true,
    effect: 'animate',
    lines: ['刨刨刨！看看底部有没有藏小骨头～', '咔哧咔哧假装挖个宝藏坑！']
  },

  // ---- Pixel (retro handheld) ----
  {
    id: 'pixel_beep',
    profile: 'pixel',
    anim: 'pixel-beep',
    pose: 'happy',
    durationMs: 1450,
    weight: 30,
    cooldownMs: 36_000,
    minIdleMs: 15_000,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['BEEP♪ 8-BIT 状态良好 [HP 100%]', '滴滴！掌机模式已就绪 ✨']
  },
  {
    id: 'pixel_scan',
    profile: 'pixel',
    anim: 'pixel-scan',
    pose: 'stand',
    durationMs: 1650,
    weight: 26,
    cooldownMs: 45_000,
    minIdleMs: 22_000,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['[SCAN] 正在扫描今日待办能量…完成！', '像素雷达扫描完毕，一切正常 📡']
  },
  {
    id: 'pixel_charge',
    profile: 'pixel',
    anim: 'pixel-charge',
    pose: 'sit',
    durationMs: 1850,
    weight: 24,
    cooldownMs: 55_000,
    minIdleMs: 32_000,
    minAffection: 0,
    allowedTimes: ALL_TIMES,
    allowedContexts: ALL_INWINDOW,
    isMischief: false,
    effect: 'animate',
    lines: ['⚡ 像素核心充能中… [▓▓▓▓░]', '低功耗节能充电中，随时响应！']
  }
];

/**
 * Contextually pick an eligible habit for the current species & window context.
 * Enforces species isolation, cooldowns, non-repetition, mischief toggle, and typing guard.
 */
export function selectInWindowHabit(
  ctx: InWindowHabitContext,
  nowMs: number,
  cooldowns: Map<string, number>,
  lastHabitId: string | null,
  randFloat: number = Math.random()
): SpeciesHabitDef | null {
  if (ctx.userTyping) return null;

  const eligible: SpeciesHabitDef[] = [];
  for (const h of SPECIES_HABIT_TABLE) {
    if (h.profile !== ctx.profile) continue;
    if (h.isMischief && !ctx.mischiefEnabled) continue;
    if (h.requiresRecentReturn && !ctx.recentReturn) continue;
    if (!h.allowedContexts.includes(ctx.context)) continue;
    if (!h.allowedTimes.includes(ctx.timeBand)) continue;
    if (ctx.idleMs < h.minIdleMs) continue;
    if (ctx.affection < h.minAffection) continue;
    const lastUsed = cooldowns.get(h.id);
    if (lastUsed !== undefined && nowMs - lastUsed < h.cooldownMs) continue;
    eligible.push(h);
  }

  if (eligible.length === 0) return null;

  // Strongly prefer recent-return greeting when triggered
  const returnPriority = eligible.find((h) => h.requiresRecentReturn && ctx.recentReturn);
  if (returnPriority) return returnPriority;

  // Prevent immediate consecutive repetition when alternatives exist
  const pool =
    eligible.length > 1 && lastHabitId
      ? eligible.filter((h) => h.id !== lastHabitId)
      : eligible;
  const finalPool = pool.length > 0 ? pool : eligible;

  const totalWeight = finalPool.reduce((sum, h) => sum + h.weight, 0);
  if (totalWeight <= 0) return finalPool[0];

  let target = Math.max(0, Math.min(0.999999, randFloat)) * totalWeight;
  for (const h of finalPool) {
    if (target < h.weight) return h;
    target -= h.weight;
  }
  return finalPool[finalPool.length - 1];
}
