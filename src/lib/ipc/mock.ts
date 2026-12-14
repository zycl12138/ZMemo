import {
  EVENT_DRAWER_STATE,
  EVENT_NOTES_CHANGED,
  EVENT_SETTINGS_CHANGED,
  type AppSettingsDto,
  type CreateGroupInput,
  type CreateNoteInput,
  type DockSide,
  type DrawerStateDto,
  type ExportFormat,
  type GroupDto,
  type ListNotesQuery,
  type NoteDto,
  type OpenStickyInput,
  type PetId,
  type PlatformKind,
  type StickyWindowDto,
  type SyncStatusDto,
  type UnlistenFn,
  type UpdateNoteInput
} from './types';

interface MockNoteRecord extends NoteDto {
  deletedAt: number | null;
}

interface MockStore {
  deviceId: string;
  groups: GroupDto[];
  notes: MockNoteRecord[];
  stickies: StickyWindowDto[];
  settings: AppSettingsDto;
  drawer: DrawerStateDto;
}

const STORAGE_KEY = 'zmemo.preview.store.v1';
const CHANNEL_NAME = 'zmemo-preview-bus';
const VALID_PET_IDS: ReadonlySet<PetId> = new Set<PetId>(['auto', 'none', 'puppy', 'cat', 'pixel']);

type EventHandler = (payload: unknown) => void;
const listeners = new Map<string, Set<EventHandler>>();

let broadcastChannel: BroadcastChannel | null = null;
let storeCache: MockStore | null = null;
let urlOnboardingOverride = detectUrlOnboardingParam();

function detectUrlOnboardingParam(): boolean {
  if (typeof window === 'undefined') return false;
  try {
    const params = new URLSearchParams(window.location.search);
    return params.get('onboarding') === '1';
  } catch {
    return false;
  }
}

function normalizePetId(raw: unknown): PetId {
  if (typeof raw === 'string' && VALID_PET_IDS.has(raw as PetId)) {
    return raw as PetId;
  }
  return 'auto';
}

function detectPlatform(): PlatformKind {
  if (typeof navigator === 'undefined') return 'macos';
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes('win')) return 'windows';
  if (ua.includes('linux')) return 'linux';
  return 'macos';
}

function makeId(prefix: string): string {
  const ts = Date.now().toString(36).toUpperCase().padStart(9, '0');
  const rand = Math.random().toString(36).slice(2, 10).toUpperCase();
  return `${prefix}_${ts}${rand}`;
}

function createSeedStore(): MockStore {
  const now = Date.now();
  const deviceId = 'dev_preview_local01';
  const workId = 'grp_work_default';
  const lifeId = 'grp_life_default';
  const ideaId = 'grp_idea_default';

  const groups: GroupDto[] = [
    {
      id: workId,
      name: '工作',
      color: '#5AC8FA',
      sortOrder: 1,
      createdAt: now - 3600_000,
      updatedAt: now - 3600_000,
      version: 1
    },
    {
      id: lifeId,
      name: '生活',
      color: '#FF7A90',
      sortOrder: 2,
      createdAt: now - 3500_000,
      updatedAt: now - 3500_000,
      version: 1
    },
    {
      id: ideaId,
      name: '灵感',
      color: '#FFCC00',
      sortOrder: 3,
      createdAt: now - 3400_000,
      updatedAt: now - 3400_000,
      version: 1
    }
  ];

  const notes: MockNoteRecord[] = [
    {
      id: 'note_preview_01',
      groupId: workId,
      title: '核对本周发版清单与接口字段',
      content: '确认所有 DTO 均使用 camelCase，并在 macOS 12 Safari 15 下验证毛玻璃视觉效果。',
      isDone: false,
      doneAt: null,
      isPinned: true,
      isMenubarPinned: true,
      isArchived: false,
      sortOrder: 1,
      remindAt: null,
      createdAt: now - 1800_000,
      updatedAt: now - 1200_000,
      version: 1,
      deviceId,
      syncStatus: 'pending',
      deletedAt: null
    },
    {
      id: 'note_preview_02',
      groupId: lifeId,
      title: '下班路过买一束向日葵和牛奶',
      content: '顺便取快递柜里的包裹。',
      isDone: false,
      doneAt: null,
      isPinned: false,
      isMenubarPinned: false,
      isArchived: false,
      sortOrder: 2,
      remindAt: null,
      createdAt: now - 1200_000,
      updatedAt: now - 900_000,
      version: 1,
      deviceId,
      syncStatus: 'pending',
      deletedAt: null
    },
    {
      id: 'note_preview_03',
      groupId: ideaId,
      title: '试试把这条卡片撕出来贴在桌面角落',
      content: '点击右侧撕出图标，每张桌面便签都可以独立换皮肤！',
      isDone: false,
      doneAt: null,
      isPinned: false,
      isMenubarPinned: false,
      isArchived: false,
      sortOrder: 3,
      remindAt: null,
      createdAt: now - 600_000,
      updatedAt: now - 500_000,
      version: 1,
      deviceId,
      syncStatus: 'pending',
      deletedAt: null
    },
    {
      id: 'note_preview_04',
      groupId: lifeId,
      title: '喝一杯温水休息两分钟',
      content: '',
      isDone: true,
      doneAt: now - 300_000,
      isPinned: false,
      isMenubarPinned: false,
      isArchived: false,
      sortOrder: 4,
      remindAt: null,
      createdAt: now - 2400_000,
      updatedAt: now - 300_000,
      version: 2,
      deviceId,
      syncStatus: 'pending',
      deletedAt: null
    }
  ];

  return {
    deviceId,
    groups,
    notes,
    stickies: [],
    settings: {
      skinId: 'auto',
      resolvedPlatform: detectPlatform(),
      dockSide: 'right',
      hoverExpandDelayMs: 180,
      leaveCollapseDelayMs: 450,
      autoArchiveDoneHours: 24,
      globalShortcut: 'Alt+Space',
      soundEnabled: false,
      contentProtected: false,
      showInDockOrTaskbar: true,
      customStickerDataUrl: null,
      customStickerLabel: null,
      onboardingDone: true,
      petId: 'auto',
      petInteractive: true
    },
    drawer: {
      collapsed: false,
      pinned: true,
      dockSide: 'right',
      sleeping: false
    }
  };
}

function readStore(): MockStore {
  if (storeCache) return storeCache;
  if (typeof window !== 'undefined') {
    try {
      const raw = window.localStorage.getItem(STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw) as MockStore;
        if (parsed && Array.isArray(parsed.groups) && Array.isArray(parsed.notes) && parsed.settings) {
          parsed.settings = {
            ...parsed.settings,
            onboardingDone:
              typeof parsed.settings.onboardingDone === 'boolean'
                ? parsed.settings.onboardingDone
                : true,
            petId: normalizePetId(parsed.settings.petId),
            petInteractive:
              typeof parsed.settings.petInteractive === 'boolean'
                ? parsed.settings.petInteractive
                : true
          };
          storeCache = parsed;
          return storeCache;
        }
      }
    } catch {
      // Ignore storage access errors in private/restricted browsers
    }
  }
  storeCache = createSeedStore();
  persistStore(storeCache);
  return storeCache;
}

function persistStore(store: MockStore): void {
  storeCache = store;
  if (typeof window !== 'undefined') {
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(store));
    } catch {
      // Ignore quota errors
    }
  }
}

function ensureChannel(): void {
  if (broadcastChannel || typeof window === 'undefined' || typeof BroadcastChannel === 'undefined') {
    return;
  }
  broadcastChannel = new BroadcastChannel(CHANNEL_NAME);
  broadcastChannel.onmessage = (event: MessageEvent<{ name: string; payload: unknown }>) => {
    storeCache = null;
    const data = event.data;
    if (!data || typeof data.name !== 'string') return;
    const set = listeners.get(data.name);
    if (!set) return;
    set.forEach((fn) => fn(data.payload));
  };
}

function emitEvent(name: string, payload: unknown): void {
  const set = listeners.get(name);
  if (set) {
    set.forEach((fn) => fn(payload));
  }
  ensureChannel();
  if (broadcastChannel) {
    try {
      broadcastChannel.postMessage({ name, payload });
    } catch {
      // Ignore closed channel
    }
  }
}

function stripDeleted(record: MockNoteRecord): NoteDto {
  const { deletedAt: _deletedAt, ...dto } = record;
  return { ...dto };
}

export function mockListen<T>(eventName: string, handler: (payload: T) => void): UnlistenFn {
  ensureChannel();
  let set = listeners.get(eventName);
  if (!set) {
    set = new Set();
    listeners.set(eventName, set);
  }
  const wrapped: EventHandler = (payload) => handler(payload as T);
  set.add(wrapped);
  return () => {
    set?.delete(wrapped);
  };
}

export async function mockListGroups(): Promise<GroupDto[]> {
  const store = readStore();
  return [...store.groups].sort((a, b) => a.sortOrder - b.sortOrder).map((g) => ({ ...g }));
}

export async function mockCreateGroup(input: CreateGroupInput): Promise<GroupDto> {
  const store = readStore();
  const now = Date.now();
  const maxOrder = store.groups.reduce((acc, item) => Math.max(acc, item.sortOrder), 0);
  const group: GroupDto = {
    id: makeId('grp'),
    name: input.name.trim() || '未命名',
    color: input.color || '#5AC8FA',
    sortOrder: maxOrder + 1,
    createdAt: now,
    updatedAt: now,
    version: 1
  };
  store.groups.push(group);
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'group-created' });
  return { ...group };
}

export async function mockDeleteGroup(id: string): Promise<void> {
  const store = readStore();
  store.groups = store.groups.filter((g) => g.id !== id);
  const now = Date.now();
  for (const note of store.notes) {
    if (note.groupId === id) {
      note.groupId = null;
      note.updatedAt = now;
      note.version += 1;
    }
  }
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'group-deleted' });
}

export async function mockListNotes(query: ListNotesQuery = {}): Promise<NoteDto[]> {
  const store = readStore();
  const includeArchived = Boolean(query.includeArchived);
  const search = query.search ? query.search.trim().toLowerCase() : '';
  const hasGroupFilter = query.groupId !== undefined && query.groupId !== null && query.groupId !== '';

  return store.notes
    .filter((note) => {
      if (note.deletedAt !== null) return false;
      if (!includeArchived && note.isArchived) return false;
      if (hasGroupFilter && note.groupId !== query.groupId) return false;
      if (search) {
        const hay = `${note.title}\n${note.content}`.toLowerCase();
        if (!hay.includes(search)) return false;
      }
      return true;
    })
    .sort((a, b) => {
      if (a.isDone !== b.isDone) return a.isDone ? 1 : -1;
      if (a.isPinned !== b.isPinned) return a.isPinned ? -1 : 1;
      return b.updatedAt - a.updatedAt;
    })
    .map(stripDeleted);
}

export async function mockCreateNote(input: CreateNoteInput): Promise<NoteDto> {
  const store = readStore();
  const now = Date.now();
  const maxOrder = store.notes.reduce((acc, item) => Math.max(acc, item.sortOrder), 0);
  const record: MockNoteRecord = {
    id: makeId('note'),
    groupId: input.groupId ?? null,
    title: input.title.trim(),
    content: input.content ?? '',
    isDone: false,
    doneAt: null,
    isPinned: false,
    isMenubarPinned: false,
    isArchived: false,
    sortOrder: maxOrder + 1,
    remindAt: input.remindAt ?? null,
    createdAt: now,
    updatedAt: now,
    version: 1,
    deviceId: store.deviceId,
    syncStatus: 'pending',
    deletedAt: null
  };
  store.notes.unshift(record);
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-created' });
  return stripDeleted(record);
}

export async function mockUpdateNote(input: UpdateNoteInput): Promise<NoteDto> {
  const store = readStore();
  const target = store.notes.find((n) => n.id === input.id);
  if (!target) {
    throw new Error(`Note not found: ${input.id}`);
  }
  if (input.title !== undefined) target.title = input.title;
  if (input.content !== undefined) target.content = input.content;
  if (input.clearGroup) {
    target.groupId = null;
  } else if (input.groupId !== undefined) {
    target.groupId = input.groupId;
  }
  if (input.isPinned !== undefined) target.isPinned = input.isPinned;
  if (input.clearRemind) {
    target.remindAt = null;
  } else if (input.remindAt !== undefined) {
    target.remindAt = input.remindAt;
  }
  target.updatedAt = Date.now();
  target.version += 1;
  target.syncStatus = 'pending';
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-updated' });
  return stripDeleted(target);
}

export async function mockToggleNoteDone(id: string): Promise<NoteDto> {
  const store = readStore();
  const target = store.notes.find((n) => n.id === id);
  if (!target) {
    throw new Error(`Note not found: ${id}`);
  }
  const now = Date.now();
  target.isDone = !target.isDone;
  target.doneAt = target.isDone ? now : null;
  target.updatedAt = now;
  target.version += 1;
  target.syncStatus = 'pending';
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-toggled' });
  return stripDeleted(target);
}

export async function mockSetNoteArchived(id: string, archived: boolean): Promise<NoteDto> {
  const store = readStore();
  const target = store.notes.find((n) => n.id === id);
  if (!target) {
    throw new Error(`Note not found: ${id}`);
  }
  target.isArchived = archived;
  target.updatedAt = Date.now();
  target.version += 1;
  target.syncStatus = 'pending';
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-archived' });
  return stripDeleted(target);
}

export async function mockPinNoteToMenubar(id: string | null): Promise<void> {
  const store = readStore();
  const now = Date.now();
  for (const note of store.notes) {
    const next = id !== null && note.id === id;
    if (note.isMenubarPinned !== next) {
      note.isMenubarPinned = next;
      note.updatedAt = now;
      note.version += 1;
    }
  }
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'menubar-pinned' });
}

export async function mockDeleteNote(id: string): Promise<void> {
  const store = readStore();
  const target = store.notes.find((n) => n.id === id);
  if (!target) return;
  target.deletedAt = Date.now();
  target.isMenubarPinned = false;
  target.updatedAt = target.deletedAt;
  target.version += 1;
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-deleted' });
}

export async function mockRestoreNote(id: string): Promise<NoteDto> {
  const store = readStore();
  const target = store.notes.find((n) => n.id === id);
  if (!target) {
    throw new Error(`Note not found: ${id}`);
  }
  target.deletedAt = null;
  target.updatedAt = Date.now();
  target.version += 1;
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-restored' });
  return stripDeleted(target);
}

export async function mockRunAutoArchive(): Promise<number> {
  const store = readStore();
  const threshold = Date.now() - store.settings.autoArchiveDoneHours * 3600_000;
  let count = 0;
  for (const note of store.notes) {
    if (note.deletedAt === null && !note.isArchived && note.isDone && note.doneAt !== null && note.doneAt <= threshold) {
      note.isArchived = true;
      note.updatedAt = Date.now();
      note.version += 1;
      count += 1;
    }
  }
  if (count > 0) {
    persistStore(store);
    emitEvent(EVENT_NOTES_CHANGED, { reason: 'auto-archived' });
  }
  return count;
}

export async function mockExportNotes(format: ExportFormat): Promise<string> {
  const store = readStore();
  const activeNotes = store.notes.filter((n) => n.deletedAt === null).map(stripDeleted);
  if (format === 'json') {
    return JSON.stringify(
      {
        exportedAt: new Date().toISOString(),
        groups: store.groups,
        notes: activeNotes
      },
      null,
      2
    );
  }
  const groupNameMap = new Map(store.groups.map((g) => [g.id, g.name]));
  const lines: string[] = ['# ZMemo 导出', ''];
  for (const note of activeNotes) {
    const check = note.isDone ? 'x' : ' ';
    const groupLabel = note.groupId ? `[${groupNameMap.get(note.groupId) ?? '分组'}] ` : '';
    const archiveTag = note.isArchived ? ' *(已归档)*' : '';
    lines.push(`- [${check}] ${groupLabel}${note.title}${archiveTag}`);
    if (note.content.trim()) {
      for (const contentLine of note.content.split('\n')) {
        lines.push(`  > ${contentLine}`);
      }
    }
  }
  return lines.join('\n');
}

export async function mockGetDrawerState(): Promise<DrawerStateDto> {
  const store = readStore();
  return { ...store.drawer };
}

export async function mockDrawerExpand(): Promise<DrawerStateDto> {
  const store = readStore();
  store.drawer.collapsed = false;
  store.drawer.sleeping = false;
  persistStore(store);
  emitEvent(EVENT_DRAWER_STATE, { ...store.drawer });
  return { ...store.drawer };
}

export async function mockDrawerCollapse(): Promise<DrawerStateDto> {
  const store = readStore();
  store.drawer.collapsed = true;
  store.drawer.sleeping = true;
  persistStore(store);
  emitEvent(EVENT_DRAWER_STATE, { ...store.drawer });
  return { ...store.drawer };
}

export async function mockDrawerSetPeek(_peeking: boolean): Promise<void> {
  // Browser preview handles peek dimensions directly in DrawerApp
}

export async function mockDrawerSetPinned(pinned: boolean): Promise<DrawerStateDto> {
  const store = readStore();
  store.drawer.pinned = pinned;
  if (pinned) {
    store.drawer.collapsed = false;
    store.drawer.sleeping = false;
  }
  persistStore(store);
  emitEvent(EVENT_DRAWER_STATE, { ...store.drawer });
  return { ...store.drawer };
}

export async function mockDrawerSetDockSide(side: DockSide): Promise<DrawerStateDto> {
  const store = readStore();
  store.drawer.dockSide = side;
  store.settings.dockSide = side;
  persistStore(store);
  emitEvent(EVENT_DRAWER_STATE, { ...store.drawer });
  emitEvent(EVENT_SETTINGS_CHANGED, { ...store.settings });
  return { ...store.drawer };
}

export async function mockListStickyWindows(): Promise<StickyWindowDto[]> {
  const store = readStore();
  return store.stickies.filter((s) => s.isOpen).map((s) => ({ ...s }));
}

export async function mockGetStickyWindow(id: string): Promise<StickyWindowDto | null> {
  const store = readStore();
  const found = store.stickies.find((s) => s.id === id);
  return found ? { ...found } : null;
}

export async function mockOpenStickyWindow(input: OpenStickyInput): Promise<StickyWindowDto> {
  const store = readStore();
  let sticky = store.stickies.find(
    (s) => s.targetType === input.targetType && s.targetId === input.targetId && s.isOpen
  );
  if (!sticky) {
    sticky = {
      id: makeId('stk'),
      targetType: input.targetType,
      targetId: input.targetId,
      skinId: input.skinId ?? null,
      x: 120 + store.stickies.length * 24,
      y: 120 + store.stickies.length * 24,
      width: 280,
      height: 300,
      alwaysOnTop: true,
      isOpen: true
    };
    store.stickies.push(sticky);
    persistStore(store);
  }
  if (typeof window !== 'undefined') {
    window.open(
      `/sticky.html?id=${encodeURIComponent(sticky.id)}`,
      `zmemo-sticky-${sticky.id}`,
      'width=300,height=340,menubar=no,toolbar=no,location=no,status=no'
    );
  }
  return { ...sticky };
}

export async function mockCloseStickyWindow(id: string): Promise<void> {
  const store = readStore();
  const target = store.stickies.find((s) => s.id === id);
  if (target) {
    target.isOpen = false;
    persistStore(store);
  }
  if (typeof window !== 'undefined' && window.opener) {
    window.close();
  }
}

export async function mockSetStickySkin(id: string, skinId: string | null): Promise<StickyWindowDto> {
  const store = readStore();
  const target = store.stickies.find((s) => s.id === id);
  if (!target) {
    throw new Error(`Sticky window not found: ${id}`);
  }
  target.skinId = skinId;
  persistStore(store);
  return { ...target };
}

export async function mockSetStickyAlwaysOnTop(
  id: string,
  alwaysOnTop: boolean
): Promise<StickyWindowDto> {
  const store = readStore();
  const target = store.stickies.find((s) => s.id === id);
  if (!target) {
    throw new Error(`Sticky window not found: ${id}`);
  }
  target.alwaysOnTop = alwaysOnTop;
  persistStore(store);
  return { ...target };
}

export async function mockGetSettings(): Promise<AppSettingsDto> {
  const store = readStore();
  return {
    ...store.settings,
    ...(urlOnboardingOverride ? { onboardingDone: false } : {})
  };
}

export async function mockUpdateSettings(input: Partial<AppSettingsDto>): Promise<AppSettingsDto> {
  const store = readStore();
  const next: AppSettingsDto = {
    ...store.settings,
    ...input
  };
  if (input.petId !== undefined) {
    const trimmed = String(input.petId).trim();
    if (!VALID_PET_IDS.has(trimmed as PetId)) {
      throw new Error(`invalid petId: ${trimmed}`);
    }
    next.petId = trimmed as PetId;
  }
  if (input.onboardingDone !== undefined) {
    urlOnboardingOverride = false;
  }
  store.settings = next;
  if (input.dockSide) {
    store.drawer.dockSide = input.dockSide;
    emitEvent(EVENT_DRAWER_STATE, { ...store.drawer });
  }
  persistStore(store);
  const emitted: AppSettingsDto = {
    ...store.settings,
    ...(urlOnboardingOverride ? { onboardingDone: false } : {})
  };
  emitEvent(EVENT_SETTINGS_CHANGED, emitted);
  return emitted;
}

export async function mockGetSyncStatus(): Promise<SyncStatusDto> {
  const store = readStore();
  const pendingCount = store.notes.filter((n) => n.syncStatus === 'pending').length;
  return {
    enabled: false,
    provider: 'noop',
    deviceId: store.deviceId,
    pendingCount,
    lastSyncCursor: null
  };
}
