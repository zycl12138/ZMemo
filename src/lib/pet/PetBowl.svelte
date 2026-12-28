<script lang="ts">
  import type { PetBowlState } from '../ipc/types';
  import type { PetSpecies } from './species';
  import { computeBowlGeometry } from './routine';
  import bowlXiaomanEmptyUrl from './props/assets/bowl_xiaoman_empty.webp';
  import bowlXiaomanEatingUrl from './props/assets/bowl_xiaoman_eating.webp';

  interface Props {
    species: PetSpecies;
    bowlState: PetBowlState;
    side: 'left' | 'right';
    spriteWidth: number;
    context: 'desktop' | 'drawer' | 'sticky';
  }

  let { species, bowlState, side, spriteWidth, context }: Props = $props();

  const geom = $derived(computeBowlGeometry(species, spriteWidth, context));
  const isEating = $derived(bowlState === 'eating');
  const posStyle = $derived.by(() => {
    const horiz =
      side === 'right' ? `right:${-geom.protrudeX}px;` : `left:${-geom.protrudeX}px;`;
    return `${horiz}bottom:${geom.bottomOffset}px;width:${geom.width}px;height:${geom.height}px;`;
  });
</script>

{#if bowlState !== 'none'}
  <div
    class="pet-bowl-wrap"
    class:is-eating={isEating}
    class:is-pixel={species === 'pixel'}
    class:is-xiaoman={species === 'xiaoman'}
    data-bowl-species={species}
    data-bowl-state={bowlState}
    data-bowl-side={side}
    style={posStyle}
    aria-hidden="true"
  >
    {#if species === 'xiaoman'}
      <!-- Real studio-photographed cream-glazed stoneware ceramic bowl with real cat kibble -->
      <div class="pet-bowl-photo-wrap" style={`width:${geom.width}px;height:${geom.height}px;`}>
        <img
          class="pet-bowl-photo"
          src={isEating ? bowlXiaomanEatingUrl : bowlXiaomanEmptyUrl}
          width={geom.width}
          height={geom.height}
          alt=""
          draggable="false"
          decoding="async"
        />
        {#if isEating}
          <svg
            class="pet-bowl-aroma-overlay"
            viewBox="0 0 48 16"
            width={geom.width}
            height={Math.max(10, Math.round(geom.height * 0.42))}
            fill="none"
            aria-hidden="true"
          >
            <path
              class="pet-bowl-aroma"
              d="M17.5 13 Q16.5 9.2 18.4 6 M24 12 Q25.4 8.2 23.6 4.6 M30.5 13 Q31.6 9.5 29.8 6.4"
              stroke="#E2B275"
              stroke-width="1.15"
              stroke-linecap="round"
              opacity="0.72"
            />
          </svg>
        {/if}
      </div>
    {:else if species === 'pixel'}
      <!-- 8-bit retro handheld charging dock for Pixel Robot -->
      <svg
        class="pet-bowl-svg"
        viewBox="0 0 28 19"
        width={geom.width}
        height={geom.height}
        shape-rendering="crispEdges"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
      >
        <!-- Crisp pixel ground shadow -->
        <rect x="3" y="17" width="22" height="2" fill="var(--text-primary, #344640)" opacity="0.18" />

        <!-- Pixel dock base body -->
        <rect x="4" y="10" width="20" height="7" fill="#37474F" />
        <rect x="5" y="9" width="18" height="2" fill="#546E7A" />
        <rect x="6" y="11" width="16" height="5" fill="#263238" />
        <!-- Bezel highlight -->
        <rect x="5" y="10" width="18" height="1" fill="#78909C" />
        <!-- Left & right dock pegs -->
        <rect x="6" y="8" width="3" height="2" fill="#90A4AE" />
        <rect x="19" y="8" width="3" height="2" fill="#90A4AE" />
        <!-- Center magnetic charging pad contacts -->
        <rect x="11" y="9" width="2" height="1" fill={isEating ? '#67E8F9' : '#CFD8DC'} />
        <rect x="15" y="9" width="2" height="1" fill={isEating ? '#67E8F9' : '#CFD8DC'} />

        <!-- Battery LED bars on front panel -->
        {#if isEating}
          <g class="pet-bowl-charge">
            <rect x="8" y="12" width="3" height="3" fill="#4ADE80" />
            <rect x="12" y="12" width="3" height="3" fill="#4ADE80" />
            <rect x="16" y="12" width="3" height="3" fill="#38BDF8" />
            <rect x="20" y="13" width="1" height="1" fill="#A7F3D0" />
            <!-- Pixel lightning bolt above dock -->
            <rect x="14" y="1" width="2" height="2" fill="#FDE047" />
            <rect x="13" y="3" width="3" height="1" fill="#FDE047" />
            <rect x="12" y="4" width="4" height="1" fill="#FACC15" />
            <rect x="13" y="5" width="2" height="2" fill="#FACC15" />
            <!-- Side energy sparks -->
            <rect x="8" y="4" width="1" height="1" fill="#38BDF8" />
            <rect x="19" y="3" width="1" height="1" fill="#4ADE80" />
          </g>
        {:else}
          <!-- Standby amber power indicator + empty bar outlines -->
          <rect x="8" y="12" width="3" height="3" fill="#455A64" />
          <rect x="12" y="12" width="3" height="3" fill="#455A64" />
          <rect x="16" y="12" width="3" height="3" fill="#455A64" />
          <rect x="20" y="13" width="1" height="1" fill="#FFB74D" />
        {/if}
      </svg>
    {:else if species === 'cat'}
      <!-- Storybook cloud-blue ceramic cat bowl matching Cloud Cat -->
      <svg
        class="pet-bowl-svg"
        viewBox="0 0 46 28"
        width={geom.width}
        height={geom.height}
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
      >
        <ellipse cx="23" cy="25.2" rx="18" ry="2.4" fill="var(--text-primary, #354a66)" opacity="0.14" />
        <!-- Bowl body -->
        <path
          d="M7 12.2 L9.5 23 C10.1 24.7 13.8 25.4 23 25.4 C32.2 25.4 35.9 24.7 36.5 23 L39 12.2 Z"
          fill="#EBF5FF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <!-- Soft pastel belly stripe -->
        <path
          d="M11 17.5 C15 19.2 31 19.2 35 17.5"
          stroke="#B8D7F7"
          stroke-width="2.4"
          stroke-linecap="round"
        />
        <!-- Cute tiny fish icon -->
        <ellipse cx="22.4" cy="20.7" rx="3.1" ry="1.8" fill="#FF9EB5" />
        <path d="M25.3 20.7 L27.6 19.2 L27.6 22.2 Z" fill="#FF9EB5" />
        <!-- Rim + interior -->
        <ellipse cx="23" cy="12" rx="16.2" ry="4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="23" cy="12.2" rx="12.4" ry="2.4" fill="#D5E7FA" />

        {#if isEating}
          <g class="pet-bowl-food">
            <circle cx="17" cy="11.2" r="2.3" fill="#F5B869" stroke="#5A7DA6" stroke-width="1.2" />
            <circle cx="21" cy="10.2" r="2.5" fill="#FFD17A" stroke="#5A7DA6" stroke-width="1.2" />
            <circle cx="25.2" cy="10.3" r="2.5" fill="#F5B869" stroke="#5A7DA6" stroke-width="1.2" />
            <circle cx="29" cy="11.3" r="2.2" fill="#FFD17A" stroke="#5A7DA6" stroke-width="1.2" />
            <circle cx="23.1" cy="11.7" r="2.2" fill="#FFDF99" stroke="#5A7DA6" stroke-width="1.15" />
            <!-- Tiny sparkle -->
            <path d="M23 3.2 L23.8 5.2 L25.8 6 L23.8 6.8 L23 8.8 L22.2 6.8 L20.2 6 L22.2 5.2 Z" fill="#FFC857" />
          </g>
        {/if}
      </svg>
    {:else}
      <!-- Warm butter-cream & honey dog bowl matching Creamy Puppy -->
      <svg
        class="pet-bowl-svg"
        viewBox="0 0 46 28"
        width={geom.width}
        height={geom.height}
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
      >
        <ellipse cx="23" cy="25.2" rx="18.2" ry="2.4" fill="var(--text-primary, #46372a)" opacity="0.14" />
        <!-- Flared dog bowl silhouette -->
        <path
          d="M8 12.2 L5.8 22.8 C5.5 24.4 9.5 25.4 23 25.4 C36.5 25.4 40.5 24.4 40.2 22.8 L38 12.2 Z"
          fill="#F7DEC0"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <!-- Warm caramel accent band -->
        <path
          d="M9.6 17.8 C14.5 19.3 31.5 19.3 36.4 17.8"
          stroke="#E8B884"
          stroke-width="2.2"
          stroke-linecap="round"
        />
        <!-- Cute mini bone badge -->
        <g fill="#FFFDF7" stroke="#46372A" stroke-width="1.15">
          <rect x="19.6" y="19.8" width="6.8" height="2.4" rx="1.1" />
          <circle cx="19.4" cy="20.1" r="1.2" />
          <circle cx="19.4" cy="21.9" r="1.2" />
          <circle cx="26.6" cy="20.1" r="1.2" />
          <circle cx="26.6" cy="21.9" r="1.2" />
        </g>
        <!-- Rim + interior -->
        <ellipse cx="23" cy="12" rx="15.2" ry="3.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <ellipse cx="23" cy="12.2" rx="11.8" ry="2.3" fill="#E6C7A2" />

        {#if isEating}
          <g class="pet-bowl-food">
            <circle cx="17.2" cy="11.2" r="2.3" fill="#C98A52" stroke="#46372A" stroke-width="1.2" />
            <circle cx="21.1" cy="10.2" r="2.5" fill="#DC9D62" stroke="#46372A" stroke-width="1.2" />
            <circle cx="25.2" cy="10.3" r="2.5" fill="#C98A52" stroke="#46372A" stroke-width="1.2" />
            <circle cx="28.8" cy="11.3" r="2.2" fill="#E2A971" stroke="#46372A" stroke-width="1.2" />
            <circle cx="23.1" cy="11.7" r="2.2" fill="#EBB67E" stroke="#46372A" stroke-width="1.15" />
            <path d="M23 3.2 L23.8 5.2 L25.8 6 L23.8 6.8 L23 8.8 L22.2 6.8 L20.2 6 L22.2 5.2 Z" fill="#FFB84D" />
          </g>
        {/if}
      </svg>
    {/if}
  </div>
{/if}

<style>
  /* Positioned outside PetSprite's morph wrapper so bowl NEVER squashes or shifts on pose change */
  .pet-bowl-wrap {
    position: absolute;
    z-index: 6;
    pointer-events: none;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
    animation: zm-bowl-pop-in 220ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .pet-bowl-svg {
    display: block;
    overflow: visible;
  }

  .pet-bowl-photo-wrap {
    position: relative;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }

  .pet-bowl-photo {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
    object-position: center bottom;
    user-select: none;
    -webkit-user-drag: none;
  }

  .pet-bowl-aroma-overlay {
    position: absolute;
    left: 0;
    top: -4px;
    pointer-events: none;
    overflow: visible;
  }

  /* Strictly finite entrance animations (0% idle CPU after settle) */
  .pet-bowl-food,
  .pet-bowl-charge {
    transform-origin: center bottom;
    animation: zm-bowl-fill-in 240ms cubic-bezier(0.34, 1.4, 0.64, 1) 1 backwards;
  }

  .pet-bowl-aroma {
    animation: zm-bowl-aroma-rise 1400ms ease-out 1 forwards;
  }

  @keyframes zm-bowl-pop-in {
    0% {
      opacity: 0;
      transform: translate3d(0, 4px, 0) scale(0.84);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  @keyframes zm-bowl-fill-in {
    0% {
      opacity: 0;
      transform: translate3d(0, 3px, 0) scale(0.88);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  @keyframes zm-bowl-aroma-rise {
    0% {
      opacity: 0;
      transform: translate3d(0, 3px, 0);
    }
    35% {
      opacity: 0.78;
      transform: translate3d(0, 0, 0);
    }
    100% {
      opacity: 0.35;
      transform: translate3d(0, -3px, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pet-bowl-wrap,
    .pet-bowl-food,
    .pet-bowl-charge,
    .pet-bowl-aroma {
      animation: none;
    }
  }
</style>
