export type PlatformKind = 'macos' | 'windows' | 'linux';
export type DockSide = 'left' | 'right';
export type ListDensity = 'compact' | 'comfortable' | 'spacious';
export type UpdateMirrorMode = 'auto' | 'direct' | 'custom';
export type DrawerResizeEdge = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw';
export type StickyTargetType = 'note' | 'group' | 'list' | 'compose';
export type ExportFormat = 'markdown' | 'json';
export type RemindRepeat = 'daily' | 'weekdays' | 'weekly' | 'monthly';
export type BuiltinPetId = 'auto' | 'none' | 'puppy' | 'cat' | 'pixel' | 'xiaoman';
export type CustomPetId = `custom:${string}`;
export type PetId = BuiltinPetId | CustomPetId;
export type PetPackHabitProfile = 'cat' | 'puppy' | 'pixel';
export type PetPackFacing = 'right' | 'left';
export type PetPackStateKey =
  | 'idle'
  | 'stand'
  | 'sit'
  | 'lie'
  | 'loaf'
  | 'sleep'
  | 'walk'
  | 'run'
  | 'trot'
  | 'happy'
  | 'worried'
  | 'climb'
  | 'dangle'
  | 'fall'
  | 'eat'
  | 'petted'
  | 'peek'
  | 'blink_purr'
  | 'stand_to_lie'
  | 'stretch'
  | 'groom'
  | 'yawn'
  | 'knead'
  | 'scratch'
  | 'bat_paw'
  | 'belly_roll'
  | 'pounce'
  | 'alert'
  | 'pout';
export type PetMode = 'in-window' | 'desktop';
export type PetSize = 'auto' | 'small' | 'medium' | 'large' | 'xlarge';
export type PetActivityLevel = 'quiet' | 'balanced' | 'lively';
export type PetDesktopZoneMode = 'free' | 'bottom-strip';
export type PetStripAlign = 'left' | 'center' | 'right';
export type PetFocusMode = 'normal' | 'ghost' | 'hidden' | 'muted';
export type PetDoubleClickAction = 'ball' | 'hub' | 'pomodoro' | 'ghost';
export type PetEventFrequency = 'off' | 'low' | 'active';
export type ClipboardCaptureMode = 'drawer' | 'sticky';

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
  isPrivate?: boolean;
  sortOrder: number;
  remindAt: number | null;
  remindRepeat?: RemindRepeat | null;
  createdAt: number;
  updatedAt: number;
  deletedAt?: number | null;
  version: number;
  deviceId: string;
  syncStatus: 'pending' | 'synced';
}

export interface UpdateGroupInput {
  id: string;
  name?: string;
  color?: string;
}

export interface NoteBackupImportPreviewDto {
  groupsToAdd: number;
  groupsToUpdate: number;
  notesToAdd: number;
  notesToUpdate: number;
  notesSkipped: number;
  totalGroups: number;
  totalNotes: number;
}

export interface NoteBackupImportResultDto {
  groupsAdded: number;
  groupsUpdated: number;
  notesAdded: number;
  notesUpdated: number;
  notesSkipped: number;
}

export interface SavedAttachmentDto {
  filename: string;
  url: string;
  sizeBytes: number;
}

export interface ClipboardCaptureResultDto {
  ok: boolean;
  kind: 'text' | 'image' | 'empty';
  noteId: string | null;
  title: string | null;
  openedSticky: boolean;
  duplicate?: boolean;
  drawerWasCollapsed?: boolean;
  message: string;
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
  clickThrough: boolean;
  isOpen: boolean;
  boundAppId?: string | null;
  boundAppName?: string | null;
}

export interface RunningAppDto {
  appId: string;
  appName: string;
  isRecent?: boolean;
}

export interface HookJumpResultDto {
  jumped: boolean;
  targetName: string | null;
  fallbackToHub: boolean;
  message: string;
}

export interface AppSettingsDto {
  skinId: string;
  resolvedPlatform: PlatformKind;
  dockSide: DockSide;
  hoverExpandDelayMs: number;
  leaveCollapseDelayMs: number;
  autoArchiveDoneHours: number;
  globalShortcut: string;
  clickThroughShortcut?: string;
  clipboardCaptureShortcut?: string;
  clipboardCaptureMode?: ClipboardCaptureMode;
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
  petOpacity?: number;
  petGhostOpacity?: number;
  petMischiefEnabled: boolean;
  petRoutineEnabled?: boolean;
  petActivityLevel?: PetActivityLevel;
  petDesktopZoneMode?: PetDesktopZoneMode;
  petStripWidthPct?: number;
  petStripAlign?: PetStripAlign;
  petFocusMode?: PetFocusMode;
  petDoubleClickAction?: PetDoubleClickAction;
  petRpgEnabled?: boolean;
  petHookEnabled?: boolean;
  petHookPort?: number;
  petHookToken?: string;
  petSystemMetricsEnabled?: boolean;
  petEventFrequency?: PetEventFrequency;
  petSedentaryMinutes?: number;
  autoCheckUpdates: boolean;
  updateCheckIntervalMinutes: number;
  autoInstallUpdates: boolean;
  updateMirrorMode?: UpdateMirrorMode;
  updateMirrorUrl?: string;
  lastSeenVersion?: string | null;
  launchAtLogin: boolean;
  drawerWidth?: number;
  drawerHeight?: number;
  drawerSizeLocked?: boolean;
  drawerOpacity?: number;
  drawerRestoreOpacityOnHover?: boolean;
  drawerAlwaysOnTop?: boolean;
  drawerEdgeDockEnabled?: boolean;
  drawerCollapseOnBlur?: boolean;
  drawerCollapsedWidth?: number;
  fontSizePx?: number;
  listDensity?: ListDensity;
  defaultStickyOpacity?: number;
  reminderAutoDismissSeconds?: number;
  reminderPetAdvanceMinutes?: number;
}

export type UpdateSettingsInput = Partial<AppSettingsDto>;

export interface DrawerSizeDto {
  width: number;
  height: number;
}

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
  remindRepeat?: RemindRepeat | null;
  isPrivate?: boolean;
}

export interface UpdateNoteInput {
  id: string;
  title?: string;
  content?: string;
  groupId?: string | null;
  clearGroup?: boolean;
  isPinned?: boolean;
  isPrivate?: boolean;
  remindAt?: number | null;
  clearRemind?: boolean;
  remindRepeat?: RemindRepeat | null;
  clearRemindRepeat?: boolean;
  expectedVersion?: number;
  baseTitle?: string;
  baseContent?: string;
  baseGroupId?: string | null;
  baseRemindAt?: number | null;
  baseRemindRepeat?: RemindRepeat | null;
  baseIsPinned?: boolean;
  baseIsPrivate?: boolean;
}

export interface InstallUpdateOptions {
  confirmBeforeInstall?: boolean;
}

export interface UpdateDraftProbePayload {
  requestId: string;
  version: string;
  phase: 'pre-download' | 'pre-install';
}

export interface UpdateDraftReplyPayload {
  requestId: string;
  windowLabel: string;
  safe: boolean;
  reason?: string;
}

export interface UpdateDraftReadyPayload {
  windowLabel: string;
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
export type PetBubblePlacement = 'top' | 'left' | 'right' | 'bottom';
export type PetBowlState = 'none' | 'waiting' | 'eating';
export type ZMemoPerchKind = 'compose' | 'list' | 'note' | 'group' | 'drawer';

export type PetToyKind = 'laser' | 'butterfly' | 'bubbles' | 'paper-plane' | 'frisbee' | 'ufo';

export interface PetToyStateDto {
  kind: PetToyKind;
  x: number;
  y: number;
  vx: number;
  vy: number;
  visible: boolean;
  clickable: boolean;
  phase: number;
  count: number;
  caught: boolean;
}

export type PetSceneBadgeKind =
  | 'idea'
  | 'music'
  | 'sweat'
  | 'anger'
  | 'sparkle'
  | 'steam'
  | 'gift-star'
  | 'gift-fish'
  | 'gift-clover'
  | 'gift-crane'
  | 'night-moon'
  | 'work-laptop'
  | 'confetti';

export type PetSkitPropKind =
  | 'box-hide'
  | 'box-pop'
  | 'coffee-sniff'
  | 'plant-poke'
  | 'lamp-cozy'
  | 'book-read'
  | 'peek-edge'
  | 'taxi-hail'
  | 'taxi-board'
  | 'taxi-ride-a'
  | 'taxi-ride-b';

export interface PetMicroEventDto {
  id: string;
  kind: string;
  title: string;
  bubbleText: string;
  coinReward: number;
}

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
  focusMode?: PetFocusMode;
  pendingBoxes?: number;
  pomodoroActive?: boolean;
  pomodoroEndsAtMs?: number;
  pomodoroNoteId?: string | null;
  pomodoroNoteTitle?: string | null;
  activeProps?: string[];
  expeditionActive?: boolean;
  hookState?: string | null;
  hookSummary?: string | null;
  activeMicroEvent?: PetMicroEventDto | null;
  activeToy?: PetToyStateDto | null;
  sceneBadge?: PetSceneBadgeKind | null;
  skitProp?: PetSkitPropKind | null;
  bubblePlacement?: PetBubblePlacement;
  visibleTopInStage?: number;
  bubbleWingLeft?: number;
  bubbleWingRight?: number;
  bubbleWingBottom?: number;
  nativeToyActive?: boolean;
  toyWorldX?: number | null;
  toyWorldY?: number | null;
}

export type PetSignalKind =
  | 'note-added'
  | 'note-completed'
  | 'all-done'
  | 'typing'
  | 'overdue'
  | 'celebrate'
  | 'reminder'
  | 'reminder-soon'
  | 'pomodoro-completed';

export interface PetMenuLayoutDto {
  windowWidth: number;
  windowHeight: number;
  stageOffsetX: number;
  stageOffsetY: number;
  menuLeft: number;
  menuTop: number;
  menuWidth: number;
  menuMaxHeight: number;
  side: 'left' | 'right';
}

export interface PetSignalEvent {
  signal: PetSignalKind;
  count?: number;
  message?: string;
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
  | 'click-head'
  | 'click-belly'
  | 'click-tail'
  | 'tease-paw'
  | 'look-left'
  | 'look-right'
  | 'hover-greet'
  | 'ball'
  | 'wander'
  | 'sit'
  | 'climb-nearest'
  | 'return-to-window'
  | 'feed'
  | 'jump-to-zmemo'
  | 'mischief-now'
  | 'climb-edge'
  | 'dodge-corner'
  | 'toy-laser'
  | 'toy-butterfly'
  | 'toy-throw'
  | 'skit-now'
  | 'toy-interact'
  | 'trick'
  | 'off-work'
  | 'work-start';

export interface DiagnosticsExportDto {
  filePath: string;
  entryCount: number;
  hasCrashLog: boolean;
}

export interface FileExportDto {
  filePath: string;
  fileName: string;
}

export interface UpdateCheckResultDto {
  currentVersion: string;
  available: boolean;
  version: string | null;
  date: string | null;
  body: string | null;
  error: string | null;
  source?: string | null;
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

export interface PetPomodoroDto {
  active: boolean;
  durationMinutes: number;
  startedAtMs: number;
  endsAtMs: number;
  noteId: string | null;
  noteTitle: string | null;
  justCompletedNoteId: string | null;
  justCompletedNoteTitle: string | null;
}

export interface PetCatalogItemDto {
  id: string;
  name: string;
  category: 'snack' | 'prop' | 'automation';
  price: number;
  icon: string;
  description: string;
  hungerDelta: number;
  moodDelta: number;
  energyDelta: number;
  bondDelta: number;
  maxOwned: number;
}

export interface PetCatalogDto {
  items: PetCatalogItemDto[];
}

export interface ExpeditionRouteSummaryDto {
  id: string;
  name: string;
  icon: string;
  durationMinutes: number;
  energyCost: number;
  minCoins: number;
  maxCoins: number;
  description: string;
}

export interface ExpeditionRoutesDto {
  routes: ExpeditionRouteSummaryDto[];
}

export interface ActiveExpeditionDto {
  routeId: string;
  routeName: string;
  icon: string;
  durationMinutes: number;
  startedAtMs: number;
  endsAtMs: number;
}

export interface PetPostcardDto {
  id: string;
  routeId: string;
  routeName: string;
  title: string;
  story: string;
  icon: string;
  coinsEarned: number;
  bonusItemId: string | null;
  bonusItemName: string | null;
  createdAtMs: number;
}

export interface PetRpgStateDto {
  schemaVersion: number;
  level: number;
  xp: number;
  xpForNextLevel: number;
  bond: number;
  coins: number;
  hunger: number;
  moodScore: number;
  energized: boolean;
  energy: number;
  chargeProgress: number;
  chargeCycleTarget: number;
  boxCycleProgress: number;
  boxCycleTarget: number;
  pendingBoxes: number;
  inventory: Record<string, number>;
  activeProps: string[];
  pomodoro: PetPomodoroDto;
  totalPomodoroMinutes: number;
  totalPomodoroCount: number;
  totalBoxesOpened: number;
  activeExpedition?: ActiveExpeditionDto | null;
  postcards?: PetPostcardDto[];
  totalExpeditions?: number;
}

export interface AgentHookItemDto {
  agentId: string;
  label: string;
  state: string;
  note: string | null;
  updatedAtMs: number;
  expiresAtMs: number;
  sourceApp?: string | null;
  sourceBundleId?: string | null;
  sourceCwd?: string | null;
  sourcePid?: number | null;
}

export interface PetHookStatusDto {
  enabled: boolean;
  running: boolean;
  port: number;
  token: string;
  activeAgents: AgentHookItemDto[];
  primaryState: string | null;
  summary: string | null;
}

export type LocalAgentId = 'claude' | 'codex' | 'antigravity' | 'cursor' | 'gemini_cli';

export interface DetectedAgentHookDto {
  id: LocalAgentId | string;
  name: string;
  installed: boolean;
  hookEnabled: boolean;
  configPath: string;
  note: string | null;
}

export interface ToggleLocalAgentHookResultDto {
  agents: DetectedAgentHookDto[];
  hookStatus: PetHookStatusDto;
  autoToggledListener: 'started' | 'stopped' | null;
}

export interface PetBackupSummaryDto {
  level: number;
  bond: number;
  coins: number;
  postcardsCount: number;
  companionSpeciesCount: number;
}

export interface PetBackupExportDto {
  json: string;
  fileName: string;
  summary: PetBackupSummaryDto;
}

export interface PetBackupFileExportDto {
  filePath: string;
  fileName: string;
  summary: PetBackupSummaryDto;
}

export interface MysteryBoxRewardDto {
  rewardLabel: string;
  coinsAdded: number;
  itemId: string | null;
  itemName: string | null;
  state: PetRpgStateDto;
}

export interface PetHitRegion {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
}

export interface PetCursorProximityEvent {
  near: boolean;
  dx: number;
  dy: number;
  dist: number;
}

export interface PetFocusChangedPayload {
  focusMode: PetFocusMode;
}

export interface PetOpacityPreviewPayload {
  petOpacity?: number;
  petGhostOpacity?: number;
}

export interface PetPackStateSpecDto {
  src: string;
  cols: number;
  rows: number;
  frameCount: number;
  fps: number;
  loop: boolean;
}

export interface CustomPetPackDto {
  id: string;
  petId: CustomPetId;
  name: string;
  author?: string | null;
  version?: string | null;
  description?: string | null;
  schemaVersion: number;
  previewSrc: string;
  previewUrl: string;
  defaultWidth: number;
  habitProfile: PetPackHabitProfile;
  groundY: number;
  facing: PetPackFacing;
  smoothTransition: boolean;
  walkSpeedRef: number;
  idleMicroActions: boolean;
  updatedAtMs: number;
  totalBytes: number;
  fileCount: number;
  animated: boolean;
  states: Record<string, PetPackStateSpecDto>;
}

export interface ImportPetPackFileInput {
  relPath: string;
  dataBase64: string;
}

export interface ImportPetPackInput {
  packIdHint?: string | null;
  files: ImportPetPackFileInput[];
}

export interface CustomPetPacksListDto {
  packsDir: string;
  packs: CustomPetPackDto[];
  warnings: string[];
}

export interface DeleteCustomPetPackResultDto {
  deleted: boolean;
  fallbackPetId?: PetId | null;
}

export const EVENT_NOTES_CHANGED = 'zmemo://notes-changed' as const;
export const EVENT_CLIPBOARD_CAPTURED = 'zmemo://clipboard-captured' as const;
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
export const EVENT_UPDATE_DRAFT_PROBE = 'zmemo://update-draft-probe' as const;
export const EVENT_UPDATE_DRAFT_REPLY = 'zmemo://update-draft-reply' as const;
export const EVENT_UPDATE_DRAFT_READY = 'zmemo://update-draft-ready' as const;
export const EVENT_DRAWER_FOCUS_OVERDUE = 'zmemo://drawer-focus-overdue' as const;
export const EVENT_REMINDER_STATE = 'zmemo://reminder-state' as const;
export const EVENT_PET_MEMORY_CHANGED = 'zmemo://pet-memory-changed' as const;
export const EVENT_PET_RPG_CHANGED = 'zmemo://pet-rpg-changed' as const;
export const EVENT_PET_FOCUS_CHANGED = 'zmemo://pet-focus-changed' as const;
export const EVENT_PET_OPACITY_PREVIEW = 'zmemo://pet-opacity-preview' as const;
export const EVENT_PET_HOOK_CHANGED = 'zmemo://pet-hook-changed' as const;
export const EVENT_PET_MENU_DISMISS = 'zmemo://pet-menu-dismiss' as const;
export const EVENT_PET_CURSOR_PROXIMITY = 'zmemo://pet-cursor-proximity' as const;
export const EVENT_PET_PACKS_CHANGED = 'zmemo://pet-packs-changed' as const;

export type UnlistenFn = () => void;
