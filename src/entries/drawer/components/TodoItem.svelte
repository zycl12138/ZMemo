<script lang="ts">
  import TodoCheckbox from '../../../lib/components/TodoCheckbox.svelte';
  import { ICONS } from '../../../lib/components/icons';
  import type { GroupDto, NoteDto, UpdateNoteInput } from '../../../lib/ipc/types';
  import type { ConcreteSkinId } from '../../../lib/skins/types';
  import {
    formatShortDateTime,
    fromDatetimeLocalValue,
    toDatetimeLocalValue
  } from '../../../lib/utils/format';

  interface Props {
    note: NoteDto;
    group?: GroupDto;
    groups: GroupDto[];
    skinId: ConcreteSkinId;
    expanded: boolean;
    onexpand: (id: string | null) => void;
    ontoggle: (note: NoteDto) => void;
    onupdate: (input: UpdateNoteInput) => Promise<void>;
    ontearoff: (note: NoteDto) => void;
    onpinmenubar: (note: NoteDto) => void;
    onpintop: (note: NoteDto) => void;
    onarchive?: (note: NoteDto) => void;
    ondelete: (note: NoteDto) => void;
  }

  let {
    note,
    group,
    groups,
    skinId,
    expanded,
    onexpand,
    ontoggle,
    onupdate,
    ontearoff,
    onpinmenubar,
    onpintop,
    onarchive,
    ondelete
  }: Props = $props();

  let draftTitle = $state('');
  let draftContent = $state('');
  let draftGroupId = $state('');
  let draftRemind = $state('');
  let saving = $state(false);

  $effect(() => {
    if (expanded) {
      draftTitle = note.title;
      draftContent = note.content;
      draftGroupId = note.groupId ?? '';
      draftRemind = toDatetimeLocalValue(note.remindAt);
    }
  });

  const isOverdue = $derived(
    note.remindAt !== null && !note.isDone && note.remindAt < Date.now()
  );

  function toggleExpand(): void {
    onexpand(expanded ? null : note.id);
  }

  async function saveEdits(): Promise<void> {
    if (saving) return;
    const cleanTitle = draftTitle.trim() || note.title;
    const nextGroupId = draftGroupId || null;
    const nextRemindAt = fromDatetimeLocalValue(draftRemind);

    const changed =
      cleanTitle !== note.title ||
      draftContent !== note.content ||
      nextGroupId !== note.groupId ||
      nextRemindAt !== note.remindAt;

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
      if (nextRemindAt !== note.remindAt) {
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

<div class="todo-card" class:is-done={note.isDone} class:is-expanded={expanded}>
  <div class="todo-row">
    <TodoCheckbox
      checked={note.isDone}
      {skinId}
      ariaLabel={note.isDone ? '标记为未完成' : '标记为已完成'}
      ontoggle={() => ontoggle(note)}
    />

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

      {#if !expanded && (group || note.content.trim() || note.remindAt || note.isPinned || note.isMenubarPinned)}
        <div class="todo-meta">
          {#if group}
            <span class="meta-dot-tag">
              <span class="dot" style={`background:${group.color}`}></span>
              {group.name}
            </span>
          {/if}
          {#if note.isPinned}
            <span class="meta-pill">置顶</span>
          {/if}
          {#if note.isMenubarPinned}
            <span class="meta-pill is-accent">菜单栏</span>
          {/if}
          {#if note.remindAt}
            <span class="meta-pill" class:is-overdue={isOverdue}>
              {formatShortDateTime(note.remindAt)}
            </span>
          {/if}
          {#if note.content.trim()}
            <span class="meta-snippet">{note.content.trim()}</span>
          {/if}
        </div>
      {/if}
    </button>

    <div class="todo-actions">
      <button
        type="button"
        class="action-btn"
        title="撕出为桌面便签"
        onclick={(e) => {
          e.stopPropagation();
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
      <textarea
        class="editor-remarks"
        rows="3"
        bind:value={draftContent}
        placeholder="添加详细备注、链接或步骤…"
      ></textarea>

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

        <label class="editor-field">
          <span>提醒</span>
          <input type="datetime-local" bind:value={draftRemind} />
        </label>
      </div>

      <div class="editor-footer">
        {#if draftRemind}
          <button
            type="button"
            class="editor-link-btn"
            onclick={() => {
              draftRemind = '';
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
            disabled={saving}
            onclick={() => void saveEdits()}
          >
            {saving ? '保存中…' : '保存'}
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .todo-card {
    position: relative;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-card);
    padding: 8px 9px;
    transition: background-color 140ms ease, border-color 140ms ease;
  }

  .todo-card:hover {
    background: var(--bg-card-hover);
  }

  .todo-card.is-done {
    opacity: 0.78;
  }

  .todo-card.is-expanded {
    background: var(--bg-card-hover);
    border-color: var(--accent);
  }

  .todo-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }

  .todo-body-btn {
    flex: 1;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .todo-headline {
    font-size: 13px;
    line-height: 1.42;
    color: var(--text-primary);
    display: flex;
    align-items: baseline;
    gap: 4px;
  }

  .cyber-prompt {
    color: var(--accent);
    font-weight: 700;
    font-size: 12px;
  }

  .todo-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .meta-dot-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-secondary);
  }

  .meta-dot-tag .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .meta-pill {
    padding: 0 5px;
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 10px;
    line-height: 1.5;
  }

  .meta-pill.is-accent {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .meta-pill.is-overdue {
    background: rgba(229, 72, 77, 0.16);
    color: var(--danger);
  }

  .meta-snippet {
    max-width: 170px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .todo-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    opacity: 0;
    transition: opacity 120ms ease;
    flex-shrink: 0;
  }

  .todo-card:hover .todo-actions,
  .todo-card:focus-within .todo-actions,
  .todo-card.is-expanded .todo-actions {
    opacity: 1;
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
    transition: background-color 120ms ease, color 120ms ease;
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

  .editor-title-input,
  .editor-remarks,
  .editor-field select,
  .editor-field input {
    width: 100%;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 12px;
    padding: 5px 8px;
    outline: none;
  }

  .editor-title-input:focus,
  .editor-remarks:focus,
  .editor-field select:focus,
  .editor-field input:focus {
    border-color: var(--accent);
  }

  .editor-remarks {
    resize: vertical;
    min-height: 54px;
    line-height: 1.45;
  }

  .editor-controls {
    display: grid;
    grid-template-columns: 1fr 1.25fr;
    gap: 6px;
  }

  .editor-field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 10px;
    color: var(--text-muted);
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
    font-size: 11px;
    cursor: pointer;
    padding: 2px 4px;
  }

  .editor-link-btn:hover {
    color: var(--danger);
  }

  .editor-btn {
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    border-radius: 6px;
    font-size: 11px;
    padding: 4px 10px;
    cursor: pointer;
  }

  .editor-btn.is-primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-contrast);
  }
</style>
