<script lang="ts">
  import { ICONS } from '../../../lib/components/icons';
  import {
    checkForUpdate,
    exportDiagnostics,
    exportNotes,
    getAppVersion,
    getPetMemorySummary,
    installUpdate,
    isTauriRuntime,
    onPetMemoryChanged,
    onUpdateProgress,
    petOpenHub,
    petSetFocusMode,
    runAutoArchive,
    updatePetDates
  } from '../../../lib/ipc';
  import type {
    AppSettingsDto,
    ExportFormat,
    PetActivityLevel,
    PetDesktopZoneMode,
    PetDoubleClickAction,
    PetEventFrequency,
    PetFocusMode,
    PetId,
    PetMemorySummaryDto,
    PetMode,
    PetSize,
    PetStripAlign,
    SyncStatusDto,
    UnlistenFn,
    UpdateCheckResultDto,
    UpdateProgressEvent
  } from '../../../lib/ipc/types';
  import {
    PET_OPTIONS,
    PET_SIZE_OPTIONS,
    normalizePetId,
    normalizePetSize,
    resolvePetSpecies,
    type PetSpecies
  } from '../../../lib/pet/species';
  import { formatCompanionDaysLabel, getTodayDateString } from '../../../lib/pet/memory';
  import { resolveSkinId } from '../../../lib/skins/registry';
  import {
    PET_AVATAR_AUTO_SVG,
    PET_AVATAR_CAT_SVG,
    PET_AVATAR_NONE_SVG,
    PET_AVATAR_PIXEL_SVG,
    PET_AVATAR_PUPPY_SVG
  } from '../../../lib/skins/mascots';
  import xiaomanAvatar from '../../../lib/pet/xiaoman/assets/avatar.webp';
  import { shortDeviceId } from '../../../lib/utils/format';

  const PET_AVATARS: Record<PetId, string> = {
    auto: PET_AVATAR_AUTO_SVG,
    puppy: PET_AVATAR_PUPPY_SVG,
    cat: PET_AVATAR_CAT_SVG,
    pixel: PET_AVATAR_PIXEL_SVG,
    xiaoman: `<img src="${xiaomanAvatar}" width="24" height="24" alt="" draggable="false" />`,
    none: PET_AVATAR_NONE_SVG
  };

  type SettingsTab = 'general' | 'pet' | 'data' | 'about';

  interface Props {
    settings: AppSettingsDto;
    syncStatus: SyncStatusDto;
    updateResult: UpdateCheckResultDto | null;
    initialTab?: SettingsTab;
    onupdatechecked: (result: UpdateCheckResultDto) => void;
    onupdatesettings: (patch: Partial<AppSettingsDto>) => Promise<void>;
    onarchived: () => Promise<void>;
    onnotify: (message: string) => void;
    onclose: () => void;
  }

  let {
    settings,
    syncStatus,
    updateResult,
    initialTab = 'general',
    onupdatechecked,
    onupdatesettings,
    onarchived,
    onnotify,
    onclose
  }: Props = $props();

  const SETTINGS_TABS: readonly { id: SettingsTab; label: string }[] = [
    { id: 'general', label: '常规' },
    { id: 'pet', label: '宠物' },
    { id: 'data', label: '数据' },
    { id: 'about', label: '关于' }
  ];

  const UPDATE_INTERVAL_OPTIONS = [
    { value: 10, label: '每 10 分钟' },
    { value: 30, label: '每 30 分钟' },
    { value: 60, label: '每 1 小时' },
    { value: 360, label: '每 6 小时' },
    { value: 1440, label: '每 24 小时' }
  ] as const;

  let activeTab = $state<SettingsTab>('general');
  let lastInitialTab: SettingsTab | null = null;

  let hoverDelay = $state(180);
  let leaveDelay = $state(450);
  let archiveHours = $state(24);
  let shortcutText = $state('Alt+Space');
  let busy = $state(false);
  let appVersion = $state('0.1.0');
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let updateProgress = $state<UpdateProgressEvent | null>(null);
  let exportingDiag = $state(false);
  let manualCheckedOnce = $state(false);
  let petMemory = $state<PetMemorySummaryDto | null>(null);
  let birthdayInput = $state('');
  let adoptedDateInput = $state('');
  let savingDates = $state(false);
  let petDatesCardEl = $state<HTMLDivElement | null>(null);

  const SPECIES_DISPLAY_NAMES: Readonly<Record<PetSpecies, string>> = {
    xiaoman: '小满',
    cat: '奶猫',
    puppy: '小狗',
    pixel: '像素'
  };

  const PET_FOCUS_OPTIONS: readonly { id: PetFocusMode; label: string }[] = [
    { id: 'normal', label: '正常' },
    { id: 'ghost', label: '半透明防误触' },
    { id: 'hidden', label: '专注隐身' },
    { id: 'muted', label: '静音' }
  ];

  const PET_ACTIVITY_OPTIONS: readonly { id: PetActivityLevel; label: string }[] = [
    { id: 'quiet', label: '安静（极省电）' },
    { id: 'balanced', label: '适中（推荐）' },
    { id: 'lively', label: '活泼' }
  ];

  const PET_STRIP_ALIGN_OPTIONS: readonly { id: PetStripAlign; label: string }[] = [
    { id: 'left', label: '左' },
    { id: 'center', label: '中' },
    { id: 'right', label: '右' }
  ];

  const PET_DBLCLICK_OPTIONS: readonly { id: PetDoubleClickAction; label: string }[] = [
    { id: 'ball', label: '抛毛线球（默认）' },
    { id: 'hub', label: '打开养成中心' },
    { id: 'pomodoro', label: '番茄专注' },
    { id: 'ghost', label: '防打扰穿透' }
  ];

  const PET_EVENT_FREQ_OPTIONS: readonly { id: PetEventFrequency; label: string }[] = [
    { id: 'off', label: '静默' },
    { id: 'low', label: '低频' },
    { id: 'active', label: '活跃' }
  ];

  const PET_SEDENTARY_OPTIONS: readonly { minutes: number; label: string }[] = [
    { minutes: 0, label: '关闭' },
    { minutes: 60, label: '60 分钟' },
    { minutes: 90, label: '90 分钟' }
  ];

  let stripWidthInput = $state(60);

  const currentPetId = $derived<PetId>(normalizePetId(settings.petId));
  const currentPetMode = $derived<PetMode>(settings.petMode === 'desktop' ? 'desktop' : 'in-window');
  const currentPetSize = $derived<PetSize>(normalizePetSize(settings.petSize));
  const currentPetFocusMode = $derived<PetFocusMode>(settings.petFocusMode ?? 'normal');
  const currentPetActivityLevel = $derived<PetActivityLevel>(settings.petActivityLevel ?? 'balanced');
  const currentPetZoneMode = $derived<PetDesktopZoneMode>(settings.petDesktopZoneMode ?? 'free');
  const currentPetStripAlign = $derived<PetStripAlign>(settings.petStripAlign ?? 'center');
  const currentPetDblClick = $derived<PetDoubleClickAction>(settings.petDoubleClickAction ?? 'ball');
  const currentPetEventFreq = $derived<PetEventFrequency>(
    settings.petEventFrequency === 'off' || settings.petEventFrequency === 'active'
      ? settings.petEventFrequency
      : 'low'
  );
  const currentPetSedentaryMinutes = $derived<number>(
    settings.petSedentaryMinutes === 60 || settings.petSedentaryMinutes === 90
      ? settings.petSedentaryMinutes
      : 0
  );
  const rpgEnabled = $derived(settings.petRpgEnabled !== false);
  const hookEnabled = $derived(Boolean(settings.petHookEnabled));
  const resolvedSkin = $derived(resolveSkinId(settings.skinId, settings.resolvedPlatform));
  const activePetSpecies = $derived<PetSpecies | null>(resolvePetSpecies(currentPetId, resolvedSkin));
  const routineEnabled = $derived(settings.petRoutineEnabled !== false);
  const maxDateValue = $derived(petMemory?.todayDate || getTodayDateString());
  const activePetHeading = $derived.by(() => {
    if (!activePetSpecies) return '';
    const name = SPECIES_DISPLAY_NAMES[activePetSpecies];
    return currentPetId === 'auto' ? `${name}的纪念日（跟随皮肤）` : `${name}的纪念日`;
  });

  async function savePetDates(nextBirthday: string, nextAdopted: string): Promise<void> {
    if (!activePetSpecies || savingDates) return;
    const todayMax = maxDateValue;
    if (nextBirthday && nextBirthday > todayMax) {
      birthdayInput = petMemory?.birthday ?? '';
      onnotify('生日不能选择未来的日期');
      return;
    }
    if (nextAdopted && nextAdopted > todayMax) {
      adoptedDateInput = petMemory?.adoptedDate ?? '';
      onnotify('到家日不能选择未来的日期');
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
    } catch (err) {
      birthdayInput = petMemory?.birthday ?? '';
      adoptedDateInput = petMemory?.adoptedDate ?? '';
      onnotify(err instanceof Error ? err.message : '保存宠物日期失败');
    } finally {
      savingDates = false;
    }
  }

  async function handleSelectPet(petId: PetId): Promise<void> {
    if (petId === currentPetId) return;
    await onupdatesettings({ petId });
  }

  async function handleSelectPetMode(petMode: PetMode): Promise<void> {
    if (petMode === currentPetMode) return;
    await onupdatesettings({ petMode });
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
      onnotify(err instanceof Error ? err.message : '打开多 Agent 联动面板失败');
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

  async function handleSelectActivityLevel(level: PetActivityLevel): Promise<void> {
    if (level === currentPetActivityLevel) return;
    await onupdatesettings({ petActivityLevel: level });
  }

  async function handleSelectZoneMode(mode: PetDesktopZoneMode): Promise<void> {
    if (mode === currentPetZoneMode) return;
    await onupdatesettings({ petDesktopZoneMode: mode });
  }

  async function handleCommitStripWidth(val: number): Promise<void> {
    const clamped = Math.min(100, Math.max(30, Math.round(val)));
    stripWidthInput = clamped;
    await onupdatesettings({ petStripWidthPct: clamped });
  }

  async function handleSelectStripAlign(align: PetStripAlign): Promise<void> {
    if (align === currentPetStripAlign) return;
    await onupdatesettings({ petStripAlign: align });
  }

  async function handleSelectDoubleClick(action: PetDoubleClickAction): Promise<void> {
    if (action === currentPetDblClick) return;
    await onupdatesettings({ petDoubleClickAction: action });
  }

  async function handleSelectEventFrequency(freq: PetEventFrequency): Promise<void> {
    if (freq === currentPetEventFreq) return;
    await onupdatesettings({ petEventFrequency: freq });
  }

  async function handleSelectSedentaryMinutes(minutes: number): Promise<void> {
    if (minutes === currentPetSedentaryMinutes) return;
    await onupdatesettings({ petSedentaryMinutes: minutes });
  }

  async function handleReplayOnboarding(): Promise<void> {
    await onupdatesettings({ onboardingDone: false });
    onclose();
  }

  $effect(() => {
    hoverDelay = settings.hoverExpandDelayMs;
    leaveDelay = settings.leaveCollapseDelayMs;
    archiveHours = settings.autoArchiveDoneHours;
    shortcutText = settings.globalShortcut;
    stripWidthInput =
      typeof settings.petStripWidthPct === 'number' && Number.isFinite(settings.petStripWidthPct)
        ? Math.min(100, Math.max(30, Math.round(settings.petStripWidthPct)))
        : 60;
  });

  $effect(() => {
    const requested = initialTab;
    if (requested !== lastInitialTab) {
      lastInitialTab = requested;
      if (
        !isTauriRuntime() &&
        typeof window !== 'undefined' &&
        new URLSearchParams(window.location.search).get('focusDates') === '1'
      ) {
        activeTab = 'pet';
      } else {
        activeTab = requested;
      }
    }
  });

  $effect(() => {
    const card = petDatesCardEl;
    if (!card || isTauriRuntime() || typeof window === 'undefined') return;
    if (new URLSearchParams(window.location.search).get('focusDates') === '1') {
      card.scrollIntoView({ block: 'center' });
    }
  });

  $effect(() => {
    const sp = activePetSpecies;
    if (!sp) {
      petMemory = null;
      birthdayInput = '';
      adoptedDateInput = '';
      return;
    }
    let alive = true;
    let unlistenMem: UnlistenFn | null = null;
    void getPetMemorySummary(sp)
      .then((summary) => {
        if (!alive) return;
        petMemory = summary;
        birthdayInput = summary.birthday ?? '';
        adoptedDateInput = summary.adoptedDate ?? '';
      })
      .catch(() => {});
    void onPetMemoryChanged((summary) => {
      if (!alive || summary.species !== sp) return;
      petMemory = summary;
      birthdayInput = summary.birthday ?? '';
      adoptedDateInput = summary.adoptedDate ?? '';
    })
      .then((fn) => {
        if (alive) {
          unlistenMem = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
      unlistenMem?.();
    };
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
    };
  });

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

  async function commitNumber(
    field: 'hoverExpandDelayMs' | 'leaveCollapseDelayMs' | 'autoArchiveDoneHours',
    value: number,
    min: number,
    max: number
  ): Promise<void> {
    const clamped = Math.max(min, Math.min(max, Math.round(Number(value) || min)));
    await onupdatesettings({ [field]: clamped });
  }

  async function commitShortcut(): Promise<void> {
    const trimmed = shortcutText.trim() || 'Alt+Space';
    shortcutText = trimmed;
    if (trimmed !== settings.globalShortcut) {
      await onupdatesettings({ globalShortcut: trimmed });
      onnotify(`已更新快捷键：${trimmed}`);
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
      const content = await exportNotes(format);
      if (action === 'copy') {
        if (navigator.clipboard) {
          await navigator.clipboard.writeText(content);
          onnotify(`已复制 ${format === 'markdown' ? 'Markdown' : 'JSON'} 到剪贴板`);
        } else {
          onnotify('当前环境不支持自动复制，请使用下载导出');
        }
        return;
      }

      const ext = format === 'markdown' ? 'md' : 'json';
      const mime = format === 'markdown' ? 'text/markdown;charset=utf-8' : 'application/json;charset=utf-8';
      const blob = new Blob([content], { type: mime });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `zmemo-export-${new Date().toISOString().slice(0, 10)}.${ext}`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      onnotify(`已导出 zmemo-export.${ext}`);
    } finally {
      busy = false;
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

  <!-- 4-Tab Segmented Switcher -->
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
      <!-- Launch & System Presence -->
      <div class="setting-group">
        <div class="group-heading">启动与外观</div>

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

        <label class="setting-row">
          <span>全局呼出快捷键</span>
          <input
            type="text"
            class="shortcut-input"
            bind:value={shortcutText}
            onblur={() => void commitShortcut()}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                (e.currentTarget as HTMLInputElement).blur();
              }
            }}
          />
        </label>
      </div>

      <!-- Edge Docking Timers -->
      <div class="setting-group">
        <div class="group-heading">贴边磁吸</div>

        <label class="setting-row">
          <span>悬停滑出延迟 (ms)</span>
          <input
            type="number"
            min="0"
            max="1200"
            step="20"
            bind:value={hoverDelay}
            onblur={() => void commitNumber('hoverExpandDelayMs', hoverDelay, 0, 1200)}
          />
        </label>

        <label class="setting-row">
          <span>移开收起延迟 (ms)</span>
          <input
            type="number"
            min="100"
            max="3000"
            step="50"
            bind:value={leaveDelay}
            onblur={() => void commitNumber('leaveCollapseDelayMs', leaveDelay, 100, 3000)}
          />
        </label>
      </div>

      <!-- Interaction & Privacy -->
      <div class="setting-group">
        <div class="group-heading">交互与隐私</div>

        <label class="toggle-row">
          <span>打勾轻音效（Web Audio）</span>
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
            诚实说明：macOS 15+ 下部分基于 ScreenCaptureKit 的录屏或会议软件可能忽略系统的窗口防共享保护标记，敏感内容仍建议收起抽屉。
          </p>
        </div>
      </div>
    {:else if activeTab === 'pet'}
      <!-- Desktop Pet Companion -->
      <div class="setting-group">
        <button
          type="button"
          class="pet-hub-launch-btn"
          onclick={() => void handleOpenPetHub()}
        >
          <span class="pet-hub-launch-main">
            <span class="pet-hub-launch-title">打开宠物养成中心</span>
            <span class="pet-hub-launch-sub">成长状态 · 番茄陪跑 · 小铺摆件 · 探险明信片</span>
          </span>
          <span class="pet-hub-launch-arrow" aria-hidden="true">↗</span>
        </button>

        <button
          type="button"
          class="pet-hook-quick-btn"
          onclick={() => void handleOpenPetLinks()}
        >
          <span class="pet-hook-quick-left">
            <span class="pet-hook-quick-dot" class:is-on={hookEnabled} aria-hidden="true"></span>
            <span class="pet-hook-quick-title">多 Agent 联动</span>
          </span>
          <span class="pet-hook-quick-right">
            <span>{hookEnabled ? '已开启' : '去配置'}</span>
            <span aria-hidden="true">↗</span>
          </span>
        </button>

        <div class="group-heading">宠物选择</div>
        <div class="pet-option-grid" role="radiogroup" aria-label="选择桌面宠物">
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

        <div class="pet-mode-box">
          <div class="pet-mode-head">栖息模式</div>
          <div class="pet-mode-segment" role="radiogroup" aria-label="宠物栖息模式">
            <button
              type="button"
              role="radio"
              aria-checked={currentPetMode === 'in-window'}
              class="pet-mode-btn"
              class:is-selected={currentPetMode === 'in-window'}
              onclick={() => void handleSelectPetMode('in-window')}
            >
              仅窗口内
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={currentPetMode === 'desktop'}
              class="pet-mode-btn"
              class:is-selected={currentPetMode === 'desktop'}
              onclick={() => void handleSelectPetMode('desktop')}
            >
              全桌面跨屏 (Shimeji 爬窗)
            </button>
          </div>
          <p class="pet-mode-note">
            全桌面模式可自由跨屏漫步、拎起抛投并爬上其他软件窗口，切回窗口内立即释放内存
          </p>
        </div>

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
        </div>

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

        <div class="pet-mode-box">
          <div class="pet-mode-head">活力频率</div>
          <div class="pet-grid-3" role="radiogroup" aria-label="宠物活力频率">
            {#each PET_ACTIVITY_OPTIONS as opt (opt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentPetActivityLevel === opt.id}
                class="pet-mode-btn pet-compact-btn"
                class:is-selected={currentPetActivityLevel === opt.id}
                title={opt.label}
                onclick={() => void handleSelectActivityLevel(opt.id)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </div>

        {#if currentPetMode === 'desktop'}
          <div class="pet-mode-box">
            <div class="pet-mode-head">桌面活动范围</div>
            <div class="pet-grid-2" role="radiogroup" aria-label="桌面活动范围">
              <button
                type="button"
                role="radio"
                aria-checked={currentPetZoneMode === 'free'}
                class="pet-mode-btn"
                class:is-selected={currentPetZoneMode === 'free'}
                onclick={() => void handleSelectZoneMode('free')}
              >
                自由栖息
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={currentPetZoneMode === 'bottom-strip'}
                class="pet-mode-btn"
                class:is-selected={currentPetZoneMode === 'bottom-strip'}
                onclick={() => void handleSelectZoneMode('bottom-strip')}
              >
                底部微活动带
              </button>
            </div>

            {#if currentPetZoneMode === 'bottom-strip'}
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
        {/if}

        <div class="pet-mode-box">
          <div class="pet-mode-head">双击动作</div>
          <div class="pet-grid-2" role="radiogroup" aria-label="双击宠物动作">
            {#each PET_DBLCLICK_OPTIONS as opt (opt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentPetDblClick === opt.id}
                class="pet-mode-btn pet-compact-btn"
                class:is-selected={currentPetDblClick === opt.id}
                title={opt.label}
                onclick={() => void handleSelectDoubleClick(opt.id)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </div>

        <div class="pet-mode-box">
          <div class="pet-mode-head">桌面微事件</div>
          <div class="pet-grid-3" role="radiogroup" aria-label="桌面微事件频率">
            {#each PET_EVENT_FREQ_OPTIONS as opt (opt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentPetEventFreq === opt.id}
                class="pet-mode-btn pet-compact-btn"
                class:is-selected={currentPetEventFreq === opt.id}
                onclick={() => void handleSelectEventFrequency(opt.id)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </div>

        <div class="pet-mode-box">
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
          <p class="pet-mode-note">
            系统状态感知与宠物存档备份可在「养成中心 → 联动与存档」中管理
          </p>
        </div>

        <label class="toggle-row">
          <span>轻养成显示（小鱼干、盲盒与番茄陪跑）</span>
          <input
            type="checkbox"
            checked={rpgEnabled}
            onchange={() =>
              void onupdatesettings({
                petRpgEnabled: !rpgEnabled
              })}
          />
        </label>

        <label class="toggle-row">
          <span>宠物互动</span>
          <input
            type="checkbox"
            checked={settings.petInteractive}
            onchange={(e) =>
              void onupdatesettings({
                petInteractive: (e.currentTarget as HTMLInputElement).checked
              })}
          />
        </label>

        <label class="toggle-row">
          <span>久不互动轻捣乱（求摸/小纸条/跳便签）</span>
          <input
            type="checkbox"
            checked={settings.petMischiefEnabled}
            onchange={() =>
              void onupdatesettings({
                petMischiefEnabled: !settings.petMischiefEnabled
              })}
          />
        </label>

        <label class="toggle-row">
          <span>作息与小需求（饭点小碗/早安伸懒腰/深夜犯困）</span>
          <input
            type="checkbox"
            checked={routineEnabled}
            onchange={() =>
              void onupdatesettings({
                petRoutineEnabled: !routineEnabled
              })}
          />
        </label>

        {#if activePetSpecies}
          <div bind:this={petDatesCardEl} class="pet-dates-card">
            <div class="pet-dates-head">
              <span class="pet-mode-head">{activePetHeading}</span>
              <span class="pet-days-pill">
                {formatCompanionDaysLabel(petMemory?.companionDays ?? 1)}
              </span>
            </div>

            <div class="pet-date-row">
              <label class="pet-date-label" for="zm-pet-birthday">生日</label>
              <div class="pet-date-controls">
                <input
                  id="zm-pet-birthday"
                  type="date"
                  class="pet-date-input"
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
                    class="pet-date-clear"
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

            <div class="pet-date-row">
              <label class="pet-date-label" for="zm-pet-adopted">到家日</label>
              <div class="pet-date-controls">
                <input
                  id="zm-pet-adopted"
                  type="date"
                  class="pet-date-input"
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
                    class="pet-date-clear"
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
            <p class="pet-mode-note">
              仅保存在本机，用于计算陪伴天数与纪念日庆祝；关闭作息开关不影响纪念日与回忆
            </p>
          </div>
        {/if}
      </div>
    {:else if activeTab === 'data'}
      <!-- Sync Reservation Status Badge -->
      <div class="setting-group">
        <div class="group-heading">存储状态</div>
        <div class="sync-card">
          <div class="sync-badge-row">
            <span class="sync-dot" aria-hidden="true"></span>
            <span class="sync-label">纯本地离线 · 已预留同步口子</span>
          </div>
          <div class="sync-meta">
            <span title={syncStatus.deviceId}>设备 {shortDeviceId(syncStatus.deviceId)}</span>
            <span>待同步变更 {syncStatus.pendingCount} 条</span>
          </div>
        </div>
      </div>

      <!-- Auto Archive -->
      <div class="setting-group">
        <div class="group-heading">自动归档</div>
        <div class="setting-row">
          <span>已完成自动归档 (小时)</span>
          <div class="inline-pair">
            <input
              type="number"
              min="1"
              max="720"
              step="1"
              bind:value={archiveHours}
              onblur={() => void commitNumber('autoArchiveDoneHours', archiveHours, 1, 720)}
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
      </div>

      <!-- Data Export -->
      <div class="setting-group">
        <div class="group-heading">数据导出（离线明文备份）</div>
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
      </div>
    {:else}
      <!-- About, Auto-Updates & Zero-SSD-Wear Diagnostics -->
      <div class="setting-group">
        <div class="group-heading-row">
          <span class="group-heading">版本与更新</span>
          <span class="version-pill">v{updateResult?.currentVersion || appVersion}</span>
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
                {#if updateResult.date}
                  <span class="update-banner-date">{updateResult.date.slice(0, 10)}</span>
                {/if}
              </div>
              {#if updateResult.body}
                <div class="update-notes zm-scroll">{updateResult.body}</div>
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
            <p class="update-status is-ok">当前已是最新版本 v{updateResult.currentVersion || appVersion}</p>
          {/if}

          <p class="privacy-note">
            诊断日志仅保存在内存环形缓冲区（平时零写盘、不损伤硬盘）；点击导出时才生成一份脱敏文本，绝不包含任何便签标题、正文或自定义贴纸。
          </p>
        </div>
      </div>

      <!-- Help & Onboarding Replay -->
      <div class="setting-group">
        <div class="group-heading">帮助与引导</div>
        <button
          type="button"
          class="guide-replay-btn"
          onclick={() => void handleReplayOnboarding()}
        >
          重新查看入门指引
        </button>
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
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 3px;
    padding: 3px;
    border-radius: 9px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .settings-tab-btn {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 5px 4px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-family: inherit;
    font-size: 11.5px;
    font-weight: 500;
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

  .sync-card {
    padding: 9px 10px;
    border-radius: 9px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .sync-badge-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .sync-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #34c759;
    box-shadow: 0 0 0 2px rgba(52, 199, 89, 0.22);
  }

  .sync-meta {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-muted);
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

  .setting-row input[type='number'],
  .shortcut-input {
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

  .shortcut-input {
    width: 112px;
    text-align: center;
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

  .pet-hub-launch-btn {
    width: 100%;
    padding: 9px 11px;
    border-radius: 10px;
    border: 1px solid var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    cursor: pointer;
    text-align: left;
    transition: opacity 140ms ease, background-color 140ms ease;
  }

  .pet-hub-launch-btn:hover {
    opacity: 0.92;
  }

  .pet-hub-launch-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .pet-hub-launch-title {
    font-size: 12px;
    font-weight: 700;
    color: var(--accent);
  }

  .pet-hub-launch-sub {
    font-size: 10.5px;
    color: var(--text-secondary);
  }

  .pet-hub-launch-arrow {
    font-size: 14px;
    font-weight: 700;
    flex-shrink: 0;
  }

  .pet-hook-quick-btn {
    width: 100%;
    padding: 7px 10px;
    border-radius: 9px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    cursor: pointer;
    font-size: 11.5px;
    transition: border-color 140ms ease, color 140ms ease;
  }

  .pet-hook-quick-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .pet-hook-quick-left {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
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

  .pet-hook-quick-right {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--text-muted);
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

  .pet-mode-segment {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 4px;
    padding: 3px;
    border-radius: 8px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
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

  .pet-mode-note {
    margin: 0;
    font-size: 10.5px;
    line-height: 1.45;
    color: var(--text-muted);
  }

  .pet-dates-card {
    padding: 8px 9px;
    border-radius: 9px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .pet-dates-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .pet-days-pill {
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 10px;
    font-weight: 600;
    white-space: nowrap;
  }

  .pet-date-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .pet-date-label {
    font-size: 11.5px;
    color: var(--text-primary);
    flex-shrink: 0;
  }

  .pet-date-controls {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .pet-date-input {
    width: 126px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-family: var(--font-sans);
    font-size: 11px;
    padding: 3px 6px;
    outline: none;
  }

  .pet-date-input:focus {
    border-color: var(--accent);
  }

  .pet-date-clear {
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 10.5px;
    padding: 3px 7px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .pet-date-clear:hover {
    border-color: var(--accent);
    color: var(--accent);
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
    max-height: 76px;
    overflow-y: auto;
    font-size: 11px;
    line-height: 1.45;
    color: var(--text-primary);
    white-space: pre-wrap;
    word-break: break-word;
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

  @media (prefers-reduced-motion: reduce) {
    .pet-option-card,
    .pet-mode-btn,
    .guide-replay-btn,
    .update-install-btn,
    .update-progress-fill {
      transition-duration: 0ms;
    }
  }
</style>
