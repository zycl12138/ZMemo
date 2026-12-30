<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import {
    PRIVACY_MASK_COMPACT_HINT,
    PRIVACY_MASK_HINT
  } from '../utils/privacyMask';

  interface Props {
    masked: boolean;
    compact?: boolean;
    hint?: string;
    revealed?: boolean;
    allowHoverReveal?: boolean;
    onrevealchange?: (revealed: boolean) => void;
    children: Snippet;
  }

  const HOVER_REVEAL_DELAY_MS = 140;
  const LOCK_ICON_PATH =
    'M4.5 7.2V5.4a3.5 3.5 0 1 1 7 0v1.8M3.6 7.2h8.8a.9.9 0 0 1 .9.9v4.6a.9.9 0 0 1-.9.9H3.6a.9.9 0 0 1-.9-.9V8.1a.9.9 0 0 1 .9-.9Z';

  let {
    masked,
    compact = false,
    hint,
    revealed,
    allowHoverReveal = true,
    onrevealchange,
    children
  }: Props = $props();

  let hoverRevealed = $state(false);
  let pinnedRevealed = $state(false);
  let containerEl = $state<HTMLDivElement | null>(null);
  let hoverTimer: ReturnType<typeof setTimeout> | null = null;

  const isControlled = $derived(revealed !== undefined);
  const isRevealed = $derived(
    isControlled ? Boolean(revealed) : hoverRevealed || pinnedRevealed
  );
  const isActivelyMasked = $derived(masked && !isRevealed);
  const effectiveHint = $derived(
    hint ?? (compact ? PRIVACY_MASK_COMPACT_HINT : PRIVACY_MASK_HINT)
  );

  function clearHoverTimer(): void {
    if (hoverTimer !== null) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
  }

  function setRevealState(nextHover: boolean, nextPinned: boolean): void {
    const prev = isControlled ? Boolean(revealed) : hoverRevealed || pinnedRevealed;
    hoverRevealed = nextHover;
    pinnedRevealed = nextPinned;
    const next = nextHover || nextPinned;
    if (next !== prev) {
      onrevealchange?.(next);
    }
  }

  function collapseReveal(): void {
    clearHoverTimer();
    if (hoverRevealed || pinnedRevealed || (isControlled && Boolean(revealed))) {
      setRevealState(false, false);
    }
  }

  function activatePinnedReveal(): void {
    clearHoverTimer();
    setRevealState(false, true);
    queueMicrotask(() => {
      containerEl?.focus({ preventScroll: true });
    });
  }

  function handleMouseEnter(): void {
    if (!masked || !allowHoverReveal || pinnedRevealed || isRevealed) return;
    clearHoverTimer();
    hoverTimer = setTimeout(() => {
      hoverTimer = null;
      if (!masked || !allowHoverReveal || pinnedRevealed) return;
      setRevealState(true, false);
    }, HOVER_REVEAL_DELAY_MS);
  }

  function handleMouseLeave(): void {
    clearHoverTimer();
    if (!pinnedRevealed && (hoverRevealed || (isControlled && Boolean(revealed)))) {
      setRevealState(false, false);
    }
  }

  function handleMaskClick(event: MouseEvent): void {
    event.stopPropagation();
    activatePinnedReveal();
  }

  function handleMaskButtonKeydown(event: KeyboardEvent): void {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      event.stopPropagation();
      activatePinnedReveal();
    }
  }

  function handleFocusOut(event: FocusEvent): void {
    if (!isRevealed && !pinnedRevealed) return;
    const nextTarget = event.relatedTarget as Node | null;
    if (containerEl && nextTarget && containerEl.contains(nextTarget)) {
      return;
    }
    collapseReveal();
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && (isRevealed || pinnedRevealed)) {
      event.preventDefault();
      event.stopPropagation();
      collapseReveal();
    }
  }

  $effect(() => {
    if (!masked) {
      clearHoverTimer();
      const wasRevealed = untrack(() => hoverRevealed || pinnedRevealed);
      if (wasRevealed) {
        hoverRevealed = false;
        pinnedRevealed = false;
        onrevealchange?.(false);
      }
    }
  });

  $effect(() => {
    if (!allowHoverReveal) {
      clearHoverTimer();
      const shouldCollapseHover = untrack(() => hoverRevealed && !pinnedRevealed);
      if (shouldCollapseHover) {
        setRevealState(false, false);
      }
    }
  });

  $effect(() => {
    if (!masked || !isRevealed || typeof window === 'undefined') return;
    const onWindowBlur = (): void => {
      collapseReveal();
    };
    window.addEventListener('blur', onWindowBlur);
    return () => {
      window.removeEventListener('blur', onWindowBlur);
    };
  });

  $effect(() => {
    return () => {
      clearHoverTimer();
    };
  });
</script>

{#if !masked}
  {@render children()}
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={containerEl}
    class="privacy-mask-shell"
    class:is-compact={compact}
    class:is-revealed={!isActivelyMasked}
    data-privacy-masked={isActivelyMasked ? 'true' : 'false'}
    tabindex="-1"
    onmouseenter={handleMouseEnter}
    onmouseleave={handleMouseLeave}
    onfocusout={handleFocusOut}
    onkeydown={handleKeydown}
  >
    {#if isActivelyMasked}
      <button
        type="button"
        class="privacy-mask-cover"
        class:is-compact={compact}
        aria-label={effectiveHint}
        title={effectiveHint}
        onclick={handleMaskClick}
        onkeydown={handleMaskButtonKeydown}
      >
        <span class="privacy-mask-icon" aria-hidden="true">
          <svg
            viewBox="0 0 16 16"
            width="12"
            height="12"
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <path d={LOCK_ICON_PATH} />
          </svg>
        </span>
        <span class="privacy-mask-hint">{effectiveHint}</span>
      </button>
    {:else}
      <div class="privacy-mask-content">
        {@render children()}
      </div>
    {/if}
  </div>
{/if}

<style>
  .privacy-mask-shell {
    width: 100%;
    min-width: 0;
    outline: none;
  }

  .privacy-mask-cover {
    width: 100%;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle, rgba(15, 23, 42, 0.12));
    background-color: var(--surface-muted, var(--bg-chip, rgba(15, 23, 42, 0.055)));
    background-image: repeating-linear-gradient(
      -45deg,
      transparent 0,
      transparent 5px,
      var(--border-subtle, rgba(15, 23, 42, 0.08)) 5px,
      var(--border-subtle, rgba(15, 23, 42, 0.08)) 10px
    );
    color: var(--text-muted, #868a94);
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.35;
    text-align: left;
    cursor: pointer;
    transition: border-color 120ms ease, color 120ms ease;
  }

  .privacy-mask-cover.is-compact {
    padding: 3px 7px;
    gap: 5px;
    border-radius: 6px;
  }

  .privacy-mask-cover:hover,
  .privacy-mask-cover:focus-visible {
    border-color: var(--accent, #0a84ff);
    color: var(--text-secondary, #51545c);
    outline: none;
  }

  .privacy-mask-cover:focus-visible {
    box-shadow: var(--focus-ring, 0 0 0 2px rgba(10, 132, 255, 0.22));
  }

  .privacy-mask-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: var(--text-secondary, var(--text-muted, #868a94));
    opacity: 0.85;
  }

  .privacy-mask-hint {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    letter-spacing: 0.01em;
  }

  .privacy-mask-content {
    width: 100%;
    min-width: 0;
  }

  @media (prefers-reduced-motion: reduce) {
    .privacy-mask-cover {
      transition: none;
    }
  }
</style>
