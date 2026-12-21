<script lang="ts">
  import SkinDecorations from '../../lib/components/SkinDecorations.svelte';
  import {
    closeHubWindow,
    getPetCatalog,
    getPetMemorySummary,
    getPetRpgState,
    getSettings,
    isTauriRuntime,
    listNotes,
    onNotesChanged,
    onPetFocusChanged,
    onPetHubTab,
    onPetMemoryChanged,
    onPetRpgChanged,
    onSettingsChanged,
    petBuyItem,
    petCancelPomodoro,
    petCompletePomodoroNote,
    petFeedItem,
    petOpenMysteryBox,
    petSetFocusMode,
    petStartPomodoro,
    startHubDrag,
    updateSettings
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    NoteDto,
    PetCatalogDto,
    PetCatalogItemDto,
    PetDesktopZoneMode,
    PetFocusMode,
    PetMemorySummaryDto,
    PetRpgStateDto,
    PetStripAlign,
    UnlistenFn
  } from '../../lib/ipc/types';
  import { formatCompanionDaysLabel } from '../../lib/pet/memory';
  import { normalizePetId, resolvePetSpecies, type PetSpecies } from '../../lib/pet/species';
  import xiaomanAvatar from '../../lib/pet/xiaoman/assets/avatar.webp';
  import {
    PET_AVATAR_CAT_SVG,
    PET_AVATAR_PIXEL_SVG,
    PET_AVATAR_PUPPY_SVG,
    applySkinAttributes,
    resolveSkinId
  } from '../../lib/skins';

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

  const FOCUS_MODE_OPTIONS: readonly { id: PetFocusMode; label: string; desc: string }[] = [
    { id: 'normal', label: '正常互动', desc: '宠物正常陪伴、可点击互动并展示轻气泡' },
    { id: 'ghost', label: '半透明防误触', desc: '鼠标穿透且半透明静置，不打断点击与写代码' },
    { id: 'hidden', label: '专注隐身', desc: '暂时隐藏桌面宠物，专注结束后可一键恢复' },
    { id: 'muted', label: '静音陪伴', desc: '宠物照常陪伴但关闭气泡打扰与轻捣乱提示' }
  ];

  const STRIP_ALIGN_OPTIONS: readonly { id: PetStripAlign; label: string }[] = [
    { id: 'left', label: '靠左' },
    { id: 'center', label: '居中' },
    { id: 'right', label: '靠右' }
  ];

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
      totalBoxesOpened: 0
    };
  }

  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';

  let activeTab = $state<HubTab>(readInitialTab());
  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);

  let settings = $state<AppSettingsDto>({
    skinId: 'auto',
    resolvedPlatform: 'macos',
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
    autoCheckUpdates: true,
    updateCheckIntervalMinutes: 10,
    autoInstallUpdates: false,
    launchAtLogin: false
  });

  let rpg = $state<PetRpgStateDto>(createFallbackRpgState());
  let catalog = $state<PetCatalogDto>({ items: [] });
  let petMemory = $state<PetMemorySummaryDto | null>(null);
  let activeNotes = $state<NoteDto[]>([]);

  let pomoPreset = $state<'25' | '45' | 'custom'>('25');
  let customMinutes = $state(15);
  let selectedNoteId = $state('');
  let nowMs = $state(Date.now());
  let busyAction = $state(false);
  let stripWidthDraft = $state(60);

  let toastMessage = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let completionSyncedEndsAt = 0;

  const resolvedSkin = $derived(resolveSkinId(settings.skinId, settings.resolvedPlatform));
  const activePetSpecies = $derived<PetSpecies>(
    resolvePetSpecies(normalizePetId(settings.petId), resolvedSkin) ?? 'puppy'
  );
  const currentFocusMode = $derived<PetFocusMode>(settings.petFocusMode ?? 'normal');
  const currentZoneMode = $derived<PetDesktopZoneMode>(settings.petDesktopZoneMode ?? 'free');
  const currentStripAlign = $derived<PetStripAlign>(settings.petStripAlign ?? 'center');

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

  const currentFocusMeta = $derived(
    FOCUS_MODE_OPTIONS.find((opt) => opt.id === currentFocusMode) ?? FOCUS_MODE_OPTIONS[0]
  );

  function applyHubTab(raw: string): void {
    const normalized = raw.trim().toLowerCase();
    if (normalized && VALID_TABS.has(normalized as HubTab)) {
      activeTab = normalized as HubTab;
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
      runtime: runtimeKind
    });
  });

  // Sync strip width draft when settings update externally
  $effect(() => {
    const pct = settings.petStripWidthPct;
    if (typeof pct === 'number' && Number.isFinite(pct)) {
      stripWidthDraft = Math.min(100, Math.max(30, Math.round(pct)));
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
        const [uSettings, uRpg, uFocus, uNotes, uMem, uHubTab] = await Promise.all([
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
            if (alive) petMemory = summary;
          }),
          onPetHubTab((tab) => {
            if (alive) applyHubTab(tab);
          })
        ]);

        if (!alive) {
          uSettings();
          uRpg();
          uFocus();
          uNotes();
          uMem();
          uHubTab();
          return;
        }
        unlisteners.push(uSettings, uRpg, uFocus, uNotes, uMem, uHubTab);

        const [initSettings, initRpg, initCatalog] = await Promise.all([
          getSettings(),
          getPetRpgState(),
          getPetCatalog()
        ]);
        if (!alive) return;
        settings = initSettings;
        rpg = initRpg;
        catalog = initCatalog;

        await refreshUnfinishedNotes();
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
        if (alive) petMemory = summary;
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  });

  // Live Pomodoro countdown ONLY while hub is open and pomodoro is active
  $effect(() => {
    if (!rpg.pomodoro.active) {
      completionSyncedEndsAt = 0;
      return;
    }
    const targetEndsAt = rpg.pomodoro.endsAtMs;
    nowMs = Date.now();
    const timer = setInterval(() => {
      const current = Date.now();
      nowMs = current;
      if (targetEndsAt > 0 && current >= targetEndsAt && completionSyncedEndsAt !== targetEndsAt) {
        completionSyncedEndsAt = targetEndsAt;
        void getPetRpgState()
          .then((fresh) => {
            rpg = fresh;
          })
          .catch(() => {});
      }
    }, 1000);
    return () => {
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

  async function handleStartPomodoro(): Promise<void> {
    if (busyAction) return;
    const minutes =
      pomoPreset === '25'
        ? 25
        : pomoPreset === '45'
          ? 45
          : Math.max(1, Math.min(180, Math.round(Number(customMinutes) || 25)));
    customMinutes = minutes;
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

  async function handleSelectFocusMode(mode: PetFocusMode): Promise<void> {
    if (mode === currentFocusMode) return;
    try {
      settings = await petSetFocusMode(mode);
      const label = FOCUS_MODE_OPTIONS.find((o) => o.id === mode)?.label ?? mode;
      showToast(`防打扰状态已切换为：${label}`);
    } catch (err) {
      showToast(formatError(err, '切换防打扰状态失败'));
    }
  }

  async function handleSelectZoneMode(mode: PetDesktopZoneMode): Promise<void> {
    if (mode === currentZoneMode) return;
    try {
      settings = await updateSettings({ petDesktopZoneMode: mode });
      showToast(mode === 'bottom-strip' ? '已切换为底部微活动带' : '已切换为全桌面自由栖息');
    } catch (err) {
      showToast(formatError(err, '更新桌面活动范围失败'));
    }
  }

  async function handleCommitStripWidth(val: number): Promise<void> {
    const clamped = Math.min(100, Math.max(30, Math.round(val)));
    stripWidthDraft = clamped;
    try {
      settings = await updateSettings({ petStripWidthPct: clamped });
    } catch (err) {
      showToast(formatError(err, '更新活动带宽度失败'));
    }
  }

  async function handleSelectStripAlign(align: PetStripAlign): Promise<void> {
    if (align === currentStripAlign) return;
    try {
      settings = await updateSettings({ petStripAlign: align });
    } catch (err) {
      showToast(formatError(err, '更新活动带对齐失败'));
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
      data-tauri-drag-region
      onmousedown={handleHeaderMouseDown}
    >
      <div class="hub-identity" data-tauri-drag-region>
        <div class="hub-avatar-ring" aria-hidden="true">
          {#if activePetSpecies === 'xiaoman'}
            <img src={xiaomanAvatar} width="28" height="28" alt="" draggable="false" />
          {:else if activePetSpecies === 'cat'}
            {@html PET_AVATAR_CAT_SVG}
          {:else if activePetSpecies === 'pixel'}
            {@html PET_AVATAR_PIXEL_SVG}
          {:else}
            {@html PET_AVATAR_PUPPY_SVG}
          {/if}
        </div>
        <div class="hub-title-block" data-tauri-drag-region>
          <div class="hub-title-row">
            <h1 class="hub-title">{SPECIES_NAMES[activePetSpecies]}</h1>
            <span class="hub-level-pill">Lv.{rpg.level}</span>
          </div>
          <div class="hub-sub-row">
            <span>{formatCompanionDaysLabel(petMemory?.companionDays ?? 1)}</span>
            {#if currentFocusMode !== 'normal'}
              <span class="hub-focus-tag">{currentFocusMeta.label}</span>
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
          {/if}
        </button>
      {/each}
    </div>

    <!-- Tab Body -->
    <main class="hub-body zm-scroll">
      {#if activeTab === 'status'}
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
          { title: '桌面小摆件', subtitle: '装点陪伴氛围，永久持有', items: propItems },
          { title: '后期自动化设施', subtitle: '轻松挂机守护日常状态', items: automationItems }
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
                  {@const effects = formatEffects(item)}
                  <article class="hub-item-card">
                    <div class="hub-item-top">
                      <span class="hub-item-icon" aria-hidden="true">{item.icon}</span>
                      <div class="hub-item-meta">
                        <div class="hub-item-name-row">
                          <span class="hub-item-name" title={item.name}>{item.name}</span>
                          {#if !isFree && owned > 0}
                            <span class="hub-item-owned">
                              {item.maxOwned === 1 ? '已拥有' : `×${owned}`}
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
        <section class="hub-preview-hero" aria-label="探险明信片预告">
          <span class="hub-roadmap-badge">P1 即将上线</span>
          <h2 class="hub-preview-title">📮 轻量桌面探险 & 故事明信片</h2>
          <p class="hub-preview-desc">
            下一阶段将开放 15 / 30 / 60 分钟轻量探险派遣：你安心工作时，宠物背上小包去森林书店、海边车站或雨天咖啡馆溜达一圈，回来为你寄回带插画与手写短句的纪念明信片。
          </p>
          <div class="hub-route-grid">
            <div class="hub-route-card">
              <span class="hub-route-time">15 分钟</span>
              <span class="hub-route-name">街角面包店</span>
              <span class="hub-route-note">短途散步，带回热乎小点心与随手拍</span>
            </div>
            <div class="hub-route-card">
              <span class="hub-route-time">30 分钟</span>
              <span class="hub-route-name">森林旧书屋</span>
              <span class="hub-route-note">安静寻宝，收藏治愈短句主题明信片</span>
            </div>
            <div class="hub-route-card">
              <span class="hub-route-time">60 分钟</span>
              <span class="hub-route-name">海边日落灯塔</span>
              <span class="hub-route-note">远行见闻，偶遇稀有明信片与盲盒礼袋</span>
            </div>
          </div>
          <p class="hub-note-text">
            所有明信片与故事记录均纯本地存储，不强制打卡，随时翻阅。
          </p>
        </section>
      {:else}
        <!-- Focus Mode Switcher -->
        <section class="hub-card" aria-label="防打扰状态">
          <div class="hub-card-head">
            <h2 class="hub-card-title">防打扰状态</h2>
            <span class="hub-card-meta">{currentFocusMeta.label}</span>
          </div>
          <div class="hub-segment-4" role="radiogroup" aria-label="切换防打扰状态">
            {#each FOCUS_MODE_OPTIONS as opt (opt.id)}
              <button
                type="button"
                role="radio"
                aria-checked={currentFocusMode === opt.id}
                class="hub-seg-btn"
                class:is-selected={currentFocusMode === opt.id}
                onclick={() => void handleSelectFocusMode(opt.id)}
              >
                {opt.label}
              </button>
            {/each}
          </div>
          <p class="hub-note-text">{currentFocusMeta.desc}</p>
        </section>

        <!-- Desktop Zone Switcher -->
        <section class="hub-card" aria-label="桌面活动范围">
          <div class="hub-card-head">
            <h2 class="hub-card-title">桌面活动范围</h2>
            <span class="hub-card-meta">
              {settings.petMode === 'desktop' ? '全桌面模式生效中' : '切至全桌面模式生效'}
            </span>
          </div>
          <div class="hub-segment-2" role="radiogroup" aria-label="选择桌面活动范围">
            <button
              type="button"
              role="radio"
              aria-checked={currentZoneMode === 'free'}
              class="hub-seg-btn"
              class:is-selected={currentZoneMode === 'free'}
              onclick={() => void handleSelectZoneMode('free')}
            >
              自由栖息
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={currentZoneMode === 'bottom-strip'}
              class="hub-seg-btn"
              class:is-selected={currentZoneMode === 'bottom-strip'}
              onclick={() => void handleSelectZoneMode('bottom-strip')}
            >
              底部微活动带
            </button>
          </div>

          {#if currentZoneMode === 'bottom-strip'}
            <div class="hub-range-row">
              <div class="hub-range-head">
                <span>活动带宽度</span>
                <span>{stripWidthDraft}%</span>
              </div>
              <input
                type="range"
                class="hub-range-input"
                min="30"
                max="100"
                step="5"
                value={stripWidthDraft}
                oninput={(e) => {
                  stripWidthDraft = Number((e.currentTarget as HTMLInputElement).value);
                }}
                onchange={(e) =>
                  void handleCommitStripWidth(Number((e.currentTarget as HTMLInputElement).value))}
              />
            </div>

            <div class="hub-field-col">
              <span class="hub-field-label">活动带对齐</span>
              <div class="hub-segment-3" role="radiogroup" aria-label="底部微活动带对齐方式">
                {#each STRIP_ALIGN_OPTIONS as opt (opt.id)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={currentStripAlign === opt.id}
                    class="hub-seg-btn"
                    class:is-selected={currentStripAlign === opt.id}
                    onclick={() => void handleSelectStripAlign(opt.id)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </section>

        <!-- P1/P2 Future Integration Placeholders -->
        <section class="hub-card" aria-label="本地 Hook 联动预告">
          <div class="hub-card-head">
            <h2 class="hub-card-title">🔌 Multi-Agent 本地 HTTP Hook 联动</h2>
            <span class="hub-roadmap-badge">P1 规划中</span>
          </div>
          <p class="hub-note-text">
            支持通过本机 `127.0.0.1` 轻量 Hook 接收 Claude Code、Codex 或本地构建脚本状态，让桌面宠物同步为你提示任务完成或需要确认，纯本地回环不经云端。
          </p>
        </section>

        <section class="hub-card" aria-label="养成存档备份预告">
          <div class="hub-card-head">
            <h2 class="hub-card-title">💾 宠物养成存档备份与迁移</h2>
            <span class="hub-roadmap-badge">P2 规划中</span>
          </div>
          <p class="hub-note-text">
            一键导出与恢复纯本地 JSON 养成存档，换机或重装系统时无损保留等级、羁绊、小鱼干、道具背包与探险明信片。
          </p>
        </section>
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
