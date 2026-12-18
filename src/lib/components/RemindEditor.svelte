<script lang="ts">
  import { fromDatetimeLocalValue, toDatetimeLocalValue } from '../utils/format';

  interface Props {
    value: number | null;
    onsave: (next: number | null) => void;
    oncancel: () => void;
  }

  let { value, onsave, oncancel }: Props = $props();

  interface Preset {
    label: string;
    at: number;
  }

  const MINUTE_MS = 60_000;

  let panelEl = $state<HTMLDivElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);
  let draft = $state('');
  let nowMs = $state(Date.now());

  function roundToMinute(ms: number): number {
    return Math.ceil(ms / MINUTE_MS) * MINUTE_MS;
  }

  function atClock(base: Date, dayOffset: number, hour: number, minute = 0): number {
    const d = new Date(base.getFullYear(), base.getMonth(), base.getDate() + dayOffset, hour, minute, 0, 0);
    return d.getTime();
  }

  const presets = $derived.by<Preset[]>(() => {
    const now = new Date(nowMs);
    const list: Preset[] = [
      { label: '30 分钟后', at: roundToMinute(nowMs + 30 * MINUTE_MS) },
      { label: '1 小时后', at: roundToMinute(nowMs + 60 * MINUTE_MS) }
    ];
    const tonight = atClock(now, 0, 20);
    if (tonight - nowMs >= 30 * MINUTE_MS) {
      list.push({ label: '今晚 20:00', at: tonight });
    }
    list.push({ label: '明早 9:00', at: atClock(now, 1, 9) });
    return list;
  });

  const draftMs = $derived(fromDatetimeLocalValue(draft));
  const draftInPast = $derived(draftMs !== null && draftMs <= nowMs);
  const canSave = $derived(draftMs !== null && !draftInPast && draftMs !== value);
  const minValue = $derived(toDatetimeLocalValue(roundToMinute(nowMs)));

  // Seed the draft once on open (default: existing time, else 1 hour from now)
  $effect(() => {
    const start = Date.now();
    nowMs = start;
    draft = toDatetimeLocalValue(
      value !== null && value > start ? value : roundToMinute(start + 60 * MINUTE_MS)
    );
    queueMicrotask(() => inputEl?.focus());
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
    nowMs = Date.now();
    if (!canSave || draftMs === null) return;
    onsave(draftMs);
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      oncancel();
    } else if (event.key === 'Enter' && !event.isComposing) {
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
    {#each presets as preset (preset.label)}
      <button
        type="button"
        class="remind-preset"
        onclick={() => onsave(preset.at)}
      >
        {preset.label}
      </button>
    {/each}
  </div>

  <div class="remind-custom-row">
    <input
      bind:this={inputEl}
      type="datetime-local"
      class="remind-input"
      class:is-invalid={draftInPast}
      min={minValue}
      bind:value={draft}
      oninput={() => {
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
      <span class="remind-hint">请选择晚于现在的时间</span>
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
    align-items: center;
    gap: 5px;
  }

  .remind-input {
    flex: 1;
    min-width: 0;
    height: 26px;
    padding: 0 6px;
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.12));
    border-radius: var(--radius-input, 6px);
    background: var(--bg-input, transparent);
    color: var(--text-primary);
    font-size: 11.5px;
    font-family: inherit;
    outline: none;
  }

  .remind-input:focus {
    border-color: var(--accent);
    box-shadow: var(--focus-ring, 0 0 0 2px var(--accent-soft));
  }

  .remind-input.is-invalid {
    border-color: var(--danger, #ff3b30);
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
