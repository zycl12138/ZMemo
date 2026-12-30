import {
  EVENT_PET_HOOK_CHANGED,
  EVENT_PET_RPG_CHANGED,
  EVENT_PET_SIGNAL,
  type ActiveExpeditionDto,
  type AgentHookItemDto,
  type DetectedAgentHookDto,
  type ExpeditionRoutesDto,
  type ExpeditionRouteSummaryDto,
  type HookJumpResultDto,
  type MysteryBoxRewardDto,
  type NoteDto,
  type PetBackupExportDto,
  type PetBackupFileExportDto,
  type PetBackupSummaryDto,
  type PetCatalogDto,
  type PetCatalogItemDto,
  type PetHookStatusDto,
  type PetPostcardDto,
  type PetRpgStateDto,
  type ToggleLocalAgentHookResultDto
} from './types';
import {
  emitMockEvent,
  getMockActiveMicroEvent,
  getMockPetMemorySnapshot,
  mockCreateNote,
  mockGetPetAffection,
  mockGetSettings,
  mockListNotes,
  mockToggleNoteDone,
  mockUpdateSettings,
  restoreMockPetMemorySnapshot,
  setMockPetAffection,
  syncMockDesktopPetP1
} from './mock';

const RPG_STORAGE_KEY = 'zmemo.preview.pet_rpg.v1';
let mockPomodoroTimer: ReturnType<typeof setTimeout> | null = null;

function buildMockPetCatalogItems(): PetCatalogItemDto[] {
  return [
    {
      id: 'basic-biscuit',
      name: '基础小饼干',
      category: 'snack',
      price: 0,
      icon: '🍪',
      description: '永久免费的兜底口粮，随时都能喂饱小伙伴',
      hungerDelta: 25,
      moodDelta: 4,
      energyDelta: 0,
      bondDelta: 2,
      maxOwned: 99
    },
    {
      id: 'dried-fish',
      name: '小鱼干冻干',
      category: 'snack',
      price: 18,
      icon: '🐟',
      description: '酥脆鲜香的精选冻干，饱食与心情双双提升',
      hungerDelta: 35,
      moodDelta: 14,
      energyDelta: 5,
      bondDelta: 4,
      maxOwned: 99
    },
    {
      id: 'cream-puff',
      name: '奶油小泡芙',
      category: 'snack',
      price: 25,
      icon: '🧁',
      description: '甜甜软软的下午茶点心，轻松拉满元气好心情',
      hungerDelta: 28,
      moodDelta: 22,
      energyDelta: 6,
      bondDelta: 5,
      maxOwned: 99
    },
    {
      id: 'iced-coffee',
      name: '冰美式回神',
      category: 'snack',
      price: 30,
      icon: '🧋',
      description: '加班搭子的提神特饮，快速补充大量精力',
      hungerDelta: 10,
      moodDelta: 12,
      energyDelta: 35,
      bondDelta: 4,
      maxOwned: 99
    },
    {
      id: 'lucky-cookie',
      name: '幸运饼干',
      category: 'snack',
      price: 40,
      icon: '🥠',
      description: '藏着好运纸条的松脆饼干，大幅提升心情与亲密度',
      hungerDelta: 20,
      moodDelta: 28,
      energyDelta: 12,
      bondDelta: 8,
      maxOwned: 99
    },
    {
      id: 'prop-coffee-mug',
      name: '咖啡杯',
      category: 'prop',
      price: 80,
      icon: '☕',
      description: '摆在桌宠身旁的温热马克杯，陪你安心码字',
      hungerDelta: 0,
      moodDelta: 0,
      energyDelta: 0,
      bondDelta: 0,
      maxOwned: 1
    },
    {
      id: 'prop-mini-plant',
      name: '桌面小盆栽',
      category: 'prop',
      price: 110,
      icon: '🪴',
      description: '一抹清新绿意，护眼又解压的桌面小摆件',
      hungerDelta: 0,
      moodDelta: 0,
      energyDelta: 0,
      bondDelta: 0,
      maxOwned: 1
    },
    {
      id: 'prop-cardboard-box',
      name: '小纸箱',
      category: 'prop',
      price: 140,
      icon: '📦',
      description: '谁能拒绝一个刚好钻得进去的温暖快递箱呢',
      hungerDelta: 0,
      moodDelta: 0,
      energyDelta: 0,
      bondDelta: 0,
      maxOwned: 1
    },
    {
      id: 'prop-night-lamp',
      name: '暖光小夜灯',
      category: 'prop',
      price: 170,
      icon: '🛋️',
      description: '柔柔的暖黄光晕，深夜赶工也有温馨陪伴',
      hungerDelta: 0,
      moodDelta: 0,
      energyDelta: 0,
      bondDelta: 0,
      maxOwned: 1
    },
    {
      id: 'prop-story-book',
      name: '翻开的小书',
      category: 'prop',
      price: 200,
      icon: '📖',
      description: '放在身边的口袋故事书，增添安静书卷气息',
      hungerDelta: 0,
      moodDelta: 0,
      energyDelta: 0,
      bondDelta: 0,
      maxOwned: 1
    },
    {
      id: 'auto-feeder',
      name: '自动喂食器',
      category: 'automation',
      price: 320,
      icon: '🥣',
      description: '后期自动化设施：饱食<30 时自动投喂库存零食',
      hungerDelta: 0,
      moodDelta: 0,
      energyDelta: 0,
      bondDelta: 0,
      maxOwned: 1
    },
    {
      id: 'lucky-bonsai',
      name: '招财小盆栽',
      category: 'automation',
      price: 450,
      icon: '🌿',
      description: '后期自动化设施：在线每小时自动产 +3 小鱼干',
      hungerDelta: 0,
      moodDelta: 0,
      energyDelta: 0,
      bondDelta: 0,
      maxOwned: 1
    },
    {
      id: 'treasure-charm',
      name: '寻宝幸运符',
      category: 'automation',
      price: 580,
      icon: '🎐',
      description: '后期自动化设施：探险与盲盒稀有掉落+20%',
      hungerDelta: 0,
      moodDelta: 0,
      energyDelta: 0,
      bondDelta: 0,
      maxOwned: 1
    }
  ];
}

const MOCK_EXPEDITION_ROUTES: ExpeditionRouteSummaryDto[] = [
  {
    id: 'corner-bakery',
    name: '街角面包店',
    icon: '🥐',
    durationMinutes: 15,
    energyCost: 20,
    minCoins: 18,
    maxCoins: 32,
    description: '短途散步去闻刚出炉的黄油香，顺手带回热乎小点心与随手拍。'
  },
  {
    id: 'forest-bookshop',
    name: '森林旧书屋',
    icon: '🌲',
    durationMinutes: 30,
    energyCost: 35,
    minCoins: 36,
    maxCoins: 62,
    description: '穿过落叶小路去翻翻旧书，收藏治愈短句与安静午后见闻。'
  },
  {
    id: 'sunset-lighthouse',
    name: '海边日落灯塔',
    icon: '🌅',
    durationMinutes: 60,
    energyCost: 60,
    minCoins: 75,
    maxCoins: 120,
    description: '沿着海风吹拂的堤岸远行，偶遇稀有故事明信片与丰厚小鱼干。'
  }
];

const MOCK_POSTCARD_TEMPLATES: Record<string, { title: string; story: string }> = {
  'corner-bakery': {
    title: '刚出炉的黄油可颂香',
    story: '在街角面包店门口晒了会儿太阳，老板塞给我一小块酥脆边角料，回来路上一直忍不住哼小调。'
  },
  'forest-bookshop': {
    title: '夹在旧书里的银杏叶',
    story: '森林书屋的木窗透着斜阳，我在书架最底层发现了夹着金色银杏叶的笔记，顺手拍下来寄给你。'
  },
  'sunset-lighthouse': {
    title: '橘子汽水色的晚霞灯塔',
    story: '海风把云吹成了柔软的棉花糖，灯塔刚亮起第一盏暖灯，觉得今晚的你也一定会顺顺利利。'
  }
};

function createInitialMockRpgState(): PetRpgStateDto {
  const now = Date.now();
  return {
    schemaVersion: 1,
    level: 2,
    xp: 45,
    xpForNextLevel: 120,
    bond: 38,
    coins: 260,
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
      'dried-fish': 2,
      'prop-coffee-mug': 1
    },
    activeProps: ['prop-coffee-mug'],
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
    totalBoxesOpened: 1,
    activeExpedition: null,
    postcards: [
      {
        id: 'pc_preview_01',
        routeId: 'corner-bakery',
        routeName: '街角面包店',
        title: '刚出炉的黄油可颂香',
        story:
          '在街角面包店门口晒了会儿太阳，老板塞给我一小块酥脆边角料，回来路上一直忍不住哼小调。',
        icon: '🥐',
        coinsEarned: 24,
        bonusItemId: 'dried-fish',
        bonusItemName: '小鱼干冻干',
        createdAtMs: now - 7200_000
      }
    ],
    totalExpeditions: 1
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

function settleMockExpeditionIfReady(state: PetRpgStateDto): boolean {
  const active = state.activeExpedition;
  if (!active || Date.now() < active.endsAtMs) return false;
  const route =
    MOCK_EXPEDITION_ROUTES.find((r) => r.id === active.routeId) ?? MOCK_EXPEDITION_ROUTES[0];
  const tpl = MOCK_POSTCARD_TEMPLATES[route.id] ?? {
    title: `${route.name}的小纪念`,
    story: '出去转了一圈，带回了沿途收集的小惊喜。'
  };
  const baseCoins = Math.round((route.minCoins + route.maxCoins) / 2);
  const coinsEarned = state.energized ? Math.round(baseCoins * 1.25) : baseCoins;
  state.coins += coinsEarned;
  applyMockXp(state, Math.round(14 + route.durationMinutes * 0.6));
  state.bond += 4;
  state.moodScore = clampRpgStat(state.moodScore + 6);

  const hasCharm = (state.inventory['treasure-charm'] ?? 0) > 0;
  let bonusItemId: string | null = null;
  let bonusItemName: string | null = null;
  if (hasCharm || ((state.totalExpeditions ?? 0) % 2 === 0)) {
    const snacks = buildMockPetCatalogItems().filter((it) => it.category === 'snack' && it.price > 0);
    const picked = snacks[(state.totalExpeditions ?? 0) % snacks.length];
    if (picked) {
      bonusItemId = picked.id;
      bonusItemName = picked.name;
      state.inventory[picked.id] = (state.inventory[picked.id] ?? 0) + 1;
    }
  }

  const card: PetPostcardDto = {
    id: `pc_${Date.now().toString(36)}`,
    routeId: route.id,
    routeName: route.name,
    title: tpl.title,
    story: tpl.story,
    icon: route.icon,
    coinsEarned,
    bonusItemId,
    bonusItemName,
    createdAtMs: Date.now()
  };

  const prevCards = Array.isArray(state.postcards) ? state.postcards : [];
  state.postcards = [card, ...prevCards].slice(0, 100);
  state.totalExpeditions = (state.totalExpeditions ?? prevCards.length) + 1;
  state.activeExpedition = null;
  syncMockEnergized(state);
  syncMockDesktopPetP1({ expeditionActive: false });
  return true;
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
          activeProps: Array.isArray(parsed.activeProps) ? [...parsed.activeProps].slice(0, 2) : base.activeProps,
          pomodoro:
            parsed.pomodoro && typeof parsed.pomodoro === 'object'
              ? { ...base.pomodoro, ...parsed.pomodoro }
              : base.pomodoro,
          activeExpedition: parsed.activeExpedition ?? null,
          postcards: Array.isArray(parsed.postcards) ? [...parsed.postcards] : base.postcards,
          totalExpeditions:
            typeof parsed.totalExpeditions === 'number'
              ? parsed.totalExpeditions
              : Array.isArray(parsed.postcards)
                ? parsed.postcards.length
                : base.totalExpeditions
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

  let mutated = false;
  let justSettledPomodoro = false;
  if (state.pomodoro.active && state.pomodoro.endsAtMs > 0 && Date.now() >= state.pomodoro.endsAtMs) {
    settleMockPomodoroCompletion(state);
    justSettledPomodoro = true;
    mutated = true;
  }
  if (settleMockExpeditionIfReady(state)) {
    mutated = true;
  }
  syncMockEnergized(state);
  if (mutated) {
    persistMockRpgState(state);
  }
  if (justSettledPomodoro) {
    if (mockPomodoroTimer) {
      clearTimeout(mockPomodoroTimer);
      mockPomodoroTimer = null;
    }
    emitMockEvent(EVENT_PET_RPG_CHANGED, cloneRpgState(state));
    emitMockEvent(EVENT_PET_SIGNAL, { signal: 'pomodoro-completed' });
  }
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
    pomodoro: { ...state.pomodoro },
    activeExpedition: state.activeExpedition ? { ...state.activeExpedition } : null,
    postcards: Array.isArray(state.postcards) ? state.postcards.map((c) => ({ ...c })) : [],
    totalExpeditions: state.totalExpeditions ?? 0
  };
}

export async function mockGetPetRpgState(): Promise<PetRpgStateDto> {
  const state = readMockRpgState();
  syncMockDesktopPetP1({
    activeProps: [...state.activeProps],
    expeditionActive: Boolean(state.activeExpedition)
  });
  return cloneRpgState(state);
}

export async function mockGetPetCatalog(): Promise<PetCatalogDto> {
  return { items: buildMockPetCatalogItems() };
}

export async function mockPetFeedItem(itemId: string | null): Promise<PetRpgStateDto> {
  const state = readMockRpgState();
  if (!itemId || itemId === 'basic-biscuit') {
    state.hunger = clampRpgStat(state.hunger + 25);
    state.moodScore = clampRpgStat(state.moodScore + 4);
    state.bond += 2;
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
  if (item.category === 'prop' && !state.activeProps.includes(itemId) && state.activeProps.length < 2) {
    state.activeProps.push(itemId);
  }
  syncMockEnergized(state);
  persistMockRpgState(state);
  syncMockDesktopPetP1({ activeProps: [...state.activeProps] });
  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}

export async function mockPetToggleProp(propId: string): Promise<PetRpgStateDto> {
  const state = readMockRpgState();
  const item = buildMockPetCatalogItems().find((it) => it.id === propId && it.category === 'prop');
  if (!item) {
    throw new Error(`未找到桌面摆件：${propId}`);
  }
  if ((state.inventory[propId] ?? 0) <= 0) {
    throw new Error(`尚未拥有摆件：${item.name}`);
  }
  const idx = state.activeProps.indexOf(propId);
  if (idx >= 0) {
    state.activeProps.splice(idx, 1);
  } else {
    if (state.activeProps.length >= 2) {
      state.activeProps.shift();
    }
    state.activeProps.push(propId);
  }
  persistMockRpgState(state);
  syncMockDesktopPetP1({ activeProps: [...state.activeProps] });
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
  const snacks = buildMockPetCatalogItems().filter((it) => it.category === 'snack' && it.price > 0);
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
    readMockRpgState();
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

// ============================================================
// P1: Expeditions & Postcards
// ============================================================

export async function mockGetPetExpeditionRoutes(): Promise<ExpeditionRoutesDto> {
  return {
    routes: MOCK_EXPEDITION_ROUTES.map((r) => ({ ...r }))
  };
}

export async function mockPetStartExpedition(routeId: string): Promise<PetRpgStateDto> {
  const state = readMockRpgState();
  if (state.activeExpedition) {
    throw new Error('宠物正在探险途中，等它回来再出发吧');
  }
  const route = MOCK_EXPEDITION_ROUTES.find((r) => r.id === routeId);
  if (!route) {
    throw new Error(`未找到探险路线：${routeId}`);
  }
  if (state.hunger < 25) {
    throw new Error('饱食度不足 25，先喂点零食再出发吧');
  }
  if (state.energy < route.energyCost) {
    throw new Error(`精力不足 ${route.energyCost}，先休息一会儿再出发`);
  }
  const now = Date.now();
  const active: ActiveExpeditionDto = {
    routeId: route.id,
    routeName: route.name,
    icon: route.icon,
    durationMinutes: route.durationMinutes,
    startedAtMs: now,
    endsAtMs: now + route.durationMinutes * 60_000
  };
  state.energy = clampRpgStat(state.energy - route.energyCost);
  state.activeExpedition = active;
  syncMockEnergized(state);
  persistMockRpgState(state);
  syncMockDesktopPetP1({ expeditionActive: true });
  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}

export async function mockPetSettleExpedition(): Promise<PetRpgStateDto> {
  const state = readMockRpgState();
  const settled = settleMockExpeditionIfReady(state);
  if (settled) {
    persistMockRpgState(state);
  }
  const snapshot = cloneRpgState(state);
  if (settled) {
    emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  }
  return snapshot;
}

// ============================================================
// P1: Multi-Agent Concurrent Hook (Pure In-Memory Mock)
// ============================================================

const mockHookAgents = new Map<string, AgentHookItemDto>();

function hookStatePriority(state: string): number {
  switch (state) {
    case 'needs_attention':
      return 5;
    case 'error':
      return 4;
    case 'success':
      return 3;
    case 'coding':
    case 'running':
    case 'thinking':
      return 2;
    default:
      return 1;
  }
}

async function buildMockHookStatus(): Promise<PetHookStatusDto> {
  const now = Date.now();
  for (const [id, item] of mockHookAgents.entries()) {
    if (item.expiresAtMs <= now) {
      mockHookAgents.delete(id);
    }
  }
  const settings = await mockGetSettings();
  const enabled = Boolean(settings.petHookEnabled);
  const port = settings.petHookPort ?? 47891;
  const token = settings.petHookToken ?? 'zmemo-preview-token-8a2f';

  const activeAgents = Array.from(mockHookAgents.values())
    .sort((a, b) => {
      const diff = hookStatePriority(b.state) - hookStatePriority(a.state);
      return diff !== 0 ? diff : b.updatedAtMs - a.updatedAtMs;
    })
    .map((item) => ({ ...item }));

  let primaryState: string | null = null;
  let summary: string | null = null;
  if (activeAgents.length > 0) {
    const top = activeAgents[0];
    primaryState = top.state;
    const others = activeAgents.length - 1;
    const suffix = others > 0 ? ` · 另有 ${others} 个` : '';
    const detail = top.note ? ` ${top.note}` : '';
    summary = `[${top.label}]${detail}${suffix}`.trim();
  }

  return {
    enabled,
    running: enabled,
    port,
    token,
    activeAgents,
    primaryState,
    summary
  };
}

export async function mockGetPetHookStatus(): Promise<PetHookStatusDto> {
  return buildMockHookStatus();
}

export async function mockPetClearHookAgent(agentId: string | null): Promise<PetHookStatusDto> {
  if (!agentId) {
    mockHookAgents.clear();
  } else {
    mockHookAgents.delete(agentId);
  }
  const status = await buildMockHookStatus();
  syncMockDesktopPetP1({
    hookState: status.primaryState,
    hookSummary: status.summary
  });
  emitMockEvent(EVENT_PET_HOOK_CHANGED, status);
  return status;
}

export async function mockPetTestHookEvent(
  agentId: string,
  label: string,
  state: string,
  note: string | null
): Promise<PetHookStatusDto> {
  const cleanId = agentId.trim() || 'demo-agent';
  const cleanLabel = label.trim() || cleanId;
  const cleanState = state.trim().toLowerCase() || 'coding';
  if (cleanState === 'idle') {
    mockHookAgents.delete(cleanId);
  } else {
    const now = Date.now();
    if (!mockHookAgents.has(cleanId) && mockHookAgents.size >= 16) {
      const oldestKey = mockHookAgents.keys().next().value;
      if (oldestKey) mockHookAgents.delete(oldestKey);
    }
    mockHookAgents.set(cleanId, {
      agentId: cleanId,
      label: cleanLabel,
      state: cleanState,
      note: note ? note.trim().slice(0, 28) : null,
      updatedAtMs: now,
      expiresAtMs: now + 600_000
    });
  }
  const status = await buildMockHookStatus();
  syncMockDesktopPetP1({
    hookState: status.primaryState,
    hookSummary: status.summary
  });
  emitMockEvent(EVENT_PET_HOOK_CHANGED, status);
  return status;
}

export async function mockPetJumpToHookAgent(agentId: string | null): Promise<HookJumpResultDto> {
  const status = await buildMockHookStatus();
  const target = agentId
    ? status.activeAgents.find((a) => a.agentId === agentId)
    : status.activeAgents[0];
  if (!target) {
    return {
      jumped: false,
      targetName: null,
      fallbackToHub: true,
      message: '未找到活跃的外部 Agent'
    };
  }
  return {
    jumped: true,
    targetName: target.sourceApp || target.label,
    fallbackToHub: false,
    message: `已切换到 ${target.sourceApp || target.label}`
  };
}

const mockLocalAgents: DetectedAgentHookDto[] = [
  {
    id: 'claude',
    name: 'Claude Code',
    installed: true,
    hookEnabled: false,
    configPath: '~/.claude/settings.json',
    note: null
  },
  {
    id: 'codex',
    name: 'Codex',
    installed: true,
    hookEnabled: false,
    configPath: '~/.codex/config.toml',
    note: '任务完成时自动通知'
  },
  {
    id: 'antigravity',
    name: 'Antigravity',
    installed: true,
    hookEnabled: false,
    configPath: '~/.gemini/config/hooks.json',
    note: null
  },
  {
    id: 'workbuddy',
    name: 'WorkBuddy',
    installed: true,
    hookEnabled: false,
    configPath: '~/.workbuddy/settings.json',
    note: null
  }
];

export async function mockPetScanLocalAgents(): Promise<DetectedAgentHookDto[]> {
  return mockLocalAgents.map((agent) => ({ ...agent }));
}

export async function mockPetToggleLocalAgentHook(
  agentId: string,
  enabled: boolean
): Promise<ToggleLocalAgentHookResultDto> {
  const normalized = agentId.trim();
  const target = mockLocalAgents.find((agent) => agent.id === normalized);
  if (!target) {
    throw new Error(`未检测到本机 Agent：${normalized || agentId}`);
  }

  target.hookEnabled = Boolean(enabled);

  const prevSettings = await mockGetSettings();
  const wasListenerEnabled = Boolean(prevSettings.petHookEnabled);
  const anyEnabled = mockLocalAgents.some((agent) => agent.hookEnabled);

  let autoToggledListener: 'started' | 'stopped' | null = null;
  if (target.hookEnabled && !wasListenerEnabled) {
    await mockUpdateSettings({ petHookEnabled: true });
    autoToggledListener = 'started';
  } else if (!target.hookEnabled && !anyEnabled) {
    mockHookAgents.clear();
    if (wasListenerEnabled) {
      await mockUpdateSettings({ petHookEnabled: false });
      autoToggledListener = 'stopped';
    }
  }

  const hookStatus = await buildMockHookStatus();
  syncMockDesktopPetP1({
    hookState: hookStatus.primaryState,
    hookSummary: hookStatus.summary
  });
  emitMockEvent(EVENT_PET_HOOK_CHANGED, hookStatus);

  return {
    agents: mockLocalAgents.map((agent) => ({ ...agent })),
    hookStatus,
    autoToggledListener
  };
}

// ============================================================
// P2: Micro-Event Claim & Pet Save Backup / Restore (Mock)
// ============================================================

const MOCK_MAX_BACKUP_BYTES = 512 * 1024;

function isPlainRecord(raw: unknown): raw is Record<string, unknown> {
  return Boolean(raw && typeof raw === 'object' && !Array.isArray(raw));
}

function utf8ByteLength(text: string): number {
  if (typeof TextEncoder !== 'undefined') {
    return new TextEncoder().encode(text).length;
  }
  return text.length * 2;
}

function stripPomodoroNoteFields(
  pomo: PetRpgStateDto['pomodoro']
): PetRpgStateDto['pomodoro'] {
  return {
    active: false,
    durationMinutes: Math.max(1, Math.min(180, Math.round(Number(pomo.durationMinutes) || 25))),
    startedAtMs: 0,
    endsAtMs: 0,
    noteId: null,
    noteTitle: null,
    justCompletedNoteId: null,
    justCompletedNoteTitle: null
  };
}

export async function mockPetClaimMicroEvent(eventId: string): Promise<PetRpgStateDto> {
  const cleanId = eventId.trim();
  if (!cleanId) {
    throw new Error('无效的微事件 ID');
  }
  const state = readMockRpgState();
  const active = getMockActiveMicroEvent();
  const baseReward =
    active && active.id === cleanId && Number.isFinite(active.coinReward) && active.coinReward > 0
      ? Math.round(active.coinReward)
      : 8;
  const reward = state.energized ? Math.round(baseReward * 1.25) : baseReward;

  state.coins += reward;
  state.bond += 1;
  state.moodScore = clampRpgStat(state.moodScore + 4);
  applyMockXp(state, 6);
  syncMockEnergized(state);
  persistMockRpgState(state);
  syncMockDesktopPetP1({ activeMicroEvent: null });

  const snapshot = cloneRpgState(state);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}

function buildMockBackupFileName(date: Date = new Date()): string {
  const pad = (n: number): string => String(n).padStart(2, '0');
  const stamp = `${date.getFullYear()}${pad(date.getMonth() + 1)}${pad(date.getDate())}-${pad(date.getHours())}${pad(date.getMinutes())}${pad(date.getSeconds())}`;
  return `zmemo-pet-backup-${stamp}.json`;
}

export async function mockPetExportBackup(): Promise<PetBackupExportDto> {
  const state = readMockRpgState();
  const sanitizedRpg = cloneRpgState(state);
  sanitizedRpg.pomodoro = stripPomodoroNoteFields(sanitizedRpg.pomodoro);
  const memory = getMockPetMemorySnapshot();
  const petAffection = await mockGetPetAffection();
  const postcards = Array.isArray(sanitizedRpg.postcards) ? sanitizedRpg.postcards : [];
  const speciesCount = Object.keys(memory.pets ?? {}).length;
  const summary: PetBackupSummaryDto = {
    level: sanitizedRpg.level,
    bond: sanitizedRpg.bond,
    coins: sanitizedRpg.coins,
    postcardsCount: postcards.length,
    companionSpeciesCount: speciesCount
  };
  const payload = {
    schemaVersion: 1,
    kind: 'zmemo-pet-backup',
    exportedAtMs: Date.now(),
    petRpg: sanitizedRpg,
    petMemory: memory,
    petAffection
  };
  return {
    json: JSON.stringify(payload, null, 2),
    fileName: buildMockBackupFileName(),
    summary
  };
}

export async function mockPetSaveBackupFile(): Promise<PetBackupFileExportDto> {
  const exported = await mockPetExportBackup();
  return {
    filePath: `~/Downloads/${exported.fileName}`,
    fileName: exported.fileName,
    summary: exported.summary
  };
}

export async function mockPetImportBackup(json: string): Promise<PetRpgStateDto> {
  const trimmed = json.trim();
  if (!trimmed) {
    throw new Error('存档内容为空，请粘贴或选择有效的 JSON 备份文件');
  }
  if (utf8ByteLength(trimmed) > MOCK_MAX_BACKUP_BYTES) {
    throw new Error('存档内容超过 512 KB 上限，请确认选择了正确的宠物备份文件');
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(trimmed);
  } catch {
    throw new Error('JSON 格式有误，请检查存档文件是否完整');
  }
  if (!isPlainRecord(parsed)) {
    throw new Error('存档格式不正确，必须是合法的宠物备份 JSON 对象');
  }
  if (parsed.kind !== 'zmemo-pet-backup') {
    throw new Error('存档类型不匹配，请使用 ZMemo 导出的宠物备份文件');
  }
  if (parsed.schemaVersion !== 1) {
    throw new Error('不支持的备份版本号（仅支持 schemaVersion: 1）');
  }

  const rawRpgUnknown = parsed.petRpg;
  if (!isPlainRecord(rawRpgUnknown) || Object.keys(rawRpgUnknown).length === 0) {
    throw new Error('未在 JSON 中找到有效的 petRpg 存档数据');
  }
  if (rawRpgUnknown.schemaVersion !== 1) {
    throw new Error('存档中的 petRpg.schemaVersion 无效（须为 1）');
  }
  const rawRpg = rawRpgUnknown as Partial<PetRpgStateDto>;
  if (
    typeof rawRpg.level !== 'number' ||
    !Number.isFinite(rawRpg.level) ||
    rawRpg.level < 1 ||
    typeof rawRpg.coins !== 'number' ||
    !Number.isFinite(rawRpg.coins) ||
    rawRpg.coins < 0 ||
    typeof rawRpg.bond !== 'number' ||
    !Number.isFinite(rawRpg.bond) ||
    rawRpg.bond < 0 ||
    typeof rawRpg.hunger !== 'number' ||
    !Number.isFinite(rawRpg.hunger) ||
    typeof rawRpg.moodScore !== 'number' ||
    !Number.isFinite(rawRpg.moodScore) ||
    typeof rawRpg.energy !== 'number' ||
    !Number.isFinite(rawRpg.energy)
  ) {
    throw new Error('存档中的 petRpg 缺少有效的核心数字字段（等级/羁绊/小鱼干/饱食/心情/精力）');
  }
  if (rawRpg.postcards !== undefined && !Array.isArray(rawRpg.postcards)) {
    throw new Error('存档中的明信片数据格式无效');
  }
  if (parsed.petMemory !== undefined && parsed.petMemory !== null) {
    if (!isPlainRecord(parsed.petMemory) || parsed.petMemory.version !== 1) {
      throw new Error('存档中的 petMemory 格式或版本号无效（须为 version: 1）');
    }
  }

  const base = createInitialMockRpgState();
  const level = Math.max(1, Math.floor(rawRpg.level));
  const xpForNextLevel = Math.max(
    60,
    Math.floor(Number(rawRpg.xpForNextLevel) || Math.round(60 + level * 40))
  );
  const clampedXp = Math.max(0, Math.min(xpForNextLevel - 1, Math.floor(Number(rawRpg.xp) || 0)));

  const sanitizedInventory: Record<string, number> = {};
  if (isPlainRecord(rawRpg.inventory)) {
    for (const [key, val] of Object.entries(rawRpg.inventory)) {
      const qty = Math.max(0, Math.floor(Number(val) || 0));
      if (key.trim() && qty > 0) {
        sanitizedInventory[key.trim()] = Math.min(999, qty);
      }
    }
  }
  const sanitizedProps = Array.isArray(rawRpg.activeProps)
    ? rawRpg.activeProps
        .filter((id): id is string => typeof id === 'string' && id.trim().length > 0)
        .slice(0, 2)
    : [];
  const sanitizedPostcards: PetPostcardDto[] = Array.isArray(rawRpg.postcards)
    ? rawRpg.postcards
        .filter((item): item is PetPostcardDto =>
          Boolean(item && typeof item === 'object' && typeof item.id === 'string')
        )
        .slice(0, 100)
        .map((c) => ({ ...c }))
    : [];

  const nextState: PetRpgStateDto = {
    ...base,
    schemaVersion: 1,
    level,
    xp: clampedXp,
    xpForNextLevel,
    bond: Math.max(0, Math.floor(rawRpg.bond)),
    coins: Math.max(0, Math.floor(rawRpg.coins)),
    hunger: clampRpgStat(typeof rawRpg.hunger === 'number' ? rawRpg.hunger : 80),
    moodScore: clampRpgStat(typeof rawRpg.moodScore === 'number' ? rawRpg.moodScore : 80),
    energized: false,
    energy: clampRpgStat(typeof rawRpg.energy === 'number' ? rawRpg.energy : 80),
    chargeProgress: Math.max(0, Math.min(499, Math.floor(Number(rawRpg.chargeProgress) || 0))),
    chargeCycleTarget: 500,
    boxCycleProgress: Math.max(0, Math.min(2999, Math.floor(Number(rawRpg.boxCycleProgress) || 0))),
    boxCycleTarget: 3000,
    pendingBoxes: Math.max(0, Math.floor(Number(rawRpg.pendingBoxes) || 0)),
    inventory: sanitizedInventory,
    activeProps: sanitizedProps,
    pomodoro: stripPomodoroNoteFields(
      isPlainRecord(rawRpg.pomodoro)
        ? ({ ...base.pomodoro, ...rawRpg.pomodoro } as PetRpgStateDto['pomodoro'])
        : base.pomodoro
    ),
    totalPomodoroMinutes: Math.max(0, Math.floor(Number(rawRpg.totalPomodoroMinutes) || 0)),
    totalPomodoroCount: Math.max(0, Math.floor(Number(rawRpg.totalPomodoroCount) || 0)),
    totalBoxesOpened: Math.max(0, Math.floor(Number(rawRpg.totalBoxesOpened) || 0)),
    activeExpedition: rawRpg.activeExpedition ?? null,
    postcards: sanitizedPostcards,
    totalExpeditions: Math.max(
      sanitizedPostcards.length,
      Math.floor(Number(rawRpg.totalExpeditions) || sanitizedPostcards.length)
    )
  };

  syncMockEnergized(nextState);
  persistMockRpgState(nextState);

  if (isPlainRecord(parsed.petMemory)) {
    restoreMockPetMemorySnapshot(parsed.petMemory);
  }
  const restoredAffection =
    typeof parsed.petAffection === 'number' && Number.isFinite(parsed.petAffection)
      ? parsed.petAffection
      : nextState.bond;
  setMockPetAffection(restoredAffection);

  syncMockDesktopPetP1({
    activeProps: [...nextState.activeProps],
    expeditionActive: Boolean(nextState.activeExpedition)
  });

  const snapshot = cloneRpgState(nextState);
  emitMockEvent(EVENT_PET_RPG_CHANGED, snapshot);
  return snapshot;
}
