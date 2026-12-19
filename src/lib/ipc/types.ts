export type PlatformKind = 'macos' | 'windows' | 'linux';
export type DockSide = 'left' | 'right';
export type StickyTargetType = 'note' | 'group' | 'list' | 'compose';
export type ExportFormat = 'markdown' | 'json';
export type PetId = 'auto' | 'none' | 'puppy' | 'cat' | 'pixel' | 'xiaoman';
export type PetMode = 'in-window' | 'desktop';
export type PetSize = 'auto' | 'small' | 'medium' | 'large' | 'xlarge';

export interface GroupDto {
  id: string;
  name: string;
  color: string;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
  version: number;
}

export interface NoteDto {
  id: string;
  groupId: string | null;
  title: string;
  content: string;
  isDone: boolean;
  doneAt: number | null;
  isPinned: boolean;
  isMenubarPinned: boolean;
  isArchived: boolean;
  sortOrder: number;
  remindAt: number | null;
  createdAt: number;
  updatedAt: number;
  version: number;
  deviceId: string;
  syncStatus: 'pending' | 'synced';
}

export interface StickyWindowDto {
  id: string;
  targetType: StickyTargetType;
  targetId: string;
  skinId: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
  alwaysOnTop: boolean;
  isOpen: boolean;
}

export interface AppSettingsDto {
  skinId: string;
  resolvedPlatform: PlatformKind;
  dockSide: DockSide;
  hoverExpandDelayMs: number;
  leaveCollapseDelayMs: number;
  autoArchiveDoneHours: number;
  globalShortcut: string;
  soundEnabled: boolean;
  contentProtected: boolean;
  showInDockOrTaskbar: boolean;
  customStickerDataUrl: string | null;
  customStickerLabel: string | null;
  onboardingDone: boolean;
  petId: PetId;
  petInteractive: boolean;
  petMode: PetMode;
  petSize?: PetSize;
  petMischiefEnabled: boolean;
  petRoutineEnabled?: boolean;
  autoCheckUpdates: boolean;
  updateCheckIntervalMinutes: number;
  autoInstallUpdates: boolean;
  launchAtLogin: boolean;
}

export type UpdateSettingsInput = Partial<AppSettingsDto>;

export interface DrawerStateDto {
  collapsed: boolean;
  pinned: boolean;
  docked: boolean;
  dockSide: DockSide;
  sleeping: boolean;
}

export interface SyncStatusDto {
  enabled: boolean;
  provider: string;
  deviceId: string;
  pendingCount: number;
  lastSyncCursor: string | null;
}

export interface CreateGroupInput {
  name: string;
  color: string;
}

export interface ListNotesQuery {
  groupId?: string | null;
  includeArchived?: boolean;
  search?: string | null;
}

export interface CreateNoteInput {
  title: string;
  content?: string;
  groupId?: string | null;
  remindAt?: number | null;
}

export interface UpdateNoteInput {
  id: string;
  title?: string;
  content?: string;
  groupId?: string | null;
  clearGroup?: boolean;
  isPinned?: boolean;
  remindAt?: number | null;
  clearRemind?: boolean;
}

export interface OpenStickyInput {
  targetType: StickyTargetType;
  targetId: string;
  skinId?: string | null;
}

export interface NotesChangedEvent {
  reason: string;
}

export interface StickySleepEvent {
  label: string;
  sleeping: boolean;
}

export interface StickyHoverEvent {
  label: string;
  hovered: boolean;
}

export interface NativeHoverEvent {
  inside: boolean;
  localY: number | null;
  windowHeight: number | null;
}

export interface DrawerFocusEvent {
  focused: boolean;
}

export interface DockProximityEvent {
  side: 'left' | 'right';
  strength: number;
  snapped: boolean;
}

export type PetSurfaceKind =
  | 'floor'
  | 'window-top'
  | 'climb-left'
  | 'climb-right'
  | 'air'
  | 'drag';

export type DesktopPetPose =
  | 'sit'
  | 'stand'
  | 'lie'
  | 'walk'
  | 'sleep'
  | 'happy'
  | 'worried'
  | 'dangle'
  | 'climb'
  | 'fall'
  | 'petted';

export type PetMoodKind = 'happy' | 'cozy' | 'needy' | 'mischief' | 'sleepy' | 'excited';
export type PetBubbleKind = 'chat' | 'note' | 'care' | 'mischief';
export type PetBowlState = 'none' | 'waiting' | 'eating';
export type ZMemoPerchKind = 'compose' | 'list' | 'note' | 'group' | 'drawer';

export interface DesktopPetStateDto {
  x: number;
  y: number;
  moveSpeed?: number;
  facing: 'left' | 'right';
  surface: PetSurfaceKind;
  pose: DesktopPetPose;
  anim: string;
  chasingCursor: boolean;
  sleeping: boolean;
  bubbleText: string | null;
  ballActive: boolean;
  ballX: number;
  ballY: number;
  mood: PetMoodKind;
  affection: number;
  bubbleKind: PetBubbleKind;
  anchoredZmemoType: ZMemoPerchKind | null;
  spriteWidth?: number;
  windowSize?: number;
  dragTiltDeg?: number;
  landingImpact?: number;
  typingPace?: 'normal' | 'fast';
  bowlState?: PetBowlState;
  companionDays?: number;
}

export type PetSignalKind =
  | 'note-added'
  | 'note-completed'
  | 'all-done'
  | 'typing'
  | 'overdue'
  | 'celebrate'
  | 'reminder';

export interface PetSignalEvent {
  signal: PetSignalKind;
  count?: number;
}

export type InWindowPetTargetKind = 'drawer' | 'compose' | 'list' | 'group' | 'note';

export interface InWindowPetTargetDto {
  label: string;
  kind: InWindowPetTargetKind;
  title: string;
}

export interface InWindowPetHostDto {
  hostLabel: string;
  hostKind: InWindowPetTargetKind;
  fromLabel: string | null;
  fromKind: InWindowPetTargetKind | null;
  reason: string;
  transferSeq: number;
  availableTargets: InWindowPetTargetDto[];
}

export type DesktopPetAction =
  | 'petted'
  | 'click'
  | 'ball'
  | 'wander'
  | 'sit'
  | 'climb-nearest'
  | 'return-to-window'
  | 'feed'
  | 'jump-to-zmemo'
  | 'mischief-now'
  | 'climb-edge'
  | 'dodge-corner';

export interface DiagnosticsExportDto {
  filePath: string;
  entryCount: number;
  hasCrashLog: boolean;
}

export interface UpdateCheckResultDto {
  currentVersion: string;
  available: boolean;
  version: string | null;
  date: string | null;
  body: string | null;
  error: string | null;
}

export interface UpdateProgressEvent {
  phase: 'downloading' | 'installing' | 'restarting';
  downloaded: number;
  total: number | null;
  percent: number | null;
}

export interface ReminderCardItemDto {
  id: string;
  title: string;
  remindAt: number;
  groupColor: string | null;
  groupName: string | null;
}

export interface ReminderCardStateDto {
  items: ReminderCardItemDto[];
  revision: number;
}

export interface PetMemorySummaryDto {
  species: 'xiaoman' | 'cat' | 'puppy' | 'pixel';
  birthday: string | null;
  adoptedDate: string | null;
  firstSeenDate: string;
  companionDays: number;
  todayDate: string;
  todayCompleted: number;
  yesterdayCompleted: number;
  petRoutineEnabled: boolean;
}

export interface UpdatePetDatesInput {
  species: 'xiaoman' | 'cat' | 'puppy' | 'pixel';
  birthday: string | null;
  adoptedDate: string | null;
}

export interface PetLifeEventDto {
  kind: 'anniversary' | 'meal-wait' | 'memory' | 'morning-stretch';
  text: string;
  pose: DesktopPetPose;
  anim: string;
  bubbleKind: PetBubbleKind;
  mealSlot?: 'breakfast' | 'lunch' | 'dinner';
  mealExpiresAtMs?: number;
  anniversaryPrimary?: 'birthday' | 'adoption' | 'milestone';
  companionDays: number;
}

export interface PetLifePollResultDto {
  event: PetLifeEventDto | null;
  companionDays: number;
  nextCheckMs: number;
}

export interface PetMealFeedResultDto {
  line: string;
  anim: 'eat' | 'pixel-charge';
  wasWaiting: boolean;
}

export const EVENT_NOTES_CHANGED = 'zmemo://notes-changed' as const;
export const EVENT_DRAWER_STATE = 'zmemo://drawer-state' as const;
export const EVENT_DRAWER_FOCUS = 'zmemo://drawer-focus' as const;
export const EVENT_SETTINGS_CHANGED = 'zmemo://settings-changed' as const;
export const EVENT_STICKY_SLEEP = 'zmemo://sticky-sleep' as const;
export const EVENT_STICKY_HOVER = 'zmemo://sticky-hover' as const;
export const EVENT_NATIVE_HOVER = 'zmemo://native-hover' as const;
export const EVENT_DOCK_PROXIMITY = 'zmemo://dock-proximity' as const;
export const EVENT_DESKTOP_PET_STATE = 'zmemo://desktop-pet-state' as const;
export const EVENT_PET_SIGNAL = 'zmemo://pet-signal' as const;
export const EVENT_INWINDOW_PET_HOST = 'zmemo://inwindow-pet-host' as const;
export const EVENT_UPDATE_PROGRESS = 'zmemo://update-progress' as const;
export const EVENT_REMINDER_STATE = 'zmemo://reminder-state' as const;
export const EVENT_PET_MEMORY_CHANGED = 'zmemo://pet-memory-changed' as const;

export type UnlistenFn = () => void;
