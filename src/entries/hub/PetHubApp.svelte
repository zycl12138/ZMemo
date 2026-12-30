<script lang="ts">
  import { untrack } from 'svelte';
  import SkinDecorations from '../../lib/components/SkinDecorations.svelte';
  import {
    closeHubWindow,
    detectInitialPlatform,
    getPetCatalog,
    getPetExpeditionRoutes,
    getPetHookStatus,
    getPetMemorySummary,
    getPetRpgState,
    getSettings,
    isTauriRuntime,
    listNotes,
    onNotesChanged,
    onPetFocusChanged,
    onPetHookChanged,
    onPetHubTab,
    onPetMemoryChanged,
    onPetRpgChanged,
    onSettingsChanged,
    petBuyItem,
    petCancelPomodoro,
    petClearHookAgent,
    petCompletePomodoroNote,
    petExportBackup,
    petFeedItem,
    petImportBackup,
    petJumpToHookAgent,
    petOpenMysteryBox,
    petSaveBackupFile,
    petScanLocalAgents,
    petSettleExpedition,
    petStartExpedition,
    petStartPomodoro,
    petTestHookEvent,
    petToggleLocalAgentHook,
    petToggleProp,
    startHubDrag,
    updatePetDates,
    updateSettings
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    DetectedAgentHookDto,
    ExpeditionRouteSummaryDto,
    NoteDto,
    PetBackupSummaryDto,
    PetCatalogDto,
    PetCatalogItemDto,
    PetFocusMode,
    PetHookStatusDto,
    PetMemorySummaryDto,
    PetPostcardDto,
    PetRpgStateDto,
    UnlistenFn
  } from '../../lib/ipc/types';
  import { formatCompanionDaysLabel, getTodayDateString } from '../../lib/pet/memory';
  import { getDialogueProvider, type PetDialogueContext } from '../../lib/pet/dialogueProvider';
  import { isCustomPetId, normalizePetId, resolvePetSpecies, type PetSpecies } from '../../lib/pet/species';
  import {
    ensureCustomPetPacksLoaded,
    getCustomPetPackByPetId
  } from '../../lib/pet/customPack/store.svelte';
  import xiaomanAvatar from '../../lib/pet/xiaoman/assets/avatar.webp';
  import {
    PET_AVATAR_CAT_SVG,
    PET_AVATAR_PIXEL_SVG,
    PET_AVATAR_PUPPY_SVG,
    applyAppearanceAttributes,
    applySkinAttributes,
    resolveSkinId
  } from '../../lib/skins';
  import { copyPlainText } from '../../lib/utils/clipboard';

  type HubTab = 'status' | 'shop' | 'postcards' | 'links';

  const VALID_TABS: ReadonlySet<HubTab> = new Set<HubTab>(['status', 'shop', 'postcards', 'links']);

  const HUB_TABS: readonly { id: HubTab; label: string }[] = [
    { id: 'status', label: '状态与专注' },
    { id: 'shop', label: '小铺与摆件' },
    { id: 'postcards', label: '探险明信片' },
    { id: 'links', label: '联动与存档' }
  ];

  const SPECIES_NAMES: Readonly<Record<PetSpecies, string>> = {
    puppy: '小狗伙伴',
    cat: '奶猫伙伴',
    pixel: '像素伙伴',
    xiaoman: '小满'
  };

  const FOCUS_MODE_LABELS: Readonly<Record<PetFocusMode, string>> = {
    normal: '正常互动',
    ghost: '半透明防误触',
    hidden: '专注隐身',
    muted: '静音陪伴'
  };

  const AUTOMATION_PERKS: Readonly<Record<string, string>> = {
    'auto-feeder': '饱食<30 自动喂库存零食',
    'lucky-bonsai': '在线每小时自动产 +3 小鱼干',
    'treasure-charm': '探险与盲盒稀有掉落+20%'
  };

  function getAutomationPerk(itemId: string): string {
    return AUTOMATION_PERKS[itemId] ?? '自动化设施持续守护中';
  }

  function getLocalAgentBadge(id: string): { code: string; tone: string } {
    switch (id.trim().toLowerCase()) {
      case 'claude':
        return { code: 'CL', tone: 'claude' };
      case 'codex':
        return { code: 'CX', tone: 'codex' };
      case 'antigravity':
        return { code: 'AG', tone: 'antigravity' };
      case 'cursor':
        return { code: 'CU', tone: 'cursor' };
      case 'gemini_cli':
        return { code: 'GM', tone: 'gemini' };
      case 'workbuddy':
        return { code: 'WB', tone: 'workbuddy' };
      default:
        return { code: id.trim().slice(0, 2).toUpperCase() || 'AI', tone: 'default' };
    }
  }

  function getHookStateMeta(state: string): { label: string; tone: 'attention' | 'error' | 'success' | 'working' | 'idle' } {
    switch (state.trim().toLowerCase()) {
      case 'needs_attention':
        return { label: '等你确认', tone: 'attention' };
      case 'error':
        return { label: '异常报错', tone: 'error' };
      case 'success':
        return { label: '已完成', tone: 'success' };
      case 'coding':
        return { label: '写代码中', tone: 'working' };
      case 'running':
        return { label: '执行中', tone: 'working' };
      case 'thinking':
        return { label: '思考中', tone: 'working' };
      default:
        return { label: state || '空闲', tone: 'idle' };
    }
  }

  function formatPostcardDate(ms: number): string {
    if (!Number.isFinite(ms) || ms <= 0) return '';
    const d = new Date(ms);
    const pad = (n: number): string => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }

  function formatRemainingTtl(expiresAtMs: number, currentMs: number): string {
    const remainSec = Math.max(0, Math.ceil((expiresAtMs - currentMs) / 1000));
    if (remainSec <= 0) return '即将过期';
    if (remainSec < 60) return `剩余 ${remainSec}s`;
    const mins = Math.floor(remainSec / 60);
    const secs = remainSec % 60;
    return secs > 0 ? `剩余 ${mins}m ${secs}s` : `剩余 ${mins}m`;
  }

  function maskHookToken(token: string): string {
    if (!token) return '未生成';
    if (token.length <= 8) return '••••••••';
    return `${token.slice(0, 4)}••••••••${token.slice(-4)}`;
  }

  function readInitialTab(): HubTab {
    if (typeof window === 'undefined') return 'status';
    try {
      const raw = new URLSearchParams(window.location.search).get('tab')?.trim().toLowerCase();
      if (raw && VALID_TABS.has(raw as HubTab)) {
        return raw as HubTab;
      }
    } catch {
      // Ignore invalid URL query
    }
    return 'status';
  }

  function createFallbackRpgState(): PetRpgStateDto {
    return {
      schemaVersion: 1,
      level: 1,
      xp: 0,
      xpForNextLevel: 100,
      bond: 0,
      coins: 0,
      hunger: 80,
      moodScore: 80,
      energized: true,
      energy: 80,
      chargeProgress: 0,
      chargeCycleTarget: 500,
      boxCycleProgress: 0,
      boxCycleTarget: 3000,
      pendingBoxes: 0,
      inventory: {},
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
      totalPomodoroMinutes: 0,
      totalPomodoroCount: 0,
      totalBoxesOpened: 0,
      activeExpedition: null,
      postcards: [],
      totalExpeditions: 0
    };
  }

  function createFallbackHookStatus(): PetHookStatusDto {
    return {
      enabled: false,
      running: false,
      port: 47891,
      token: '',
      activeAgents: [],
      primaryState: null,
      summary: null
    };
  }

  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';

  let activeTab = $state<HubTab>(readInitialTab());
  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);

  let settings = $state<AppSettingsDto>({
    skinId: 'auto',
    resolvedPlatform: detectInitialPlatform(),
    dockSide: 'right',
    hoverExpandDelayMs: 180,
    leaveCollapseDelayMs: 450,
    autoArchiveDoneHours: 24,
    globalShortcut: 'Alt+`',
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
    petSystemMetricsEnabled: false,
    petEventFrequency: 'low',
    petSedentaryMinutes: 0,
    autoCheckUpdates: true,
    updateCheckIntervalMinutes: 10,
    autoInstallUpdates: false,
    launchAtLogin: false,
    fontSizePx: 13,
    listDensity: 'comfortable'
  });

  let rpg = $state<PetRpgStateDto>(createFallbackRpgState());
  let catalog = $state<PetCatalogDto>({ items: [] });
  let expeditionRoutes = $state<ExpeditionRouteSummaryDto[]>([]);
  let hookStatus = $state<PetHookStatusDto>(createFallbackHookStatus());
  let petMemory = $state<PetMemorySummaryDto | null>(null);
  let activeNotes = $state<NoteDto[]>([]);

  let pomoPreset = $state<'25' | '45' | 'custom'>('25');
  let customMinutes = $state<number | string>(15);
  let selectedNoteId = $state('');
  let nowMs = $state(Date.now());
  let busyAction = $state(false);
  let hookBusy = $state(false);
  let hookPortDraft = $state<number | string>(47891);
  let detectedAgents = $state<DetectedAgentHookDto[]>([]);
  let scanningAgents = $state(false);
  let hasScannedAgents = $state(false);
  let togglingAgentId = $state<string | null>(null);
  let jumpingAgentId = $state<string | null>(null);
  let backupBusy = $state(false);
  let tokenRevealed = $state(false);
  let anniversaryOpen = $state(false);
  let birthdayInput = $state('');
  let adoptedDateInput = $state('');
  let savingDates = $state(false);
  let greetingLine = $state('');
  let showPasteImport = $state(false);
  let pasteImportText = $state('');
  let pendingImportJson = $state<string | null>(null);
  let pendingImportSource = $state('');
  let pendingImportSummary = $state<PetBackupSummaryDto | null>(null);
  let backupError = $state<string | null>(null);
  let backupFileInputEl = $state<HTMLInputElement | null>(null);

  let toastMessage = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let completionSyncedEndsAt = 0;
  let expeditionSyncedEndsAt = 0;
  let hookExpirySyncedKey = '';
  let hookExpirySyncInFlight = false;
  let agentScanInFlight = false;
  let prevHookPort = 47891;

  const resolvedSkin = $derived(resolveSkinId(settings.skinId, settings.resolvedPlatform));
  const activeCustomPack = $derived(getCustomPetPackByPetId(settings.petId));
  const activePetSpecies = $derived<PetSpecies>(
    resolvePetSpecies(
      normalizePetId(settings.petId),
      resolvedSkin,
      activeCustomPack?.habitProfile
    ) ?? 'puppy'
  );
  const activePetDisplayName = $derived(
    activeCustomPack ? activeCustomPack.name : SPECIES_NAMES[activePetSpecies]
  );

  $effect(() => {
    if (isCustomPetId(settings.petId)) {
      void ensureCustomPetPacksLoaded().catch(() => {});
    }
  });
  const currentFocusMode = $derived<PetFocusMode>(settings.petFocusMode ?? 'normal');
  const maxDateValue = $derived(petMemory?.todayDate || getTodayDateString());
  const birthdayPillLabel = $derived.by(() => {
    const raw = petMemory?.birthday;
    if (raw && /^\d{4}-\d{2}-\d{2}$/.test(raw)) {
      return `🎂 ${raw.slice(5)}`;
    }
    return '📅 纪念日';
  });

  const xpPercent = $derived.by(() => {
    const target = Math.max(1, rpg.xpForNextLevel || 100);
    return Math.min(100, Math.max(0, Math.round((rpg.xp / target) * 100)));
  });

  const chargePercent = $derived.by(() => {
    const target = Math.max(1, rpg.chargeCycleTarget || 500);
    return Math.min(100, Math.max(0, Math.round((rpg.chargeProgress / target) * 100)));
  });

  const boxPercent = $derived.by(() => {
    const target = Math.max(1, rpg.boxCycleTarget || 3000);
    return Math.min(100, Math.max(0, Math.round((rpg.boxCycleProgress / target) * 100)));
  });

  const snackItems = $derived(catalog.items.filter((it) => it.category === 'snack'));
  const propItems = $derived(catalog.items.filter((it) => it.category === 'prop'));
  const automationItems = $derived(catalog.items.filter((it) => it.category === 'automation'));
  const ownedSnacks = $derived(
    snackItems.filter((it) => it.price > 0 && (rpg.inventory[it.id] ?? 0) > 0)
  );
  const activePropIds = $derived(Array.isArray(rpg.activeProps) ? rpg.activeProps : []);
  const activePropCount = $derived(activePropIds.length);
  const activeExpedition = $derived(rpg.activeExpedition ?? null);
  const sortedPostcards = $derived.by((): PetPostcardDto[] => {
    const raw = Array.isArray(rpg.postcards) ? rpg.postcards : [];
    return [...raw].sort((a, b) => (b.createdAtMs || 0) - (a.createdAtMs || 0));
  });
  const totalExpeditionsCount = $derived(rpg.totalExpeditions ?? sortedPostcards.length);

  const expRemainingMs = $derived.by(() => {
    if (!activeExpedition || activeExpedition.endsAtMs <= 0) return 0;
    return Math.max(0, activeExpedition.endsAtMs - nowMs);
  });

  const expCountdownText = $derived.by(() => {
    const totalSec = Math.ceil(expRemainingMs / 1000);
    const mins = Math.floor(totalSec / 60);
    const secs = totalSec % 60;
    return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
  });

  const expProgressPct = $derived.by(() => {
    if (!activeExpedition) return 0;
    const totalMs = Math.max(
      1000,
      activeExpedition.endsAtMs - activeExpedition.startedAtMs ||
        activeExpedition.durationMinutes * 60_000
    );
    const elapsed = Math.max(0, totalMs - expRemainingMs);
    return Math.min(100, Math.round((elapsed / totalMs) * 100));
  });

  const hookEndpointUrl = $derived(
    `http://127.0.0.1:${hookStatus.port || settings.petHookPort || 47891}/pet-hook`
  );
  const hookEnabled = $derived(Boolean(settings.petHookEnabled ?? hookStatus.enabled));
  const installedAgents = $derived(detectedAgents.filter((agent) => agent.installed));
  const enabledLocalAgentCount = $derived(
    detectedAgents.filter((agent) => agent.hookEnabled).length
  );

  const pomoRemainingMs = $derived.by(() => {
    if (!rpg.pomodoro.active || rpg.pomodoro.endsAtMs <= 0) return 0;
    return Math.max(0, rpg.pomodoro.endsAtMs - nowMs);
  });

  const pomoCountdownText = $derived.by(() => {
    const totalSec = Math.ceil(pomoRemainingMs / 1000);
    const mins = Math.floor(totalSec / 60);
    const secs = totalSec % 60;
    return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
  });

  const pomoProgressPct = $derived.by(() => {
    if (!rpg.pomodoro.active) return 0;
    const totalMs = Math.max(
      1000,
      rpg.pomodoro.endsAtMs - rpg.pomodoro.startedAtMs || rpg.pomodoro.durationMinutes * 60_000
    );
    const elapsed = Math.max(0, totalMs - pomoRemainingMs);
    return Math.min(100, Math.round((elapsed / totalMs) * 100));
  });

  const currentFocusLabel = $derived(FOCUS_MODE_LABELS[currentFocusMode] ?? '正常互动');

  function applyHubTab(raw: string): void {
    const normalized = raw.trim().toLowerCase();
    if (normalized && VALID_TABS.has(normalized as HubTab)) {
      const nextTab = normalized as HubTab;
      const alreadyOnLinks = activeTab === 'links' && nextTab === 'links';
      activeTab = nextTab;
      if (alreadyOnLinks) {
        void scanLocalAgents(false);
      }
    }
  }

  function handleHeaderMouseDown(event: MouseEvent): void {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('button, input, select, textarea, a, [data-no-drag]')) {
      return;
    }
    void startHubDrag().catch(() => {});
  }

  function handleCloseHub(): void {
    void closeHubWindow().catch(() => {});
  }

  function showToast(message: string): void {
    toastMessage = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastMessage = null;
      toastTimer = null;
    }, 3400);
  }

  function formatError(err: unknown, fallback: string): string {
    if (err instanceof Error && err.message.trim()) return err.message.trim();
    if (typeof err === 'string' && err.trim()) return err.trim();
    return fallback;
  }

  function formatEffects(item: PetCatalogItemDto): string[] {
    const list: string[] = [];
    if (item.hungerDelta) list.push(`饱食 ${item.hungerDelta > 0 ? '+' : ''}${item.hungerDelta}`);
    if (item.moodDelta) list.push(`心情 ${item.moodDelta > 0 ? '+' : ''}${item.moodDelta}`);
    if (item.energyDelta) list.push(`精力 ${item.energyDelta > 0 ? '+' : ''}${item.energyDelta}`);
    if (item.bondDelta) list.push(`羁绊 +${item.bondDelta}`);
    return list;
  }

  function buildDialogueContext(): PetDialogueContext {
    return {
      species: activePetSpecies,
      hunger: rpg.hunger,
      moodScore: rpg.moodScore,
      energized: rpg.energized,
      energy: rpg.energy,
      level: rpg.level,
      bond: rpg.bond,
      companionDays: petMemory?.companionDays ?? 1,
      lastPostcardTitle: sortedPostcards[0]?.title ?? null,
      activeHookSummary: hookStatus.summary,
      pomodoroActive: rpg.pomodoro.active,
      hourOfDay: new Date().getHours(),
      pendingTodoCount: activeNotes.length
    };
  }

  function refreshGreeting(): void {
    try {
      greetingLine = getDialogueProvider().speak(buildDialogueContext());
    } catch {
      greetingLine = '我会一直乖乖陪在你身边，慢慢来就好～';
    }
  }

  const MAX_BACKUP_BYTES = 512 * 1024;

  function toNonNegInt(raw: unknown): number | null {
    if (typeof raw !== 'number' || !Number.isFinite(raw) || raw < 0) return null;
    return Math.floor(raw);
  }

  function isPlainRecord(raw: unknown): raw is Record<string, unknown> {
    return Boolean(raw && typeof raw === 'object' && !Array.isArray(raw));
  }

  function utf8ByteLength(text: string): number {
    if (typeof TextEncoder !== 'undefined') {
      return new TextEncoder().encode(text).length;
    }
    return text.length * 2;
  }

  function parseBackupPreview(rawText: string): PetBackupSummaryDto {
    const trimmed = rawText.trim();
    if (!trimmed) {
      throw new Error('请先选择备份文件或粘贴宠物存档 JSON');
    }
    if (utf8ByteLength(trimmed) > MAX_BACKUP_BYTES) {
      throw new Error('存档内容超过 512 KB 上限，请确认选择了正确的宠物备份文件');
    }
    let parsed: unknown;
    try {
      parsed = JSON.parse(trimmed);
    } catch {
      throw new Error('JSON 格式有误，请检查文本是否完整粘贴');
    }
    if (!isPlainRecord(parsed)) {
      throw new Error('存档格式不正确，根节点必须是 JSON 对象');
    }
    if (parsed.kind !== 'zmemo-pet-backup') {
      throw new Error('存档类型不匹配，请使用 ZMemo 导出的宠物备份文件（kind 须为 zmemo-pet-backup）');
    }
    if (parsed.schemaVersion !== 1) {
      throw new Error('不支持的宠物备份版本号（仅支持 schemaVersion: 1）');
    }

    const petRpg = parsed.petRpg;
    if (!isPlainRecord(petRpg) || Object.keys(petRpg).length === 0) {
      throw new Error('存档缺少有效的 petRpg 数据，无法还原');
    }
    if (petRpg.schemaVersion !== 1) {
      throw new Error('存档中的 petRpg.schemaVersion 无效（须为 1）');
    }

    const level = toNonNegInt(petRpg.level);
    const coins = toNonNegInt(petRpg.coins);
    const bond = toNonNegInt(petRpg.bond);
    if (level === null || level < 1 || coins === null || bond === null) {
      throw new Error('存档中的 petRpg 缺少有效的等级、羁绊或小鱼干数值');
    }
    if (
      typeof petRpg.hunger !== 'number' ||
      !Number.isFinite(petRpg.hunger) ||
      typeof petRpg.moodScore !== 'number' ||
      !Number.isFinite(petRpg.moodScore) ||
      typeof petRpg.energy !== 'number' ||
      !Number.isFinite(petRpg.energy)
    ) {
      throw new Error('存档中的 petRpg 状态数值（饱食/心情/精力）必须是有效数字');
    }
    if (petRpg.postcards !== undefined && !Array.isArray(petRpg.postcards)) {
      throw new Error('存档中的明信片数据格式无效');
    }
    const postcardsCount = Array.isArray(petRpg.postcards) ? petRpg.postcards.length : 0;

    let companionSpeciesCount = 0;
    if (parsed.petMemory !== undefined && parsed.petMemory !== null) {
      if (!isPlainRecord(parsed.petMemory)) {
        throw new Error('存档中的 petMemory 格式无效');
      }
      if (parsed.petMemory.version !== 1) {
        throw new Error('存档中的 petMemory.version 无效（须为 1）');
      }
      if (parsed.petMemory.pets !== undefined) {
        if (!isPlainRecord(parsed.petMemory.pets)) {
          throw new Error('存档中的 petMemory.pets 格式无效');
        }
        companionSpeciesCount = Object.keys(parsed.petMemory.pets).length;
      }
    }

    return {
      level,
      bond,
      coins,
      postcardsCount,
      companionSpeciesCount
    };
  }

  function triggerJsonDownload(content: string, fileName: string): void {
    if (typeof document === 'undefined' || typeof URL === 'undefined') return;
    const blob = new Blob([content], { type: 'application/json;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    try {
      const a = document.createElement('a');
      a.href = url;
      a.download = fileName || 'zmemo-pet-backup.json';
      a.style.display = 'none';
      document.body.appendChild(a);
      a.click();
      a.remove();
    } finally {
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    }
  }

  async function refreshUnfinishedNotes(): Promise<void> {
    try {
      const all = await listNotes({ includeArchived: false });
      activeNotes = all.filter((n) => !n.isDone && !n.isArchived);
      if (selectedNoteId && !activeNotes.some((n) => n.id === selectedNoteId)) {
        selectedNoteId = '';
      }
    } catch {
      // Non-fatal in hub
    }
  }

  // Sync skin attributes onto <html>
  $effect(() => {
    if (typeof document === 'undefined') return;
    applySkinAttributes(document.documentElement, {
      skinId: resolvedSkin,
      sleeping: docHidden,
      runtime: runtimeKind,
      platform: settings.resolvedPlatform
    });
  });

  // Sync global font scale & list density onto <html>
  $effect(() => {
    applyAppearanceAttributes({
      fontSizePx: settings.fontSizePx,
      listDensity: settings.listDensity
    });
  });

  // Keep anniversary date inputs synced whenever petMemory updates
  $effect(() => {
    birthdayInput = petMemory?.birthday ?? '';
    adoptedDateInput = petMemory?.adoptedDate ?? '';
  });

  // Sync hook port draft only when the external port actually changes so unrelated
  // settings/hookStatus refreshes never clobber an in-progress port edit mid-keystroke.
  $effect(() => {
    const raw = settings.petHookPort ?? hookStatus.port ?? 47891;
    if (typeof raw === 'number' && Number.isFinite(raw) && raw >= 1024 && raw <= 65535) {
      const normalized = Math.round(raw);
      if (normalized !== prevHookPort) {
        prevHookPort = normalized;
        hookPortDraft = normalized;
      }
    }
  });

  // Initial load + IPC subscriptions
  $effect(() => {
    let alive = true;
    const unlisteners: UnlistenFn[] = [];

    const handleVisibility = (): void => {
      docHidden = document.hidden;
    };
    document.addEventListener('visibilitychange', handleVisibility);

    void (async () => {
      try {
        const [uSettings, uRpg, uFocus, uNotes, uMem, uHubTab, uHook] = await Promise.all([
          onSettingsChanged((next) => {
            if (alive) settings = next;
          }),
          onPetRpgChanged((next) => {
            if (alive) rpg = next;
          }),
          onPetFocusChanged((payload) => {
            if (alive) {
              settings = { ...settings, petFocusMode: payload.focusMode };
            }
          }),
          onNotesChanged(() => {
            if (alive) void refreshUnfinishedNotes();
          }),
          onPetMemoryChanged((summary) => {
            if (alive && summary.species === activePetSpecies) {
              petMemory = summary;
            }
          }),
          onPetHubTab((tab) => {
            if (alive) applyHubTab(tab);
          }),
          onPetHookChanged((status) => {
            if (alive) hookStatus = status;
          })
        ]);

        if (!alive) {
          uSettings();
          uRpg();
          uFocus();
          uNotes();
          uMem();
          uHubTab();
          uHook();
          return;
        }
        unlisteners.push(uSettings, uRpg, uFocus, uNotes, uMem, uHubTab, uHook);

        const [initSettings, initRpg, initCatalog, initRoutes, initHook] = await Promise.all([
          getSettings(),
          getPetRpgState(),
          getPetCatalog(),
          getPetExpeditionRoutes().catch(() => ({ routes: [] })),
          getPetHookStatus().catch(() => createFallbackHookStatus())
        ]);
        if (!alive) return;
        settings = initSettings;
        rpg = initRpg;
        catalog = initCatalog;
        expeditionRoutes = initRoutes.routes;
        hookStatus = initHook;

        await refreshUnfinishedNotes();
        if (alive) refreshGreeting();
      } catch (err) {
        if (alive) showToast(formatError(err, '加载宠物养成状态失败'));
      }
    })();

    return () => {
      alive = false;
      document.removeEventListener('visibilitychange', handleVisibility);
      unlisteners.forEach((fn) => fn());
      if (toastTimer) {
        clearTimeout(toastTimer);
        toastTimer = null;
      }
    };
  });

  // Load pet memory whenever species changes
  $effect(() => {
    const sp = activePetSpecies;
    let alive = true;
    void getPetMemorySummary(sp)
      .then((summary) => {
        if (alive) {
          petMemory = summary;
          if (!greetingLine) refreshGreeting();
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  });

  // Auto-scan locally installed Agents whenever Tab 4 ("links") is entered
  $effect(() => {
    if (activeTab === 'links') {
      untrack(() => {
        void scanLocalAgents(false);
      });
    }
  });

  // Live countdown ONLY while hub is open and Pomodoro, Expedition, or active Hook TTLs need ticking
  $effect(() => {
    const pomoOn = rpg.pomodoro.active;
    const expOn = activeExpedition !== null;
    const activeAgents = hookStatus.activeAgents;
    const hookTtlOn = activeTab === 'links' && activeAgents.length > 0;
    if (!pomoOn) {
      completionSyncedEndsAt = 0;
    }
    if (!expOn) {
      expeditionSyncedEndsAt = 0;
    }
    if (!hookTtlOn) {
      hookExpirySyncedKey = '';
    }
    if (docHidden || (!pomoOn && !expOn && !hookTtlOn)) {
      return;
    }
    let effectAlive = true;
    const targetPomoEndsAt = rpg.pomodoro.endsAtMs;
    const targetExpEndsAt = activeExpedition?.endsAtMs ?? 0;

    const tick = (): void => {
      const current = Date.now();
      nowMs = current;
      if (
        pomoOn &&
        targetPomoEndsAt > 0 &&
        current >= targetPomoEndsAt &&
        completionSyncedEndsAt !== targetPomoEndsAt
      ) {
        completionSyncedEndsAt = targetPomoEndsAt;
        void getPetRpgState()
          .then((fresh) => {
            if (effectAlive) rpg = fresh;
          })
          .catch(() => {});
      }
      if (
        expOn &&
        targetExpEndsAt > 0 &&
        current >= targetExpEndsAt &&
        expeditionSyncedEndsAt !== targetExpEndsAt
      ) {
        void settleExpeditionWithFeedback(true, targetExpEndsAt);
      }
      if (hookTtlOn && !hookExpirySyncInFlight) {
        const expiredKey = activeAgents
          .filter((agent) => agent.expiresAtMs > 0 && agent.expiresAtMs <= current)
          .map((agent) => `${agent.agentId}@${agent.expiresAtMs}`)
          .join(',');
        if (expiredKey && hookExpirySyncedKey !== expiredKey) {
          hookExpirySyncedKey = expiredKey;
          hookExpirySyncInFlight = true;
          void getPetHookStatus()
            .then((fresh) => {
              if (effectAlive) hookStatus = fresh;
            })
            .catch(() => {})
            .finally(() => {
              hookExpirySyncInFlight = false;
            });
        }
      }
    };

    untrack(tick);
    const timer = setInterval(tick, 1000);
    return () => {
      effectAlive = false;
      clearInterval(timer);
    };
  });

  async function handleFeed(itemId: string | null, label: string): Promise<void> {
    if (busyAction) return;
    busyAction = true;
    try {
      rpg = await petFeedItem(itemId);
      showToast(`已投喂 ${label}，宠物开心摇尾巴啦`);
    } catch (err) {
      showToast(formatError(err, '投喂失败'));
    } finally {
      busyAction = false;
    }
  }

  async function handleBuy(item: PetCatalogItemDto): Promise<void> {
    if (busyAction) return;
    busyAction = true;
    try {
      rpg = await petBuyItem(item.id);
      showToast(`已兑换 ${item.icon} ${item.name}`);
    } catch (err) {
      showToast(formatError(err, '兑换失败'));
    } finally {
      busyAction = false;
    }
  }

  async function handleOpenBox(): Promise<void> {
    if (busyAction || rpg.pendingBoxes <= 0) return;
    busyAction = true;
    try {
      const reward = await petOpenMysteryBox();
      rpg = reward.state;
      showToast(`🎁 盲盒开启：${reward.rewardLabel}`);
    } catch (err) {
      showToast(formatError(err, '开启盲盒失败'));
    } finally {
      busyAction = false;
    }
  }

  function resolveCustomPomodoroMinutes(raw: unknown): number {
    if (raw === '' || raw === null || raw === undefined) return 25;
    const parsed = typeof raw === 'number' ? raw : Number(raw);
    if (!Number.isFinite(parsed)) return 25;
    return Math.max(1, Math.min(180, Math.round(parsed)));
  }

  async function handleStartPomodoro(): Promise<void> {
    if (busyAction) return;
    const minutes =
      pomoPreset === '25'
        ? 25
        : pomoPreset === '45'
          ? 45
          : resolveCustomPomodoroMinutes(customMinutes);
    if (pomoPreset === 'custom') {
      customMinutes = minutes;
    }
    const bound = selectedNoteId ? activeNotes.find((n) => n.id === selectedNoteId) : null;
    busyAction = true;
    try {
      rpg = await petStartPomodoro(minutes, bound?.id ?? null, bound?.title ?? null);
      nowMs = Date.now();
      showToast(
        bound
          ? `已开始 ${minutes} 分钟陪跑专注：${bound.title.slice(0, 18)}`
          : `已开始 ${minutes} 分钟陪跑专注，宠物安静陪你`
      );
    } catch (err) {
      showToast(formatError(err, '启动番茄专注失败'));
    } finally {
      busyAction = false;
    }
  }

  async function handleCancelPomodoro(): Promise<void> {
    if (busyAction) return;
    busyAction = true;
    try {
      rpg = await petCancelPomodoro();
      showToast('已提前结束专注（零惩罚，休息一下也没关系）');
    } catch (err) {
      showToast(formatError(err, '结束专注失败'));
    } finally {
      busyAction = false;
    }
  }

  async function handleCompletePomodoroNote(): Promise<void> {
    if (busyAction) return;
    busyAction = true;
    try {
      rpg = await petCompletePomodoroNote();
      await refreshUnfinishedNotes();
      showToast('已顺手把这条待办打勾完成 ✨');
    } catch (err) {
      showToast(formatError(err, '打勾待办失败'));
    } finally {
      busyAction = false;
    }
  }

  function handleToggleAnniversaryCard(): void {
    if (activeTab !== 'status') {
      activeTab = 'status';
      anniversaryOpen = true;
      return;
    }
    anniversaryOpen = !anniversaryOpen;
  }

  async function savePetDates(nextBirthday: string, nextAdopted: string): Promise<void> {
    if (savingDates) return;
    const todayMax = maxDateValue;
    if (nextBirthday && nextBirthday > todayMax) {
      birthdayInput = petMemory?.birthday ?? '';
      showToast('生日不能选择未来的日期');
      return;
    }
    if (nextAdopted && nextAdopted > todayMax) {
      adoptedDateInput = petMemory?.adoptedDate ?? '';
      showToast('到家日不能选择未来的日期');
      return;
    }
    savingDates = true;
    try {
      const updated = await updatePetDates({
        species: activePetSpecies,
        birthday: nextBirthday ? nextBirthday : null,
        adoptedDate: nextAdopted ? nextAdopted : null
      });
      petMemory = updated;
      birthdayInput = updated.birthday ?? '';
      adoptedDateInput = updated.adoptedDate ?? '';
      showToast('已保存伙伴纪念日');
    } catch (err) {
      birthdayInput = petMemory?.birthday ?? '';
      adoptedDateInput = petMemory?.adoptedDate ?? '';
      showToast(formatError(err, '保存伙伴纪念日失败'));
    } finally {
      savingDates = false;
    }
  }

  async function handleToggleProp(item: PetCatalogItemDto): Promise<void> {
    if (busyAction) return;
    const wasPlaced = activePropIds.includes(item.id);
    busyAction = true;
    try {
      rpg = await petToggleProp(item.id);
      const nowPlaced = (rpg.activeProps ?? []).includes(item.id);
      if (nowPlaced && !wasPlaced) {
        showToast(`已将 ${item.icon} ${item.name} 摆上桌面（桌面已摆 ${(rpg.activeProps ?? []).length}/2）`);
      } else if (!nowPlaced && wasPlaced) {
        showToast(`已收起桌面摆件 ${item.icon} ${item.name}`);
      }
    } catch (err) {
      showToast(formatError(err, '切换桌面摆件失败'));
    } finally {
      busyAction = false;
    }
  }

  async function handleStartExpedition(route: ExpeditionRouteSummaryDto): Promise<void> {
    if (busyAction) return;
    busyAction = true;
    try {
      rpg = await petStartExpedition(route.id);
      nowMs = Date.now();
      showToast(`🧭 已派出前往「${route.name}」（预计 ${route.durationMinutes} 分钟返程）`);
    } catch (err) {
      showToast(formatError(err, '派出探险失败'));
    } finally {
      busyAction = false;
    }
  }

  async function settleExpeditionWithFeedback(
    silentIfPending = false,
    syncEndsAt?: number
  ): Promise<void> {
    if (busyAction) return;
    if (syncEndsAt) {
      expeditionSyncedEndsAt = syncEndsAt;
    }
    const prevCount = Array.isArray(rpg.postcards) ? rpg.postcards.length : 0;
    const prevTopId = sortedPostcards[0]?.id ?? null;
    busyAction = true;
    try {
      const fresh = await petSettleExpedition();
      rpg = fresh;
      const nextCards = Array.isArray(fresh.postcards) ? fresh.postcards : [];
      const newest = [...nextCards].sort((a, b) => (b.createdAtMs || 0) - (a.createdAtMs || 0))[0];
      if (!fresh.activeExpedition && (nextCards.length > prevCount || (newest && newest.id !== prevTopId))) {
        showToast(
          newest
            ? `📮 探险归来！收到明信片《${newest.title}》+${newest.coinsEarned} 小鱼干`
            : '📮 探险已结算归来！'
        );
      } else if (!silentIfPending) {
        showToast(fresh.activeExpedition ? '宠物还在路上呢，再耐心等一会儿吧' : '当前没有待结算探险');
      }
    } catch (err) {
      if (syncEndsAt && expeditionSyncedEndsAt === syncEndsAt) {
        expeditionSyncedEndsAt = 0;
      }
      if (!silentIfPending) {
        showToast(formatError(err, '检查探险返程失败'));
      }
    } finally {
      busyAction = false;
    }
  }

  function getRouteDisabledReason(route: ExpeditionRouteSummaryDto): string | null {
    if (activeExpedition) return '探险进行中';
    if (rpg.hunger < 25) return '饱食不足 25，先喂点零食吧';
    if (rpg.energy < route.energyCost) return `精力不足 ${route.energyCost}`;
    return null;
  }

  async function scanLocalAgents(showFeedback = false): Promise<void> {
    if (agentScanInFlight) return;
    agentScanInFlight = true;
    scanningAgents = true;
    try {
      const agents = await petScanLocalAgents();
      detectedAgents = agents;
      hasScannedAgents = true;
      if (showFeedback) {
        const installedCount = agents.filter((agent) => agent.installed).length;
        showToast(
          installedCount > 0
            ? `扫描完成，发现 ${installedCount} 个本机 Agent`
            : '扫描完成，暂未检测到已安装的本机 Agent'
        );
      }
    } catch (err) {
      hasScannedAgents = true;
      if (showFeedback) {
        showToast(formatError(err, '扫描本机 Agent 失败'));
      }
    } finally {
      agentScanInFlight = false;
      scanningAgents = false;
    }
  }

  async function handleToggleLocalAgent(
    agent: DetectedAgentHookDto,
    nextEnabled: boolean,
    inputEl: HTMLInputElement | null = null
  ): Promise<void> {
    if (togglingAgentId !== null || hookBusy) {
      if (inputEl) inputEl.checked = agent.hookEnabled;
      return;
    }
    togglingAgentId = agent.id;
    try {
      const res = await petToggleLocalAgentHook(agent.id, nextEnabled);
      detectedAgents = res.agents;
      hookStatus = res.hookStatus;
      if (res.autoToggledListener) {
        const freshSettings = await getSettings().catch(() => null);
        if (freshSettings) settings = freshSettings;
      }
      if (nextEnabled) {
        showToast(
          res.autoToggledListener === 'started'
            ? `已开启 ${agent.name} 联动，并自动启动本地监听`
            : `已开启 ${agent.name} 联动`
        );
      } else {
        showToast(
          res.autoToggledListener === 'stopped'
            ? `已关闭 ${agent.name} 联动，并自动停止本地监听`
            : `已关闭 ${agent.name} 联动`
        );
      }
    } catch (err) {
      if (inputEl) inputEl.checked = agent.hookEnabled;
      showToast(formatError(err, `切换 ${agent.name} 联动失败`));
      void scanLocalAgents(false);
    } finally {
      togglingAgentId = null;
    }
  }

  async function handleToggleHookEnabled(nextEnabled: boolean): Promise<void> {
    if (hookBusy) return;
    hookBusy = true;
    try {
      settings = await updateSettings({ petHookEnabled: nextEnabled });
      hookStatus = await getPetHookStatus();
      if (nextEnabled) {
        showToast(
          hookStatus.running
            ? `已开启本地 Hook 监听（127.0.0.1:${hookStatus.port}）`
            : '端口均被占用，本地 Hook 启动失败，请在下方修改监听端口后重试'
        );
      } else {
        showToast('已关闭本地 Hook 监听（0 线程 · 0 写盘）');
      }
    } catch (err) {
      showToast(formatError(err, '切换 Hook 状态失败'));
    } finally {
      hookBusy = false;
    }
  }

  function normalizeHookPortDraft(raw: unknown): number {
    if (raw === '' || raw === null || raw === undefined) return 47891;
    const parsed = typeof raw === 'number' ? raw : Number(raw);
    if (!Number.isFinite(parsed) || parsed <= 0) return 47891;
    return Math.max(1024, Math.min(65535, Math.round(parsed)));
  }

  async function handleCommitHookPort(): Promise<void> {
    const nextPort = normalizeHookPortDraft(hookPortDraft);
    hookPortDraft = nextPort;
    const currentPort = normalizeHookPortDraft(settings.petHookPort ?? hookStatus.port ?? 47891);
    if (nextPort === currentPort) return;
    if (hookBusy) return;
    hookBusy = true;
    try {
      settings = await updateSettings({ petHookPort: nextPort });
      hookStatus = await getPetHookStatus();
      if (hookEnabled) {
        showToast(
          hookStatus.running
            ? `监听端口已更新并重绑（127.0.0.1:${hookStatus.port}）`
            : `端口 ${nextPort} 绑定失败，请换一个空闲端口重试`
        );
      } else {
        showToast(`监听端口已设为 ${nextPort}（开启本地 Hook 后生效）`);
      }
    } catch (err) {
      showToast(formatError(err, '更新监听端口失败'));
      hookPortDraft = currentPort;
    } finally {
      hookBusy = false;
    }
  }

  async function handleCopyHookUrl(): Promise<void> {
    const ok = await copyPlainText(hookEndpointUrl);
    showToast(ok ? '已复制本地 Hook 接口地址' : '复制失败，请手动选中复制');
  }

  async function handleCopyHookToken(): Promise<void> {
    if (!hookStatus.token) {
      showToast('请先开启本地 Hook 以生成 Token');
      return;
    }
    const ok = await copyPlainText(hookStatus.token);
    showToast(ok ? '已复制 X-ZMemo-Token' : '复制失败，请手动选中复制');
  }

  async function handleCopyCurlCommand(): Promise<void> {
    if (!hookStatus.token) {
      showToast('请先开启本地 Hook 以生成 Token');
      return;
    }
    const cmd =
      settings.resolvedPlatform === 'windows'
        ? `curl.exe -X POST ${hookEndpointUrl} -H "X-ZMemo-Token: ${hookStatus.token}" -H "Content-Type: application/json" -d "{\\"agentId\\":\\"demo-agent\\",\\"label\\":\\"测试Agent\\",\\"state\\":\\"coding\\",\\"note\\":\\"正在运行构建\\"}"`
        : `curl -X POST ${hookEndpointUrl} -H "X-ZMemo-Token: ${hookStatus.token}" -H "Content-Type: application/json" -d '{"agentId":"demo-agent","label":"测试Agent","state":"coding","note":"正在运行构建"}'`;
    const ok = await copyPlainText(cmd);
    showToast(ok ? '已复制 curl 测试命令到剪贴板' : '复制失败，请检查剪贴板权限');
  }

  async function handleCopyAgentPrompt(): Promise<void> {
    if (!hookStatus.token) {
      showToast('请先开启本地 Hook 以生成 Token');
      return;
    }
    const prompt = [
      '【ZMemo 桌面宠物状态联动协议（本机回环 · 纯内存 0 写盘）】',
      `请你在关键节点向本机接口发送 HTTP POST：${hookEndpointUrl}`,
      `请求头：Content-Type: application/json 且 X-ZMemo-Token: ${hookStatus.token}`,
      '请求体 JSON：{"agentId":"<唯一英文ID>","label":"<4~8字中文简称>","state":"<状态>","note":"<不超过20字简述>","eventId":"<可选幂等ID>"}',
      '请为当前会话固定一个唯一的 agentId 与简短 label（避免与并发的其他 Agent 互相覆盖），状态枚举如下：',
      '- coding / running / thinking：开始编码、执行命令或深度思考时上报',
      '- needs_attention：需要用户拍板、输入或确认方案时立即上报（桌宠最高优先级提示）',
      '- success：阶段任务圆满完成时上报（附带唯一 eventId 可让宠物欢呼一次）',
      '- error：遇到阻塞报错时上报',
      '- idle：全部工作收尾结束时上报以清除你的状态卡片',
      '注意：POST 失败请静默忽略，不要阻塞主任务，也不要上报敏感代码或隐私正文。'
    ].join('\n');
    const ok = await copyPlainText(prompt);
    showToast(ok ? '已复制 AI Agent 通用接入提示词' : '复制失败，请检查剪贴板权限');
  }

  async function handleJumpHookAgent(agentId: string, label: string): Promise<void> {
    if (hookBusy || jumpingAgentId !== null) return;
    jumpingAgentId = agentId;
    try {
      const res = await petJumpToHookAgent(agentId);
      if (res.jumped) {
        showToast(res.message || `已切换到 ${res.targetName || label}`);
      } else {
        showToast(res.message || `未能自动切回「${label}」来源窗口`);
      }
    } catch (err) {
      showToast(formatError(err, `跳转到「${label}」失败`));
    } finally {
      jumpingAgentId = null;
    }
  }

  async function handleClearHookAgent(agentId: string | null): Promise<void> {
    if (hookBusy) return;
    hookBusy = true;
    try {
      hookStatus = await petClearHookAgent(agentId);
      showToast(agentId ? `已清除 Agent 状态（${agentId}）` : '已清空全部活跃 Agent 状态');
    } catch (err) {
      showToast(formatError(err, '清除 Agent 状态失败'));
    } finally {
      hookBusy = false;
    }
  }

  async function handleSimulateMultiAgentTest(): Promise<void> {
    if (hookBusy) return;
    hookBusy = true;
    try {
      await petTestHookEvent('demo-build', '前端构建', 'coding', '正在打包资源');
      await petTestHookEvent('demo-test', '单测回归', 'success', '全部用例通过');
      hookStatus = await petTestHookEvent(
        'demo-review',
        '架构评审',
        'needs_attention',
        '有 1 处接口待拍板'
      );
      nowMs = Date.now();
      showToast('已模拟 3 个并发 Agent 状态，可观察优先级与桌宠提示');
    } catch (err) {
      showToast(formatError(err, '模拟多 Agent 测试失败'));
    } finally {
      hookBusy = false;
    }
  }

  async function handleExportBackupFile(): Promise<void> {
    if (backupBusy) return;
    backupBusy = true;
    backupError = null;
    try {
      if (isTauriRuntime()) {
        const res = await petSaveBackupFile();
        showToast(`已导出到下载目录：${res.fileName}`);
      } else {
        const exported = await petExportBackup();
        triggerJsonDownload(exported.json, exported.fileName);
        const { level, coins, postcardsCount } = exported.summary;
        showToast(`已导出存档：Lv.${level} · ${coins} 小鱼干 · ${postcardsCount} 张明信片`);
      }
    } catch (err) {
      const msg = formatError(err, '导出宠物存档失败');
      backupError = msg;
      showToast(msg);
    } finally {
      backupBusy = false;
    }
  }

  async function handleCopyBackupJson(): Promise<void> {
    if (backupBusy) return;
    backupBusy = true;
    backupError = null;
    try {
      const exported = await petExportBackup();
      const ok = await copyPlainText(exported.json);
      const { level, coins, postcardsCount } = exported.summary;
      showToast(
        ok
          ? `已复制存档 JSON：Lv.${level} · ${coins} 小鱼干 · ${postcardsCount} 张明信片`
          : '复制失败，请使用「导出存档文件」'
      );
    } catch (err) {
      const msg = formatError(err, '复制宠物存档失败');
      backupError = msg;
      showToast(msg);
    } finally {
      backupBusy = false;
    }
  }

  function stageBackupImportPreview(rawJson: string, sourceLabel: string): void {
    backupError = null;
    try {
      const summary = parseBackupPreview(rawJson);
      pendingImportJson = rawJson;
      pendingImportSource = sourceLabel;
      pendingImportSummary = summary;
    } catch (err) {
      pendingImportJson = null;
      pendingImportSummary = null;
      pendingImportSource = '';
      backupError = formatError(err, '无法解析宠物存档 JSON');
    }
  }

  async function handleBackupFilePicked(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement | null;
    const file = input?.files?.[0];
    if (!file) return;
    try {
      if (file.size > MAX_BACKUP_BYTES) {
        pendingImportJson = null;
        pendingImportSummary = null;
        pendingImportSource = '';
        backupError = '存档文件超过 512 KB 上限，请确认选择了正确的宠物备份文件';
        return;
      }
      const text = await file.text();
      stageBackupImportPreview(text, `文件：${file.name}`);
    } catch {
      backupError = '读取本地文件失败，请重试';
    } finally {
      if (input) input.value = '';
    }
  }

  function handleParsePastedBackup(): void {
    stageBackupImportPreview(pasteImportText, '粘贴的 JSON 文本');
  }

  function cancelPendingImport(): void {
    pendingImportJson = null;
    pendingImportSummary = null;
    pendingImportSource = '';
    backupError = null;
  }

  async function handleConfirmImportBackup(): Promise<void> {
    if (backupBusy || !pendingImportJson) return;
    backupBusy = true;
    backupError = null;
    try {
      const restored = await petImportBackup(pendingImportJson);
      rpg = restored;
      const freshMem = await getPetMemorySummary(activePetSpecies).catch(() => null);
      if (freshMem) petMemory = freshMem;
      pendingImportJson = null;
      pendingImportSummary = null;
      pendingImportSource = '';
      pasteImportText = '';
      showPasteImport = false;
      refreshGreeting();
      const cardsLen = Array.isArray(restored.postcards) ? restored.postcards.length : 0;
      showToast(`✅ 存档已还原：Lv.${restored.level} · ${restored.coins} 小鱼干 · ${cardsLen} 张明信片`);
    } catch (err) {
      const msg = formatError(err, '还原宠物存档失败');
      backupError = msg;
      showToast(msg);
    } finally {
      backupBusy = false;
    }
  }
</script>

<div class="hub-viewport">
  <div class="hub-shell skin-surface">
    <SkinDecorations skinId={resolvedSkin} compact={true} hideMascot={true} />

    <!-- Top Identity & Wallet Header (frameless drag handle + close button) -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <header
      class="hub-header"
      class:has-washi={resolvedSkin === 'strawberry-journal'}
      onmousedown={handleHeaderMouseDown}
    >
      <div class="hub-identity">
        <div class="hub-avatar-ring" aria-hidden="true">
          {#if activeCustomPack && activeCustomPack.previewUrl}
            <img src={activeCustomPack.previewUrl} width="28" height="28" alt="" draggable="false" />
          {:else if activePetSpecies === 'xiaoman'}
            <img src={xiaomanAvatar} width="28" height="28" alt="" draggable="false" />
          {:else if activePetSpecies === 'cat'}
            {@html PET_AVATAR_CAT_SVG}
          {:else if activePetSpecies === 'pixel'}
            {@html PET_AVATAR_PIXEL_SVG}
          {:else}
            {@html PET_AVATAR_PUPPY_SVG}
          {/if}
        </div>
        <div class="hub-title-block">
          <div class="hub-title-row">
            <h1 class="hub-title">{activePetDisplayName}</h1>
            <span class="hub-level-pill">Lv.{rpg.level}</span>
          </div>
          <div class="hub-sub-row">
            <span>{formatCompanionDaysLabel(petMemory?.companionDays ?? 1)}</span>
            <button
              type="button"
              class="hub-anniversary-pill"
              class:is-open={anniversaryOpen && activeTab === 'status'}
              data-no-drag
              title="设置伙伴生日与到家日"
              aria-expanded={anniversaryOpen && activeTab === 'status'}
              onclick={handleToggleAnniversaryCard}
            >
              {birthdayPillLabel}
            </button>
            {#if currentFocusMode !== 'normal'}
              <span class="hub-focus-tag">{currentFocusLabel}</span>
            {/if}
          </div>
        </div>
      </div>

      <div class="hub-wallet">
        <span class="hub-metric-pill" title="羁绊值">💛 {rpg.bond}</span>
        <span class="hub-metric-pill is-coins" title="小鱼干余额">🐟 {rpg.coins}</span>
        <button
          type="button"
          class="hub-close-btn"
          data-no-drag
          title="关闭养成中心"
          aria-label="关闭宠物养成中心"
          onclick={handleCloseHub}
        >
          ×
        </button>
      </div>
    </header>

    <!-- 4-Tab Bar -->
    <div class="hub-tabs" role="tablist" aria-label="宠物养成中心标签">
      {#each HUB_TABS as tab (tab.id)}
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === tab.id}
          class="hub-tab-btn"
          class:is-active={activeTab === tab.id}
          onclick={() => {
            activeTab = tab.id;
          }}
        >
          <span>{tab.label}</span>
          {#if tab.id === 'status' && rpg.pendingBoxes > 0}
            <span class="hub-tab-badge" aria-label={`${rpg.pendingBoxes} 个待开盲盒`}>
              {rpg.pendingBoxes}
            </span>
          {:else if tab.id === 'postcards' && activeExpedition}
            <span class="hub-tab-dot" aria-label="探险进行中"></span>
          {:else if tab.id === 'links' && hookStatus.activeAgents.length > 0}
            <span class="hub-tab-badge" aria-label={`${hookStatus.activeAgents.length} 个活跃 Agent`}>
              {hookStatus.activeAgents.length}
            </span>
          {/if}
        </button>
      {/each}
    </div>

    <!-- Tab Body -->
    <main class="hub-body zm-scroll">
      {#if activeTab === 'status'}
        <!-- Collapsible Pet Anniversaries Card -->
        {#if anniversaryOpen}
          <section class="hub-card hub-anniversary-card" aria-label="伙伴纪念日">
            <div class="hub-card-head">
              <h2 class="hub-card-title">🎂 {activePetDisplayName}的纪念日</h2>
              <button
                type="button"
                class="hub-btn is-small"
                onclick={() => {
                  anniversaryOpen = false;
                }}
              >
                收起
              </button>
            </div>

            <div class="hub-date-row">
              <label class="hub-date-label" for="hub-pet-birthday">生日</label>
              <div class="hub-date-controls">
                <input
                  id="hub-pet-birthday"
                  type="date"
                  class="hub-date-input"
                  max={maxDateValue}
                  disabled={savingDates}
                  value={birthdayInput}
                  onchange={(e) => {
                    const val = (e.currentTarget as HTMLInputElement).value;
                    birthdayInput = val;
                    void savePetDates(val, adoptedDateInput);
                  }}
                />
                {#if birthdayInput}
                  <button
                    type="button"
                    class="hub-btn is-small"
                    disabled={savingDates}
                    onclick={() => {
                      birthdayInput = '';
                      void savePetDates('', adoptedDateInput);
                    }}
                  >
                    清空
                  </button>
                {/if}
              </div>
            </div>

            <div class="hub-date-row">
              <label class="hub-date-label" for="hub-pet-adopted">到家日</label>
              <div class="hub-date-controls">
                <input
                  id="hub-pet-adopted"
                  type="date"
                  class="hub-date-input"
                  max={maxDateValue}
                  disabled={savingDates}
                  value={adoptedDateInput}
                  onchange={(e) => {
                    const val = (e.currentTarget as HTMLInputElement).value;
                    adoptedDateInput = val;
                    void savePetDates(birthdayInput, val);
                  }}
                />
                {#if adoptedDateInput}
                  <button
                    type="button"
                    class="hub-btn is-small"
                    disabled={savingDates}
                    onclick={() => {
                      adoptedDateInput = '';
                      void savePetDates(birthdayInput, '');
                    }}
                  >
                    清空
                  </button>
                {/if}
              </div>
            </div>

            <p class="hub-note-text">仅保存在本机，用于计算陪伴天数与生日/纪念日庆祝。</p>
          </section>
        {/if}

        <!-- Contextual Dialogue Greeting Card -->
        <section class="hub-card hub-greeting-card" aria-label="伙伴悄悄话">
          <div class="hub-greeting-row">
            <div class="hub-greeting-body">
              <span class="hub-greeting-tag">💬 {activePetDisplayName}想对你说</span>
              <p class="hub-greeting-text">
                {greetingLine || '今天也在桌角乖乖陪着你，慢慢来就好～'}
              </p>
            </div>
            <button
              type="button"
              class="hub-btn is-small hub-greeting-btn"
              onclick={refreshGreeting}
            >
              换一句
            </button>
          </div>
        </section>

        <!-- Mystery Box Banner when pendingBoxes > 0 -->
        {#if rpg.pendingBoxes > 0}
          <section class="hub-card is-accent" aria-label="惊喜盲盒">
            <div class="hub-box-row">
              <div class="hub-box-info">
                <span class="hub-box-title">🎁 有 {rpg.pendingBoxes} 个惊喜盲盒待开启</span>
                <span class="hub-box-sub">
                  已累计开启 {rpg.totalBoxesOpened} 个 · 开出随机零食或小鱼干
                </span>
              </div>
              <button
                type="button"
                class="hub-btn is-primary"
                disabled={busyAction}
                onclick={() => void handleOpenBox()}
              >
                一键开盲盒
              </button>
            </div>
          </section>
        {/if}

        <!-- Identity, XP, 3 Vitals & Behavior Charge -->
        <section class="hub-card" aria-label="宠物成长与状态">
          <div class="hub-card-head">
            <h2 class="hub-card-title">成长与元气</h2>
            <span class="hub-card-meta">Lv.{rpg.level} · {rpg.xp} / {rpg.xpForNextLevel} XP</span>
          </div>

          <div class="hub-bar-track" aria-label={`经验进度 ${xpPercent}%`}>
            <div class="hub-bar-fill" style={`width:${xpPercent}%`}></div>
          </div>

          <div class="hub-stats-grid">
            <div class="hub-stat-tile">
              <div class="hub-stat-top">
                <span class="hub-stat-name">饱食</span>
                <span class="hub-stat-num">{rpg.hunger}</span>
              </div>
              <div class="hub-bar-track">
                <div class="hub-bar-fill is-hunger" style={`width:${rpg.hunger}%`}></div>
              </div>
            </div>

            <div class="hub-stat-tile">
              <div class="hub-stat-top">
                <span class="hub-stat-name">心情</span>
                <span class="hub-stat-num">{rpg.moodScore}</span>
              </div>
              <div class="hub-bar-track">
                <div class="hub-bar-fill is-mood" style={`width:${rpg.moodScore}%`}></div>
              </div>
              {#if rpg.energized}
                <span class="hub-energized-badge">元气 +25%</span>
              {/if}
            </div>

            <div class="hub-stat-tile">
              <div class="hub-stat-top">
                <span class="hub-stat-name">精力</span>
                <span class="hub-stat-num">{rpg.energy}</span>
              </div>
              <div class="hub-bar-track">
                <div class="hub-bar-fill is-energy" style={`width:${rpg.energy}%`}></div>
              </div>
            </div>
          </div>

          <div class="hub-cycle-grid">
            <div class="hub-cycle-item">
              <div class="hub-cycle-head">
                <span>行为充能</span>
                <span>{rpg.chargeProgress} / {rpg.chargeCycleTarget || 500}</span>
              </div>
              <div class="hub-bar-track">
                <div class="hub-bar-fill is-charge" style={`width:${chargePercent}%`}></div>
              </div>
            </div>

            <div class="hub-cycle-item">
              <div class="hub-cycle-head">
                <span>盲盒蓄力</span>
                <span>{rpg.boxCycleProgress} / {rpg.boxCycleTarget || 3000}</span>
              </div>
              <div class="hub-bar-track">
                <div class="hub-bar-fill is-box" style={`width:${boxPercent}%`}></div>
              </div>
            </div>
          </div>
        </section>

        <!-- Quick Feed -->
        <section class="hub-card" aria-label="快捷投喂">
          <div class="hub-card-head">
            <h2 class="hub-card-title">快捷投喂</h2>
            <span class="hub-card-meta">基础小饼干永久免费</span>
          </div>
          <div class="hub-feed-row">
            <button
              type="button"
              class="hub-chip-btn"
              disabled={busyAction}
              onclick={() => void handleFeed(null, '免费小饼干')}
            >
              <span>🍪</span>
              <span>免费小饼干</span>
            </button>
            {#each ownedSnacks as snack (snack.id)}
              <button
                type="button"
                class="hub-chip-btn"
                disabled={busyAction}
                onclick={() => void handleFeed(snack.id, snack.name)}
              >
                <span>{snack.icon}</span>
                <span>{snack.name}</span>
                <span class="hub-chip-count">×{rpg.inventory[snack.id]}</span>
              </button>
            {/each}
            {#if ownedSnacks.length === 0}
              <button
                type="button"
                class="hub-chip-btn is-ghost"
                onclick={() => {
                  activeTab = 'shop';
                }}
              >
                去小铺挑零食 →
              </button>
            {/if}
          </div>
        </section>

        <!-- Pomodoro Companion Panel -->
        <section class="hub-card" aria-label="陪跑番茄专注">
          <div class="hub-card-head">
            <h2 class="hub-card-title">🍅 陪跑番茄专注</h2>
            <span class="hub-card-meta">
              累计 {rpg.totalPomodoroCount} 次 · {rpg.totalPomodoroMinutes} 分钟
            </span>
          </div>

          {#if rpg.pomodoro.justCompletedNoteId}
            <div class="hub-pomo-complete-banner">
              <div class="hub-pomo-complete-text">
                刚刚陪跑完成！要顺手把「{rpg.pomodoro.justCompletedNoteTitle || '绑定待办'}」标记完成吗？
              </div>
              <button
                type="button"
                class="hub-btn is-primary is-small"
                disabled={busyAction}
                onclick={() => void handleCompletePomodoroNote()}
              >
                顺手把这条待办打勾
              </button>
            </div>
          {/if}

          {#if rpg.pomodoro.active}
            <div class="hub-pomo-live">
              <div class="hub-pomo-timer-row">
                <div>
                  <div class="hub-pomo-clock">{pomoCountdownText}</div>
                  {#if rpg.pomodoro.noteTitle}
                    <div class="hub-pomo-bound" title={rpg.pomodoro.noteTitle}>
                      绑定待办：{rpg.pomodoro.noteTitle}
                    </div>
                  {:else}
                    <div class="hub-pomo-bound">自由专注陪跑中（{rpg.pomodoro.durationMinutes} 分钟）</div>
                  {/if}
                </div>
                <button
                  type="button"
                  class="hub-btn"
                  disabled={busyAction}
                  onclick={() => void handleCancelPomodoro()}
                >
                  提前结束
                </button>
              </div>
              <div class="hub-bar-track">
                <div class="hub-bar-fill" style={`width:${pomoProgressPct}%`}></div>
              </div>
              <p class="hub-note-text">
                随时可以提前取消，零惩罚，绝不扣除任何小鱼干、经验或好感。
              </p>
            </div>
          {:else}
            <div class="hub-pomo-presets" role="radiogroup" aria-label="选择番茄时长">
              <button
                type="button"
                role="radio"
                aria-checked={pomoPreset === '25'}
                class="hub-pill-opt"
                class:is-selected={pomoPreset === '25'}
                onclick={() => {
                  pomoPreset = '25';
                }}
              >
                25 分钟
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={pomoPreset === '45'}
                class="hub-pill-opt"
                class:is-selected={pomoPreset === '45'}
                onclick={() => {
                  pomoPreset = '45';
                }}
              >
                45 分钟
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={pomoPreset === 'custom'}
                class="hub-pill-opt"
                class:is-selected={pomoPreset === 'custom'}
                onclick={() => {
                  pomoPreset = 'custom';
                }}
              >
                自定义
              </button>
              {#if pomoPreset === 'custom'}
                <label class="hub-custom-min-wrap">
                  <input
                    type="number"
                    class="hub-custom-min-input"
                    min="1"
                    max="180"
                    bind:value={customMinutes}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        void handleStartPomodoro();
                      }
                    }}
                  />
                  <span>分钟</span>
                </label>
              {/if}
            </div>

            <div class="hub-field-col">
              <label class="hub-field-label" for="hub-pomo-note-select">
                可选绑定一条未完成 ZMemo 待办
              </label>
              <select
                id="hub-pomo-note-select"
                class="hub-select"
                bind:value={selectedNoteId}
              >
                <option value="">不绑定具体待办（纯陪跑）</option>
                {#each activeNotes as note (note.id)}
                  <option value={note.id}>{note.title}</option>
                {/each}
              </select>
            </div>

            <button
              type="button"
              class="hub-btn is-primary"
              disabled={busyAction}
              onclick={() => void handleStartPomodoro()}
            >
              开始陪跑专注
            </button>
            <p class="hub-note-text">
              专注结束后奖励小鱼干与经验；中途取消零惩罚，关掉本窗口也能后台静静计时。
            </p>
          {/if}
        </section>

        <!-- Compact Companion Statistics Card -->
        <section class="hub-card" aria-label="陪伴统计">
          <div class="hub-card-head">
            <h2 class="hub-card-title">📊 陪伴统计</h2>
            <span class="hub-card-meta">累计成长记录</span>
          </div>
          <div class="hub-summary-grid">
            <div class="hub-summary-tile">
              <span class="hub-summary-label">🍅 番茄专注</span>
              <span class="hub-summary-value">{rpg.totalPomodoroCount} 次</span>
              <span class="hub-summary-sub">累计 {rpg.totalPomodoroMinutes} 分钟</span>
            </div>
            <div class="hub-summary-tile">
              <span class="hub-summary-label">🧭 挂机探险</span>
              <span class="hub-summary-value">{totalExpeditionsCount} 次</span>
              <span class="hub-summary-sub">已收 {sortedPostcards.length} 张明信片</span>
            </div>
            <div class="hub-summary-tile">
              <span class="hub-summary-label">🎁 拆开盲盒</span>
              <span class="hub-summary-value">{rpg.totalBoxesOpened} 个</span>
              <span class="hub-summary-sub">待开 {rpg.pendingBoxes} 个</span>
            </div>
            <div class="hub-summary-tile">
              <span class="hub-summary-label">📮 故事收藏</span>
              <span class="hub-summary-value">{sortedPostcards.length} 张</span>
              <span class="hub-summary-sub">羁绊 {rpg.bond} · Lv.{rpg.level}</span>
            </div>
          </div>
        </section>
      {:else if activeTab === 'shop'}
        <section class="hub-card" aria-label="小铺余额">
          <div class="hub-card-head">
            <h2 class="hub-card-title">小铺与摆件</h2>
            <span class="hub-metric-pill is-coins">🐟 {rpg.coins} 小鱼干</span>
          </div>
          <p class="hub-note-text">
            通过完成待办、番茄陪跑和日常互动攒小鱼干，给宠物添置美味零食和桌面小物件。
          </p>
        </section>

        {#each [
          { title: '精选零食', subtitle: '即时补充饱食、心情与精力', items: snackItems },
          { title: '桌面小摆件', subtitle: `桌面已摆 ${activePropCount}/2`, items: propItems },
          { title: '后期自动化设施', subtitle: '拥有即自动生效 · 0 额外配置', items: automationItems }
        ] as group (group.title)}
          {#if group.items.length > 0}
            <div class="hub-shop-section">
              <div class="hub-section-heading">
                <span>{group.title}</span>
                <span>{group.subtitle}</span>
              </div>
              <div class="hub-shop-grid">
                {#each group.items as item (item.id)}
                  {@const isFree = item.price <= 0}
                  {@const owned = rpg.inventory[item.id] ?? 0}
                  {@const atLimit = item.maxOwned > 0 && owned >= item.maxOwned}
                  {@const canAfford = rpg.coins >= item.price}
                  {@const isPropPlaced = item.category === 'prop' && activePropIds.includes(item.id)}
                  {@const effects = formatEffects(item)}
                  <article class="hub-item-card" class:is-placed={isPropPlaced}>
                    <div class="hub-item-top">
                      <span class="hub-item-icon" aria-hidden="true">{item.icon}</span>
                      <div class="hub-item-meta">
                        <div class="hub-item-name-row">
                          <span class="hub-item-name" title={item.name}>{item.name}</span>
                          {#if !isFree && owned > 0}
                            <span class="hub-item-owned" class:is-active-badge={isPropPlaced}>
                              {isPropPlaced ? '桌面摆放中' : item.maxOwned === 1 ? '已拥有' : `×${owned}`}
                            </span>
                          {/if}
                        </div>
                        <p class="hub-item-desc">{item.description}</p>
                      </div>
                    </div>

                    {#if effects.length > 0}
                      <div class="hub-item-effects">
                        {#each effects as tag (tag)}
                          <span class="hub-effect-tag">{tag}</span>
                        {/each}
                      </div>
                    {/if}

                    {#if item.category === 'automation' && owned > 0}
                      <div class="hub-auto-active-badge">
                        <span class="hub-auto-dot" aria-hidden="true"></span>
                        <span>已生效 · {getAutomationPerk(item.id)}</span>
                      </div>
                    {/if}

                    <div class="hub-item-foot">
                      <span class="hub-item-price">{isFree ? '免费' : `🐟 ${item.price}`}</span>
                      <div class="hub-item-actions">
                        {#if isFree}
                          <button
                            type="button"
                            class="hub-btn is-primary is-small"
                            disabled={busyAction}
                            onclick={() => void handleFeed(item.id, item.name)}
                          >
                            免费投喂
                          </button>
                        {:else if item.category === 'prop' && owned > 0}
                          <button
                            type="button"
                            class="hub-btn is-small"
                            class:is-primary={!isPropPlaced}
                            disabled={busyAction}
                            onclick={() => void handleToggleProp(item)}
                          >
                            {isPropPlaced ? '收起' : '摆上桌面'}
                          </button>
                        {:else if item.category === 'automation' && owned > 0}
                          <span class="hub-auto-pill">已生效</span>
                        {:else}
                          {#if item.category === 'snack' && owned > 0}
                            <button
                              type="button"
                              class="hub-btn is-small"
                              disabled={busyAction}
                              onclick={() => void handleFeed(item.id, item.name)}
                            >
                              喂食
                            </button>
                          {/if}
                          <button
                            type="button"
                            class="hub-btn is-primary is-small"
                            disabled={busyAction || atLimit || !canAfford}
                            onclick={() => void handleBuy(item)}
                          >
                            {atLimit ? '已拥有' : canAfford ? '兑换' : '不足'}
                          </button>
                        {/if}
                      </div>
                    </div>
                  </article>
                {/each}
              </div>
            </div>
          {/if}
        {/each}
      {:else if activeTab === 'postcards'}
        <!-- Active Expedition Live Card -->
        {#if activeExpedition}
          <section class="hub-card is-accent" aria-label="进行中的探险">
            <div class="hub-card-head">
              <h2 class="hub-card-title">
                {activeExpedition.icon} 正在前往「{activeExpedition.routeName}」
              </h2>
              <span class="hub-card-meta">{activeExpedition.durationMinutes} 分钟行程</span>
            </div>

            <div class="hub-exp-live-row">
              <div>
                <div class="hub-pomo-clock">{expRemainingMs > 0 ? expCountdownText : '00:00'}</div>
                <div class="hub-pomo-bound">
                  {expRemainingMs > 0
                    ? '关掉本窗口也能后台静静探险，跨重启自动结算'
                    : '小伙伴已经回到桌面门口啦，快来收明信片！'}
                </div>
              </div>
              <button
                type="button"
                class="hub-btn is-primary is-small"
                disabled={busyAction}
                onclick={() => void settleExpeditionWithFeedback(false)}
              >
                检查返程
              </button>
            </div>

            <div class="hub-bar-track" aria-label={`探险进度 ${expProgressPct}%`}>
              <div class="hub-bar-fill" style={`width:${expProgressPct}%`}></div>
            </div>
          </section>
        {/if}

        <!-- Expedition Route Picker -->
        <section class="hub-card" aria-label="派遣挂机探险">
          <div class="hub-card-head">
            <h2 class="hub-card-title">🧭 派遣轻探险</h2>
            <span class="hub-card-meta">饱食 {rpg.hunger} · 精力 {rpg.energy}</span>
          </div>

          {#if expeditionRoutes.length > 0}
            <div class="hub-route-grid">
              {#each expeditionRoutes as route (route.id)}
                {@const disabledReason = getRouteDisabledReason(route)}
                <article class="hub-route-card">
                  <div class="hub-route-top">
                    <span class="hub-route-icon" aria-hidden="true">{route.icon}</span>
                    <span class="hub-route-time">{route.durationMinutes} 分钟</span>
                  </div>
                  <div class="hub-route-name">{route.name}</div>
                  <p class="hub-route-note">{route.description}</p>
                  <div class="hub-route-meta-tags">
                    <span class="hub-effect-tag">⚡ 耗精力 {route.energyCost}</span>
                    <span class="hub-effect-tag">🐟 {route.minCoins}–{route.maxCoins}</span>
                  </div>
                  <button
                    type="button"
                    class="hub-btn is-primary is-small hub-route-btn"
                    disabled={busyAction || disabledReason !== null}
                    title={disabledReason ?? `派出前往${route.name}`}
                    onclick={() => void handleStartExpedition(route)}
                  >
                    派出探险
                  </button>
                  {#if disabledReason}
                    <span class="hub-route-disabled-hint">{disabledReason}</span>
                  {/if}
                </article>
              {/each}
            </div>
          {:else}
            <p class="hub-note-text">正在加载探险路线…</p>
          {/if}

          <p class="hub-note-text">
            饱食 ≥ 25 且精力足够即可出发；探险途中离线或重启软件都会按时间自动结算并寄回明信片。
          </p>
        </section>

        <!-- Postcards Gallery Wall -->
        <section class="hub-card" aria-label="故事明信片墙">
          <div class="hub-card-head">
            <h2 class="hub-card-title">📮 故事明信片墙</h2>
            <span class="hub-card-meta">
              已收集 {sortedPostcards.length} 张 · 累计探险 {totalExpeditionsCount} 次
            </span>
          </div>

          {#if sortedPostcards.length === 0}
            <div class="hub-empty-wall">
              <span class="hub-empty-icon" aria-hidden="true">✉️</span>
              <p class="hub-note-text">
                明信片墙还是空的，挑选一条上面的路线派小伙伴出去逛逛吧！
              </p>
            </div>
          {:else}
            <div class="hub-postcard-list">
              {#each sortedPostcards as card (card.id)}
                <article class="hub-postcard-item">
                  <div class="hub-postcard-head">
                    <div class="hub-postcard-title-row">
                      <span class="hub-postcard-icon" aria-hidden="true">{card.icon}</span>
                      <span class="hub-postcard-title">{card.title}</span>
                    </div>
                    <span class="hub-postcard-route">{card.routeName}</span>
                  </div>
                  <p class="hub-postcard-story">{card.story}</p>
                  <div class="hub-postcard-foot">
                    <div class="hub-postcard-rewards">
                      <span class="hub-effect-tag">🐟 +{card.coinsEarned} 小鱼干</span>
                      {#if card.bonusItemName}
                        <span class="hub-effect-tag is-bonus">🎁 {card.bonusItemName}</span>
                      {/if}
                    </div>
                    <span class="hub-postcard-date">{formatPostcardDate(card.createdAtMs)}</span>
                  </div>
                </article>
              {/each}
            </div>
          {/if}
        </section>
      {:else}
        <!-- Local Agent Auto-Scan & Per-Agent Hook Toggle Dashboard -->
        <section class="hub-card" aria-label="本机 Agent 联动">
          <div class="hub-card-head">
            <h2 class="hub-card-title">🤖 本机 Agent 联动</h2>
            <div class="hub-hook-head-right">
              <span
                class="hub-hook-run-badge"
                class:is-running={hookStatus.running}
              >
                <span class="hub-hook-run-dot" aria-hidden="true"></span>
                <span>
                  {hookStatus.running
                    ? `监听中 · ${enabledLocalAgentCount} 个已接入`
                    : '未开启 · 0 线程'}
                </span>
              </span>
              <button
                type="button"
                class="hub-btn is-small"
                disabled={scanningAgents}
                onclick={() => void scanLocalAgents(true)}
              >
                {scanningAgents ? '扫描中…' : '重新扫描'}
              </button>
            </div>
          </div>

          <!-- Detected Local Agents Toggle List -->
          {#if scanningAgents && !hasScannedAgents && installedAgents.length === 0}
            <p class="hub-note-text">正在扫描本机已安装的 Agent…</p>
          {:else if installedAgents.length > 0}
            <div class="hub-local-agent-list">
              {#each installedAgents as agent (agent.id)}
                {@const badge = getLocalAgentBadge(agent.id)}
                {@const switchDisabled = togglingAgentId === agent.id || hookBusy}
                <div class="hub-local-agent-row" class:is-enabled={agent.hookEnabled}>
                  <div class="hub-local-agent-main">
                    <span
                      class={`hub-local-agent-badge is-agent-${badge.tone}`}
                      aria-hidden="true"
                    >
                      {badge.code}
                    </span>
                    <div class="hub-local-agent-info">
                      <span class="hub-local-agent-name" title={agent.configPath}>
                        {agent.name}
                      </span>
                      <span class="hub-local-agent-sub">
                        {agent.hookEnabled ? '已开启 · 自动上报工作状态' : '未开启'}
                      </span>
                      {#if agent.note}
                        <span class="hub-local-agent-note">{agent.note}</span>
                      {/if}
                    </div>
                  </div>
                  <label
                    class="hub-switch"
                    title={agent.hookEnabled ? `关闭 ${agent.name} 联动` : `开启 ${agent.name} 联动`}
                  >
                    <input
                      type="checkbox"
                      checked={agent.hookEnabled}
                      disabled={switchDisabled}
                      onchange={(e) => {
                        const inputEl = e.currentTarget as HTMLInputElement;
                        void handleToggleLocalAgent(agent, inputEl.checked, inputEl);
                      }}
                    />
                    <span class="hub-switch-label">
                      {togglingAgentId === agent.id
                        ? '处理中'
                        : agent.hookEnabled
                          ? '已开启'
                          : '未开启'}
                    </span>
                  </label>
                </div>
              {/each}
            </div>
          {:else}
            <p class="hub-note-text">
              未检测到本机已安装的 Claude Code、Codex、Antigravity、Cursor 或 Gemini CLI；若使用自定义脚本，可展开下方「高级与自定义接入」。
            </p>
          {/if}

          <!-- Real-Time Multi-Agent Concurrent Status Board -->
          <div class="hub-hook-board">
            <div class="hub-hook-board-head">
              <span class="hub-field-label">
                实时活跃 Agent（{hookStatus.activeAgents.length}/16）
              </span>
              {#if hookStatus.activeAgents.length > 0}
                <button
                  type="button"
                  class="hub-btn is-small"
                  disabled={hookBusy}
                  onclick={() => void handleClearHookAgent(null)}
                >
                  清空全部
                </button>
              {/if}
            </div>

            {#if hookStatus.activeAgents.length === 0}
              <p class="hub-note-text">
                开启上方对应 Agent 开关后，并发运行中的任务状态会自动出现在这里并在桌宠冒泡提醒。
              </p>
            {:else}
              <div class="hub-agent-list">
                {#each hookStatus.activeAgents as agent (agent.agentId)}
                  {@const meta = getHookStateMeta(agent.state)}
                  <article class="hub-agent-card">
                    <div class="hub-agent-top">
                      <div class="hub-agent-id-group">
                        <span class={`hub-agent-state-pill is-tone-${meta.tone}`}>
                          {meta.label}
                        </span>
                        <span class="hub-agent-label">{agent.label}</span>
                        <code class="hub-agent-id">{agent.agentId}</code>
                      </div>
                      <div class="hub-hook-mini-actions">
                        <button
                          type="button"
                          class="hub-btn is-small"
                          disabled={hookBusy || jumpingAgentId === agent.agentId}
                          title={agent.sourceApp ? `跳转到 ${agent.sourceApp}` : '跳回来源窗口'}
                          onclick={() => void handleJumpHookAgent(agent.agentId, agent.label)}
                        >
                          {jumpingAgentId === agent.agentId ? '跳转中' : '跳转'}
                        </button>
                        <button
                          type="button"
                          class="hub-btn is-small"
                          disabled={hookBusy}
                          onclick={() => void handleClearHookAgent(agent.agentId)}
                        >
                          清除
                        </button>
                      </div>
                    </div>
                    <div class="hub-agent-bottom">
                      <span class="hub-agent-note">{agent.note || '无附加说明'}</span>
                      <span class="hub-agent-ttl">
                        {formatRemainingTtl(agent.expiresAtMs, nowMs)}
                      </span>
                    </div>
                  </article>
                {/each}
              </div>
            {/if}
          </div>

          <!-- Default-Collapsed Advanced & Custom Integration Panel -->
          <details class="hub-hook-advanced">
            <summary class="hub-hook-advanced-summary">
              高级与自定义接入（监听服务、端口、Token 与自定义脚本）
            </summary>
            <div class="hub-hook-advanced-body">
              <div class="hub-hook-endpoint-box">
                <div class="hub-hook-kv-row hub-hook-manual-row">
                  <span class="hub-hook-kv-label">本地监听</span>
                  <span class="hub-hook-manual-desc">
                    {hookStatus.running ? '监听中 · 纯内存 0 写盘' : '已关闭 · 0 线程'}
                  </span>
                  <label
                    class="hub-switch"
                    title={hookEnabled ? '关闭本地 HTTP 监听' : '开启本地 HTTP 监听'}
                  >
                    <input
                      type="checkbox"
                      checked={hookEnabled}
                      disabled={hookBusy}
                      onchange={(e) =>
                        void handleToggleHookEnabled((e.currentTarget as HTMLInputElement).checked)}
                    />
                    <span class="hub-switch-label">{hookEnabled ? '已开启' : '未开启'}</span>
                  </label>
                </div>
                <div class="hub-hook-kv-row">
                  <label class="hub-hook-kv-label" for="hub-hook-port-input">监听端口</label>
                  <input
                    id="hub-hook-port-input"
                    type="number"
                    class="hub-hook-port-input"
                    min="1024"
                    max="65535"
                    step="1"
                    disabled={hookBusy}
                    bind:value={hookPortDraft}
                    onblur={() => void handleCommitHookPort()}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        void handleCommitHookPort();
                      }
                    }}
                  />
                  <span class="hub-hook-port-hint">1024–65535 · 默认 47891</span>
                </div>
                <div class="hub-hook-kv-row">
                  <span class="hub-hook-kv-label">本机接口</span>
                  <code class="hub-hook-code" title={hookEndpointUrl}>{hookEndpointUrl}</code>
                  <button
                    type="button"
                    class="hub-btn is-small"
                    onclick={() => void handleCopyHookUrl()}
                  >
                    复制
                  </button>
                </div>
                <div class="hub-hook-kv-row">
                  <span class="hub-hook-kv-label">校验 Token</span>
                  <code class="hub-hook-code">
                    {tokenRevealed ? (hookStatus.token || '未生成') : maskHookToken(hookStatus.token)}
                  </code>
                  <div class="hub-hook-mini-actions">
                    <button
                      type="button"
                      class="hub-btn is-small"
                      onclick={() => {
                        tokenRevealed = !tokenRevealed;
                      }}
                    >
                      {tokenRevealed ? '隐藏' : '显示'}
                    </button>
                    <button
                      type="button"
                      class="hub-btn is-small"
                      onclick={() => void handleCopyHookToken()}
                    >
                      复制
                    </button>
                  </div>
                </div>
              </div>

              <div class="hub-hook-copy-tools">
                <button
                  type="button"
                  class="hub-btn is-small"
                  onclick={() => void handleCopyCurlCommand()}
                >
                  📋 复制 curl 测试命令
                </button>
                <button
                  type="button"
                  class="hub-btn is-small"
                  onclick={() => void handleCopyAgentPrompt()}
                >
                  🤖 复制 AI Agent 通用接入提示词
                </button>
                <button
                  type="button"
                  class="hub-btn is-small hub-hook-test-btn"
                  disabled={hookBusy}
                  onclick={() => void handleSimulateMultiAgentTest()}
                >
                  🧪 模拟多 Agent 测试
                </button>
              </div>
            </div>
          </details>
        </section>

        <!-- Pet Save One-Click Backup & Restore Card -->
        <section class="hub-card" aria-label="宠物存档一键备份与还原">
          <div class="hub-card-head">
            <h2 class="hub-card-title">💾 宠物存档一键备份与还原</h2>
            <span class="hub-card-meta">纯本地 JSON</span>
          </div>

          <div class="hub-privacy-note">
            仅备份/还原宠物养成与陪伴记忆，绝不包含或改动任何便签与分组。
          </div>

          <div class="hub-backup-grid">
            <button
              type="button"
              class="hub-btn is-primary is-small"
              disabled={backupBusy}
              onclick={() => void handleExportBackupFile()}
            >
              ⬇️ 导出存档文件 (.json)
            </button>
            <button
              type="button"
              class="hub-btn is-small"
              disabled={backupBusy}
              onclick={() => void handleCopyBackupJson()}
            >
              📋 复制存档 JSON
            </button>
            <button
              type="button"
              class="hub-btn is-small"
              disabled={backupBusy}
              onclick={() => backupFileInputEl?.click()}
            >
              📂 从文件导入还原
            </button>
            <button
              type="button"
              class="hub-btn is-small"
              disabled={backupBusy}
              onclick={() => {
                showPasteImport = !showPasteImport;
                backupError = null;
              }}
            >
              {showPasteImport ? '收起粘贴框' : '📝 粘贴 JSON 还原'}
            </button>
          </div>

          <input
            bind:this={backupFileInputEl}
            type="file"
            accept=".json,application/json"
            class="hub-hidden-file-input"
            onchange={(e) => void handleBackupFilePicked(e)}
          />

          {#if showPasteImport}
            <div class="hub-backup-paste-box">
              <textarea
                class="hub-backup-textarea"
                rows="4"
                placeholder="请在此粘贴之前导出的宠物存档 JSON 内容…"
                bind:value={pasteImportText}
              ></textarea>
              <div class="hub-backup-paste-actions">
                <button
                  type="button"
                  class="hub-btn is-primary is-small"
                  disabled={backupBusy || !pasteImportText.trim()}
                  onclick={handleParsePastedBackup}
                >
                  解析并预览存档
                </button>
                {#if pasteImportText}
                  <button
                    type="button"
                    class="hub-btn is-small"
                    disabled={backupBusy}
                    onclick={() => {
                      pasteImportText = '';
                      backupError = null;
                    }}
                  >
                    清空
                  </button>
                {/if}
              </div>
            </div>
          {/if}

          {#if backupError}
            <div class="hub-backup-error" role="alert">{backupError}</div>
          {/if}

          {#if pendingImportSummary && pendingImportJson}
            <div class="hub-backup-preview" role="region" aria-label="待还原存档预览">
              <div class="hub-backup-preview-head">
                <span class="hub-backup-preview-title">待还原存档预览</span>
                <span class="hub-card-meta">{pendingImportSource}</span>
              </div>
              <div class="hub-backup-preview-tags">
                <span class="hub-effect-tag">Lv.{pendingImportSummary.level}</span>
                <span class="hub-effect-tag">💛 羁绊 {pendingImportSummary.bond}</span>
                <span class="hub-effect-tag">🐟 {pendingImportSummary.coins} 小鱼干</span>
                <span class="hub-effect-tag">📮 {pendingImportSummary.postcardsCount} 张明信片</span>
                {#if pendingImportSummary.companionSpeciesCount > 0}
                  <span class="hub-effect-tag">
                    🐾 {pendingImportSummary.companionSpeciesCount} 位伙伴记忆
                  </span>
                {/if}
              </div>
              <p class="hub-note-text">
                确认还原将覆盖当前宠物养成进度与陪伴记忆，你的便签与分组完全不受影响。
              </p>
              <div class="hub-backup-confirm-row">
                <button
                  type="button"
                  class="hub-btn is-primary is-small"
                  disabled={backupBusy}
                  onclick={() => void handleConfirmImportBackup()}
                >
                  {backupBusy ? '还原中…' : '确认还原存档'}
                </button>
                <button
                  type="button"
                  class="hub-btn is-small"
                  disabled={backupBusy}
                  onclick={cancelPendingImport}
                >
                  取消
                </button>
              </div>
            </div>
          {/if}
        </section>

        <p class="hub-links-footer-note">
          宠物外形、活动方式、陪伴活跃度、防打扰与提醒等设置，请前往主窗口「偏好设置 → 宠物」统一调整。
        </p>
      {/if}
    </main>

    {#if toastMessage}
      <div class="hub-toast" role="status" aria-live="polite">
        <span>{toastMessage}</span>
        <button
          type="button"
          class="hub-toast-close"
          aria-label="关闭提示"
          onclick={() => {
            toastMessage = null;
          }}
        >
          ×
        </button>
      </div>
    {/if}
  </div>
</div>
