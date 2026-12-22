<script lang="ts">
  import type { GroupDto } from '../ipc/types';

  interface Props {
    groups: GroupDto[];
    value: string | null;
    onchange: (groupId: string | null) => void;
    /** `dot`: compact colored dot inside an input row; `chip`: dot + group name */
    variant?: 'dot' | 'chip';
    /** `dropdown`: vertical list below; `strip`: one horizontal row above (short windows) */
    menu?: 'dropdown' | 'strip';
    noneLabel?: string;
    onopenchange?: (open: boolean) => void;
  }

  let {
    groups,
    value,
    onchange,
    variant = 'dot',
    menu = 'dropdown',
    noneLabel = '无分组',
    onopenchange
  }: Props = $props();

  let open = $state(false);
  let rootEl = $state<HTMLSpanElement | null>(null);

  const current = $derived(value ? groups.find((g) => g.id === value) ?? null : null);
  const triggerTitle = $derived(
    variant === 'chip'
      ? current
        ? `分组：${current.name} · 点击修改`
        : `${noneLabel} · 点击设置分组`
      : current
        ? `记到「${current.name}」· 点击切换分组`
        : `${noneLabel} · 点击选择分组`
  );

  function setOpen(next: boolean): void {
    if (open === next) return;
    open = next;
    onopenchange?.(next);
  }

  function pick(groupId: string | null): void {
    setOpen(false);
    if (groupId !== value) onchange(groupId);
  }

  $effect(() => {
    if (!open || typeof window === 'undefined') return;
    const onPointerDown = (event: PointerEvent): void => {
      const target = event.target as Node | null;
      if (target && rootEl?.contains(target)) return;
      setOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        setOpen(false);
      }
    };
    const onBlur = (): void => {
      setOpen(false);
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('blur', onBlur);
    };
  });
</script>

<span bind:this={rootEl} class="group-picker" class:is-open={open}>
  <button
    type="button"
    class="group-picker-trigger"
    class:is-chip={variant === 'chip'}
    class:is-none={!current}
    title={triggerTitle}
    aria-label={triggerTitle}
    aria-haspopup="listbox"
    aria-expanded={open}
    onmousedown={(e) => e.preventDefault()}
    onclick={() => setOpen(!open)}
  >
    <span
      class="group-picker-dot"
      class:is-none={!current}
      style={current ? `background:${current.color}` : undefined}
    ></span>
    {#if variant === 'chip'}
      <span class="group-picker-name">{current ? current.name : noneLabel}</span>
    {/if}
  </button>

  {#if open}
    <div
      class="group-picker-menu zm-scroll"
      class:is-strip={menu === 'strip'}
      role="listbox"
      aria-label="选择分组"
    >
      <button
        type="button"
        class="group-picker-option"
        class:is-selected={value === null}
        role="option"
        aria-selected={value === null}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => pick(null)}
      >
        <span class="group-picker-dot is-none"></span>
        <span class="group-picker-option-name">{noneLabel}</span>
      </button>
      {#each groups as group (group.id)}
        <button
          type="button"
          class="group-picker-option"
          class:is-selected={value === group.id}
          role="option"
          aria-selected={value === group.id}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => pick(group.id)}
        >
          <span class="group-picker-dot" style={`background:${group.color}`}></span>
          <span class="group-picker-option-name">{group.name}</span>
        </button>
      {/each}
    </div>
  {/if}
</span>

<style>
  .group-picker {
    position: relative;
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }

  .group-picker.is-open {
    z-index: 40;
  }

  .group-picker-trigger {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--text-secondary);
    font-family: inherit;
    cursor: pointer;
    transition: background-color 140ms ease, box-shadow 140ms ease;
  }

  .group-picker-trigger:hover,
  .group-picker.is-open .group-picker-trigger {
    background: var(--bg-chip, rgba(15, 23, 42, 0.06));
  }

  .group-picker-trigger:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px var(--accent-soft);
  }

  .group-picker-trigger.is-chip {
    width: auto;
    height: auto;
    padding: 1px 8px 1px 6px;
    background: var(--bg-chip, rgba(15, 23, 42, 0.05));
    font-size: 10.5px;
    line-height: 1.5;
  }

  .group-picker-trigger.is-chip.is-none {
    background: transparent;
    color: var(--text-muted);
  }

  .group-picker-trigger.is-chip:hover,
  .group-picker.is-open .group-picker-trigger.is-chip {
    background: var(--accent-soft);
    color: var(--text-primary);
  }

  .group-picker-name {
    max-width: 96px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .group-picker-dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex-shrink: 0;
    box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.08);
  }

  .group-picker-dot.is-none {
    background: transparent;
    box-shadow: none;
    border: 1.5px solid var(--text-muted, rgba(120, 120, 128, 0.7));
    box-sizing: border-box;
  }

  .group-picker-menu {
    position: absolute;
    top: calc(100% + 6px);
    left: -4px;
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 132px;
    max-width: 200px;
    max-height: 220px;
    overflow-y: auto;
    padding: 4px;
    border-radius: 10px;
    background: var(--bg-popover, rgba(255, 255, 255, 0.96));
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.1));
    box-shadow: var(--shadow-popover, 0 10px 28px rgba(0, 0, 0, 0.16));
    -webkit-backdrop-filter: blur(18px) saturate(150%);
    backdrop-filter: blur(18px) saturate(150%);
    animation: zm-group-picker-in 130ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .group-picker-menu.is-strip {
    top: auto;
    bottom: calc(100% + 8px);
    flex-direction: row;
    align-items: center;
    gap: 2px;
    min-width: 0;
    max-width: min(300px, calc(100vw - 24px));
    max-height: none;
    overflow-x: auto;
    overflow-y: hidden;
    padding: 3px;
    border-radius: 999px;
    scrollbar-width: none;
  }

  .group-picker-menu.is-strip::-webkit-scrollbar {
    display: none;
  }

  .group-picker-option {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 5px 8px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-family: inherit;
    font-size: 11.5px;
    line-height: 1.25;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
    transition: background-color 120ms ease;
  }

  .group-picker-menu.is-strip .group-picker-option {
    width: auto;
    flex-shrink: 0;
    gap: 5px;
    padding: 3px 9px 3px 7px;
    border-radius: 999px;
    font-size: 11px;
  }

  .group-picker-option:hover {
    background: var(--bg-surface-hover, var(--bg-chip, rgba(15, 23, 42, 0.06)));
  }

  .group-picker-option.is-selected {
    background: var(--accent-soft);
    font-weight: 600;
  }

  .group-picker-option-name {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  @keyframes zm-group-picker-in {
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
    .group-picker-menu {
      animation: none;
    }

    .group-picker-trigger,
    .group-picker-option {
      transition-duration: 0ms;
    }
  }
</style>
