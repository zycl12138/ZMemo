import { invoke } from '@tauri-apps/api/core';
import { LogicalSize } from '@tauri-apps/api/dpi';
import { emit, listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  mockBumpPetAffection,
  mockCaptureClipboardToNote,
  mockCheckForUpdate,
  mockCloseStickyWindow,
  mockCompleteReminderNote,
  mockConsumePetMealFeed,
  mockCreateGroup,
  mockCreateNote,
  mockDeleteCustomPetPack,
  mockDeleteGroup,
  mockDeleteNote,
  mockDeleteNoteAttachment,
  mockDismissReminder,
  mockDrawerCollapse,
  mockDrawerDragEnd,
  mockDrawerExpand,
  mockDrawerResizeEnd,
  mockDrawerResizeMove,
  mockDrawerResizeStart,
  mockDrawerSetBackdropVibrancy,
  mockDrawerSetDockSide,
  mockDrawerSetPeek,
  mockDrawerSetPinned,
  mockEmitPetOpacityPreview,
  mockEmitPetSignal,
  mockEmitDrawerFocusOverdue,
  mockEmitUpdateDraftProbe,
  mockEmitUpdateDraftReady,
  mockEmitUpdateDraftReply,
  mockEmptyTrash,
  mockExportDiagnostics,
  mockExportNotes,
  mockExportNotesToFile,
  mockForceShowStickyWindow,
  mockGetAppVersion,
  mockGetDesktopPetState,
  mockGetDrawerState,
  mockGetInWindowPetHost,
  mockGetPetAffection,
  mockGetPetMemorySummary,
  mockGetReminderState,
  mockGetSettings,
  mockGetStickyWindow,
  mockGetSyncStatus,
  mockImportCustomPetPack,
  mockImportNotesJson,
  mockInstallUpdate,
  mockListCustomPetPacks,
  mockListDeletedNotes,
  mockListGroups,
  mockListNotes,
  mockListRunningApps,
  mockListStickyWindows,
  mockListen,
  mockOpenExternalUrl,
  mockOpenPetPacksDir,
  mockOpenStickyWindow,
  mockPetDragEnd,
  mockPetDragMove,
  mockPetDragStart,
  mockPetOpenHub,
  mockPetSetChaseCursor,
  mockPetSetClickThrough,
  mockPetSetFocusMode,
  mockPetTriggerAction,
  mockPinNoteToMenubar,
  mockPollPetLifeEvent,
  mockPreviewNotesImport,
  mockPurgeNote,
  mockResizeReminderWindow,
  mockRestoreAllClickThrough,
  mockRestoreNote,
  mockRunAutoArchive,
  mockSaveNoteAttachment,
  mockSetNoteArchived,
  mockSetStickyAlwaysOnTop,
  mockSetStickyBoundApp,
  mockSetStickyClickThrough,
  mockSetStickySkin,
  mockToggleNoteDone,
  mockTransferInWindowPet,
  mockUpdateGroup,
  mockUpdateNote,
  mockUpdatePetDates,
  mockUpdateSettings,
  resolveMockAttachmentUrl,
  resolveMockPetPackAssetUrl
} from './mock';
import {
  EVENT_CLIPBOARD_CAPTURED,
  EVENT_DESKTOP_PET_STATE,
  EVENT_DRAWER_FOCUS_OVERDUE,
  EVENT_DOCK_PROXIMITY,
  EVENT_DRAWER_FOCUS,
  EVENT_DRAWER_STATE,
  EVENT_INWINDOW_PET_HOST,
  EVENT_NATIVE_HOVER,
  EVENT_NOTES_CHANGED,
  EVENT_PET_FOCUS_CHANGED,
  EVENT_PET_HOOK_CHANGED,
  EVENT_PET_MEMORY_CHANGED,
  EVENT_PET_MENU_DISMISS,
  EVENT_PET_CURSOR_PROXIMITY,
  EVENT_PET_OPACITY_PREVIEW,
  EVENT_PET_PACKS_CHANGED,
  EVENT_PET_RPG_CHANGED,
  EVENT_PET_SIGNAL,
  EVENT_REMINDER_STATE,
  EVENT_SETTINGS_CHANGED,
  EVENT_STICKY_HOVER,
  EVENT_STICKY_SLEEP,
  EVENT_UPDATE_DRAFT_PROBE,
  EVENT_UPDATE_DRAFT_READY,
  EVENT_UPDATE_DRAFT_REPLY,
  EVENT_UPDATE_PROGRESS,
  type AppSettingsDto,
  type ClipboardCaptureResultDto,
  type CreateGroupInput,
  type CreateNoteInput,
  type CustomPetPackDto,
  type CustomPetPacksListDto,
  type DeleteCustomPetPackResultDto,
  type DesktopPetAction,
  type DesktopPetStateDto,
  type DetectedAgentHookDto,
  type DiagnosticsExportDto,
  type DockProximityEvent,
  type DockSide,
  type DrawerFocusEvent,
  type DrawerResizeEdge,
  type DrawerSizeDto,
  type DrawerStateDto,
  type ExpeditionRoutesDto,
  type ExportFormat,
  type FileExportDto,
  type GroupDto,
  type HookJumpResultDto,
  type InWindowPetHostDto,
  type ImportPetPackInput,
  type InstallUpdateOptions,
  type ListNotesQuery,
  type MysteryBoxRewardDto,
  type NativeHoverEvent,
  type NoteBackupImportPreviewDto,
  type NoteBackupImportResultDto,
  type NoteDto,
  type NotesChangedEvent,
  type OpenStickyInput,
  type PetBackupExportDto,
  type PetBackupFileExportDto,
  type PetCatalogDto,
  type PetCursorProximityEvent,
  type PetFocusChangedPayload,
  type PetFocusMode,
  type PetHitRegion,
  type PetHookStatusDto,
  type PetLifePollResultDto,
  type PetMealFeedResultDto,
  type PetMemorySummaryDto,
  type PetMenuLayoutDto,
  type PetOpacityPreviewPayload,
  type PetRpgStateDto,
  type PetSignalEvent,
  type PetSignalKind,
  type PlatformKind,
  type ReminderCardStateDto,
  type RunningAppDto,
  type SavedAttachmentDto,
  type StickyHoverEvent,
  type StickySleepEvent,
  type StickyWindowDto,
  type SyncStatusDto,
  type ToggleLocalAgentHookResultDto,
  type UnlistenFn,
  type UpdateCheckResultDto,
  type UpdateDraftProbePayload,
  type UpdateDraftReadyPayload,
  type UpdateDraftReplyPayload,
  type UpdateGroupInput,
  type UpdateNoteInput,
  type UpdatePetDatesInput,
  type UpdateProgressEvent,
  type UpdateSettingsInput
} from './types';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function detectInitialPlatform(): PlatformKind {
  return typeof navigator !== 'undefined' && /windows/i.test(navigator.userAgent)
    ? 'windows'
    : 'macos';
}

export function getCurrentWindowLabel(): string {
  if (isTauriRuntime()) {
    try {
      return getCurrentWindow().label;
    } catch {
      return 'drawer';
    }
  }
  if (typeof window !== 'undefined') {
    if (window.location.pathname.endsWith('pet.html')) {
      return 'desktop-pet';
    }
    if (window.location.pathname.endsWith('reminder.html')) {
      return 'reminder-card';
    }
    if (window.location.pathname.endsWith('hub.html')) {
      return 'pet-hub';
    }
    const params = new URLSearchParams(window.location.search);
    const id = params.get('id');
    if (id) return `sticky-${id}`;
  }
  return 'drawer';
}

// ============================================================
// Groups & Notes CRUD
// ============================================================

export async function listGroups(): Promise<GroupDto[]> {
  if (!isTauriRuntime()) return mockListGroups();
  return invoke<GroupDto[]>('list_groups');
}

export async function createGroup(input: CreateGroupInput): Promise<GroupDto> {
  if (!isTauriRuntime()) return mockCreateGroup(input);
  return invoke<GroupDto>('create_group', { input });
}

export async function updateGroup(input: UpdateGroupInput): Promise<GroupDto> {
  if (!isTauriRuntime()) return mockUpdateGroup(input);
  return invoke<GroupDto>('update_group', { input });
}

export async function deleteGroup(id: string): Promise<void> {
  if (!isTauriRuntime()) return mockDeleteGroup(id);
  return invoke<void>('delete_group', { id });
}

export async function listNotes(query: ListNotesQuery = {}): Promise<NoteDto[]> {
  if (!isTauriRuntime()) return mockListNotes(query);
  return invoke<NoteDto[]>('list_notes', { query });
}

export async function createNote(input: CreateNoteInput): Promise<NoteDto> {
  if (!isTauriRuntime()) return mockCreateNote(input);
  return invoke<NoteDto>('create_note', { input });
}

export async function updateNote(input: UpdateNoteInput): Promise<NoteDto> {
  if (!isTauriRuntime()) return mockUpdateNote(input);
  return invoke<NoteDto>('update_note', { input });
}

export async function toggleNoteDone(id: string): Promise<NoteDto> {
  if (!isTauriRuntime()) return mockToggleNoteDone(id);
  return invoke<NoteDto>('toggle_note_done', { id });
}

export async function setNoteArchived(id: string, archived: boolean): Promise<NoteDto> {
  if (!isTauriRuntime()) return mockSetNoteArchived(id, archived);
  return invoke<NoteDto>('set_note_archived', { id, archived });
}

export async function pinNoteToMenubar(id: string | null): Promise<void> {
  if (!isTauriRuntime()) return mockPinNoteToMenubar(id);
  return invoke<void>('pin_note_to_menubar', { id });
}

export async function deleteNote(id: string): Promise<void> {
  if (!isTauriRuntime()) return mockDeleteNote(id);
  return invoke<void>('delete_note', { id });
}

export async function restoreNote(id: string): Promise<NoteDto> {
  if (!isTauriRuntime()) return mockRestoreNote(id);
  return invoke<NoteDto>('restore_note', { id });
}

export async function listDeletedNotes(): Promise<NoteDto[]> {
  if (!isTauriRuntime()) return mockListDeletedNotes();
  return invoke<NoteDto[]>('list_deleted_notes');
}

export async function purgeNote(id: string): Promise<boolean> {
  if (!isTauriRuntime()) return mockPurgeNote(id);
  return invoke<boolean>('purge_note', { id });
}

export async function emptyTrash(): Promise<number> {
  if (!isTauriRuntime()) return mockEmptyTrash();
  return invoke<number>('empty_trash');
}

export async function runAutoArchive(): Promise<number> {
  if (!isTauriRuntime()) return mockRunAutoArchive();
  return invoke<number>('run_auto_archive');
}

export async function exportNotes(format: ExportFormat): Promise<string> {
  if (!isTauriRuntime()) return mockExportNotes(format);
  return invoke<string>('export_notes', { format });
}

export async function exportNotesToFile(format: ExportFormat): Promise<FileExportDto> {
  if (!isTauriRuntime()) return mockExportNotesToFile(format);
  return invoke<FileExportDto>('export_notes_to_file', { format });
}

export async function previewNotesImport(rawJson: string): Promise<NoteBackupImportPreviewDto> {
  if (!isTauriRuntime()) return mockPreviewNotesImport(rawJson);
  return invoke<NoteBackupImportPreviewDto>('preview_notes_import', { rawJson });
}

export async function importNotesJson(rawJson: string): Promise<NoteBackupImportResultDto> {
  if (!isTauriRuntime()) return mockImportNotesJson(rawJson);
  return invoke<NoteBackupImportResultDto>('import_notes_json', { rawJson });
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauriRuntime()) return mockOpenExternalUrl(url);
  return invoke<void>('open_external_url', { url });
}

export async function saveNoteAttachment(dataBase64: string): Promise<SavedAttachmentDto> {
  if (!isTauriRuntime()) return mockSaveNoteAttachment(dataBase64);
  return invoke<SavedAttachmentDto>('save_note_attachment', { dataBase64 });
}

export async function deleteNoteAttachment(filename: string): Promise<boolean> {
  if (!isTauriRuntime()) return mockDeleteNoteAttachment(filename);
  return invoke<boolean>('delete_note_attachment', { filename });
}

export async function captureClipboardToNote(
  openStickyOverride?: boolean
): Promise<ClipboardCaptureResultDto> {
  if (!isTauriRuntime()) return mockCaptureClipboardToNote(openStickyOverride);
  return invoke<ClipboardCaptureResultDto>(
    'capture_clipboard_to_note',
    openStickyOverride !== undefined ? { openStickyOverride } : {}
  );
}

export function resolveAttachmentUrl(filename: string): string {
  const safe = filename.trim();
  if (!safe) return '';
  if (!isTauriRuntime()) {
    return resolveMockAttachmentUrl(safe);
  }
  return detectInitialPlatform() === 'windows'
    ? `http://zmemo-att.localhost/${safe}`
    : `zmemo-att://localhost/${safe}`;
}

export function resolvePetPackAssetUrl(
  packId: string,
  relPath: string,
  version?: number
): string {
  const safeId = packId.trim();
  const safePath = relPath.trim().replace(/\\/g, '/').replace(/^\/+/, '');
  if (!safeId || !safePath) return '';
  if (!isTauriRuntime()) {
    return resolveMockPetPackAssetUrl(safeId, safePath);
  }
  const encodedPath = safePath
    .split('/')
    .map((seg) => encodeURIComponent(seg))
    .join('/');
  const suffix = typeof version === 'number' && Number.isFinite(version) && version > 0 ? `?v=${Math.round(version)}` : '';
  return detectInitialPlatform() === 'windows'
    ? `http://zmemo-pet.localhost/${encodeURIComponent(safeId)}/${encodedPath}${suffix}`
    : `zmemo-pet://localhost/${encodeURIComponent(safeId)}/${encodedPath}${suffix}`;
}

export async function listCustomPetPacks(): Promise<CustomPetPacksListDto> {
  if (!isTauriRuntime()) return mockListCustomPetPacks();
  return invoke<CustomPetPacksListDto>('list_custom_pet_packs');
}

export async function importCustomPetPack(
  input: ImportPetPackInput
): Promise<CustomPetPackDto> {
  if (!isTauriRuntime()) return mockImportCustomPetPack(input);
  return invoke<CustomPetPackDto>('import_custom_pet_pack', { input });
}

export async function deleteCustomPetPack(
  packId: string
): Promise<DeleteCustomPetPackResultDto> {
  if (!isTauriRuntime()) return mockDeleteCustomPetPack(packId);
  return invoke<DeleteCustomPetPackResultDto>('delete_custom_pet_pack', { packId });
}

export async function openPetPacksDir(): Promise<string> {
  if (!isTauriRuntime()) return mockOpenPetPacksDir();
  return invoke<string>('open_pet_packs_dir');
}

export async function onPetPacksChanged(
  handler: (list: CustomPetPacksListDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<CustomPetPacksListDto>(EVENT_PET_PACKS_CHANGED, handler);
  }
  return listen<CustomPetPacksListDto>(EVENT_PET_PACKS_CHANGED, (event) =>
    handler(event.payload)
  );
}

// ============================================================
// Main Drawer Docking & Window Control
// ============================================================

export async function getDrawerState(): Promise<DrawerStateDto> {
  if (!isTauriRuntime()) return mockGetDrawerState();
  return invoke<DrawerStateDto>('get_drawer_state');
}

export async function drawerExpand(): Promise<DrawerStateDto> {
  if (!isTauriRuntime()) return mockDrawerExpand();
  return invoke<DrawerStateDto>('drawer_expand');
}

/** Fade out the native blur ahead of the collapse animation (no-op in browser preview). */
export async function drawerPrepareCollapse(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('drawer_prepare_collapse');
}

export async function drawerCollapse(): Promise<DrawerStateDto> {
  if (!isTauriRuntime()) return mockDrawerCollapse();
  return invoke<DrawerStateDto>('drawer_collapse');
}

export async function drawerSetPeek(peeking: boolean): Promise<void> {
  if (!isTauriRuntime()) return mockDrawerSetPeek(peeking);
  return invoke<void>('drawer_set_peek', { peeking });
}

export async function drawerSetPinned(pinned: boolean): Promise<DrawerStateDto> {
  if (!isTauriRuntime()) return mockDrawerSetPinned(pinned);
  return invoke<DrawerStateDto>('drawer_set_pinned', { pinned });
}

export async function drawerSetDockSide(side: DockSide): Promise<DrawerStateDto> {
  if (!isTauriRuntime()) return mockDrawerSetDockSide(side);
  return invoke<DrawerStateDto>('drawer_set_dock_side', { side });
}

export async function drawerDragStart(anchorX?: number, anchorY?: number): Promise<void> {
  if (!isTauriRuntime()) return;
  const args: Record<string, number> = {};
  if (typeof anchorX === 'number' && Number.isFinite(anchorX)) args.anchorX = anchorX;
  if (typeof anchorY === 'number' && Number.isFinite(anchorY)) args.anchorY = anchorY;
  return invoke<void>('drawer_drag_start', args);
}

export async function drawerDragMove(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('drawer_drag_move');
}

export async function drawerDragEnd(): Promise<DrawerStateDto> {
  if (!isTauriRuntime()) return mockDrawerDragEnd();
  return invoke<DrawerStateDto>('drawer_drag_end');
}

export async function drawerResizeStart(edge: DrawerResizeEdge): Promise<void> {
  if (!isTauriRuntime()) return mockDrawerResizeStart(edge);
  return invoke<void>('drawer_resize_start', { edge });
}

export async function drawerResizeMove(): Promise<DrawerSizeDto> {
  if (!isTauriRuntime()) return mockDrawerResizeMove();
  return invoke<DrawerSizeDto>('drawer_resize_move');
}

export async function drawerResizeEnd(): Promise<AppSettingsDto> {
  if (!isTauriRuntime()) return mockDrawerResizeEnd();
  return invoke<AppSettingsDto>('drawer_resize_end');
}

export async function drawerSetBackdropVibrancy(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return mockDrawerSetBackdropVibrancy(enabled);
  return invoke<void>('drawer_set_backdrop_vibrancy', { enabled });
}

/**
 * Legacy helper retained for API compatibility; DrawerApp now drives pointer-captured cross-screen
 * dragging via `drawerDragStart` -> `drawerDragMove` -> `drawerDragEnd`.
 */
export async function startWindowDrag(): Promise<DrawerStateDto | null> {
  if (!isTauriRuntime()) return mockDrawerDragEnd();
  await drawerDragStart();
  return drawerDragEnd().catch(() => null);
}

/**
 * Lightweight native drag for torn-off sticky windows.
 */
export async function startStickyDrag(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().startDragging();
}

// ============================================================
// Torn-Off Desktop Sticky Windows
// ============================================================

export function resizeSticky(width: number, height: number): Promise<void> {
  if (!isTauriRuntime()) return Promise.resolve();
  return getCurrentWindow().setSize(new LogicalSize(width, height));
}

export function setStickyBackdrop(skin: string | null): Promise<void> {
  if (!isTauriRuntime()) return Promise.resolve();
  return invoke('set_sticky_backdrop', { skin });
}

export function setStickyRegions(
  regions: { x: number; y: number; width: number; height: number; radius: number }[]
): Promise<void> {
  if (!isTauriRuntime()) return Promise.resolve();
  return invoke('set_sticky_regions', { regions });
}

export async function listStickyWindows(): Promise<StickyWindowDto[]> {
  if (!isTauriRuntime()) return mockListStickyWindows();
  return invoke<StickyWindowDto[]>('list_sticky_windows');
}

export async function getStickyWindow(id: string): Promise<StickyWindowDto | null> {
  if (!isTauriRuntime()) return mockGetStickyWindow(id);
  return invoke<StickyWindowDto | null>('get_sticky_window', { id });
}

export async function openStickyWindow(input: OpenStickyInput): Promise<StickyWindowDto> {
  if (!isTauriRuntime()) return mockOpenStickyWindow(input);
  return invoke<StickyWindowDto>('open_sticky_window', { input });
}

export async function closeStickyWindow(id: string): Promise<void> {
  if (!isTauriRuntime()) return mockCloseStickyWindow(id);
  return invoke<void>('close_sticky_window', { id });
}

export async function setStickySkin(id: string, skinId: string | null): Promise<StickyWindowDto> {
  if (!isTauriRuntime()) return mockSetStickySkin(id, skinId);
  return invoke<StickyWindowDto>('set_sticky_skin', { id, skinId });
}

export async function setStickyAlwaysOnTop(
  id: string,
  alwaysOnTop: boolean
): Promise<StickyWindowDto> {
  if (!isTauriRuntime()) return mockSetStickyAlwaysOnTop(id, alwaysOnTop);
  return invoke<StickyWindowDto>('set_sticky_always_on_top', { id, alwaysOnTop });
}

export async function setStickyClickThrough(
  id: string,
  clickThrough: boolean
): Promise<StickyWindowDto> {
  if (!isTauriRuntime()) return mockSetStickyClickThrough(id, clickThrough);
  return invoke<StickyWindowDto>('set_sticky_click_through', { id, clickThrough });
}

export async function restoreAllClickThrough(): Promise<number> {
  if (!isTauriRuntime()) return mockRestoreAllClickThrough();
  return invoke<number>('restore_all_click_through');
}

export async function listRunningApps(): Promise<RunningAppDto[]> {
  if (!isTauriRuntime()) return mockListRunningApps();
  return invoke<RunningAppDto[]>('list_running_apps');
}

export async function setStickyBoundApp(
  id: string,
  appId: string | null,
  appName: string | null
): Promise<StickyWindowDto> {
  if (!isTauriRuntime()) return mockSetStickyBoundApp(id, appId, appName);
  return invoke<StickyWindowDto>('set_sticky_bound_app', { id, appId, appName });
}

export async function forceShowStickyWindow(id: string): Promise<StickyWindowDto> {
  if (!isTauriRuntime()) return mockForceShowStickyWindow(id);
  return invoke<StickyWindowDto>('force_show_sticky_window', { id });
}

// ============================================================
// Settings & Sync Status
// ============================================================

export async function getSettings(): Promise<AppSettingsDto> {
  if (!isTauriRuntime()) return mockGetSettings();
  return invoke<AppSettingsDto>('get_settings');
}

export async function updateSettings(input: UpdateSettingsInput): Promise<AppSettingsDto> {
  if (!isTauriRuntime()) return mockUpdateSettings(input);
  return invoke<AppSettingsDto>('update_settings', { input });
}

export async function getSyncStatus(): Promise<SyncStatusDto> {
  if (!isTauriRuntime()) return mockGetSyncStatus();
  return invoke<SyncStatusDto>('get_sync_status');
}

// ============================================================
// Cross-Window Pet Signals & Full-Desktop Shimeji Pet Control
// ============================================================

export async function emitPetSignal(signal: PetSignalKind, count?: number): Promise<void> {
  if (!isTauriRuntime()) return mockEmitPetSignal(signal, count);
  return invoke<void>('emit_pet_signal', count !== undefined ? { signal, count } : { signal });
}

export async function getInWindowPetHost(): Promise<InWindowPetHostDto> {
  if (!isTauriRuntime()) return mockGetInWindowPetHost();
  return invoke<InWindowPetHostDto>('get_inwindow_pet_host');
}

export async function transferInWindowPet(
  targetLabel: string | null = null,
  reason = 'summon'
): Promise<InWindowPetHostDto> {
  if (!isTauriRuntime()) return mockTransferInWindowPet(targetLabel, reason);
  return invoke<InWindowPetHostDto>('transfer_inwindow_pet', {
    targetLabel,
    reason
  });
}

export async function getPetAffection(): Promise<number> {
  if (!isTauriRuntime()) return mockGetPetAffection();
  return invoke<number>('get_pet_affection');
}

export async function bumpPetAffection(delta: number): Promise<number> {
  if (!isTauriRuntime()) return mockBumpPetAffection(delta);
  return invoke<number>('bump_pet_affection', { delta });
}

export async function getDesktopPetState(): Promise<DesktopPetStateDto> {
  if (!isTauriRuntime()) return mockGetDesktopPetState();
  return invoke<DesktopPetStateDto>('get_desktop_pet_state');
}

export async function petDragStart(anchorX: number, anchorY: number): Promise<DesktopPetStateDto> {
  if (!isTauriRuntime()) return mockPetDragStart(anchorX, anchorY);
  return invoke<DesktopPetStateDto>('pet_drag_start', { anchorX, anchorY });
}

export async function petDragMove(): Promise<void> {
  if (!isTauriRuntime()) return mockPetDragMove();
  return invoke<void>('pet_drag_move');
}

export async function petDragEnd(): Promise<DesktopPetStateDto> {
  if (!isTauriRuntime()) return mockPetDragEnd();
  return invoke<DesktopPetStateDto>('pet_drag_end');
}

export async function petSetChaseCursor(enabled: boolean): Promise<DesktopPetStateDto> {
  if (!isTauriRuntime()) return mockPetSetChaseCursor(enabled);
  return invoke<DesktopPetStateDto>('pet_set_chase_cursor', { enabled });
}

export async function petTriggerAction(action: DesktopPetAction): Promise<DesktopPetStateDto> {
  if (!isTauriRuntime()) return mockPetTriggerAction(action);
  return invoke<DesktopPetStateDto>('pet_trigger_action', { action });
}

export async function petSetClickThrough(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return mockPetSetClickThrough(enabled);
  return invoke<void>('pet_set_click_through', { enabled });
}

export async function petSetHitRegions(regions: PetHitRegion[]): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('pet_set_hit_regions', { regions });
}

export async function petSetMenuOpen(open: boolean): Promise<PetMenuLayoutDto | null> {
  if (!isTauriRuntime()) {
    if (!open) return null;
    return {
      windowWidth: 426,
      windowHeight: 484,
      stageOffsetX: 0,
      stageOffsetY: 144,
      menuLeft: 190,
      menuTop: 8,
      menuWidth: 228,
      menuMaxHeight: 468,
      side: 'right'
    };
  }
  return invoke<PetMenuLayoutDto | null>('pet_set_menu_open', { open });
}

export async function getPetMemorySummary(species?: string): Promise<PetMemorySummaryDto> {
  if (!isTauriRuntime()) return mockGetPetMemorySummary(species);
  return invoke<PetMemorySummaryDto>(
    'get_pet_memory_summary',
    species ? { species } : {}
  );
}

export async function updatePetDates(input: UpdatePetDatesInput): Promise<PetMemorySummaryDto> {
  if (!isTauriRuntime()) return mockUpdatePetDates(input);
  return invoke<PetMemorySummaryDto>('update_pet_dates', { input });
}

export async function pollPetLifeEvent(
  species: string,
  allowMeal: boolean,
  isTyping: boolean
): Promise<PetLifePollResultDto> {
  if (!isTauriRuntime()) return mockPollPetLifeEvent(species, allowMeal, isTyping);
  return invoke<PetLifePollResultDto>('poll_pet_life_event', {
    species,
    allowMeal,
    isTyping
  });
}

export async function consumePetMealFeed(
  species: string,
  mealSlot: string | null = null
): Promise<PetMealFeedResultDto> {
  if (!isTauriRuntime()) return mockConsumePetMealFeed(species, mealSlot);
  return invoke<PetMealFeedResultDto>('consume_pet_meal_feed', {
    species,
    mealSlot
  });
}

// ============================================================
// Pet RPG, On-Demand Hub & Focus Mode
// ============================================================

export async function getPetRpgState(): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockGetPetRpgState();
  return invoke<PetRpgStateDto>('get_pet_rpg_state');
}

export async function getPetCatalog(): Promise<PetCatalogDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockGetPetCatalog();
  return invoke<PetCatalogDto>('get_pet_catalog');
}

export async function petOpenHub(tab?: string): Promise<void> {
  if (!isTauriRuntime()) return mockPetOpenHub(tab);
  return invoke<void>('pet_open_hub', { tab: tab ?? null });
}

export async function startHubDrag(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().startDragging();
}

export async function closeHubWindow(): Promise<void> {
  if (!isTauriRuntime()) {
    if (typeof window !== 'undefined') {
      window.close();
    }
    return;
  }
  await getCurrentWindow().close();
}

export async function petSetFocusMode(mode: PetFocusMode): Promise<AppSettingsDto> {
  if (!isTauriRuntime()) return mockPetSetFocusMode(mode);
  return invoke<AppSettingsDto>('pet_set_focus_mode', { mode });
}

export async function emitPetOpacityPreview(payload: PetOpacityPreviewPayload): Promise<void> {
  if (!isTauriRuntime()) {
    mockEmitPetOpacityPreview(payload);
    return;
  }
  await emit(EVENT_PET_OPACITY_PREVIEW, payload);
}

export async function petFeedItem(itemId?: string | null): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetFeedItem(itemId ?? null);
  return invoke<PetRpgStateDto>('pet_feed_item', { itemId: itemId ?? null });
}

export async function petBuyItem(itemId: string): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetBuyItem(itemId);
  return invoke<PetRpgStateDto>('pet_buy_item', { itemId });
}

export async function petOpenMysteryBox(): Promise<MysteryBoxRewardDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetOpenMysteryBox();
  return invoke<MysteryBoxRewardDto>('pet_open_mystery_box');
}

export async function petStartPomodoro(
  minutes: number,
  noteId?: string | null,
  noteTitle?: string | null
): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) {
    return (await import('./mockRpg')).mockPetStartPomodoro(
      minutes,
      noteId ?? null,
      noteTitle ?? null
    );
  }
  return invoke<PetRpgStateDto>('pet_start_pomodoro', {
    minutes,
    noteId: noteId ?? null,
    noteTitle: noteTitle ?? null
  });
}

export async function petCancelPomodoro(): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetCancelPomodoro();
  return invoke<PetRpgStateDto>('pet_cancel_pomodoro');
}

export async function petCompletePomodoroNote(): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetCompletePomodoroNote();
  return invoke<PetRpgStateDto>('pet_complete_pomodoro_note');
}

export async function petQuickNoteFromDrop(text: string): Promise<NoteDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetQuickNoteFromDrop(text);
  return invoke<NoteDto>('pet_quick_note_from_drop', { text });
}

export async function getPetExpeditionRoutes(): Promise<ExpeditionRoutesDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockGetPetExpeditionRoutes();
  return invoke<ExpeditionRoutesDto>('get_pet_expedition_routes');
}

export async function petStartExpedition(routeId: string): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetStartExpedition(routeId);
  return invoke<PetRpgStateDto>('pet_start_expedition', { routeId });
}

export async function petSettleExpedition(): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetSettleExpedition();
  return invoke<PetRpgStateDto>('pet_settle_expedition');
}

export async function petToggleProp(propId: string): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetToggleProp(propId);
  return invoke<PetRpgStateDto>('pet_toggle_prop', { propId });
}

export async function getPetHookStatus(): Promise<PetHookStatusDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockGetPetHookStatus();
  return invoke<PetHookStatusDto>('get_pet_hook_status');
}

export async function petClearHookAgent(agentId?: string | null): Promise<PetHookStatusDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetClearHookAgent(agentId ?? null);
  return invoke<PetHookStatusDto>('pet_clear_hook_agent', { agentId: agentId ?? null });
}

export async function petTestHookEvent(
  agentId: string,
  label: string,
  state: string,
  note?: string | null
): Promise<PetHookStatusDto> {
  if (!isTauriRuntime()) {
    return (await import('./mockRpg')).mockPetTestHookEvent(agentId, label, state, note ?? null);
  }
  return invoke<PetHookStatusDto>('pet_test_hook_event', {
    agentId,
    label,
    state,
    note: note ?? null
  });
}

export async function petJumpToHookAgent(agentId?: string | null): Promise<HookJumpResultDto> {
  if (!isTauriRuntime()) {
    return (await import('./mockRpg')).mockPetJumpToHookAgent(agentId ?? null);
  }
  return invoke<HookJumpResultDto>('pet_jump_to_hook_agent', { agentId: agentId ?? null });
}

export async function petScanLocalAgents(): Promise<DetectedAgentHookDto[]> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetScanLocalAgents();
  return invoke<DetectedAgentHookDto[]>('pet_scan_local_agents');
}

export async function petToggleLocalAgentHook(
  agentId: string,
  enabled: boolean
): Promise<ToggleLocalAgentHookResultDto> {
  if (!isTauriRuntime()) {
    return (await import('./mockRpg')).mockPetToggleLocalAgentHook(agentId, enabled);
  }
  return invoke<ToggleLocalAgentHookResultDto>('pet_toggle_local_agent_hook', {
    agentId,
    enabled
  });
}

export async function petClaimMicroEvent(eventId: string): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetClaimMicroEvent(eventId);
  return invoke<PetRpgStateDto>('pet_claim_micro_event', { eventId });
}

export async function petExportBackup(): Promise<PetBackupExportDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetExportBackup();
  return invoke<PetBackupExportDto>('pet_export_backup');
}

export async function petSaveBackupFile(): Promise<PetBackupFileExportDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetSaveBackupFile();
  return invoke<PetBackupFileExportDto>('pet_save_backup_file');
}

export async function petImportBackup(json: string): Promise<PetRpgStateDto> {
  if (!isTauriRuntime()) return (await import('./mockRpg')).mockPetImportBackup(json);
  return invoke<PetRpgStateDto>('pet_import_backup', { json });
}

// ============================================================
// Due Note Reminder Card
// ============================================================

export async function getReminderState(): Promise<ReminderCardStateDto> {
  if (!isTauriRuntime()) return mockGetReminderState();
  return invoke<ReminderCardStateDto>('get_reminder_state');
}

export async function completeReminderNote(id: string): Promise<NoteDto | null> {
  if (!isTauriRuntime()) return mockCompleteReminderNote(id);
  return invoke<NoteDto | null>('complete_reminder_note', { id });
}

export async function dismissReminder(): Promise<void> {
  if (!isTauriRuntime()) return mockDismissReminder();
  return invoke<void>('dismiss_reminder');
}

export async function resizeReminderWindow(height: number): Promise<void> {
  if (!isTauriRuntime()) return mockResizeReminderWindow(height);
  return invoke<void>('resize_reminder_window', { height });
}

export async function startReminderDrag(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().startDragging();
}

// ============================================================
// Event Subscriptions
// ============================================================

export async function onNotesChanged(
  handler: (payload: NotesChangedEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<NotesChangedEvent>(EVENT_NOTES_CHANGED, handler);
  return listen<NotesChangedEvent>(EVENT_NOTES_CHANGED, (event) => handler(event.payload));
}

export async function onClipboardCaptured(
  handler: (payload: ClipboardCaptureResultDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<ClipboardCaptureResultDto>(EVENT_CLIPBOARD_CAPTURED, handler);
  }
  return listen<ClipboardCaptureResultDto>(EVENT_CLIPBOARD_CAPTURED, (event) =>
    handler(event.payload)
  );
}

export async function onDrawerState(
  handler: (payload: DrawerStateDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<DrawerStateDto>(EVENT_DRAWER_STATE, handler);
  return listen<DrawerStateDto>(EVENT_DRAWER_STATE, (event) => handler(event.payload));
}

export async function onDrawerFocus(
  handler: (payload: DrawerFocusEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<DrawerFocusEvent>(EVENT_DRAWER_FOCUS, handler);
  return listen<DrawerFocusEvent>(EVENT_DRAWER_FOCUS, (event) => handler(event.payload));
}

export async function onSettingsChanged(
  handler: (payload: AppSettingsDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<AppSettingsDto>(EVENT_SETTINGS_CHANGED, handler);
  return listen<AppSettingsDto>(EVENT_SETTINGS_CHANGED, (event) => handler(event.payload));
}

export async function onStickySleep(
  handler: (payload: StickySleepEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<StickySleepEvent>(EVENT_STICKY_SLEEP, handler);
  return listen<StickySleepEvent>(EVENT_STICKY_SLEEP, (event) => handler(event.payload));
}

export async function onStickyHover(
  handler: (payload: StickyHoverEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<StickyHoverEvent>(EVENT_STICKY_HOVER, handler);
  return listen<StickyHoverEvent>(EVENT_STICKY_HOVER, (event) => handler(event.payload));
}

export async function onNativeHover(
  handler: (payload: NativeHoverEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<NativeHoverEvent>(EVENT_NATIVE_HOVER, handler);
  return listen<NativeHoverEvent>(EVENT_NATIVE_HOVER, (event) => handler(event.payload));
}

export async function onDockProximity(
  handler: (payload: DockProximityEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<DockProximityEvent>(EVENT_DOCK_PROXIMITY, handler);
  return listen<DockProximityEvent>(EVENT_DOCK_PROXIMITY, (event) => handler(event.payload));
}

export async function onDesktopPetState(
  handler: (payload: DesktopPetStateDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<DesktopPetStateDto>(EVENT_DESKTOP_PET_STATE, handler);
  return listen<DesktopPetStateDto>(EVENT_DESKTOP_PET_STATE, (event) => handler(event.payload));
}

export async function onPetSignal(
  handler: (payload: PetSignalEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<PetSignalEvent>(EVENT_PET_SIGNAL, handler);
  return listen<PetSignalEvent>(EVENT_PET_SIGNAL, (event) => handler(event.payload));
}

export async function onInWindowPetHost(
  handler: (payload: InWindowPetHostDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<InWindowPetHostDto>(EVENT_INWINDOW_PET_HOST, handler);
  return listen<InWindowPetHostDto>(EVENT_INWINDOW_PET_HOST, (event) => handler(event.payload));
}

export async function onUpdateProgress(
  handler: (payload: UpdateProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<UpdateProgressEvent>(EVENT_UPDATE_PROGRESS, handler);
  return listen<UpdateProgressEvent>(EVENT_UPDATE_PROGRESS, (event) => handler(event.payload));
}

export async function emitUpdateDraftProbe(payload: UpdateDraftProbePayload): Promise<void> {
  if (!isTauriRuntime()) {
    mockEmitUpdateDraftProbe(payload);
    return;
  }
  await emit(EVENT_UPDATE_DRAFT_PROBE, payload);
}

export async function emitUpdateDraftReply(payload: UpdateDraftReplyPayload): Promise<void> {
  if (!isTauriRuntime()) {
    mockEmitUpdateDraftReply(payload);
    return;
  }
  await emit(EVENT_UPDATE_DRAFT_REPLY, payload);
}

export async function emitUpdateDraftReady(payload: UpdateDraftReadyPayload): Promise<void> {
  if (!isTauriRuntime()) {
    mockEmitUpdateDraftReady(payload);
    return;
  }
  await emit(EVENT_UPDATE_DRAFT_READY, payload);
}

export async function onUpdateDraftProbe(
  handler: (payload: UpdateDraftProbePayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<UpdateDraftProbePayload>(EVENT_UPDATE_DRAFT_PROBE, handler);
  }
  return listen<UpdateDraftProbePayload>(EVENT_UPDATE_DRAFT_PROBE, (event) =>
    handler(event.payload)
  );
}

export async function onUpdateDraftReply(
  handler: (payload: UpdateDraftReplyPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<UpdateDraftReplyPayload>(EVENT_UPDATE_DRAFT_REPLY, handler);
  }
  return listen<UpdateDraftReplyPayload>(EVENT_UPDATE_DRAFT_REPLY, (event) =>
    handler(event.payload)
  );
}

export async function onUpdateDraftReady(
  handler: (payload: UpdateDraftReadyPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<UpdateDraftReadyPayload>(EVENT_UPDATE_DRAFT_READY, handler);
  }
  return listen<UpdateDraftReadyPayload>(EVENT_UPDATE_DRAFT_READY, (event) =>
    handler(event.payload)
  );
}

export async function emitDrawerFocusOverdue(): Promise<void> {
  if (!isTauriRuntime()) {
    mockEmitDrawerFocusOverdue();
    return;
  }
  await emit(EVENT_DRAWER_FOCUS_OVERDUE, {});
}

export async function onDrawerFocusOverdue(handler: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<Record<string, never>>(EVENT_DRAWER_FOCUS_OVERDUE, () => handler());
  }
  return listen(EVENT_DRAWER_FOCUS_OVERDUE, () => handler());
}

export async function onReminderState(
  handler: (payload: ReminderCardStateDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return mockListen<ReminderCardStateDto>(EVENT_REMINDER_STATE, handler);
  return listen<ReminderCardStateDto>(EVENT_REMINDER_STATE, (event) => handler(event.payload));
}

export async function onPetMemoryChanged(
  handler: (payload: PetMemorySummaryDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<PetMemorySummaryDto>(EVENT_PET_MEMORY_CHANGED, handler);
  }
  return listen<PetMemorySummaryDto>(EVENT_PET_MEMORY_CHANGED, (event) => handler(event.payload));
}

export async function onPetRpgChanged(
  handler: (state: PetRpgStateDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<PetRpgStateDto>(EVENT_PET_RPG_CHANGED, handler);
  }
  return listen<PetRpgStateDto>(EVENT_PET_RPG_CHANGED, (event) => handler(event.payload));
}

export const EVENT_PET_HUB_TAB = 'zmemo://pet-hub-tab' as const;

export async function onPetHubTab(handler: (tab: string) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<string | { tab?: string }>(EVENT_PET_HUB_TAB, (event) => {
    const payload = event.payload;
    if (typeof payload === 'string') {
      handler(payload);
    } else if (payload && typeof payload === 'object' && typeof payload.tab === 'string') {
      handler(payload.tab);
    }
  });
}

export async function onPetFocusChanged(
  handler: (payload: PetFocusChangedPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<PetFocusChangedPayload>(EVENT_PET_FOCUS_CHANGED, handler);
  }
  return listen<PetFocusChangedPayload>(EVENT_PET_FOCUS_CHANGED, (event) =>
    handler(event.payload)
  );
}

export async function onPetOpacityPreview(
  handler: (payload: PetOpacityPreviewPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<PetOpacityPreviewPayload>(EVENT_PET_OPACITY_PREVIEW, handler);
  }
  return listen<PetOpacityPreviewPayload>(EVENT_PET_OPACITY_PREVIEW, (event) =>
    handler(event.payload)
  );
}

export async function onPetHookChanged(
  handler: (status: PetHookStatusDto) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return mockListen<PetHookStatusDto>(EVENT_PET_HOOK_CHANGED, handler);
  }
  return listen<PetHookStatusDto>(EVENT_PET_HOOK_CHANGED, (event) => handler(event.payload));
}

export async function onPetMenuDismiss(cb: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<unknown>(EVENT_PET_MENU_DISMISS, () => cb());
}

export async function onPetCursorProximity(
  handler: (payload: PetCursorProximityEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<PetCursorProximityEvent>(EVENT_PET_CURSOR_PROXIMITY, (event) =>
    handler(event.payload)
  );
}

// ============================================================
// Zero-SSD-Wear Memory Diagnostics & Official Updater
// ============================================================

export function logFrontendEvent(
  level: 'ERROR' | 'WARN' | 'INFO' | 'DEBUG',
  source: string,
  message: string
): void {
  if (!isTauriRuntime()) return;
  void invoke<void>('log_frontend_event', { level, source, message }).catch(() => {});
}

let diagnosticsBridgeInstalled = false;

export function installFrontendDiagnostics(entryName: string): void {
  if (diagnosticsBridgeInstalled || typeof window === 'undefined') return;
  diagnosticsBridgeInstalled = true;
  const source = `ui/${entryName}`;
  window.addEventListener('error', (event: ErrorEvent) => {
    const loc = event.filename ? ` (${event.filename}:${event.lineno}:${event.colno})` : '';
    const msg = `${event.message || 'Uncaught window error'}${loc}`;
    logFrontendEvent('ERROR', source, msg);
  });
  window.addEventListener('unhandledrejection', (event: PromiseRejectionEvent) => {
    const reason = event.reason;
    const msg =
      reason instanceof Error
        ? `${reason.name}: ${reason.message}`
        : typeof reason === 'string'
          ? reason
          : 'Unhandled promise rejection';
    logFrontendEvent('ERROR', source, msg);
  });
}

export async function exportDiagnostics(): Promise<DiagnosticsExportDto> {
  if (!isTauriRuntime()) return mockExportDiagnostics();
  return invoke<DiagnosticsExportDto>('export_diagnostics');
}

export async function getAppVersion(): Promise<string> {
  if (!isTauriRuntime()) return mockGetAppVersion();
  return invoke<string>('get_app_version');
}

export async function checkForUpdate(): Promise<UpdateCheckResultDto> {
  if (!isTauriRuntime()) return mockCheckForUpdate();
  return invoke<UpdateCheckResultDto>('check_for_update');
}

export async function installUpdate(options?: InstallUpdateOptions): Promise<void> {
  if (!isTauriRuntime()) return mockInstallUpdate(options);
  if (!options) {
    return invoke<void>('install_update');
  }
  const args: Record<string, unknown> = {};
  if (options.confirmBeforeInstall !== undefined) {
    args.confirmBeforeInstall = options.confirmBeforeInstall;
  }
  return invoke<void>('install_update', args);
}
