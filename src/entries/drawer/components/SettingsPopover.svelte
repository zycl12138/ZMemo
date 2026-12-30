<script lang="ts">
  import { ICONS } from '../../../lib/components/icons';
  import ReleaseNotesView from '../../../lib/components/ReleaseNotesView.svelte';
  import {
    checkForUpdate,
    deleteCustomPetPack,
    emitPetOpacityPreview,
    exportDiagnostics,
    exportNotes,
    exportNotesToFile,
    getAppVersion,
    importCustomPetPack,
    importNotesJson,
    installUpdate,
    isTauriRuntime,
    onUpdateProgress,
    openPetPacksDir,
    petOpenHub,
    petSetFocusMode,
    previewNotesImport,
    runAutoArchive
  } from '../../../lib/ipc';
  import type {
    AppSettingsDto,
    BuiltinPetId,
    ClipboardCaptureMode,
    CustomPetPackDto,
    DockSide,
    ExportFormat,
    ImportPetPackFileInput,
    ListDensity,
    NoteBackupImportPreviewDto,
    PetActivityLevel,
    PetDesktopZoneMode,
    PetDoubleClickAction,
    PetFocusMode,
    PetId,
    PetMode,
    PetOpacityPreviewPayload,
    PetSize,
    PetStripAlign,
    SyncStatusDto,
    UnlistenFn,
    UpdateCheckResultDto,
    UpdateMirrorMode,
    UpdateProgressEvent
  } from '../../../lib/ipc/types';
  import {
    DEFAULT_PET_GHOST_OPACITY,
    DEFAULT_PET_OPACITY,
    MAX_PET_OPACITY,
    MIN_PET_OPACITY,
    PET_OPTIONS,
    PET_SIZE_OPTIONS,
    normalizePetGhostOpacity,
    normalizePetId,
    normalizePetOpacity,
    normalizePetSize
  } from '../../../lib/pet/species';
  import {
    ensureCustomPetPacksLoaded,
    getCustomPetPacksState,
    refreshCustomPetPacks
  } from '../../../lib/pet/customPack/store.svelte';
  import {
    PET_AVATAR_AUTO_SVG,
    PET_AVATAR_CAT_SVG,
    PET_AVATAR_NONE_SVG,
    PET_AVATAR_PIXEL_SVG,
    PET_AVATAR_PUPPY_SVG
  } from '../../../lib/skins/mascots';
  import xiaomanAvatar from '../../../lib/pet/xiaoman/assets/avatar.webp';
  import { copyPlainText } from '../../../lib/utils/clipboard';
  import { shortDeviceId } from '../../../lib/utils/format';

  const PET_AVATARS: Record<BuiltinPetId, string> = {
    auto: PET_AVATAR_AUTO_SVG,
    puppy: PET_AVATAR_PUPPY_SVG,
    cat: PET_AVATAR_CAT_SVG,
    pixel: PET_AVATAR_PIXEL_SVG,
    xiaoman: `<img src="${xiaomanAvatar}" width="24" height="24" alt="" draggable="false" />`,
    none: PET_AVATAR_NONE_SVG
  };

  type SettingsTab = 'general' | 'shortcuts' | 'appearance' | 'pet' | 'about';
  type GlobalShortcutField = 'globalShortcut' | 'clickThroughShortcut' | 'clipboardCaptureShortcut';
  type EdgeDockSensitivity = 'fast' | 'standard' | 'slow';
  type PetRoamMode = 'in-window' | 'bottom-strip' | 'free';
  type PetCompanionTier = 'static' | 'quiet' | 'balanced' | 'lively';

  interface AppearancePreviewPatch {
    drawerOpacity?: number;
    fontSizePx?: number;
    listDensity?: ListDensity;
  }

  interface Props {
    settings: AppSettingsDto;
    syncStatus: SyncStatusDto;
    updateResult: UpdateCheckResultDto | null;
    initialTab?: SettingsTab | 'data';
    onpreviewappearance?: (preview: AppearancePreviewPatch) => void;
    onupdatechecked: (result: UpdateCheckResultDto) => void;
    onupdatesettings: (patch: Partial<AppSettingsDto>) => Promise<boolean | void> | boolean | void;
    onarchived: () => Promise<void>;
    onopenwhatsnew?: () => void;
    onnotify: (message: string) => void;
    onclose: () => void;
  }

  let {
    settings,
    syncStatus,
    updateResult,
    initialTab = 'general',
    onpreviewappearance,
    onupdatechecked,
    onupdatesettings,
    onarchived,
    onopenwhatsnew,
    onnotify,
    onclose
  }: Props = $props();

  const SETTINGS_TABS: readonly { id: SettingsTab; label: string }[] = [
    { id: 'general', label: '常规' },
    { id: 'shortcuts', label: '快捷键' },
    { id: 'appearance', label: '界面' },
    { id: 'pet', label: '宠物' },
    { id: 'about', label: '数据与关于' }
  ];

  const DEFAULT_GLOBAL_SHORTCUTS: Record<GlobalShortcutField, string> = {
    globalShortcut: 'Alt+`',
    clickThroughShortcut: 'Alt+Shift+P',
    clipboardCaptureShortcut: 'Alt+Shift+V'
  };

  const GLOBAL_SHORTCUT_ITEMS: readonly {
    field: GlobalShortcutField;
    label: string;
    desc: string;
    defaultValue: string;
  }[] = [
    {
      field: 'globalShortcut',
      label: '呼出 / 收起主抽屉',
      desc: '在任意应用前快速唤出或隐藏 ZMemo 主抽屉',
      defaultValue: DEFAULT_GLOBAL_SHORTCUTS.globalShortcut
    },
    {
      field: 'clickThroughShortcut',
      label: '一键开关全部穿透窗',
      desc: '置顶便签、输入框、列表与桌宠一键切为穿透或全部恢复',
      defaultValue: DEFAULT_GLOBAL_SHORTCUTS.clickThroughShortcut
    },
    {
      field: 'clipboardCaptureShortcut',
      label: '剪贴板一键变便签',
      desc: '按需抓取当前系统剪贴板中的文本或截图，一键保存为便签',
      defaultValue: DEFAULT_GLOBAL_SHORTCUTS.clipboardCaptureShortcut
    }
  ];

  const CLIPBOARD_CAPTURE_MODE_OPTIONS: readonly {
    id: ClipboardCaptureMode;
    label: string;
    desc: string;
  }[] = [
    {
      id: 'drawer',
      label: '存入抽屉并提示',
      desc: '提示条附带一键「撕到桌面」按钮，静默不打扰'
    },
    {
      id: 'sticky',
      label: '直接撕成桌面便签',
      desc: '按下快捷键后直接弹出一张置顶悬浮便签'
    }
  ];

  const IN_APP_SHORTCUT_ITEMS: readonly { keys: readonly string[]; desc: string }[] = [
    { keys: ['Cmd/Ctrl', 'K'], desc: '打开极速命令面板（搜索便签与快捷动作）' },
    { keys: ['Enter'], desc: '保存便签（自动识别时间、倒计时与分组）' },
    { keys: ['Shift', 'Enter'], desc: '按原文保存（跳过智能识别）' },
    { keys: ['Tab'], desc: '采纳行内计算结果' },
    { keys: ['Esc'], desc: '收起编辑 / 关闭面板' }
  ];

  const EDGE_SENSITIVITY_OPTIONS: readonly {
    id: EdgeDockSensitivity;
    label: string;
    hoverExpandDelayMs: number;
    leaveCollapseDelayMs: number;
  }[] = [
    { id: 'fast', label: '灵敏', hoverExpandDelayMs: 80, leaveCollapseDelayMs: 250 },
    { id: 'standard', label: '标准', hoverExpandDelayMs: 180, leaveCollapseDelayMs: 450 },
    { id: 'slow', label: '舒缓', hoverExpandDelayMs: 360, leaveCollapseDelayMs: 900 }
  ];

  const PET_ROAM_OPTIONS: readonly { id: PetRoamMode; label: string; desc: string }[] = [
    {
      id: 'in-window',
      label: '窗口内',
      desc: '仅在主窗口与便签内陪伴，不占桌面空间，资源占用最低'
    },
    {
      id: 'bottom-strip',
      label: '桌面底部',
      desc: '限制在桌面底部微活动带内走动，不遮挡屏幕上方工作区'
    },
    {
      id: 'free',
      label: '全屏自由',
      desc: '全桌面跨屏漫步、拎起抛投并爬上其他软件窗口，切回窗口内立即释放内存'
    }
  ];

  const PET_COMPANION_TIERS: readonly {
    id: PetCompanionTier;
    label: string;
    desc: string;
    patch: Partial<AppSettingsDto>;
  }[] = [
    {
      id: 'static',
      label: '静态摆件',
      desc: '原地安静呆着，不乱跑也不主动弹窗',
      patch: { petInteractive: false }
    },
    {
      id: 'quiet',
      label: '安静省电',
      desc: '极低频走动，关闭随机气泡与轻捣乱，最省电',
      patch: {
        petInteractive: true,
        petActivityLevel: 'quiet',
        petEventFrequency: 'off',
        petMischiefEnabled: false,
        petRoutineEnabled: false
      }
    },
    {
      id: 'balanced',
      label: '日常陪伴 · 推荐',
      desc: '适度走动、日常作息与温和气泡，办公时绝不睡死，离开自动休眠',
      patch: {
        petInteractive: true,
        petActivityLevel: 'balanced',
        petEventFrequency: 'low',
        petMischiefEnabled: true,
        petRoutineEnabled: true
      }
    },
    {
      id: 'lively',
      label: '元气活泼',
      desc: '高频走动爬窗、活跃微事件与轻捣乱，持续保持在线',
      patch: {
        petInteractive: true,
        petActivityLevel: 'lively',
        petEventFrequency: 'active',
        petMischiefEnabled: true,
        petRoutineEnabled: true
      }
    }
  ];

  const DRAWER_SIZE_PRESETS = [
    { id: 'compact', label: '紧凑', width: 320, height: 520 },
    { id: 'standard', label: '标准', width: 348, height: 580 },
    { id: 'wide', label: '宽大', width: 420, height: 680 }
  ] as const;

  const FONT_SIZE_PRESETS = [
    { value: 12, label: '小', sub: '12px' },
    { value: 13, label: '标准', sub: '13px' },
    { value: 15, label: '偏大', sub: '15px' },
    { value: 17, label: '大号', sub: '17px' }
  ] as const;

  const LIST_DENSITY_OPTIONS: readonly { id: ListDensity; label: string }[] = [
    { id: 'compact', label: '紧凑' },
    { id: 'comfortable', label: '标准' },
    { id: 'spacious', label: '舒展' }
  ];

  const COLLAPSED_WIDTH_OPTIONS: readonly { value: number; label: string }[] = [
    { value: 6, label: '极细 6px' },
    { value: 10, label: '易点 10px' }
  ];

  const REMINDER_DISMISS_OPTIONS: readonly { value: number; label: string }[] = [
    { value: 0, label: '手动关闭' },
    { value: 15, label: '15 秒' },
    { value: 30, label: '30 秒' }
  ];

  const REMINDER_PET_ADVANCE_OPTIONS: readonly { value: number; label: string }[] = [
    { value: 0, label: '关闭' },
    { value: 3, label: '3 分钟' },
    { value: 5, label: '5 分钟' },
    { value: 10, label: '10 分钟' }
  ];

  const DOCK_SIDE_OPTIONS: readonly { id: DockSide; label: string }[] = [
    { id: 'left', label: '左侧' },
    { id: 'right', label: '右侧' }
  ];

  const UPDATE_INTERVAL_OPTIONS = [
    { value: 10, label: '每 10 分钟' },
    { value: 30, label: '每 30 分钟' },
    { value: 60, label: '每 1 小时' },
    { value: 360, label: '每 6 小时' },
    { value: 1440, label: '每 24 小时' }
  ] as const;

  const UPDATE_MIRROR_OPTIONS: readonly { value: UpdateMirrorMode; label: string }[] = [
    { value: 'auto', label: '国内镜像加速（推荐）' },
    { value: 'direct', label: 'GitHub 官方直连' },
    { value: 'custom', label: '自定义镜像前缀' }
  ];

  let activeTab = $state<SettingsTab>('general');
  let lastInitialTab: SettingsTab | 'data' | null = null;

  let archiveHours = $state(24);
  let recordingField = $state<GlobalShortcutField | null>(null);
  let shortcutError = $state<string | null>(null);
  let savingShortcutField = $state<GlobalShortcutField | 'reset' | null>(null);
  let mirrorUrlInput = $state('');
  let mirrorUrlError = $state<string | null>(null);
  let savingMirrorUrl = $state(false);
  let busy = $state(false);
  let importFileInputEl = $state<HTMLInputElement | null>(null);
  let importingJson = $state(false);
  let pendingImportJson = $state<string | null>(null);
  let pendingImportFileName = $state('');
  let importPreview = $state<NoteBackupImportPreviewDto | null>(null);
  let importError = $state<string | null>(null);
  let appVersion = $state(
    typeof __APP_VERSION__ !== 'undefined' && __APP_VERSION__ ? __APP_VERSION__ : '0.1.0'
  );
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let updateProgress = $state<UpdateProgressEvent | null>(null);
  let exportingDiag = $state(false);
  let manualCheckedOnce = $state(false);

  const PET_FOCUS_OPTIONS: readonly { id: PetFocusMode; label: string }[] = [
    { id: 'normal', label: '正常' },
    { id: 'ghost', label: '半透明防误触' },
    { id: 'hidden', label: '专注隐身' },
    { id: 'muted', label: '静音' }
  ];

  const PET_STRIP_ALIGN_OPTIONS: readonly { id: PetStripAlign; label: string }[] = [
    { id: 'left', label: '左' },
    { id: 'center', label: '中' },
    { id: 'right', label: '右' }
  ];

  const PET_DBLCLICK_OPTIONS: readonly { id: PetDoubleClickAction; label: string }[] = [
    { id: 'ball', label: '抛毛线球' },
    { id: 'hub', label: '养成中心' },
    { id: 'pomodoro', label: '番茄专注' },
    { id: 'ghost', label: '防打扰穿透' }
  ];

  const PET_SEDENTARY_OPTIONS: readonly { minutes: number; label: string }[] = [
    { minutes: 0, label: '关闭' },
    { minutes: 60, label: '60 分钟' },
    { minutes: 90, label: '90 分钟' }
  ];

  let stripWidthInput = $state(60);
  let petOpacityInput = $state(DEFAULT_PET_OPACITY);
  let petGhostOpacityInput = $state(DEFAULT_PET_GHOST_OPACITY);
  let drawerWidthInput = $state(348);
  let drawerHeightInput = $state(580);
  let drawerOpacityInput = $state(100);
  let stickyOpacityInput = $state(100);
  let fontSizeInput = $state(13);

  function clampInt(val: number, min: number, max: number, fallback: number): number {
    if (!Number.isFinite(val)) return fallback;
    return Math.min(max, Math.max(min, Math.round(val)));
  }

  const currentDrawerWidth = $derived(clampInt(settings.drawerWidth ?? 348, 300, 640, 348));
  const currentDrawerHeight = $derived(clampInt(settings.drawerHeight ?? 580, 400, 920, 580));
  const drawerSizeLocked = $derived(Boolean(settings.drawerSizeLocked));
  const drawerAlwaysOnTop = $derived(settings.drawerAlwaysOnTop !== false);
  const drawerEdgeDockEnabled = $derived(settings.drawerEdgeDockEnabled !== false);
  const drawerCollapseOnBlur = $derived(settings.drawerCollapseOnBlur !== false);
  const drawerRestoreOpacityOnHover = $derived(settings.drawerRestoreOpacityOnHover !== false);
  const currentCollapsedWidth = $derived(settings.drawerCollapsedWidth === 10 ? 10 : 6);
  const currentListDensity = $derived<ListDensity>(
    settings.listDensity === 'compact' || settings.listDensity === 'spacious'
      ? settings.listDensity
      : 'comfortable'
  );
  const currentReminderDismissSeconds = $derived<number>(
    settings.reminderAutoDismissSeconds === 15 || settings.reminderAutoDismissSeconds === 30
      ? settings.reminderAutoDismissSeconds
      : 0
  );
  const currentReminderPetAdvanceMinutes = $derived<number>(
    settings.reminderPetAdvanceMinutes === 0 ||
      settings.reminderPetAdvanceMinutes === 3 ||
      settings.reminderPetAdvanceMinutes === 5 ||
      settings.reminderPetAdvanceMinutes === 10
      ? settings.reminderPetAdvanceMinutes
      : 5
  );

  const currentEdgeSensitivity = $derived<EdgeDockSensitivity>(
    settings.hoverExpandDelayMs <= 120
      ? 'fast'
      : settings.hoverExpandDelayMs >= 270
        ? 'slow'
        : 'standard'
  );

  const currentPetId = $derived<PetId>(normalizePetId(settings.petId));
  const currentPetMode = $derived<PetMode>(settings.petMode === 'desktop' ? 'desktop' : 'in-window');
  const currentPetSize = $derived<PetSize>(normalizePetSize(settings.petSize));
  const currentPetOpacity = $derived(normalizePetOpacity(settings.petOpacity, DEFAULT_PET_OPACITY));
  const currentPetGhostOpacity = $derived(
    normalizePetGhostOpacity(settings.petGhostOpacity, DEFAULT_PET_GHOST_OPACITY)
  );
  const currentPetFocusMode = $derived<PetFocusMode>(settings.petFocusMode ?? 'normal');
  const currentPetActivityLevel = $derived<PetActivityLevel>(settings.petActivityLevel ?? 'balanced');
  const currentPetZoneMode = $derived<PetDesktopZoneMode>(settings.petDesktopZoneMode ?? 'free');
  const currentPetRoamMode = $derived<PetRoamMode>(
    currentPetMode === 'in-window'
      ? 'in-window'
      : currentPetZoneMode === 'bottom-strip'
        ? 'bottom-strip'
        : 'free'
  );
  const currentPetRoamMeta = $derived(
    PET_ROAM_OPTIONS.find((opt) => opt.id === currentPetRoamMode) ?? PET_ROAM_OPTIONS[0]
  );
  const currentPetCompanionTier = $derived<PetCompanionTier>(
    !settings.petInteractive
      ? 'static'
      : currentPetActivityLevel === 'quiet'
        ? 'quiet'
        : currentPetActivityLevel === 'lively'
          ? 'lively'
          : 'balanced'
  );
  const currentPetCompanionMeta = $derived(
    PET_COMPANION_TIERS.find((t) => t.id === currentPetCompanionTier) ?? PET_COMPANION_TIERS[2]
  );
  const currentPetStripAlign = $derived<PetStripAlign>(settings.petStripAlign ?? 'center');
  const currentPetDblClick = $derived<PetDoubleClickAction>(settings.petDoubleClickAction ?? 'ball');
  const currentPetSedentaryMinutes = $derived<number>(
    settings.petSedentaryMinutes === 60 || settings.petSedentaryMinutes === 90
      ? settings.petSedentaryMinutes
      : 0
  );
  const rpgEnabled = $derived(settings.petRpgEnabled !== false);
  const systemMetricsEnabled = $derived(Boolean(settings.petSystemMetricsEnabled));
  const hookEnabled = $derived(Boolean(settings.petHookEnabled));
  const currentUpdateMirrorMode = $derived<UpdateMirrorMode>(
    settings.updateMirrorMode === 'direct' || settings.updateMirrorMode === 'custom'
      ? settings.updateMirrorMode
      : 'auto'
  );
  const currentClipboardCaptureMode = $derived<ClipboardCaptureMode>(
    settings.clipboardCaptureMode === 'sticky' ? 'sticky' : 'drawer'
  );
  const currentClipboardCaptureModeMeta = $derived(
    CLIPBOARD_CAPTURE_MODE_OPTIONS.find((opt) => opt.id === currentClipboardCaptureMode) ??
      CLIPBOARD_CAPTURE_MODE_OPTIONS[0]
  );

  function getShortcutValue(field: GlobalShortcutField): string {
    if (field === 'globalShortcut') {
      return (settings.globalShortcut ?? '').trim();
    }
    if (field === 'clickThroughShortcut') {
      return (settings.clickThroughShortcut ?? DEFAULT_GLOBAL_SHORTCUTS.clickThroughShortcut).trim();
    }
    return (
      settings.clipboardCaptureShortcut ?? DEFAULT_GLOBAL_SHORTCUTS.clipboardCaptureShortcut
    ).trim();
  }

  function normalizeShortcutCompareKey(raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed) return '';
    const tokens = trimmed
      .split('+')
      .map((part) => part.trim().toLowerCase())
      .filter((part) => part.length > 0);
    if (tokens.length === 0) return '';
    const key = tokens[tokens.length - 1];
    const mods = tokens
      .slice(0, -1)
      .map((m) => {
        if (m === 'commandorcontrol' || m === 'cmdorctrl' || m === 'command' || m === 'cmd') {
          return settings.resolvedPlatform === 'macos' ? 'meta' : 'ctrl';
        }
        if (m === 'control' || m === 'ctrl') return 'ctrl';
        if (m === 'option' || m === 'alt') return 'alt';
        if (m === 'shift') return 'shift';
        if (m === 'super' || m === 'meta' || m === 'win') return 'meta';
        return m;
      })
      .sort();
    return [...mods, key].join('+');
  }

  function mapEventCodeToAcceleratorKey(code: string): string | null {
    if (/^Key[A-Z]$/.test(code)) return code.slice(3);
    if (/^Digit[0-9]$/.test(code)) return code.slice(5);
    if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
    if (/^Numpad[0-9]$/.test(code)) return `Num${code.slice(6)}`;
    const codeMap: Record<string, string> = {
      Backquote: '`',
      Space: 'Space',
      Minus: '-',
      Equal: '=',
      BracketLeft: '[',
      BracketRight: ']',
      Backslash: '\\',
      Semicolon: ';',
      Quote: "'",
      Comma: ',',
      Period: '.',
      Slash: '/',
      ArrowUp: 'Up',
      ArrowDown: 'Down',
      ArrowLeft: 'Left',
      ArrowRight: 'Right',
      Home: 'Home',
      End: 'End',
      PageUp: 'PageUp',
      PageDown: 'PageDown',
      Insert: 'Insert',
      Tab: 'Tab',
      Enter: 'Enter'
    };
    return codeMap[code] ?? null;
  }

  function formatAcceleratorFromKeydown(event: KeyboardEvent): {
    accelerator: string | null;
    hint?: string;
  } {
    const bareModifierCodes = new Set([
      'ShiftLeft',
      'ShiftRight',
      'ControlLeft',
      'ControlRight',
      'AltLeft',
      'AltRight',
      'MetaLeft',
      'MetaRight',
      'CapsLock',
      'NumLock',
      'ScrollLock',
      'OSLeft',
      'OSRight'
    ]);
    if (bareModifierCodes.has(event.code)) {
      return { accelerator: null };
    }

    const keyName = mapEventCodeToAcceleratorKey(event.code);
    if (!keyName) {
      return { accelerator: null, hint: '暂不支持该按键，请尝试字母、数字、反引号或功能键' };
    }

    const isMac = settings.resolvedPlatform === 'macos';
    const modifiers: string[] = [];
    if (isMac) {
      if (event.metaKey) modifiers.push('CmdOrCtrl');
      if (event.ctrlKey) modifiers.push('Ctrl');
    } else {
      if (event.ctrlKey) modifiers.push('CmdOrCtrl');
      if (event.metaKey) modifiers.push('Super');
    }
    if (event.altKey) modifiers.push('Alt');
    if (event.shiftKey) modifiers.push('Shift');

    const isFunctionKey = /^F([1-9]|1[0-9]|2[0-4])$/.test(keyName);
    if (modifiers.length === 0 && !isFunctionKey) {
      return {
        accelerator: null,
        hint: '请至少搭配一个修饰键（Alt / Ctrl / Shift / Cmd）'
      };
    }

    return {
      accelerator: [...modifiers, keyName].join('+')
    };
  }

  function hasDuplicateShortcut(field: GlobalShortcutField, candidate: string): boolean {
    const normalizedCandidate = normalizeShortcutCompareKey(candidate);
    if (!normalizedCandidate) return false;
    const otherFields: GlobalShortcutField[] = (
      ['globalShortcut', 'clickThroughShortcut', 'clipboardCaptureShortcut'] as const
    ).filter((f) => f !== field);
    return otherFields.some(
      (other) => normalizeShortcutCompareKey(getShortcutValue(other)) === normalizedCandidate
    );
  }

  async function commitGlobalShortcut(field: GlobalShortcutField, nextValue: string): Promise<void> {
    const trimmed = nextValue.trim();
    const current = getShortcutValue(field);
    recordingField = null;

    if (trimmed && hasDuplicateShortcut(field, trimmed)) {
      const msg = '快捷键冲突：不能与已有全局快捷键重复';
      shortcutError = msg;
      onnotify(msg);
      return;
    }

    shortcutError = null;
    if (trimmed === current) return;

    savingShortcutField = field;
    try {
      const ok = await saveSettingsPatch({ [field]: trimmed });
      if (!ok) {
        shortcutError = '注册快捷键失败，请更换其他组合键';
        return;
      }
      const label = GLOBAL_SHORTCUT_ITEMS.find((i) => i.field === field)?.label ?? '快捷键';
      onnotify(trimmed ? `已更新「${label}」：${trimmed}` : `已关闭「${label}」快捷键`);
    } finally {
      savingShortcutField = null;
    }
  }

  function handleShortcutRecorderKeydown(field: GlobalShortcutField, event: KeyboardEvent): void {
    if (recordingField !== field) {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        shortcutError = null;
        recordingField = field;
      }
      return;
    }

    event.preventDefault();
    event.stopPropagation();

    const noModifiers = !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
    if (noModifiers && event.key === 'Escape') {
      recordingField = null;
      shortcutError = null;
      return;
    }
    if (noModifiers && (event.key === 'Backspace' || event.key === 'Delete')) {
      void commitGlobalShortcut(field, '');
      return;
    }

    const { accelerator, hint } = formatAcceleratorFromKeydown(event);
    if (!accelerator) {
      if (hint) shortcutError = hint;
      return;
    }
    void commitGlobalShortcut(field, accelerator);
  }

  async function handleResetAllGlobalShortcuts(): Promise<void> {
    if (savingShortcutField !== null) return;
    recordingField = null;
    shortcutError = null;
    const alreadyDefault =
      getShortcutValue('globalShortcut') === DEFAULT_GLOBAL_SHORTCUTS.globalShortcut &&
      getShortcutValue('clickThroughShortcut') === DEFAULT_GLOBAL_SHORTCUTS.clickThroughShortcut &&
      getShortcutValue('clipboardCaptureShortcut') ===
        DEFAULT_GLOBAL_SHORTCUTS.clipboardCaptureShortcut;
    if (alreadyDefault) {
      onnotify('全局快捷键已是默认配置');
      return;
    }
    savingShortcutField = 'reset';
    try {
      const ok = await saveSettingsPatch({ ...DEFAULT_GLOBAL_SHORTCUTS });
      if (ok) {
        onnotify('已恢复全部全局快捷键为默认配置');
      }
    } finally {
      savingShortcutField = null;
    }
  }

  async function handleSelectClipboardCaptureMode(mode: ClipboardCaptureMode): Promise<void> {
    if (mode === currentClipboardCaptureMode) return;
    await onupdatesettings({ clipboardCaptureMode: mode });
  }

  function normalizeInitialTab(tab: SettingsTab | 'data'): SettingsTab {
    return tab === 'data' ? 'about' : tab;
  }

  async function saveSettingsPatch(patch: Partial<AppSettingsDto>): Promise<boolean> {
    try {
      const result = await onupdatesettings(patch);
      return result !== false;
    } catch {
      return false;
    }
  }

  const customPacksStore = getCustomPetPacksState();
  const MAX_CUSTOM_PACK_FILES = 64;
  const MAX_CUSTOM_PACK_FILE_BYTES = 2 * 1024 * 1024;
  const MAX_CUSTOM_PACK_TOTAL_BYTES = 16 * 1024 * 1024;
  const MINIMAL_PACK_MANIFEST_EXAMPLE = `{
  "id": "my-pet",
  "name": "我的小猫",
  "states": { "idle": { "src": "idle.png" } }
}`;

  let customPackInputEl = $state<HTMLInputElement | null>(null);
  let importingCustomPack = $state(false);
  let deletingCustomPackId = $state<string | null>(null);
  let confirmDeletePackId = $state<string | null>(null);
  let showCustomPackGuide = $state(false);
  let customPackNotice = $state<{ tone: 'ok' | 'err'; text: string } | null>(null);

  $effect(() => {
    if (activeTab === 'pet') {
      void ensureCustomPetPacksLoaded().catch(() => {});
    }
  });

  function arrayBufferToBase64(buf: ArrayBuffer): string {
    const bytes = new Uint8Array(buf);
    const chunkSize = 0x8000;
    let binary = '';
    for (let i = 0; i < bytes.length; i += chunkSize) {
      const slice = bytes.subarray(i, Math.min(i + chunkSize, bytes.length));
      binary += String.fromCharCode(...slice);
    }
    return btoa(binary);
  }

  function isIgnoredPackSystemFile(relPath: string): boolean {
    const lower = relPath.toLowerCase();
    const base = lower.split('/').pop() ?? lower;
    return (
      base === '.ds_store' ||
      base === 'thumbs.db' ||
      base === 'desktop.ini' ||
      lower.startsWith('__macosx/') ||
      lower.includes('/__macosx/')
    );
  }

  function packStateBadgeText(pack: CustomPetPackDto): string {
    const count = Object.keys(pack.states ?? {}).length;
    if (!pack.animated && count <= 1) return '静态单帧';
    return `${count} 动作`;
  }

  function triggerCustomPackImport(): void {
    if (importingCustomPack) return;
    customPackNotice = null;
    if (customPackInputEl) {
      customPackInputEl.value = '';
      customPackInputEl.click();
    }
  }

  async function handleCustomPackFilesSelected(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement | null;
    const rawFiles = input?.files ? Array.from(input.files) : [];
    if (input) input.value = '';
    if (rawFiles.length === 0) return;

    customPackNotice = null;
    confirmDeletePackId = null;

    let packIdHint: string | null = null;
    const prepared: { file: File; relPath: string }[] = [];

    for (const file of rawFiles) {
      const rawRel = ((file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name)
        .replace(/\\/g, '/')
        .replace(/^\/+/, '');
      const parts = rawRel.split('/').filter(Boolean);
      let relPath = rawRel;
      if (parts.length >= 2) {
        if (!packIdHint) packIdHint = parts[0];
        relPath = parts.slice(1).join('/');
      }
      if (!relPath || isIgnoredPackSystemFile(relPath)) continue;
      prepared.push({ file, relPath });
    }

    if (prepared.length === 0) {
      customPackNotice = { tone: 'err', text: '所选文件夹中没有可导入的文件' };
      return;
    }
    if (prepared.length > MAX_CUSTOM_PACK_FILES) {
      customPackNotice = {
        tone: 'err',
        text: `文件数量超限（${prepared.length} > ${MAX_CUSTOM_PACK_FILES} 个）`
      };
      return;
    }
    if (!prepared.some((item) => item.relPath === 'manifest.json')) {
      customPackNotice = {
        tone: 'err',
        text: '图集包根目录缺少 manifest.json，请查看规范说明'
      };
      return;
    }

    let totalBytes = 0;
    for (const item of prepared) {
      if (item.file.size > MAX_CUSTOM_PACK_FILE_BYTES) {
        customPackNotice = {
          tone: 'err',
          text: `文件「${item.relPath}」超过 2 MB 单文件上限`
        };
        return;
      }
      totalBytes += item.file.size;
      if (totalBytes > MAX_CUSTOM_PACK_TOTAL_BYTES) {
        customPackNotice = {
          tone: 'err',
          text: '图集包总大小超过 16 MB 上限，请压缩图片后重试'
        };
        return;
      }
    }

    importingCustomPack = true;
    try {
      const encodedFiles: ImportPetPackFileInput[] = [];
      for (const item of prepared) {
        const buf = await item.file.arrayBuffer();
        encodedFiles.push({
          relPath: item.relPath,
          dataBase64: arrayBufferToBase64(buf)
        });
      }
      const imported = await importCustomPetPack({
        packIdHint,
        files: encodedFiles
      });
      await refreshCustomPetPacks().catch(() => {});
      await onupdatesettings({ petId: imported.petId });
      const msg = `已导入并启用「${imported.name}」`;
      customPackNotice = { tone: 'ok', text: msg };
      onnotify(msg);
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err || '导入图集包失败');
      customPackNotice = { tone: 'err', text: detail };
    } finally {
      importingCustomPack = false;
    }
  }

  async function handleOpenPetPacksDir(): Promise<void> {
    customPackNotice = null;
    try {
      const dir = await openPetPacksDir();
      onnotify(dir ? `已打开图集包目录：${dir}` : '已打开本地图集包目录');
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err || '打开目录失败');
      customPackNotice = { tone: 'err', text: detail };
    }
  }

  async function handleRefreshCustomPetPacks(): Promise<void> {
    customPackNotice = null;
    confirmDeletePackId = null;
    try {
      const list = await refreshCustomPetPacks();
      onnotify(`已刷新，共发现 ${list.packs.length} 个本地图集包`);
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err || '刷新失败');
      customPackNotice = { tone: 'err', text: detail };
    }
  }

  async function handleConfirmDeleteCustomPack(pack: CustomPetPackDto): Promise<void> {
    if (deletingCustomPackId) return;
    deletingCustomPackId = pack.id;
    customPackNotice = null;
    const wasCurrent = currentPetId === pack.petId;
    try {
      const result = await deleteCustomPetPack(pack.id);
      confirmDeletePackId = null;
      await refreshCustomPetPacks().catch(() => {});
      if (result.fallbackPetId) {
        await onupdatesettings({ petId: result.fallbackPetId });
      }
      const msg =
        wasCurrent || result.fallbackPetId
          ? `已删除「${pack.name}」，已自动回退到默认宠物`
          : `已删除「${pack.name}」`;
      customPackNotice = { tone: 'ok', text: msg };
      onnotify(msg);
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err || '删除图集包失败');
      customPackNotice = { tone: 'err', text: detail };
    } finally {
      deletingCustomPackId = null;
    }
  }

  async function handleSelectPet(petId: PetId): Promise<void> {
    if (petId === currentPetId) return;
    await onupdatesettings({ petId });
  }

  async function handleSelectPetRoamMode(mode: PetRoamMode): Promise<void> {
    if (mode === currentPetRoamMode) return;
    if (mode === 'in-window') {
      await onupdatesettings({ petMode: 'in-window' });
    } else if (mode === 'bottom-strip') {
      await onupdatesettings({ petMode: 'desktop', petDesktopZoneMode: 'bottom-strip' });
    } else {
      await onupdatesettings({ petMode: 'desktop', petDesktopZoneMode: 'free' });
    }
  }

  async function handleSelectCompanionTier(
    tier: (typeof PET_COMPANION_TIERS)[number]
  ): Promise<void> {
    const patch = tier.patch;
    const alreadyMatches = (Object.keys(patch) as (keyof AppSettingsDto)[]).every(
      (k) => settings[k] === patch[k]
    );
    if (alreadyMatches) return;
    await onupdatesettings(patch);
  }

  async function handleSelectEdgeSensitivity(
    opt: (typeof EDGE_SENSITIVITY_OPTIONS)[number]
  ): Promise<void> {
    if (
      currentEdgeSensitivity === opt.id &&
      settings.hoverExpandDelayMs === opt.hoverExpandDelayMs &&
      settings.leaveCollapseDelayMs === opt.leaveCollapseDelayMs
    ) {
      return;
    }
    await onupdatesettings({
      hoverExpandDelayMs: opt.hoverExpandDelayMs,
      leaveCollapseDelayMs: opt.leaveCollapseDelayMs
    });
  }

  let petOpacityPreviewRaf: number | null = null;
  let pendingPetOpacityPreview: { seq: number; payload: PetOpacityPreviewPayload } | null = null;
  let petOpacityPreviewSeq = 0;
  let petOpacityFieldSeq = 0;
  let petGhostOpacityFieldSeq = 0;
  let previewEmitChain: Promise<void> = Promise.resolve();

  function cancelPendingPetOpacityPreview(): void {
    if (petOpacityPreviewRaf !== null && typeof cancelAnimationFrame !== 'undefined') {
      cancelAnimationFrame(petOpacityPreviewRaf);
      petOpacityPreviewRaf = null;
    }
    pendingPetOpacityPreview = null;
  }

  function enqueuePetOpacityPreview(
    seq: number,
    payload: PetOpacityPreviewPayload,
    allowWhenStale = false
  ): Promise<void> {
    previewEmitChain = previewEmitChain
      .catch(() => {})
      .then(() => {
        if (!allowWhenStale && seq !== petOpacityPreviewSeq) return;
        return emitPetOpacityPreview(payload);
      })
      .catch(() => {});
    return previewEmitChain;
  }

  function schedulePetOpacityPreview(seq: number, payload: PetOpacityPreviewPayload): void {
    pendingPetOpacityPreview = { seq, payload };
    if (typeof requestAnimationFrame === 'undefined') {
      const toSend = pendingPetOpacityPreview;
      pendingPetOpacityPreview = null;
      if (toSend && toSend.seq === petOpacityPreviewSeq) {
        void enqueuePetOpacityPreview(toSend.seq, toSend.payload);
      }
      return;
    }
    if (petOpacityPreviewRaf !== null) return;
    petOpacityPreviewRaf = requestAnimationFrame(() => {
      petOpacityPreviewRaf = null;
      const toSend = pendingPetOpacityPreview;
      pendingPetOpacityPreview = null;
      if (toSend && toSend.seq === petOpacityPreviewSeq) {
        void enqueuePetOpacityPreview(toSend.seq, toSend.payload);
      }
    });
  }

  function clearAllPetOpacityPreview(): void {
    cancelPendingPetOpacityPreview();
    petOpacityFieldSeq += 1;
    petGhostOpacityFieldSeq += 1;
    const seq = ++petOpacityPreviewSeq;
    void enqueuePetOpacityPreview(seq, {});
  }

  function handlePetOpacityInput(raw: number): void {
    const val = clampInt(raw, MIN_PET_OPACITY, MAX_PET_OPACITY, DEFAULT_PET_OPACITY);
    petOpacityInput = val;
    petOpacityFieldSeq += 1;
    const seq = ++petOpacityPreviewSeq;
    schedulePetOpacityPreview(seq, { petOpacity: val });
  }

  async function handlePetOpacityCommit(raw: number): Promise<void> {
    const val = clampInt(raw, MIN_PET_OPACITY, MAX_PET_OPACITY, DEFAULT_PET_OPACITY);
    petOpacityInput = val;
    cancelPendingPetOpacityPreview();
    const fieldSeq = ++petOpacityFieldSeq;
    const seq = ++petOpacityPreviewSeq;
    if (val === currentPetOpacity) {
      void enqueuePetOpacityPreview(seq, {});
      return;
    }
    void enqueuePetOpacityPreview(seq, { petOpacity: val });
    try {
      await saveSettingsPatch({ petOpacity: val });
    } finally {
      if (fieldSeq === petOpacityFieldSeq) {
        const persisted = currentPetOpacity;
        petOpacityInput = persisted;
        if (seq === petOpacityPreviewSeq) {
          const clearSeq = ++petOpacityPreviewSeq;
          void enqueuePetOpacityPreview(clearSeq, {});
        } else if (persisted !== val) {
          void enqueuePetOpacityPreview(seq, { petOpacity: persisted }, true);
        }
      }
    }
  }

  function handlePetGhostOpacityInput(raw: number): void {
    const val = clampInt(raw, MIN_PET_OPACITY, MAX_PET_OPACITY, DEFAULT_PET_GHOST_OPACITY);
    petGhostOpacityInput = val;
    petGhostOpacityFieldSeq += 1;
    const seq = ++petOpacityPreviewSeq;
    schedulePetOpacityPreview(seq, { petGhostOpacity: val });
  }

  async function handlePetGhostOpacityCommit(raw: number): Promise<void> {
    const val = clampInt(raw, MIN_PET_OPACITY, MAX_PET_OPACITY, DEFAULT_PET_GHOST_OPACITY);
    petGhostOpacityInput = val;
    cancelPendingPetOpacityPreview();
    const fieldSeq = ++petGhostOpacityFieldSeq;
    const seq = ++petOpacityPreviewSeq;
    if (val === currentPetGhostOpacity) {
      void enqueuePetOpacityPreview(seq, {});
      return;
    }
    void enqueuePetOpacityPreview(seq, { petGhostOpacity: val });
    try {
      await saveSettingsPatch({ petGhostOpacity: val });
    } finally {
      if (fieldSeq === petGhostOpacityFieldSeq) {
        const persisted = currentPetGhostOpacity;
        petGhostOpacityInput = persisted;
        if (seq === petOpacityPreviewSeq) {
          const clearSeq = ++petOpacityPreviewSeq;
          void enqueuePetOpacityPreview(clearSeq, {});
        } else if (persisted !== val) {
          void enqueuePetOpacityPreview(seq, { petGhostOpacity: persisted }, true);
        }
      }
    }
  }

  async function handleSelectPetSize(petSize: PetSize): Promise<void> {
    if (petSize === currentPetSize) return;
    await onupdatesettings({ petSize });
  }

  async function handleOpenPetHub(): Promise<void> {
    try {
      await petOpenHub('status');
    } catch (err) {
      onnotify(err instanceof Error ? err.message : '打开宠物养成中心失败');
    }
  }

  async function handleOpenPetLinks(): Promise<void> {
    try {
      await petOpenHub('links');
    } catch (err) {
      onnotify(err instanceof Error ? err.message : '打开联动与存档面板失败');
    }
  }

  async function handleSelectFocusMode(mode: PetFocusMode): Promise<void> {
    if (mode === currentPetFocusMode) return;
    try {
      await petSetFocusMode(mode);
    } catch (err) {
      onnotify(err instanceof Error ? err.message : '切换防打扰状态失败');
    }
  }

  async function handleCommitStripWidth(val: number): Promise<void> {
    const clamped = Math.min(100, Math.max(30, Math.round(val)));
    stripWidthInput = clamped;
    const ok = await saveSettingsPatch({ petStripWidthPct: clamped });
    if (!ok) {
      stripWidthInput =
        typeof settings.petStripWidthPct === 'number' && Number.isFinite(settings.petStripWidthPct)
          ? Math.min(100, Math.max(30, Math.round(settings.petStripWidthPct)))
          : 60;
    }
  }

  async function handleSelectStripAlign(align: PetStripAlign): Promise<void> {
    if (align === currentPetStripAlign) return;
    await onupdatesettings({ petStripAlign: align });
  }

  async function handleSelectDoubleClick(action: PetDoubleClickAction): Promise<void> {
    if (action === currentPetDblClick) return;
    await onupdatesettings({ petDoubleClickAction: action });
  }

  async function handleSelectSedentaryMinutes(minutes: number): Promise<void> {
    if (minutes === currentPetSedentaryMinutes) return;
    await onupdatesettings({ petSedentaryMinutes: minutes });
  }

  async function handleReplayOnboarding(): Promise<void> {
    const ok = await saveSettingsPatch({ onboardingDone: false });
    if (ok) {
      onclose();
    }
  }

  async function handleSelectDockSide(side: DockSide): Promise<void> {
    if (!drawerEdgeDockEnabled || side === settings.dockSide) return;
    await onupdatesettings({ dockSide: side });
  }

  async function handleSelectReminderDismiss(seconds: number): Promise<void> {
    if (seconds === currentReminderDismissSeconds) return;
    await onupdatesettings({ reminderAutoDismissSeconds: seconds });
  }

  async function handleSelectReminderPetAdvance(minutes: number): Promise<void> {
    if (minutes === currentReminderPetAdvanceMinutes) return;
    await onupdatesettings({ reminderPetAdvanceMinutes: minutes });
  }

  async function handleApplySizePreset(width: number, height: number): Promise<void> {
    drawerWidthInput = width;
    drawerHeightInput = height;
    if (width === currentDrawerWidth && height === currentDrawerHeight) return;
    const ok = await saveSettingsPatch({ drawerWidth: width, drawerHeight: height });
    if (!ok) {
      drawerWidthInput = currentDrawerWidth;
      drawerHeightInput = currentDrawerHeight;
    }
  }

  async function handleResetDrawerSize(): Promise<void> {
    drawerWidthInput = 348;
    drawerHeightInput = 580;
    const ok = await saveSettingsPatch({ drawerWidth: 348, drawerHeight: 580 });
    if (!ok) {
      drawerWidthInput = currentDrawerWidth;
      drawerHeightInput = currentDrawerHeight;
    }
  }

  async function commitDrawerDimension(field: 'drawerWidth' | 'drawerHeight'): Promise<void> {
    if (field === 'drawerWidth') {
      const clamped = clampInt(Number(drawerWidthInput), 300, 640, currentDrawerWidth);
      drawerWidthInput = clamped;
      if (clamped !== currentDrawerWidth) {
        const ok = await saveSettingsPatch({ drawerWidth: clamped });
        if (!ok) {
          drawerWidthInput = currentDrawerWidth;
        }
      }
      return;
    }
    const clamped = clampInt(Number(drawerHeightInput), 400, 920, currentDrawerHeight);
    drawerHeightInput = clamped;
    if (clamped !== currentDrawerHeight) {
      const ok = await saveSettingsPatch({ drawerHeight: clamped });
      if (!ok) {
        drawerHeightInput = currentDrawerHeight;
      }
    }
  }

  function handleDrawerOpacityInput(raw: number): void {
    const val = clampInt(raw, 35, 100, 100);
    drawerOpacityInput = val;
    onpreviewappearance?.({ drawerOpacity: val });
  }

  async function handleDrawerOpacityCommit(raw: number): Promise<void> {
    const val = clampInt(raw, 35, 100, 100);
    drawerOpacityInput = val;
    onpreviewappearance?.({ drawerOpacity: val });
    const ok = await saveSettingsPatch({ drawerOpacity: val });
    if (!ok) {
      drawerOpacityInput = clampInt(settings.drawerOpacity ?? 100, 35, 100, 100);
    }
  }

  function handleStickyOpacityInput(raw: number): void {
    stickyOpacityInput = clampInt(raw, 40, 100, 100);
  }

  async function handleStickyOpacityCommit(raw: number): Promise<void> {
    const val = clampInt(raw, 40, 100, 100);
    stickyOpacityInput = val;
    const ok = await saveSettingsPatch({ defaultStickyOpacity: val });
    if (!ok) {
      stickyOpacityInput = clampInt(settings.defaultStickyOpacity ?? 100, 40, 100, 100);
    }
  }

  function handleFontSizeInput(raw: number): void {
    const val = clampInt(raw, 11, 20, 13);
    fontSizeInput = val;
    onpreviewappearance?.({ fontSizePx: val });
  }

  async function handleFontSizeCommit(raw: number): Promise<void> {
    const val = clampInt(raw, 11, 20, 13);
    fontSizeInput = val;
    onpreviewappearance?.({ fontSizePx: val });
    const ok = await saveSettingsPatch({ fontSizePx: val });
    if (!ok) {
      fontSizeInput = clampInt(settings.fontSizePx ?? 13, 11, 20, 13);
    }
  }

  async function handleSelectListDensity(density: ListDensity): Promise<void> {
    if (density === currentListDensity) return;
    onpreviewappearance?.({ listDensity: density });
    await onupdatesettings({ listDensity: density });
  }

  async function handleSelectCollapsedWidth(width: number): Promise<void> {
    if (width === currentCollapsedWidth) return;
    await onupdatesettings({ drawerCollapsedWidth: width });
  }

  let prevArchiveHours: number | undefined;
  let prevStripWidth: number | undefined;
  let prevPetOpacity: number | undefined;
  let prevPetGhostOpacity: number | undefined;
  let prevDrawerWidth: number | undefined;
  let prevDrawerHeight: number | undefined;
  let prevDrawerOpacity: number | undefined;
  let prevStickyOpacity: number | undefined;
  let prevFontSize: number | undefined;
  let prevMirrorUrl: string | undefined;

  $effect(() => {
    const nextArchiveHours = settings.autoArchiveDoneHours;
    if (nextArchiveHours !== prevArchiveHours) {
      prevArchiveHours = nextArchiveHours;
      archiveHours = nextArchiveHours;
    }

    const nextStripWidth =
      typeof settings.petStripWidthPct === 'number' && Number.isFinite(settings.petStripWidthPct)
        ? Math.min(100, Math.max(30, Math.round(settings.petStripWidthPct)))
        : 60;
    if (nextStripWidth !== prevStripWidth) {
      prevStripWidth = nextStripWidth;
      stripWidthInput = nextStripWidth;
    }

    const nextPetOpacity = normalizePetOpacity(settings.petOpacity, DEFAULT_PET_OPACITY);
    if (nextPetOpacity !== prevPetOpacity) {
      prevPetOpacity = nextPetOpacity;
      petOpacityInput = nextPetOpacity;
    }

    const nextPetGhostOpacity = normalizePetGhostOpacity(
      settings.petGhostOpacity,
      DEFAULT_PET_GHOST_OPACITY
    );
    if (nextPetGhostOpacity !== prevPetGhostOpacity) {
      prevPetGhostOpacity = nextPetGhostOpacity;
      petGhostOpacityInput = nextPetGhostOpacity;
    }

    const nextDrawerWidth = clampInt(settings.drawerWidth ?? 348, 300, 640, 348);
    if (nextDrawerWidth !== prevDrawerWidth) {
      prevDrawerWidth = nextDrawerWidth;
      drawerWidthInput = nextDrawerWidth;
    }

    const nextDrawerHeight = clampInt(settings.drawerHeight ?? 580, 400, 920, 580);
    if (nextDrawerHeight !== prevDrawerHeight) {
      prevDrawerHeight = nextDrawerHeight;
      drawerHeightInput = nextDrawerHeight;
    }

    const nextDrawerOpacity = clampInt(settings.drawerOpacity ?? 100, 35, 100, 100);
    if (nextDrawerOpacity !== prevDrawerOpacity) {
      prevDrawerOpacity = nextDrawerOpacity;
      drawerOpacityInput = nextDrawerOpacity;
    }

    const nextStickyOpacity = clampInt(settings.defaultStickyOpacity ?? 100, 40, 100, 100);
    if (nextStickyOpacity !== prevStickyOpacity) {
      prevStickyOpacity = nextStickyOpacity;
      stickyOpacityInput = nextStickyOpacity;
    }

    const nextFontSize = clampInt(settings.fontSizePx ?? 13, 11, 20, 13);
    if (nextFontSize !== prevFontSize) {
      prevFontSize = nextFontSize;
      fontSizeInput = nextFontSize;
    }

    const nextMirrorUrl = settings.updateMirrorUrl ?? '';
    if (nextMirrorUrl !== prevMirrorUrl) {
      prevMirrorUrl = nextMirrorUrl;
      mirrorUrlInput = nextMirrorUrl;
      mirrorUrlError = null;
    }
  });

  $effect(() => {
    const requested = initialTab;
    if (requested !== lastInitialTab) {
      lastInitialTab = requested;
      activeTab = normalizeInitialTab(requested);
    }
  });

  $effect(() => {
    let alive = true;
    let unlisten: UnlistenFn | null = null;
    void getAppVersion()
      .then((ver) => {
        if (alive && ver) appVersion = ver;
      })
      .catch(() => {});
    void onUpdateProgress((evt) => {
      if (alive) updateProgress = evt;
    })
      .then((fn) => {
        if (alive) {
          unlisten = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
      if (unlisten) unlisten();
      clearAllPetOpacityPreview();
    };
  });

  async function handleSelectUpdateMirrorMode(mode: UpdateMirrorMode): Promise<void> {
    if (mode === currentUpdateMirrorMode) return;
    mirrorUrlError = null;
    await onupdatesettings({ updateMirrorMode: mode });
  }

  async function commitMirrorUrl(): Promise<void> {
    if (savingMirrorUrl) return;
    const trimmed = mirrorUrlInput.trim();
    let normalized = '';
    if (trimmed) {
      if (trimmed.length > 256 || /\s/.test(trimmed)) {
        mirrorUrlError = '镜像地址格式无效（长度超限或包含空白字符）';
        return;
      }
      try {
        const parsed = new URL(trimmed);
        if (parsed.protocol !== 'https:') {
          mirrorUrlError = '出于安全考虑，自定义更新镜像仅支持 https:// 协议';
          return;
        }
        if (!parsed.hostname) {
          mirrorUrlError = '镜像地址缺少有效域名';
          return;
        }
        if (parsed.username || parsed.password) {
          mirrorUrlError = '镜像地址不能包含账号密码';
          return;
        }
        if (parsed.search || parsed.hash) {
          mirrorUrlError = '镜像前缀不需要包含查询参数或锚点';
          return;
        }
        normalized = `${parsed.href.replace(/\/+$/, '')}/`;
      } catch {
        mirrorUrlError = '请输入完整的 https:// 网址，例如 https://gh-proxy.com/';
        return;
      }
    }
    mirrorUrlError = null;
    if (normalized === (settings.updateMirrorUrl ?? '')) {
      mirrorUrlInput = normalized;
      return;
    }
    savingMirrorUrl = true;
    try {
      const res = await onupdatesettings({ updateMirrorUrl: normalized });
      if (res === false) {
        mirrorUrlInput = settings.updateMirrorUrl ?? '';
        mirrorUrlError = '保存镜像地址失败，已恢复原配置';
        return;
      }
      mirrorUrlInput = normalized;
      onnotify(normalized ? '已保存自定义更新镜像' : '已清空自定义镜像，将使用内置加速源');
    } catch (err) {
      mirrorUrlInput = settings.updateMirrorUrl ?? '';
      mirrorUrlError = err instanceof Error ? err.message : '保存镜像地址失败';
    } finally {
      savingMirrorUrl = false;
    }
  }

  async function handleCheckUpdate(): Promise<void> {
    if (checkingUpdate || installingUpdate) return;
    checkingUpdate = true;
    manualCheckedOnce = true;
    try {
      const res = await checkForUpdate();
      if (res.currentVersion) appVersion = res.currentVersion;
      onupdatechecked(res);
      if (res.available && res.version) {
        onnotify(`发现新版本 v${res.version}`);
      } else if (res.error) {
        onnotify(res.error);
      } else {
        onnotify(`当前已是最新版本 v${res.currentVersion || appVersion}`);
      }
    } catch (err) {
      onnotify(err instanceof Error ? err.message : '检查更新失败');
    } finally {
      checkingUpdate = false;
    }
  }

  async function handleInstallUpdate(): Promise<void> {
    if (installingUpdate) return;
    installingUpdate = true;
    updateProgress = { phase: 'downloading', downloaded: 0, total: null, percent: 0 };
    try {
      await installUpdate();
    } catch (err) {
      installingUpdate = false;
      updateProgress = null;
      onnotify(err instanceof Error ? err.message : '下载或安装更新失败');
    }
  }

  async function handleExportDiagnostics(): Promise<void> {
    if (exportingDiag) return;
    exportingDiag = true;
    try {
      const res = await exportDiagnostics();
      const crashHint = res.hasCrashLog ? '（含上次崩溃报告）' : '';
      onnotify(`已导出脱敏诊断日志（${res.entryCount} 条${crashHint}）`);
    } catch (err) {
      onnotify(err instanceof Error ? err.message : '导出诊断日志失败');
    } finally {
      exportingDiag = false;
    }
  }

  async function commitArchiveHours(value: number): Promise<void> {
    const clamped = Math.max(1, Math.min(720, Math.round(Number(value) || 1)));
    archiveHours = clamped;
    if (clamped !== settings.autoArchiveDoneHours) {
      const ok = await saveSettingsPatch({ autoArchiveDoneHours: clamped });
      if (!ok) {
        archiveHours = settings.autoArchiveDoneHours;
      }
    }
  }

  async function handleRunAutoArchive(): Promise<void> {
    busy = true;
    try {
      const count = await runAutoArchive();
      await onarchived();
      onnotify(count > 0 ? `已归档 ${count} 条已完成备忘` : '暂无超时可归档条目');
    } finally {
      busy = false;
    }
  }

  async function handleExport(format: ExportFormat, action: 'copy' | 'download'): Promise<void> {
    busy = true;
    try {
      if (action === 'download' && isTauriRuntime()) {
        const res = await exportNotesToFile(format);
        onnotify(`已导出到下载目录：${res.fileName}`);
        return;
      }

      const content = await exportNotes(format);
      if (action === 'copy') {
        const copied = await copyPlainText(content);
        if (copied) {
          onnotify(`已复制 ${format === 'markdown' ? 'Markdown' : 'JSON'} 到剪贴板`);
        } else {
          onnotify('复制到剪贴板失败，请改用下载导出');
        }
        return;
      }

      const ext = format === 'markdown' ? 'md' : 'json';
      const mime = format === 'markdown' ? 'text/markdown;charset=utf-8' : 'application/json;charset=utf-8';
      const blob = new Blob([content], { type: mime });
      const url = URL.createObjectURL(blob);
      const fileName = `zmemo-export-${new Date().toISOString().slice(0, 10)}.${ext}`;
      const a = document.createElement('a');
      a.href = url;
      a.download = fileName;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => {
        URL.revokeObjectURL(url);
      }, 1000);
      onnotify(`已导出 ${fileName}`);
    } catch (err) {
      onnotify(
        err instanceof Error
          ? err.message
          : action === 'copy'
            ? '复制导出内容失败'
            : '导出文件失败'
      );
    } finally {
      busy = false;
    }
  }

  function clearImportPreview(): void {
    pendingImportJson = null;
    pendingImportFileName = '';
    importPreview = null;
    importError = null;
  }

  async function handleImportFileSelected(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;

    importError = null;
    importPreview = null;
    pendingImportJson = null;
    pendingImportFileName = file.name;

    if (file.size > 20 * 1024 * 1024) {
      importError = '备份文件过大（上限 20 MB）';
      return;
    }

    importingJson = true;
    try {
      const text = await file.text();
      const preview = await previewNotesImport(text);
      pendingImportJson = text;
      importPreview = preview;
    } catch (err) {
      importError =
        err instanceof Error && err.message.trim()
          ? err.message.trim()
          : '无法解析该 JSON 备份文件';
    } finally {
      importingJson = false;
    }
  }

  async function handleConfirmImport(): Promise<void> {
    if (!pendingImportJson || importingJson) return;
    importingJson = true;
    importError = null;
    try {
      const res = await importNotesJson(pendingImportJson);
      clearImportPreview();
      await onarchived();
      const totalAdded = res.notesAdded + res.groupsAdded;
      const totalUpdated = res.notesUpdated + res.groupsUpdated;
      onnotify(
        `导入完成：新增 ${res.notesAdded} 条便签 / ${res.groupsAdded} 个分组，更新 ${totalUpdated} 项，跳过 ${res.notesSkipped} 条` +
          (totalAdded === 0 && totalUpdated === 0 ? '（数据已是最新）' : '')
      );
    } catch (err) {
      importError =
        err instanceof Error && err.message.trim() ? err.message.trim() : '导入 JSON 备份失败';
    } finally {
      importingJson = false;
    }
  }
</script>

<div class="popover-panel" role="dialog" aria-label="偏好设置">
  <div class="popover-head">
    <span class="popover-title">偏好设置</span>
    <button type="button" class="icon-close" onclick={onclose} aria-label="关闭">
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
        <path d={ICONS.close} />
      </svg>
    </button>
  </div>

  <!-- 5-Tab Segmented Switcher -->
  <div class="settings-tabs" role="tablist" aria-label="设置分类">
    {#each SETTINGS_TABS as tab (tab.id)}
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === tab.id}
        class="settings-tab-btn"
        class:is-active={activeTab === tab.id}
        onclick={() => {
          activeTab = tab.id;
          recordingField = null;
          shortcutError = null;
        }}
      >
        <span>{tab.label}</span>
        {#if tab.id === 'about' && updateResult?.available}
          <span class="tab-update-dot" aria-hidden="true"></span>
        {/if}
      </button>
    {/each}
  </div>

  <div class="settings-tab-body zm-scroll">
    {#if activeTab === 'general'}
      <!-- Launch & Icon -->
      <div class="setting-group">
        <div class="group-heading">启动与图标</div>

        <div class="privacy-box">
          <label class="toggle-row">
            <span>开机自动启动</span>
            <input
              type="checkbox"
              checked={settings.launchAtLogin}
              onchange={(e) =>
                void onupdatesettings({
                  launchAtLogin: (e.currentTarget as HTMLInputElement).checked
                })}
            />
          </label>
          <p class="privacy-note">
            开机自启时自动收起成贴边细条，不遮挡开机桌面（默认关闭）。
          </p>
        </div>

        <label class="toggle-row">
          <span>在程序坞 / 任务栏显示图标</span>
          <input
            type="checkbox"
            checked={settings.showInDockOrTaskbar}
            onchange={(e) =>
              void onupdatesettings({
                showInDockOrTaskbar: (e.currentTarget as HTMLInputElement).checked
              })}
          />
        </label>
      </div>

      <!-- Unified Edge Docking -->
      <div class="setting-group">
        <div class="group-heading">边缘贴边</div>

        <div class="pet-mode-box">
          <label class="toggle-row">
            <span>开启边缘磁吸</span>
            <input
              type="checkbox"
              checked={drawerEdgeDockEnabled}
              onchange={(e) =>
                void onupdatesettings({
                  drawerEdgeDockEnabled: (e.currentTarget as HTMLInputElement).checked
                })}
            />
          </label>

          {#if drawerEdgeDockEnabled}
            <div class="edge-sub-group">
              <div class="edge-sub-field">
                <div class="pet-mode-head">贴边方向</div>
                <div class="pet-grid-2" role="radiogroup" aria-label="贴边方向">
                  {#each DOCK_SIDE_OPTIONS as opt (opt.id)}
                    <button
                      type="button"
                      role="radio"
                      aria-checked={settings.dockSide === opt.id}
                      class="pet-mode-btn"
                      class:is-selected={settings.dockSide === opt.id}
                      onclick={() => void handleSelectDockSide(opt.id)}
                    >
                      {opt.label}
                    </button>
                  {/each}
                </div>
              </div>

              <label class="toggle-row">
                <span>贴边失焦自动收起</span>
                <input
                  type="checkbox"
                  checked={drawerCollapseOnBlur}
                  onchange={(e) =>
                    void onupdatesettings({
                      drawerCollapseOnBlur: (e.currentTarget as HTMLInputElement).checked
                    })}
                />
              </label>

              <div class="edge-sub-field">
                <div class="pet-mode-head">贴边细条宽度</div>
                <div class="pet-grid-2" role="radiogroup" aria-label="贴边细条宽度">
                  {#each COLLAPSED_WIDTH_OPTIONS as opt (opt.value)}
                    <button
                      type="button"
                      role="radio"
                      aria-checked={currentCollapsedWidth === opt.value}
                      class="pet-mode-btn"
                      class:is-selected={currentCollapsedWidth === opt.value}
                      onclick={() => void handleSelectCollapsedWidth(opt.value)}
                    >
                      {opt.label}
                    </button>
                  {/each}
                </div>
              </div>

              <div class="edge-sub-field">
                <div class="pet-mode-head">贴边灵敏度</div>
                <div class="pet-grid-3" role="radiogroup" aria-label="贴边灵敏度">
                  {#each EDGE_SENSITIVITY_OPTIONS as opt (opt.id)}
                    <button
                      type="button"
                      role="radio"
                      aria-checked={currentEdgeSensitivity === opt.id}
                      class="pet-mode-btn pet-compact-btn"
                      class:is-selected={currentEdgeSensitivity === opt.id}
                      onclick={() => void handleSelectEdgeSensitivity(opt)}
                    >
                      {opt.label}
                    </button>
                  {/each}
                </div>
              </div>
            </div>
          {:else}
            <p class="pet-mode-note">
              边缘磁吸已关闭，当前为自由浮窗模式；重新开启后自动吸附到原方向。
            </p>
          {/if}
        </div>
      </div>

      <!-- Reminder & Privacy -->
      <div class="setting-group">
        <div class="group-heading">提醒与隐私</div>

        <div class="pet-mode-box">
          <div class="pet-mode-head">提醒卡片自动收起</div>
          <div class="pet-grid-3" role="radiogroup" aria-label="提醒卡片自动收起">
            {#each REMINDER_DISMISS_OPTIONS as opt (opt.value)}
              <button
                type="button"
                role="radio"
                aria-checked={currentReminderDismissSeconds === opt.value}
                class="pet-mode-btn pet-compact-btn"
                class:is-selected={currentReminderDismissSeconds === opt.value}
                onclick={() => void handleSelectReminderDismiss(opt.value)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </div>

        <div class="pet-mode-box">
          <div class="pet-mode-head">宠物提前提醒</div>
          <div class="pet-grid-4" role="radiogroup" aria-label="宠物提前提醒">
            {#each REMINDER_PET_ADVANCE_OPTIONS as opt (opt.value)}
              <button
                type="button"
                role="radio"
                aria-checked={currentReminderPetAdvanceMinutes === opt.value}
                class="pet-mode-btn pet-compact-btn"
                class:is-selected={currentReminderPetAdvanceMinutes === opt.value}
                onclick={() => void handleSelectReminderPetAdvance(opt.value)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
          <p class="update-auto-hint">到点前先由宠物轻声冒泡预提醒，正点时再弹出提醒卡片。</p>
        </div>

        <label class="toggle-row">
          <span>打勾轻音效</span>
          <input
            type="checkbox"
            checked={settings.soundEnabled}
            onchange={(e) =>
              void onupdatesettings({ soundEnabled: (e.currentTarget as HTMLInputElement).checked })}
          />
        </label>

        <div class="privacy-box">
          <label class="toggle-row">
            <span>防录屏 / 共享屏幕隐藏</span>
            <input
              type="checkbox"
              checked={settings.contentProtected}
              onchange={(e) =>
                void onupdatesettings({
                  contentProtected: (e.currentTarget as HTMLInputElement).checked
                })}
            />
          </label>
          <p class="privacy-note">
            {#if settings.resolvedPlatform === 'windows'}
              诚实说明：Windows 下启用系统窗口防截屏保护（WDA_EXCLUDEFROMCAPTURE），开启后截图或共享屏幕时窗口将隐形，但部分低版本系统或驱动级录屏仍可能穿透，敏感内容建议收起抽屉。
            {:else}
              诚实说明：macOS 15+ 下部分基于 ScreenCaptureKit 的录屏或会议软件可能忽略系统的窗口防共享保护标记，敏感内容仍建议收起抽屉。
            {/if}
          </p>
        </div>
      </div>
    {:else if activeTab === 'shortcuts'}
      <!-- Global Shortcuts Recorder -->
      <div class="setting-group">
        <div class="group-heading-row">
          <span class="group-heading">全局快捷键</span>
          <button
            type="button"
            class="reset-link-btn"
            disabled={savingShortcutField !== null}
            onclick={() => void handleResetAllGlobalShortcuts()}
          >
            恢复默认
          </button>
        </div>

        <div class="pet-mode-box shortcut-card">
          {#each GLOBAL_SHORTCUT_ITEMS as item (item.field)}
            {@const currentVal = getShortcutValue(item.field)}
            {@const isRecording = recordingField === item.field}
            <div class="shortcut-recorder-row">
              <div class="shortcut-recorder-info">
                <span class="shortcut-recorder-label">{item.label}</span>
                <span class="shortcut-recorder-desc">{item.desc}</span>
              </div>
              <div class="shortcut-recorder-controls">
                <button
                  type="button"
                  class="shortcut-recorder-btn"
                  class:is-recording={isRecording}
                  class:is-empty={!isRecording && !currentVal}
                  disabled={savingShortcutField !== null}
                  aria-label={`${item.label}快捷键：${isRecording ? '正在录制，请按下组合键' : currentVal || '未设置'}，点击录制`}
                  title={isRecording
                    ? '按下组合键完成录制，Esc 取消，Backspace 清空'
                    : '点击录制新快捷键'}
                  onclick={(e) => {
                    shortcutError = null;
                    if (isRecording) {
                      recordingField = null;
                    } else {
                      recordingField = item.field;
                      (e.currentTarget as HTMLButtonElement).focus();
                    }
                  }}
                  onkeydown={(e) => handleShortcutRecorderKeydown(item.field, e)}
                  onblur={() => {
                    if (recordingField === item.field) {
                      recordingField = null;
                    }
                  }}
                >
                  {#if isRecording}
                    请按下组合键…
                  {:else if currentVal}
                    {currentVal}
                  {:else}
                    未设置
                  {/if}
                </button>
                {#if currentVal && !isRecording}
                  <button
                    type="button"
                    class="shortcut-clear-btn"
                    disabled={savingShortcutField !== null}
                    title={`清空「${item.label}」快捷键`}
                    onclick={() => void commitGlobalShortcut(item.field, '')}
                  >
                    清空
                  </button>
                {/if}
              </div>
            </div>
          {/each}

          {#if shortcutError}
            <p class="update-status is-error" role="alert">{shortcutError}</p>
          {:else}
            <p class="pet-mode-note">
              点击按键框后直接按下组合键即可录制；按 Esc 取消，按 Backspace 或点「清空」关闭该快捷键。
            </p>
          {/if}
        </div>
      </div>

      <!-- Clipboard Capture Behavior -->
      <div class="setting-group">
        <div class="group-heading">剪贴板速记行为</div>

        <div class="pet-mode-box">
          <div class="pet-grid-2" role="radiogroup" aria-label="剪贴板速记行为">
            {#each CLIPBOARD_CAPTURE_MODE_OPTIONS as opt (opt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentClipboardCaptureMode === opt.id}
                class="pet-mode-btn"
                class:is-selected={currentClipboardCaptureMode === opt.id}
                onclick={() => void handleSelectClipboardCaptureMode(opt.id)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
          <p class="pet-mode-note">{currentClipboardCaptureModeMeta.desc}。</p>
          <p class="privacy-note">
            仅在按下快捷键瞬间读取一次剪贴板，不做后台监听，支持纯文本与截图。
          </p>
        </div>
      </div>

      <!-- In-App Shortcuts Cheat Sheet -->
      <div class="setting-group">
        <div class="group-heading">应用内快捷键</div>

        <div class="pet-mode-box shortcut-cheatsheet">
          {#each IN_APP_SHORTCUT_ITEMS as row (row.desc)}
            <div class="cheatsheet-row">
              <span class="cheatsheet-desc">{row.desc}</span>
              <span class="cheatsheet-keys" aria-label={row.keys.join(' + ')}>
                {#each row.keys as k, idx (idx)}
                  {#if idx > 0}
                    <span class="cheatsheet-plus" aria-hidden="true">+</span>
                  {/if}
                  <kbd class="shortcut-kbd">{k}</kbd>
                {/each}
              </span>
            </div>
          {/each}
        </div>
      </div>
    {:else if activeTab === 'appearance'}
      <!-- Main Drawer Size & Always On Top -->
      <div class="setting-group">
        <div class="group-heading">主页面尺寸与置顶</div>

        <div class="pet-mode-box">
          <div class="appearance-box-head">
            <span class="pet-mode-head">主页面尺寸</span>
            <div class="size-head-actions">
              <label
                class="inline-lock-toggle"
                title="开启后锁定当前尺寸并隐藏拖拽缩放热区"
              >
                <input
                  type="checkbox"
                  checked={drawerSizeLocked}
                  onchange={(e) =>
                    void onupdatesettings({
                      drawerSizeLocked: (e.currentTarget as HTMLInputElement).checked
                    })}
                />
                <span>锁定大小</span>
              </label>
              <button
                type="button"
                class="reset-link-btn"
                onclick={() => void handleResetDrawerSize()}
              >
                恢复默认
              </button>
            </div>
          </div>

          <div class="size-preset-grid" role="group" aria-label="快捷尺寸预设">
            {#each DRAWER_SIZE_PRESETS as preset (preset.id)}
              <button
                type="button"
                class="preset-pill-btn"
                class:is-selected={currentDrawerWidth === preset.width &&
                  currentDrawerHeight === preset.height}
                onclick={() => void handleApplySizePreset(preset.width, preset.height)}
              >
                <span class="preset-pill-title">{preset.label}</span>
                <span class="preset-pill-sub">{preset.width}×{preset.height}</span>
              </button>
            {/each}
          </div>

          <div class="dim-editor-label">精确宽高 (px)</div>
          <div class="dim-inputs-row">
            <label class="dim-field">
              <span class="dim-field-tag">宽</span>
              <input
                type="number"
                class="dim-input"
                min="300"
                max="640"
                step="4"
                aria-label="主页面宽度 (300 到 640)"
                bind:value={drawerWidthInput}
                onblur={() => void commitDrawerDimension('drawerWidth')}
                onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    (e.currentTarget as HTMLInputElement).blur();
                  }
                }}
              />
            </label>
            <span class="dim-sep" aria-hidden="true">×</span>
            <label class="dim-field">
              <span class="dim-field-tag">高</span>
              <input
                type="number"
                class="dim-input"
                min="400"
                max="920"
                step="4"
                aria-label="主页面高度 (400 到 920)"
                bind:value={drawerHeightInput}
                onblur={() => void commitDrawerDimension('drawerHeight')}
                onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    (e.currentTarget as HTMLInputElement).blur();
                  }
                }}
              />
            </label>
          </div>
          <p class="pet-mode-note">宽 300–640 · 高 400–920，失焦或回车生效。</p>
        </div>

        <div class="privacy-box">
          <label class="toggle-row">
            <span>主页面始终置顶</span>
            <input
              type="checkbox"
              checked={drawerAlwaysOnTop}
              onchange={(e) =>
                void onupdatesettings({
                  drawerAlwaysOnTop: (e.currentTarget as HTMLInputElement).checked
                })}
            />
          </label>
          <p class="privacy-note">
            关闭后在自由浮窗时可被其他软件覆盖，贴边细条仍保持可触达。
          </p>
        </div>
      </div>

      <!-- Opacity Controls -->
      <div class="setting-group">
        <div class="group-heading">透明度</div>

        <div class="pet-mode-box">
          <div class="slider-control">
            <div class="pet-strip-head">
              <label for="zm-drawer-opacity">主页面不透明度</label>
              <output for="zm-drawer-opacity" class="slider-output">{drawerOpacityInput}%</output>
            </div>
            <input
              id="zm-drawer-opacity"
              type="range"
              class="pet-strip-range"
              min="35"
              max="100"
              step="1"
              value={drawerOpacityInput}
              oninput={(e) =>
                handleDrawerOpacityInput(Number((e.currentTarget as HTMLInputElement).value))}
              onchange={(e) =>
                void handleDrawerOpacityCommit(Number((e.currentTarget as HTMLInputElement).value))}
            />
          </div>

          <label class="toggle-row">
            <span>鼠标移入自动恢复不透明</span>
            <input
              type="checkbox"
              checked={drawerRestoreOpacityOnHover}
              onchange={(e) =>
                void onupdatesettings({
                  drawerRestoreOpacityOnHover: (e.currentTarget as HTMLInputElement).checked
                })}
            />
          </label>

          <div class="slider-control">
            <div class="pet-strip-head">
              <label for="zm-sticky-opacity">新便签默认不透明度</label>
              <output for="zm-sticky-opacity" class="slider-output">{stickyOpacityInput}%</output>
            </div>
            <input
              id="zm-sticky-opacity"
              type="range"
              class="pet-strip-range"
              min="40"
              max="100"
              step="1"
              value={stickyOpacityInput}
              oninput={(e) =>
                handleStickyOpacityInput(Number((e.currentTarget as HTMLInputElement).value))}
              onchange={(e) =>
                void handleStickyOpacityCommit(Number((e.currentTarget as HTMLInputElement).value))}
            />
          </div>
        </div>
      </div>

      <!-- Typography & Layout -->
      <div class="setting-group">
        <div class="group-heading">字体与排版</div>

        <div class="pet-mode-box">
          <div class="pet-strip-head">
            <label for="zm-font-size" class="pet-mode-head">全局字体大小</label>
            <output for="zm-font-size" class="slider-output">{fontSizeInput}px</output>
          </div>
          <div class="font-preset-grid" role="group" aria-label="字体大小快捷档位">
            {#each FONT_SIZE_PRESETS as opt (opt.value)}
              <button
                type="button"
                class="preset-pill-btn"
                class:is-selected={fontSizeInput === opt.value}
                onclick={() => void handleFontSizeCommit(opt.value)}
              >
                <span class="preset-pill-title">{opt.label}</span>
                <span class="preset-pill-sub">{opt.sub}</span>
              </button>
            {/each}
          </div>
          <input
            id="zm-font-size"
            type="range"
            class="pet-strip-range"
            min="11"
            max="20"
            step="1"
            value={fontSizeInput}
            oninput={(e) =>
              handleFontSizeInput(Number((e.currentTarget as HTMLInputElement).value))}
            onchange={(e) =>
              void handleFontSizeCommit(Number((e.currentTarget as HTMLInputElement).value))}
          />
        </div>

        <div class="pet-mode-box">
          <div class="pet-mode-head">列表紧凑度</div>
          <div class="pet-grid-3" role="radiogroup" aria-label="列表紧凑度">
            {#each LIST_DENSITY_OPTIONS as opt (opt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentListDensity === opt.id}
                class="pet-mode-btn pet-compact-btn"
                class:is-selected={currentListDensity === opt.id}
                onclick={() => void handleSelectListDensity(opt.id)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </div>
      </div>
    {:else if activeTab === 'pet'}
      <!-- Desktop Pet Companion -->
      <div class="setting-group">
        <!-- Top 1-Row Quick Bar -->
        <div class="pet-quick-bar">
          <button
            type="button"
            class="pet-quick-hub-btn"
            onclick={() => void handleOpenPetHub()}
          >
            <span>打开宠物养成中心</span>
            <span aria-hidden="true">↗</span>
          </button>
          <button
            type="button"
            class="pet-quick-agent-pill"
            title={hookEnabled ? '已开启' : '去配置'}
            onclick={() => void handleOpenPetLinks()}
          >
            <span class="pet-hook-quick-dot" class:is-on={hookEnabled} aria-hidden="true"></span>
            <span>Agent 联动</span>
          </button>
        </div>

        <!-- Block 1: Choose Pet -->
        <div class="group-heading">选择宠物</div>
        <div class="pet-option-grid" role="radiogroup" aria-label="选择宠物">
          {#each PET_OPTIONS as opt (opt.id)}
            <button
              type="button"
              role="radio"
              aria-checked={currentPetId === opt.id}
              class="pet-option-card"
              class:is-selected={currentPetId === opt.id}
              title={opt.title}
              onclick={() => void handleSelectPet(opt.id)}
            >
              <span class="pet-option-avatar" aria-hidden="true">
                {@html PET_AVATARS[opt.id]}
              </span>
              <span class="pet-option-label">{opt.label}</span>
            </button>
          {/each}
        </div>

        <!-- Block 1.5: Local Custom Pet Packs -->
        <div class="custom-pack-box">
          <div class="custom-pack-head">
            <span class="custom-pack-title">
              本地自定义图集包
              {#if customPacksStore.packs.length > 0}
                <span class="custom-pack-count">{customPacksStore.packs.length}</span>
              {/if}
            </span>
          </div>

          <div class="custom-pack-toolbar">
            <button
              type="button"
              class="custom-pack-tool-btn is-primary"
              disabled={importingCustomPack}
              onclick={triggerCustomPackImport}
            >
              {importingCustomPack ? '导入中…' : '导入图集包'}
            </button>
            <button
              type="button"
              class="custom-pack-tool-btn"
              onclick={() => void handleOpenPetPacksDir()}
            >
              打开目录
            </button>
            <button
              type="button"
              class="custom-pack-tool-btn"
              disabled={customPacksStore.loading}
              onclick={() => void handleRefreshCustomPetPacks()}
            >
              {customPacksStore.loading ? '扫描中…' : '刷新'}
            </button>
            <button
              type="button"
              class="custom-pack-tool-btn"
              class:is-active={showCustomPackGuide}
              aria-expanded={showCustomPackGuide}
              onclick={() => {
                showCustomPackGuide = !showCustomPackGuide;
              }}
            >
              规范说明
            </button>
          </div>

          <input
            bind:this={customPackInputEl}
            type="file"
            class="custom-pack-file-input"
            webkitdirectory
            multiple
            tabindex="-1"
            aria-hidden="true"
            onchange={(e) => void handleCustomPackFilesSelected(e)}
          />

          {#if showCustomPackGuide}
            <div class="custom-pack-guide">
              <p class="custom-pack-guide-desc">
                只需准备一个文件夹，放入 PNG/WebP 透明抠图和 5 行 <code>manifest.json</code> 即可导入（单文件 ≤ 2 MB，整包 ≤ 16 MB，≤ 64 文件）：
              </p>
              <pre class="custom-pack-code">{MINIMAL_PACK_MANIFEST_EXAMPLE}</pre>
              <p class="custom-pack-guide-foot">
                支持扩展 20+ 小满级动作（walk / sleep / groom / stretch 等），完整规范与抠图指南见仓库 <code>docs/CUSTOM_PET_PACKS.md</code>。
              </p>
            </div>
          {/if}

          {#if customPackNotice}
            <p class="custom-pack-notice" class:is-error={customPackNotice.tone === 'err'}>
              {customPackNotice.text}
            </p>
          {/if}

          {#if customPacksStore.packs.length > 0}
            <div class="custom-pack-list" role="radiogroup" aria-label="本地自定义图集包">
              {#each customPacksStore.packs as pack (pack.id)}
                <div
                  class="custom-pack-item"
                  class:is-selected={currentPetId === pack.petId}
                >
                  <button
                    type="button"
                    role="radio"
                    aria-checked={currentPetId === pack.petId}
                    class="custom-pack-select"
                    title={pack.description || `${pack.name} (${pack.id})`}
                    onclick={() => void handleSelectPet(pack.petId)}
                  >
                    <span class="custom-pack-thumb" aria-hidden="true">
                      {#if pack.previewUrl}
                        <img
                          src={pack.previewUrl}
                          width="28"
                          height="28"
                          alt=""
                          draggable="false"
                        />
                      {:else}
                        <span class="custom-pack-thumb-fallback">🐾</span>
                      {/if}
                    </span>
                    <span class="custom-pack-info">
                      <span class="custom-pack-name-row">
                        <span class="custom-pack-name">{pack.name}</span>
                        <span class="custom-pack-badge">{packStateBadgeText(pack)}</span>
                      </span>
                      <span class="custom-pack-meta">
                        {#if pack.author || pack.version}
                          {[pack.author, pack.version ? `v${pack.version}` : null]
                            .filter(Boolean)
                            .join(' · ')}
                        {:else}
                          {pack.id}
                        {/if}
                      </span>
                    </span>
                  </button>

                  {#if confirmDeletePackId === pack.id}
                    <div class="custom-pack-confirm">
                      <button
                        type="button"
                        class="custom-pack-del-confirm"
                        disabled={deletingCustomPackId === pack.id}
                        onclick={() => void handleConfirmDeleteCustomPack(pack)}
                      >
                        {deletingCustomPackId === pack.id ? '删中' : '确认'}
                      </button>
                      <button
                        type="button"
                        class="custom-pack-del-cancel"
                        disabled={deletingCustomPackId === pack.id}
                        onclick={() => {
                          confirmDeletePackId = null;
                        }}
                      >
                        取消
                      </button>
                    </div>
                  {:else}
                    <button
                      type="button"
                      class="custom-pack-del-btn"
                      title={`删除图集包「${pack.name}」`}
                      aria-label={`删除图集包 ${pack.name}`}
                      onclick={() => {
                        confirmDeletePackId = pack.id;
                      }}
                    >
                      删除
                    </button>
                  {/if}
                </div>
              {/each}
            </div>
          {:else if customPacksStore.loaded && !customPacksStore.loading}
            <p class="custom-pack-empty">
              暂无本地图集包，可点击「导入图集包」导入自家宠物照片或图集。
            </p>
          {/if}

          {#if customPacksStore.warnings.length > 0}
            <details class="custom-pack-warnings">
              <summary class="custom-pack-warnings-summary">
                扫描告警（{customPacksStore.warnings.length}）
              </summary>
              <ul class="custom-pack-warnings-list">
                {#each customPacksStore.warnings as warn, idx (`${idx}-${warn}`)}
                  <li>{warn}</li>
                {/each}
              </ul>
            </details>
          {/if}
        </div>

        <!-- Block 2: Roaming Mode (Merged 2-in-1) -->
        <div class="pet-mode-box">
          <div class="pet-mode-head">活动方式</div>
          <div class="pet-grid-3" role="radiogroup" aria-label="宠物活动方式">
            {#each PET_ROAM_OPTIONS as opt (opt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentPetRoamMode === opt.id}
                class="pet-mode-btn pet-compact-btn"
                class:is-selected={currentPetRoamMode === opt.id}
                onclick={() => void handleSelectPetRoamMode(opt.id)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
          <p class="pet-mode-note">{currentPetRoamMeta.desc}</p>

          {#if currentPetRoamMode === 'bottom-strip'}
            <div class="pet-strip-control">
              <div class="pet-strip-head">
                <span>活动带宽度</span>
                <span>{stripWidthInput}%</span>
              </div>
              <input
                type="range"
                class="pet-strip-range"
                min="30"
                max="100"
                step="5"
                value={stripWidthInput}
                oninput={(e) => {
                  stripWidthInput = Number((e.currentTarget as HTMLInputElement).value);
                }}
                onchange={(e) =>
                  void handleCommitStripWidth(Number((e.currentTarget as HTMLInputElement).value))}
              />
            </div>
            <div class="pet-strip-align-row">
              <span class="pet-strip-align-label">对齐位置</span>
              <div class="pet-grid-3 pet-align-seg" role="radiogroup" aria-label="活动带对齐位置">
                {#each PET_STRIP_ALIGN_OPTIONS as opt (opt.id)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={currentPetStripAlign === opt.id}
                    class="pet-mode-btn pet-compact-btn"
                    class:is-selected={currentPetStripAlign === opt.id}
                    onclick={() => void handleSelectStripAlign(opt.id)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>

        <!-- Block 3: Pet Size & Opacity -->
        <div class="pet-mode-box">
          <div class="pet-mode-head">宠物大小</div>
          <div class="pet-size-segment" role="radiogroup" aria-label="宠物大小">
            {#each PET_SIZE_OPTIONS as sizeOpt (sizeOpt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentPetSize === sizeOpt.id}
                class="pet-mode-btn pet-size-btn"
                class:is-selected={currentPetSize === sizeOpt.id}
                title={sizeOpt.title}
                onclick={() => void handleSelectPetSize(sizeOpt.id)}
              >
                {sizeOpt.label}
              </button>
            {/each}
          </div>

          <div class="slider-control">
            <div class="pet-strip-head">
              <label for="zm-pet-opacity">正常 / 静音不透明度</label>
              <output for="zm-pet-opacity" class="slider-output">{petOpacityInput}%</output>
            </div>
            <input
              id="zm-pet-opacity"
              type="range"
              class="pet-strip-range"
              min="10"
              max="100"
              step="1"
              value={petOpacityInput}
              oninput={(e) =>
                handlePetOpacityInput(Number((e.currentTarget as HTMLInputElement).value))}
              onchange={(e) =>
                void handlePetOpacityCommit(Number((e.currentTarget as HTMLInputElement).value))}
            />
          </div>

          <div class="slider-control">
            <div class="pet-strip-head">
              <label for="zm-pet-ghost-opacity">半透明防误触不透明度</label>
              <output for="zm-pet-ghost-opacity" class="slider-output">{petGhostOpacityInput}%</output>
            </div>
            <input
              id="zm-pet-ghost-opacity"
              type="range"
              class="pet-strip-range"
              min="10"
              max="100"
              step="1"
              value={petGhostOpacityInput}
              oninput={(e) =>
                handlePetGhostOpacityInput(Number((e.currentTarget as HTMLInputElement).value))}
              onchange={(e) =>
                void handlePetGhostOpacityCommit(Number((e.currentTarget as HTMLInputElement).value))}
            />
          </div>

          <p class="pet-mode-note">
            拖动实时预览、松手保存；专注隐身时完全不显示，右键菜单保持清晰。
          </p>
        </div>

        <!-- Block 4: Companion Activity Tier (Merged 5-in-1) -->
        <div class="pet-mode-box">
          <div class="pet-mode-head">陪伴活跃度</div>
          <div class="pet-grid-2" role="radiogroup" aria-label="陪伴活跃度">
            {#each PET_COMPANION_TIERS as tier (tier.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentPetCompanionTier === tier.id}
                class="pet-mode-btn pet-compact-btn"
                class:is-selected={currentPetCompanionTier === tier.id}
                title={tier.desc}
                onclick={() => void handleSelectCompanionTier(tier)}
              >
                {tier.label}
              </button>
            {/each}
          </div>
          <p class="pet-mode-note">{currentPetCompanionMeta.desc}</p>
        </div>

        <!-- Block 5: Focus / Do-Not-Disturb Mode -->
        <div class="pet-mode-box">
          <div class="pet-mode-head">防打扰状态</div>
          <div class="pet-grid-2" role="radiogroup" aria-label="防打扰状态">
            {#each PET_FOCUS_OPTIONS as opt (opt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentPetFocusMode === opt.id}
                class="pet-mode-btn"
                class:is-selected={currentPetFocusMode === opt.id}
                onclick={() => void handleSelectFocusMode(opt.id)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </div>

        <!-- Default-Closed Fine-Grained Options -->
        <details class="pet-more-box">
          <summary class="pet-more-summary">
            <span>更多细项（双击、养成与提醒）</span>
            <span class="pet-more-chevron" aria-hidden="true">›</span>
          </summary>

          <div class="pet-more-body">
            <div class="edge-sub-field">
              <div class="pet-mode-head">双击动作</div>
              <div class="pet-grid-2" role="radiogroup" aria-label="双击宠物动作">
                {#each PET_DBLCLICK_OPTIONS as opt (opt.id)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={currentPetDblClick === opt.id}
                    class="pet-mode-btn pet-compact-btn"
                    class:is-selected={currentPetDblClick === opt.id}
                    onclick={() => void handleSelectDoubleClick(opt.id)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
            </div>

            <div class="edge-sub-field">
              <div class="pet-mode-head">久坐温和提醒</div>
              <div class="pet-grid-3" role="radiogroup" aria-label="久坐温和提醒">
                {#each PET_SEDENTARY_OPTIONS as opt (opt.minutes)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={currentPetSedentaryMinutes === opt.minutes}
                    class="pet-mode-btn pet-compact-btn"
                    class:is-selected={currentPetSedentaryMinutes === opt.minutes}
                    onclick={() => void handleSelectSedentaryMinutes(opt.minutes)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
            </div>

            <label class="toggle-row toggle-row-stacked">
              <span class="toggle-stack">
                <span class="toggle-title">轻养成显示</span>
                <span class="toggle-sub">小鱼干、盲盒与番茄陪跑</span>
              </span>
              <input
                type="checkbox"
                checked={rpgEnabled}
                onchange={() =>
                  void onupdatesettings({
                    petRpgEnabled: !rpgEnabled
                  })}
              />
            </label>

            <label class="toggle-row toggle-row-stacked">
              <span class="toggle-stack">
                <span class="toggle-title">系统状态感知</span>
                <span class="toggle-sub">CPU &gt;75% 或电量 &lt;20% 温和提醒，全屏/休眠自动暂停</span>
              </span>
              <input
                type="checkbox"
                checked={systemMetricsEnabled}
                onchange={() =>
                  void onupdatesettings({
                    petSystemMetricsEnabled: !systemMetricsEnabled
                  })}
              />
            </label>
          </div>
        </details>
      </div>
    {:else}
      <!-- Auto Archive, Export & Storage -->
      <div class="setting-group">
        <div class="group-heading">自动归档与导出</div>

        <div class="setting-row">
          <span>已完成自动归档 (小时)</span>
          <div class="inline-pair">
            <input
              type="number"
              min="1"
              max="720"
              step="1"
              bind:value={archiveHours}
              onblur={() => void commitArchiveHours(archiveHours)}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  (e.currentTarget as HTMLInputElement).blur();
                }
              }}
            />
            <button
              type="button"
              class="mini-btn"
              disabled={busy}
              onclick={() => void handleRunAutoArchive()}
            >
              立即归档
            </button>
          </div>
        </div>

        <div class="export-grid">
          <button
            type="button"
            class="export-btn"
            disabled={busy}
            onclick={() => void handleExport('markdown', 'copy')}
          >
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.copy} />
            </svg>
            复制 MD
          </button>
          <button
            type="button"
            class="export-btn"
            disabled={busy}
            onclick={() => void handleExport('markdown', 'download')}
          >
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.download} />
            </svg>
            下载 MD
          </button>
          <button
            type="button"
            class="export-btn"
            disabled={busy}
            onclick={() => void handleExport('json', 'copy')}
          >
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.copy} />
            </svg>
            复制 JSON
          </button>
          <button
            type="button"
            class="export-btn"
            disabled={busy}
            onclick={() => void handleExport('json', 'download')}
          >
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.download} />
            </svg>
            下载 JSON
          </button>
        </div>

        <input
          bind:this={importFileInputEl}
          type="file"
          accept=".json,application/json"
          class="import-hidden-input"
          onchange={(e) => void handleImportFileSelected(e)}
        />
        <button
          type="button"
          class="guide-replay-btn import-trigger-btn"
          disabled={busy || importingJson}
          onclick={() => importFileInputEl?.click()}
        >
          <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d={ICONS.upload} />
          </svg>
          <span>{importingJson && !importPreview ? '正在校验备份…' : '导入 JSON 备份（智能合并）'}</span>
        </button>

        {#if importError}
          <p class="update-status is-error">{importError}</p>
        {/if}

        {#if importPreview}
          <div class="import-preview-card" role="region" aria-label="导入备份预览">
            <div class="import-preview-head">
              <strong>确认导入：{pendingImportFileName || 'JSON 备份'}</strong>
            </div>
            <div class="import-preview-stats">
              <span>分组：新增 <strong>{importPreview.groupsToAdd}</strong> · 更新 <strong>{importPreview.groupsToUpdate}</strong></span>
              <span>便签：新增 <strong>{importPreview.notesToAdd}</strong> · 更新 <strong>{importPreview.notesToUpdate}</strong> · 跳过 <strong>{importPreview.notesSkipped}</strong></span>
            </div>
            <p class="import-preview-hint">按记录 ID 幂等合并，冲突时保留较新的修改，不丢失现有未导出内容。</p>
            <div class="import-preview-actions">
              <button
                type="button"
                class="import-confirm-btn"
                disabled={importingJson}
                onclick={() => void handleConfirmImport()}
              >
                {importingJson ? '导入中…' : '确认合并导入'}
              </button>
              <button
                type="button"
                class="import-cancel-btn"
                disabled={importingJson}
                onclick={clearImportPreview}
              >
                取消
              </button>
            </div>
          </div>
        {/if}

        <button
          type="button"
          class="guide-replay-btn"
          onclick={() => void handleOpenPetLinks()}
        >
          🐾 宠物存档独立备份与还原 ↗
        </button>

        <div class="sync-status-line" title={syncStatus.deviceId}>
          <span class="sync-dot" aria-hidden="true"></span>
          <span>
            纯本地离线 · 设备 {shortDeviceId(syncStatus.deviceId)} · 待同步 {syncStatus.pendingCount} 条
          </span>
        </div>
      </div>

      <!-- About, Auto-Updates & Zero-SSD-Wear Diagnostics -->
      <div class="setting-group">
        <div class="group-heading-row">
          <span class="group-heading">版本与更新</span>
          <div class="version-pill-group">
            {#if onopenwhatsnew}
              <button
                type="button"
                class="version-whatsnew-btn"
                onclick={() => onopenwhatsnew?.()}
              >
                更新亮点
              </button>
            {/if}
            <span class="version-pill">v{updateResult?.currentVersion || appVersion}</span>
          </div>
        </div>

        <div class="about-card">
          <label class="toggle-row">
            <span>定时静默检查更新</span>
            <input
              type="checkbox"
              checked={settings.autoCheckUpdates}
              onchange={(e) =>
                void onupdatesettings({
                  autoCheckUpdates: (e.currentTarget as HTMLInputElement).checked
                })}
            />
          </label>

          {#if settings.autoCheckUpdates}
            <label class="update-interval-row">
              <span>检查频率</span>
              <select
                class="update-interval-select"
                value={String(settings.updateCheckIntervalMinutes || 10)}
                onchange={(e) => {
                  const minutes = Number((e.currentTarget as HTMLSelectElement).value);
                  if (Number.isFinite(minutes) && minutes >= 5) {
                    void onupdatesettings({ updateCheckIntervalMinutes: minutes });
                  }
                }}
              >
                {#each UPDATE_INTERVAL_OPTIONS as opt (opt.value)}
                  <option value={String(opt.value)}>{opt.label}</option>
                {/each}
              </select>
            </label>

            <label class="toggle-row">
              <span>发现新版本时自动更新</span>
              <input
                type="checkbox"
                checked={settings.autoInstallUpdates}
                onchange={(e) =>
                  void onupdatesettings({
                    autoInstallUpdates: (e.currentTarget as HTMLInputElement).checked
                  })}
              />
            </label>
            {#if settings.autoInstallUpdates}
              <p class="update-auto-hint">空闲时自动下载校验并重启应用，打字或编辑便签时不打断。</p>
            {:else}
              <p class="update-auto-hint">检测到新版本时会弹窗提醒，由你决定是否立即更新。</p>
            {/if}
          {/if}

          <label class="update-interval-row">
            <span>更新加速源</span>
            <select
              class="update-interval-select"
              value={currentUpdateMirrorMode}
              onchange={(e) => {
                const val = (e.currentTarget as HTMLSelectElement).value as UpdateMirrorMode;
                void handleSelectUpdateMirrorMode(val);
              }}
            >
              {#each UPDATE_MIRROR_OPTIONS as opt (opt.value)}
                <option value={opt.value}>{opt.label}</option>
              {/each}
            </select>
          </label>

          {#if currentUpdateMirrorMode === 'custom'}
            <div class="update-mirror-custom">
              <input
                type="url"
                class="update-mirror-input"
                placeholder="https://gh-proxy.com/"
                bind:value={mirrorUrlInput}
                oninput={() => {
                  mirrorUrlError = null;
                }}
                onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    void commitMirrorUrl();
                  }
                }}
                onblur={() => void commitMirrorUrl()}
              />
              <button
                type="button"
                class="update-mirror-save-btn"
                onclick={() => void commitMirrorUrl()}
              >
                保存
              </button>
            </div>
            {#if mirrorUrlError}
              <p class="update-status is-error">{mirrorUrlError}</p>
            {:else}
              <p class="update-auto-hint">
                仅支持 https:// 前缀；失败会自动回退内置镜像与 GitHub 直连，安装包均经公钥签名校验。
              </p>
            {/if}
          {:else if currentUpdateMirrorMode === 'auto'}
            <p class="update-auto-hint">
              默认优先走国内镜像加速，失败自动切换备用节点或 GitHub 直连，安装包均经公钥签名校验。
            </p>
          {:else}
            <p class="update-auto-hint">
              直接连接 GitHub Releases，不经过第三方加速节点（需网络可直连 GitHub）。
            </p>
          {/if}

          <div class="export-grid">
            <button
              type="button"
              class="export-btn"
              disabled={checkingUpdate || installingUpdate}
              onclick={() => void handleCheckUpdate()}
            >
              {checkingUpdate ? '检查中…' : '检查更新'}
            </button>
            <button
              type="button"
              class="export-btn"
              disabled={exportingDiag}
              onclick={() => void handleExportDiagnostics()}
            >
              {exportingDiag ? '导出中…' : '导出诊断日志'}
            </button>
          </div>

          {#if updateResult?.available && updateResult.version}
            <div class="update-banner">
              <div class="update-banner-head">
                <span class="update-banner-title">发现新版本 v{updateResult.version}</span>
                {#if updateResult.date || updateResult.source}
                  <span class="update-banner-date">
                    {updateResult.date ? updateResult.date.slice(0, 10) : ''}{updateResult.date && updateResult.source ? ' · ' : ''}{updateResult.source ? `经 ${updateResult.source}` : ''}
                  </span>
                {/if}
              </div>
              {#if updateResult.body}
                <div class="update-notes zm-scroll">
                  <ReleaseNotesView markdown={updateResult.body} compact />
                </div>
              {/if}
              {#if installingUpdate && updateProgress}
                <div class="update-progress-wrap">
                  <div class="update-progress-track">
                    <div
                      class="update-progress-fill"
                      style={`width:${updateProgress.percent ?? 15}%`}
                    ></div>
                  </div>
                  <span class="update-progress-label">
                    {#if updateProgress.phase === 'restarting'}
                      正在重启应用…
                    {:else if updateProgress.phase === 'installing'}
                      正在校验并安装…
                    {:else if updateProgress.percent !== null}
                      正在下载更新 {updateProgress.percent}%
                    {:else}
                      正在下载更新…
                    {/if}
                  </span>
                </div>
              {:else}
                <button
                  type="button"
                  class="update-install-btn"
                  onclick={() => void handleInstallUpdate()}
                >
                  立即更新并重启
                </button>
              {/if}
            </div>
          {:else if updateResult?.error}
            <p class="update-status is-error">{updateResult.error}</p>
          {:else if manualCheckedOnce && updateResult && !updateResult.available}
            <p class="update-status is-ok">
              当前已是最新版本 v{updateResult.currentVersion || appVersion}{updateResult.source ? `（经 ${updateResult.source}）` : ''}
            </p>
          {/if}

          <p class="privacy-note">
            诊断日志仅保存在内存环形缓冲区（平时零写盘、不损伤硬盘）；点击导出时才生成一份脱敏文本，绝不包含任何便签标题、正文或自定义贴纸。
          </p>

          <button
            type="button"
            class="guide-replay-btn"
            onclick={() => void handleReplayOnboarding()}
          >
            重新查看入门指引
          </button>
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  .popover-panel {
    position: absolute;
    top: 44px;
    left: 10px;
    right: 10px;
    bottom: 10px;
    z-index: 30;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(24px);
    backdrop-filter: blur(24px);
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    box-shadow: var(--shadow-popover);
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .popover-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
  }

  .settings-tabs {
    display: flex;
    align-items: stretch;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .settings-tab-btn {
    position: relative;
    flex: 1 0 auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 3px;
    min-width: 0;
    padding: 5px 5px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-family: inherit;
    font-size: 10.5px;
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease, box-shadow 140ms ease;
  }

  .settings-tab-btn:hover {
    color: var(--text-primary);
  }

  .settings-tab-btn.is-active {
    background: var(--bg-card);
    color: var(--text-primary);
    font-weight: 600;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
  }

  .tab-update-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    flex-shrink: 0;
  }

  .settings-tab-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-right: 2px;
  }

  .popover-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .icon-close {
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .icon-close:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .sync-status-line {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-radius: 8px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    font-size: 10.5px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .sync-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #34c759;
    box-shadow: 0 0 0 2px rgba(52, 199, 89, 0.22);
    flex-shrink: 0;
  }

  .setting-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .group-heading {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--text-primary);
  }

  .setting-row input[type='number'] {
    width: 82px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
    padding: 4px 7px;
    text-align: right;
    outline: none;
  }

  .shortcut-card {
    gap: 8px;
  }

  .shortcut-recorder-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-bottom: 7px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .shortcut-recorder-row:last-of-type {
    padding-bottom: 2px;
    border-bottom: 0;
  }

  .shortcut-recorder-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .shortcut-recorder-label {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-primary);
    line-height: 1.3;
  }

  .shortcut-recorder-desc {
    font-size: 10px;
    line-height: 1.35;
    color: var(--text-muted);
  }

  .shortcut-recorder-controls {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .shortcut-recorder-btn {
    min-width: 96px;
    max-width: 126px;
    padding: 4px 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
    color: var(--text-primary);
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 10.5px;
    font-weight: 600;
    line-height: 1.3;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
    outline: none;
    transition: border-color 140ms ease, background-color 140ms ease, color 140ms ease;
  }

  .shortcut-recorder-btn:hover {
    border-color: var(--accent);
  }

  .shortcut-recorder-btn.is-empty {
    font-family: inherit;
    font-weight: 400;
    color: var(--text-muted);
  }

  .shortcut-recorder-btn.is-recording {
    font-family: inherit;
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    box-shadow: 0 0 0 2px var(--accent-soft);
  }

  .shortcut-clear-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    font-family: inherit;
    font-size: 10px;
    padding: 3.5px 6px;
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 140ms ease, color 140ms ease;
  }

  .shortcut-clear-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .shortcut-cheatsheet {
    gap: 6px;
  }

  .cheatsheet-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    line-height: 1.35;
  }

  .cheatsheet-desc {
    color: var(--text-secondary);
    min-width: 0;
    flex: 1;
  }

  .cheatsheet-keys {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  .cheatsheet-plus {
    font-size: 10px;
    color: var(--text-muted);
  }

  .shortcut-kbd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 20px;
    padding: 1.5px 5px;
    border-radius: 5px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-primary);
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 10px;
    font-weight: 600;
    line-height: 1.3;
    white-space: nowrap;
  }

  .inline-pair {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .inline-pair input[type='number'] {
    width: 56px;
  }

  .mini-btn {
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    border-radius: 6px;
    font-size: 11px;
    padding: 4px 8px;
    cursor: pointer;
  }

  .mini-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .toggle-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12px;
    color: var(--text-primary);
    cursor: pointer;
  }

  .toggle-row input[type='checkbox'] {
    width: 15px;
    height: 15px;
    accent-color: var(--accent);
    cursor: pointer;
    flex-shrink: 0;
  }

  .toggle-row-stacked {
    align-items: flex-start;
  }

  .toggle-row-stacked input[type='checkbox'] {
    margin-top: 2px;
  }

  .toggle-stack {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .toggle-title {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-primary);
    line-height: 1.3;
  }

  .toggle-sub {
    font-size: 10px;
    line-height: 1.4;
    color: var(--text-muted);
  }

  .edge-sub-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--border-subtle);
  }

  .edge-sub-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .privacy-box {
    padding: 8px 9px;
    border-radius: 8px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .privacy-note {
    margin: 0;
    font-size: 10.5px;
    line-height: 1.45;
    color: var(--text-muted);
  }

  .export-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .export-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 6px 8px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 11.5px;
    cursor: pointer;
  }

  .export-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .pet-quick-bar {
    display: flex;
    align-items: stretch;
    gap: 6px;
  }

  .pet-quick-hub-btn {
    flex: 1;
    min-width: 0;
    padding: 7px 10px;
    border-radius: 9px;
    border: 1px solid var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 11.5px;
    font-weight: 700;
    cursor: pointer;
    white-space: nowrap;
    transition: opacity 140ms ease;
  }

  .pet-quick-hub-btn:hover {
    opacity: 0.9;
  }

  .pet-quick-agent-pill {
    flex-shrink: 0;
    padding: 7px 10px;
    border-radius: 9px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 140ms ease, color 140ms ease;
  }

  .pet-quick-agent-pill:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .pet-hook-quick-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--text-muted);
    flex-shrink: 0;
  }

  .pet-hook-quick-dot.is-on {
    background: #22c55e;
  }

  .pet-more-box {
    border-radius: 8px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
  }

  .pet-more-summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 9px;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-secondary);
    cursor: pointer;
    list-style: none;
    user-select: none;
    -webkit-user-select: none;
  }

  .pet-more-summary::-webkit-details-marker {
    display: none;
  }

  .pet-more-summary:hover {
    color: var(--text-primary);
  }

  .pet-more-chevron {
    font-size: 14px;
    line-height: 1;
    color: var(--text-muted);
    transition: transform 140ms ease;
  }

  .pet-more-box[open] .pet-more-chevron {
    transform: rotate(90deg);
  }

  .pet-more-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 9px 9px;
    border-top: 1px solid var(--border-subtle);
  }

  .pet-grid-2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px;
    padding: 3px;
    border-radius: 8px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
  }

  .pet-grid-3 {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 3px;
    padding: 3px;
    border-radius: 8px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
  }

  .pet-grid-4 {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 3px;
    padding: 3px;
    border-radius: 8px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
  }

  .pet-compact-btn {
    padding: 4px 4px;
    font-size: 10.5px;
  }

  .pet-strip-control {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 2px;
  }

  .pet-strip-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .pet-strip-range {
    width: 100%;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .pet-strip-align-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .pet-strip-align-label {
    font-size: 11px;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .pet-align-seg {
    flex: 1;
    max-width: 168px;
  }

  .pet-option-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }

  .pet-option-card {
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
    background: var(--bg-card);
    color: var(--text-secondary);
    padding: 6px 2px 5px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    cursor: pointer;
    transition: border-color 140ms ease, background-color 140ms ease, color 140ms ease;
  }

  .pet-option-card:hover {
    border-color: var(--border-outer);
    color: var(--text-primary);
  }

  .pet-option-card.is-selected {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .pet-option-avatar {
    width: 24px;
    height: 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .pet-option-label {
    font-size: 10px;
    line-height: 1.2;
    white-space: nowrap;
  }

  .custom-pack-box {
    padding: 8px 9px;
    border-radius: 8px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .custom-pack-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .custom-pack-title {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .custom-pack-count {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 16px;
    height: 16px;
    padding: 0 5px;
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 10px;
    font-weight: 600;
  }

  .custom-pack-toolbar {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 4px;
  }

  .custom-pack-tool-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-family: inherit;
    font-size: 10px;
    font-weight: 500;
    padding: 4px 3px;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: border-color 140ms ease, background-color 140ms ease, color 140ms ease;
  }

  .custom-pack-tool-btn:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--accent);
  }

  .custom-pack-tool-btn.is-primary {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .custom-pack-tool-btn.is-active {
    border-color: var(--accent);
    color: var(--accent);
    background: var(--bg-popover);
  }

  .custom-pack-tool-btn:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .custom-pack-file-input {
    display: none;
  }

  .custom-pack-guide {
    padding: 7px 8px;
    border-radius: 7px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .custom-pack-guide-desc,
  .custom-pack-guide-foot {
    margin: 0;
    font-size: 10px;
    line-height: 1.45;
    color: var(--text-secondary);
  }

  .custom-pack-guide code {
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 9.5px;
    padding: 0 3px;
    border-radius: 4px;
    background: var(--bg-popover);
    color: var(--text-primary);
  }

  .custom-pack-code {
    margin: 0;
    padding: 6px 7px;
    border-radius: 6px;
    background: var(--bg-popover);
    border: 1px solid var(--border-subtle);
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 9.5px;
    line-height: 1.4;
    color: var(--text-primary);
    overflow-x: auto;
    white-space: pre;
  }

  .custom-pack-notice {
    margin: 0;
    font-size: 10.5px;
    line-height: 1.4;
    color: var(--accent);
  }

  .custom-pack-notice.is-error {
    color: #ef4444;
  }

  .custom-pack-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .custom-pack-item {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 5px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .custom-pack-item.is-selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .custom-pack-select {
    flex: 1;
    min-width: 0;
    border: 0;
    padding: 0;
    background: transparent;
    color: inherit;
    font-family: inherit;
    display: flex;
    align-items: center;
    gap: 7px;
    text-align: left;
    cursor: pointer;
  }

  .custom-pack-thumb {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    background: var(--bg-popover);
    border: 1px solid var(--border-subtle);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    overflow: hidden;
  }

  .custom-pack-thumb img {
    width: 28px;
    height: 28px;
    object-fit: contain;
    display: block;
  }

  .custom-pack-thumb-fallback {
    font-size: 13px;
    line-height: 1;
  }

  .custom-pack-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .custom-pack-name-row {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  .custom-pack-name {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .custom-pack-item.is-selected .custom-pack-name {
    color: var(--accent);
  }

  .custom-pack-badge {
    flex-shrink: 0;
    font-size: 9.5px;
    line-height: 1.2;
    padding: 1px 5px;
    border-radius: 999px;
    background: var(--bg-popover);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .custom-pack-meta {
    font-size: 9.5px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .custom-pack-del-btn,
  .custom-pack-del-confirm,
  .custom-pack-del-cancel {
    flex-shrink: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    background: var(--bg-popover);
    color: var(--text-muted);
    font-family: inherit;
    font-size: 9.5px;
    padding: 2px 6px;
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 140ms ease, color 140ms ease, background-color 140ms ease;
  }

  .custom-pack-del-btn:hover {
    border-color: #ef4444;
    color: #ef4444;
  }

  .custom-pack-confirm {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  .custom-pack-del-confirm {
    border-color: #ef4444;
    background: rgba(239, 68, 68, 0.12);
    color: #ef4444;
    font-weight: 600;
  }

  .custom-pack-del-cancel:hover {
    color: var(--text-primary);
  }

  .custom-pack-empty {
    margin: 0;
    font-size: 10.5px;
    line-height: 1.4;
    color: var(--text-muted);
  }

  .custom-pack-warnings {
    border-radius: 6px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    padding: 4px 7px;
  }

  .custom-pack-warnings-summary {
    font-size: 10px;
    color: #d97706;
    cursor: pointer;
    user-select: none;
    -webkit-user-select: none;
  }

  .custom-pack-warnings-list {
    margin: 4px 0 2px;
    padding-left: 14px;
    font-size: 9.5px;
    line-height: 1.45;
    color: var(--text-secondary);
  }

  .pet-mode-box {
    padding: 8px 9px;
    border-radius: 8px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pet-mode-head {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .pet-size-segment {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 3px;
    padding: 3px;
    border-radius: 8px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
  }

  .pet-size-btn {
    padding: 4px 2px;
    font-size: 10.5px;
  }

  .pet-mode-btn {
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.3;
    padding: 5px 8px;
    cursor: pointer;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .pet-mode-btn:hover {
    color: var(--text-primary);
  }

  .pet-mode-btn.is-selected {
    background: var(--bg-popover);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 600;
  }

  .appearance-box-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .size-head-actions {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .inline-lock-toggle {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 10.5px;
    color: var(--text-secondary);
    cursor: pointer;
    user-select: none;
    -webkit-user-select: none;
  }

  .inline-lock-toggle input[type='checkbox'] {
    width: 13px;
    height: 13px;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .reset-link-btn {
    border: 0;
    padding: 1px 4px;
    border-radius: 5px;
    background: transparent;
    color: var(--accent);
    font-family: inherit;
    font-size: 10.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 140ms ease, opacity 140ms ease;
  }

  .reset-link-btn:hover {
    background: var(--accent-soft);
  }

  .size-preset-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 4px;
    padding: 3px;
    border-radius: 8px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
  }

  .font-preset-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 3px;
    padding: 3px;
    border-radius: 8px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
  }

  .preset-pill-btn {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    min-width: 0;
    padding: 4px 3px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-family: inherit;
    cursor: pointer;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .preset-pill-btn:hover {
    color: var(--text-primary);
  }

  .preset-pill-btn.is-selected {
    background: var(--bg-popover);
    border-color: var(--accent);
    color: var(--accent);
  }

  .preset-pill-title {
    font-size: 11px;
    font-weight: 600;
    line-height: 1.25;
    white-space: nowrap;
  }

  .preset-pill-sub {
    font-size: 9.5px;
    line-height: 1.2;
    opacity: 0.78;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .dim-editor-label {
    font-size: 11px;
    color: var(--text-secondary);
    padding-top: 2px;
  }

  .dim-inputs-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .dim-field {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 3px 7px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-input);
  }

  .dim-field:focus-within {
    border-color: var(--accent);
  }

  .dim-field-tag {
    font-size: 10.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .dim-input {
    width: 100%;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-family: inherit;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    text-align: right;
    outline: none;
    padding: 0;
  }

  .dim-sep {
    font-size: 11.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .slider-control {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .slider-output {
    font-weight: 600;
    color: var(--text-primary);
    font-variant-numeric: tabular-nums;
  }

  .pet-mode-note {
    margin: 0;
    font-size: 10.5px;
    line-height: 1.45;
    color: var(--text-muted);
  }

  .guide-replay-btn {
    width: 100%;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 11.5px;
    padding: 6px 10px;
    cursor: pointer;
    text-align: center;
    transition: border-color 140ms ease, color 140ms ease;
  }

  .guide-replay-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .group-heading-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .version-pill-group {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .version-whatsnew-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    background: var(--bg-card);
    color: var(--accent);
    font-size: 10.5px;
    font-weight: 600;
    padding: 1px 8px;
    cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease;
  }

  .version-whatsnew-btn:hover {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .version-pill {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    padding: 1px 7px;
  }

  .about-card {
    padding: 9px 10px;
    border-radius: 9px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .update-interval-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .update-interval-select {
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-family: inherit;
    font-size: 11.5px;
    padding: 3px 8px;
    cursor: pointer;
    outline: none;
  }

  .update-interval-select:focus {
    border-color: var(--accent);
  }

  .update-auto-hint {
    margin: -3px 0 0;
    font-size: 10.5px;
    line-height: 1.4;
    color: var(--text-muted);
  }

  .update-mirror-custom {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .update-mirror-input {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-family: inherit;
    font-size: 11.5px;
    padding: 4px 8px;
    outline: none;
  }

  .update-mirror-input:focus {
    border-color: var(--accent);
  }

  .update-mirror-save-btn {
    flex-shrink: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-chip);
    color: var(--text-primary);
    font-size: 11px;
    font-weight: 500;
    padding: 4px 9px;
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease;
  }

  .update-mirror-save-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .update-banner {
    padding: 8px 9px;
    border-radius: 8px;
    background: var(--accent-soft);
    border: 1px solid var(--accent);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .update-banner-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .update-banner-title {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--accent);
  }

  .update-banner-date {
    font-size: 10px;
    color: var(--text-muted);
  }

  .update-notes {
    max-height: 150px;
    overflow-y: auto;
    padding-right: 2px;
  }

  .update-install-btn {
    width: 100%;
    border: 0;
    border-radius: 7px;
    background: var(--accent);
    color: #ffffff;
    font-size: 11.5px;
    font-weight: 600;
    padding: 6px 10px;
    cursor: pointer;
    transition: opacity 140ms ease;
  }

  .update-install-btn:hover {
    opacity: 0.92;
  }

  .update-progress-wrap {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .update-progress-track {
    width: 100%;
    height: 6px;
    border-radius: 999px;
    background: var(--bg-chip);
    overflow: hidden;
  }

  .update-progress-fill {
    height: 100%;
    border-radius: 999px;
    background: var(--accent);
    transition: width 160ms ease;
  }

  .update-progress-label {
    font-size: 10.5px;
    color: var(--text-secondary);
    text-align: center;
  }

  .update-status {
    margin: 0;
    font-size: 11px;
    line-height: 1.4;
  }

  .update-status.is-ok {
    color: #34c759;
  }

  .update-status.is-error {
    color: #ff6b6b;
  }

  .import-hidden-input {
    display: none;
  }

  .import-trigger-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
  }

  .import-preview-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 9px;
    border-radius: 9px;
    background: var(--bg-card);
    border: 1px solid var(--accent);
    font-size: 11px;
    color: var(--text-secondary);
  }

  .import-preview-head strong {
    color: var(--text-primary);
    font-size: 11.5px;
    word-break: break-all;
  }

  .import-preview-stats {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .import-preview-stats strong {
    color: var(--accent);
    font-weight: 600;
  }

  .import-preview-hint {
    margin: 0;
    font-size: 10px;
    line-height: 1.4;
    color: var(--text-muted);
  }

  .import-preview-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .import-confirm-btn {
    flex: 1;
    border: 0;
    border-radius: 7px;
    background: var(--accent);
    color: var(--accent-contrast, #ffffff);
    font-size: 11px;
    font-weight: 600;
    padding: 5px 8px;
    cursor: pointer;
  }

  .import-confirm-btn:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .import-cancel-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    padding: 4.5px 9px;
    cursor: pointer;
  }

  .import-cancel-btn:hover {
    color: var(--text-primary);
  }

  @media (prefers-reduced-motion: reduce) {
    .settings-tab-btn,
    .shortcut-recorder-btn,
    .shortcut-clear-btn,
    .preset-pill-btn,
    .reset-link-btn,
    .pet-quick-hub-btn,
    .pet-quick-agent-pill,
    .pet-more-chevron,
    .pet-option-card,
    .pet-mode-btn,
    .guide-replay-btn,
    .update-mirror-save-btn,
    .update-install-btn,
    .update-progress-fill {
      transition-duration: 0ms;
    }
  }
</style>
