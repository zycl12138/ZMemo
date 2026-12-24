<script module lang="ts">
  const TEAROFF_TIP_STORAGE_KEY = 'zmemo.tip.tearoff.v1';
  let tearoffTipFallbackSeen = false;

  function hasSeenTearoffTip(): boolean {
    if (typeof window !== 'undefined') {
      try {
        return window.localStorage.getItem(TEAROFF_TIP_STORAGE_KEY) !== null;
      } catch {
        return tearoffTipFallbackSeen;
      }
    }
    return tearoffTipFallbackSeen;
  }

  function markTearoffTipSeen(): void {
    tearoffTipFallbackSeen = true;
    if (typeof window !== 'undefined') {
      try {
        window.localStorage.setItem(TEAROFF_TIP_STORAGE_KEY, '1');
      } catch {
        // Ignore restricted storage errors
      }
    }
  }
</script>

<script lang="ts">
  import DateTimePicker, {
    buildRemindPresets,
    formatLocalDateInput
  } from '../../../lib/components/DateTimePicker.svelte';
  import RichNoteEditor from '../../../lib/components/RichNoteEditor.svelte';
  import TodoCheckbox from '../../../lib/components/TodoCheckbox.svelte';
  import { ICONS } from '../../../lib/components/icons';
  import type { GroupDto, NoteDto, UpdateNoteInput } from '../../../lib/ipc/types';
  import type { ConcreteSkinId } from '../../../lib/skins/types';
  import {
    formatRecordedAtLabel,
    formatShortDateTime,
    fromDatetimeLocalValue,
    isCrossDayNote,
    toDatetimeLocalValue
  } from '../../../lib/utils/format';
  import { richHtmlToPlainText } from '../../../lib/utils/richtext';

  interface Props {
    note: NoteDto;
    group?: GroupDto;
    groups: GroupDto[];
    skinId: ConcreteSkinId;
    expanded: boolean;
    nowTick?: number;
    onexpand: (id: string | null) => void;
    ontoggle: (note: NoteDto) => void;
    onupdate: (input: UpdateNoteInput) => Promise<void>;
    ontearoff: (note: NoteDto) => void;
    onpinmenubar: (note: NoteDto) => void;
    onpintop: (note: NoteDto) => void;
    onarchive?: (note: NoteDto) => void;
    ondelete: (note: NoteDto) => void;
    onrowhover?: (rowEl: HTMLElement) => void;
    ondirtychange?: (dirty: boolean) => void;
    suppressTearoffTip?: boolean;
    onboardingMode?: 'none' | 'checkbox' | 'tearoff';
  }

  let {
    note,
    group,
    groups,
    skinId,
    expanded,
    nowTick,
    onexpand,
    ontoggle,
    onupdate,
    ontearoff,
    onpinmenubar,
    onpintop,
    onarchive,
    ondelete,
    onrowhover,
    ondirtychange,
    suppressTearoffTip = false,
    onboardingMode = 'none'
  }: Props = $props();

  let draftTitle = $state('');
  let draftContent = $state('');
  let draftGroupId = $state('');
  let draftRemind = $state('');
  let remindCheckNow = $state(Date.now());
  let saving = $state(false);
  let rowEl = $state<HTMLDivElement | null>(null);
  let showTearoffTip = $state(false);
  let tearoffTipTimer: ReturnType<typeof setTimeout> | null = null;
  let wasExpanded = false;
  let draftSyncedNoteId = '';

  $effect(() => {
    return () => {
      if (tearoffTipTimer) {
        clearTimeout(tearoffTipTimer);
        tearoffTipTimer = null;
      }
    };
  });

  function dismissTearoffTip(): void {
    showTearoffTip = false;
    if (tearoffTipTimer) {
      clearTimeout(tearoffTipTimer);
      tearoffTipTimer = null;
    }
  }

  function handleRowMouseEnter(): void {
    if (rowEl && onrowhover) {
      onrowhover(rowEl);
    }
    if (!suppressTearoffTip && !hasSeenTearoffTip()) {
      markTearoffTipSeen();
      showTearoffTip = true;
      if (tearoffTipTimer) clearTimeout(tearoffTipTimer);
      tearoffTipTimer = setTimeout(() => {
        showTearoffTip = false;
        tearoffTipTimer = null;
      }, 3000);
    }
  }

  // Initialize drafts only when opening the inline editor (or switching note), never clobbering
  // unsaved local edits when an unrelated `zmemo://notes-changed` event refreshes `notes`.
  $effect(() => {
    const isOpen = expanded;
    const currentId = note.id;
    if (isOpen && (!wasExpanded || draftSyncedNoteId !== currentId)) {
      draftTitle = note.title;
      draftContent = note.content;
      draftGroupId = note.groupId ?? '';
      draftRemind = toDatetimeLocalValue(note.remindAt);
      remindCheckNow = Date.now();
      draftSyncedNoteId = currentId;
    } else if (!isOpen) {
      draftSyncedNoteId = '';
    }
    wasExpanded = isOpen;
  });

  const initialDraftRemind = $derived(toDatetimeLocalValue(note.remindAt));
  const remindChanged = $derived(draftRemind !== initialDraftRemind);

  const hasUnsavedChanges = $derived.by(() => {
    if (!expanded) return false;
    const cleanTitle = draftTitle.trim() || note.title;
    const nextGroupId = draftGroupId || null;
    return (
      cleanTitle !== note.title ||
      draftContent !== note.content ||
      nextGroupId !== note.groupId ||
      remindChanged
    );
  });

  $effect(() => {
    if (expanded) {
      ondirtychange?.(hasUnsavedChanges);
      return () => {
        ondirtychange?.(false);
      };
    }
  });

  const isOverdue = $derived(
    note.remindAt !== null && !note.isDone && note.remindAt < (nowTick ?? Date.now())
  );
  const isCrossDay = $derived(isCrossDayNote(note.createdAt, nowTick ?? Date.now()));
  const recordedAtLabel = $derived(
    isCrossDay ? formatRecordedAtLabel(note.createdAt, nowTick ?? Date.now()) : ''
  );
  const remindPresets = $derived(buildRemindPresets(remindCheckNow));
  const minRemindDate = $derived(formatLocalDateInput(remindCheckNow));
  const draftRemindMs = $derived(fromDatetimeLocalValue(draftRemind));
  const isDraftRemindPast = $derived(
    remindChanged &&
      draftRemindMs !== null &&
      draftRemindMs <= Math.max(remindCheckNow, nowTick ?? 0)
  );
  const contentPreview = $derived(
    richHtmlToPlainText(note.content).replace(/\s+/g, ' ').trim()
  );

  function toggleExpand(): void {
    onexpand(expanded ? null : note.id);
  }

  async function saveEdits(): Promise<void> {
    if (saving) return;
    const cleanTitle = draftTitle.trim() || note.title;
    const nextGroupId = draftGroupId || null;
    const nextRemindAt = fromDatetimeLocalValue(draftRemind);
    const freshNow = Date.now();
    remindCheckNow = freshNow;

    if (remindChanged && nextRemindAt !== null && nextRemindAt <= freshNow) {
      return;
    }

    const changed =
      cleanTitle !== note.title ||
      draftContent !== note.content ||
      nextGroupId !== note.groupId ||
      remindChanged;

    if (!changed) {
      onexpand(null);
      return;
    }

    saving = true;
    try {
      const payload: UpdateNoteInput = {
        id: note.id,
        title: cleanTitle,
        content: draftContent
      };
      if (nextGroupId !== note.groupId) {
        if (nextGroupId === null) {
          payload.clearGroup = true;
        } else {
          payload.groupId = nextGroupId;
        }
      }
      if (remindChanged) {
        if (nextRemindAt === null) {
          payload.clearRemind = true;
        } else {
          payload.remindAt = nextRemindAt;
        }
      }
      await onupdate(payload);
      onexpand(null);
    } finally {
      saving = false;
    }
  }

  function handleEditorKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      onexpand(null);
    } else if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
      event.preventDefault();
      void saveEdits();
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={rowEl}
  class="todo-row"
  class:is-onboarding-checkbox={onboardingMode === 'checkbox'}
  class:is-onboarding-tearoff={onboardingMode === 'tearoff'}
  data-note-id={note.id}
  onmouseenter={handleRowMouseEnter}
>
  <span class="checkbox-anchor" data-onboarding-checkbox={onboardingMode === 'checkbox' ? 'true' : undefined}>
    <TodoCheckbox
      checked={note.isDone}
      {skinId}
      ariaLabel={note.isDone ? '标记为未完成' : '标记为已完成'}
      ontoggle={() => ontoggle(note)}
    />
  </span>

  <button
    type="button"
    class="todo-body-btn"
    onclick={toggleExpand}
    title="点击展开备注与提醒"
  >
    <div class="todo-headline">
      {#if skinId === 'cyber-neon'}
        <span class="cyber-prompt" aria-hidden="true">&gt;</span>
      {/if}
      <span class="todo-title-text" class:is-done={note.isDone}>{note.title}</span>
    </div>

    {#if !expanded && (group || contentPreview || note.remindAt || isCrossDay || note.isPinned || note.isMenubarPinned)}
      <div class="todo-meta">
        {#if group}
          <span class="meta-dot-tag">
            <span class="dot" style={`background:${group.color}`}></span>
            {group.name}
          </span>
        {/if}
        {#if note.isPinned}
          <span class="meta-icon" title="已置顶" aria-label="已置顶">
            <svg viewBox="0 0 16 16" width="11" height="11" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" aria-hidden="true">
              <path d={ICONS.star} />
            </svg>
          </span>
        {/if}
        {#if note.isMenubarPinned}
          <span class="meta-icon is-accent" title="已钉在菜单栏" aria-label="已钉在菜单栏">
            <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d={ICONS.menubar} />
            </svg>
          </span>
        {/if}
        {#if isCrossDay}
          <span class="meta-recorded" title={`录入时间：${formatShortDateTime(note.createdAt)}`}>
            {recordedAtLabel}
          </span>
        {/if}
        {#if note.remindAt}
          <span class="meta-remind" class:is-overdue={isOverdue}>
            {formatShortDateTime(note.remindAt)}
          </span>
        {/if}
        {#if contentPreview}
          <span class="meta-snippet">{contentPreview}</span>
        {/if}
      </div>
    {/if}
  </button>

  <div
    class="todo-actions"
    class:has-tip={showTearoffTip}
    class:is-onboarding-visible={onboardingMode === 'tearoff'}
    class:is-onboarding-muted={onboardingMode === 'checkbox'}
  >
    {#if showTearoffTip}
      <div class="tearoff-tip-bubble" role="tooltip">拖出来可以钉在桌面哦</div>
    {/if}
    <button
      type="button"
      class="action-btn"
      class:is-onboarding-highlight={onboardingMode === 'tearoff'}
      data-onboarding-tearoff={onboardingMode === 'tearoff' ? 'true' : undefined}
      title="撕出为桌面便签"
      onclick={(e) => {
        e.stopPropagation();
        dismissTearoffTip();
        ontearoff(note);
      }}
    >
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
        <path d={ICONS.tearOff} />
      </svg>
    </button>

    <button
      type="button"
      class="action-btn"
      class:is-active={note.isMenubarPinned}
      title={note.isMenubarPinned ? '取消钉在菜单栏' : '钉在菜单栏'}
      onclick={(e) => {
        e.stopPropagation();
        onpinmenubar(note);
      }}
    >
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
        <path d={ICONS.menubar} />
      </svg>
    </button>

    <button
      type="button"
      class="action-btn"
      class:is-active={note.isPinned}
      title={note.isPinned ? '取消置顶' : '列表置顶'}
      onclick={(e) => {
        e.stopPropagation();
        onpintop(note);
      }}
    >
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
        <path d={ICONS.star} />
      </svg>
    </button>

    {#if note.isDone && onarchive}
      <button
        type="button"
        class="action-btn"
        title="移入归档"
        onclick={(e) => {
          e.stopPropagation();
          onarchive(note);
        }}
      >
        <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <path d={ICONS.archive} />
        </svg>
      </button>
    {/if}

    <button
      type="button"
      class="action-btn is-danger"
      title="删除"
      onclick={(e) => {
        e.stopPropagation();
        ondelete(note);
      }}
    >
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
        <path d={ICONS.trash} />
      </svg>
    </button>
  </div>
</div>

{#if expanded}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="inline-editor" onkeydown={handleEditorKeydown}>
    <input
      class="editor-title-input"
      type="text"
      bind:value={draftTitle}
      placeholder="备忘标题"
    />
    <RichNoteEditor
      value={draftContent}
      placeholder="添加详细备注、链接或步骤…"
      compact={true}
      onchange={(html) => {
        draftContent = html;
      }}
    />

    <div class="editor-controls">
      <label class="editor-field">
        <span>分组</span>
        <select bind:value={draftGroupId}>
          <option value="">默认收件箱</option>
          {#each groups as g (g.id)}
            <option value={g.id}>{g.name}</option>
          {/each}
        </select>
      </label>

      <div class="editor-field">
        <span>提醒</span>
        <div class="editor-remind-presets">
          {#each remindPresets as preset (preset.id)}
            <button
              type="button"
              class="editor-remind-chip"
              onclick={() => {
                const freshNow = Date.now();
                remindCheckNow = freshNow;
                draftRemind = toDatetimeLocalValue(preset.resolveAt(freshNow));
              }}
            >
              {preset.label}
            </button>
          {/each}
        </div>
        <DateTimePicker
          bind:value={draftRemind}
          minDate={minRemindDate}
          invalid={isDraftRemindPast}
          compact={true}
          autoDefaultTime={true}
          onchange={() => {
            remindCheckNow = Date.now();
          }}
        />
        {#if isDraftRemindPast}
          <span class="editor-remind-warning" role="alert">请选择晚于现在的时间</span>
        {/if}
      </div>
    </div>

    <div class="editor-footer">
      {#if draftRemind}
        <button
          type="button"
          class="editor-link-btn"
          onclick={() => {
            draftRemind = '';
            remindCheckNow = Date.now();
          }}
        >
          清除提醒
        </button>
      {/if}
      <div class="editor-footer-right">
        <button type="button" class="editor-btn" onclick={() => onexpand(null)}>
          取消
        </button>
        <button
          type="button"
          class="editor-btn is-primary"
          disabled={saving || isDraftRemindPast}
          onclick={() => void saveEdits()}
        >
          {saving ? '保存中…' : '保存'}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .todo-row {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }

  .checkbox-anchor {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    border-radius: 50%;
  }

  .todo-row.is-onboarding-checkbox .checkbox-anchor {
    box-shadow: 0 0 0 2px var(--accent), 0 0 0 5px var(--accent-soft);
  }

  .todo-row.is-onboarding-checkbox .todo-body-btn,
  .todo-row.is-onboarding-tearoff .todo-body-btn {
    pointer-events: none;
  }

  .todo-body-btn {
    flex: 1;
    min-width: 0;
    padding: 1px 0 0;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .todo-headline {
    width: 100%;
    font-size: var(--zm-font-title, 13px);
    line-height: 1.42;
    color: var(--text-primary);
    display: flex;
    align-items: baseline;
    gap: 4px;
  }

  .cyber-prompt {
    color: var(--accent);
    font-weight: 700;
    font-size: var(--zm-font-body, 12px);
    flex-shrink: 0;
  }

  .todo-meta {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 6px;
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.35;
    color: var(--text-muted);
    min-width: 0;
    overflow: hidden;
  }

  .meta-dot-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .meta-dot-tag .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .meta-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    flex-shrink: 0;
    line-height: 1;
  }

  .meta-icon.is-accent {
    color: var(--accent);
  }

  .meta-recorded {
    padding: 0 5px;
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-muted);
    font-size: calc(var(--zm-font-meta, 11px) - 0.5px);
    flex-shrink: 0;
    white-space: nowrap;
  }

  .meta-remind {
    color: var(--text-secondary);
    font-size: var(--zm-font-meta, 11px);
    flex-shrink: 0;
    white-space: nowrap;
  }

  .meta-remind.is-overdue {
    padding: 0 5px;
    border-radius: 999px;
    background: rgba(229, 72, 77, 0.14);
    color: var(--danger);
    font-weight: 500;
  }

  .meta-snippet {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
  }

  /* Floating pill toolbar aligned to first line, zero resting width */
  .todo-actions {
    position: absolute;
    top: -4px;
    right: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 0;
    padding: 2px;
    border-radius: 8px;
    background: var(--bg-popover, #ffffff);
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.08));
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.08);
    opacity: 0;
    pointer-events: none;
    transform: translate3d(4px, 0, 0);
    transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  :global(.todo-card:hover) .todo-actions,
  :global(.todo-card:focus-within) .todo-actions,
  :global(.todo-card.is-expanded) .todo-actions,
  .todo-actions.has-tip,
  .todo-actions.is-onboarding-visible {
    opacity: 1;
    pointer-events: auto;
    transform: translate3d(0, 0, 0);
  }

  .todo-actions.is-onboarding-muted {
    opacity: 0 !important;
    pointer-events: none !important;
  }

  .todo-actions.is-onboarding-visible .action-btn:not(.is-onboarding-highlight) {
    opacity: 0.32;
    pointer-events: none;
  }

  .action-btn.is-onboarding-highlight {
    background: var(--accent);
    color: var(--accent-contrast);
    box-shadow: 0 0 0 2px var(--accent-soft);
  }

  .action-btn.is-onboarding-highlight:hover {
    background: var(--accent);
    color: var(--accent-contrast);
    opacity: 0.92;
  }

  .tearoff-tip-bubble {
    position: absolute;
    right: calc(100% + 7px);
    top: 50%;
    transform: translateY(-50%);
    padding: 4px 8px;
    border-radius: 7px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.3;
    white-space: nowrap;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.2);
    pointer-events: none;
    z-index: 6;
  }

  .tearoff-tip-bubble::after {
    content: '';
    position: absolute;
    left: 100%;
    top: 50%;
    transform: translateY(-50%);
    border: 4px solid transparent;
    border-left-color: var(--accent);
  }

  .action-btn {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .action-btn:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .action-btn.is-active {
    color: var(--accent);
    background: var(--accent-soft);
  }

  .action-btn.is-danger:hover {
    color: var(--danger);
    background: rgba(229, 72, 77, 0.12);
  }

  .inline-editor {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .editor-title-input {
    width: 100%;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: var(--zm-font-input, 13px);
    padding: 5px 8px;
    outline: none;
    transition: border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .editor-field select {
    width: 100%;
    min-width: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: var(--zm-font-body, 12px);
    padding: 5px 8px;
    outline: none;
    transition: border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .editor-title-input:focus,
  .editor-field select:focus {
    border-color: var(--border-subtle);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .editor-controls {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .editor-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    font-size: var(--zm-font-meta, 11px);
    color: var(--text-muted);
  }

  .editor-remind-presets {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .editor-remind-chip {
    padding: 2px 7px;
    border: 1px solid transparent;
    border-radius: 999px;
    background: var(--bg-chip, rgba(15, 23, 42, 0.05));
    color: var(--text-secondary);
    font-size: 10.5px;
    line-height: 1.45;
    cursor: pointer;
    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
  }

  .editor-remind-chip:hover {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .editor-remind-warning {
    font-size: 10.5px;
    color: var(--danger, #e5484d);
    line-height: 1.35;
  }

  .editor-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    margin-top: 2px;
  }

  .editor-footer-right {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }

  .editor-link-btn {
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: var(--zm-font-meta, 11px);
    cursor: pointer;
    padding: 2px 4px;
    transition: color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .editor-link-btn:hover {
    color: var(--danger);
  }

  .editor-btn {
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    border-radius: 6px;
    font-size: var(--zm-font-meta, 11px);
    padding: 4px 10px;
    cursor: pointer;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .editor-btn:hover {
    color: var(--text-primary);
  }

  .editor-btn.is-primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-contrast);
  }

  .editor-btn.is-primary:hover {
    color: var(--accent-contrast);
    opacity: 0.92;
  }

  .editor-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  @media (prefers-reduced-motion: reduce) {
    .todo-actions,
    .action-btn,
    .editor-title-input,
    .editor-field select,
    .editor-remind-chip,
    .editor-link-btn,
    .editor-btn {
      transition-duration: 0ms;
    }

    .todo-actions {
      transform: none;
    }
  }
</style>
