export type PlatformKind = 'macos' | 'windows' | 'linux';
export type DockSide = 'left' | 'right';
export type StickyTargetType = 'note' | 'group';
export type ExportFormat = 'markdown' | 'json';
export type PetId = 'auto' | 'none' | 'puppy' | 'cat' | 'pixel';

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
}

export interface DrawerStateDto {
  collapsed: boolean;
  pinned: boolean;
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

export const EVENT_NOTES_CHANGED = 'zmemo://notes-changed' as const;
export const EVENT_DRAWER_STATE = 'zmemo://drawer-state' as const;
export const EVENT_SETTINGS_CHANGED = 'zmemo://settings-changed' as const;
export const EVENT_STICKY_SLEEP = 'zmemo://sticky-sleep' as const;

export type UnlistenFn = () => void;
