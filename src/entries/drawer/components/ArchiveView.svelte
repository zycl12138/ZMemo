<script lang="ts">
  import PrivacyMaskCover from '../../../lib/components/PrivacyMaskCover.svelte';
  import { ICONS } from '../../../lib/components/icons';
  import {
    emptyTrash,
    listDeletedNotes,
    listNotes,
    openExternalUrl,
    purgeNote,
    restoreNote
  } from '../../../lib/ipc';
  import type { GroupDto, NoteDto } from '../../../lib/ipc/types';
  import {
    formatShortDateTime,
    formatTimeHHMM,
    groupNotesByCreatedDay,
    isSameLocalDay,
    resolveArchiveRangeMinMs,
    type ArchiveTimeRangeKind
  } from '../../../lib/utils/format';
  import { copyPlainText } from '../../../lib/utils/clipboard';
  import { isNotePrivate, PRIVACY_PALETTE_TITLE } from '../../../lib/utils/privacyMask';
  import { richHtmlToPlainText, splitTextWithLinks } from '../../../lib/utils/richtext';

  type TimeRangeKind = ArchiveTimeRangeKind;
  type StatusFilterKind = 'all' | 'done' | 'archived';
  type ViewTabKind = 'history' | 'trash';

  interface Props {
    groups: GroupDto[];
    refreshToken: number;
    nowTick?: number;
    initialTab?: ViewTabKind;
    onrestore: (note: NoteDto) => Promise<void>;
    ondelete: (note: NoteDto) => Promise<void>;
    onchanged?: () => Promise<void>;
    onnotify?: (message: string) => void;
    onclose: () => void;
  }

  let {
    groups,
    refreshToken,
    nowTick,
    initialTab = 'history',
    onrestore,
    ondelete,
    onchanged,
    onnotify,
    onclose
  }: Props = $props();

  const RANGE_OPTIONS: readonly { id: TimeRangeKind; label: string }[] = [
    { id: 'today', label: '今天' },
    { id: 'week', label: '本周' },
    { id: '7d', label: '近7天' },
    { id: '30d', label: '近30天' },
    { id: 'all', label: '全部' }
  ];

  const STATUS_OPTIONS: readonly { id: StatusFilterKind; label: string }[] = [
    { id: 'all', label: '全部记录' },
    { id: 'done', label: '已完成' },
    { id: 'archived', label: '仅已归档' }
  ];

  let activeTab = $state<ViewTabKind>('history');
  $effect(() => {
    activeTab = initialTab;
  });
  let search = $state('');
  let rangeKind = $state<TimeRangeKind>('all');
  let statusFilter = $state<StatusFilterKind>('all');
  let collapsedDays = $state<Record<string, boolean>>({});
  let results = $state<NoteDto[]>([]);
  let trashItems = $state<NoteDto[]>([]);
  let loading = $state(false);
  let trashLoading = $state(false);
  let trashBusy = $state(false);
  let emptyTrashArmed = $state(false);
  let copiedFeedback = $state(false);
  let nowAnchor = $state(Date.now());
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let copyFeedbackTimer: ReturnType<typeof setTimeout> | null = null;
  let fetchSeq = 0;
  let trashFetchSeq = 0;

  const groupMap = $derived(new Map(groups.map((g) => [g.id, g])));

  async function fetchTrash(seq: number, isAlive: () => boolean): Promise<void> {
    trashLoading = true;
    try {
      const items = await listDeletedNotes();
      if (!isAlive() || seq !== trashFetchSeq) return;
      trashItems = items;
    } catch {
      // Ignore transient errors
    } finally {
      if (isAlive() && seq === trashFetchSeq) {
        trashLoading = false;
      }
    }
  }

  async function fetchHistory(queryText: string, seq: number, isAlive: () => boolean): Promise<void> {
    loading = true;
    try {
      const items = await listNotes({
        includeArchived: true,
        search: queryText.trim() || null
      });
      if (!isAlive() || seq !== fetchSeq) return;
      nowAnchor = Date.now();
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

  $effect(() => {
    void refreshToken;
    let alive = true;
    const seq = ++trashFetchSeq;
    void fetchTrash(seq, () => alive);
    return () => {
      alive = false;
    };
  });

  $effect(() => {
    return () => {
      if (copyFeedbackTimer) {
        clearTimeout(copyFeedbackTimer);
        copyFeedbackTimer = null;
      }
    };
  });

  $effect(() => {
    if (typeof nowTick === 'number' && Number.isFinite(nowTick)) {
      nowAnchor = nowTick;
    }
  });

  const rangeMinMs = $derived.by<number | null>(() =>
    resolveArchiveRangeMinMs(rangeKind, nowAnchor)
  );

  const visibleItems = $derived.by(() => {
    const minMs = rangeMinMs;
    return results
      .filter((n) => {
        if (statusFilter === 'archived' && !n.isArchived) return false;
        if (statusFilter === 'done' && !n.isDone && !n.isArchived) return false;
        if (minMs !== null && n.createdAt < minMs) return false;
        return true;
      })
      .sort((a, b) => b.createdAt - a.createdAt);
  });

  const ARCHIVE_PAGE_SIZE = 30;
  const TRASH_PAGE_SIZE = 30;
  let archiveRenderLimit = $state(ARCHIVE_PAGE_SIZE);
  let trashRenderLimit = $state(TRASH_PAGE_SIZE);
  let archiveListEl = $state<HTMLDivElement | null>(null);

  const dayGroups = $derived(groupNotesByCreatedDay(visibleItems, nowAnchor));
  const dayGroupStatsByKey = $derived.by(() => {
    const map = new Map<string, { total: number; done: number }>();
    for (const g of dayGroups) {
      let done = 0;
      for (const n of g.items) {
        if (n.isDone || n.isArchived) done += 1;
      }
      map.set(g.dayKey, { total: g.items.length, done });
    }
    return map;
  });
  const renderedArchiveItems = $derived(
    visibleItems.length <= archiveRenderLimit
      ? visibleItems
      : visibleItems.slice(0, archiveRenderLimit)
  );
  const remainingArchiveCount = $derived(
    Math.max(0, visibleItems.length - renderedArchiveItems.length)
  );
  const renderedDayGroups = $derived(groupNotesByCreatedDay(renderedArchiveItems, nowAnchor));

  $effect(() => {
    void search;
    void rangeKind;
    void statusFilter;
    void activeTab;
    archiveRenderLimit = ARCHIVE_PAGE_SIZE;
    trashRenderLimit = TRASH_PAGE_SIZE;
  });

  function maybeLoadMoreArchive(): void {
    if (!archiveListEl) return;
    const nearBottom =
      archiveListEl.scrollTop + archiveListEl.clientHeight >= archiveListEl.scrollHeight - 140;
    if (!nearBottom) return;
    if (activeTab === 'trash') {
      if (remainingTrashCount > 0) trashRenderLimit += TRASH_PAGE_SIZE;
    } else if (remainingArchiveCount > 0) {
      archiveRenderLimit += ARCHIVE_PAGE_SIZE;
    }
  }

  const summaryStats = $derived.by(() => {
    let done = 0;
    let active = 0;
    for (const item of visibleItems) {
      if (item.isDone || item.isArchived) {
        done += 1;
      } else {
        active += 1;
      }
    }
    return { total: visibleItems.length, done, active };
  });

  function toggleDayCollapsed(dayKey: string): void {
    collapsedDays = {
      ...collapsedDays,
      [dayKey]: !collapsedDays[dayKey]
    };
  }

  async function handleRestoreTrash(note: NoteDto): Promise<void> {
    if (trashBusy) return;
    trashBusy = true;
    emptyTrashArmed = false;
    try {
      await restoreNote(note.id);
      trashItems = trashItems.filter((item) => item.id !== note.id);
      await onchanged?.();
      onnotify?.(
        isNotePrivate(note)
          ? '已恢复「隐私备忘」'
          : `已恢复「${note.title.slice(0, 14)}」`
      );
    } catch {
      onnotify?.('恢复备忘失败');
    } finally {
      trashBusy = false;
    }
  }

  async function handlePurgeTrash(note: NoteDto): Promise<void> {
    if (trashBusy) return;
    trashBusy = true;
    emptyTrashArmed = false;
    try {
      await purgeNote(note.id);
      trashItems = trashItems.filter((item) => item.id !== note.id);
      onnotify?.(
        isNotePrivate(note)
          ? '已彻底删除「隐私备忘」'
          : `已彻底删除「${note.title.slice(0, 14)}」`
      );
    } catch {
      onnotify?.('彻底删除失败');
    } finally {
      trashBusy = false;
    }
  }

  async function handleEmptyTrash(): Promise<void> {
    if (trashBusy || trashItems.length === 0) return;
    if (!emptyTrashArmed) {
      emptyTrashArmed = true;
      return;
    }
    trashBusy = true;
    emptyTrashArmed = false;
    try {
      const removed = await emptyTrash();
      trashItems = [];
      onnotify?.(`已清空回收站（共彻底删除 ${removed} 条）`);
    } catch {
      onnotify?.('清空回收站失败');
    } finally {
      trashBusy = false;
    }
  }

  function handleOpenArchiveLink(event: MouseEvent, href: string): void {
    event.preventDefault();
    event.stopPropagation();
    void openExternalUrl(href).catch(() => {});
  }

  const filteredTrashItems = $derived.by(() => {
    const q = search.trim().toLowerCase();
    if (!q) return trashItems;
    return trashItems.filter(
      (item) =>
        item.title.toLowerCase().includes(q) ||
        richHtmlToPlainText(item.content).toLowerCase().includes(q)
    );
  });

  const renderedTrashItems = $derived(
    filteredTrashItems.length <= trashRenderLimit
      ? filteredTrashItems
      : filteredTrashItems.slice(0, trashRenderLimit)
  );
  const remainingTrashCount = $derived(
    Math.max(0, filteredTrashItems.length - renderedTrashItems.length)
  );

  async function handleCopySummary(): Promise<void> {
    if (dayGroups.length === 0) return;
    const rangeLabel = RANGE_OPTIONS.find((r) => r.id === rangeKind)?.label ?? '全部';
    const lines: string[] = [
      `# ZMemo 复盘（${rangeLabel} · 共 ${summaryStats.total} 条，已完成 ${summaryStats.done} 条）`,
      ''
    ];
    for (const grp of dayGroups) {
      const doneInDay = grp.items.filter((n) => n.isDone || n.isArchived).length;
      lines.push(`## ${grp.primary}（${grp.secondary} · ${doneInDay}/${grp.items.length}）`);
      for (const note of grp.items) {
        const mark = note.isDone || note.isArchived ? '[x]' : '[ ]';
        const tag = note.groupId ? groupMap.get(note.groupId)?.name : undefined;
        const tagText = tag ? ` [${tag}]` : '';
        const timeText = formatTimeHHMM(note.createdAt);
        const displayTitle = isNotePrivate(note) ? PRIVACY_PALETTE_TITLE : note.title;
        lines.push(`- ${mark} ${timeText}${tagText} ${displayTitle}`);
      }
      lines.push('');
    }
    const text = lines.join('\n').trim();
    const copied = await copyPlainText(text);
    if (copied) {
      copiedFeedback = true;
      if (copyFeedbackTimer) clearTimeout(copyFeedbackTimer);
      copyFeedbackTimer = setTimeout(() => {
        copyFeedbackTimer = null;
        copiedFeedback = false;
      }, 1800);
    }
  }
</script>

<div class="archive-view">
  <div class="archive-top">
    <div class="archive-tab-bar" role="tablist" aria-label="归档与回收站切换">
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === 'history'}
        class="archive-tab-btn"
        class:is-active={activeTab === 'history'}
        onclick={() => {
          activeTab = 'history';
          emptyTrashArmed = false;
        }}
      >
        历史复盘
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === 'trash'}
        class="archive-tab-btn"
        class:is-active={activeTab === 'trash'}
        onclick={() => {
          activeTab = 'trash';
          emptyTrashArmed = false;
        }}
      >
        回收站{#if trashItems.length > 0}<span class="trash-count-badge">{trashItems.length}</span>{/if}
      </button>
      <button type="button" class="back-btn" onclick={onclose}>返回清单</button>
    </div>

    <div class="search-box">
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
        <path d={ICONS.search} />
      </svg>
      <input
        type="text"
        bind:value={search}
        placeholder={activeTab === 'trash' ? '搜索回收站备忘…' : '搜索归档或全部备忘…'}
        aria-label={activeTab === 'trash' ? '搜索回收站备忘' : '搜索历史备忘'}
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

    {#if activeTab === 'history'}
      <div class="archive-range-row" role="tablist" aria-label="按时间范围筛选">
        {#each RANGE_OPTIONS as opt (opt.id)}
          <button
            type="button"
            role="tab"
            aria-selected={rangeKind === opt.id}
            class="range-chip"
            class:is-active={rangeKind === opt.id}
            onclick={() => {
              rangeKind = opt.id;
            }}
          >
            {opt.label}
          </button>
        {/each}
      </div>

      <div class="archive-filter-row">
        {#each STATUS_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="filter-chip"
            class:is-active={statusFilter === opt.id}
            onclick={() => {
              statusFilter = opt.id;
            }}
          >
            {opt.label}
          </button>
        {/each}
      </div>

      <div class="archive-summary-bar">
        <span class="summary-text">
          共 <strong>{summaryStats.total}</strong> 条 · 已完成 <strong>{summaryStats.done}</strong> · 进行中 <strong>{summaryStats.active}</strong>
        </span>
        <button
          type="button"
          class="copy-summary-btn"
          disabled={dayGroups.length === 0}
          title="按天复制当前筛选范围的复盘文本（方便写日报/周报）"
          onclick={() => void handleCopySummary()}
        >
          {copiedFeedback ? '已复制 ✓' : '复制复盘'}
        </button>
      </div>
    {:else}
      <div class="archive-summary-bar is-trash-bar">
        <span class="summary-text">已删内容保留 30 天后自动清理</span>
        <button
          type="button"
          class="trash-empty-btn"
          class:is-armed={emptyTrashArmed}
          disabled={trashBusy || trashItems.length === 0}
          onclick={() => void handleEmptyTrash()}
        >
          {emptyTrashArmed ? '确认清空？' : '清空回收站'}
        </button>
      </div>
    {/if}
  </div>

  <div
    bind:this={archiveListEl}
    class="archive-list zm-scroll"
    onscroll={maybeLoadMoreArchive}
  >
    {#if activeTab === 'trash'}
      {#if trashLoading && trashItems.length === 0}
        <div class="empty-tip">加载回收站…</div>
      {:else if filteredTrashItems.length === 0}
        <div class="empty-tip">
          {search.trim() ? '回收站中未找到匹配备忘' : '回收站空空如也'}
        </div>
      {:else}
        <div class="archive-day-items">
          {#each renderedTrashItems as note (note.id)}
            {@const grp = note.groupId ? groupMap.get(note.groupId) : undefined}
            {@const plainContent = richHtmlToPlainText(note.content)}
            <div class="archive-card is-trash-card">
              <div class="archive-main">
                <PrivacyMaskCover masked={isNotePrivate(note)} compact={true}>
                  <div class="archive-title">{note.title}</div>
                  {#if plainContent}
                    <div class="archive-content">{plainContent}</div>
                  {/if}
                </PrivacyMaskCover>
                <div class="archive-meta">
                  {#if note.deletedAt}
                    <span class="meta-time">
                      删除于 {formatShortDateTime(note.deletedAt, nowAnchor)}
                    </span>
                  {/if}
                  {#if grp}
                    <span class="meta-dot">
                      <span class="dot" style={`background:${grp.color}`}></span>
                      {grp.name}
                    </span>
                  {/if}
                </div>
              </div>

              <div class="archive-actions">
                <button
                  type="button"
                  class="arch-btn is-accent"
                  title="恢复到清单"
                  disabled={trashBusy}
                  onclick={() => void handleRestoreTrash(note)}
                >
                  <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                    <path d={ICONS.restore} />
                  </svg>
                </button>
                <button
                  type="button"
                  class="arch-btn is-danger"
                  title="彻底删除（不可恢复）"
                  disabled={trashBusy}
                  onclick={() => void handlePurgeTrash(note)}
                >
                  <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                    <path d={ICONS.trash} />
                  </svg>
                </button>
              </div>
            </div>
          {/each}
          {#if remainingTrashCount > 0}
            <button
              type="button"
              class="archive-load-more-btn"
              onclick={() => {
                trashRenderLimit += TRASH_PAGE_SIZE;
              }}
            >
              加载更多回收站（剩余 {remainingTrashCount} 条）
            </button>
          {/if}
        </div>
      {/if}
    {:else if loading && visibleItems.length === 0}
      <div class="empty-tip">检索中…</div>
    {:else if dayGroups.length === 0}
      <div class="empty-tip">
        {search.trim()
          ? '未找到匹配的备忘记录'
          : rangeKind === 'all'
            ? '暂无历史备忘记录'
            : '该时间范围内暂无记录'}
      </div>
    {:else}
      {#each renderedDayGroups as dayGroup (dayGroup.dayKey)}
        {@const isCollapsed = Boolean(collapsedDays[dayGroup.dayKey])}
        {@const dayStat = dayGroupStatsByKey.get(dayGroup.dayKey)}
        {@const totalInDay = dayStat?.total ?? dayGroup.items.length}
        {@const doneInDay =
          dayStat?.done ?? dayGroup.items.filter((n) => n.isDone || n.isArchived).length}
        <section class="archive-day-group">
          <button
            type="button"
            class="archive-day-header"
            aria-expanded={!isCollapsed}
            onclick={() => toggleDayCollapsed(dayGroup.dayKey)}
          >
            <svg
              class="day-chevron"
              viewBox="0 0 16 16"
              width="11"
              height="11"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <path d={isCollapsed ? ICONS.chevronRight : ICONS.chevronDown} />
            </svg>
            <span class="day-primary" class:is-today={dayGroup.isToday}>{dayGroup.primary}</span>
            <span class="day-secondary">{dayGroup.secondary}</span>
            <span class="day-stat">完成 {doneInDay}/{totalInDay}</span>
          </button>

          {#if !isCollapsed}
            <div class="archive-day-items">
              {#each dayGroup.items as note (note.id)}
                {@const grp = note.groupId ? groupMap.get(note.groupId) : undefined}
                {@const plainContent = richHtmlToPlainText(note.content)}
                {@const titleSegs = splitTextWithLinks(note.title)}
                {@const contentSegs = splitTextWithLinks(plainContent)}
                {@const crossDayDone =
                  note.doneAt !== null && !isSameLocalDay(note.createdAt, note.doneAt)}
                <div class="archive-card">
                  <div class="archive-main">
                    <PrivacyMaskCover masked={isNotePrivate(note)} compact={true}>
                      <div class="archive-title" class:is-done={note.isDone || note.isArchived}>
                        {#each titleSegs as seg, idx (idx)}
                          {#if seg.href}
                            <a
                              class="archive-link"
                              href={seg.href}
                              onclick={(e) => handleOpenArchiveLink(e, seg.href!)}
                            >{seg.text}</a>
                          {:else}
                            {seg.text}
                          {/if}
                        {/each}
                      </div>
                      {#if plainContent}
                        <div class="archive-content">
                          {#each contentSegs as seg, idx (idx)}
                            {#if seg.href}
                              <a
                                class="archive-link"
                                href={seg.href}
                                onclick={(e) => handleOpenArchiveLink(e, seg.href!)}
                              >{seg.text}</a>
                            {:else}
                              {seg.text}
                            {/if}
                          {/each}
                        </div>
                      {/if}
                    </PrivacyMaskCover>
                    <div class="archive-meta">
                      <span class="meta-time" title={`录入时间：${formatShortDateTime(note.createdAt, nowAnchor)}`}>
                        {formatTimeHHMM(note.createdAt)} 录入
                      </span>
                      {#if grp}
                        <span class="meta-dot">
                          <span class="dot" style={`background:${grp.color}`}></span>
                          {grp.name}
                        </span>
                      {/if}
                      <span
                        class="meta-status"
                        class:is-done={note.isDone || note.isArchived}
                      >
                        {note.isArchived ? '已归档' : note.isDone ? '已完成' : '进行中'}
                      </span>
                      {#if crossDayDone && note.doneAt !== null}
                        <span class="meta-done-day">
                          完成于 {formatShortDateTime(note.doneAt, nowAnchor)}
                        </span>
                      {/if}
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
            </div>
          {/if}
        </section>
      {/each}
      {#if remainingArchiveCount > 0}
        <button
          type="button"
          class="archive-load-more-btn"
          onclick={() => {
            archiveRenderLimit += ARCHIVE_PAGE_SIZE;
          }}
        >
          加载更多历史记录（剩余 {remainingArchiveCount} 条）
        </button>
      {/if}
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
    gap: 6px;
  }

  .archive-tab-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
    border-radius: 9px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
  }

  .archive-tab-btn {
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11.5px;
    padding: 4px 10px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }

  .archive-tab-btn.is-active {
    background: var(--bg-card);
    color: var(--accent);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
  }

  .trash-count-badge {
    padding: 0 5px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 10px;
    font-weight: 600;
    line-height: 1.45;
  }

  .trash-empty-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-card);
    color: var(--danger);
    font-size: 10.5px;
    font-weight: 500;
    padding: 2px 7px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .trash-empty-btn.is-armed {
    background: var(--danger);
    border-color: var(--danger);
    color: #ffffff;
    font-weight: 600;
  }

  .trash-empty-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .archive-link {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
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

  .archive-range-row {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 3px;
    padding: 3px;
    border-radius: 9px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
  }

  .range-chip {
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    padding: 4px 2px;
    cursor: pointer;
    text-align: center;
    white-space: nowrap;
  }

  .range-chip.is-active {
    background: var(--bg-card);
    color: var(--accent);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
  }

  .archive-filter-row {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .filter-chip {
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    border-radius: 999px;
    font-size: 10.5px;
    padding: 2.5px 8px;
    cursor: pointer;
    white-space: nowrap;
  }

  .filter-chip.is-active {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 500;
  }

  .back-btn {
    margin-left: auto;
    border: 0;
    background: transparent;
    color: var(--accent);
    font-size: 11.5px;
    cursor: pointer;
    padding: 2px 4px;
    white-space: nowrap;
  }

  .archive-summary-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 8px;
    border-radius: 8px;
    background: var(--bg-chip);
    font-size: 11px;
    color: var(--text-secondary);
  }

  .summary-text {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .summary-text strong {
    color: var(--text-primary);
    font-weight: 600;
  }

  .copy-summary-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-card);
    color: var(--accent);
    font-size: 10.5px;
    font-weight: 500;
    padding: 2px 7px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .copy-summary-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .archive-list {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-right: 2px;
  }

  .empty-tip {
    text-align: center;
    padding: 34px 12px;
    font-size: 12px;
    color: var(--text-muted);
  }

  .archive-day-group {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .archive-day-header {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 100%;
    padding: 3px 4px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11.5px;
    cursor: pointer;
    text-align: left;
  }

  .archive-day-header:hover {
    background: var(--bg-chip);
  }

  .day-chevron {
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .day-primary {
    font-weight: 600;
    color: var(--text-primary);
  }

  .day-primary.is-today {
    color: var(--accent);
  }

  .day-secondary {
    font-size: 11px;
    color: var(--text-muted);
  }

  .day-stat {
    margin-left: auto;
    font-size: 10.5px;
    color: var(--text-muted);
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--bg-chip);
    flex-shrink: 0;
  }

  .archive-day-items {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .archive-card {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 7px 9px;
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

  .meta-time {
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .meta-status.is-done {
    color: var(--accent);
  }

  .meta-done-day {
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

  .archive-load-more-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    margin: 4px 0 2px;
    padding: 6px 10px;
    border-radius: 8px;
    border: 1px dashed var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 11px;
    line-height: 16px;
    cursor: pointer;
  }

  .archive-load-more-btn:hover {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
