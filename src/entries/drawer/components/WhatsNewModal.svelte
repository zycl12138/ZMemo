<script lang="ts">
  import { fade } from 'svelte/transition';
  import { ICONS } from '../../../lib/components/icons';
  import ReleaseNotesView from '../../../lib/components/ReleaseNotesView.svelte';
  import {
    findReleaseNoteForVersion,
    normalizeReleaseVersion,
    type BundledReleaseNote
  } from '../../../lib/utils/releaseNotes';

  interface Props {
    currentVersion: string;
    notes: readonly BundledReleaseNote[];
    /** True when triggered automatically on first launch after an upgrade; false when opened manually to browse history. */
    isPostUpdate?: boolean;
    motionDuration?: (ms: number) => number;
    onclose: () => void;
  }

  let {
    currentVersion,
    notes,
    isPostUpdate = true,
    motionDuration = (ms) => ms,
    onclose
  }: Props = $props();

  const normalizedCurrent = $derived(normalizeReleaseVersion(currentVersion));
  const initialVersion = $derived(
    findReleaseNoteForVersion(notes, normalizedCurrent)?.version ?? notes[0]?.version ?? normalizedCurrent
  );

  let selectedVersion = $state<string>('');

  $effect(() => {
    const target = initialVersion;
    if (!selectedVersion || !notes.some((n) => n.version === selectedVersion)) {
      selectedVersion = target;
    }
  });

  const activeNote = $derived(
    notes.find((n) => n.version === selectedVersion) ?? notes[0] ?? null
  );
  const isShowingCurrent = $derived(
    activeNote ? normalizeReleaseVersion(activeNote.version) === normalizedCurrent : true
  );
</script>

<div
  class="whats-new-backdrop"
  role="dialog"
  aria-modal="true"
  aria-label={isPostUpdate ? `已升级到 v${normalizedCurrent}` : '版本更新亮点'}
  transition:fade={{ duration: motionDuration(140) }}
>
  <div class="whats-new-card">
    <div class="whats-new-head">
      <div class="whats-new-title-col">
        <div class="whats-new-badge-row">
          <span class="whats-new-spark" aria-hidden="true">✨</span>
          <span class="whats-new-heading">
            {#if isPostUpdate && isShowingCurrent}
              已升级到 v{activeNote?.version || normalizedCurrent}
            {:else}
              v{activeNote?.version || normalizedCurrent} 更新亮点
            {/if}
          </span>
        </div>
        <p class="whats-new-sub">
          {#if activeNote?.date}
            {activeNote.date} 发布 · 一眼看懂这次新增和变好用的地方
          {:else}
            一眼看懂这次新增和变好用的地方
          {/if}
        </p>
      </div>
      <button
        type="button"
        class="whats-new-close"
        aria-label="关闭更新说明"
        onclick={onclose}
      >
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
          <path d={ICONS.close} />
        </svg>
      </button>
    </div>

    {#if notes.length > 1}
      <div class="whats-new-tabs" role="tablist" aria-label="切换查看版本">
        {#each notes as item (item.version)}
          {@const active = item.version === activeNote?.version}
          <button
            type="button"
            role="tab"
            aria-selected={active}
            class="whats-new-tab"
            class:is-active={active}
            onclick={() => {
              selectedVersion = item.version;
            }}
          >
            v{item.version}
          </button>
        {/each}
      </div>
    {/if}

    <div class="whats-new-body zm-scroll">
      <ReleaseNotesView
        markdown={activeNote?.body}
        emptyText="本次为常规体验优化与稳定性提升，放心继续使用即可。"
      />
    </div>

    <div class="whats-new-foot">
      <span class="whats-new-tip">随时可在「设置 → 数据与关于」回看</span>
      <button type="button" class="whats-new-ok-btn" onclick={onclose}>
        知道了
      </button>
    </div>
  </div>
</div>

<style>
  .whats-new-backdrop {
    position: absolute;
    inset: 0;
    z-index: 41;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 14px;
    background: rgba(12, 16, 24, 0.42);
    border-radius: inherit;
  }

  .whats-new-card {
    width: 100%;
    max-width: 316px;
    max-height: calc(100% - 12px);
    background: var(--bg-popover);
    border: 1px solid var(--border-outer, var(--border-subtle));
    border-radius: 14px;
    padding: 13px 13px 12px;
    box-shadow: var(--shadow-popover);
    display: flex;
    flex-direction: column;
    gap: 9px;
    color: var(--text-primary);
  }

  .whats-new-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }

  .whats-new-title-col {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .whats-new-badge-row {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .whats-new-spark {
    font-size: 14px;
    line-height: 1;
  }

  .whats-new-heading {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text-primary);
    letter-spacing: -0.01em;
  }

  .whats-new-sub {
    margin: 0;
    font-size: 11px;
    line-height: 1.4;
    color: var(--text-muted);
  }

  .whats-new-close {
    width: 24px;
    height: 24px;
    border-radius: 7px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
  }

  .whats-new-close:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .whats-new-tabs {
    display: flex;
    align-items: center;
    gap: 5px;
    overflow-x: auto;
    padding-bottom: 1px;
  }

  .whats-new-tab {
    flex-shrink: 0;
    height: 22px;
    padding: 0 8px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-secondary);
    font-size: 10.5px;
    font-weight: 600;
    cursor: pointer;
  }

  .whats-new-tab:hover {
    color: var(--text-primary);
  }

  .whats-new-tab.is-active {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .whats-new-body {
    flex: 1;
    min-height: 90px;
    max-height: 310px;
    overflow-y: auto;
    padding-right: 2px;
  }

  .whats-new-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-top: 2px;
  }

  .whats-new-tip {
    font-size: 10.5px;
    color: var(--text-muted);
    min-width: 0;
  }

  .whats-new-ok-btn {
    flex-shrink: 0;
    height: 29px;
    padding: 0 14px;
    border-radius: 8px;
    border: 1px solid transparent;
    background: var(--accent);
    color: #fff;
    font-size: 12px;
    font-weight: 650;
    cursor: pointer;
  }

  .whats-new-ok-btn:hover {
    opacity: 0.92;
  }
</style>
