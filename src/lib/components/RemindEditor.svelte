<script lang="ts">
  import DateTimePicker, {
    buildRemindPresets,
    formatLocalDateInput,
    roundUpToMinute
  } from './DateTimePicker.svelte';
  import { fromDatetimeLocalValue, toDatetimeLocalValue } from '../utils/format';

  interface Props {
    value: number | null;
    onsave: (next: number | null) => void;
    oncancel: () => void;
  }

  let { value, onsave, oncancel }: Props = $props();

  const MINUTE_MS = 60_000;

  let panelEl = $state<HTMLDivElement | null>(null);
  let pickerRef = $state<ReturnType<typeof DateTimePicker> | null>(null);
  let draft = $state('');
  let nowMs = $state(Date.now());

  const presets = $derived(buildRemindPresets(nowMs));
  const draftMs = $derived(fromDatetimeLocalValue(draft));
  const draftInPast = $derived(draftMs !== null && draftMs <= nowMs);
  const canSave = $derived(draftMs !== null && !draftInPast && draftMs !== value);
  const minDate = $derived(formatLocalDateInput(nowMs));

  // Seed the draft once on open (default: existing time, else 1 hour from now)
  $effect(() => {
    const start = Date.now();
    nowMs = start;
    draft = toDatetimeLocalValue(
      value !== null && value > start ? value : roundUpToMinute(start + 60 * MINUTE_MS)
    );
    queueMicrotask(() => pickerRef?.focus());
  });

  // Dismiss on outside pointer-down (ignores the trigger button that toggles this panel)
  $effect(() => {
    if (typeof window === 'undefined') return;
    const onPointerDown = (event: PointerEvent): void => {
      const target = event.target as Element | null;
      if (!target) return;
      if (panelEl?.contains(target)) return;
      if (target.closest('[data-remind-trigger]')) return;
      oncancel();
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
    };
  });

  function saveDraft(): void {
    const freshNow = Date.now();
    nowMs = freshNow;
    const ms = fromDatetimeLocalValue(draft);
    if (ms === null || ms <= freshNow || ms === value) return;
    onsave(ms);
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      oncancel();
    } else if (event.key === 'Enter' && !event.isComposing && event.keyCode !== 229) {
      event.preventDefault();
      event.stopPropagation();
      saveDraft();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  bind:this={panelEl}
  class="remind-editor"
  role="dialog"
  aria-label="设置提醒时间"
  tabindex="-1"
  onkeydown={handleKeydown}
>
  <div class="remind-presets">
    {#each presets as preset (preset.id)}
      <button
        type="button"
        class="remind-preset"
        onclick={() => {
          const freshNow = Date.now();
          nowMs = freshNow;
          onsave(preset.resolveAt(freshNow));
        }}
      >
        {preset.label}
      </button>
    {/each}
  </div>

  <div class="remind-custom-row">
    <DateTimePicker
      bind:this={pickerRef}
      bind:value={draft}
      {minDate}
      invalid={draftInPast}
      compact={true}
      autoDefaultTime={true}
      onchange={() => {
        nowMs = Date.now();
      }}
    />
    <button
      type="button"
      class="remind-btn is-primary"
      disabled={!canSave}
      onclick={saveDraft}
    >
      保存
    </button>
  </div>

  <div class="remind-footer">
    {#if draftInPast}
      <span class="remind-hint is-error">请选择晚于现在的时间</span>
    {:else if value !== null}
      <button type="button" class="remind-link is-danger" onclick={() => onsave(null)}>
        清除提醒
      </button>
    {:else}
      <span class="remind-hint">到点会弹出提醒卡片</span>
    {/if}
    <button type="button" class="remind-link" onclick={oncancel}>取消</button>
  </div>
</div>

<style>
  .remind-editor {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 100%;
    padding: 7px 8px;
    border-radius: 9px;
    background: var(--bg-card, rgba(255, 255, 255, 0.72));
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.1));
    box-shadow: 0 4px 14px rgba(15, 23, 42, 0.1);
    outline: none;
    animation: zm-remind-in 140ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .remind-presets {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .remind-preset {
    padding: 2px 8px;
    border: 1px solid transparent;
    border-radius: 999px;
    background: var(--bg-chip, rgba(15, 23, 42, 0.05));
    color: var(--text-secondary);
    font-size: 10.5px;
    line-height: 1.5;
    cursor: pointer;
    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
  }

  .remind-preset:hover {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .remind-custom-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .remind-btn {
    flex-shrink: 0;
    height: 26px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-input, 6px);
    font-size: 11.5px;
    cursor: pointer;
    transition: opacity 120ms ease;
  }

  .remind-btn.is-primary {
    background: var(--accent);
    color: var(--accent-contrast, #ffffff);
  }

  .remind-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .remind-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 16px;
  }

  .remind-hint {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .remind-hint.is-error {
    color: var(--danger, #ff3b30);
  }

  .remind-link {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-secondary);
    font-size: 10.5px;
    cursor: pointer;
  }

  .remind-link:hover {
    color: var(--text-primary);
  }

  .remind-link.is-danger {
    color: var(--danger, #ff3b30);
  }

  @keyframes zm-remind-in {
    from {
      opacity: 0;
      transform: translate3d(0, -3px, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .remind-editor {
      animation: none;
    }

    .remind-preset {
      transition-duration: 0ms;
    }
  }
</style>
