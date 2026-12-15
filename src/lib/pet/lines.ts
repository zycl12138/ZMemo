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

export const LATE_NIGHT_LINE = '夜深啦，早点休息哦';
export const OVERDUE_SIGN_TEXT = '有事过期啦';
export const EMPTY_STATE_TEXT = '清单空空，去喝杯水吧';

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
