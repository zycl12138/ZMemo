<script lang="ts">
  import propCoffeeMugUrl from './props/assets/prop_coffee_mug.webp';
  import propMiniPlantUrl from './props/assets/prop_mini_plant.webp';
  import propCardboardBoxUrl from './props/assets/prop_cardboard_box.webp';
  import propNightLampUrl from './props/assets/prop_night_lamp.webp';
  import propStoryBookUrl from './props/assets/prop_story_book.webp';

  const PROP_IMAGES: Readonly<Record<string, string>> = {
    'prop-coffee-mug': propCoffeeMugUrl,
    'prop-mini-plant': propMiniPlantUrl,
    'prop-cardboard-box': propCardboardBoxUrl,
    'prop-night-lamp': propNightLampUrl,
    'prop-story-book': propStoryBookUrl
  };

  interface Props {
    activeProps?: string[];
    highlightedProp?: string | null;
    hiddenProp?: string | null;
    lampLit?: boolean;
  }

  let {
    activeProps = [],
    highlightedProp = null,
    hiddenProp = null,
    lampLit = false
  }: Props = $props();

  const visibleProps = $derived.by(() => {
    const out: string[] = [];
    for (const id of activeProps) {
      if (id in PROP_IMAGES && !out.includes(id)) {
        out.push(id);
        if (out.length >= 2) break;
      }
    }
    return out;
  });
</script>

{#if visibleProps.length > 0}
  <div class="pet-prop-overlay" aria-hidden="true">
    {#each visibleProps as propId, index (propId)}
      {#if propId !== hiddenProp}
        <div
          class="pet-prop-slot"
          class:is-left={index === 0}
          class:is-right={index === 1}
          class:is-highlighted={highlightedProp === propId}
          class:is-lamp-lit={propId === 'prop-night-lamp' && lampLit}
          data-prop-id={propId}
        >
          {#if propId === 'prop-night-lamp'}
            <svg
              class="pet-prop-lamp-glow"
              viewBox="0 0 36 36"
              width="36"
              height="36"
              fill="none"
            >
              <defs>
                <radialGradient id="zmPropLampGlow" cx="50%" cy="42%" r="50%">
                  <stop offset="0%" stop-color="#FFE58F" stop-opacity={lampLit ? '0.82' : '0.46'} />
                  <stop offset="62%" stop-color="#FFD066" stop-opacity={lampLit ? '0.32' : '0.14'} />
                  <stop offset="100%" stop-color="#FFD066" stop-opacity="0" />
                </radialGradient>
              </defs>
              <circle cx="18" cy="14" r={lampLit ? 16.5 : 13.5} fill="url(#zmPropLampGlow)" />
            </svg>
          {/if}
          <img
            class="pet-prop-img"
            src={PROP_IMAGES[propId]}
            width="34"
            height="34"
            alt=""
            draggable="false"
            decoding="async"
          />
        </div>
      {/if}
    {/each}
  </div>
{/if}

<style>
  /* Static ground-level prop layer anchored in the outer margins BESIDE the pet.
     z-index: 4 stays strictly behind .desktop-pet-anchor (z-index: 5) to protect Xiaoman!
     ZERO infinite animations, ZERO filter: blur/drop-shadow, ZERO backdrop-filter, Safari 15 safe. */
  .pet-prop-overlay {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    left: 0;
    pointer-events: none;
    z-index: 4;
  }

  .pet-prop-slot {
    position: absolute;
    bottom: 1px;
    width: 34px;
    height: 34px;
    border-radius: 9px;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    pointer-events: none;
    transform-origin: center bottom;
    transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 200ms ease,
      background-color 200ms ease;
  }

  .pet-prop-slot.is-highlighted {
    transform: translate3d(0, -2px, 0) scale(1.1);
    background-color: rgba(255, 248, 225, 0.28);
    box-shadow: 0 0 0 2px rgba(245, 158, 11, 0.62);
  }

  .pet-prop-slot.is-lamp-lit {
    background-color: rgba(255, 241, 184, 0.18);
  }

  .pet-prop-slot.is-left {
    left: 3px;
  }

  .pet-prop-slot.is-right {
    right: 3px;
  }

  .pet-prop-lamp-glow {
    position: absolute;
    left: -1px;
    bottom: 0;
    width: 36px;
    height: 36px;
    pointer-events: none;
  }

  .pet-prop-img {
    position: relative;
    display: block;
    width: 34px;
    height: 34px;
    object-fit: contain;
    object-position: center bottom;
    user-select: none;
    -webkit-user-drag: none;
  }
</style>
