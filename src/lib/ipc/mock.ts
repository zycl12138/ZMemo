import {
  EVENT_CLIPBOARD_CAPTURED,
  EVENT_DESKTOP_PET_STATE,
  EVENT_DRAWER_FOCUS_OVERDUE,
  EVENT_DRAWER_STATE,
  EVENT_INWINDOW_PET_HOST,
  EVENT_NOTES_CHANGED,
  EVENT_PET_FOCUS_CHANGED,
  EVENT_PET_MEMORY_CHANGED,
  EVENT_PET_OPACITY_PREVIEW,
  EVENT_PET_PACKS_CHANGED,
  EVENT_PET_SIGNAL,
  EVENT_REMINDER_STATE,
  EVENT_SETTINGS_CHANGED,
  EVENT_UPDATE_DRAFT_PROBE,
  EVENT_UPDATE_DRAFT_READY,
  EVENT_UPDATE_DRAFT_REPLY,
  type AppSettingsDto,
  type ClipboardCaptureMode,
  type ClipboardCaptureResultDto,
  type CreateGroupInput,
  type CreateNoteInput,
  type CustomPetPackDto,
  type CustomPetPacksListDto,
  type DeleteCustomPetPackResultDto,
  type DesktopPetAction,
  type DesktopPetPose,
  type DesktopPetStateDto,
  type DiagnosticsExportDto,
  type DockSide,
  type DrawerResizeEdge,
  type DrawerSizeDto,
  type DrawerStateDto,
  type ExportFormat,
  type FileExportDto,
  type GroupDto,
  type InWindowPetHostDto,
  type InWindowPetTargetDto,
  type InWindowPetTargetKind,
  type ImportPetPackInput,
  type InstallUpdateOptions,
  type ListDensity,
  type ListNotesQuery,
  type NoteBackupImportPreviewDto,
  type NoteBackupImportResultDto,
  type NoteDto,
  type OpenStickyInput,
  type PetActivityLevel,
  type PetBowlState,
  type PetDesktopZoneMode,
  type PetDoubleClickAction,
  type PetEventFrequency,
  type PetFocusMode,
  type PetId,
  type PetLifePollResultDto,
  type PetMealFeedResultDto,
  type PetMemorySummaryDto,
  type PetMicroEventDto,
  type PetMode,
  type PetOpacityPreviewPayload,
  type PetPackStateSpecDto,
  type PetSceneBadgeKind,
  type PetSignalKind,
  type PetSize,
  type PetSkitPropKind,
  type PetStripAlign,
  type PetToyKind,
  type PlatformKind,
  type RemindRepeat,
  type ReminderCardItemDto,
  type ReminderCardStateDto,
  type RunningAppDto,
  type SavedAttachmentDto,
  type StickyTargetType,
  type StickyWindowDto,
  type SyncStatusDto,
  type UnlistenFn,
  type UpdateCheckResultDto,
  type UpdateDraftProbePayload,
  type UpdateDraftReadyPayload,
  type UpdateDraftReplyPayload,
  type UpdateGroupInput,
  type UpdateNoteInput,
  type UpdatePetDatesInput
} from './types';
import {
  createClickState,
  evaluateProgressiveClick,
  getBigClickActions,
  resolveAnimDurationMs
} from '../pet/clickReaction';
import {
  ANNIVERSARY_ADOPTION_LINES,
  ANNIVERSARY_BIRTHDAY_LINES,
  ANNIVERSARY_MILESTONE_LINES,
  MEAL_EAT_LINES,
  MEAL_WAIT_LINES,
  MORNING_STRETCH_LINES,
  addCivilDays,
  computeCompanionDays,
  createEmptyPetMemoryStore,
  daysBetweenCivil,
  evaluateAnniversary,
  evaluateMemoryFact,
  formatAnniversaryLine,
  formatCivilDate,
  formatMemoryFactLine,
  localCivilDate,
  logicalDayForDate,
  parseCivilDate,
  pickNonRepeatingFromPool,
  type PetMemoryStore
} from '../pet/memory';
import {
  MEAL_WAIT_DURATION_MS,
  getActiveMealSlot,
  isMorningStretchWindow,
  msUntilNextRoutineCheck,
  resolveFeedAnimForSpecies
} from '../pet/routine';
import { isRestPose, type RestPose } from '../pet/restPose';
import { normalizePetAnim, resolveHabitProfile, resolvePetSpecies, type PetSpecies } from '../pet/species';
import { isRollAllowedForSpecies } from '../pet/xiaoman/clips';
import { resolveSkinId } from '../skins/registry';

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
const VALID_PET_IDS: ReadonlySet<PetId> = new Set<PetId>(['auto', 'none', 'puppy', 'cat', 'pixel', 'xiaoman']);
const VALID_PET_MODES: ReadonlySet<PetMode> = new Set<PetMode>(['in-window', 'desktop']);
const VALID_PET_SIZES: ReadonlySet<PetSize> = new Set<PetSize>([
  'auto',
  'small',
  'medium',
  'large',
  'xlarge'
]);
const VALID_PET_ACTIVITY_LEVELS: ReadonlySet<PetActivityLevel> = new Set<PetActivityLevel>([
  'quiet',
  'balanced',
  'lively'
]);
const VALID_PET_ZONE_MODES: ReadonlySet<PetDesktopZoneMode> = new Set<PetDesktopZoneMode>([
  'free',
  'bottom-strip'
]);
const VALID_PET_STRIP_ALIGNS: ReadonlySet<PetStripAlign> = new Set<PetStripAlign>([
  'left',
  'center',
  'right'
]);
const VALID_PET_FOCUS_MODES: ReadonlySet<PetFocusMode> = new Set<PetFocusMode>([
  'normal',
  'ghost',
  'hidden',
  'muted'
]);
const VALID_PET_DBLCLICK_ACTIONS: ReadonlySet<PetDoubleClickAction> =
  new Set<PetDoubleClickAction>(['ball', 'hub', 'pomodoro', 'ghost']);
const VALID_PET_EVENT_FREQUENCIES: ReadonlySet<PetEventFrequency> =
  new Set<PetEventFrequency>(['off', 'low', 'active']);
const VALID_LIST_DENSITIES: ReadonlySet<ListDensity> = new Set<ListDensity>([
  'compact',
  'comfortable',
  'spacious'
]);
const VALID_PET_POSES: ReadonlySet<DesktopPetPose> = new Set<DesktopPetPose>([
  'sit',
  'stand',
  'lie',
  'walk',
  'sleep',
  'happy',
  'worried',
  'dangle',
  'climb',
  'fall',
  'petted'
]);

function readUrlPetPreview(): {
  petId: PetId | null;
  petMode: PetMode | null;
  petSize: PetSize | null;
  facing: 'left' | 'right' | null;
  pose: DesktopPetPose | null;
  anim: string | null;
  bowl: PetBowlState | null;
  celebrate: 'birthday' | 'adoption' | 'milestone' | null;
  days: number | null;
} {
  if (typeof window === 'undefined') {
    return {
      petId: null,
      petMode: null,
      petSize: null,
      facing: null,
      pose: null,
      anim: null,
      bowl: null,
      celebrate: null,
      days: null
    };
  }
  try {
    const params = new URLSearchParams(window.location.search);
    const rawPetId = params.get('petId')?.trim().toLowerCase();
    const rawPetMode = params.get('petMode')?.trim().toLowerCase();
    const rawPetSize = params.get('petSize')?.trim().toLowerCase();
    const rawFacing = params.get('petFacing')?.trim().toLowerCase();
    const rawPose = params.get('petPose')?.trim().toLowerCase();
    const rawAnim = params.get('petAnim')?.trim().toLowerCase();
    const rawBowl = params.get('petBowl')?.trim().toLowerCase();
    const rawCelebrate = params.get('petCelebrate')?.trim().toLowerCase();
    const rawDays = Number(params.get('petDays') ?? '');
    return {
      petId: rawPetId && VALID_PET_IDS.has(rawPetId as PetId) ? (rawPetId as PetId) : null,
      petMode: rawPetMode && VALID_PET_MODES.has(rawPetMode as PetMode) ? (rawPetMode as PetMode) : null,
      petSize: rawPetSize && VALID_PET_SIZES.has(rawPetSize as PetSize) ? (rawPetSize as PetSize) : null,
      facing: rawFacing === 'left' || rawFacing === 'right' ? rawFacing : null,
      pose: rawPose && VALID_PET_POSES.has(rawPose as DesktopPetPose) ? (rawPose as DesktopPetPose) : null,
      anim: rawAnim && rawAnim.length > 0 ? rawAnim : null,
      bowl: rawBowl === 'waiting' || rawBowl === 'eating' ? rawBowl : null,
      celebrate:
        rawCelebrate === 'birthday' || rawCelebrate === 'adoption' || rawCelebrate === 'milestone'
          ? rawCelebrate
          : null,
      days: Number.isFinite(rawDays) && rawDays >= 1 ? Math.floor(rawDays) : null
    };
  } catch {
    return {
      petId: null,
      petMode: null,
      petSize: null,
      facing: null,
      pose: null,
      anim: null,
      bowl: null,
      celebrate: null,
      days: null
    };
  }
}

const urlPetPreview = readUrlPetPreview();
const previewSpeciesForInit: PetSpecies =
  resolvePetSpecies(urlPetPreview.petId, 'creamy-puppy') ?? 'puppy';
const initialMockSpriteWidth = resolveMockPetSpriteWidth(
  urlPetPreview.petSize ?? 'auto',
  urlPetPreview.petId ?? 'auto'
);
const initialMockWindowSize = Math.round(initialMockSpriteWidth + 88);

function resolveInitialPreviewBubble(): {
  pose: DesktopPetPose;
  anim: string;
  bubbleText: string | null;
  bubbleKind: 'chat' | 'care';
  bowlState: PetBowlState;
} {
  if (urlPetPreview.celebrate) {
    const text =
      urlPetPreview.celebrate === 'birthday'
        ? ANNIVERSARY_BIRTHDAY_LINES[previewSpeciesForInit][0]
        : urlPetPreview.celebrate === 'adoption'
          ? ANNIVERSARY_ADOPTION_LINES[previewSpeciesForInit][0].replace(/\{years\}/g, '1')
          : ANNIVERSARY_MILESTONE_LINES[previewSpeciesForInit][0].replace(
              /\{days\}/g,
              String(urlPetPreview.days ?? 100)
            );
    return {
      pose: urlPetPreview.pose ?? 'happy',
      anim: urlPetPreview.anim ?? 'celebrate',
      bubbleText: text,
      bubbleKind: 'care',
      bowlState: 'none'
    };
  }
  if (urlPetPreview.bowl === 'eating') {
    return {
      pose: urlPetPreview.pose ?? 'happy',
      anim: urlPetPreview.anim ?? resolveFeedAnimForSpecies(previewSpeciesForInit),
      bubbleText: MEAL_EAT_LINES[previewSpeciesForInit][0],
      bubbleKind: 'chat',
      bowlState: 'eating'
    };
  }
  if (urlPetPreview.bowl === 'waiting') {
    return {
      pose: urlPetPreview.pose ?? 'sit',
      anim: urlPetPreview.anim ?? 'none',
      bubbleText: MEAL_WAIT_LINES[previewSpeciesForInit][0],
      bubbleKind: 'care',
      bowlState: 'waiting'
    };
  }
  return {
    pose: urlPetPreview.pose ?? 'sit',
    anim: urlPetPreview.anim ?? 'none',
    bubbleText: null,
    bubbleKind: 'chat',
    bowlState: 'none'
  };
}

const initialPreviewVisual = resolveInitialPreviewBubble();

let mockDesktopPet: DesktopPetStateDto = {
  x: 320,
  y: 420,
  facing: urlPetPreview.facing ?? 'right',
  surface: 'floor',
  pose: initialPreviewVisual.pose,
  anim: initialPreviewVisual.anim,
  chasingCursor: false,
  sleeping: false,
  bubbleText: initialPreviewVisual.bubbleText,
  ballActive: false,
  ballX: Math.round(initialMockWindowSize * 0.5),
  ballY: initialMockWindowSize - 38,
  mood: urlPetPreview.celebrate ? 'excited' : 'cozy',
  affection: 20,
  bubbleKind: initialPreviewVisual.bubbleKind,
  anchoredZmemoType: null,
  spriteWidth: initialMockSpriteWidth,
  windowSize: initialMockWindowSize,
  dragTiltDeg: 0,
  landingImpact: 0,
  typingPace: 'normal',
  bowlState: initialPreviewVisual.bowlState,
  companionDays: urlPetPreview.days ?? 1,
  activeProps: [],
  expeditionActive: false,
  hookState: null,
  hookSummary: null,
  activeMicroEvent: null,
  activeToy: null,
  sceneBadge: null,
  skitProp: null
};
let mockPetActionTimer: ReturnType<typeof setTimeout> | null = null;
let mockBubbleClearTimer: ReturnType<typeof setTimeout> | null = null;
let mockToyStepTimers: ReturnType<typeof setTimeout>[] = [];
let mockButterflyToggle = false;
let mockSkitCycleIndex = 0;
let mockTypingStamps: number[] = [];
let mockLastRestPose: RestPose =
  urlPetPreview.pose && isRestPose(urlPetPreview.pose) ? urlPetPreview.pose : 'sit';
const mockClickState = createClickState();

function resolveMockPetSpriteWidth(petSize: PetSize | undefined, petId: string | undefined): number {
  switch (petSize) {
    case 'small':
      return 68;
    case 'medium':
      return 100;
    case 'large':
      return 140;
    case 'xlarge':
      return 180;
    default:
      return petId?.trim().toLowerCase() === 'xiaoman' ? 140 : 68;
  }
}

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

function normalizePetMode(raw: unknown): PetMode {
  if (typeof raw === 'string' && VALID_PET_MODES.has(raw as PetMode)) {
    return raw as PetMode;
  }
  return 'in-window';
}

function normalizePetSize(raw: unknown): PetSize {
  if (typeof raw === 'string' && VALID_PET_SIZES.has(raw as PetSize)) {
    return raw as PetSize;
  }
  return 'auto';
}

function normalizePetActivityLevel(raw: unknown): PetActivityLevel {
  if (typeof raw === 'string' && VALID_PET_ACTIVITY_LEVELS.has(raw as PetActivityLevel)) {
    return raw as PetActivityLevel;
  }
  return 'balanced';
}

function normalizePetDesktopZoneMode(raw: unknown): PetDesktopZoneMode {
  if (typeof raw === 'string' && VALID_PET_ZONE_MODES.has(raw as PetDesktopZoneMode)) {
    return raw as PetDesktopZoneMode;
  }
  return 'free';
}

function normalizePetStripAlign(raw: unknown): PetStripAlign {
  if (typeof raw === 'string' && VALID_PET_STRIP_ALIGNS.has(raw as PetStripAlign)) {
    return raw as PetStripAlign;
  }
  return 'center';
}

function normalizePetFocusMode(raw: unknown): PetFocusMode {
  if (typeof raw === 'string' && VALID_PET_FOCUS_MODES.has(raw as PetFocusMode)) {
    return raw as PetFocusMode;
  }
  return 'normal';
}

function normalizePetDoubleClickAction(raw: unknown): PetDoubleClickAction {
  if (typeof raw === 'string' && VALID_PET_DBLCLICK_ACTIONS.has(raw as PetDoubleClickAction)) {
    return raw as PetDoubleClickAction;
  }
  return 'ball';
}

function normalizePetEventFrequency(raw: unknown): PetEventFrequency {
  if (typeof raw === 'string' && VALID_PET_EVENT_FREQUENCIES.has(raw as PetEventFrequency)) {
    return raw as PetEventFrequency;
  }
  return 'low';
}

function normalizePetSedentaryMinutes(raw: unknown): number {
  const n = Number(raw);
  if (n === 60 || n === 90) return n;
  return 0;
}

function normalizePetStripWidthPct(raw: unknown): number {
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return Math.min(100, Math.max(30, Math.round(raw)));
  }
  return 60;
}

const VALID_REMINDER_DISMISS_SECONDS = new Set<number>([0, 15, 30]);
const VALID_REMINDER_PET_ADVANCE_MINUTES = new Set<number>([0, 3, 5, 10]);

function normalizeClampedFloat(raw: unknown, min: number, max: number, fallback: number): number {
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return Math.min(max, Math.max(min, raw));
  }
  return fallback;
}

function normalizeClampedInt(raw: unknown, min: number, max: number, fallback: number): number {
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return Math.min(max, Math.max(min, Math.round(raw)));
  }
  return fallback;
}

function assertI32(field: string, raw: unknown): number {
  if (typeof raw !== 'number' || !Number.isInteger(raw)) {
    throw new Error(`invalid ${field}: ${String(raw)} (expected integer)`);
  }
  return raw;
}

function normalizeListDensity(raw: unknown): ListDensity {
  if (typeof raw === 'string') {
    const normalized = raw.trim().toLowerCase();
    if (VALID_LIST_DENSITIES.has(normalized as ListDensity)) {
      return normalized as ListDensity;
    }
  }
  return 'comfortable';
}

function normalizeDrawerCollapsedWidth(raw: unknown): number {
  const n = Number(raw);
  if (Number.isFinite(n)) {
    return n >= 8 ? 10 : 6;
  }
  return 6;
}

function normalizeReminderAutoDismissSeconds(raw: unknown): number {
  const n = Number(raw);
  if (Number.isFinite(n) && VALID_REMINDER_DISMISS_SECONDS.has(n)) {
    return n;
  }
  return 0;
}

function normalizeReminderPetAdvanceMinutes(raw: unknown): number {
  if (raw === undefined || raw === null) return 5;
  const n = Number(raw);
  if (Number.isFinite(n) && VALID_REMINDER_PET_ADVANCE_MINUTES.has(n)) {
    return n;
  }
  return 5;
}

function normalizeClipboardCaptureMode(raw: unknown): ClipboardCaptureMode {
  if (typeof raw === 'string' && raw.trim().toLowerCase() === 'sticky') {
    return 'sticky';
  }
  return 'drawer';
}

function normalizeMockUpdateMirrorUrl(rawInput: unknown): string {
  const raw = String(rawInput ?? '').trim();
  if (!raw) {
    return '';
  }
  if (raw.length > 256 || /\s/.test(raw)) {
    throw new Error('镜像地址格式无效（长度超限或包含空白字符）');
  }
  let parsedUrl: URL;
  try {
    parsedUrl = new URL(raw);
  } catch {
    throw new Error('镜像地址格式无效，请输入完整的 https:// 网址');
  }
  if (parsedUrl.protocol !== 'https:') {
    throw new Error('出于安全考虑，自定义更新镜像仅支持 https:// 协议');
  }
  if (!parsedUrl.hostname) {
    throw new Error('镜像地址缺少有效域名');
  }
  if (parsedUrl.username || parsedUrl.password) {
    throw new Error('镜像地址不能包含账号密码');
  }
  if (parsedUrl.search || parsedUrl.hash) {
    throw new Error('镜像前缀不需要包含查询参数或锚点');
  }
  return `${parsedUrl.href.replace(/\/+$/, '')}/`;
}

function defaultStickySize(targetType: StickyTargetType): { width: number; height: number } {
  switch (targetType) {
    case 'group':
      return { width: 292, height: 348 };
    case 'list':
      return { width: 300, height: 380 };
    case 'compose':
      return { width: 336, height: 112 };
    default:
      return { width: 280, height: 300 };
  }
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
      globalShortcut: 'Alt+`',
      clickThroughShortcut: 'Alt+Shift+P',
      clipboardCaptureShortcut: 'Alt+Shift+V',
      clipboardCaptureMode: 'drawer',
      soundEnabled: false,
      contentProtected: false,
      showInDockOrTaskbar: true,
      customStickerDataUrl: null,
      customStickerLabel: null,
      onboardingDone: true,
      petId: 'auto',
      petInteractive: true,
      petMode: 'in-window',
      petSize: 'auto',
      petOpacity: 100,
      petGhostOpacity: 42,
      petMischiefEnabled: true,
      petRoutineEnabled: true,
      petActivityLevel: 'balanced',
      petDesktopZoneMode: 'free',
      petStripWidthPct: 60,
      petStripAlign: 'center',
      petFocusMode: 'normal',
      petDoubleClickAction: 'ball',
      petRpgEnabled: true,
      petHookEnabled: false,
      petHookPort: 47891,
      petHookToken: 'zmemo-preview-token-8a2f',
      petSystemMetricsEnabled: false,
      petEventFrequency: 'low',
      petSedentaryMinutes: 0,
      autoCheckUpdates: true,
      updateCheckIntervalMinutes: 10,
      autoInstallUpdates: false,
      updateMirrorMode: 'auto',
      updateMirrorUrl: '',
      lastSeenVersion: null,
      launchAtLogin: false,
      drawerWidth: 348,
      drawerHeight: 580,
      drawerSizeLocked: false,
      drawerOpacity: 100,
      drawerRestoreOpacityOnHover: true,
      drawerAlwaysOnTop: true,
      drawerEdgeDockEnabled: true,
      drawerCollapseOnBlur: true,
      drawerCollapsedWidth: 6,
      fontSizePx: 13,
      listDensity: 'comfortable',
      defaultStickyOpacity: 100,
      reminderAutoDismissSeconds: 0,
      reminderPetAdvanceMinutes: 5
    },
    drawer: {
      collapsed: false,
      pinned: true,
      docked: true,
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
            clipboardCaptureShortcut:
              typeof (parsed.settings as Partial<AppSettingsDto>).clipboardCaptureShortcut ===
              'string'
                ? String((parsed.settings as Partial<AppSettingsDto>).clipboardCaptureShortcut).trim()
                : 'Alt+Shift+V',
            clipboardCaptureMode: normalizeClipboardCaptureMode(
              (parsed.settings as Partial<AppSettingsDto>).clipboardCaptureMode
            ),
            petId: normalizePetId(parsed.settings.petId),
            petInteractive:
              typeof parsed.settings.petInteractive === 'boolean'
                ? parsed.settings.petInteractive
                : true,
            petMode: normalizePetMode((parsed.settings as Partial<AppSettingsDto>).petMode),
            petSize: normalizePetSize((parsed.settings as Partial<AppSettingsDto>).petSize),
            petOpacity: normalizeClampedInt(
              (parsed.settings as Partial<AppSettingsDto>).petOpacity,
              10,
              100,
              100
            ),
            petGhostOpacity: normalizeClampedInt(
              (parsed.settings as Partial<AppSettingsDto>).petGhostOpacity,
              10,
              100,
              42
            ),
            petMischiefEnabled:
              typeof (parsed.settings as Partial<AppSettingsDto>).petMischiefEnabled === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).petMischiefEnabled)
                : true,
            petRoutineEnabled:
              typeof (parsed.settings as Partial<AppSettingsDto>).petRoutineEnabled === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).petRoutineEnabled)
                : true,
            petActivityLevel: normalizePetActivityLevel(
              (parsed.settings as Partial<AppSettingsDto>).petActivityLevel
            ),
            petDesktopZoneMode: normalizePetDesktopZoneMode(
              (parsed.settings as Partial<AppSettingsDto>).petDesktopZoneMode
            ),
            petStripWidthPct: normalizePetStripWidthPct(
              (parsed.settings as Partial<AppSettingsDto>).petStripWidthPct
            ),
            petStripAlign: normalizePetStripAlign(
              (parsed.settings as Partial<AppSettingsDto>).petStripAlign
            ),
            petFocusMode: normalizePetFocusMode(
              (parsed.settings as Partial<AppSettingsDto>).petFocusMode
            ),
            petDoubleClickAction: normalizePetDoubleClickAction(
              (parsed.settings as Partial<AppSettingsDto>).petDoubleClickAction
            ),
            petRpgEnabled:
              typeof (parsed.settings as Partial<AppSettingsDto>).petRpgEnabled === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).petRpgEnabled)
                : true,
            petHookEnabled:
              typeof (parsed.settings as Partial<AppSettingsDto>).petHookEnabled === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).petHookEnabled)
                : false,
            petHookPort:
              typeof (parsed.settings as Partial<AppSettingsDto>).petHookPort === 'number' &&
              Number.isFinite((parsed.settings as Partial<AppSettingsDto>).petHookPort)
                ? Math.max(1024, Math.min(65535, Math.round(Number((parsed.settings as Partial<AppSettingsDto>).petHookPort))))
                : 47891,
            petHookToken:
              typeof (parsed.settings as Partial<AppSettingsDto>).petHookToken === 'string' &&
              (parsed.settings as Partial<AppSettingsDto>).petHookToken?.trim()
                ? String((parsed.settings as Partial<AppSettingsDto>).petHookToken).trim()
                : 'zmemo-preview-token-8a2f',
            petSystemMetricsEnabled:
              typeof (parsed.settings as Partial<AppSettingsDto>).petSystemMetricsEnabled === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).petSystemMetricsEnabled)
                : false,
            petEventFrequency: normalizePetEventFrequency(
              (parsed.settings as Partial<AppSettingsDto>).petEventFrequency
            ),
            petSedentaryMinutes: normalizePetSedentaryMinutes(
              (parsed.settings as Partial<AppSettingsDto>).petSedentaryMinutes
            ),
            autoCheckUpdates:
              typeof (parsed.settings as Partial<AppSettingsDto>).autoCheckUpdates === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).autoCheckUpdates)
                : true,
            updateCheckIntervalMinutes:
              typeof (parsed.settings as Partial<AppSettingsDto>).updateCheckIntervalMinutes ===
                'number' &&
              Number.isFinite((parsed.settings as Partial<AppSettingsDto>).updateCheckIntervalMinutes)
                ? Math.min(
                    1440,
                    Math.max(
                      5,
                      Math.round(
                        Number((parsed.settings as Partial<AppSettingsDto>).updateCheckIntervalMinutes)
                      )
                    )
                  )
                : 10,
            autoInstallUpdates:
              typeof (parsed.settings as Partial<AppSettingsDto>).autoInstallUpdates === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).autoInstallUpdates)
                : false,
            updateMirrorMode:
              (parsed.settings as Partial<AppSettingsDto>).updateMirrorMode === 'direct' ||
              (parsed.settings as Partial<AppSettingsDto>).updateMirrorMode === 'custom'
                ? (parsed.settings as Partial<AppSettingsDto>).updateMirrorMode
                : 'auto',
            updateMirrorUrl:
              typeof (parsed.settings as Partial<AppSettingsDto>).updateMirrorUrl === 'string'
                ? String((parsed.settings as Partial<AppSettingsDto>).updateMirrorUrl)
                : '',
            lastSeenVersion:
              typeof (parsed.settings as Partial<AppSettingsDto>).lastSeenVersion === 'string'
                ? String((parsed.settings as Partial<AppSettingsDto>).lastSeenVersion).trim().replace(/^v/i, '') || null
                : null,
            launchAtLogin:
              typeof (parsed.settings as Partial<AppSettingsDto>).launchAtLogin === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).launchAtLogin)
                : false,
            drawerWidth: normalizeClampedFloat(
              (parsed.settings as Partial<AppSettingsDto>).drawerWidth,
              300,
              640,
              348
            ),
            drawerHeight: normalizeClampedFloat(
              (parsed.settings as Partial<AppSettingsDto>).drawerHeight,
              400,
              920,
              580
            ),
            drawerSizeLocked:
              typeof (parsed.settings as Partial<AppSettingsDto>).drawerSizeLocked === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).drawerSizeLocked)
                : false,
            drawerOpacity: normalizeClampedInt(
              (parsed.settings as Partial<AppSettingsDto>).drawerOpacity,
              35,
              100,
              100
            ),
            drawerRestoreOpacityOnHover:
              typeof (parsed.settings as Partial<AppSettingsDto>).drawerRestoreOpacityOnHover ===
              'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).drawerRestoreOpacityOnHover)
                : true,
            drawerAlwaysOnTop:
              typeof (parsed.settings as Partial<AppSettingsDto>).drawerAlwaysOnTop === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).drawerAlwaysOnTop)
                : true,
            drawerEdgeDockEnabled:
              typeof (parsed.settings as Partial<AppSettingsDto>).drawerEdgeDockEnabled === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).drawerEdgeDockEnabled)
                : true,
            drawerCollapseOnBlur:
              typeof (parsed.settings as Partial<AppSettingsDto>).drawerCollapseOnBlur === 'boolean'
                ? Boolean((parsed.settings as Partial<AppSettingsDto>).drawerCollapseOnBlur)
                : true,
            drawerCollapsedWidth: normalizeDrawerCollapsedWidth(
              (parsed.settings as Partial<AppSettingsDto>).drawerCollapsedWidth
            ),
            fontSizePx: normalizeClampedInt(
              (parsed.settings as Partial<AppSettingsDto>).fontSizePx,
              11,
              20,
              13
            ),
            listDensity: normalizeListDensity(
              (parsed.settings as Partial<AppSettingsDto>).listDensity
            ),
            defaultStickyOpacity: normalizeClampedInt(
              (parsed.settings as Partial<AppSettingsDto>).defaultStickyOpacity,
              40,
              100,
              100
            ),
            reminderAutoDismissSeconds: normalizeReminderAutoDismissSeconds(
              (parsed.settings as Partial<AppSettingsDto>).reminderAutoDismissSeconds
            ),
            reminderPetAdvanceMinutes: normalizeReminderPetAdvanceMinutes(
              (parsed.settings as Partial<AppSettingsDto>).reminderPetAdvanceMinutes
            )
          };
          parsed.drawer = {
            ...parsed.drawer,
            docked:
              typeof (parsed.drawer as Partial<DrawerStateDto>).docked === 'boolean'
                ? Boolean((parsed.drawer as Partial<DrawerStateDto>).docked)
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

export function emitMockEvent(name: string, payload: unknown): void {
  emitEvent(name, payload);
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

export async function mockUpdateGroup(input: UpdateGroupInput): Promise<GroupDto> {
  const store = readStore();
  const target = store.groups.find((g) => g.id === input.id);
  if (!target) throw new Error(`group not found: ${input.id}`);
  if (input.name !== undefined) {
    const trimmed = input.name.trim();
    if (!trimmed) throw new Error('分组名称不能为空');
    target.name = trimmed.slice(0, 24);
  }
  if (input.color !== undefined) {
    target.color = input.color.trim() || target.color;
  }
  target.updatedAt = Date.now();
  target.version += 1;
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'group-updated' });
  return { ...target };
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
    isPrivate: Boolean(input.isPrivate),
    sortOrder: maxOrder + 1,
    remindAt: input.remindAt ?? null,
    remindRepeat: input.remindAt ? (input.remindRepeat ?? null) : null,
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
  const target = store.notes.find((n) => n.id === input.id && n.deletedAt === null);
  if (!target) {
    throw new Error(`Note not found: ${input.id}`);
  }

  let nextTitle: string | undefined;
  if (input.title !== undefined) {
    const trimmed = input.title.trim();
    if (!trimmed) {
      throw new Error('note title cannot be empty');
    }
    nextTitle = trimmed;
  }

  const hasGroupPatch = Boolean(input.clearGroup) || input.groupId !== undefined;
  let nextGroupId: string | null | undefined;
  if (input.clearGroup) {
    nextGroupId = null;
  } else if (input.groupId !== undefined) {
    const trimmed = input.groupId ? input.groupId.trim() : '';
    nextGroupId = trimmed ? trimmed : null;
  }

  const hasRemindPatch = Boolean(input.clearRemind) || input.remindAt !== undefined;
  const nextRemindAt: number | null | undefined = input.clearRemind
    ? null
    : input.remindAt !== undefined
      ? input.remindAt
      : undefined;

  const hasRepeatPatch =
    Boolean(input.clearRemind) ||
    Boolean(input.clearRemindRepeat) ||
    input.remindRepeat !== undefined;
  const nextRemindRepeat: RemindRepeat | null | undefined =
    input.clearRemind || input.clearRemindRepeat
      ? null
      : input.remindRepeat !== undefined
        ? input.remindRepeat
        : undefined;

  if (input.expectedVersion !== undefined && target.version !== input.expectedVersion) {
    const hasFieldBases =
      input.baseTitle !== undefined ||
      input.baseContent !== undefined ||
      input.baseGroupId !== undefined ||
      input.baseRemindAt !== undefined ||
      input.baseIsPinned !== undefined ||
      input.baseIsPrivate !== undefined;

    if (!hasFieldBases) {
      throw new Error('NOTE_CONFLICT: 该备忘已在其他窗口修改，已保留当前草稿');
    }

    const conflictingFields: string[] = [];
    if (nextTitle !== undefined) {
      const conflicted =
        input.baseTitle !== undefined
          ? target.title !== input.baseTitle && target.title !== nextTitle
          : target.title !== nextTitle;
      if (conflicted) conflictingFields.push('标题');
    }
    if (input.content !== undefined) {
      const conflicted =
        input.baseContent !== undefined
          ? target.content !== input.baseContent && target.content !== input.content
          : target.content !== input.content;
      if (conflicted) conflictingFields.push('内容');
    }
    if (hasGroupPatch) {
      const incoming = nextGroupId ?? null;
      const conflicted =
        input.baseGroupId !== undefined
          ? target.groupId !== input.baseGroupId && target.groupId !== incoming
          : target.groupId !== incoming;
      if (conflicted) conflictingFields.push('分组');
    }
    if (hasRemindPatch) {
      const incoming = nextRemindAt ?? null;
      const conflicted =
        input.baseRemindAt !== undefined
          ? target.remindAt !== input.baseRemindAt && target.remindAt !== incoming
          : target.remindAt !== incoming;
      if (conflicted) conflictingFields.push('提醒');
    }
    if (input.isPinned !== undefined) {
      const conflicted =
        input.baseIsPinned !== undefined
          ? target.isPinned !== input.baseIsPinned && target.isPinned !== input.isPinned
          : target.isPinned !== input.isPinned;
      if (conflicted) conflictingFields.push('置顶状态');
    }
    if (input.isPrivate !== undefined) {
      const conflicted =
        input.baseIsPrivate !== undefined
          ? Boolean(target.isPrivate) !== input.baseIsPrivate &&
            Boolean(target.isPrivate) !== input.isPrivate
          : Boolean(target.isPrivate) !== input.isPrivate;
      if (conflicted) conflictingFields.push('隐私状态');
    }

    if (conflictingFields.length > 0) {
      throw new Error(
        `NOTE_CONFLICT: 该备忘的${conflictingFields.join('、')}已在其他窗口修改，已保留当前草稿`
      );
    }
  }

  if (nextTitle !== undefined) target.title = nextTitle;
  if (input.content !== undefined) target.content = input.content;
  if (hasGroupPatch) target.groupId = nextGroupId ?? null;
  if (input.isPinned !== undefined) target.isPinned = input.isPinned;
  if (input.isPrivate !== undefined) target.isPrivate = input.isPrivate;
  if (hasRemindPatch) target.remindAt = nextRemindAt ?? null;
  if (hasRepeatPatch) target.remindRepeat = nextRemindRepeat ?? null;
  if (target.remindAt === null) target.remindRepeat = null;
  target.updatedAt = Date.now();
  target.version += 1;
  target.syncStatus = 'pending';
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-updated' });
  syncMockRemindersAfterNoteMutation();
  return stripDeleted(target);
}

function computeMockNextRepeatMs(baseMs: number, repeat: RemindRepeat, now: number): number {
  const d = new Date(baseMs);
  const anchorDay = d.getDate();
  for (let i = 0; i < 400; i += 1) {
    if (repeat === 'daily') {
      d.setDate(d.getDate() + 1);
    } else if (repeat === 'weekdays') {
      do {
        d.setDate(d.getDate() + 1);
      } while (d.getDay() === 0 || d.getDay() === 6);
    } else if (repeat === 'weekly') {
      d.setDate(d.getDate() + 7);
    } else if (repeat === 'monthly') {
      const targetMonth = d.getMonth() + 1;
      const targetYear = d.getFullYear() + Math.floor(targetMonth / 12);
      const normMonth = targetMonth % 12;
      const maxDom = new Date(targetYear, normMonth + 1, 0).getDate();
      d.setFullYear(targetYear, normMonth, Math.min(anchorDay, maxDom));
    }
    if (d.getTime() > now && d.getTime() > baseMs) return d.getTime();
  }
  return now + 86_400_000;
}

export async function mockToggleNoteDone(id: string): Promise<NoteDto> {
  const store = readStore();
  const target = store.notes.find((n) => n.id === id);
  if (!target) {
    throw new Error(`Note not found: ${id}`);
  }
  const now = Date.now();
  if (!target.isDone && target.remindAt !== null && target.remindRepeat) {
    const checkin: MockNoteRecord = {
      ...target,
      id: makeId('note'),
      isDone: true,
      doneAt: now,
      isPinned: false,
      isMenubarPinned: false,
      isArchived: false,
      remindRepeat: null,
      createdAt: now,
      updatedAt: now,
      version: 1,
      deletedAt: null
    };
    store.notes.unshift(checkin);
    target.remindAt = computeMockNextRepeatMs(target.remindAt, target.remindRepeat, now);
    target.updatedAt = now;
    target.version += 1;
    target.syncStatus = 'pending';
    persistStore(store);
    emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-toggled' });
    syncMockRemindersAfterNoteMutation();
    return stripDeleted(target);
  }
  target.isDone = !target.isDone;
  target.doneAt = target.isDone ? now : null;
  target.updatedAt = now;
  target.version += 1;
  target.syncStatus = 'pending';
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-toggled' });
  syncMockRemindersAfterNoteMutation();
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
  syncMockRemindersAfterNoteMutation();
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
  syncMockRemindersAfterNoteMutation();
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

export async function mockListDeletedNotes(): Promise<NoteDto[]> {
  const store = readStore();
  return store.notes
    .filter((n) => n.deletedAt !== null)
    .sort((a, b) => (b.deletedAt ?? 0) - (a.deletedAt ?? 0))
    .map((n) => ({ ...n }));
}

export async function mockPurgeNote(id: string): Promise<boolean> {
  const store = readStore();
  const before = store.notes.length;
  store.notes = store.notes.filter((n) => !(n.id === id && n.deletedAt !== null));
  if (store.notes.length !== before) {
    persistStore(store);
    emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-purged' });
    return true;
  }
  return false;
}

export async function mockEmptyTrash(): Promise<number> {
  const store = readStore();
  const before = store.notes.length;
  store.notes = store.notes.filter((n) => n.deletedAt === null);
  const removed = before - store.notes.length;
  if (removed > 0) {
    persistStore(store);
    emitEvent(EVENT_NOTES_CHANGED, { reason: 'trash-emptied' });
  }
  return removed;
}

export async function mockPreviewNotesImport(
  rawJson: string
): Promise<NoteBackupImportPreviewDto> {
  const parsed = JSON.parse(rawJson) as { groups?: GroupDto[]; notes?: NoteDto[] };
  const groups = Array.isArray(parsed.groups) ? parsed.groups : [];
  const notes = Array.isArray(parsed.notes) ? parsed.notes : [];
  const store = readStore();
  const gMap = new Map(store.groups.map((g) => [g.id, g]));
  const nMap = new Map(store.notes.map((n) => [n.id, n]));
  let groupsToAdd = 0;
  let groupsToUpdate = 0;
  for (const g of groups) {
    const local = gMap.get(g.id);
    if (!local) groupsToAdd += 1;
    else if ((g.updatedAt ?? 0) > local.updatedAt) groupsToUpdate += 1;
  }
  let notesToAdd = 0;
  let notesToUpdate = 0;
  let notesSkipped = 0;
  for (const n of notes) {
    const local = nMap.get(n.id);
    if (!local) notesToAdd += 1;
    else if ((n.updatedAt ?? 0) > local.updatedAt || local.deletedAt !== null) notesToUpdate += 1;
    else notesSkipped += 1;
  }
  return {
    groupsToAdd,
    groupsToUpdate,
    notesToAdd,
    notesToUpdate,
    notesSkipped,
    totalGroups: groups.length,
    totalNotes: notes.length
  };
}

export async function mockImportNotesJson(rawJson: string): Promise<NoteBackupImportResultDto> {
  const parsed = JSON.parse(rawJson) as { groups?: GroupDto[]; notes?: NoteDto[] };
  const groups = Array.isArray(parsed.groups) ? parsed.groups : [];
  const notes = Array.isArray(parsed.notes) ? parsed.notes : [];
  const store = readStore();
  let groupsAdded = 0;
  let groupsUpdated = 0;
  for (const g of groups) {
    const idx = store.groups.findIndex((item) => item.id === g.id);
    if (idx < 0) {
      store.groups.push({ ...g });
      groupsAdded += 1;
    } else if ((g.updatedAt ?? 0) > store.groups[idx].updatedAt) {
      store.groups[idx] = { ...g };
      groupsUpdated += 1;
    }
  }
  let notesAdded = 0;
  let notesUpdated = 0;
  let notesSkipped = 0;
  for (const n of notes) {
    const idx = store.notes.findIndex((item) => item.id === n.id);
    if (idx < 0) {
      store.notes.unshift({ ...n, deletedAt: null });
      notesAdded += 1;
    } else if ((n.updatedAt ?? 0) > store.notes[idx].updatedAt || store.notes[idx].deletedAt !== null) {
      store.notes[idx] = { ...n, deletedAt: null };
      notesUpdated += 1;
    } else {
      notesSkipped += 1;
    }
  }
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'notes-imported' });
  return { groupsAdded, groupsUpdated, notesAdded, notesUpdated, notesSkipped };
}

export async function mockOpenExternalUrl(url: string): Promise<void> {
  if (typeof window !== 'undefined' && /^https?:\/\//i.test(url.trim())) {
    window.open(url.trim(), '_blank', 'noopener,noreferrer');
  }
}

const mockAttachmentMap = new Map<string, string>();

export function resolveMockAttachmentUrl(filename: string): string {
  return mockAttachmentMap.get(filename) ?? '';
}

export async function mockSaveNoteAttachment(dataBase64: string): Promise<SavedAttachmentDto> {
  const filename = `${makeId('att')}.webp`;
  const dataUrl = dataBase64.startsWith('data:') ? dataBase64 : `data:image/webp;base64,${dataBase64}`;
  mockAttachmentMap.set(filename, dataUrl);
  return {
    filename,
    url: dataUrl,
    sizeBytes: Math.round((dataBase64.length * 3) / 4)
  };
}

export async function mockDeleteNoteAttachment(filename: string): Promise<boolean> {
  return mockAttachmentMap.delete(filename);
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

export async function mockDrawerDragEnd(): Promise<DrawerStateDto> {
  const store = readStore();
  return { ...store.drawer };
}

export async function mockDrawerResizeStart(_edge: DrawerResizeEdge): Promise<void> {
  // No-op in browser preview
}

export async function mockDrawerResizeMove(): Promise<DrawerSizeDto> {
  const store = readStore();
  return {
    width: store.settings.drawerWidth ?? 348,
    height: store.settings.drawerHeight ?? 580
  };
}

export async function mockDrawerResizeEnd(): Promise<AppSettingsDto> {
  const store = readStore();
  persistStore(store);
  const emitted: AppSettingsDto = { ...store.settings };
  emitEvent(EVENT_SETTINGS_CHANGED, emitted);
  return emitted;
}

export async function mockDrawerSetBackdropVibrancy(_enabled: boolean): Promise<void> {
  // No-op in browser preview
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
    const size = defaultStickySize(input.targetType);
    sticky = {
      id: makeId('stk'),
      targetType: input.targetType,
      targetId: input.targetId,
      skinId: input.skinId ?? null,
      x: 120 + store.stickies.length * 24,
      y: 120 + store.stickies.length * 24,
      width: size.width,
      height: size.height,
      alwaysOnTop: true,
      clickThrough: false,
      isOpen: true,
      boundAppId: null,
      boundAppName: null
    };
    store.stickies.push(sticky);
    persistStore(store);
  }
  if (typeof window !== 'undefined') {
    const popupW = Math.max(280, sticky.width + 20);
    const popupH = Math.max(150, sticky.height + 36);
    window.open(
      `/sticky.html?id=${encodeURIComponent(sticky.id)}`,
      `zmemo-sticky-${sticky.id}`,
      `width=${popupW},height=${popupH},menubar=no,toolbar=no,location=no,status=no`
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

export async function mockSetStickyClickThrough(
  id: string,
  clickThrough: boolean
): Promise<StickyWindowDto> {
  const store = readStore();
  const target = store.stickies.find((s) => s.id === id);
  if (!target) {
    throw new Error(`Sticky window not found: ${id}`);
  }
  target.clickThrough = clickThrough;
  if (clickThrough) {
    target.alwaysOnTop = true;
  }
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'sticky-click-through-updated' });
  return { ...target };
}

export async function mockListRunningApps(): Promise<RunningAppDto[]> {
  return [
    { appId: 'com.microsoft.VSCode', appName: 'Visual Studio Code', isRecent: true },
    { appId: 'com.google.Chrome', appName: 'Google Chrome', isRecent: false },
    { appId: 'com.apple.Terminal', appName: 'Terminal', isRecent: false }
  ];
}

export async function mockSetStickyBoundApp(
  id: string,
  appId: string | null,
  appName: string | null
): Promise<StickyWindowDto> {
  const store = readStore();
  const target = store.stickies.find((s) => s.id === id);
  if (!target) {
    throw new Error(`Sticky window not found: ${id}`);
  }
  const cleanId = appId?.trim() || null;
  target.boundAppId = cleanId;
  target.boundAppName = cleanId ? appName?.trim() || cleanId : null;
  persistStore(store);
  emitEvent(EVENT_NOTES_CHANGED, { reason: 'sticky-bound-app-updated' });
  return { ...target };
}

export async function mockForceShowStickyWindow(id: string): Promise<StickyWindowDto> {
  const store = readStore();
  const target = store.stickies.find((s) => s.id === id);
  if (!target) {
    throw new Error(`Sticky window not found: ${id}`);
  }
  return { ...target };
}

export async function mockRestoreAllClickThrough(): Promise<number> {
  const store = readStore();
  let count = 0;
  for (const sticky of store.stickies) {
    if (sticky.isOpen && sticky.clickThrough) {
      sticky.clickThrough = false;
      count += 1;
    }
  }
  if (
    store.settings.petMode === 'desktop' &&
    store.settings.petId !== 'none' &&
    store.settings.petFocusMode === 'ghost'
  ) {
    store.settings.petFocusMode = 'normal';
    count += 1;
    emitEvent(EVENT_SETTINGS_CHANGED, { ...store.settings });
  }
  if (count > 0) {
    persistStore(store);
    emitEvent(EVENT_NOTES_CHANGED, { reason: 'sticky-click-through-updated' });
  }
  return count;
}

export async function mockGetSettings(): Promise<AppSettingsDto> {
  const store = readStore();
  const urlSkin = readUrlSkinOverride();
  return {
    ...store.settings,
    ...(urlSkin ? { skinId: urlSkin } : {}),
    ...(urlOnboardingOverride ? { onboardingDone: false } : {}),
    ...(urlPetPreview.petId ? { petId: urlPetPreview.petId } : {}),
    ...(urlPetPreview.petMode ? { petMode: urlPetPreview.petMode } : {}),
    ...(urlPetPreview.petSize ? { petSize: urlPetPreview.petSize } : {})
  };
}

export async function mockUpdateSettings(input: Partial<AppSettingsDto>): Promise<AppSettingsDto> {
  const store = readStore();
  const prevEdgeDock = store.settings.drawerEdgeDockEnabled !== false;
  const next: AppSettingsDto = {
    ...store.settings,
    ...input
  };
  if (input.globalShortcut !== undefined) {
    next.globalShortcut = String(input.globalShortcut).trim();
  }
  if (input.clickThroughShortcut !== undefined) {
    next.clickThroughShortcut = String(input.clickThroughShortcut).trim();
  }
  if (input.clipboardCaptureShortcut !== undefined) {
    next.clipboardCaptureShortcut = String(input.clipboardCaptureShortcut).trim();
  }
  if (input.clipboardCaptureMode !== undefined) {
    next.clipboardCaptureMode = normalizeClipboardCaptureMode(input.clipboardCaptureMode);
  }
  const activeShortcuts = [
    (next.globalShortcut ?? '').trim(),
    (next.clickThroughShortcut ?? '').trim(),
    (next.clipboardCaptureShortcut ?? '').trim()
  ]
    .filter((s) => s.length > 0)
    .map((s) => s.toLowerCase());
  if (new Set(activeShortcuts).size !== activeShortcuts.length) {
    throw new Error('快捷键冲突：不能与已有全局快捷键重复');
  }
  if (input.petId !== undefined) {
    const trimmed = String(input.petId).trim();
    if (!VALID_PET_IDS.has(trimmed as PetId)) {
      throw new Error(`invalid petId: ${trimmed}`);
    }
    next.petId = trimmed as PetId;
  }
  if (input.petMode !== undefined) {
    const trimmedMode = String(input.petMode).trim();
    if (!VALID_PET_MODES.has(trimmedMode as PetMode)) {
      throw new Error(`invalid petMode: ${trimmedMode}`);
    }
    next.petMode = trimmedMode as PetMode;
  }
  if (input.petSize !== undefined) {
    const trimmedSize = String(input.petSize).trim().toLowerCase();
    if (!VALID_PET_SIZES.has(trimmedSize as PetSize)) {
      throw new Error(`invalid petSize: ${trimmedSize}`);
    }
    next.petSize = trimmedSize as PetSize;
  }
  if (input.petOpacity !== undefined) {
    const opacity = assertI32('petOpacity', input.petOpacity);
    next.petOpacity = Math.min(100, Math.max(10, opacity));
  }
  if (input.petGhostOpacity !== undefined) {
    const opacity = assertI32('petGhostOpacity', input.petGhostOpacity);
    next.petGhostOpacity = Math.min(100, Math.max(10, opacity));
  }
  if (input.petActivityLevel !== undefined) {
    next.petActivityLevel = normalizePetActivityLevel(input.petActivityLevel);
  }
  if (input.petDesktopZoneMode !== undefined) {
    next.petDesktopZoneMode = normalizePetDesktopZoneMode(input.petDesktopZoneMode);
  }
  if (input.petStripWidthPct !== undefined) {
    next.petStripWidthPct = normalizePetStripWidthPct(input.petStripWidthPct);
  }
  if (input.petStripAlign !== undefined) {
    next.petStripAlign = normalizePetStripAlign(input.petStripAlign);
  }
  if (input.petFocusMode !== undefined) {
    next.petFocusMode = normalizePetFocusMode(input.petFocusMode);
  }
  if (input.petDoubleClickAction !== undefined) {
    next.petDoubleClickAction = normalizePetDoubleClickAction(input.petDoubleClickAction);
  }
  if (input.petRpgEnabled !== undefined) {
    next.petRpgEnabled = Boolean(input.petRpgEnabled);
  }
  if (input.petHookEnabled !== undefined) {
    next.petHookEnabled = Boolean(input.petHookEnabled);
  }
  if (input.petHookPort !== undefined && Number.isFinite(Number(input.petHookPort))) {
    next.petHookPort = Math.max(1024, Math.min(65535, Math.round(Number(input.petHookPort))));
  }
  if (input.petHookToken !== undefined && typeof input.petHookToken === 'string' && input.petHookToken.trim()) {
    next.petHookToken = input.petHookToken.trim();
  }
  if (input.petSystemMetricsEnabled !== undefined) {
    next.petSystemMetricsEnabled = Boolean(input.petSystemMetricsEnabled);
  }
  if (input.petEventFrequency !== undefined) {
    next.petEventFrequency = normalizePetEventFrequency(input.petEventFrequency);
  }
  if (input.petSedentaryMinutes !== undefined) {
    next.petSedentaryMinutes = normalizePetSedentaryMinutes(input.petSedentaryMinutes);
  }
  if (input.updateMirrorMode !== undefined) {
    const mode = String(input.updateMirrorMode).trim().toLowerCase();
    if (mode !== 'auto' && mode !== 'direct' && mode !== 'custom') {
      throw new Error(`invalid updateMirrorMode: ${input.updateMirrorMode}`);
    }
    next.updateMirrorMode = mode;
  }
  if (input.updateMirrorUrl !== undefined) {
    next.updateMirrorUrl = normalizeMockUpdateMirrorUrl(input.updateMirrorUrl);
  }
  if (input.lastSeenVersion !== undefined) {
    const cleaned =
      typeof input.lastSeenVersion === 'string'
        ? input.lastSeenVersion.trim().replace(/^v/i, '')
        : '';
    next.lastSeenVersion = cleaned || null;
  }
  if (input.drawerWidth !== undefined) {
    next.drawerWidth = normalizeClampedFloat(input.drawerWidth, 300, 640, store.settings.drawerWidth ?? 348);
  }
  if (input.drawerHeight !== undefined) {
    next.drawerHeight = normalizeClampedFloat(input.drawerHeight, 400, 920, store.settings.drawerHeight ?? 580);
  }
  if (input.drawerSizeLocked !== undefined) {
    next.drawerSizeLocked = Boolean(input.drawerSizeLocked);
  }
  if (input.drawerOpacity !== undefined) {
    const opacity = assertI32('drawerOpacity', input.drawerOpacity);
    next.drawerOpacity = Math.min(100, Math.max(35, opacity));
  }
  if (input.drawerRestoreOpacityOnHover !== undefined) {
    next.drawerRestoreOpacityOnHover = Boolean(input.drawerRestoreOpacityOnHover);
  }
  if (input.drawerAlwaysOnTop !== undefined) {
    next.drawerAlwaysOnTop = Boolean(input.drawerAlwaysOnTop);
  }
  if (input.drawerEdgeDockEnabled !== undefined) {
    next.drawerEdgeDockEnabled = Boolean(input.drawerEdgeDockEnabled);
  }
  if (input.drawerCollapseOnBlur !== undefined) {
    next.drawerCollapseOnBlur = Boolean(input.drawerCollapseOnBlur);
  }
  if (input.drawerCollapsedWidth !== undefined) {
    const collapsedWidth = assertI32('drawerCollapsedWidth', input.drawerCollapsedWidth);
    next.drawerCollapsedWidth = collapsedWidth >= 8 ? 10 : 6;
  }
  if (input.fontSizePx !== undefined) {
    const fontSize = assertI32('fontSizePx', input.fontSizePx);
    next.fontSizePx = Math.min(20, Math.max(11, fontSize));
  }
  if (input.listDensity !== undefined) {
    const normalizedDensity =
      typeof input.listDensity === 'string'
        ? input.listDensity.trim().toLowerCase()
        : String(input.listDensity).trim().toLowerCase();
    if (!VALID_LIST_DENSITIES.has(normalizedDensity as ListDensity)) {
      throw new Error(`invalid listDensity: ${normalizedDensity}`);
    }
    next.listDensity = normalizedDensity as ListDensity;
  }
  if (input.defaultStickyOpacity !== undefined) {
    const stickyOpacity = assertI32('defaultStickyOpacity', input.defaultStickyOpacity);
    next.defaultStickyOpacity = Math.min(100, Math.max(40, stickyOpacity));
  }
  if (input.reminderAutoDismissSeconds !== undefined) {
    const sec = assertI32('reminderAutoDismissSeconds', input.reminderAutoDismissSeconds);
    if (!VALID_REMINDER_DISMISS_SECONDS.has(sec)) {
      throw new Error(`invalid reminderAutoDismissSeconds: ${sec} (expected 0, 15, or 30)`);
    }
    next.reminderAutoDismissSeconds = sec;
  }
  if (input.reminderPetAdvanceMinutes !== undefined) {
    const mins = assertI32('reminderPetAdvanceMinutes', input.reminderPetAdvanceMinutes);
    if (!VALID_REMINDER_PET_ADVANCE_MINUTES.has(mins)) {
      throw new Error(`invalid reminderPetAdvanceMinutes: ${mins} (expected 0, 3, 5, or 10)`);
    }
    next.reminderPetAdvanceMinutes = mins;
  }
  if (input.petSize !== undefined || input.petId !== undefined) {
    const prevSize = mockDesktopPet.windowSize ?? 156;
    const nextSprite = resolveMockPetSpriteWidth(next.petSize, next.petId);
    const nextWinSize = Math.round(nextSprite + 88);
    const feetY = mockDesktopPet.y + prevSize;
    const centerX = mockDesktopPet.x + prevSize * 0.5;
    mockDesktopPet = {
      ...mockDesktopPet,
      spriteWidth: nextSprite,
      windowSize: nextWinSize,
      x: centerX - nextWinSize * 0.5,
      y: feetY - nextWinSize
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
  }
  if (input.onboardingDone !== undefined) {
    urlOnboardingOverride = false;
  }
  store.settings = next;
  const nextEdgeDock = store.settings.drawerEdgeDockEnabled !== false;
  let drawerChanged = false;
  if (input.dockSide) {
    store.drawer.dockSide = input.dockSide;
    drawerChanged = true;
  }
  if (input.drawerEdgeDockEnabled === false && (store.drawer.docked || store.drawer.collapsed)) {
    store.drawer.docked = false;
    store.drawer.collapsed = false;
    store.drawer.sleeping = false;
    drawerChanged = true;
  } else if (!prevEdgeDock && nextEdgeDock) {
    store.drawer.docked = true;
    store.drawer.dockSide = store.settings.dockSide;
    drawerChanged = true;
  }
  if (drawerChanged) {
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

function clearMockToyTimers(): void {
  if (mockToyStepTimers.length === 0) return;
  for (const timer of mockToyStepTimers) {
    clearTimeout(timer);
  }
  mockToyStepTimers = [];
}

function scheduleMockToyStep(delayMs: number, fn: () => void): void {
  const timer = setTimeout(() => {
    mockToyStepTimers = mockToyStepTimers.filter((t) => t !== timer);
    fn();
  }, delayMs);
  mockToyStepTimers.push(timer);
}

function scheduleMockPetReset(delayMs: number, restorePose?: RestPose): void {
  if (mockPetActionTimer) {
    clearTimeout(mockPetActionTimer);
    mockPetActionTimer = null;
  }
  const targetRest = restorePose ?? mockLastRestPose;
  mockPetActionTimer = setTimeout(() => {
    mockPetActionTimer = null;
    clearMockToyTimers();
    if (mockDesktopPet.surface === 'drag') return;
    mockClickState.bigActionUntil = 0;
    mockClickState.smallLockUntil = 0;
    mockDesktopPet = {
      ...mockDesktopPet,
      surface:
        mockDesktopPet.surface === 'climb-left' || mockDesktopPet.surface === 'climb-right'
          ? mockDesktopPet.surface
          : 'floor',
      pose:
        mockDesktopPet.surface === 'climb-left' || mockDesktopPet.surface === 'climb-right'
          ? 'climb'
          : targetRest,
      anim: 'none',
      ballActive: false,
      dragTiltDeg: 0,
      typingPace: 'normal',
      activeToy: null,
      sceneBadge: null,
      skitProp: null
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
  }, delayMs);
}

function scheduleMockBubbleClear(delayMs: number): void {
  if (mockBubbleClearTimer) {
    clearTimeout(mockBubbleClearTimer);
    mockBubbleClearTimer = null;
  }
  mockBubbleClearTimer = setTimeout(() => {
    mockBubbleClearTimer = null;
    if (mockDesktopPet.bubbleText) {
      mockDesktopPet = { ...mockDesktopPet, bubbleText: null, bubbleKind: 'chat' };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
    }
  }, delayMs);
}

export async function mockEmitPetSignal(signal: PetSignalKind, count?: number): Promise<void> {
  emitEvent(EVENT_PET_SIGNAL, count !== undefined ? { signal, count } : { signal });
  if (signal === 'typing') {
    const now = Date.now();
    mockTypingStamps = mockTypingStamps.filter((t) => now - t <= 1200);
    mockTypingStamps.push(now);
    const pace: 'normal' | 'fast' = mockTypingStamps.length >= 4 ? 'fast' : 'normal';
    mockDesktopPet = {
      ...mockDesktopPet,
      sleeping: false,
      pose: 'sit',
      anim: 'type',
      typingPace: pace
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
    scheduleMockPetReset(480);
  } else if (signal === 'note-completed' || signal === 'all-done' || signal === 'celebrate') {
    mockDesktopPet = {
      ...mockDesktopPet,
      sleeping: false,
      pose: 'happy',
      anim: signal === 'all-done' ? 'celebrate' : 'hop',
      bubbleText: signal === 'all-done' ? '全部搞定！今天的你闪闪发光' : null
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
    scheduleMockPetReset(1800);
  } else if (signal === 'note-added') {
    mockDesktopPet = {
      ...mockDesktopPet,
      sleeping: false,
      pose: 'stand',
      anim: 'perk'
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
    scheduleMockPetReset(950);
  } else if (signal === 'overdue' && (count ?? 0) > 0) {
    mockDesktopPet = {
      ...mockDesktopPet,
      sleeping: false,
      pose: 'worried',
      anim: 'worried-shake',
      bubbleText: '有事过期啦'
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
  } else if (signal === 'reminder') {
    const n = count ?? 1;
    mockDesktopPet = {
      ...mockDesktopPet,
      sleeping: false,
      pose: 'happy',
      anim: 'perk',
      mood: 'cozy',
      bubbleKind: 'care',
      bubbleText: n > 1 ? `到点啦，有 ${n} 件事要做哦` : '到点啦，有件事要做哦'
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
    scheduleMockPetReset(1800);
    scheduleMockBubbleClear(4800);
  }
}

export async function mockGetDesktopPetState(): Promise<DesktopPetStateDto> {
  return { ...mockDesktopPet };
}

export async function mockPetDragStart(
  _anchorX: number,
  _anchorY: number
): Promise<DesktopPetStateDto> {
  if (mockPetActionTimer) {
    clearTimeout(mockPetActionTimer);
    mockPetActionTimer = null;
  }
  mockDesktopPet = {
    ...mockDesktopPet,
    sleeping: false,
    surface: 'drag',
    pose: 'dangle',
    anim: 'pickup',
    dragTiltDeg: 0,
    bubbleText: null,
    ballActive: false
  };
  emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
  return { ...mockDesktopPet };
}

export async function mockPetDragMove(): Promise<void> {
  // Browser preview keeps pet inside its 156x156 preview frame
}

export async function mockPetDragEnd(): Promise<DesktopPetStateDto> {
  mockDesktopPet = {
    ...mockDesktopPet,
    surface: 'air',
    pose: 'fall',
    anim: 'none'
  };
  emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
  setTimeout(() => {
    mockDesktopPet = {
      ...mockDesktopPet,
      surface: 'floor',
      pose: 'sit',
      anim: 'land',
      dragTiltDeg: 0,
      landingImpact: 0.45
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
    scheduleMockPetReset(360);
  }, 220);
  return { ...mockDesktopPet };
}

export async function mockPetSetChaseCursor(enabled: boolean): Promise<DesktopPetStateDto> {
  mockDesktopPet = {
    ...mockDesktopPet,
    sleeping: false,
    chasingCursor: enabled,
    surface: 'floor',
    pose: enabled ? 'walk' : 'sit',
    anim: enabled ? 'walk' : 'none',
    bubbleText: enabled ? '来抓你啦！' : null
  };
  emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
  if (!enabled) {
    scheduleMockPetReset(300);
  }
  return { ...mockDesktopPet };
}

export async function mockPetTriggerAction(
  action: DesktopPetAction
): Promise<DesktopPetStateDto> {
  if (action === 'return-to-window') {
    clearMockToyTimers();
    await mockUpdateSettings({ petMode: 'in-window' });
    mockDesktopPet = {
      ...mockDesktopPet,
      sleeping: true,
      pose: 'sit',
      anim: 'none',
      bubbleText: null,
      activeToy: null,
      sceneBadge: null,
      skitProp: null
    };
    emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
    return { ...mockDesktopPet };
  }

  if (action !== 'toy-interact') {
    clearMockToyTimers();
  }

  switch (action) {
    case 'petted': {
      const store = readStore();
      const effectivePetId = urlPetPreview.petId ?? store.settings.petId;
      const skin = resolveSkinId(store.settings.skinId, store.settings.resolvedPlatform);
      const sp = resolvePetSpecies(effectivePetId, skin) ?? 'puppy';
      if (isRestPose(mockDesktopPet.pose)) {
        mockLastRestPose = mockDesktopPet.pose;
      }
      const keepRest = sp === 'xiaoman' && !isRollAllowedForSpecies(sp);
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        pose: keepRest ? mockLastRestPose : 'petted',
        anim: 'petted',
        bubbleText: '呼噜呼噜～好舒服'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(1800, mockLastRestPose);
      break;
    }
    case 'trick': {
      const store = readStore();
      const effectivePetId = urlPetPreview.petId ?? store.settings.petId;
      const skin = resolveSkinId(store.settings.skinId, store.settings.resolvedPlatform);
      const sp = resolvePetSpecies(effectivePetId, skin) ?? 'puppy';
      const profile = resolveHabitProfile(effectivePetId, skin);
      if (isRestPose(mockDesktopPet.pose)) {
        mockLastRestPose = mockDesktopPet.pose;
      }
      const list = getBigClickActions(profile, sp);
      const chosen = list[mockClickState.bigCycle % list.length];
      mockClickState.bigCycle += 1;
      const dur = resolveAnimDurationMs(chosen.anim, sp);
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        pose: chosen.pose,
        anim: chosen.anim,
        mood: 'happy',
        bubbleKind: 'chat',
        bubbleText: '看我给你秀个新动作～ ✨'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(dur, mockLastRestPose);
      break;
    }
    case 'click-head':
    case 'click-belly':
    case 'click-tail':
    case 'tease-paw': {
      if (isRestPose(mockDesktopPet.pose)) {
        mockLastRestPose = mockDesktopPet.pose;
      }
      const anim =
        action === 'click-head'
          ? 'pat'
          : action === 'click-belly'
            ? 'roll'
            : 'bat-edge';
      const bubble =
        action === 'click-head'
          ? '摸头杀！小满最吃这一套啦～'
          : action === 'click-belly'
            ? '好吧，只准摸一下软肚皮哦 💖'
            : action === 'click-tail'
              ? '尾巴不能随便戳啦！'
              : '别晃啦，我抓到你鼠标了！';
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        pose: action === 'click-belly' ? 'happy' : mockLastRestPose,
        anim,
        mood: 'happy',
        bubbleKind: 'chat',
        bubbleText: bubble
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(1800, mockLastRestPose);
      break;
    }
    case 'look-left':
    case 'look-right': {
      const nextFacing = action === 'look-left' ? 'left' : 'right';
      if (!mockDesktopPet.sleeping && mockDesktopPet.facing !== nextFacing) {
        mockDesktopPet = { ...mockDesktopPet, facing: nextFacing };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      }
      break;
    }
    case 'hover-greet': {
      if (!mockDesktopPet.sleeping) {
        mockDesktopPet = { ...mockDesktopPet, anim: 'perk' };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
        scheduleMockPetReset(750, mockLastRestPose);
      }
      break;
    }
    case 'click': {
      const store = readStore();
      const effectivePetId = urlPetPreview.petId ?? store.settings.petId;
      const skin = resolveSkinId(store.settings.skinId, store.settings.resolvedPlatform);
      const sp = resolvePetSpecies(effectivePetId, skin) ?? 'puppy';
      const profile = resolveHabitProfile(effectivePetId, skin);
      if (isRestPose(mockDesktopPet.pose)) {
        mockLastRestPose = mockDesktopPet.pose;
      }
      const res = evaluateProgressiveClick(mockClickState, {
        now: Date.now(),
        profile,
        species: sp,
        currentPose: mockDesktopPet.pose,
        currentAnim: normalizePetAnim(mockDesktopPet.anim),
        lastRestPose: mockLastRestPose
      });
      const nextAffection = Math.max(0, Math.min(100, mockDesktopPet.affection + res.affectionDelta));
      const bubbleLine =
        res.kind === 'big'
          ? '大动作表演时间到～ ✨'
          : res.kind === 'busy-big'
            ? '等我做完这个动作呀 💖'
            : '今天也要加油呀～';
      if (res.kind === 'busy-big' || res.kind === 'throttled-small') {
        mockDesktopPet = {
          ...mockDesktopPet,
          affection: nextAffection,
          bubbleText: res.shouldUpdateBubble ? bubbleLine : mockDesktopPet.bubbleText
        };
        if (res.shouldUpdateBubble) scheduleMockBubbleClear(2400);
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      } else {
        mockDesktopPet = {
          ...mockDesktopPet,
          sleeping: false,
          pose: res.pose,
          anim: res.anim,
          affection: nextAffection,
          mood: res.kind === 'big' ? 'happy' : 'cozy',
          bubbleText: res.shouldUpdateBubble ? bubbleLine : mockDesktopPet.bubbleText
        };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
        scheduleMockPetReset(res.durationMs, mockLastRestPose);
        if (res.shouldUpdateBubble) scheduleMockBubbleClear(Math.max(2400, res.durationMs + 700));
      }
      break;
    }
    case 'ball':
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'floor',
        pose: 'walk',
        anim: 'walk',
        ballActive: true,
        ballX: mockDesktopPet.facing === 'right' ? 124 : 32,
        ballY: 126,
        bubbleText: '接住毛球！'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(2200);
      break;
    case 'climb-nearest': {
      const nextSide = mockDesktopPet.surface === 'climb-right' ? 'climb-left' : 'climb-right';
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        chasingCursor: false,
        surface: nextSide,
        facing: nextSide === 'climb-left' ? 'left' : 'right',
        pose: 'climb',
        anim: 'climb',
        bubbleText: '爬上去看看～'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(2400);
      break;
    }
    case 'wander':
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'floor',
        pose: 'walk',
        anim: 'walk',
        facing: mockDesktopPet.facing === 'right' ? 'left' : 'right',
        bubbleText: null
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(1600);
      break;
    case 'sit':
      mockLastRestPose = 'sit';
      mockClickState.bigActionUntil = 0;
      mockClickState.smallLockUntil = 0;
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        chasingCursor: false,
        surface: 'floor',
        pose: 'sit',
        anim: 'none',
        mood: 'cozy',
        bubbleText: null,
        bubbleKind: 'chat',
        anchoredZmemoType: null,
        ballActive: false,
        activeToy: null,
        sceneBadge: null,
        skitProp: null
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      break;
    case 'feed': {
      const store = readStore();
      const effectivePetId = urlPetPreview.petId ?? store.settings.petId;
      const skin = resolveSkinId(store.settings.skinId, store.settings.resolvedPlatform);
      const sp = resolvePetSpecies(effectivePetId, skin) ?? 'puppy';
      const wasWaiting = mockDesktopPet.bowlState === 'waiting';
      const mem = readMockMemory();
      const line = pickNonRepeatingFromPool(mem.lastLineIndices, `${sp}:meal_eat`, MEAL_EAT_LINES[sp]);
      persistMockMemory(mem);
      const feedAnim = resolveFeedAnimForSpecies(sp);
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        pose: 'happy',
        anim: feedAnim,
        mood: 'happy',
        affection: Math.min(100, mockDesktopPet.affection + 4),
        bowlState: wasWaiting ? 'eating' : 'none',
        bubbleText: line,
        bubbleKind: 'chat'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(2400);
      if (wasWaiting) {
        setTimeout(() => {
          if (mockDesktopPet.bowlState === 'eating') {
            mockDesktopPet = { ...mockDesktopPet, bowlState: 'none' };
            emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
          }
        }, 2400);
      }
      break;
    }
    case 'jump-to-zmemo':
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'window-top',
        pose: 'happy',
        anim: 'hop',
        mood: 'excited',
        anchoredZmemoType: 'compose',
        bubbleText: '蹦上输入框陪你记事啦 ✨',
        bubbleKind: 'chat'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(2400);
      break;
    case 'mischief-now':
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        pose: 'happy',
        anim: 'pout',
        mood: 'mischief',
        bubbleText: '本喵颁布：现在立刻喝一口水！',
        bubbleKind: 'note'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(3200);
      break;
    case 'climb-edge':
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'climb-right',
        facing: 'right',
        pose: 'climb',
        anim: 'climb',
        mood: 'excited',
        bubbleText: '全屏也挡不住我爬边边看你～',
        bubbleKind: 'chat'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(2400);
      break;
    case 'dodge-corner':
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        chasingCursor: false,
        surface: 'floor',
        pose: 'walk',
        anim: 'walk',
        mood: 'cozy',
        bubbleText: '好哒，我去角落乖乖待着不挡你～',
        bubbleKind: 'chat'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(1800);
      break;
    case 'toy-laser': {
      const stage = mockDesktopPet.windowSize ?? 180;
      const waypoints: readonly { x: number; y: number; vx: number; vy: number }[] = [
        { x: Math.round(stage * 0.24), y: Math.round(stage * 0.72), vx: -28, vy: 6 },
        { x: Math.round(stage * 0.74), y: Math.round(stage * 0.66), vx: 42, vy: -8 },
        { x: Math.round(stage * 0.34), y: Math.round(stage * 0.54), vx: -36, vy: -12 },
        { x: Math.round(stage * 0.76), y: Math.round(stage * 0.78), vx: 38, vy: 18 },
        { x: Math.round(stage * 0.52), y: Math.round(stage * 0.72), vx: -22, vy: -6 }
      ];
      const first = waypoints[0];
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'floor',
        facing: first.x < stage * 0.5 ? 'left' : 'right',
        pose: 'walk',
        anim: 'walk',
        mood: 'excited',
        ballActive: false,
        skitProp: null,
        sceneBadge: 'sparkle',
        bubbleText: '小红点别跑！看我扑住你！',
        bubbleKind: 'chat',
        activeToy: {
          kind: 'laser',
          x: first.x,
          y: first.y,
          vx: first.vx,
          vy: first.vy,
          visible: true,
          clickable: false,
          phase: 0,
          count: 1,
          caught: false
        }
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      waypoints.slice(1).forEach((pt, idx) => {
        scheduleMockToyStep((idx + 1) * 420, () => {
          if (mockDesktopPet.activeToy?.kind !== 'laser') return;
          mockDesktopPet = {
            ...mockDesktopPet,
            facing: pt.x < stage * 0.5 ? 'left' : 'right',
            pose: idx === waypoints.length - 2 ? 'happy' : 'walk',
            anim: idx === waypoints.length - 2 ? 'hop' : 'walk',
            activeToy: {
              ...mockDesktopPet.activeToy,
              x: pt.x,
              y: pt.y,
              vx: pt.vx,
              vy: pt.vy,
              phase: idx + 1
            }
          };
          emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
        });
      });
      scheduleMockPetReset(2800);
      scheduleMockBubbleClear(2800);
      break;
    }
    case 'toy-butterfly': {
      const stage = mockDesktopPet.windowSize ?? 180;
      const useBubbles = mockButterflyToggle;
      mockButterflyToggle = !mockButterflyToggle;
      const startX = Math.round(stage * (useBubbles ? 0.68 : 0.28));
      const startY = Math.round(stage * 0.36);
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'floor',
        facing: useBubbles ? 'right' : 'left',
        pose: 'stand',
        anim: 'perk',
        mood: 'happy',
        ballActive: false,
        skitProp: null,
        sceneBadge: null,
        bubbleText: useBubbles ? '哇～飘来三颗泡泡，点一下戳破它！' : '有蝴蝶飞过来啦，点一下帮我抓住！',
        bubbleKind: 'chat',
        activeToy: {
          kind: useBubbles ? 'bubbles' : 'butterfly',
          x: startX,
          y: startY,
          vx: useBubbles ? -10 : 22,
          vy: -8,
          visible: true,
          clickable: true,
          phase: 0,
          count: useBubbles ? 3 : 1,
          caught: false
        }
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      const steps = 12;
      for (let step = 1; step <= steps; step += 1) {
        scheduleMockToyStep(step * 280, () => {
          const cur = mockDesktopPet.activeToy;
          if (!cur || !cur.visible || cur.caught) return;
          if (cur.kind !== 'butterfly' && cur.kind !== 'bubbles') return;
          const angle = step * 0.65;
          const nx = Math.round(stage * 0.5 + Math.sin(angle) * stage * 0.26);
          const ny = Math.round(stage * 0.34 + Math.cos(angle * 1.2) * stage * 0.11);
          const vx = nx - cur.x;
          const vy = ny - cur.y;
          mockDesktopPet = {
            ...mockDesktopPet,
            facing: nx < stage * 0.5 ? 'left' : 'right',
            activeToy: {
              ...cur,
              x: nx,
              y: ny,
              vx,
              vy,
              phase: cur.phase + 1
            }
          };
          emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
        });
      }
      scheduleMockPetReset(4600);
      scheduleMockBubbleClear(4200);
      break;
    }
    case 'toy-throw': {
      const store = readStore();
      const effectivePetId = urlPetPreview.petId ?? store.settings.petId;
      const skin = resolveSkinId(store.settings.skinId, store.settings.resolvedPlatform);
      const sp = resolvePetSpecies(effectivePetId, skin) ?? 'puppy';
      const toyKind: PetToyKind =
        sp === 'puppy' ? 'frisbee' : sp === 'pixel' ? 'ufo' : 'paper-plane';
      const stage = mockDesktopPet.windowSize ?? 180;
      const line =
        toyKind === 'frisbee'
          ? '飞盘接招！汪！'
          : toyKind === 'ufo'
            ? '信号锁定：迷你飞碟掠过桌面！'
            : '咻——纸飞机起飞啦！';
      const arc: readonly { x: number; y: number; vx: number; vy: number }[] = [
        { x: Math.round(stage * 0.18), y: Math.round(stage * 0.42), vx: 42, vy: -18 },
        { x: Math.round(stage * 0.44), y: Math.round(stage * 0.24), vx: 46, vy: -4 },
        { x: Math.round(stage * 0.72), y: Math.round(stage * 0.32), vx: 38, vy: 14 },
        { x: Math.round(stage * 0.58), y: Math.round(stage * 0.52), vx: -28, vy: 16 }
      ];
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'floor',
        facing: 'right',
        pose: 'walk',
        anim: 'walk',
        mood: 'excited',
        ballActive: false,
        skitProp: null,
        sceneBadge: null,
        bubbleText: line,
        bubbleKind: 'chat',
        activeToy: {
          kind: toyKind,
          x: arc[0].x,
          y: arc[0].y,
          vx: arc[0].vx,
          vy: arc[0].vy,
          visible: true,
          clickable: false,
          phase: 0,
          count: 1,
          caught: false
        }
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      arc.slice(1).forEach((pt, idx) => {
        const isLast = idx === arc.length - 2;
        scheduleMockToyStep((idx + 1) * 380, () => {
          const cur = mockDesktopPet.activeToy;
          if (!cur || cur.kind !== toyKind) return;
          mockDesktopPet = {
            ...mockDesktopPet,
            facing: pt.x < stage * 0.5 ? 'left' : 'right',
            pose: isLast ? 'happy' : 'walk',
            anim: isLast ? 'hop' : 'walk',
            sceneBadge: isLast ? 'sparkle' : null,
            activeToy: {
              ...cur,
              x: pt.x,
              y: pt.y,
              vx: pt.vx,
              vy: pt.vy,
              phase: idx + 1,
              caught: isLast
            }
          };
          emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
        });
      });
      scheduleMockPetReset(2600);
      scheduleMockBubbleClear(2600);
      break;
    }
    case 'off-work': {
      clearMockToyTimers();
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'floor',
        pose: 'happy',
        anim: 'stretch',
        mood: 'excited',
        ballActive: false,
        activeToy: null,
        skitProp: null,
        sceneBadge: 'confetti',
        bubbleText: '叮！下班打卡！打车回家啦～ 🚕',
        bubbleKind: 'chat'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockToyStep(1200, () => {
        mockDesktopPet = {
          ...mockDesktopPet,
          anim: 'wave',
          skitProp: 'taxi-hail',
          sceneBadge: 'music',
          bubbleText: '滴滴！师傅这边，打车回家啦～ 🚕'
        };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      });
      scheduleMockToyStep(2200, () => {
        mockDesktopPet = {
          ...mockDesktopPet,
          anim: 'hop',
          skitProp: 'taxi-board',
          sceneBadge: null,
          bubbleText: '上车系好安全带，师傅开车！'
        };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      });
      scheduleMockToyStep(2900, () => {
        mockDesktopPet = {
          ...mockDesktopPet,
          anim: 'none',
          skitProp: 'taxi-ride-a',
          bubbleText: '先溜啦，明天见！拜拜～ 💨'
        };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      });
      scheduleMockToyStep(3150, () => {
        mockDesktopPet = { ...mockDesktopPet, skitProp: 'taxi-ride-b' };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      });
      scheduleMockPetReset(4500);
      scheduleMockBubbleClear(4500);
      break;
    }
    case 'work-start': {
      clearMockToyTimers();
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'floor',
        pose: 'happy',
        anim: 'none',
        mood: 'excited',
        skitProp: 'taxi-ride-a',
        sceneBadge: null,
        bubbleText: '滴滴～ 打车回来上班啦，今天也要加油！🚕',
        bubbleKind: 'chat'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockToyStep(1100, () => {
        mockDesktopPet = {
          ...mockDesktopPet,
          anim: 'stretch',
          skitProp: null,
          sceneBadge: 'sparkle',
          bubbleText: '开工打卡！新的一天元气满满 ✨'
        };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      });
      scheduleMockPetReset(2800);
      scheduleMockBubbleClear(2800);
      break;
    }
    case 'skit-now': {
      const skits: readonly {
        skitProp: PetSkitPropKind | null;
        sceneBadge: PetSceneBadgeKind | null;
        pose: DesktopPetPose;
        anim: string;
        bubbleText: string;
        bubbleKind: 'chat' | 'care' | 'mischief';
        durationMs: number;
      }[] = [
        {
          skitProp: 'box-hide',
          sceneBadge: 'music',
          pose: 'sit',
          anim: 'none',
          bubbleText: '嘘～钻进纸箱躲猫猫，点箱子找我呀！',
          bubbleKind: 'chat',
          durationMs: 5200
        },
        {
          skitProp: 'coffee-sniff',
          sceneBadge: 'steam',
          pose: 'sit',
          anim: 'perk',
          bubbleText: '好香的咖啡味～嗅嗅，提神啦！',
          bubbleKind: 'care',
          durationMs: 3800
        },
        {
          skitProp: 'plant-poke',
          sceneBadge: 'sweat',
          pose: 'stand',
          anim: 'pat',
          bubbleText: '轻轻戳一下小盆栽叶子，晃呀晃～',
          bubbleKind: 'chat',
          durationMs: 3800
        },
        {
          skitProp: 'lamp-cozy',
          sceneBadge: 'night-moon',
          pose: 'lie',
          anim: 'none',
          bubbleText: '点亮小夜灯，暖烘烘地陪你～',
          bubbleKind: 'care',
          durationMs: 4200
        },
        {
          skitProp: 'book-read',
          sceneBadge: 'idea',
          pose: 'sit',
          anim: 'nod',
          bubbleText: '翻到一页好故事，灵光一闪！',
          bubbleKind: 'chat',
          durationMs: 3800
        },
        {
          skitProp: 'peek-edge',
          sceneBadge: 'work-laptop',
          pose: 'sit',
          anim: 'perk',
          bubbleText: '探个小脑袋偷看你写代码～',
          bubbleKind: 'chat',
          durationMs: 4000
        },
        {
          skitProp: null,
          sceneBadge: 'gift-fish',
          pose: 'happy',
          anim: 'hop',
          bubbleText: '送你一份桌面小礼物，点一下收下吧！',
          bubbleKind: 'care',
          durationMs: 5200
        }
      ];
      const chosen = skits[mockSkitCycleIndex % skits.length];
      mockSkitCycleIndex += 1;
      mockDesktopPet = {
        ...mockDesktopPet,
        sleeping: false,
        surface: 'floor',
        pose: chosen.pose,
        anim: chosen.anim,
        mood: 'happy',
        ballActive: false,
        activeToy: null,
        skitProp: chosen.skitProp,
        sceneBadge: chosen.sceneBadge,
        bubbleText: chosen.bubbleText,
        bubbleKind: chosen.bubbleKind
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(chosen.durationMs);
      scheduleMockBubbleClear(chosen.durationMs);
      break;
    }
    case 'toy-interact': {
      const curToy = mockDesktopPet.activeToy;
      if (curToy && curToy.visible && curToy.clickable && !curToy.caught) {
        if (curToy.kind === 'bubbles' && curToy.count > 1) {
          const remaining = curToy.count - 1;
          mockDesktopPet = {
            ...mockDesktopPet,
            pose: 'happy',
            anim: 'hop',
            affection: Math.min(100, mockDesktopPet.affection + 1),
            bubbleText: `啪！戳破一颗泡泡，还剩 ${remaining} 颗～`,
            bubbleKind: 'chat',
            activeToy: {
              ...curToy,
              count: remaining,
              phase: curToy.phase + 1
            }
          };
          emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
          scheduleMockPetReset(3200);
          scheduleMockBubbleClear(2400);
          break;
        }
        clearMockToyTimers();
        const isBubbles = curToy.kind === 'bubbles';
        mockDesktopPet = {
          ...mockDesktopPet,
          pose: 'happy',
          anim: 'celebrate',
          mood: 'excited',
          affection: Math.min(100, mockDesktopPet.affection + 3),
          sceneBadge: 'sparkle',
          bubbleText: isBubbles ? '泡泡全部戳破啦！好解压～ ✨' : '成功抓住小蝴蝶！耶～ 🦋',
          bubbleKind: 'care',
          activeToy: {
            ...curToy,
            clickable: false,
            caught: true
          }
        };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
        scheduleMockToyStep(700, () => {
          if (mockDesktopPet.activeToy?.caught) {
            mockDesktopPet = { ...mockDesktopPet, activeToy: null };
            emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
          }
        });
        scheduleMockPetReset(1800);
        scheduleMockBubbleClear(2200);
        break;
      }

      if (mockDesktopPet.skitProp === 'box-hide') {
        clearMockToyTimers();
        mockDesktopPet = {
          ...mockDesktopPet,
          pose: 'happy',
          anim: 'celebrate',
          mood: 'excited',
          affection: Math.min(100, mockDesktopPet.affection + 3),
          skitProp: 'box-pop',
          sceneBadge: 'confetti',
          bubbleText: '当当当！被你从箱子里抓包啦～ 🎉',
          bubbleKind: 'care'
        };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
        scheduleMockPetReset(1900);
        scheduleMockBubbleClear(2400);
        break;
      }

      if (mockDesktopPet.sceneBadge && mockDesktopPet.sceneBadge.startsWith('gift-')) {
        clearMockToyTimers();
        mockDesktopPet = {
          ...mockDesktopPet,
          pose: 'happy',
          anim: 'celebrate',
          mood: 'happy',
          affection: Math.min(100, mockDesktopPet.affection + 4),
          sceneBadge: 'confetti',
          bubbleText: '小礼物收好啦，愿你今天顺顺利利！💖',
          bubbleKind: 'care'
        };
        emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
        scheduleMockPetReset(1700);
        scheduleMockBubbleClear(2300);
        break;
      }

      mockDesktopPet = {
        ...mockDesktopPet,
        pose: 'happy',
        anim: 'hop',
        mood: 'happy',
        affection: Math.min(100, mockDesktopPet.affection + 1),
        bubbleText: '嘿嘿，陪我玩真开心～',
        bubbleKind: 'chat'
      };
      emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
      scheduleMockPetReset(1500);
      scheduleMockBubbleClear(2000);
      break;
    }
  }
  return { ...mockDesktopPet };
}

export async function mockPetSetClickThrough(_enabled: boolean): Promise<void> {
  // No-op in browser preview
}

export async function mockExportNotesToFile(format: ExportFormat): Promise<FileExportDto> {
  await mockExportNotes(format);
  const ext = format === 'markdown' ? 'md' : 'json';
  const stamp = new Date().toISOString().slice(0, 10);
  const fileName = `zmemo-export-${stamp}.${ext}`;
  return {
    filePath: `~/Downloads/${fileName}`,
    fileName
  };
}

export async function mockExportDiagnostics(): Promise<DiagnosticsExportDto> {
  return {
    filePath: '~/Downloads/zmemo-diagnostics-preview.txt',
    entryCount: 1,
    hasCrashLog: false
  };
}

const BUILD_APP_VERSION =
  typeof __APP_VERSION__ !== 'undefined' && __APP_VERSION__ ? __APP_VERSION__ : '0.1.0';

export async function mockGetAppVersion(): Promise<string> {
  return BUILD_APP_VERSION;
}

export async function mockCheckForUpdate(): Promise<UpdateCheckResultDto> {
  const store = readStore();
  const source =
    store.settings.updateMirrorMode === 'direct'
      ? 'GitHub 直连'
      : store.settings.updateMirrorMode === 'custom' && store.settings.updateMirrorUrl
        ? `自定义镜像 (${new URL(store.settings.updateMirrorUrl).host})`
        : 'gh-proxy.com';
  return {
    currentVersion: BUILD_APP_VERSION,
    available: false,
    version: null,
    date: null,
    body: null,
    error: null,
    source
  };
}

export async function mockInstallUpdate(_options?: InstallUpdateOptions): Promise<void> {
  // No-op in browser preview
}

export function mockEmitUpdateDraftProbe(payload: UpdateDraftProbePayload): void {
  emitEvent(EVENT_UPDATE_DRAFT_PROBE, payload);
}

export function mockEmitUpdateDraftReply(payload: UpdateDraftReplyPayload): void {
  emitEvent(EVENT_UPDATE_DRAFT_REPLY, payload);
}

export function mockEmitUpdateDraftReady(payload: UpdateDraftReadyPayload): void {
  emitEvent(EVENT_UPDATE_DRAFT_READY, payload);
}

export function mockEmitDrawerFocusOverdue(): void {
  emitEvent(EVENT_DRAWER_FOCUS_OVERDUE, {});
}

let mockInWindowHost: InWindowPetHostDto = {
  hostLabel: 'drawer',
  hostKind: 'drawer',
  fromLabel: null,
  fromKind: null,
  reason: 'init',
  transferSeq: 0,
  availableTargets: [{ label: 'drawer', kind: 'drawer', title: '主列表' }]
};

function buildMockTargets(): InWindowPetTargetDto[] {
  const store = readStore();
  const list: InWindowPetTargetDto[] = [];
  if (!store.drawer.collapsed) {
    list.push({ label: 'drawer', kind: 'drawer', title: '主列表' });
  }
  for (const st of store.stickies) {
    if (!st.isOpen) continue;
    const kind = st.targetType as InWindowPetTargetKind;
    const title =
      kind === 'compose'
        ? '速记栏'
        : kind === 'list'
          ? '桌面列表'
          : kind === 'group'
            ? '分组便签'
            : '桌面便签';
    list.push({ label: `sticky-${st.id}`, kind, title });
  }
  return list;
}

export async function mockGetInWindowPetHost(): Promise<InWindowPetHostDto> {
  const targets = buildMockTargets();
  if (targets.length > 0 && !targets.some((t) => t.label === mockInWindowHost.hostLabel)) {
    mockInWindowHost = {
      ...mockInWindowHost,
      fromLabel: mockInWindowHost.hostLabel,
      fromKind: mockInWindowHost.hostKind,
      hostLabel: targets[0].label,
      hostKind: targets[0].kind,
      reason: 'evacuate',
      transferSeq: mockInWindowHost.transferSeq + 1,
      availableTargets: targets
    };
  } else {
    mockInWindowHost = { ...mockInWindowHost, availableTargets: targets };
  }
  return { ...mockInWindowHost };
}

export async function mockTransferInWindowPet(
  targetLabel: string | null,
  reason = 'summon'
): Promise<InWindowPetHostDto> {
  const targets = buildMockTargets();
  if (targets.length === 0) {
    return { ...mockInWindowHost, availableTargets: [] };
  }
  let chosen = targetLabel ? targets.find((t) => t.label === targetLabel) : undefined;
  if (!chosen && (reason === 'hop' || reason === 'autonomy') && targets.length >= 2) {
    const idx = targets.findIndex((t) => t.label === mockInWindowHost.hostLabel);
    chosen = targets[(idx + 1) % targets.length];
  }
  if (!chosen) {
    chosen = targets[0];
  }
  const changed = chosen.label !== mockInWindowHost.hostLabel;
  mockInWindowHost = {
    hostLabel: chosen.label,
    hostKind: chosen.kind,
    fromLabel: changed ? mockInWindowHost.hostLabel : mockInWindowHost.fromLabel,
    fromKind: changed ? mockInWindowHost.hostKind : mockInWindowHost.fromKind,
    reason,
    transferSeq: changed ? mockInWindowHost.transferSeq + 1 : mockInWindowHost.transferSeq,
    availableTargets: targets
  };
  emitEvent(EVENT_INWINDOW_PET_HOST, { ...mockInWindowHost });
  return { ...mockInWindowHost };
}

export async function mockGetPetAffection(): Promise<number> {
  return mockDesktopPet.affection;
}

export async function mockBumpPetAffection(delta: number): Promise<number> {
  mockDesktopPet = {
    ...mockDesktopPet,
    affection: Math.max(0, Math.min(100, mockDesktopPet.affection + delta))
  };
  return mockDesktopPet.affection;
}

const VALID_PREVIEW_SKINS: ReadonlySet<string> = new Set([
  'auto',
  'macos-native',
  'windows-native',
  'creamy-puppy',
  'strawberry-journal',
  'pixel-pet',
  'cloud-cat',
  'aurora-glass',
  'craft-paper',
  'cyber-neon'
]);

function readUrlSkinOverride(): string | null {
  if (typeof window === 'undefined') return null;
  try {
    const raw = new URLSearchParams(window.location.search).get('skin')?.trim().toLowerCase();
    return raw && VALID_PREVIEW_SKINS.has(raw) ? raw : null;
  } catch {
    return null;
  }
}

interface MockReminderEntry {
  noteId: string;
  triggeredRemindAt: number;
}

let mockReminderEntries: MockReminderEntry[] | null = null;
let mockReminderRevision = 0;

function seedMockRemindersFromUrl(): MockReminderEntry[] {
  const store = readStore();
  const now = Date.now();
  const params =
    typeof window !== 'undefined'
      ? new URLSearchParams(window.location.search)
      : new URLSearchParams();
  const mode = (params.get('mode') ?? 'single').trim().toLowerCase();
  const rawCount = Number(params.get('count') ?? '');
  const workGroup = store.groups[0] ?? null;
  const lifeGroup = store.groups[1] ?? null;
  const ideaGroup = store.groups[2] ?? null;

  const ensureNote = (
    id: string,
    title: string,
    remindAt: number,
    groupId: string | null
  ): MockReminderEntry => {
    const existing = store.notes.find((n) => n.id === id);
    if (existing) {
      existing.title = title;
      existing.remindAt = remindAt;
      existing.isDone = false;
      existing.isArchived = false;
      existing.deletedAt = null;
      existing.groupId = groupId;
    } else {
      store.notes.unshift({
        id,
        groupId,
        title,
        content: '',
        isDone: false,
        doneAt: null,
        isPinned: false,
        isMenubarPinned: false,
        isArchived: false,
        sortOrder: store.notes.length + 10,
        remindAt,
        createdAt: now - 3600_000,
        updatedAt: now - 60_000,
        version: 1,
        deviceId: store.deviceId,
        syncStatus: 'pending',
        deletedAt: null
      });
    }
    return { noteId: id, triggeredRemindAt: remindAt };
  };

  let entries: MockReminderEntry[];
  if (mode === 'long') {
    entries = [
      ensureNote(
        'rem_preview_long_1',
        '【发版前核对】请确认灰度配置 https://release.example.com/2026-q4/checklist-without-spaces-0123456789 以及支付回调验签、监控告警阈值与回滚演练记录全部无误',
        now - 30_000,
        workGroup?.id ?? null
      )
    ];
  } else if (mode === 'multi') {
    const total = Number.isFinite(rawCount) && rawCount >= 2 ? Math.min(12, Math.floor(rawCount)) : 6;
    const sampleSpecs: Array<{ title: string; offsetMs: number; groupId: string | null }> = [
      { title: '参加下午产品需求评审会', offsetMs: 12 * 60_000, groupId: workGroup?.id ?? null },
      { title: '回复客户接口联调进度邮件', offsetMs: 8 * 60_000, groupId: workGroup?.id ?? null },
      { title: '下楼取快递顺便买一杯热美式', offsetMs: 5 * 60_000, groupId: lifeGroup?.id ?? null },
      { title: '整理周五复盘文档的遗留问题清单与改进方案', offsetMs: 2 * 60_000, groupId: ideaGroup?.id ?? null },
      { title: '给妈妈打个电话确认周末聚餐时间', offsetMs: 60_000, groupId: lifeGroup?.id ?? null },
      { title: '核对下周迭代排期并同步测试同学', offsetMs: 15_000, groupId: workGroup?.id ?? null }
    ];
    entries = [];
    for (let i = 0; i < total; i += 1) {
      const spec = sampleSpecs[i % sampleSpecs.length];
      const suffix = i >= sampleSpecs.length ? ` (${i + 1})` : '';
      entries.push(
        ensureNote(
          `rem_preview_multi_${i + 1}`,
          `${spec.title}${suffix}`,
          now - spec.offsetMs,
          spec.groupId
        )
      );
    }
  } else {
    entries = [
      ensureNote(
        'rem_preview_single_1',
        '核对本周发版清单与接口字段',
        now - 10_000,
        workGroup?.id ?? null
      )
    ];
  }

  persistStore(store);
  return entries;
}

function buildMockReminderState(): ReminderCardStateDto {
  if (mockReminderEntries === null) {
    mockReminderEntries = seedMockRemindersFromUrl();
    mockReminderRevision += 1;
  }
  const store = readStore();
  const groupMap = new Map(store.groups.map((g) => [g.id, g]));
  const kept: MockReminderEntry[] = [];
  const items: ReminderCardItemDto[] = [];

  for (const entry of mockReminderEntries) {
    const note = store.notes.find((n) => n.id === entry.noteId);
    if (!note || note.deletedAt !== null || note.isDone || note.isArchived) continue;
    if (note.remindAt !== entry.triggeredRemindAt) continue;
    const group = note.groupId ? groupMap.get(note.groupId) : undefined;
    kept.push(entry);
    items.push({
      id: note.id,
      title: note.title,
      remindAt: entry.triggeredRemindAt,
      groupColor: group?.color ?? null,
      groupName: group?.name ?? null
    });
  }

  mockReminderEntries = kept;
  return { items, revision: mockReminderRevision };
}

function syncMockRemindersAfterNoteMutation(): void {
  if (mockReminderEntries === null) return;
  mockReminderRevision += 1;
  emitEvent(EVENT_REMINDER_STATE, buildMockReminderState());
}

export async function mockGetReminderState(): Promise<ReminderCardStateDto> {
  return buildMockReminderState();
}

export async function mockCompleteReminderNote(id: string): Promise<NoteDto | null> {
  const store = readStore();
  const target = store.notes.find((n) => n.id === id && n.deletedAt === null);
  let result: NoteDto | null = null;
  if (target) {
    if (!target.isDone) {
      const now = Date.now();
      target.isDone = true;
      target.doneAt = now;
      target.updatedAt = now;
      target.version += 1;
      target.syncStatus = 'pending';
      persistStore(store);
      emitEvent(EVENT_NOTES_CHANGED, { reason: 'note-toggled' });
    }
    result = stripDeleted(target);
  }
  if (mockReminderEntries !== null) {
    mockReminderEntries = mockReminderEntries.filter((e) => e.noteId !== id);
    mockReminderRevision += 1;
    emitEvent(EVENT_REMINDER_STATE, buildMockReminderState());
  }
  return result;
}

export async function mockDismissReminder(): Promise<void> {
  mockReminderEntries = [];
  mockReminderRevision += 1;
  emitEvent(EVENT_REMINDER_STATE, { items: [], revision: mockReminderRevision });
}

export async function mockResizeReminderWindow(_height: number): Promise<void> {
  // Browser preview adapts height natively via CSS
}

const MEMORY_STORAGE_KEY = 'zmemo.preview.pet_memory.v1';

function readMockMemory(): PetMemoryStore {
  if (typeof window === 'undefined') return createEmptyPetMemoryStore();
  try {
    const raw = window.localStorage.getItem(MEMORY_STORAGE_KEY);
    if (!raw) return createEmptyPetMemoryStore();
    const parsed = JSON.parse(raw) as Partial<PetMemoryStore>;
    if (!parsed || typeof parsed !== 'object') return createEmptyPetMemoryStore();
    return {
      ...createEmptyPetMemoryStore(),
      ...parsed,
      pets: parsed.pets && typeof parsed.pets === 'object' ? parsed.pets : {},
      daily: Array.isArray(parsed.daily) ? parsed.daily : [],
      celebratedDates: Array.isArray(parsed.celebratedDates) ? parsed.celebratedDates : [],
      memorySpokenKinds: Array.isArray(parsed.memorySpokenKinds) ? parsed.memorySpokenKinds : [],
      mealsTriggered: Array.isArray(parsed.mealsTriggered) ? parsed.mealsTriggered : [],
      mealsFed: Array.isArray(parsed.mealsFed) ? parsed.mealsFed : [],
      lastLineIndices:
        parsed.lastLineIndices && typeof parsed.lastLineIndices === 'object'
          ? parsed.lastLineIndices
          : {}
    };
  } catch {
    return createEmptyPetMemoryStore();
  }
}

function persistMockMemory(mem: PetMemoryStore): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(MEMORY_STORAGE_KEY, JSON.stringify(mem));
  } catch {
    // Ignore storage quota errors
  }
}

function resolveMockConcreteSpecies(species?: string): PetSpecies {
  if (species === 'xiaoman' || species === 'cat' || species === 'puppy' || species === 'pixel') {
    return species;
  }
  const store = readStore();
  const effectivePetId = urlPetPreview.petId ?? store.settings.petId;
  const skin = resolveSkinId(store.settings.skinId, store.settings.resolvedPlatform);
  return resolvePetSpecies(effectivePetId, skin) ?? 'puppy';
}

function buildMockMemorySummary(mem: PetMemoryStore, sp: PetSpecies): PetMemorySummaryDto {
  const store = readStore();
  const now = new Date();
  const today = localCivilDate(now);
  const todayStr = formatCivilDate(today);
  const profile = mem.pets[sp];
  const todayLogical = formatCivilDate(logicalDayForDate(now));
  const yesterdayLogical = formatCivilDate(addCivilDays(logicalDayForDate(now), -1));
  const todayRec = mem.daily.find((d) => d.day === todayLogical);
  const yRec = mem.daily.find((d) => d.day === yesterdayLogical);
  return {
    species: sp,
    birthday: profile?.birthday ?? null,
    adoptedDate: profile?.adoptedDate ?? null,
    firstSeenDate: profile?.firstSeenDate ?? todayStr,
    companionDays: urlPetPreview.days ?? computeCompanionDays(profile, today),
    todayDate: todayStr,
    todayCompleted: todayRec?.completedCount ?? 0,
    yesterdayCompleted: yRec?.completedCount ?? 0,
    petRoutineEnabled: store.settings.petRoutineEnabled !== false
  };
}

export async function mockGetPetMemorySummary(species?: string): Promise<PetMemorySummaryDto> {
  const sp = resolveMockConcreteSpecies(species);
  const mem = readMockMemory();
  const todayStr = formatCivilDate(localCivilDate(new Date()));
  if (!mem.pets[sp]?.firstSeenDate) {
    mem.pets[sp] = {
      birthday: mem.pets[sp]?.birthday ?? null,
      adoptedDate: mem.pets[sp]?.adoptedDate ?? null,
      firstSeenDate: todayStr
    };
    persistMockMemory(mem);
  }
  return buildMockMemorySummary(mem, sp);
}

export async function mockUpdatePetDates(input: UpdatePetDatesInput): Promise<PetMemorySummaryDto> {
  const sp = resolveMockConcreteSpecies(input.species);
  const today = localCivilDate(new Date());
  const todayStr = formatCivilDate(today);

  const validateOpt = (label: string, raw: string | null): string | null => {
    if (!raw || !raw.trim()) return null;
    const parsed = parseCivilDate(raw);
    if (!parsed) throw new Error(`${label}格式不正确`);
    if (daysBetweenCivil(today, parsed) < 0) throw new Error(`${label}不能选择未来的日期`);
    return formatCivilDate(parsed);
  };

  const birthday = validateOpt('生日', input.birthday);
  const adoptedDate = validateOpt('到家日', input.adoptedDate);
  const mem = readMockMemory();
  mem.pets[sp] = {
    birthday,
    adoptedDate,
    firstSeenDate: mem.pets[sp]?.firstSeenDate ?? todayStr
  };
  persistMockMemory(mem);
  const summary = buildMockMemorySummary(mem, sp);
  emitEvent(EVENT_PET_MEMORY_CHANGED, summary);
  return summary;
}

export async function mockPollPetLifeEvent(
  species: string,
  allowMeal: boolean,
  isTyping: boolean
): Promise<PetLifePollResultDto> {
  const sp = resolveMockConcreteSpecies(species);
  const store = readStore();
  const routineEnabled = store.settings.petRoutineEnabled !== false;
  const now = new Date();
  const today = localCivilDate(now);
  const todayStr = formatCivilDate(today);
  const mem = readMockMemory();

  if (!mem.pets[sp]?.firstSeenDate) {
    mem.pets[sp] = {
      birthday: mem.pets[sp]?.birthday ?? null,
      adoptedDate: mem.pets[sp]?.adoptedDate ?? null,
      firstSeenDate: todayStr
    };
    persistMockMemory(mem);
  }

  const companionDays = urlPetPreview.days ?? computeCompanionDays(mem.pets[sp], today);
  const nextCheckMs = msUntilNextRoutineCheck(routineEnabled, now);

  if (store.settings.petMode === 'desktop') {
    return { event: null, companionDays, nextCheckMs };
  }

  // Priority 3: Anniversary
  const anniv = evaluateAnniversary(mem, sp, today);
  if (anniv) {
    const text = formatAnniversaryLine(mem.lastLineIndices, sp, anniv);
    const celKey = `${sp}:${todayStr}`;
    if (!mem.celebratedDates.includes(celKey)) mem.celebratedDates.push(celKey);
    persistMockMemory(mem);
    return {
      event: {
        kind: 'anniversary',
        text,
        pose: 'happy',
        anim: 'celebrate',
        bubbleKind: 'care',
        anniversaryPrimary: anniv.primary,
        companionDays
      },
      companionDays,
      nextCheckMs
    };
  }

  // Priority 4: Meal wait
  const todayLogical = formatCivilDate(logicalDayForDate(now));
  if (routineEnabled && allowMeal && !isTyping) {
    const slot = getActiveMealSlot(now);
    if (slot) {
      if (mem.routineDay !== todayLogical) {
        mem.routineDay = todayLogical;
        mem.mealsTriggered = [];
        mem.mealsFed = [];
      }
      if (!mem.mealsTriggered.includes(slot)) {
        mem.mealsTriggered.push(slot);
        const text = pickNonRepeatingFromPool(mem.lastLineIndices, `${sp}:meal_wait`, MEAL_WAIT_LINES[sp]);
        persistMockMemory(mem);
        return {
          event: {
            kind: 'meal-wait',
            text,
            pose: 'sit',
            anim: 'perk',
            bubbleKind: 'care',
            mealSlot: slot,
            mealExpiresAtMs: now.getTime() + MEAL_WAIT_DURATION_MS,
            companionDays
          },
          companionDays,
          nextCheckMs
        };
      }
    }
  }

  // Priority 4b: Morning stretch
  if (routineEnabled && !isTyping && isMorningStretchWindow(now) && mem.morningStretchDay !== todayLogical) {
    mem.morningStretchDay = todayLogical;
    const text = pickNonRepeatingFromPool(
      mem.lastLineIndices,
      `${sp}:morning_stretch`,
      MORNING_STRETCH_LINES[sp]
    );
    persistMockMemory(mem);
    return {
      event: {
        kind: 'morning-stretch',
        text,
        pose: 'stand',
        anim: 'stretch',
        bubbleKind: 'care',
        companionDays
      },
      companionDays,
      nextCheckMs
    };
  }

  // Priority 5: Memory
  if (!isTyping) {
    const fact = evaluateMemoryFact(mem, now);
    if (fact) {
      const text = formatMemoryFactLine(mem.lastLineIndices, sp, fact);
      if (mem.memorySpokenDay !== todayLogical) {
        mem.memorySpokenDay = todayLogical;
        mem.memorySpokenCount = 0;
        mem.memorySpokenKinds = [];
      }
      mem.memorySpokenCount += 1;
      mem.lastMemorySpokenAt = now.getTime();
      if (!mem.memorySpokenKinds.includes(fact.kind)) mem.memorySpokenKinds.push(fact.kind);
      persistMockMemory(mem);
      return {
        event: {
          kind: 'memory',
          text,
          pose: 'sit',
          anim: 'perk',
          bubbleKind: 'care',
          companionDays
        },
        companionDays,
        nextCheckMs
      };
    }
  }

  return { event: null, companionDays, nextCheckMs };
}

export async function mockConsumePetMealFeed(
  species: string,
  mealSlot: string | null = null
): Promise<PetMealFeedResultDto> {
  const sp = resolveMockConcreteSpecies(species);
  const mem = readMockMemory();
  const line = pickNonRepeatingFromPool(mem.lastLineIndices, `${sp}:meal_eat`, MEAL_EAT_LINES[sp]);
  const todayLogical = formatCivilDate(logicalDayForDate(new Date()));
  if (mealSlot) {
    if (mem.routineDay !== todayLogical) {
      mem.routineDay = todayLogical;
      mem.mealsTriggered = [];
      mem.mealsFed = [];
    }
    if (!mem.mealsTriggered.includes(mealSlot)) mem.mealsTriggered.push(mealSlot);
    if (!mem.mealsFed.includes(mealSlot)) mem.mealsFed.push(mealSlot);
  }
  persistMockMemory(mem);
  return {
    line,
    anim: resolveFeedAnimForSpecies(sp),
    wasWaiting: Boolean(mealSlot)
  };
}

export async function mockPetOpenHub(tab?: string): Promise<void> {
  if (typeof window !== 'undefined') {
    const query = tab ? `?tab=${encodeURIComponent(tab)}` : '';
    window.open(
      `/hub.html${query}`,
      'zmemo-pet-hub',
      'width=540,height=680,menubar=no,toolbar=no,location=no,status=no'
    );
  }
}

export async function mockPetSetFocusMode(mode: PetFocusMode): Promise<AppSettingsDto> {
  const normalized = normalizePetFocusMode(mode);
  const updated = await mockUpdateSettings({ petFocusMode: normalized });
  mockDesktopPet = {
    ...mockDesktopPet,
    focusMode: normalized,
    ...(normalized === 'ghost' || normalized === 'hidden'
      ? {
          chasingCursor: false,
          ballActive: false,
          activeMicroEvent: null
        }
      : {}),
    ...(normalized === 'muted' || normalized === 'hidden'
      ? {
          bubbleText: null,
          activeMicroEvent: null
        }
      : {})
  };
  emitEvent(EVENT_PET_FOCUS_CHANGED, { focusMode: normalized });
  emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
  return updated;
}

export function mockEmitPetOpacityPreview(payload: PetOpacityPreviewPayload): void {
  const sanitized: PetOpacityPreviewPayload = {};
  if (typeof payload.petOpacity === 'number' && Number.isFinite(payload.petOpacity)) {
    sanitized.petOpacity = Math.min(100, Math.max(10, Math.round(payload.petOpacity)));
  }
  if (typeof payload.petGhostOpacity === 'number' && Number.isFinite(payload.petGhostOpacity)) {
    sanitized.petGhostOpacity = Math.min(100, Math.max(10, Math.round(payload.petGhostOpacity)));
  }
  emitEvent(EVENT_PET_OPACITY_PREVIEW, sanitized);
}

export function syncMockDesktopPetP1(
  patch: Pick<
    Partial<DesktopPetStateDto>,
    'activeProps' | 'expeditionActive' | 'hookState' | 'hookSummary' | 'activeMicroEvent'
  >
): void {
  mockDesktopPet = {
    ...mockDesktopPet,
    ...patch
  };
  emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
}

export function getMockActiveMicroEvent(): PetMicroEventDto | null {
  return mockDesktopPet.activeMicroEvent ? { ...mockDesktopPet.activeMicroEvent } : null;
}

export function setMockPetAffection(score: number): number {
  const clamped = Math.max(0, Math.min(100, Math.round(Number(score) || 0)));
  mockDesktopPet = {
    ...mockDesktopPet,
    affection: clamped
  };
  emitEvent(EVENT_DESKTOP_PET_STATE, { ...mockDesktopPet });
  return clamped;
}

export function getMockPetMemorySnapshot(): PetMemoryStore {
  const mem = readMockMemory();
  return {
    ...mem,
    pets: { ...mem.pets },
    daily: [...mem.daily],
    celebratedDates: [...mem.celebratedDates],
    memorySpokenKinds: [...mem.memorySpokenKinds],
    mealsTriggered: [...mem.mealsTriggered],
    mealsFed: [...mem.mealsFed],
    lastLineIndices: { ...mem.lastLineIndices }
  };
}

export async function mockCaptureClipboardToNote(
  openStickyOverride?: boolean
): Promise<ClipboardCaptureResultDto> {
  const store = readStore();
  let rawText = '';
  if (typeof navigator !== 'undefined' && navigator.clipboard?.readText) {
    try {
      rawText = (await navigator.clipboard.readText()) ?? '';
    } catch {
      rawText = '';
    }
  }
  const trimmed = rawText.trim();
  if (!trimmed) {
    const emptyRes: ClipboardCaptureResultDto = {
      ok: false,
      kind: 'empty',
      noteId: null,
      title: null,
      openedSticky: false,
      message: '剪贴板为空，暂无可保存的文本或截图'
    };
    emitEvent(EVENT_CLIPBOARD_CAPTURED, emptyRes);
    return emptyRes;
  }

  const normalized = trimmed.replace(/\r\n?/g, '\n');
  const lines = normalized.split('\n');
  const firstIdx = lines.findIndex((line) => line.trim().length > 0);
  const firstLine = (firstIdx >= 0 ? lines[firstIdx] : normalized).trim();
  let title: string;
  let content: string;
  if ([...firstLine].length <= 72) {
    title = firstLine;
    content = lines
      .slice(firstIdx + 1)
      .join('\n')
      .trim();
  } else {
    title = `${[...firstLine].slice(0, 72).join('').trimEnd()}…`;
    content = normalized;
  }

  const existing = store.notes.find(
    (n) =>
      n.deletedAt === null &&
      !n.isArchived &&
      n.title.trim() === title.trim() &&
      n.content.trim() === content.trim()
  );
  const duplicate = Boolean(existing);
  const note = existing ? stripDeleted(existing) : await mockCreateNote({ title, content });
  const shouldOpenSticky =
    openStickyOverride !== undefined
      ? openStickyOverride
      : normalizeClipboardCaptureMode(store.settings.clipboardCaptureMode) === 'sticky';
  let openedSticky = false;
  if (shouldOpenSticky) {
    try {
      await mockOpenStickyWindow({ targetType: 'note', targetId: note.id });
      openedSticky = true;
    } catch {
      openedSticky = false;
    }
  }
  const res: ClipboardCaptureResultDto = {
    ok: true,
    kind: 'text',
    noteId: note.id,
    title: note.title,
    openedSticky,
    duplicate,
    drawerWasCollapsed: store.drawer.collapsed,
    message: duplicate
      ? openedSticky
        ? '剪贴板内容已在清单中，已为你打开原便签'
        : '剪贴板内容已在清单中，未重复创建'
      : openedSticky
        ? '已将剪贴板内容撕成桌面便签'
        : '已将剪贴板内容存入抽屉'
  };
  emitEvent(EVENT_CLIPBOARD_CAPTURED, res);
  return res;
}

export function restoreMockPetMemorySnapshot(raw: unknown): void {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return;
  const candidate = raw as Partial<PetMemoryStore>;
  const merged: PetMemoryStore = {
    ...createEmptyPetMemoryStore(),
    ...candidate,
    pets:
      candidate.pets && typeof candidate.pets === 'object' && !Array.isArray(candidate.pets)
        ? candidate.pets
        : {},
    daily: Array.isArray(candidate.daily) ? candidate.daily : [],
    celebratedDates: Array.isArray(candidate.celebratedDates) ? candidate.celebratedDates : [],
    memorySpokenKinds: Array.isArray(candidate.memorySpokenKinds) ? candidate.memorySpokenKinds : [],
    mealsTriggered: Array.isArray(candidate.mealsTriggered) ? candidate.mealsTriggered : [],
    mealsFed: Array.isArray(candidate.mealsFed) ? candidate.mealsFed : [],
    lastLineIndices:
      candidate.lastLineIndices && typeof candidate.lastLineIndices === 'object'
        ? candidate.lastLineIndices
        : {}
  };
  persistMockMemory(merged);
  const sp = resolveMockConcreteSpecies();
  emitEvent(EVENT_PET_MEMORY_CHANGED, buildMockMemorySummary(merged, sp));
}

// ============================================================
// Mock Local Custom Pet Sprite Packs (Browser Preview)
// ============================================================

const mockCustomPetPacks = new Map<string, CustomPetPackDto>();
const mockCustomPetAssets = new Map<string, string>();

export function resolveMockPetPackAssetUrl(packId: string, relPath: string): string {
  return mockCustomPetAssets.get(`${packId}/${relPath}`) ?? '';
}

export async function mockListCustomPetPacks(): Promise<CustomPetPacksListDto> {
  const packs = Array.from(mockCustomPetPacks.values()).sort((a, b) =>
    a.name.localeCompare(b.name, 'zh-CN')
  );
  return {
    packsDir: '(browser-preview)/pet-packs',
    packs,
    warnings: []
  };
}

export async function mockImportCustomPetPack(
  input: ImportPetPackInput
): Promise<CustomPetPackDto> {
  const manifestFile = input.files.find(
    (f) => f.relPath.replace(/\\/g, '/').replace(/^\/+/, '') === 'manifest.json'
  );
  if (!manifestFile) {
    throw new Error('图集包缺少根目录 manifest.json');
  }
  const rawJson = atob(manifestFile.dataBase64.split(',').pop() ?? '');
  const parsed = JSON.parse(rawJson) as Record<string, unknown>;
  const rawId =
    (typeof parsed.id === 'string' && parsed.id.trim()) ||
    (input.packIdHint ?? '').trim().toLowerCase().replace(/[^a-z0-9_-]+/g, '-');
  const id = rawId.replace(/^[^a-z0-9]+/, '').slice(0, 48);
  if (!id || !/^[a-z0-9][a-z0-9_-]{0,47}$/.test(id)) {
    throw new Error('无效的图集包 ID（需使用小写字母、数字、- 或 _）');
  }
  const name =
    typeof parsed.name === 'string' && parsed.name.trim() ? parsed.name.trim().slice(0, 32) : id;
  const rawStates =
    parsed.states && typeof parsed.states === 'object'
      ? (parsed.states as Record<string, Record<string, unknown>>)
      : {};
  const states: Record<string, PetPackStateSpecDto> = {};
  for (const [k, v] of Object.entries(rawStates)) {
    if (!v || typeof v.src !== 'string' || !v.src.trim()) continue;
    const cols = Math.max(1, Math.min(32, Number(v.cols) || 1));
    const rows = Math.max(1, Math.min(32, Number(v.rows) || 1));
    const frameCount = Math.max(1, Math.min(cols * rows, Number(v.frameCount) || cols * rows));
    const rawFps = Number(v.fps) || 8;
    const isIdleLike = k === 'idle' || k === 'stand' || k === 'sit' || k === 'lie' || k === 'loaf' || k === 'sleep';
    const fps = Math.max(0.5, Math.min(isIdleLike ? 5 : 24, rawFps));
    states[k] = {
      src: v.src.replace(/\\/g, '/').replace(/^\/+/, ''),
      cols,
      rows,
      frameCount,
      fps,
      loop: v.loop !== false
    };
  }
  if (!states.idle) {
    throw new Error('manifest.json 的 states 至少需包含 idle 状态');
  }
  let totalBytes = 0;
  for (const file of input.files) {
    const clean = file.relPath.replace(/\\/g, '/').replace(/^\/+/, '');
    const b64 = file.dataBase64.split(',').pop() ?? '';
    totalBytes += Math.floor((b64.length * 3) / 4);
    const ext = clean.split('.').pop()?.toLowerCase();
    const mime =
      ext === 'png'
        ? 'image/png'
        : ext === 'webp'
          ? 'image/webp'
          : ext === 'svg'
            ? 'image/svg+xml'
            : null;
    if (mime) {
      mockCustomPetAssets.set(`${id}/${clean}`, `data:${mime};base64,${b64}`);
    }
  }
  const previewSrc =
    typeof parsed.preview === 'string' && parsed.preview.trim()
      ? parsed.preview.replace(/\\/g, '/').replace(/^\/+/, '')
      : states.idle.src;
  const now = Date.now();
  const pack: CustomPetPackDto = {
    id,
    petId: `custom:${id}`,
    name,
    author: typeof parsed.author === 'string' ? parsed.author.trim() || null : null,
    version: typeof parsed.version === 'string' ? parsed.version.trim() || null : null,
    description: typeof parsed.description === 'string' ? parsed.description.trim() || null : null,
    schemaVersion: Number(parsed.schemaVersion) || 1,
    previewSrc,
    previewUrl: resolveMockPetPackAssetUrl(id, previewSrc),
    defaultWidth: Math.max(68, Math.min(180, Number(parsed.defaultWidth) || 100)),
    habitProfile:
      parsed.habitProfile === 'puppy' || parsed.habitProfile === 'pixel'
        ? parsed.habitProfile
        : 'cat',
    groundY: Math.max(0.5, Math.min(1, Number(parsed.groundY) || 0.95)),
    facing: parsed.facing === 'left' ? 'left' : 'right',
    smoothTransition: parsed.smoothTransition !== false,
    walkSpeedRef: Math.max(24, Math.min(240, Number(parsed.walkSpeedRef) || 72)),
    idleMicroActions: parsed.idleMicroActions !== false,
    updatedAtMs: now,
    totalBytes,
    fileCount: input.files.length,
    animated: Object.keys(states).length > 1 || Object.values(states).some((s) => s.frameCount > 1),
    states
  };
  mockCustomPetPacks.set(id, pack);
  const list = await mockListCustomPetPacks();
  emitEvent(EVENT_PET_PACKS_CHANGED, list);
  return pack;
}

export async function mockDeleteCustomPetPack(
  packId: string
): Promise<DeleteCustomPetPackResultDto> {
  const deleted = mockCustomPetPacks.delete(packId);
  for (const key of Array.from(mockCustomPetAssets.keys())) {
    if (key.startsWith(`${packId}/`)) {
      mockCustomPetAssets.delete(key);
    }
  }
  const store = readStore();
  let fallbackPetId: PetId | null = null;
  if (store.settings.petId === `custom:${packId}`) {
    store.settings.petId = 'auto';
    fallbackPetId = 'auto';
    persistStore(store);
    emitEvent(EVENT_SETTINGS_CHANGED, { ...store.settings });
  }
  const list = await mockListCustomPetPacks();
  emitEvent(EVENT_PET_PACKS_CHANGED, list);
  return { deleted, fallbackPetId };
}

export async function mockOpenPetPacksDir(): Promise<string> {
  return '(browser-preview)/pet-packs';
}
