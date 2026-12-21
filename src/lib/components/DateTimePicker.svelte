<script module lang="ts">
  export type RemindPresetId = '30m' | '1h' | 'tonight' | 'tomorrow-9';

  export interface RemindPreset {
    id: RemindPresetId;
    label: string;
    at: number;
    resolveAt: (nowMs?: number) => number;
  }

  const MINUTE_MS = 60_000;

  export function roundUpToMinute(ms: number): number {
    return Math.ceil(ms / MINUTE_MS) * MINUTE_MS;
  }

  function pad2(n: number): string {
    return String(n).padStart(2, '0');
  }

  function atLocalClock(base: Date, dayOffset: number, hour: number, minute = 0): number {
    return new Date(
      base.getFullYear(),
      base.getMonth(),
      base.getDate() + dayOffset,
      hour,
      minute,
      0,
      0
    ).getTime();
  }

  export function formatLocalDateInput(ms: number = Date.now()): string {
    const d = new Date(ms);
    return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
  }

  export function buildRemindPresets(nowMs: number = Date.now()): RemindPreset[] {
    const now = new Date(nowMs);
    const list: RemindPreset[] = [
      {
        id: '30m',
        label: '30 分钟后',
        at: roundUpToMinute(nowMs + 30 * MINUTE_MS),
        resolveAt: (clickNow = Date.now()) => roundUpToMinute(clickNow + 30 * MINUTE_MS)
      },
      {
        id: '1h',
        label: '1 小时后',
        at: roundUpToMinute(nowMs + 60 * MINUTE_MS),
        resolveAt: (clickNow = Date.now()) => roundUpToMinute(clickNow + 60 * MINUTE_MS)
      }
    ];
    const tonight = atLocalClock(now, 0, 20);
    if (tonight - nowMs >= 30 * MINUTE_MS) {
      list.push({
        id: 'tonight',
        label: '今晚 20:00',
        at: tonight,
        resolveAt: (clickNow = Date.now()) => {
          const freshTonight = atLocalClock(new Date(clickNow), 0, 20);
          return freshTonight > clickNow
            ? freshTonight
            : roundUpToMinute(clickNow + 30 * MINUTE_MS);
        }
      });
    }
    list.push({
      id: 'tomorrow-9',
      label: '明早 9:00',
      at: atLocalClock(now, 1, 9),
      resolveAt: (clickNow = Date.now()) => atLocalClock(new Date(clickNow), 1, 9)
    });
    return list;
  }

  const HOURS: readonly string[] = Array.from({ length: 24 }, (_, i) => pad2(i));
  const MINUTES: readonly string[] = Array.from({ length: 60 }, (_, i) => pad2(i));
</script>

<script lang="ts">
  interface Props {
    value?: string;
    minDate?: string;
    invalid?: boolean;
    compact?: boolean;
    autoDefaultTime?: boolean;
    onchange?: (next: string) => void;
  }

  let {
    value = $bindable(''),
    minDate,
    invalid = false,
    compact = false,
    autoDefaultTime = false,
    onchange
  }: Props = $props();

  let dateInputEl = $state<HTMLInputElement | null>(null);

  const effectiveMinDate = $derived(minDate ?? formatLocalDateInput());

  const parts = $derived.by(() => {
    const match = /^(\d{4}-\d{2}-\d{2})T(\d{2}):(\d{2})/.exec(value.trim());
    if (!match) {
      return { date: '', hour: '', minute: '' };
    }
    return { date: match[1], hour: match[2], minute: match[3] };
  });

  export function focus(): void {
    dateInputEl?.focus();
  }

  function defaultHourMinute(selectedDate?: string): { hour: string; minute: string } {
    if (autoDefaultTime) {
      const nowMs = Date.now();
      const todayStr = formatLocalDateInput(nowMs);
      const target = new Date(roundUpToMinute(nowMs + 60 * 60_000));
      if (selectedDate === todayStr && formatLocalDateInput(target.getTime()) !== todayStr) {
        return { hour: '23', minute: '59' };
      }
      return {
        hour: pad2(target.getHours()),
        minute: pad2(target.getMinutes())
      };
    }
    return { hour: '09', minute: '00' };
  }

  function commit(next: string): void {
    value = next;
    onchange?.(next);
  }

  function handleDateChange(event: Event): void {
    const nextDate = (event.currentTarget as HTMLInputElement).value.trim();
    if (!nextDate) {
      commit('');
      return;
    }
    if (parts.hour && parts.minute) {
      commit(`${nextDate}T${parts.hour}:${parts.minute}`);
      return;
    }
    const def = defaultHourMinute(nextDate);
    commit(`${nextDate}T${def.hour}:${def.minute}`);
  }

  function handleHourChange(event: Event): void {
    const nextHour = (event.currentTarget as HTMLSelectElement).value;
    if (!nextHour) {
      commit('');
      return;
    }
    const datePart = parts.date || formatLocalDateInput();
    const minutePart = parts.minute || '00';
    commit(`${datePart}T${nextHour}:${minutePart}`);
  }

  function handleMinuteChange(event: Event): void {
    const nextMinute = (event.currentTarget as HTMLSelectElement).value;
    if (!nextMinute) {
      commit('');
      return;
    }
    const datePart = parts.date || formatLocalDateInput();
    const hourPart = parts.hour || String(new Date().getHours()).padStart(2, '0');
    commit(`${datePart}T${hourPart}:${nextMinute}`);
  }
</script>

<div class="dt-picker" class:is-compact={compact} class:is-invalid={invalid}>
  <input
    bind:this={dateInputEl}
    type="date"
    class="dt-date"
    aria-label="提醒日期"
    min={effectiveMinDate}
    value={parts.date}
    onchange={handleDateChange}
  />

  <div class="dt-time">
    <select
      class="dt-select"
      aria-label="小时"
      value={parts.hour}
      onchange={handleHourChange}
    >
      {#if !parts.hour}
        <option value="">--</option>
      {/if}
      {#each HOURS as h (h)}
        <option value={h}>{h}</option>
      {/each}
    </select>
    <span class="dt-colon" aria-hidden="true">:</span>
    <select
      class="dt-select"
      aria-label="分钟"
      value={parts.minute}
      onchange={handleMinuteChange}
    >
      {#if !parts.minute}
        <option value="">--</option>
      {/if}
      {#each MINUTES as m (m)}
        <option value={m}>{m}</option>
      {/each}
    </select>
  </div>
</div>

<style>
  .dt-picker {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    flex: 1 1 0;
    min-width: 0;
    width: 100%;
  }

  .dt-date {
    flex: 1 1 124px;
    min-width: 118px;
    max-width: 100%;
    height: 28px;
    padding: 0 6px;
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.12));
    border-radius: var(--radius-input, 6px);
    background: var(--bg-input, transparent);
    color: var(--text-primary);
    font-family: inherit;
    font-size: var(--zm-font-body, 12px);
    font-variant-numeric: tabular-nums;
    outline: none;
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }

  .dt-time {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .dt-select {
    height: 28px;
    min-width: 44px;
    padding: 0 4px;
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.12));
    border-radius: var(--radius-input, 6px);
    background: var(--bg-input, transparent);
    color: var(--text-primary);
    font-family: inherit;
    font-size: var(--zm-font-body, 12px);
    font-variant-numeric: tabular-nums;
    text-align: center;
    outline: none;
    cursor: pointer;
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }

  .dt-colon {
    color: var(--text-muted);
    font-size: var(--zm-font-body, 12px);
    font-weight: 600;
    line-height: 1;
    user-select: none;
    -webkit-user-select: none;
  }

  .dt-picker.is-compact .dt-date,
  .dt-picker.is-compact .dt-select {
    height: 26px;
    font-size: 11.5px;
  }

  .dt-picker.is-compact .dt-select {
    min-width: 40px;
    padding: 0 3px;
  }

  .dt-picker.is-compact .dt-colon {
    font-size: 11.5px;
  }

  .dt-date:focus,
  .dt-select:focus {
    border-color: var(--accent);
    box-shadow: var(--focus-ring, 0 0 0 2px var(--accent-soft));
  }

  .dt-picker.is-invalid .dt-date,
  .dt-picker.is-invalid .dt-select {
    border-color: var(--danger, #e5484d);
  }

  @media (prefers-reduced-motion: reduce) {
    .dt-date,
    .dt-select {
      transition-duration: 0ms;
    }
  }
</style>
