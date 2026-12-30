<script lang="ts">
  import { ICONS } from '../../../lib/components/icons';
  import type { GroupDto, NoteDto } from '../../../lib/ipc/types';
  import type { ConcreteSkinId } from '../../../lib/skins/types';
  import {
    buildDefaultPaletteActions,
    filterCommandPalette,
    type CommandPaletteActionId,
    type CommandPaletteItem
  } from '../../../lib/utils/commandPalette';

  interface Props {
    open: boolean;
    notes: readonly NoteDto[];
    groups: readonly GroupDto[];
    isMac: boolean;
    currentSkinId: ConcreteSkinId;
    petVisible: boolean;
    clickThroughCount: number;
    clipboardShortcut?: string;
    clickThroughShortcut?: string;
    onselectnote: (noteId: string) => void;
    onrunaction: (actionId: CommandPaletteActionId, payload?: string) => void;
    onclose: () => void;
  }

  let {
    open,
    notes,
    groups,
    isMac,
    currentSkinId,
    petVisible,
    clickThroughCount,
    clipboardShortcut,
    clickThroughShortcut,
    onselectnote,
    onrunaction,
    onclose
  }: Props = $props();

  const KEYBOARD_ICON_PATH =
    'M2.5 4.2h11a1 1 0 0 1 1 1v5.6a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1V5.2a1 1 0 0 1 1-1Zm2 2.4h.01M7 6.6h.01M9.5 6.6h.01M12 6.6h.01M5.2 9.4h5.6';

  let query = $state('');
  let selectedIndex = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);
  let listEl = $state<HTMLDivElement | null>(null);

  const allActions = $derived.by(() => {
    if (!open) return [];
    return buildDefaultPaletteActions({
      isMac,
      currentSkinId,
      petVisible,
      clickThroughCount,
      clipboardShortcut,
      clickThroughShortcut
    });
  });

  const filtered = $derived.by(() => {
    if (!open) {
      return {
        actions: [],
        notes: [],
        skins: [],
        flat: [],
        totalMatchedNotes: 0
      };
    }
    return filterCommandPalette(query, allActions, notes, groups);
  });

  const activeIndex = $derived(
    filtered.flat.length === 0 ? -1 : Math.min(selectedIndex, filtered.flat.length - 1)
  );

  const activeDescendantId = $derived(
    activeIndex >= 0 ? `zm-cp-item-${activeIndex}` : undefined
  );

  const notesOffset = $derived(filtered.actions.length);
  const skinsOffset = $derived(filtered.actions.length + filtered.notes.length);

  $effect(() => {
    if (!open) return;
    query = '';
    selectedIndex = 0;
    queueMicrotask(() => {
      inputEl?.focus();
    });
  });

  function iconPathForAction(actionId: CommandPaletteActionId): string {
    switch (actionId) {
      case 'new-note':
        return ICONS.plus;
      case 'clipboard-capture':
        return ICONS.copy;
      case 'open-compose-sticky':
        return ICONS.pinCompose;
      case 'open-archive':
        return ICONS.archive;
      case 'open-trash':
        return ICONS.trash;
      case 'open-settings-shortcuts':
        return KEYBOARD_ICON_PATH;
      case 'open-settings':
        return ICONS.settings;
      case 'toggle-click-through':
        return ICONS.clickThrough;
      case 'restore-click-through':
        return ICONS.restore;
      case 'toggle-pet-visibility':
        return ICONS.paw;
      case 'open-pet-hub':
        return ICONS.star;
      case 'switch-skin':
        return ICONS.palette;
      case 'export-backup':
        return ICONS.download;
    }
  }

  function scrollItemIntoView(idx: number): void {
    const el = listEl?.querySelector<HTMLElement>(`[data-palette-index="${idx}"]`);
    el?.scrollIntoView({ block: 'nearest' });
  }

  function executeItem(item: CommandPaletteItem): void {
    onclose();
    if (item.kind === 'note') {
      onselectnote(item.noteId);
    } else {
      onrunaction(item.actionId, item.payload);
    }
  }

  function handleQueryInput(): void {
    selectedIndex = 0;
  }

  function clearQuery(): void {
    query = '';
    selectedIndex = 0;
    inputEl?.focus();
  }

  function handleScrimClick(event: MouseEvent): void {
    if (event.target === event.currentTarget) {
      onclose();
    }
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      onclose();
      return;
    }

    if (event.isComposing || event.keyCode === 229) {
      return;
    }

    const total = filtered.flat.length;

    if (event.key === 'ArrowDown') {
      event.preventDefault();
      if (total === 0) return;
      const next = activeIndex < 0 ? 0 : (activeIndex + 1) % total;
      selectedIndex = next;
      scrollItemIntoView(next);
      return;
    }

    if (event.key === 'ArrowUp') {
      event.preventDefault();
      if (total === 0) return;
      const next = activeIndex <= 0 ? total - 1 : activeIndex - 1;
      selectedIndex = next;
      scrollItemIntoView(next);
      return;
    }

    if (event.key === 'Enter') {
      event.preventDefault();
      event.stopPropagation();
      if (activeIndex >= 0 && activeIndex < total) {
        executeItem(filtered.flat[activeIndex]);
      }
    }
  }
</script>

{#if open}
  <div class="cp-scrim" role="presentation" onclick={handleScrimClick}>
    <div
      class="cp-dialog"
      role="dialog"
      aria-modal="true"
      aria-label="快捷命令面板"
      tabindex="-1"
      onkeydown={handleKeydown}
    >
      <div class="cp-search-bar">
        <span class="cp-search-icon" aria-hidden="true">
          <svg
            viewBox="0 0 16 16"
            width="14"
            height="14"
            fill="none"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <path d={ICONS.search} />
          </svg>
        </span>

        <input
          bind:this={inputEl}
          bind:value={query}
          oninput={handleQueryInput}
          type="text"
          class="cp-input"
          placeholder="搜索便签、命令或皮肤…"
          spellcheck="false"
          autocomplete="off"
          role="combobox"
          aria-expanded="true"
          aria-controls="zm-cp-listbox"
          aria-autocomplete="list"
          aria-activedescendant={activeDescendantId}
        />

        {#if query.length > 0}
          <button
            type="button"
            class="cp-clear-btn"
            onclick={clearQuery}
            aria-label="清空搜索"
          >
            <svg
              viewBox="0 0 16 16"
              width="12"
              height="12"
              fill="none"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
            >
              <path d={ICONS.close} />
            </svg>
          </button>
        {:else}
          <kbd class="cp-esc-kbd">Esc</kbd>
        {/if}
      </div>

      <div
        bind:this={listEl}
        id="zm-cp-listbox"
        class="cp-list zm-scroll"
        role="listbox"
        aria-label="命令与便签结果"
      >
        {#if filtered.flat.length === 0}
          <div class="cp-empty">
            <div class="cp-empty-title">未找到 “{query.trim()}” 相关结果</div>
            <div class="cp-empty-hint">试试搜索「皮肤」「快捷键」「回收站」或便签关键词</div>
          </div>
        {:else}
          {#if filtered.actions.length > 0}
            <div class="cp-section-label">快捷命令</div>
            {#each filtered.actions as item, i (item.id)}
              {@const idx = i}
              <button
                id={`zm-cp-item-${idx}`}
                type="button"
                role="option"
                aria-selected={activeIndex === idx}
                data-palette-index={idx}
                class="cp-row"
                class:is-active={activeIndex === idx}
                onmouseenter={() => {
                  selectedIndex = idx;
                }}
                onclick={() => executeItem(item)}
              >
                <span class="cp-row-icon" aria-hidden="true">
                  <svg
                    viewBox="0 0 16 16"
                    width="14"
                    height="14"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.5"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                  >
                    <path d={iconPathForAction(item.actionId)} />
                  </svg>
                </span>
                <span class="cp-row-body">
                  <span class="cp-row-title">{item.title}</span>
                  {#if item.subtitle}
                    <span class="cp-row-sub">{item.subtitle}</span>
                  {/if}
                </span>
                <span class="cp-row-meta">
                  {#if item.badge}
                    <span class="cp-pill">{item.badge}</span>
                  {/if}
                  {#if item.shortcutHint}
                    <kbd class="cp-kbd">{item.shortcutHint}</kbd>
                  {/if}
                </span>
              </button>
            {/each}
          {/if}

          {#if filtered.notes.length > 0}
            <div class="cp-section-label">
              <span>{query.trim() ? '匹配便签' : '最近便签'}</span>
            </div>
            {#each filtered.notes as item, i (item.id)}
              {@const idx = notesOffset + i}
              <button
                id={`zm-cp-item-${idx}`}
                type="button"
                role="option"
                aria-selected={activeIndex === idx}
                data-palette-index={idx}
                data-privacy-masked={item.isPrivate ? 'true' : 'false'}
                class="cp-row"
                class:is-active={activeIndex === idx}
                class:is-done-note={item.isDone}
                class:is-private-note={item.isPrivate}
                onmouseenter={() => {
                  selectedIndex = idx;
                }}
                onclick={() => executeItem(item)}
              >
                <span class="cp-note-indicator" aria-hidden="true">
                  {#if item.isDone}
                    <svg
                      viewBox="0 0 12 12"
                      width="11"
                      height="11"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="1.7"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    >
                      <path d="M2.4 6.2 4.9 8.7 9.6 3.5" />
                    </svg>
                  {:else}
                    <span
                      class="cp-note-dot"
                      style:background={item.groupColor || 'var(--accent)'}
                    ></span>
                  {/if}
                </span>
                <span class="cp-row-body">
                  <span class="cp-row-title" class:is-done-title={item.isDone}>{item.title}</span>
                  {#if item.snippet}
                    <span class="cp-row-sub">{item.snippet}</span>
                  {/if}
                </span>
                <span class="cp-row-meta">
                  {#if item.isPrivate}
                    <span class="cp-pill is-private">隐私</span>
                  {/if}
                  {#if item.isOverdue}
                    <span class="cp-pill is-danger">已过期</span>
                  {/if}
                  {#if item.isPinned}
                    <span class="cp-pill is-accent">置顶</span>
                  {/if}
                  {#if item.groupName}
                    <span class="cp-pill cp-group-pill">{item.groupName}</span>
                  {/if}
                  {#if item.isDone}
                    <span class="cp-pill">已完成</span>
                  {/if}
                </span>
              </button>
            {/each}
          {/if}

          {#if filtered.skins.length > 0}
            <div class="cp-section-label">切换皮肤</div>
            {#each filtered.skins as item, i (item.id)}
              {@const idx = skinsOffset + i}
              <button
                id={`zm-cp-item-${idx}`}
                type="button"
                role="option"
                aria-selected={activeIndex === idx}
                data-palette-index={idx}
                class="cp-row"
                class:is-active={activeIndex === idx}
                onmouseenter={() => {
                  selectedIndex = idx;
                }}
                onclick={() => executeItem(item)}
              >
                <span class="cp-row-icon" aria-hidden="true">
                  <svg
                    viewBox="0 0 16 16"
                    width="14"
                    height="14"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.5"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                  >
                    <path d={ICONS.palette} />
                  </svg>
                </span>
                <span class="cp-row-body">
                  <span class="cp-row-title">{item.title}</span>
                  {#if item.subtitle}
                    <span class="cp-row-sub">{item.subtitle}</span>
                  {/if}
                </span>
                <span class="cp-row-meta">
                  {#if item.badge}
                    <span class="cp-pill is-accent">{item.badge}</span>
                  {/if}
                </span>
              </button>
            {/each}
          {/if}
        {/if}
      </div>

      <div class="cp-footer">
        <span class="cp-footer-hints">↑↓ 选择 · ↵ 执行 · Esc 关闭</span>
        {#if filtered.totalMatchedNotes > filtered.notes.length}
          <span class="cp-footer-count">
            显示前 {filtered.notes.length} / 共 {filtered.totalMatchedNotes} 条
          </span>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .cp-scrim {
    position: absolute;
    inset: 0;
    z-index: 120;
    background: rgba(15, 23, 42, 0.34);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 18px 0;
  }

  .cp-dialog {
    width: calc(100% - 20px);
    max-width: 328px;
    max-height: min(440px, calc(100% - 36px));
    background: var(--bg-popover, var(--surface-solid, #fcfcfe));
    border: 1px solid var(--border-outer, var(--border-subtle));
    border-radius: var(--radius-card, 12px);
    box-shadow: var(--shadow-popover, 0 12px 32px rgba(15, 23, 42, 0.22));
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    outline: none;
  }

  .cp-search-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 11px;
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .cp-search-icon {
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .cp-input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--zm-font-input, 13px);
    line-height: 1.35;
    outline: none;
    padding: 0;
  }

  .cp-input::placeholder {
    color: var(--text-muted);
  }

  .cp-clear-btn {
    width: 20px;
    height: 20px;
    border: 0;
    border-radius: 5px;
    background: var(--bg-chip);
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    padding: 0;
  }

  .cp-clear-btn:hover {
    color: var(--text-primary);
    background: var(--bg-chip-active);
  }

  .cp-esc-kbd,
  .cp-kbd {
    font-family: inherit;
    font-size: 10px;
    line-height: 1;
    padding: 3px 5px;
    border-radius: 5px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-muted);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .cp-list {
    flex: 1;
    min-height: 0;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .cp-section-label {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-muted);
    letter-spacing: 0.02em;
    padding: 6px 8px 3px;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .cp-section-label:first-child {
    padding-top: 2px;
  }

  .cp-row {
    width: 100%;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-primary);
    padding: 7px 8px;
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    cursor: pointer;
    transition: background-color 90ms ease;
  }

  .cp-row.is-active {
    background: var(--bg-chip-active, var(--accent-soft));
    box-shadow: inset 2px 0 0 var(--accent);
  }

  .cp-row-icon,
  .cp-note-indicator {
    width: 20px;
    height: 20px;
    border-radius: 6px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .cp-row.is-active .cp-row-icon {
    color: var(--accent);
  }

  .cp-note-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    display: inline-block;
    flex-shrink: 0;
  }

  .cp-row-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .cp-row-title {
    font-size: var(--zm-font-title, 12.5px);
    font-weight: 500;
    line-height: 1.3;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cp-row-title.is-done-title {
    color: var(--text-muted);
    text-decoration: line-through;
  }

  .cp-row.is-done-note .cp-note-indicator {
    color: var(--text-muted);
  }

  .cp-row-sub {
    font-size: var(--zm-font-meta, 10.5px);
    line-height: 1.25;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cp-row-meta {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
    max-width: 112px;
  }

  .cp-pill {
    font-size: 10px;
    line-height: 1;
    padding: 3px 5px;
    border-radius: 5px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .cp-pill.is-accent {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .cp-pill.is-danger {
    color: var(--danger);
    font-weight: 600;
  }

  .cp-pill.is-private {
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
    font-weight: 500;
  }

  .cp-row.is-private-note .cp-row-title {
    color: var(--text-secondary);
  }

  .cp-group-pill {
    max-width: 56px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cp-empty {
    padding: 26px 14px;
    text-align: center;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .cp-empty-title {
    font-size: 12.5px;
    font-weight: 500;
    color: var(--text-primary);
    word-break: break-word;
  }

  .cp-empty-hint {
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.4;
  }

  .cp-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 11px;
    border-top: 1px solid var(--border-subtle);
    font-size: 10.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .cp-footer-hints {
    white-space: nowrap;
  }

  .cp-footer-count {
    white-space: nowrap;
    color: var(--text-secondary);
  }

  @media (prefers-reduced-motion: reduce) {
    .cp-row {
      transition: none;
    }
  }
</style>
