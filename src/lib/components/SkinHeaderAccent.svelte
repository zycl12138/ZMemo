<script lang="ts">
  import { hasActivePet } from '../pet/active.svelte';
  import { CREAMY_PUPPY_SVG, PIXEL_CLOUD_SVG, PIXEL_PET_SVG } from '../skins/mascots';
  import type { ConcreteSkinId } from '../skins/types';

  interface Props {
    skinId: ConcreteSkinId;
    celebrating?: boolean;
    doneCount?: number;
    totalCount?: number;
    compact?: boolean;
    hideMascot?: boolean;
  }

  let {
    skinId,
    celebrating = false,
    doneCount = 0,
    totalCount = 0,
    compact = false,
    hideMascot = false
  }: Props = $props();

  const petActive = $derived(hideMascot || hasActivePet());

  const filledHearts = $derived.by(() => {
    if (totalCount <= 0) return 1;
    const ratio = doneCount / totalCount;
    return Math.max(0, Math.min(5, Math.round(ratio * 5)));
  });

  const allDone = $derived(totalCount > 0 && doneCount >= totalCount);
</script>

{#if skinId === 'creamy-puppy' && !petActive}
  <div
    class="puppy-peek-bar"
    class:is-celebrating={celebrating}
    class:is-compact={compact}
    aria-hidden="true"
  >
    {@html CREAMY_PUPPY_SVG}
  </div>
{:else if skinId === 'pixel-pet'}
  <div
    class="pixel-stage"
    class:is-compact={compact}
    class:is-clear={allDone}
    aria-hidden="true"
  >
    <div class="pixel-clouds">
      <span class="pixel-cloud-item">{@html PIXEL_CLOUD_SVG}</span>
      <span class="pixel-cloud-item pixel-cloud-b">{@html PIXEL_CLOUD_SVG}</span>
    </div>
    <div class="pixel-hud">
      {#if !petActive}
        <div class="pixel-pet-avatar" class:is-happy={allDone || celebrating}>
          {@html PIXEL_PET_SVG}
        </div>
      {/if}
      <div class="pixel-hearts" title={`完成度 ${doneCount}/${totalCount}`}>
        {#each [0, 1, 2, 3, 4] as idx (idx)}
          <svg
            viewBox="0 0 9 8"
            width="11"
            height="10"
            shape-rendering="crispEdges"
            class="pixel-heart-icon"
            class:is-filled={idx < filledHearts}
          >
            <rect x="1" y="0" width="2" height="1" />
            <rect x="6" y="0" width="2" height="1" />
            <rect x="0" y="1" width="4" height="2" />
            <rect x="5" y="1" width="4" height="2" />
            <rect x="0" y="3" width="9" height="1" />
            <rect x="1" y="4" width="7" height="1" />
            <rect x="2" y="5" width="5" height="1" />
            <rect x="3" y="6" width="3" height="1" />
            <rect x="4" y="7" width="1" height="1" />
          </svg>
        {/each}
      </div>
      {#if allDone}
        <span class="pixel-clear-tag">CLEAR!</span>
      {/if}
    </div>
  </div>
{/if}

<style>
  .puppy-peek-bar {
    position: relative;
    display: flex;
    justify-content: flex-end;
    align-items: flex-end;
    height: 30px;
    margin-top: -16px;
    margin-bottom: 0;
    padding: 0 14px 0 0;
    pointer-events: none;
    z-index: 2;
    flex-shrink: 0;
  }

  .puppy-peek-bar.is-compact {
    height: 26px;
    margin-top: -4px;
    margin-bottom: 0;
    padding: 0 10px 0 0;
  }

  .puppy-peek-bar.is-compact :global(.mascot-puppy-svg) {
    height: 28px;
    width: auto;
  }

  :global(.puppy-tail) {
    transform-origin: 65px 32px;
  }

  :global(.puppy-ear-l) {
    transform-origin: 31.5px 21px;
  }

  :global(.puppy-ear-r) {
    transform-origin: 60.5px 21px;
  }

  :global(.puppy-heart) {
    opacity: 0;
  }

  .puppy-peek-bar.is-celebrating :global(.puppy-tail) {
    animation: zm-puppy-wag 560ms ease-in-out 2;
  }

  .puppy-peek-bar.is-celebrating :global(.puppy-ear-l),
  .puppy-peek-bar.is-celebrating :global(.puppy-ear-r) {
    animation: zm-puppy-ear-hop 460ms ease-in-out 2;
  }

  .puppy-peek-bar.is-celebrating :global(.puppy-heart) {
    animation: zm-heart-float 850ms ease-out 1;
  }

  .pixel-stage {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 34px;
    padding: 4px 10px 5px;
    margin: 0 2px;
    background: rgba(255, 255, 255, 0.28);
    border-bottom: 1.5px dashed rgba(74, 93, 87, 0.28);
    overflow: hidden;
    z-index: 2;
    flex-shrink: 0;
  }

  .pixel-stage.is-compact {
    min-height: 28px;
    padding: 3px 8px 4px;
  }

  /* Strictly confined to right-side sky zone so clouds never collide with hearts */
  .pixel-clouds {
    position: absolute;
    top: 0;
    right: 10px;
    bottom: 0;
    left: 132px;
    pointer-events: none;
    overflow: hidden;
    z-index: 1;
    opacity: 0.86;
  }

  .pixel-stage.is-clear .pixel-clouds {
    right: 74px;
  }

  .pixel-stage.is-compact .pixel-clouds {
    left: 112px;
    right: 8px;
  }

  .pixel-stage.is-compact.is-clear .pixel-clouds {
    right: 66px;
  }

  .pixel-cloud-item {
    position: absolute;
    top: 4px;
    left: 6px;
    animation: zm-cloud-drift 10s ease-in-out infinite;
  }

  .pixel-cloud-b {
    top: 15px;
    left: 56%;
    transform: scale(0.76);
    transform-origin: left top;
    animation: zm-cloud-drift 14s ease-in-out 1.5s infinite;
  }

  .pixel-stage.is-compact .pixel-cloud-b {
    display: none;
  }

  .pixel-hud {
    position: relative;
    z-index: 2;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .pixel-stage.is-compact .pixel-hud {
    gap: 6px;
  }

  .pixel-pet-avatar {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .pixel-stage.is-compact .pixel-pet-avatar :global(.pixel-pet-svg) {
    width: 20px;
    height: 20px;
  }

  .pixel-pet-avatar.is-happy {
    animation: zm-pet-bounce 620ms ease-in-out infinite;
  }

  .pixel-hearts {
    display: flex;
    align-items: center;
    gap: 3px;
    padding: 3px 6px;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.56);
    border: 1px solid rgba(74, 93, 87, 0.24);
    flex-shrink: 0;
  }

  .pixel-stage.is-compact .pixel-hearts {
    padding: 2px 5px;
    gap: 2px;
  }

  .pixel-heart-icon {
    fill: rgba(74, 93, 87, 0.22);
    transition: fill 160ms ease, transform 160ms ease;
  }

  .pixel-heart-icon.is-filled {
    fill: #ff5d8f;
  }

  .pixel-clear-tag {
    margin-left: auto;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.06em;
    padding: 1px 6px;
    border-radius: 3px;
    background: #ffd6e5;
    color: #364742;
    border: 1.5px solid #4a5d57;
    box-shadow: 1px 1px 0 rgba(74, 93, 87, 0.28);
    flex-shrink: 0;
  }

  @media (prefers-reduced-motion: reduce) {
    .puppy-peek-bar.is-celebrating :global(.puppy-tail),
    .puppy-peek-bar.is-celebrating :global(.puppy-ear-l),
    .puppy-peek-bar.is-celebrating :global(.puppy-ear-r),
    .pixel-cloud-item,
    .pixel-pet-avatar.is-happy {
      animation: none;
    }

    .puppy-peek-bar.is-celebrating :global(.puppy-heart) {
      animation: none;
      opacity: 1;
    }
  }
</style>
