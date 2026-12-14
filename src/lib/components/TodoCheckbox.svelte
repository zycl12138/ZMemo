<script lang="ts">
  import { getSkinManifest } from '../skins/registry';
  import type { ConcreteSkinId } from '../skins/types';

  interface Props {
    checked: boolean;
    skinId: ConcreteSkinId;
    disabled?: boolean;
    ariaLabel?: string;
    ontoggle: () => void;
  }

  let {
    checked,
    skinId,
    disabled = false,
    ariaLabel = '切换完成状态',
    ontoggle
  }: Props = $props();

  let burst = $state(false);
  let burstTimer: ReturnType<typeof setTimeout> | null = null;

  const checkboxStyle = $derived(getSkinManifest(skinId).checkboxStyle);

  function handleClick(event: MouseEvent): void {
    event.stopPropagation();
    if (disabled) return;
    if (!checked) {
      burst = true;
      if (burstTimer) clearTimeout(burstTimer);
      burstTimer = setTimeout(() => {
        burst = false;
      }, 620);
    }
    ontoggle();
  }

  $effect(() => {
    return () => {
      if (burstTimer) clearTimeout(burstTimer);
    };
  });
</script>

<button
  type="button"
  class="zm-checkbox"
  class:is-checked={checked}
  class:is-burst={burst}
  data-style={checkboxStyle}
  aria-label={ariaLabel}
  aria-pressed={checked}
  {disabled}
  onclick={handleClick}
>
  {#if checkboxStyle === 'paw'}
    <svg viewBox="0 0 20 20" width="18" height="18" class="paw-svg" aria-hidden="true">
      <circle cx="5.2" cy="7.4" r="1.8" />
      <circle cx="8.3" cy="5.2" r="1.8" />
      <circle cx="11.9" cy="5.2" r="1.8" />
      <circle cx="14.9" cy="7.4" r="1.8" />
      <path d="M6.2 12.2 C6.2 9.9 13.8 9.9 13.8 12.2 C13.8 14.7 12.1 15.8 10 15.4 C7.9 15.8 6.2 14.7 6.2 12.2 Z" />
    </svg>
    {#if burst}
      <span class="burst-heart" aria-hidden="true">♥</span>
    {/if}
  {:else if checkboxStyle === 'strawberry'}
    <span class="strawberry-box">
      {#if checked}
        <svg viewBox="0 0 12 12" width="10" height="10" fill="none" aria-hidden="true">
          <path d="M2.2 6.2 L4.9 8.8 L9.8 3.4" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      {/if}
    </span>
    {#if burst}
      <span class="burst-sparkle s1" aria-hidden="true">✦</span>
      <span class="burst-sparkle s2" aria-hidden="true">✧</span>
    {/if}
  {:else if checkboxStyle === 'pixel'}
    <span class="pixel-box">
      {#if checked}
        <svg viewBox="0 0 10 10" width="10" height="10" shape-rendering="crispEdges" aria-hidden="true">
          <rect x="2" y="5" width="2" height="2" fill="currentColor" />
          <rect x="4" y="7" width="2" height="2" fill="currentColor" />
          <rect x="6" y="4" width="2" height="3" fill="currentColor" />
          <rect x="8" y="2" width="2" height="2" fill="currentColor" />
        </svg>
      {/if}
    </span>
  {:else if checkboxStyle === 'terminal'}
    <span class="terminal-box">
      {#if checked}
        <svg viewBox="0 0 12 12" width="10" height="10" fill="none" aria-hidden="true">
          <path d="M2 6.2 L4.8 9 L10 3" stroke="currentColor" stroke-width="1.8" stroke-linecap="square" />
        </svg>
      {/if}
    </span>
  {:else}
    <span class="round-box" class:is-cloud={checkboxStyle === 'cloud'} class:is-ink={checkboxStyle === 'ink'}>
      {#if checked}
        <svg viewBox="0 0 12 12" width="10" height="10" fill="none" aria-hidden="true">
          <path d="M2.3 6.2 L4.9 8.8 L9.7 3.5" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      {/if}
    </span>
  {/if}
</button>

<style>
  .zm-checkbox {
    position: relative;
    flex-shrink: 0;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    background: transparent;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    outline: none;
  }

  .zm-checkbox:focus-visible {
    box-shadow: 0 0 0 2px var(--accent-soft);
    border-radius: 6px;
  }

  .round-box {
    width: 17px;
    height: 17px;
    border-radius: 50%;
    border: 1.6px solid var(--text-muted);
    background: transparent;
    color: var(--accent-contrast);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background-color 140ms ease, border-color 140ms ease, transform 140ms ease;
  }

  .round-box.is-ink {
    border-radius: 4px;
    border-color: #7c5c3e;
  }

  .round-box.is-cloud {
    border-color: #8bb4e6;
    background: rgba(255, 255, 255, 0.72);
  }

  .zm-checkbox:hover .round-box {
    border-color: var(--accent);
  }

  .zm-checkbox.is-checked .round-box {
    background: var(--accent);
    border-color: var(--accent);
  }

  .zm-checkbox.is-burst .round-box {
    animation: zm-check-pop 280ms ease-out 1;
  }

  /* Creamy Puppy paw checkbox */
  .paw-svg {
    fill: transparent;
    stroke: #7c6450;
    stroke-width: 1.35;
    transition: fill 160ms ease, stroke 160ms ease, transform 160ms ease;
  }

  .zm-checkbox:hover .paw-svg {
    stroke: #ee8a9b;
  }

  .zm-checkbox.is-checked .paw-svg {
    fill: #ee8a9b;
    stroke: #ee8a9b;
  }

  .zm-checkbox.is-burst .paw-svg {
    animation: zm-check-pop 320ms ease-out 1;
  }

  .burst-heart {
    position: absolute;
    top: -10px;
    left: 5px;
    font-size: 11px;
    color: #ee8a9b;
    pointer-events: none;
    animation: zm-heart-float 580ms ease-out 1 forwards;
  }

  /* Strawberry Journal checkbox + sparkles */
  .strawberry-box {
    width: 17px;
    height: 17px;
    border-radius: 6px;
    border: 1.7px solid #e99bb3;
    background: rgba(255, 255, 255, 0.85);
    color: #ffffff;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background-color 150ms ease, border-color 150ms ease;
  }

  .zm-checkbox.is-checked .strawberry-box {
    background: #f06a8e;
    border-color: #f06a8e;
  }

  .zm-checkbox.is-burst .strawberry-box {
    animation: zm-check-pop 300ms ease-out 1;
  }

  .burst-sparkle {
    position: absolute;
    pointer-events: none;
    font-size: 10px;
    color: #f06a8e;
    animation: zm-sparkle-pop 560ms ease-out 1 forwards;
  }

  .burst-sparkle.s1 {
    top: -9px;
    right: -4px;
  }

  .burst-sparkle.s2 {
    bottom: -7px;
    left: -5px;
    color: #b48ce6;
  }

  /* Pixel Pet square checkbox */
  .pixel-box {
    width: 16px;
    height: 16px;
    border-radius: 2px;
    border: 2px solid #4a5d57;
    background: #ffffff;
    color: #ffffff;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .zm-checkbox.is-checked .pixel-box {
    background: #ff5d8f;
    border-color: #4a5d57;
  }

  /* Cyber Neon terminal checkbox */
  .terminal-box {
    width: 16px;
    height: 16px;
    border-radius: 3px;
    border: 1.5px solid rgba(31, 240, 255, 0.56);
    background: rgba(9, 13, 22, 0.65);
    color: #06101a;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: box-shadow 150ms ease, background-color 150ms ease;
  }

  .zm-checkbox:hover .terminal-box {
    border-color: #1ff0ff;
    box-shadow: 0 0 8px rgba(31, 240, 255, 0.36);
  }

  .zm-checkbox.is-checked .terminal-box {
    background: #1ff0ff;
    border-color: #1ff0ff;
    box-shadow: 0 0 10px rgba(31, 240, 255, 0.55);
  }

  @keyframes zm-check-pop {
    0% {
      transform: scale(0.82);
    }
    55% {
      transform: scale(1.22);
    }
    100% {
      transform: scale(1);
    }
  }

  @keyframes zm-sparkle-pop {
    0% {
      opacity: 0;
      transform: scale(0.4) translate3d(0, 2px, 0);
    }
    35% {
      opacity: 1;
      transform: scale(1.15) translate3d(0, -3px, 0);
    }
    100% {
      opacity: 0;
      transform: scale(0.8) translate3d(2px, -9px, 0);
    }
  }
</style>
