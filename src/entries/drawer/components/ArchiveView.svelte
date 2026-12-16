<script lang="ts">
  import { ICONS } from '../../../lib/components/icons';
  import { listNotes } from '../../../lib/ipc';
  import type { GroupDto, NoteDto } from '../../../lib/ipc/types';
  import { formatShortDateTime } from '../../../lib/utils/format';
  import { richHtmlToPlainText } from '../../../lib/utils/richtext';

  interface Props {
    groups: GroupDto[];
    refreshToken: number;
    onrestore: (note: NoteDto) => Promise<void>;
    ondelete: (note: NoteDto) => Promise<void>;
    onclose: () => void;
  }

  let { groups, refreshToken, onrestore, ondelete, onclose }: Props = $props();

  let search = $state('');
  let onlyArchived = $state(true);
  let results = $state<NoteDto[]>([]);
  let loading = $state(false);
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let fetchSeq = 0;

  const groupMap = $derived(new Map(groups.map((g) => [g.id, g])));

  async function fetchHistory(queryText: string, seq: number, isAlive: () => boolean): Promise<void> {
    loading = true;
    try {
      const items = await listNotes({
        includeArchived: true,
        search: queryText.trim() || null
      });
      if (!isAlive() || seq !== fetchSeq) return;
      results = items;
    } catch {
      // Ignore transient query errors without crashing archive view
    } finally {
      if (isAlive() && seq === fetchSeq) {
        loading = false;
      }
    }
  }

  $effect(() => {
    const query = search;
    void refreshToken;
    let alive = true;
    const seq = ++fetchSeq;
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      debounceTimer = null;
      void fetchHistory(query, seq, () => alive);
    }, 160);
    return () => {
      alive = false;
      if (debounceTimer) {
        clearTimeout(debounceTimer);
        debounceTimer = null;
      }
    };
  });

  const visibleItems = $derived(
    onlyArchived ? results.filter((n) => n.isArchived) : results
  );
</script>

<div class="archive-view">
  <div class="archive-top">
    <div class="search-box">
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
        <path d={ICONS.search} />
      </svg>
      <input
        type="text"
        bind:value={search}
        placeholder="搜索归档或全部备忘…"
        aria-label="搜索历史备忘"
      />
      {#if search}
        <button
          type="button"
          class="clear-btn"
          onclick={() => {
            search = '';
          }}
          aria-label="清空搜索"
        >
          ×
        </button>
      {/if}
    </div>

    <div class="archive-filter-row">
      <button
        type="button"
        class="filter-chip"
        class:is-active={onlyArchived}
        onclick={() => {
          onlyArchived = true;
        }}
      >
        仅已归档
      </button>
      <button
        type="button"
        class="filter-chip"
        class:is-active={!onlyArchived}
        onclick={() => {
          onlyArchived = false;
        }}
      >
        全部记录
      </button>
      <button type="button" class="back-btn" onclick={onclose}>返回清单</button>
    </div>
  </div>

  <div class="archive-list zm-scroll">
    {#if loading && visibleItems.length === 0}
      <div class="empty-tip">检索中…</div>
    {:else if visibleItems.length === 0}
      <div class="empty-tip">
        {search.trim() ? '未找到匹配的备忘记录' : '归档箱里空空如也'}
      </div>
    {:else}
      {#each visibleItems as note (note.id)}
        {@const grp = note.groupId ? groupMap.get(note.groupId) : undefined}
        {@const plainContent = richHtmlToPlainText(note.content)}
        <div class="archive-card">
          <div class="archive-main">
            <div class="archive-title" class:is-done={note.isDone}>{note.title}</div>
            {#if plainContent}
              <div class="archive-content">{plainContent}</div>
            {/if}
            <div class="archive-meta">
              {#if grp}
                <span class="meta-dot">
                  <span class="dot" style={`background:${grp.color}`}></span>
                  {grp.name}
                </span>
              {/if}
              <span>{note.isArchived ? '已归档' : note.isDone ? '已完成' : '进行中'}</span>
              <span>{formatShortDateTime(note.updatedAt)}</span>
            </div>
          </div>

          <div class="archive-actions">
            {#if note.isArchived}
              <button
                type="button"
                class="arch-btn is-accent"
                title="恢复到主清单"
                onclick={() => void onrestore(note)}
              >
                <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                  <path d={ICONS.restore} />
                </svg>
              </button>
            {/if}
            <button
              type="button"
              class="arch-btn is-danger"
              title="删除"
              onclick={() => void ondelete(note)}
            >
              <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                <path d={ICONS.trash} />
              </svg>
            </button>
          </div>
        </div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .archive-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 6px 12px 10px;
    position: relative;
    z-index: 2;
  }

  .archive-top {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .search-box {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 9px;
    border-radius: var(--radius-input);
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
  }

  .search-box:focus-within {
    border-color: var(--accent);
  }

  .search-box input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-size: 12.5px;
    outline: none;
  }

  .clear-btn {
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: 14px;
    cursor: pointer;
    padding: 0 2px;
  }

  .archive-filter-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .filter-chip {
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    border-radius: 999px;
    font-size: 11px;
    padding: 3px 9px;
    cursor: pointer;
  }

  .filter-chip.is-active {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .back-btn {
    margin-left: auto;
    border: 0;
    background: transparent;
    color: var(--accent);
    font-size: 11.5px;
    cursor: pointer;
    padding: 2px 4px;
  }

  .archive-list {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-right: 2px;
  }

  .empty-tip {
    text-align: center;
    padding: 34px 12px;
    font-size: 12px;
    color: var(--text-muted);
  }

  .archive-card {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 9px;
    border-radius: var(--radius-card);
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .archive-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .archive-title {
    font-size: 12.5px;
    color: var(--text-primary);
    word-break: break-word;
  }

  .archive-title.is-done {
    color: var(--text-secondary);
    text-decoration: line-through;
  }

  .archive-content {
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.4;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .archive-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .meta-dot {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .meta-dot .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }

  .archive-actions {
    display: flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  .arch-btn {
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .arch-btn.is-accent:hover {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .arch-btn.is-danger:hover {
    background: rgba(229, 72, 77, 0.14);
    color: var(--danger);
  }
</style>
