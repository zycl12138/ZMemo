<script lang="ts">
  import { untrack } from 'svelte';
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
    INITIAL_PURGE_CONFIRM_STATE,
    PURGE_CONFIRM_TIMEOUT_MS,
    evaluatePurgeConfirmClick,
    filterHistoryNotes,
    isPurgeArmed,
    resetPurgeConfirm,
    shouldShowTrashSearch,
    summarizeHistoryNotes,
    type HistoryScopeKind,
    type HistoryTimeRangeKind,
    type PurgeConfirmState
  } from '../../../lib/utils/archiveFilter';
  import {
    formatShortDateTime,
    formatTimeHHMM,
    groupNotesByCreatedDay,
    isSameLocalDay
  } from '../../../lib/utils/format';
  import { copyPlainText } from '../../../lib/utils/clipboard';
  import { isNotePrivate, PRIVACY_PALETTE_TITLE } from '../../../lib/utils/privacyMask';
  import { richHtmlToPlainText, splitTextWithLinks } from '../../../lib/utils/richtext';

  type ViewModeKind = 'history' | 'trash';

  interface Props {
    mode?: ViewModeKind;
    groups: GroupDto[];
    refreshToken: number;
    nowTick?: number;
    onrestore: (note: NoteDto) => Promise<void>;
    ondelete: (note: NoteDto) => Promise<void>;
    onchanged?: () => Promise<void>;
    ontrashcountchange?: (count: number) => void;
    onnotify?: (message: string) => void;
  }

  let {
    mode = 'history',
    groups,
    refreshToken,
    nowTick,
    onrestore,
    ondelete,
    onchanged,
    ontrashcountchange,
    onnotify
  }: Props = $props();

  const RANGE_OPTIONS: readonly { id: HistoryTimeRangeKind; label: string }[] = [
    { id: 'all', label: '全部' },
    { id: 'today', label: '今天' },
    { id: 'week', label: '本周' },
    { id: '30d', label: '近30天' }
  ];

  const SCOPE_OPTIONS: readonly { id: HistoryScopeKind; label: string }[] = [
    { id: 'completed', label: '已完成/归档' },
    { id: 'all', label: '含进行中' },
    { id: 'archived', label: '仅归档' }
  ];

  let search = $state('');
  let rangeKind = $state<HistoryTimeRangeKind>('all');
  let statusScope = $state<HistoryScopeKind>('completed');
  let collapsedDays = $state<Record<string, boolean>>({});
  let results = $state<NoteDto[]>([]);
  let trashItems = $state<NoteDto[]>([]);
  let loading = $state(false);
  let trashLoading = $state(false);
  let trashBusy = $state(false);
  let emptyTrashArmed = $state(false);
  let purgeConfirm = $state<PurgeConfirmState>(INITIAL_PURGE_CONFIRM_STATE);
  let copiedFeedback = $state(false);
  let nowAnchor = $state(Date.now());
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let copyFeedbackTimer: ReturnType<typeof setTimeout> | null = null;
  let purgeResetTimer: ReturnType<typeof setTimeout> | null = null;
  let emptyTrashResetTimer: ReturnType<typeof setTimeout> | null = null;
  let fetchSeq = 0;
  let trashFetchSeq = 0;

  const groupMap = $derived(new Map(groups.map((g) => [g.id, g])));

  function clearPurgeConfirm(): void {
    if (purgeResetTimer) {
      clearTimeout(purgeResetTimer);
      purgeResetTimer = null;
    }
    if (purgeConfirm.armedId !== null) {
      purgeConfirm = resetPurgeConfirm();
    }
  }

  function clearEmptyTrashConfirm(): void {
    if (emptyTrashResetTimer) {
      clearTimeout(emptyTrashResetTimer);
      emptyTrashResetTimer = null;
    }
    if (emptyTrashArmed) {
      emptyTrashArmed = false;
    }
  }

  function clearAllConfirmations(): void {
    clearPurgeConfirm();
    clearEmptyTrashConfirm();
  }

  async function fetchTrash(seq: number, isAlive: () => boolean): Promise<void> {
    trashLoading = true;
    try {
      const items = await listDeletedNotes();
      if (!isAlive() || seq !== trashFetchSeq) return;
      trashItems = items;
      ontrashcountchange?.(items.length);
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
    if (mode !== 'history') return;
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
    if (mode !== 'trash') return;
    let alive = true;
    const seq = ++trashFetchSeq;
    void fetchTrash(seq, () => alive);
    return () => {
      alive = false;
    };
  });

  // Reset transient confirmations when switching between history and trash
  $effect(() => {
    void mode;
    untrack(() => {
      clearAllConfirmations();
    });
  });

  // Click anywhere outside armed danger buttons cancels confirmation
  $effect(() => {
    if (!emptyTrashArmed && purgeConfirm.armedId === null) return;
    const handleOutsideClick = (event: MouseEvent): void => {
      const target = event.target as HTMLElement | null;
      if (target?.closest('[data-confirm-danger="true"]')) return;
      clearAllConfirmations();
    };
    window.addEventListener('mousedown', handleOutsideClick, true);
    return () => {
      window.removeEventListener('mousedown', handleOutsideClick, true);
    };
  });

  $effect(() => {
    return () => {
      if (copyFeedbackTimer) {
        clearTimeout(copyFeedbackTimer);
        copyFeedbackTimer = null;
      }
      if (purgeResetTimer) {
        clearTimeout(purgeResetTimer);
        purgeResetTimer = null;
      }
      if (emptyTrashResetTimer) {
        clearTimeout(emptyTrashResetTimer);
        emptyTrashResetTimer = null;
      }
    };
  });

  $effect(() => {
    if (typeof nowTick === 'number' && Number.isFinite(nowTick)) {
      nowAnchor = nowTick;
    }
  });

  const visibleItems = $derived.by(() =>
    filterHistoryNotes(results, {
      rangeKind,
      scope: statusScope,
      nowAnchor
    })
  );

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
    void statusScope;
    void mode;
    archiveRenderLimit = ARCHIVE_PAGE_SIZE;
    trashRenderLimit = TRASH_PAGE_SIZE;
  });

  function maybeLoadMoreArchive(): void {
    if (!archiveListEl) return;
    const nearBottom =
      archiveListEl.scrollTop + archiveListEl.clientHeight >= archiveListEl.scrollHeight - 140;
    if (!nearBottom) return;
    if (mode === 'trash') {
      if (remainingTrashCount > 0) trashRenderLimit += TRASH_PAGE_SIZE;
    } else if (remainingArchiveCount > 0) {
      archiveRenderLimit += ARCHIVE_PAGE_SIZE;
    }
  }

  const summaryStats = $derived(summarizeHistoryNotes(visibleItems));

  function toggleDayCollapsed(dayKey: string): void {
    collapsedDays = {
      ...collapsedDays,
      [dayKey]: !collapsedDays[dayKey]
    };
  }

  async function handleRestoreTrash(note: NoteDto): Promise<void> {
    if (trashBusy) return;
    trashBusy = true;
    clearAllConfirmations();
    try {
      await restoreNote(note.id);
      trashItems = trashItems.filter((item) => item.id !== note.id);
      ontrashcountchange?.(trashItems.length);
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

  async function handlePurgeTrashClick(note: NoteDto): Promise<void> {
    if (trashBusy) return;
    clearEmptyTrashConfirm();
    const nowMs = Date.now();
    const result = evaluatePurgeConfirmClick(purgeConfirm, note.id, nowMs, PURGE_CONFIRM_TIMEOUT_MS);
    purgeConfirm = result.nextState;

    if (result.action === 'arm') {
      if (purgeResetTimer) clearTimeout(purgeResetTimer);
      purgeResetTimer = setTimeout(() => {
        purgeResetTimer = null;
        purgeConfirm = resetPurgeConfirm();
      }, PURGE_CONFIRM_TIMEOUT_MS);
      return;
    }

    if (purgeResetTimer) {
      clearTimeout(purgeResetTimer);
      purgeResetTimer = null;
    }
    trashBusy = true;
    try {
      await purgeNote(note.id);
      trashItems = trashItems.filter((item) => item.id !== note.id);
      ontrashcountchange?.(trashItems.length);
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
    clearPurgeConfirm();
    if (!emptyTrashArmed) {
      emptyTrashArmed = true;
      if (emptyTrashResetTimer) clearTimeout(emptyTrashResetTimer);
      emptyTrashResetTimer = setTimeout(() => {
        emptyTrashResetTimer = null;
        emptyTrashArmed = false;
      }, PURGE_CONFIRM_TIMEOUT_MS);
      return;
    }
    clearEmptyTrashConfirm();
    trashBusy = true;
    try {
      const removed = await emptyTrash();
      trashItems = [];
      ontrashcountchange?.(0);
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

  const showTrashSearch = $derived(shouldShowTrashSearch(trashItems.length, search));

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
    {#if mode === 'history'}
      <!-- Layer 1: Search + Compact Copy Summary -->
      <div class="history-top-row">
        <div class="search-box">
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d={ICONS.search} />
          </svg>
          <input
            type="text"
            bind:value={search}
            placeholder="搜索历史记录…"
            aria-label="搜索历史记录"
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
          {:else if summaryStats.total > 0}
            <span class="search-count-hint">{summaryStats.total}条</span>
          {/if}
        </div>

        <button
          type="button"
          class="copy-summary-btn"
          class:is-copied={copiedFeedback}
          disabled={dayGroups.length === 0}
          title="按天复制当前筛选范围的复盘文本（方便写日报/周报）"
          onclick={() => void handleCopySummary()}
        >
          {#if !copiedFeedback}
            <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d={ICONS.copy} />
            </svg>
          {/if}
          <span>{copiedFeedback ? '已复制 ✓' : '复制复盘'}</span>
        </button>
      </div>

      <!-- Layer 2: Compact Range Pills + Scope Selector -->
      <div class="history-filter-row">
        <div class="range-pills" role="tablist" aria-label="按时间范围筛选">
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

        <select
          class="scope-select"
          bind:value={statusScope}
          aria-label="历史记录状态筛选"
        >
          {#each SCOPE_OPTIONS as opt (opt.id)}
            <option value={opt.id}>{opt.label}</option>
          {/each}
        </select>
      </div>
    {:else}
      <!-- Trash Minimal Header -->
      <div class="trash-bar">
        <span class="trash-hint">
          30 天后自动清理{#if trashItems.length > 0}<span class="trash-hint-count"> · {trashItems.length} 条</span>{/if}
        </span>
        <button
          type="button"
          class="trash-empty-btn"
          class:is-armed={emptyTrashArmed}
          data-confirm-danger="true"
          disabled={trashBusy || trashItems.length === 0}
          onclick={() => void handleEmptyTrash()}
        >
          {emptyTrashArmed ? '确认清空？' : '清空'}
        </button>
      </div>

      {#if showTrashSearch}
        <div class="search-box">
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d={ICONS.search} />
          </svg>
          <input
            type="text"
            bind:value={search}
            placeholder="搜索回收站备忘…"
            aria-label="搜索回收站备忘"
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
      {/if}
    {/if}
  </div>

  <div
    bind:this={archiveListEl}
    class="archive-list zm-scroll"
    onscroll={maybeLoadMoreArchive}
  >
    {#if mode === 'trash'}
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
            {@const purgeArmed = isPurgeArmed(purgeConfirm, note.id, Date.now(), PURGE_CONFIRM_TIMEOUT_MS)}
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

              <div class="archive-actions is-trash-actions">
                <button
                  type="button"
                  class="trash-row-btn is-accent"
                  title="恢复到待办清单"
                  disabled={trashBusy}
                  onclick={() => void handleRestoreTrash(note)}
                >
                  恢复
                </button>
                <button
                  type="button"
                  class="trash-row-btn is-danger"
                  class:is-armed={purgeArmed}
                  data-confirm-danger="true"
                  title={purgeArmed ? '再次点击将永久删除，不可恢复' : '彻底删除（需二次确认）'}
                  disabled={trashBusy}
                  onclick={() => void handlePurgeTrashClick(note)}
                >
                  {purgeArmed ? '确认删？' : '彻底删'}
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
          : statusScope === 'archived'
            ? '暂无已归档记录'
            : rangeKind === 'all'
              ? '暂无已完成或已归档记录'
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
            <span class="day-stat">
              {statusScope === 'all' ? `完成 ${doneInDay}/${totalInDay}` : `${totalInDay} 条`}
            </span>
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
                        aria-label="恢复到主清单"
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
                      title="移入回收站"
                      aria-label="移入回收站"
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
    gap: 7px;
    padding: 4px 12px 10px;
    position: relative;
    z-index: 2;
  }

  .archive-top {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex-shrink: 0;
  }

  .history-top-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .search-box {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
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
    font-size: 12px;
    outline: none;
  }

  .search-count-hint {
    font-size: 10.5px;
    color: var(--text-muted);
    opacity: 0.78;
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
  }

  .clear-btn {
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: 14px;
    line-height: 1;
    cursor: pointer;
    padding: 0 2px;
  }

  .copy-summary-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 29px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-input);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 500;
    padding: 0 8px;
    cursor: pointer;
    flex-shrink: 0;
    white-space: nowrap;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .copy-summary-btn:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .copy-summary-btn.is-copied {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .copy-summary-btn:disabled {
    opacity: 0.42;
    cursor: default;
  }

  .history-filter-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .range-pills {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border-radius: 8px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    min-width: 0;
    flex: 1;
  }

  .range-chip {
    flex: 1;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    padding: 3px 4px;
    cursor: pointer;
    text-align: center;
    white-space: nowrap;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .range-chip:hover {
    color: var(--text-primary);
  }

  .range-chip.is-active {
    background: var(--bg-card);
    color: var(--accent);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
  }

  .scope-select {
    height: 25px;
    padding: 0 6px;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 11px;
    outline: none;
    cursor: pointer;
    flex-shrink: 0;
  }

  .scope-select:focus {
    border-color: var(--accent);
    color: var(--text-primary);
  }

  .trash-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 2px 2px;
    min-height: 26px;
  }

  .trash-hint {
    font-size: 11px;
    color: var(--text-muted);
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .trash-hint-count {
    opacity: 0.82;
    font-variant-numeric: tabular-nums;
  }

  .trash-empty-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-card);
    color: var(--danger, #e5484d);
    font-size: 11px;
    font-weight: 500;
    padding: 2.5px 8px;
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .trash-empty-btn:hover:not(:disabled):not(.is-armed) {
    background: rgba(229, 72, 77, 0.1);
    border-color: var(--danger, #e5484d);
  }

  .trash-empty-btn.is-armed {
    background: var(--danger, #e5484d);
    border-color: var(--danger, #e5484d);
    color: #ffffff;
    font-weight: 600;
  }

  .trash-empty-btn:disabled {
    opacity: 0.42;
    cursor: default;
  }

  .archive-link {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }

  .archive-list {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 9px;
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
    font-variant-numeric: tabular-nums;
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

  .archive-actions.is-trash-actions {
    gap: 4px;
  }

  .trash-row-btn {
    height: 24px;
    padding: 0 7px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 500;
    line-height: 1;
    cursor: pointer;
    white-space: nowrap;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }

  .trash-row-btn.is-accent:hover:not(:disabled) {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .trash-row-btn.is-danger:hover:not(:disabled):not(.is-armed) {
    background: rgba(229, 72, 77, 0.12);
    border-color: var(--danger, #e5484d);
    color: var(--danger, #e5484d);
  }

  .trash-row-btn.is-danger.is-armed {
    background: var(--danger, #e5484d);
    border-color: var(--danger, #e5484d);
    color: #ffffff;
    font-weight: 600;
  }

  .trash-row-btn:disabled {
    opacity: 0.45;
    cursor: default;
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
    color: var(--danger, #e5484d);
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
