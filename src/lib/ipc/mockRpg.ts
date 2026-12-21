import {
  EVENT_PET_RPG_CHANGED,
  type MysteryBoxRewardDto,
  type NoteDto,
  type PetCatalogDto,
  type PetCatalogItemDto,
  type PetRpgStateDto
} from './types';
import {
  emitMockEvent,
  mockCreateNote,
  mockListNotes,
  mockToggleNoteDone
} from './mock';

const RPG_STORAGE_KEY = 'zmemo.preview.pet_rpg.v1';
let mockPomodoroTimer: ReturnType<typeof setTimeout> | null = null;

function buildMockPetCatalogItems(): PetCatalogItemDto[] {
  return [
    {
      id: 'snack_fish_crisp',
      name: '小鱼干脆饼',
      category: 'snack',
      price: 18,
      icon: '🐟',
      description: '香脆不油腻，迅速补充饱食度并提升一点好感。',
      hungerDelta: 22,
      moodDelta: 8,
      energyDelta: 4,
      bondDelta: 3,
      maxOwned: 99
    },
    {
      id: 'snack_salmon_can',
      name: '三文鱼鲜肉罐',
      category: 'snack',
      price: 42,
      icon: '🥫',
      description: '豪华主食罐头，饱食与心情双双拉满，元气满满！',
      hungerDelta: 42,
      moodDelta: 18,
      energyDelta: 10,
      bondDelta: 8,
      maxOwned: 99
    },
    {
      id: 'snack_berry_souffle',
      name: '草莓云朵舒芙蕾',
      category: 'snack',
      price: 32,
      icon: '🍰',
      description: '蓬松绵软的下午茶点心，特别讨宠物欢心。',
      hungerDelta: 16,
      moodDelta: 26,
      energyDelta: 12,
      bondDelta: 6,
      maxOwned: 99
    },
    {
      id: 'snack_honey_jelly',
      name: '元气蜂蜜冻',
      category: 'snack',
      price: 26,
      icon: '🍯',
      description: '清甜补精力，加班陪跑后的最佳小奖励。',
      hungerDelta: 12,
      moodDelta: 10,
      energyDelta: 28,
      bondDelta: 4,
      maxOwned: 99
    },
    {
      id: 'prop_yarn_basket',
      name: '毛线球小竹篮',
      category: 'prop',
      price: 80,
      icon: '🧶',
      description: '摆在桌面角落的毛线篮，陪伴气氛更温馨。',
      hungerDelta: 0,
      moodDelta: 6,
      energyDelta: 0,
      bondDelta: 5,
      maxOwned: 1
    },
    {
      id: 'prop_warm_lamp',
      name: '迷你暖光小夜灯',
      category: 'prop',
      price: 120,
      icon: '🛋️',
      description: '深夜写代码或整理清单时，散发柔和暖光陪伴。',
      hungerDelta: 0,
      moodDelta: 10,
      energyDelta: 6,
      bondDelta: 8,
      maxOwned: 1
    },
    {
      id: 'prop_sakura_cushion',
      name: '软绵樱花坐垫',
      category: 'prop',
      price: 150,
      icon: '🌸',
      description: '让宠物小憩时更快恢复精力，元气状态更持久。',
      hungerDelta: 0,
      moodDelta: 12,
      energyDelta: 10,
      bondDelta: 10,
      maxOwned: 1
    },
    {
      id: 'auto_smart_bowl',
      name: '定时自动喂食碗',
      category: 'automation',
      price: 260,
      icon: '🥣',
      description: '忙碌时自动投喂基础小饼干，保持基础饱食不掉线。',
      hungerDelta: 0,
      moodDelta: 5,
      energyDelta: 5,
      bondDelta: 12,
      maxOwned: 1
    },
    {
      id: 'auto_solar_pad',
      name: '阳光充能小地毯',
      category: 'automation',
      price: 360,
      icon: '☀️',
      description: '静止小憩也能缓慢积攒行为充能与小鱼干。',
      hungerDelta: 0,
      moodDelta: 8,
      energyDelta: 12,
      bondDelta: 15,
      maxOwned: 1
    }
  ];
}

function createInitialMockRpgState(): PetRpgStateDto {
  return {
    schemaVersion: 1,
    level: 2,
    xp: 45,
    xpForNextLevel: 120,
    bond: 38,
    coins: 160,
    hunger: 74,
    moodScore: 86,
    energized: true,
    energy: 82,
    chargeProgress: 260,
    chargeCycleTarget: 500,
    boxCycleProgress: 1850,
    boxCycleTarget: 3000,
    pendingBoxes: 1,
    inventory: {
      snack_fish_crisp: 2
    },
    activeProps: [],
    pomodoro: {
      active: false,
      durationMinutes: 25,
      startedAtMs: 0,
      endsAtMs: 0,
      noteId: null,
      noteTitle: null,
      justCompletedNoteId: null,
      justCompletedNoteTitle: null
    },
    totalPomodoroMinutes: 50,
    totalPomodoroCount: 2,
    totalBoxesOpened: 1
  };
}

function clampRpgStat(v: number): number {
  return Math.max(0, Math.min(100, Math.round(v)));
}

function applyMockXp(state: PetRpgStateDto, gainedXp: number): void {
  let xp = state.xp + Math.max(0, Math.round(gainedXp));
  let level = Math.max(1, state.level);
  let target = Math.max(60, state.xpForNextLevel || level * 60);
  while (xp >= target) {
    xp -= target;
    level += 1;
    target = Math.round(60 + level * 40);
  }
  state.level = level;
  state.xp = xp;
  state.xpForNextLevel = target;
}

function syncMockEnergized(state: PetRpgStateDto): void {
  state.hunger = clampRpgStat(state.hunger);
  state.moodScore = clampRpgStat(state.moodScore);
  state.energy = clampRpgStat(state.energy);
  state.energized = state.moodScore >= 75 && state.hunger >= 50;
}

function settleMockPomodoroCompletion(state: PetRpgStateDto): void {
  const mins = Math.max(1, state.pomodoro.durationMinutes || 25);
  const completedNoteId = state.pomodoro.noteId;
  const completedNoteTitle = state.pomodoro.noteTitle;
  const mult = state.energized ? 1.25 : 1;
  state.coins += Math.round((12 + mins * 1.2) * mult);
  applyMockXp(state, Math.round((18 + mins * 1.5) * mult));
  state.bond += Math.max(3, Math.round(mins / 8));
  state.moodScore = clampRpgStat(state.moodScore + 10);
  state.energy = clampRpgStat(state.energy - 6);
  state.totalPomodoroMinutes += mins;
  state.totalPomodoroCount += 1;
  state.pomodoro = {
    active: false,
    durationMinutes: mins,
    startedAtMs: 0,
    endsAtMs: 0,
    noteId: null,
    noteTitle: null,
    justCompletedNoteId: completedNoteId,
    justCompletedNoteTitle: completedNoteTitle
  };
  syncMockEnergized(state);
}

function readMockRpgState(): PetRpgStateDto {
  let state: PetRpgStateDto;
  if (typeof window !== 'undefined') {
    try {
      const raw = window.localStorage.getItem(RPG_STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw) as Partial<PetRpgStateDto>;
        const base = createInitialMockRpgState();
        state = {
          ...base,
          ...parsed,
          inventory:
            parsed.inventory && typeof parsed.inventory === 'object' ? { ...parsed.inventory } : base.inventory,
          activeProps: Array.isArray(parsed.activeProps) ? [...parsed.activeProps] : base.activeProps,
          pomodoro:
            parsed.pomodoro && typeof parsed.pomodoro === 'object'
              ? { ...base.pomodoro, ...parsed.pomodoro }
              : base.pomodoro
        };
      } else {
        state = createInitialMockRpgState();
      }
    } catch {
      state = createInitialMockRpgState();
    }
  } else {
    state = createInitialMockRpgState();
  }

  if (state.pomodoro.active && state.pomodoro.endsAtMs > 0 && Date.now() >= state.pomodoro.endsAtMs) {
    settleMockPomodoroCompletion(state);
    persistMockRpgState(state);
  }
  syncMockEnergized(state);
  return state;
}

function persistMockRpgState(state: PetRpgStateDto): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(RPG_STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Ignore storage quota errors
  }
}

function cloneRpgState(state: PetRpgStateDto): PetRpgStateDto {
  return {
    ...state,
    inventory: { ...state.inventory },
    activeProps: [...state.activeProps],
    pomodoro: { ...state.pomodoro }
  };
}

export async function mockGetPetRpgState(): Promise<PetRpgStateDto> {
  return cloneRpgState(readMockRpgState());
}

export async function mockGetPetCatalog(): Promise<PetCatalogDto> {
  return { items: buildMockPetCatalogItems() };
}

export async function mockPetFeedItem(itemId: string | null): Promise<PetRpgStateDto> {
  const state = readMockRpgState();
  if (!itemId) {
    state.hunger = clampRpgStat(state.hunger + 12);
    state.moodScore = clampRpgStat(state.moodScore + 4);
    state.bond += 1;
    applyMockXp(state, 6);
  } else {
    const item = buildMockPetCatalogItems().find((it) => it.id === itemId);
    if (!item) {
      throw new Error(`未找到商品：${itemId}`);
    }
    const owned = state.inventory[itemId] ?? 0;
    if (owned <= 0) {
      throw new Error(`库存不足：${item.name}`);
    }
    state.inventory[itemId] = owned - 1;
    if (state.inventory[itemId] <= 0) {
      delete state.inventory[itemId];
    }
    state.hunger = clampRpgStat(state.hunger + item.hungerDelta);
    state.moodScore = clampRpgStat(state.moodScore + item.moodDelta);
    state.energy = clampRpgStat(state.energy + item.energyDelta);
    state.bond += item.bondDelta;
    applyMockXp(state, 12 + item.bondDelta * 2);
  }
  syncMockEnergized(state);
  persistMockRpgState(state);
  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}

export async function mockPetBuyItem(itemId: string): Promise<PetRpgStateDto> {
  const state = readMockRpgState();
  const item = buildMockPetCatalogItems().find((it) => it.id === itemId);
  if (!item) {
    throw new Error(`未找到商品：${itemId}`);
  }
  const owned = state.inventory[itemId] ?? 0;
  if (item.maxOwned > 0 && owned >= item.maxOwned) {
    throw new Error(`已达到持有上限：${item.name}`);
  }
  if (state.coins < item.price) {
    throw new Error('小鱼干不足，先专注或互动攒一点吧');
  }
  state.coins -= item.price;
  state.inventory[itemId] = owned + 1;
  if ((item.category === 'prop' || item.category === 'automation') && !state.activeProps.includes(itemId)) {
    state.activeProps.push(itemId);
    state.moodScore = clampRpgStat(state.moodScore + item.moodDelta);
    state.energy = clampRpgStat(state.energy + item.energyDelta);
    state.bond += item.bondDelta;
  }
  syncMockEnergized(state);
  persistMockRpgState(state);
  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}

export async function mockPetOpenMysteryBox(): Promise<MysteryBoxRewardDto> {
  const state = readMockRpgState();
  if (state.pendingBoxes <= 0) {
    throw new Error('当前没有待开启的惊喜盲盒');
  }
  state.pendingBoxes -= 1;
  state.totalBoxesOpened += 1;
  const snacks = buildMockPetCatalogItems().filter((it) => it.category === 'snack');
  const roll = state.totalBoxesOpened % 3;
  let coinsAdded = 0;
  let itemId: string | null = null;
  let itemName: string | null = null;
  let rewardLabel = '';

  if (roll === 0) {
    coinsAdded = 45;
    state.coins += coinsAdded;
    rewardLabel = `闪亮小鱼干袋 +${coinsAdded}`;
  } else {
    const picked = snacks[state.totalBoxesOpened % snacks.length];
    coinsAdded = 15;
    state.coins += coinsAdded;
    itemId = picked.id;
    itemName = picked.name;
    state.inventory[picked.id] = (state.inventory[picked.id] ?? 0) + 1;
    rewardLabel = `${picked.icon} ${picked.name} ×1 + ${coinsAdded} 小鱼干`;
  }

  applyMockXp(state, 15);
  state.moodScore = clampRpgStat(state.moodScore + 6);
  syncMockEnergized(state);
  persistMockRpgState(state);
  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return {
    rewardLabel,
    coinsAdded,
    itemId,
    itemName,
    state: snapshot
  };
}

export async function mockPetStartPomodoro(
  minutes: number,
  noteId: string | null,
  noteTitle: string | null
): Promise<PetRpgStateDto> {
  const clampedMinutes = Math.max(1, Math.min(180, Math.round(Number(minutes) || 25)));
  const state = readMockRpgState();
  const now = Date.now();
  const endsAtMs = now + clampedMinutes * 60_000;
  state.pomodoro = {
    active: true,
    durationMinutes: clampedMinutes,
    startedAtMs: now,
    endsAtMs,
    noteId: noteId || null,
    noteTitle: noteTitle || null,
    justCompletedNoteId: null,
    justCompletedNoteTitle: null
  };
  persistMockRpgState(state);
  if (mockPomodoroTimer) {
    clearTimeout(mockPomodoroTimer);
    mockPomodoroTimer = null;
  }
  mockPomodoroTimer = setTimeout(() => {
    mockPomodoroTimer = null;
    const latest = readMockRpgState();
    if (latest.pomodoro.active && Date.now() >= latest.pomodoro.endsAtMs) {
      settleMockPomodoroCompletion(latest);
      persistMockRpgState(latest);
      emitMockEvent(EVENT_PET_RPG_CHANGED, cloneRpgState(latest));
    }
  }, clampedMinutes * 60_000 + 250);
  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}

export async function mockPetCancelPomodoro(): Promise<PetRpgStateDto> {
  if (mockPomodoroTimer) {
    clearTimeout(mockPomodoroTimer);
    mockPomodoroTimer = null;
  }
  const state = readMockRpgState();
  state.pomodoro = {
    ...state.pomodoro,
    active: false,
    startedAtMs: 0,
    endsAtMs: 0,
    noteId: null,
    noteTitle: null
  };
  persistMockRpgState(state);
  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}

export async function mockPetCompletePomodoroNote(): Promise<PetRpgStateDto> {
  const state = readMockRpgState();
  const targetNoteId = state.pomodoro.justCompletedNoteId;
  if (targetNoteId) {
    const notes = await mockListNotes({ includeArchived: true });
    const note = notes.find((n) => n.id === targetNoteId);
    if (note && !note.isDone) {
      await mockToggleNoteDone(targetNoteId);
    }
  }
  state.pomodoro = {
    ...state.pomodoro,
    justCompletedNoteId: null,
    justCompletedNoteTitle: null
  };
  persistMockRpgState(state);
  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}

export async function mockPetQuickNoteFromDrop(text: string): Promise<NoteDto> {
  const trimmed = text.trim();
  if (!trimmed) {
    throw new Error('拖入内容为空');
  }
  const lines = trimmed
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  const title = (lines[0] ?? trimmed).slice(0, 120);
  const content = lines.length > 1 ? lines.slice(1).join('\n') : '';
  return mockCreateNote({ title, content, groupId: null });
}
