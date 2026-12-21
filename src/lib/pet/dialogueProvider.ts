import type { PetSpecies } from './species';

export interface PetDialogueContext {
  species: PetSpecies;
  hunger: number;
  moodScore: number;
  energized: boolean;
  energy: number;
  level: number;
  bond: number;
  companionDays: number;
  lastPostcardTitle?: string | null;
  activeHookSummary?: string | null;
  pomodoroActive?: boolean;
  hourOfDay?: number;
  pendingTodoCount?: number;
}

export interface DialogueProvider {
  readonly id: string;
  readonly name: string;
  speak(ctx: PetDialogueContext): string;
}

const SPECIES_SELF: Readonly<Record<PetSpecies, string>> = {
  xiaoman: '小满',
  cat: '本喵',
  puppy: '我',
  pixel: '像素伙伴'
};

const SPECIES_WARM_POOL: Readonly<Record<PetSpecies, readonly string[]>> = {
  xiaoman: [
    '小满今天也在桌角乖乖巡逻，事情做到小满就很好，不用勉强自己大满哦。',
    '忙累了就抬头看看我，长毛金渐层的毛茸茸背影免费借你充充电～',
    '小满已经替你把桌面边角看好了，重要的小事都不会溜走。',
    '尾巴轻轻晃一下给你加油，剩下的节奏我们慢慢来就好。'
  ],
  cat: [
    '喵～我把暖呼呼的爪垫借你按一下，肩膀别绷得太紧啦。',
    '蹲在屏幕边陪你发会儿呆也很开心，慢慢划掉手头这件就超棒。',
    '刚刚悄悄伸了个猫猫懒腰，也提醒你眨眨眼看远处五秒钟哦。',
    '不着急呀，有我蜷在旁边守着，今天也会顺顺利利的。'
  ],
  puppy: [
    '摇摇尾巴给你鼓劲！你今天每往前迈出一小步，我都看在眼里啦。',
    '累了就摸摸我的小脑袋，我随时都在桌角等你，陪你一起搞定它！',
    '记住喝一口温水哦，照顾好自己比一口气做完更重要。',
    '汪！小事记在便签里，脑袋留给更让你开心的事情吧。'
  ],
  pixel: [
    '哔哔～状态检测完毕：今天的你也在稳步推进，能量槽非常健康！',
    '像素小雷达已开启，帮你把桌面上的小琐事乖乖收好不迷路。',
    '偶尔给自己按一次暂停键，回满精神再继续打怪效率更高哦。',
    '收到你的陪伴信号，心情值悄悄 +1，今天也一起加油吧！'
  ]
};

function resolveHour(ctx: PetDialogueContext): number {
  if (typeof ctx.hourOfDay === 'number' && Number.isFinite(ctx.hourOfDay)) {
    const h = Math.floor(ctx.hourOfDay) % 24;
    return h < 0 ? h + 24 : h;
  }
  return new Date().getHours();
}

function sanitizeSnippet(text: string | null | undefined, maxLen: number): string {
  const clean = (text ?? '').trim().replace(/\s+/g, ' ');
  if (!clean) return '';
  return clean.length > maxLen ? `${clean.slice(0, maxLen)}…` : clean;
}

function buildTimeOfDayLines(hour: number, selfName: string): string[] {
  if (hour >= 23 || hour < 5) {
    return [
      `夜深啦，${selfName}都有点揉眼睛了，忙完这一小段就早点去休息好不好？`,
      '已经很晚啦，喝口温水放松一下眼睛，剩下的明天再继续也来得及哦。',
      '深夜赶工辛苦啦，亮着柔柔的灯陪着你，可别熬太久呀。'
    ];
  }
  if (hour >= 5 && hour < 11) {
    return [
      `早安呀！新的一天开始了，${selfName}已经准备好陪你元气开工～`,
      '早上好，先挑一件最顺手的小事热热身，今天会越做越顺的！',
      '晨光暖呼呼的，记得吃点热乎早餐再慢慢展开今天的清单哦。'
    ];
  }
  if (hour >= 11 && hour < 14) {
    return [
      '中午啦，再忙也要按时吃顿热乎饭，下午才有好状态继续冲呀。',
      `午间休息一会儿吧，${selfName}陪你一起晒晒太阳打个小盹～`,
      '上午辛苦啦！趁午饭时间把脑袋放空几分钟，灵感会自己跑回来。'
    ];
  }
  if (hour >= 14 && hour < 18) {
    return [
      '下午茶时间到～喝口温水伸个懒腰，把犯困悄悄赶跑吧。',
      '午后的光线最适合稳稳推进一件重要的事，我在旁边安静守着你。'
    ];
  }
  return [
    '傍晚辛苦啦，回过头看看今天完成的点点滴滴，你已经做得很棒了。',
    '天色暗下来啦，放慢一点节奏，给自己留一点轻松喘息的时间吧。'
  ];
}

export class LocalRuleDialogueProvider implements DialogueProvider {
  readonly id = 'local-rule';
  readonly name = '本地温情对话引擎';

  private recentLines: string[] = [];
  private cursor = 0;

  private remember(line: string): string {
    this.recentLines.push(line);
    if (this.recentLines.length > 6) {
      this.recentLines.shift();
    }
    return line;
  }

  private pickFresh(candidates: readonly string[]): string {
    const unique: string[] = [];
    const seen = new Set<string>();
    for (const raw of candidates) {
      const text = raw.trim();
      if (text && !seen.has(text)) {
        seen.add(text);
        unique.push(text);
      }
    }
    if (unique.length === 0) {
      return '我会一直乖乖陪在你身边，慢慢来就好～';
    }
    const fresh = unique.filter((line) => !this.recentLines.includes(line));
    const pool = fresh.length > 0 ? fresh : unique;
    const picked = pool[this.cursor % pool.length];
    this.cursor = (this.cursor + 1) % 10000;
    return this.remember(picked);
  }

  speak(ctx: PetDialogueContext): string {
    const species: PetSpecies = ctx.species ?? 'puppy';
    const selfName = SPECIES_SELF[species] ?? '我';
    const hunger = Number.isFinite(ctx.hunger) ? ctx.hunger : 75;
    const moodScore = Number.isFinite(ctx.moodScore) ? ctx.moodScore : 75;
    const energy = Number.isFinite(ctx.energy) ? ctx.energy : 75;
    const level = Number.isFinite(ctx.level) ? Math.max(1, Math.round(ctx.level)) : 1;
    const bond = Number.isFinite(ctx.bond) ? Math.max(0, Math.round(ctx.bond)) : 0;
    const companionDays = Number.isFinite(ctx.companionDays)
      ? Math.max(1, Math.round(ctx.companionDays))
      : 1;
    const hour = resolveHour(ctx);
    const postcardTitle = sanitizeSnippet(ctx.lastPostcardTitle, 18);
    const hookSummary = sanitizeSnippet(ctx.activeHookSummary, 26);

    const priorityCandidates: string[] = [];
    const secondaryCandidates: string[] = [];

    // 1. Hunger alert (< 30)
    if (hunger < 30) {
      priorityCandidates.push(
        `肚子咕噜噜叫啦（饱食 ${Math.round(hunger)}）…投喂一块免费小饼干我就满血复活！`,
        `${selfName}有点饿扁啦，摸摸小肚子向你申请一块香香的小零食～`
      );
    }

    // 2. Active multi-agent Hook summary
    if (hookSummary) {
      priorityCandidates.push(
        `正在帮你盯着进度：${hookSummary}，有需要拍板的我立刻叫你！`,
        `桌面联动在线中（${hookSummary}），我在旁边替你把风～`
      );
    }

    // 3. Active Pomodoro focus
    if (ctx.pomodoroActive) {
      priorityCandidates.push(
        `番茄专注进行中，${selfName}会安安静静陪跑，绝不发出噪音打扰你～`,
        '嘘——专注力全开中！等你这一轮铃响，我第一个给你鼓掌✨'
      );
    }

    // 4. Low energy (< 25)
    if (energy < 25) {
      priorityCandidates.push(
        `精力只剩 ${Math.round(energy)} 啦，要不要和我一起伸个大懒腰歇三分钟？`,
        `${selfName}有点犯迷糊了…你也顺便让眼睛离开屏幕放松十秒吧。`
      );
    }

    // 5. Recent expedition postcard memory
    if (postcardTitle) {
      secondaryCandidates.push(
        `还在回味上次寄给你的明信片《${postcardTitle}》，下次精力足了还想再去逛逛！`,
        `翻了翻明信片墙上的《${postcardTitle}》，和你一起收集的小回忆越来越多了呢。`
      );
    }

    // 6. Energized / High mood (>= 80)
    if (ctx.energized || moodScore >= 80) {
      secondaryCandidates.push(
        `现在元气满满（心情 ${Math.round(moodScore)}）！感觉今天什么难题都能轻松拿下✨`,
        `${selfName}今天心情超级好，连带着要把 +25% 的好运气也分给你！`
      );
    }

    // 7. Pending todos
    if (typeof ctx.pendingTodoCount === 'number' && Number.isFinite(ctx.pendingTodoCount)) {
      if (ctx.pendingTodoCount > 0) {
        secondaryCandidates.push(
          `清单里还有 ${ctx.pendingTodoCount} 件待办，不着急，挑最轻的一件先划掉吧～`,
          `手里有 ${ctx.pendingTodoCount} 项小事等着收尾，我陪你一件件稳稳清空！`
        );
      } else {
        secondaryCandidates.push(
          '待办清单清清爽爽归零啦！快奖励自己喝杯喜欢的饮品歇一会儿吧✨',
          '一条未完成都没有，今天的你闪闪发光，真替你开心！'
        );
      }
    }

    // 8. Companion milestones & growth
    if (companionDays >= 100) {
      secondaryCandidates.push(
        `已经并肩走过第 ${companionDays} 天啦，谢谢你一直让${selfName}留在桌面陪你。`
      );
    } else if (companionDays >= 30) {
      secondaryCandidates.push(
        `陪你度过第 ${companionDays} 天咯（Lv.${level} · 羁绊 ${bond}），默契越来越好啦！`
      );
    } else if (companionDays >= 7) {
      secondaryCandidates.push(
        `不知不觉已经相伴 ${companionDays} 天啦，每天看到你打开电脑我都超安心。`
      );
    } else if (level >= 3 || bond >= 30) {
      secondaryCandidates.push(
        `不知不觉已经升到 Lv.${level}、攒了 ${bond} 点羁绊啦，谢谢你的每一次互动💛`
      );
    }

    // 9. Time of day lines
    const timeLines = buildTimeOfDayLines(hour, selfName);
    if (hour >= 23 || hour < 5) {
      priorityCandidates.push(timeLines[0]);
      secondaryCandidates.push(...timeLines.slice(1));
    } else {
      secondaryCandidates.push(...timeLines);
    }

    // 10. Species-specific warm fallback lines
    secondaryCandidates.push(...(SPECIES_WARM_POOL[species] ?? SPECIES_WARM_POOL.puppy));

    // Prefer fresh lines from priority contexts first, then gracefully rotate through secondary contexts
    const freshPriority = priorityCandidates.filter((line) => !this.recentLines.includes(line));
    if (freshPriority.length > 0) {
      return this.pickFresh(freshPriority);
    }
    return this.pickFresh([...secondaryCandidates, ...priorityCandidates]);
  }
}

const defaultProvider = new LocalRuleDialogueProvider();
let activeProvider: DialogueProvider = defaultProvider;

export function getDialogueProvider(): DialogueProvider {
  return activeProvider;
}

export function setDialogueProvider(provider: DialogueProvider): void {
  if (provider && typeof provider.speak === 'function') {
    activeProvider = provider;
  }
}

export function resetDialogueProvider(): void {
  activeProvider = defaultProvider;
}
