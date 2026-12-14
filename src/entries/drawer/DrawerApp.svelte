<script lang="ts">
  import SkinDecorations from '../../lib/components/SkinDecorations.svelte';
  import SkinHeaderAccent from '../../lib/components/SkinHeaderAccent.svelte';
  import { ICONS } from '../../lib/components/icons';
  import {
    createGroup,
    createNote,
    deleteGroup,
    deleteNote,
    drawerCollapse,
    drawerExpand,
    drawerSetDockSide,
    drawerSetPinned,
    getDrawerState,
    getSettings,
    getSyncStatus,
    isTauriRuntime,
    listGroups,
    listNotes,
    onDrawerState,
    onNotesChanged,
    onSettingsChanged,
    openStickyWindow,
    pinNoteToMenubar,
    restoreNote,
    runAutoArchive,
    setNoteArchived,
    startWindowDrag,
    toggleNoteDone,
    updateNote,
    updateSettings
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    DrawerStateDto,
    GroupDto,
    NoteDto,
    SyncStatusDto,
    UnlistenFn,
    UpdateNoteInput
  } from '../../lib/ipc/types';
  import {
    CREAMY_PUPPY_QUOTES,
    applySkinAttributes,
    playSkinSound,
    resolveSkinId
  } from '../../lib/skins';
  import ArchiveView from './components/ArchiveView.svelte';
  import SettingsPopover from './components/SettingsPopover.svelte';
  import SkinGalleryPopover from './components/SkinGalleryPopover.svelte';
  import TodoItem from './components/TodoItem.svelte';

  const GROUP_COLOR_PRESETS = [
    '#5AC8FA',
    '#FF7A90',
    '#FFCC00',
    '#34C759',
    '#AF82FF',
    '#FF9F43',
    '#2DD4BF'
  ] as const;

  interface ToastState {
    id: number;
    message: string;
    undoLabel?: string;
    onUndo?: () => Promise<void>;
  }

  let drawerState = $state<DrawerStateDto>({
    collapsed: false,
    pinned: false,
    dockSide: 'right',
    sleeping: false
  });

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
    customStickerLabel: null
  });

  let syncStatus = $state<SyncStatusDto>({
    enabled: false,
    provider: 'noop',
    deviceId: 'local',
    pendingCount: 0,
    lastSyncCursor: null
  });

  let groups = $state<GroupDto[]>([]);
  let notes = $state<NoteDto[]>([]);
  let selectedGroupId = $state<string | null>(null);
  let viewMode = $state<'list' | 'archive'>('list');
  let activePopover = $state<'none' | 'skins' | 'settings' | 'new-group'>('none');
  let expandedNoteId = $state<string | null>(null);
  let doneCollapsed = $state(false);
  let quickInput = $state('');
  let isComposingInput = $state(false);
  let newGroupName = $state('');
  let newGroupColor = $state<string>(GROUP_COLOR_PRESETS[0]);
  let celebrating = $state(false);
  let quoteIndex = $state(0);
  let isDroppingText = $state(false);
  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  let toast = $state<ToastState | null>(null);
  let archiveRefreshToken = $state(0);

  let shellEl = $state<HTMLDivElement | null>(null);
  let quickInputEl = $state<HTMLInputElement | null>(null);

  let hoverTimer: ReturnType<typeof setTimeout> | null = null;
  let leaveTimer: ReturnType<typeof setTimeout> | null = null;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let celebrateTimer: ReturnType<typeof setTimeout> | null = null;
  let spotlightRaf: number | null = null;
  let toastSeq = 0;
  let wasCollapsed = false;

  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';
  const resolvedSkin = $derived(resolveSkinId(settings.skinId, settings.resolvedPlatform));
  const isSleeping = $derived(drawerState.sleeping || docHidden);
  const groupMap = $derived(new Map(groups.map((g) => [g.id, g])));

  const filteredNotes = $derived(
    selectedGroupId === null
      ? notes
      : notes.filter((n) => n.groupId === selectedGroupId)
  );

  const activeNotes = $derived.by(() =>
    filteredNotes
      .filter((n) => !n.isDone && !n.isArchived)
      .sort((a, b) => {
        if (a.isPinned !== b.isPinned) return a.isPinned ? -1 : 1;
        if (a.sortOrder !== b.sortOrder) return b.sortOrder - a.sortOrder;
        return b.createdAt - a.createdAt;
      })
  );

  const doneNotes = $derived.by(() =>
    filteredNotes
      .filter((n) => n.isDone && !n.isArchived)
      .sort((a, b) => (b.doneAt ?? b.updatedAt) - (a.doneAt ?? a.updatedAt))
  );

  const totalUnarchivedCount = $derived(notes.filter((n) => !n.isArchived).length);
  const totalDoneCount = $derived(notes.filter((n) => !n.isArchived && n.isDone).length);
  const totalActiveCount = $derived(totalUnarchivedCount - totalDoneCount);
  const currentQuote = $derived(CREAMY_PUPPY_QUOTES[quoteIndex % CREAMY_PUPPY_QUOTES.length]);

  // Sync skin, dock-side, and zero-CPU sleep attributes onto <html>
  $effect(() => {
    if (typeof document === 'undefined') return;
    applySkinAttributes(document.documentElement, {
      skinId: resolvedSkin,
      dockSide: drawerState.dockSide,
      sleeping: isSleeping,
      runtime: runtimeKind
    });
    if (isSleeping && spotlightRaf !== null) {
      cancelAnimationFrame(spotlightRaf);
      spotlightRaf = null;
    }
  });

  // Auto-focus quick input whenever drawer expands
  $effect(() => {
    const collapsedNow = drawerState.collapsed;
    if (wasCollapsed && !collapsedNow) {
      quoteIndex = (quoteIndex + 1) % CREAMY_PUPPY_QUOTES.length;
      if (viewMode === 'list' && activePopover === 'none') {
        queueMicrotask(() => quickInputEl?.focus());
      }
    }
    wasCollapsed = collapsedNow;
  });

  async function refreshData(): Promise<void> {
    const [nextGroups, nextNotes, nextSync] = await Promise.all([
      listGroups(),
      listNotes({ includeArchived: false }),
      getSyncStatus()
    ]);
    groups = nextGroups;
    notes = nextNotes;
    syncStatus = nextSync;
    if (selectedGroupId && !nextGroups.some((g) => g.id === selectedGroupId)) {
      selectedGroupId = null;
    }
    archiveRefreshToken += 1;
  }

  // Bootstrap state & Tauri event subscriptions
  $effect(() => {
    let active = true;
    const unlisteners: UnlistenFn[] = [];

    const handleVisibility = (): void => {
      docHidden = document.hidden;
    };
    document.addEventListener('visibilitychange', handleVisibility);

    void (async () => {
      try {
        const [initialDrawer, initialSettings] = await Promise.all([
          getDrawerState(),
          getSettings()
        ]);
        if (!active) return;
        drawerState = initialDrawer;
        wasCollapsed = initialDrawer.collapsed;
        settings = initialSettings;

        await refreshData();
        const archivedCount = await runAutoArchive().catch(() => 0);
        if (active && archivedCount > 0) {
          await refreshData();
        }
        if (active && !initialDrawer.collapsed) {
          queueMicrotask(() => quickInputEl?.focus());
        }

        const u1 = await onNotesChanged(() => {
          void refreshData();
        });
        const u2 = await onDrawerState((nextState) => {
          drawerState = nextState;
        });
        const u3 = await onSettingsChanged((nextSettings) => {
          settings = nextSettings;
        });
        if (!active) {
          u1();
          u2();
          u3();
        } else {
          unlisteners.push(u1, u2, u3);
        }
      } catch (err) {
        console.error('[ZMemo] drawer init failed:', err);
      }
    })();

    return () => {
      active = false;
      document.removeEventListener('visibilitychange', handleVisibility);
      unlisteners.forEach((fn) => fn());
      clearAllTimers();
    };
  });

  function clearAllTimers(): void {
    if (hoverTimer) clearTimeout(hoverTimer);
    if (leaveTimer) clearTimeout(leaveTimer);
    if (toastTimer) clearTimeout(toastTimer);
    if (celebrateTimer) clearTimeout(celebrateTimer);
    if (spotlightRaf !== null) cancelAnimationFrame(spotlightRaf);
    hoverTimer = null;
    leaveTimer = null;
    toastTimer = null;
    celebrateTimer = null;
    spotlightRaf = null;
  }

  function showToast(
    message: string,
    opts?: { undoLabel?: string; onUndo?: () => Promise<void>; durationMs?: number }
  ): void {
    toastSeq += 1;
    const id = toastSeq;
    toast = {
      id,
      message,
      undoLabel: opts?.undoLabel,
      onUndo: opts?.onUndo
    };
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      if (toast?.id === id) {
        toast = null;
      }
    }, opts?.durationMs ?? 2000);
  }

  function triggerCelebration(): void {
    if (isSleeping) return;
    celebrating = true;
    quoteIndex = (quoteIndex + 1) % CREAMY_PUPPY_QUOTES.length;
    if (celebrateTimer) clearTimeout(celebrateTimer);
    celebrateTimer = setTimeout(() => {
      celebrating = false;
    }, 950);
  }

  // Edge strip hover -> expand
  function handleStripEnter(): void {
    if (hoverTimer) clearTimeout(hoverTimer);
    const delay = Math.max(0, settings.hoverExpandDelayMs);
    hoverTimer = setTimeout(() => {
      void drawerExpand().then((state) => {
        drawerState = state;
      });
    }, delay);
  }

  function handleStripLeave(): void {
    if (hoverTimer) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
  }

  function handleStripClick(): void {
    handleStripLeave();
    void drawerExpand().then((state) => {
      drawerState = state;
    });
  }

  // Expanded drawer hover/leave -> auto-collapse when unpinned & idle
  function handleDrawerEnter(): void {
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = null;
    }
  }

  function handleDrawerLeave(): void {
    if (
      drawerState.pinned ||
      activePopover !== 'none' ||
      expandedNoteId !== null ||
      isComposingInput ||
      quickInput.trim().length > 0
    ) {
      return;
    }
    if (leaveTimer) clearTimeout(leaveTimer);
    const delay = Math.max(100, settings.leaveCollapseDelayMs);
    leaveTimer = setTimeout(() => {
      void drawerCollapse().then((state) => {
        drawerState = state;
      });
    }, delay);
  }

  // Aurora Glass subtle mouse spotlight (immediately halted when sleeping)
  function handleShellMouseMove(event: MouseEvent): void {
    if (resolvedSkin !== 'aurora-glass' || isSleeping || !shellEl) return;
    const x = event.clientX;
    const y = event.clientY;
    if (spotlightRaf !== null) return;
    spotlightRaf = requestAnimationFrame(() => {
      spotlightRaf = null;
      if (isSleeping || !shellEl) return;
      const rect = shellEl.getBoundingClientRect();
      shellEl.style.setProperty('--mx', `${Math.round(x - rect.left)}px`);
      shellEl.style.setProperty('--my', `${Math.round(y - rect.top)}px`);
    });
  }

  // Window header drag (ignore interactive button clicks)
  function handleHeaderMouseDown(event: MouseEvent): void {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('button, input, select, textarea')) return;
    void startWindowDrag();
  }

  async function toggleDockSide(): Promise<void> {
    const next = drawerState.dockSide === 'right' ? 'left' : 'right';
    drawerState = await drawerSetDockSide(next);
  }

  async function togglePinned(): Promise<void> {
    drawerState = await drawerSetPinned(!drawerState.pinned);
  }

  async function collapseNow(): Promise<void> {
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = null;
    }
    activePopover = 'none';
    drawerState = await drawerCollapse();
  }

  async function handleUpdateSettings(patch: Partial<AppSettingsDto>): Promise<void> {
    settings = await updateSettings(patch);
  }

  // Quick note creation
  async function submitQuickNote(): Promise<void> {
    const text = quickInput.trim();
    if (!text) return;
    quickInput = '';
    await createNote({
      title: text,
      groupId: selectedGroupId
    });
    if (settings.soundEnabled) {
      playSkinSound(resolvedSkin, 'create');
    }
    await refreshData();
  }

  function handleQuickKeydown(event: KeyboardEvent): void {
    if (event.key === 'Enter' && !event.isComposing && !isComposingInput) {
      event.preventDefault();
      void submitQuickNote();
    }
  }

  // Drag & drop plain text / URLs onto drawer to create a note
  function handleShellDragOver(event: DragEvent): void {
    if (activePopover !== 'none') return;
    const types = event.dataTransfer?.types;
    if (!types) return;
    if (types.includes('text/plain') || types.includes('text/uri-list')) {
      event.preventDefault();
      isDroppingText = true;
    }
  }

  function handleShellDragLeave(event: DragEvent): void {
    if (event.currentTarget === event.target) {
      isDroppingText = false;
    }
  }

  async function handleShellDrop(event: DragEvent): Promise<void> {
    if (activePopover !== 'none') return;
    isDroppingText = false;
    const raw =
      event.dataTransfer?.getData('text/plain') ||
      event.dataTransfer?.getData('text/uri-list') ||
      '';
    const trimmed = raw.trim();
    if (!trimmed) return;
    event.preventDefault();

    const lines = trimmed
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    const title = (lines[0] ?? trimmed).slice(0, 120);
    const content = lines.length > 1 ? lines.slice(1).join('\n') : '';

    await createNote({
      title,
      content,
      groupId: selectedGroupId
    });
    if (settings.soundEnabled) {
      playSkinSound(resolvedSkin, 'create');
    }
    await refreshData();
    showToast('已拖入创建新备忘');
  }

  // Note operations
  async function handleToggleDone(note: NoteDto): Promise<void> {
    const updated = await toggleNoteDone(note.id);
    if (updated.isDone) {
      triggerCelebration();
      if (settings.soundEnabled) playSkinSound(resolvedSkin, 'check');
      showToast(`已完成「${note.title.slice(0, 14)}」`, {
        undoLabel: '撤回',
        onUndo: async () => {
          await toggleNoteDone(note.id);
          await refreshData();
        }
      });
    } else if (settings.soundEnabled) {
      playSkinSound(resolvedSkin, 'uncheck');
    }
    await refreshData();
  }

  async function handleUpdateNote(input: UpdateNoteInput): Promise<void> {
    await updateNote(input);
    await refreshData();
  }

  async function handleTearOffNote(note: NoteDto): Promise<void> {
    await openStickyWindow({ targetType: 'note', targetId: note.id });
    showToast('已撕出为桌面便签');
  }

  async function handleTearOffGroup(group: GroupDto): Promise<void> {
    await openStickyWindow({ targetType: 'group', targetId: group.id });
    showToast(`已撕出「${group.name}」分组便签`);
  }

  async function handlePinMenubar(note: NoteDto): Promise<void> {
    const nextId = note.isMenubarPinned ? null : note.id;
    await pinNoteToMenubar(nextId);
    await refreshData();
    showToast(nextId ? '已钉在菜单栏顶部' : '已取消菜单栏置顶');
  }

  async function handlePinTop(note: NoteDto): Promise<void> {
    await updateNote({ id: note.id, isPinned: !note.isPinned });
    await refreshData();
  }

  async function handleArchiveNote(note: NoteDto): Promise<void> {
    await setNoteArchived(note.id, true);
    await refreshData();
    showToast('已移入历史归档', {
      undoLabel: '撤回',
      onUndo: async () => {
        await setNoteArchived(note.id, false);
        await refreshData();
      }
    });
  }

  async function handleDeleteNote(note: NoteDto): Promise<void> {
    if (expandedNoteId === note.id) expandedNoteId = null;
    await deleteNote(note.id);
    await refreshData();
    showToast(`已删除「${note.title.slice(0, 14)}」`, {
      undoLabel: '撤回',
      onUndo: async () => {
        await restoreNote(note.id);
        await refreshData();
      }
    });
  }

  async function handleCreateGroup(): Promise<void> {
    const name = newGroupName.trim();
    if (!name) return;
    const created = await createGroup({ name, color: newGroupColor });
    newGroupName = '';
    activePopover = 'none';
    selectedGroupId = created.id;
    await refreshData();
  }

  async function handleDeleteGroup(group: GroupDto): Promise<void> {
    await deleteGroup(group.id);
    if (selectedGroupId === group.id) selectedGroupId = null;
    await refreshData();
    showToast(`已移除分组「${group.name}」`);
  }

  async function handleRestoreFromArchive(note: NoteDto): Promise<void> {
    await setNoteArchived(note.id, false);
    await refreshData();
    showToast('已恢复到主清单');
  }

  function handleWindowKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      if (activePopover !== 'none') {
        activePopover = 'none';
      } else if (expandedNoteId !== null) {
        expandedNoteId = null;
      } else if (viewMode === 'archive') {
        viewMode = 'list';
      }
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<div
  class="drawer-viewport"
  class:is-left={drawerState.dockSide === 'left'}
  class:is-collapsed={drawerState.collapsed}
>
  {#if drawerState.collapsed}
    <!-- Sleek 6px vertical edge trigger handle strip -->
    <button
      type="button"
      class="edge-handle-strip"
      class:is-left={drawerState.dockSide === 'left'}
      class:is-right={drawerState.dockSide === 'right'}
      aria-label="展开 ZMemo 抽屉"
      onmouseenter={handleStripEnter}
      onmouseleave={handleStripLeave}
      onclick={handleStripClick}
    >
      <span class="edge-glow-bar" aria-hidden="true"></span>
      {#if totalActiveCount > 0}
        <span class="edge-unread-dot" aria-hidden="true"></span>
      {/if}
    </button>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      bind:this={shellEl}
      class="drawer-shell skin-surface"
      class:is-dropping={isDroppingText}
      onmouseenter={handleDrawerEnter}
      onmouseleave={handleDrawerLeave}
      onmousemove={handleShellMouseMove}
      ondragover={handleShellDragOver}
      ondragleave={handleShellDragLeave}
      ondrop={handleShellDrop}
    >
      <SkinDecorations
        skinId={resolvedSkin}
        customStickerDataUrl={settings.customStickerDataUrl}
        customStickerLabel={settings.customStickerLabel}
      />

      <!-- Compact Minimalist Header -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <header class="drawer-header" onmousedown={handleHeaderMouseDown}>
        <div class="header-brand" title="拖动调整位置">
          <svg
            class="drag-grip"
            viewBox="0 0 16 16"
            width="13"
            height="13"
            fill="currentColor"
            aria-hidden="true"
          >
            <path d={ICONS.grip} />
          </svg>
          <span class="brand-name">ZMemo</span>
          {#if totalActiveCount > 0}
            <span class="count-pill">{totalActiveCount}</span>
          {/if}
        </div>

        <div class="header-tools">
          <button
            type="button"
            class="tool-btn"
            title={drawerState.dockSide === 'right' ? '切换到左侧吸附' : '切换到右侧吸附'}
            onclick={() => void toggleDockSide()}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={drawerState.dockSide === 'right' ? ICONS.dockLeft : ICONS.dockRight} />
            </svg>
          </button>

          <button
            type="button"
            class="tool-btn"
            class:is-active={drawerState.pinned}
            title={drawerState.pinned ? '已钉住（移开不自动收起）' : '钉住抽屉（防自动收起）'}
            onclick={() => void togglePinned()}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.pin} />
            </svg>
          </button>

          <button
            type="button"
            class="tool-btn"
            class:is-active={activePopover === 'skins'}
            title="皮肤与贴纸工坊"
            onclick={() => {
              activePopover = activePopover === 'skins' ? 'none' : 'skins';
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.palette} />
            </svg>
          </button>

          <button
            type="button"
            class="tool-btn"
            class:is-active={viewMode === 'archive'}
            title={viewMode === 'archive' ? '返回主清单' : '历史归档与搜索'}
            onclick={() => {
              activePopover = 'none';
              viewMode = viewMode === 'archive' ? 'list' : 'archive';
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.archive} />
            </svg>
          </button>

          <button
            type="button"
            class="tool-btn"
            class:is-active={activePopover === 'settings'}
            title="偏好设置"
            onclick={() => {
              activePopover = activePopover === 'settings' ? 'none' : 'settings';
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={ICONS.settings} />
            </svg>
          </button>

          <button
            type="button"
            class="tool-btn"
            title="贴边收起"
            onclick={() => void collapseNow()}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
              <path d={drawerState.dockSide === 'right' ? ICONS.collapseRight : ICONS.collapseLeft} />
            </svg>
          </button>
        </div>
      </header>

      <!-- Header Mascot / Pixel HUD Accent -->
      <SkinHeaderAccent
        skinId={resolvedSkin}
        {celebrating}
        doneCount={totalDoneCount}
        totalCount={totalUnarchivedCount}
      />

      {#if viewMode === 'archive'}
        <ArchiveView
          {groups}
          refreshToken={archiveRefreshToken}
          onrestore={handleRestoreFromArchive}
          ondelete={handleDeleteNote}
          onclose={() => {
            viewMode = 'list';
          }}
        />
      {:else}
        <!-- Color-Dot Group Bar -->
        <div class="group-bar" role="tablist" aria-label="轻色点分组">
          <button
            type="button"
            role="tab"
            aria-selected={selectedGroupId === null}
            class="group-chip"
            class:is-active={selectedGroupId === null}
            onclick={() => {
              selectedGroupId = null;
            }}
          >
            全部
          </button>

          {#each groups as group (group.id)}
            <div
              class="group-chip-wrap"
              class:is-active={selectedGroupId === group.id}
            >
              <button
                type="button"
                role="tab"
                aria-selected={selectedGroupId === group.id}
                class="group-chip-btn"
                onclick={() => {
                  selectedGroupId = group.id;
                }}
              >
                <span class="group-dot" style={`background:${group.color}`}></span>
                <span class="group-name">{group.name}</span>
              </button>

              <span class="group-hover-ops">
                <button
                  type="button"
                  class="group-op-btn"
                  title={`撕出「${group.name}」为桌面便签`}
                  onclick={(e) => {
                    e.stopPropagation();
                    void handleTearOffGroup(group);
                  }}
                >
                  <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                    <path d={ICONS.tearOff} />
                  </svg>
                </button>
                <button
                  type="button"
                  class="group-op-btn is-danger"
                  title={`删除「${group.name}」分组`}
                  onclick={(e) => {
                    e.stopPropagation();
                    void handleDeleteGroup(group);
                  }}
                >
                  <svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
                    <path d={ICONS.close} />
                  </svg>
                </button>
              </span>
            </div>
          {/each}

          <button
            type="button"
            class="group-add-btn"
            class:is-active={activePopover === 'new-group'}
            title="新建色点分组"
            onclick={() => {
              activePopover = activePopover === 'new-group' ? 'none' : 'new-group';
            }}
          >
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              <path d={ICONS.plus} />
            </svg>
          </button>
        </div>

        {#if activePopover === 'new-group'}
          <div class="new-group-bar">
            <input
              type="text"
              class="new-group-input"
              maxlength="12"
              placeholder="新分组名称…"
              bind:value={newGroupName}
              onkeydown={(e) => {
                if (e.key === 'Enter' && !e.isComposing) {
                  e.preventDefault();
                  void handleCreateGroup();
                } else if (e.key === 'Escape') {
                  activePopover = 'none';
                }
              }}
            />
            <div class="color-dot-picker">
              {#each GROUP_COLOR_PRESETS as color (color)}
                <button
                  type="button"
                  class="color-dot-opt"
                  class:is-picked={newGroupColor === color}
                  style={`background:${color}`}
                  aria-label={`选择颜色 ${color}`}
                  onclick={() => {
                    newGroupColor = color;
                  }}
                ></button>
              {/each}
            </div>
            <button
              type="button"
              class="new-group-confirm"
              onclick={() => void handleCreateGroup()}
            >
              添加
            </button>
          </div>
        {/if}

        <!-- Zero-Friction Quick Input -->
        <div class="quick-compose">
          {#if resolvedSkin === 'cyber-neon'}
            <span class="compose-prefix" aria-hidden="true">&gt;_</span>
          {/if}
          <input
            bind:this={quickInputEl}
            type="text"
            class="quick-input"
            bind:value={quickInput}
            placeholder={selectedGroupId && groupMap.get(selectedGroupId)
              ? `记到「${groupMap.get(selectedGroupId)?.name}」，回车即存…`
              : '记一条备忘，回车即存（也可直接拖入文字）…'}
            oncompositionstart={() => {
              isComposingInput = true;
            }}
            oncompositionend={() => {
              isComposingInput = false;
            }}
            onkeydown={handleQuickKeydown}
          />
          {#if quickInput.trim()}
            <button
              type="button"
              class="quick-submit-btn"
              onclick={() => void submitQuickNote()}
            >
              ↵
            </button>
          {/if}
        </div>

        <!-- Todo List -->
        <main class="todo-list zm-scroll">
          {#if activeNotes.length === 0 && doneNotes.length === 0}
            <div class="empty-state">
              <div class="empty-title">此刻轻装上阵</div>
              <div class="empty-sub">在上方输入后回车，或直接把文字 / 链接拖进抽屉</div>
            </div>
          {:else}
            {#each activeNotes as note (note.id)}
              <TodoItem
                {note}
                group={note.groupId ? groupMap.get(note.groupId) : undefined}
                {groups}
                skinId={resolvedSkin}
                expanded={expandedNoteId === note.id}
                onexpand={(id) => {
                  expandedNoteId = id;
                }}
                ontoggle={(n) => void handleToggleDone(n)}
                onupdate={handleUpdateNote}
                ontearoff={(n) => void handleTearOffNote(n)}
                onpinmenubar={(n) => void handlePinMenubar(n)}
                onpintop={(n) => void handlePinTop(n)}
                ondelete={(n) => void handleDeleteNote(n)}
              />
            {/each}

            {#if doneNotes.length > 0}
              <section class="done-section">
                <button
                  type="button"
                  class="done-toggle-btn"
                  onclick={() => {
                    doneCollapsed = !doneCollapsed;
                  }}
                >
                  <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                    <path d={doneCollapsed ? ICONS.chevronRight : ICONS.chevronDown} />
                  </svg>
                  <span>已完成 ({doneNotes.length})</span>
                </button>

                {#if !doneCollapsed}
                  <div class="done-items">
                    {#each doneNotes as note (note.id)}
                      <TodoItem
                        {note}
                        group={note.groupId ? groupMap.get(note.groupId) : undefined}
                        {groups}
                        skinId={resolvedSkin}
                        expanded={expandedNoteId === note.id}
                        onexpand={(id) => {
                          expandedNoteId = id;
                        }}
                        ontoggle={(n) => void handleToggleDone(n)}
                        onupdate={handleUpdateNote}
                        ontearoff={(n) => void handleTearOffNote(n)}
                        onpinmenubar={(n) => void handlePinMenubar(n)}
                        onpintop={(n) => void handlePinTop(n)}
                        onarchive={(n) => void handleArchiveNote(n)}
                        ondelete={(n) => void handleDeleteNote(n)}
                      />
                    {/each}
                  </div>
                {/if}
              </section>
            {/if}
          {/if}
        </main>

        <!-- Cozy Minimal Footer -->
        <footer class="drawer-footer">
          {#if resolvedSkin === 'creamy-puppy'}
            <span class="footer-quote">{currentQuote}</span>
          {:else if resolvedSkin === 'cyber-neon'}
            <span class="footer-quote">LOCAL://WAL · READY [{totalActiveCount}]</span>
          {:else}
            <span class="footer-quote">
              {drawerState.pinned ? '已钉住 · 点击图钉恢复贴边自动收起' : '鼠标移开自动贴边收起'}
            </span>
          {/if}
          {#if runtimeKind === 'browser'}
            <button
              type="button"
              class="preview-collapse-btn"
              onclick={() => {
                void drawerSetPinned(false).then(() => drawerCollapse()).then((st) => {
                  drawerState = st;
                });
              }}
            >
              模拟收起
            </button>
          {/if}
        </footer>
      {/if}

      <!-- Skin Gallery Popover -->
      {#if activePopover === 'skins'}
        <SkinGalleryPopover
          {settings}
          onupdatesettings={handleUpdateSettings}
          onclose={() => {
            activePopover = 'none';
          }}
        />
      {/if}

      <!-- Settings Popover -->
      {#if activePopover === 'settings'}
        <SettingsPopover
          {settings}
          {syncStatus}
          onupdatesettings={handleUpdateSettings}
          onarchived={refreshData}
          onnotify={(msg) => showToast(msg)}
          onclose={() => {
            activePopover = 'none';
          }}
        />
      {/if}

      <!-- Drag-and-Drop Overlay -->
      {#if isDroppingText}
        <div class="drop-overlay" aria-hidden="true">
          <span>松手即可创建一条新备忘</span>
        </div>
      {/if}

      <!-- 2-Second Undo Toast -->
      {#if toast}
        <div class="toast-bar" role="status" aria-live="polite">
          <span class="toast-text">{toast.message}</span>
          {#if toast.undoLabel && toast.onUndo}
            <button
              type="button"
              class="toast-undo-btn"
              onclick={() => {
                const action = toast?.onUndo;
                toast = null;
                if (action) void action();
              }}
            >
              {toast.undoLabel}
            </button>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .drawer-viewport {
    width: 100%;
    height: 100%;
    display: flex;
    justify-content: flex-end;
    align-items: stretch;
  }

  .drawer-viewport.is-left {
    justify-content: flex-start;
  }

  /* Browser preview sizing so desktop-like proportions are visible outside Tauri */
  :global(html[data-runtime="browser"]) .drawer-viewport {
    padding: 20px 0;
    align-items: center;
  }

  :global(html[data-runtime="browser"]) .drawer-shell {
    width: 348px;
    height: 580px;
    max-height: 92vh;
  }

  :global(html[data-runtime="browser"]) .edge-handle-strip {
    height: 136px;
  }

  /* Collapsed 6px vertical edge handle strip */
  .edge-handle-strip {
    position: relative;
    width: 6px;
    height: 100%;
    padding: 0;
    border: 0;
    background: var(--edge-strip-bg);
    box-shadow: 0 0 12px var(--edge-strip-glow);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    outline: none;
    transition: width 140ms ease, box-shadow 140ms ease;
  }

  .edge-handle-strip.is-right {
    border-radius: 6px 0 0 6px;
  }

  .edge-handle-strip.is-left {
    border-radius: 0 6px 6px 0;
  }

  .edge-glow-bar {
    width: 2px;
    height: 36px;
    border-radius: 999px;
    background: var(--accent);
    opacity: 0.85;
  }

  .edge-unread-dot {
    position: absolute;
    top: 12px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 6px var(--edge-strip-glow);
  }

  /* Expanded drawer container */
  .drawer-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    position: relative;
  }

  .drawer-shell.is-dropping {
    border-color: var(--accent);
  }

  .drawer-header {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 10px 8px 12px;
    cursor: grab;
    flex-shrink: 0;
  }

  .drawer-header:active {
    cursor: grabbing;
  }

  .header-brand {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  .drag-grip {
    color: var(--text-muted);
    opacity: 0.72;
  }

  .brand-name {
    font-size: 13.5px;
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--text-primary);
  }

  .count-pill {
    font-size: 10px;
    font-weight: 600;
    padding: 0 5px;
    min-width: 17px;
    height: 16px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .header-tools {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .tool-btn {
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 120ms ease, color 120ms ease;
  }

  .tool-btn:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .tool-btn.is-active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  /* Group Bar */
  .group-bar {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 12px 6px;
    overflow-x: auto;
    scrollbar-width: none;
    flex-shrink: 0;
  }

  .group-bar::-webkit-scrollbar {
    display: none;
  }

  .group-chip,
  .group-chip-wrap {
    display: inline-flex;
    align-items: center;
    border-radius: 999px;
    border: 1px solid transparent;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 11.5px;
    flex-shrink: 0;
    transition: background-color 120ms ease, border-color 120ms ease;
  }

  .group-chip {
    padding: 3px 9px;
    cursor: pointer;
  }

  .group-chip.is-active,
  .group-chip-wrap.is-active {
    background: var(--bg-chip-active);
    border-color: var(--accent);
    color: var(--text-primary);
    font-weight: 500;
  }

  .group-chip-btn {
    border: 0;
    background: transparent;
    padding: 3px 8px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
    font-size: 11.5px;
  }

  .group-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .group-hover-ops {
    display: none;
    align-items: center;
    gap: 1px;
    padding-right: 4px;
  }

  .group-chip-wrap:hover .group-hover-ops,
  .group-chip-wrap:focus-within .group-hover-ops {
    display: inline-flex;
  }

  .group-op-btn {
    width: 17px;
    height: 17px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .group-op-btn:hover {
    background: var(--bg-card);
    color: var(--accent);
  }

  .group-op-btn.is-danger:hover {
    color: var(--danger);
  }

  .group-add-btn {
    width: 23px;
    height: 23px;
    padding: 0;
    border: 1px dashed var(--border-subtle);
    border-radius: 999px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
  }

  .group-add-btn:hover,
  .group-add-btn.is-active {
    border-color: var(--accent);
    color: var(--accent);
  }

  .new-group-bar {
    position: relative;
    z-index: 2;
    margin: 0 12px 6px;
    padding: 7px 8px;
    border-radius: 10px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .new-group-input {
    flex: 1;
    min-width: 110px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
    padding: 4px 7px;
    outline: none;
  }

  .color-dot-picker {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .color-dot-opt {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid transparent;
    padding: 0;
    cursor: pointer;
  }

  .color-dot-opt.is-picked {
    border-color: var(--text-primary);
    transform: scale(1.1);
  }

  .new-group-confirm {
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 11px;
    padding: 4px 9px;
    cursor: pointer;
  }

  /* Quick Input */
  .quick-compose {
    position: relative;
    z-index: 2;
    margin: 2px 12px 8px;
    padding: 0 8px 0 10px;
    border-radius: var(--radius-input);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    transition: border-color 140ms ease;
  }

  .quick-compose:focus-within {
    border-color: var(--accent);
  }

  .compose-prefix {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--accent);
  }

  .quick-input {
    flex: 1;
    min-width: 0;
    height: 34px;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-size: 12.5px;
    outline: none;
  }

  .quick-input::placeholder {
    color: var(--text-muted);
  }

  .quick-submit-btn {
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    width: 22px;
    height: 22px;
    font-size: 12px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  /* Todo List */
  .todo-list {
    position: relative;
    z-index: 2;
    flex: 1;
    min-height: 0;
    padding: 0 12px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .empty-state {
    margin: auto 0;
    padding: 28px 14px;
    text-align: center;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .empty-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .empty-sub {
    font-size: 11.5px;
    color: var(--text-muted);
    line-height: 1.5;
  }

  .done-section {
    margin-top: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .done-toggle-btn {
    align-self: flex-start;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: 11.5px;
    padding: 2px 4px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
  }

  .done-toggle-btn:hover {
    color: var(--text-secondary);
  }

  .done-items {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  /* Footer */
  .drawer-footer {
    position: relative;
    z-index: 2;
    padding: 6px 12px 8px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-shrink: 0;
  }

  .footer-quote {
    font-size: 11px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .preview-collapse-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 10px;
    padding: 2px 7px;
    cursor: pointer;
    flex-shrink: 0;
  }

  /* Drop Overlay */
  .drop-overlay {
    position: absolute;
    inset: 8px;
    z-index: 40;
    border-radius: 12px;
    border: 2px dashed var(--accent);
    background: var(--bg-popover);
    opacity: 0.94;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    font-weight: 600;
    color: var(--accent);
    pointer-events: none;
  }

  /* Undo Toast */
  .toast-bar {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 36px;
    z-index: 35;
    padding: 7px 11px;
    border-radius: 10px;
    background: var(--bg-popover);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12px;
    color: var(--text-primary);
  }

  .toast-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .toast-undo-btn {
    border: 0;
    border-radius: 6px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 11.5px;
    font-weight: 600;
    padding: 3px 8px;
    cursor: pointer;
    flex-shrink: 0;
  }
</style>
