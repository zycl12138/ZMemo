<script lang="ts">
  import SkinDecorations from '../../lib/components/SkinDecorations.svelte';
  import SkinHeaderAccent from '../../lib/components/SkinHeaderAccent.svelte';
  import TodoCheckbox from '../../lib/components/TodoCheckbox.svelte';
  import { ICONS } from '../../lib/components/icons';
  import {
    closeStickyWindow,
    createNote,
    getCurrentWindowLabel,
    getSettings,
    getStickyWindow,
    isTauriRuntime,
    listGroups,
    listNotes,
    onNotesChanged,
    onSettingsChanged,
    onStickySleep,
    setStickyAlwaysOnTop,
    setStickySkin,
    startStickyDrag,
    toggleNoteDone,
    updateNote
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    GroupDto,
    NoteDto,
    StickyWindowDto,
    UnlistenFn
  } from '../../lib/ipc/types';
  import { SKIN_MANIFESTS, applySkinAttributes, resolveSkinId } from '../../lib/skins/registry';
  import { playSkinSound } from '../../lib/skins/sound';
  import PetCompanion from '../../lib/pet/PetCompanion.svelte';
  import { emitPet } from '../../lib/pet/bus';
  import { formatShortDateTime } from '../../lib/utils/format';

  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';
  const stickyId =
    typeof window !== 'undefined'
      ? new URLSearchParams(window.location.search).get('id') ?? ''
      : '';
  const windowLabel = getCurrentWindowLabel();

  let sticky = $state<StickyWindowDto | null>(null);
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
    petInteractive: true
  });

  let groups = $state<GroupDto[]>([]);
  let noteItem = $state<NoteDto | null>(null);
  let groupNotes = $state<NoteDto[]>([]);
  let loading = $state(true);
  let skinPickerOpen = $state(false);
  let celebrating = $state(false);
  let quickAdd = $state('');
  let isComposing = $state(false);

  // Local editable drafts for single-note sticky mode
  let draftTitle = $state('');
  let draftContent = $state('');
  let noteEditing = $state(false);

  // Sleep & focus state for 0% idle CPU
  let remoteSleeping = $state(false);
  let windowBlurred = $state(typeof document !== 'undefined' ? !document.hasFocus() : false);
  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);

  let cardEl = $state<HTMLDivElement | null>(null);
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let celebrateTimer: ReturnType<typeof setTimeout> | null = null;
  let spotlightRaf: number | null = null;

  const isSleeping = $derived(remoteSleeping || windowBlurred || docHidden);
  const effectiveSkinSetting = $derived(sticky?.skinId ?? settings.skinId);
  const resolvedSkin = $derived(resolveSkinId(effectiveSkinSetting, settings.resolvedPlatform));
  const petSettingsView = $derived(
    settings as AppSettingsDto & { petId?: string; petInteractive?: boolean }
  );
  const stickyPetId = $derived(petSettingsView.petId ?? 'auto');
  const stickyPetInteractive = $derived(petSettingsView.petInteractive ?? true);

  const targetGroup = $derived.by(() => {
    if (!sticky) return undefined;
    if (sticky.targetType === 'group') {
      return groups.find((g) => g.id === sticky?.targetId);
    }
    if (noteItem?.groupId) {
      return groups.find((g) => g.id === noteItem?.groupId);
    }
    return undefined;
  });

  const sortedGroupNotes = $derived.by(() =>
    [...groupNotes].sort((a, b) => {
      if (a.isDone !== b.isDone) return a.isDone ? 1 : -1;
      if (a.isPinned !== b.isPinned) return a.isPinned ? -1 : 1;
      return b.updatedAt - a.updatedAt;
    })
  );

  const doneCount = $derived(
    sticky?.targetType === 'group'
      ? groupNotes.filter((n) => n.isDone).length
      : noteItem?.isDone
        ? 1
        : 0
  );
  const totalCount = $derived(
    sticky?.targetType === 'group' ? groupNotes.length : noteItem ? 1 : 0
  );

  // Sync skin & zero-CPU sleep attributes onto <html>
  $effect(() => {
    if (typeof document === 'undefined') return;
    applySkinAttributes(document.documentElement, {
      skinId: resolvedSkin,
      sleeping: isSleeping,
      runtime: runtimeKind
    });
    if (isSleeping && spotlightRaf !== null) {
      cancelAnimationFrame(spotlightRaf);
      spotlightRaf = null;
    }
  });

  async function refreshContent(): Promise<void> {
    if (!sticky) return;
    groups = await listGroups();

    if (sticky.targetType === 'note') {
      const all = await listNotes({ includeArchived: true });
      const found = all.find((n) => n.id === sticky?.targetId) ?? null;
      noteItem = found;
      if (found && !noteEditing) {
        draftTitle = found.title;
        draftContent = found.content;
      }
    } else {
      const items = await listNotes({
        groupId: sticky.targetId,
        includeArchived: false
      });
      groupNotes = items;
    }
  }

  $effect(() => {
    let active = true;
    const unlisteners: UnlistenFn[] = [];

    const onBlur = (): void => {
      windowBlurred = true;
      skinPickerOpen = false;
    };
    const onFocus = (): void => {
      windowBlurred = false;
    };
    const onVisibility = (): void => {
      docHidden = document.hidden;
    };

    window.addEventListener('blur', onBlur);
    window.addEventListener('focus', onFocus);
    document.addEventListener('visibilitychange', onVisibility);

    void (async () => {
      try {
        const [initialSettings, loadedSticky] = await Promise.all([
          getSettings(),
          stickyId ? getStickyWindow(stickyId) : Promise.resolve(null)
        ]);
        if (!active) return;
        settings = initialSettings;
        sticky = loadedSticky;
        if (loadedSticky) {
          await refreshContent();
        }

        const u1 = await onNotesChanged(() => {
          void refreshContent();
        });
        const u2 = await onSettingsChanged((nextSettings) => {
          settings = nextSettings;
        });
        const u3 = await onStickySleep((evt) => {
          if (!evt.label || evt.label === windowLabel || evt.label === `sticky-${stickyId}`) {
            remoteSleeping = evt.sleeping;
          }
        });

        if (!active) {
          u1();
          u2();
          u3();
        } else {
          unlisteners.push(u1, u2, u3);
        }
      } finally {
        if (active) loading = false;
      }
    })();

    return () => {
      active = false;
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('focus', onFocus);
      document.removeEventListener('visibilitychange', onVisibility);
      unlisteners.forEach((fn) => fn());
      if (saveTimer) clearTimeout(saveTimer);
      if (celebrateTimer) clearTimeout(celebrateTimer);
      if (spotlightRaf !== null) cancelAnimationFrame(spotlightRaf);
    };
  });

  function triggerCelebration(): void {
    if (isSleeping) return;
    celebrating = true;
    if (celebrateTimer) clearTimeout(celebrateTimer);
    celebrateTimer = setTimeout(() => {
      celebrating = false;
    }, 900);
  }

  function handleToolbarMouseDown(event: MouseEvent): void {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('button, input, textarea')) return;
    void startStickyDrag();
  }

  function handleCardMouseMove(event: MouseEvent): void {
    if (resolvedSkin !== 'aurora-glass' || isSleeping || !cardEl) return;
    const x = event.clientX;
    const y = event.clientY;
    if (spotlightRaf !== null) return;
    spotlightRaf = requestAnimationFrame(() => {
      spotlightRaf = null;
      if (isSleeping || !cardEl) return;
      const rect = cardEl.getBoundingClientRect();
      cardEl.style.setProperty('--mx', `${Math.round(x - rect.left)}px`);
      cardEl.style.setProperty('--my', `${Math.round(y - rect.top)}px`);
    });
  }

  async function flushSingleNoteEdits(): Promise<void> {
    if (!noteItem) return;
    const cleanTitle = draftTitle.trim() || noteItem.title;
    if (cleanTitle === noteItem.title && draftContent === noteItem.content) return;
    noteItem = await updateNote({
      id: noteItem.id,
      title: cleanTitle,
      content: draftContent
    });
  }

  function scheduleSingleNoteSave(): void {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      void flushSingleNoteEdits();
    }, 450);
  }

  async function handleToggle(note: NoteDto): Promise<void> {
    const updated = await toggleNoteDone(note.id);
    if (updated.isDone) {
      triggerCelebration();
      emitPet({ type: 'note-completed', remaining: Math.max(0, totalCount - doneCount - 1) });
      if (settings.soundEnabled) playSkinSound(resolvedSkin, 'check');
    } else if (settings.soundEnabled) {
      playSkinSound(resolvedSkin, 'uncheck');
    }
    await refreshContent();
  }

  async function handleQuickAddGroupNote(): Promise<void> {
    if (!sticky || sticky.targetType !== 'group') return;
    const title = quickAdd.trim();
    if (!title) return;
    quickAdd = '';
    await createNote({
      title,
      groupId: sticky.targetId
    });
    if (settings.soundEnabled) playSkinSound(resolvedSkin, 'create');
    await refreshContent();
  }

  async function handleSelectSkin(skinId: string | null): Promise<void> {
    if (!sticky) return;
    sticky = await setStickySkin(sticky.id, skinId);
    skinPickerOpen = false;
  }

  async function handleToggleOnTop(): Promise<void> {
    if (!sticky) return;
    sticky = await setStickyAlwaysOnTop(sticky.id, !sticky.alwaysOnTop);
  }

  async function handleCloseSticky(): Promise<void> {
    if (!sticky) return;
    if (saveTimer) {
      clearTimeout(saveTimer);
      await flushSingleNoteEdits();
    }
    await closeStickyWindow(sticky.id);
  }
</script>

<div class="sticky-viewport">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={cardEl}
    class="sticky-card skin-surface"
    onmousemove={handleCardMouseMove}
  >
    <SkinDecorations
      skinId={resolvedSkin}
      customStickerDataUrl={settings.customStickerDataUrl}
      customStickerLabel={settings.customStickerLabel}
      compact={true}
    />

    <!-- Hover Mini Toolbar -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <header class="sticky-toolbar" onmousedown={handleToolbarMouseDown}>
      <div class="toolbar-left" title="拖动便签">
        <svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor" class="grip-icon" aria-hidden="true">
          <path d={ICONS.grip} />
        </svg>
        {#if targetGroup}
          <span class="group-pill">
            <span class="group-dot" style={`background:${targetGroup.color}`}></span>
            <span class="group-text">{targetGroup.name}</span>
          </span>
        {:else}
          <span class="sticky-label">便签</span>
        {/if}
      </div>

      <div class="toolbar-actions" class:is-visible={skinPickerOpen}>
        <button
          type="button"
          class="mini-tool"
          class:is-active={skinPickerOpen}
          title="独立切换此便签皮肤"
          onclick={() => {
            skinPickerOpen = !skinPickerOpen;
          }}
        >
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
            <path d={ICONS.palette} />
          </svg>
        </button>

        <button
          type="button"
          class="mini-tool"
          class:is-active={Boolean(sticky?.alwaysOnTop)}
          title={sticky?.alwaysOnTop ? '取消窗口置顶' : '窗口置顶'}
          onclick={() => void handleToggleOnTop()}
        >
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <path d={ICONS.pin} />
          </svg>
        </button>

        <button
          type="button"
          class="mini-tool is-close"
          title="收回抽屉"
          onclick={() => void handleCloseSticky()}
        >
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
            <path d={ICONS.close} />
          </svg>
        </button>
      </div>
    </header>

    <SkinHeaderAccent
      skinId={resolvedSkin}
      {celebrating}
      {doneCount}
      {totalCount}
      compact={true}
    />

    <!-- Independent Per-Sticky Skin Picker -->
    {#if skinPickerOpen && sticky}
      <div class="skin-mini-popover zm-scroll" role="menu" aria-label="选择便签皮肤">
        <button
          type="button"
          class="skin-opt"
          class:is-selected={sticky.skinId === null}
          onclick={() => void handleSelectSkin(null)}
        >
          <span class="opt-swatch is-auto"></span>
          <span>跟随全局皮肤</span>
        </button>
        {#each SKIN_MANIFESTS as skin (skin.id)}
          <button
            type="button"
            class="skin-opt"
            class:is-selected={sticky.skinId === skin.id}
            onclick={() => void handleSelectSkin(skin.id)}
          >
            <span class="opt-swatch" style={`background:${skin.swatches[1]}`}></span>
            <span>{skin.name}</span>
          </button>
        {/each}
      </div>
    {/if}

    <!-- Body -->
    <main class="sticky-body zm-scroll">
      {#if loading}
        <div class="sticky-empty">加载便签…</div>
      {:else if !sticky}
        <div class="sticky-empty">未找到对应便签（缺少或无效的 ?id 参数）</div>
      {:else if sticky.targetType === 'note'}
        {#if !noteItem}
          <div class="sticky-empty">该备忘已删除</div>
        {:else}
          <div class="single-note-wrap">
            <div class="single-note-head">
              <TodoCheckbox
                checked={noteItem.isDone}
                skinId={resolvedSkin}
                ontoggle={() => {
                  if (noteItem) void handleToggle(noteItem);
                }}
              />
              <input
                type="text"
                class="single-title-input"
                class:is-done={noteItem.isDone}
                bind:value={draftTitle}
                placeholder="输入标题…"
                onfocus={() => {
                  noteEditing = true;
                }}
                oninput={scheduleSingleNoteSave}
                onblur={() => {
                  noteEditing = false;
                  void flushSingleNoteEdits();
                }}
              />
            </div>

            {#if noteItem.remindAt}
              <div class="single-remind-chip">
                提醒：{formatShortDateTime(noteItem.remindAt)}
              </div>
            {/if}

            <textarea
              class="single-content-area zm-scroll"
              bind:value={draftContent}
              placeholder="在这里随手记下细节、草稿或链接，自动同步回主抽屉…"
              onfocus={() => {
                noteEditing = true;
              }}
              oninput={scheduleSingleNoteSave}
              onblur={() => {
                noteEditing = false;
                void flushSingleNoteEdits();
              }}
            ></textarea>
          </div>
        {/if}
      {:else}
        <!-- Compact Group Checklist Mode -->
        <div class="group-sticky-wrap">
          <input
            type="text"
            class="group-quick-input"
            bind:value={quickAdd}
            placeholder="快速新增一条，回车即存…"
            oncompositionstart={() => {
              isComposing = true;
            }}
            oncompositionend={() => {
              isComposing = false;
            }}
            onkeydown={(e) => {
              if (e.key === 'Enter' && !e.isComposing && !isComposing) {
                e.preventDefault();
                void handleQuickAddGroupNote();
              }
            }}
          />

          {#if sortedGroupNotes.length === 0}
            <div class="sticky-empty">此分组暂无条目</div>
          {:else}
            <div class="group-checklist">
              {#each sortedGroupNotes as item (item.id)}
                <div class="group-row todo-card" class:is-done={item.isDone}>
                  <TodoCheckbox
                    checked={item.isDone}
                    skinId={resolvedSkin}
                    ontoggle={() => void handleToggle(item)}
                  />
                  <span class="todo-title-text group-row-text" class:is-done={item.isDone}>
                    {item.title}
                  </span>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </main>

    <PetCompanion
      petId={stickyPetId}
      skinId={resolvedSkin}
      context="sticky"
      interactive={stickyPetInteractive}
      sleeping={isSleeping}
    />
  </div>
</div>

<style>
  .sticky-viewport {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: stretch;
    justify-content: stretch;
  }

  :global(html[data-runtime="browser"]) .sticky-viewport {
    padding: 16px;
    align-items: center;
    justify-content: center;
  }

  :global(html[data-runtime="browser"]) .sticky-card {
    width: 280px;
    height: 320px;
  }

  .sticky-card {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    position: relative;
  }

  .sticky-toolbar {
    position: relative;
    z-index: 4;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 7px 8px 6px 10px;
    cursor: grab;
    flex-shrink: 0;
  }

  .sticky-toolbar:active {
    cursor: grabbing;
  }

  .toolbar-left {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  .grip-icon {
    color: var(--text-muted);
    opacity: 0.7;
    flex-shrink: 0;
  }

  .group-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-primary);
    min-width: 0;
  }

  .group-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .group-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sticky-label {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .toolbar-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    opacity: 0.4;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .sticky-card:hover .toolbar-actions,
  .sticky-card:focus-within .toolbar-actions,
  .toolbar-actions.is-visible {
    opacity: 1;
  }

  .mini-tool {
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .mini-tool:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .mini-tool.is-active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .mini-tool.is-close:hover {
    background: rgba(229, 72, 77, 0.14);
    color: var(--danger);
  }

  .skin-mini-popover {
    position: absolute;
    top: 34px;
    right: 8px;
    width: 158px;
    max-height: 215px;
    z-index: 25;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(24px);
    backdrop-filter: blur(24px);
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    box-shadow: var(--shadow-popover);
    padding: 5px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .skin-opt {
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 11.5px;
    padding: 5px 7px;
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    text-align: left;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .skin-opt:hover {
    background: var(--bg-chip);
  }

  .skin-opt.is-selected {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .opt-swatch {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
    border: 1px solid rgba(0, 0, 0, 0.14);
  }

  .opt-swatch.is-auto {
    background: linear-gradient(135deg, #f5f6fa 50%, #1e2028 50%);
  }

  .sticky-body {
    position: relative;
    z-index: 2;
    flex: 1;
    min-height: 0;
    padding: 4px 10px 10px;
    display: flex;
    flex-direction: column;
  }

  .sticky-empty {
    margin: auto;
    font-size: 12px;
    color: var(--text-muted);
    text-align: center;
    padding: 16px 8px;
  }

  /* Single Note Mode */
  .single-note-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .single-note-head {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .single-title-input {
    flex: 1;
    min-width: 0;
    border: 0;
    border-bottom: 1px solid transparent;
    background: transparent;
    color: var(--text-primary);
    font-size: 13.5px;
    font-weight: 600;
    padding: 2px 0;
    outline: none;
  }

  .single-title-input:focus {
    border-bottom-color: var(--accent);
  }

  .single-title-input.is-done {
    color: var(--text-muted);
    text-decoration: line-through;
  }

  .single-remind-chip {
    align-self: flex-start;
    font-size: 10.5px;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .single-content-area {
    flex: 1;
    min-height: 0;
    width: 100%;
    border: 0;
    resize: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 12.5px;
    line-height: 1.55;
    padding: 2px 0;
    outline: none;
  }

  .single-content-area::placeholder {
    color: var(--text-muted);
  }

  /* Group Checklist Mode */
  .group-sticky-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .group-quick-input {
    width: 100%;
    height: 30px;
    border: 1px solid var(--input-border-idle, transparent);
    border-radius: var(--radius-input);
    background: var(--input-bg-idle, transparent);
    color: var(--text-primary);
    font-size: 12px;
    padding: 0 9px;
    outline: none;
    flex-shrink: 0;
    transition: background-color 160ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 160ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-quick-input:hover {
    background: var(--row-bg-hover, var(--bg-chip, rgba(15, 23, 42, 0.045)));
  }

  .group-quick-input:focus {
    background: var(--bg-input);
    border-color: var(--border-subtle);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .group-checklist {
    display: flex;
    flex-direction: column;
    gap: var(--row-gap, 0px);
  }

  .group-row {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 7px;
    padding: var(--row-padding, 7px 8px);
    border-radius: var(--row-radius, 8px);
    background: var(--row-bg, transparent);
    border: 1px var(--row-border-style, solid) var(--row-border, transparent);
    box-shadow: var(--row-shadow, none);
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .group-row:hover {
    background: var(--row-bg-hover, var(--bg-chip, rgba(15, 23, 42, 0.045)));
  }

  .todo-card + :global(.todo-card::after) {
    content: '';
    position: absolute;
    top: 0;
    left: 8px;
    right: 8px;
    height: 1px;
    background: var(--row-divider, var(--border-subtle, rgba(15, 23, 42, 0.07)));
    pointer-events: none;
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .todo-card + .todo-card:hover::after,
  .todo-card:hover + .todo-card::after,
  .todo-card + .todo-card:focus-within::after,
  .todo-card:focus-within + .todo-card::after {
    opacity: 0;
  }

  .group-row.is-done {
    opacity: 0.72;
  }

  .group-row-text {
    font-size: 12.5px;
    line-height: 1.4;
    color: var(--text-primary);
  }

  @media (prefers-reduced-motion: reduce) {
    .toolbar-actions,
    .mini-tool,
    .skin-opt,
    .group-quick-input,
    .group-row,
    .todo-card + :global(.todo-card::after) {
      transition-duration: 0ms;
    }
  }
</style>
