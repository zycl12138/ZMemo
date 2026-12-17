import type { PetMoodKind, ZMemoPerchKind } from '../ipc/types';

export const WARM_LINES: readonly string[] = [
  '今天也在认真生活，辛苦啦',
  '累了就发会儿呆，我替你看着清单',
  '慢慢来没关系，每划掉一条都超棒',
  '记得喝一口温水，眼睛休息三秒钟',
  '不用事事完美，做完手头这件就很好',
  '肩膀可以放松一点点，深呼吸一下',
  '你已经比昨天多往前走了一步啦',
  '小事记在这里，脑子留给喜欢的事',
  '摸摸头，今天也要对自己温柔一点',
  '卡住的时候伸个懒腰，灵感会溜回来的',
  '哪怕只完成了一件事，也值得给自己鼓掌',
  '我会一直乖乖坐在这里陪着你',
  '别着急，剩下的我们一件件慢慢来',
  '再忙也别忘了按时吃顿热乎饭哦',
  '今天的阳光和你一样，都暖呼呼的',
  '有我在角落守着，重要的小事不会丢'
];

export const PETTED_LINES: readonly string[] = [
  '呼噜呼噜～好舒服呀',
  '再摸摸头嘛，好开心',
  '耳朵都要被摸化啦～',
  '被你摸摸就充满干劲了！',
  '最喜欢待在你身边啦'
];

export const ALL_DONE_LINES: readonly string[] = [
  '全部搞定！今天的你闪闪发光',
  '清单清零啦！你真的超级厉害',
  '一件不落全完成，快去奖励自己吧',
  '今日大满贯！可以安心放松一下啦',
  '好清爽的完成记录，为你鼓掌！',
  '全都划掉啦，接下来的时间属于你自己'
];

export const FEED_LINES: readonly string[] = [
  '啊呜啊呜～小零食真香！',
  '咔嚓咔嚓，最喜欢你投喂啦',
  '吃饱饱更有力气陪你干活咯',
  '呜哇，是我最爱的小饼干！',
  '贴贴你，今天的零食满分～'
];

export const CARE_LINES: readonly string[] = [
  '专注好久啦，喝口温水润润喉吧',
  '眨眨眼看看远处，放松十秒钟哦',
  '伸个大懒腰，肩膀不要绷太紧啦',
  '再忙也要照顾好自己，我替你看着表'
];

export const MISCHIEF_NOTE_LINES: readonly string[] = [
  '小纸条：现在立刻喝一口水！',
  '紧急通知：该摸摸我的小脑袋啦',
  '偷偷留张纸条：你今天也很棒哦',
  '抗议！太久没理我，申请贴贴一次'
];

export const NEEDY_LINES: readonly string[] = [
  '戳戳～快看看我嘛',
  '忙完这一小段记得摸摸我哦',
  '我就在鼠标旁边乖乖等你理我'
];

export const XIAOMAN_WARM_LINES: readonly string[] = [
  '小满巡逻完毕，家里一切正常',
  '小满的尾巴借你看一会儿，看完继续忙哦',
  '忙累了就看看我，毛茸茸的很解压',
  '小满今天也在，慢慢来就好',
  '事情做到小满就很好，不用大满'
];

export const XIAOMAN_PETTED_LINES: readonly string[] = [
  '呼噜呼噜～小满的小脑袋只给你摸',
  '下巴这里，对，就是这里',
  '毛会粘你一身，不许嫌弃我',
  '小满很满意，准许再摸一会儿'
];

export const XIAOMAN_FEED_LINES: readonly string[] = [
  '舔舔嘴，小满吃得很满意，等下要把毛理一理',
  '罐头味的！你最懂小满了，吃完更有力气巡逻',
  '吧唧吧唧～吃饱了，小满宣布这顿满分',
  '舔干净最后一口，小满心满意足地收碗啦',
  '好吃！吃饱喝足，小满继续在旁边稳稳陪着你'
];

export const LATE_NIGHT_LINE = '夜深啦，早点休息哦';
export const OVERDUE_SIGN_TEXT = '有事过期啦';
export const EMPTY_STATE_TEXT = '清单空空，去喝杯水吧';

export interface PetMoodMeta {
  label: string;
  emoji: string;
  accent: string;
}

export const MOOD_LABELS: Readonly<Record<PetMoodKind, PetMoodMeta>> = {
  happy: { label: '超开心', emoji: '✨', accent: '#ff7a90' },
  cozy: { label: '暖呼呼', emoji: '☁️', accent: '#f59e0b' },
  needy: { label: '求贴贴', emoji: '🥺', accent: '#fb7185' },
  mischief: { label: '小淘气', emoji: '😼', accent: '#ff6b6b' },
  sleepy: { label: '犯迷糊', emoji: '💤', accent: '#818cf8' },
  excited: { label: '超兴奋', emoji: '🌟', accent: '#34c759' }
};

export const ZMEMO_PERCH_LABELS: Readonly<Record<ZMemoPerchKind, string>> = {
  compose: '趴在输入框上陪你',
  note: '蹲在便签顶上陪你',
  list: '蹲在清单顶上陪你',
  group: '守在分组便签顶上',
  drawer: '蹲在抽屉顶上陪你'
};

export function getMoodMeta(mood: PetMoodKind | string | null | undefined): PetMoodMeta {
  if (mood && mood in MOOD_LABELS) {
    return MOOD_LABELS[mood as PetMoodKind];
  }
  return MOOD_LABELS.cozy;
}

export function getAffectionTierLabel(affection: number): string {
  const score = Number.isFinite(affection) ? Math.max(0, Math.min(100, affection)) : 0;
  if (score < 20) return '初见';
  if (score < 40) return '熟悉';
  if (score < 65) return '粘人';
  if (score < 85) return '挚友';
  return '灵魂伴侣';
}

export function getAffectionHearts(affection: number): number {
  const score = Number.isFinite(affection) ? Math.max(0, Math.min(100, affection)) : 0;
  if (score <= 0) return 0;
  return Math.min(5, Math.max(1, Math.round(score / 20)));
}

export function getZmemoPerchLabel(kind: ZMemoPerchKind | null | undefined): string | null {
  if (kind && kind in ZMEMO_PERCH_LABELS) {
    return ZMEMO_PERCH_LABELS[kind];
  }
  return null;
}

export function pickRandomLine(
  lines: readonly string[],
  lastIndex: number
): { text: string; index: number } {
  if (lines.length === 0) return { text: '', index: -1 };
  if (lines.length === 1) return { text: lines[0], index: 0 };
  let idx = Math.floor(Math.random() * lines.length);
  if (idx === lastIndex) {
    idx = (idx + 1) % lines.length;
  }
  return { text: lines[idx], index: idx };
}
