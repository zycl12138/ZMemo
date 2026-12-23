<script lang="ts">
  const KNOWN_PROPS = new Set<string>([
    'prop-coffee-mug',
    'prop-mini-plant',
    'prop-cardboard-box',
    'prop-night-lamp',
    'prop-story-book'
  ]);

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
      if (KNOWN_PROPS.has(id) && !out.includes(id)) {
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
        {#if propId === 'prop-coffee-mug'}
          <svg
            class="pet-prop-svg"
            viewBox="0 0 32 32"
            width="28"
            height="28"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
          >
            <ellipse cx="15" cy="28.6" rx="10.5" ry="2" fill="rgba(30, 24, 20, 0.2)" />
            <!-- Static gentle aroma wisps (zero animation) -->
            <path
              d="M11.5 9.2 Q10.6 7.1 12 5.4 M15.6 8.4 Q16.6 6.4 15.2 4.6 M19.2 9.4 Q19.9 7.6 18.8 6.1"
              stroke="#C9A882"
              stroke-width="1.2"
              stroke-linecap="round"
              opacity="0.72"
            />
            <!-- Mug handle -->
            <path
              d="M21.8 14.5 C25.8 14.5 26.2 22.2 21.6 22.4"
              stroke="#B8936C"
              stroke-width="2.4"
              stroke-linecap="round"
              fill="none"
            />
            <!-- Mug body -->
            <path
              d="M7.6 12.2 H22.4 V23.6 C22.4 26.4 20.1 28.2 15 28.2 C9.9 28.2 7.6 26.4 7.6 23.6 Z"
              fill="#FFF8EE"
              stroke="#B8936C"
              stroke-width="1.4"
              stroke-linejoin="round"
            />
            <!-- Mug rim & coffee surface -->
            <ellipse cx="15" cy="12.2" rx="7.4" ry="2.2" fill="#F3E4CE" stroke="#B8936C" stroke-width="1.3" />
            <ellipse cx="15" cy="12.4" rx="5.5" ry="1.4" fill="#6F472B" />
            <ellipse cx="14.2" cy="12.2" rx="2.3" ry="0.65" fill="#B58458" opacity="0.65" />
            <!-- Cozy small heart badge -->
            <path
              d="M15 22.8 C15 22.8 12.2 21 12.2 19.2 C12.2 18.2 13 17.5 13.8 17.5 C14.4 17.5 14.8 17.9 15 18.4 C15.2 17.9 15.6 17.5 16.2 17.5 C17 17.5 17.8 18.2 17.8 19.2 C17.8 21 15 22.8 15 22.8 Z"
              fill="#EE8A9B"
            />
          </svg>
        {:else if propId === 'prop-mini-plant'}
          <svg
            class="pet-prop-svg"
            viewBox="0 0 32 32"
            width="28"
            height="28"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
          >
            <ellipse cx="16" cy="28.6" rx="10" ry="2" fill="rgba(30, 24, 20, 0.2)" />
            <!-- Crisp green leaves -->
            <path
              d="M15.8 17.8 C15.2 11.4 10.6 8.2 6.8 9.2 C7.8 13.4 11 16.8 15.8 17.8 Z"
              fill="#4CAF6A"
              stroke="#2D7544"
              stroke-width="1.15"
              stroke-linejoin="round"
            />
            <path
              d="M16.2 17.8 C17 11.2 21.8 8 25.4 9.2 C24.4 13.6 21 16.8 16.2 17.8 Z"
              fill="#5DC47C"
              stroke="#2D7544"
              stroke-width="1.15"
              stroke-linejoin="round"
            />
            <path
              d="M16 17.6 C13.8 11.2 14.6 5.8 16.2 4.2 C18.2 6.2 18.6 11.4 16 17.6 Z"
              fill="#6ED38B"
              stroke="#2D7544"
              stroke-width="1.15"
              stroke-linejoin="round"
            />
            <!-- Leaf vein highlight -->
            <path d="M16 16.2 V7.4" stroke="#B7F4C6" stroke-width="1" stroke-linecap="round" opacity="0.8" />
            <!-- Terracotta pot body -->
            <path
              d="M9.6 18.4 H22.4 L20.6 27.6 C20.4 28.2 19.6 28.5 16 28.5 C12.4 28.5 11.6 28.2 11.4 27.6 Z"
              fill="#D97B54"
              stroke="#994B2D"
              stroke-width="1.3"
              stroke-linejoin="round"
            />
            <!-- Pot rim -->
            <rect
              x="8.2"
              y="16.4"
              width="15.6"
              height="3.2"
              rx="1.4"
              fill="#E58D67"
              stroke="#994B2D"
              stroke-width="1.3"
            />
            <path d="M11.6 21.4 L12.4 26.2" stroke="#F4B79B" stroke-width="1.2" stroke-linecap="round" opacity="0.7" />
          </svg>
        {:else if propId === 'prop-cardboard-box'}
          <svg
            class="pet-prop-svg"
            viewBox="0 0 32 32"
            width="28"
            height="28"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
          >
            <ellipse cx="16" cy="28.6" rx="12.2" ry="2" fill="rgba(30, 24, 20, 0.2)" />
            <!-- Dark cozy box interior -->
            <polygon points="7.5,14 24.5,14 22.5,10.5 9.5,10.5" fill="#9A6B3E" />
            <!-- Open side flaps -->
            <polygon
              points="7.5,14 3.4,10.8 7.8,9.2 10.6,13.6"
              fill="#E2BA86"
              stroke="#9E7142"
              stroke-width="1.2"
              stroke-linejoin="round"
            />
            <polygon
              points="24.5,14 28.6,10.8 24.2,9.2 21.4,13.6"
              fill="#D9AE78"
              stroke="#9E7142"
              stroke-width="1.2"
              stroke-linejoin="round"
            />
            <!-- Box front body -->
            <rect
              x="7.2"
              y="14"
              width="17.6"
              height="14.2"
              rx="1.6"
              fill="#D7A770"
              stroke="#946639"
              stroke-width="1.35"
            />
            <!-- Kraft tape & fold seam -->
            <rect x="14.2" y="14" width="3.6" height="5.2" fill="#F2D7AE" opacity="0.88" />
            <path d="M7.6 17.5 H24.4" stroke="#946639" stroke-width="0.9" opacity="0.35" />
            <!-- Tiny cute shipping paw mark -->
            <g fill="#946639" opacity="0.62">
              <ellipse cx="16" cy="24.1" rx="2.1" ry="1.4" />
              <circle cx="13.8" cy="22.1" r="0.8" />
              <circle cx="16" cy="21.5" r="0.85" />
              <circle cx="18.2" cy="22.1" r="0.8" />
            </g>
          </svg>
        {:else if propId === 'prop-night-lamp'}
          <svg
            class="pet-prop-svg"
            viewBox="0 0 32 32"
            width="28"
            height="28"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
          >
            <defs>
              <radialGradient id="zmPropLampGlow" cx="50%" cy="46%" r="50%">
                <stop offset="0%" stop-color="#FFE58F" stop-opacity={lampLit ? '0.88' : '0.62'} />
                <stop offset="65%" stop-color="#FFD066" stop-opacity={lampLit ? '0.38' : '0.2'} />
                <stop offset="100%" stop-color="#FFD066" stop-opacity="0" />
              </radialGradient>
            </defs>
            <!-- Static warm SVG radial glow (zero CSS blur, zero animation) -->
            <circle cx="16" cy="14" r={lampLit ? 15.2 : 13.5} fill="url(#zmPropLampGlow)" />
            <ellipse cx="16" cy="28.6" rx="9.2" ry="1.9" fill="rgba(30, 24, 20, 0.2)" />
            <!-- Wooden stem & base -->
            <rect x="14.2" y="17.5" width="3.6" height="8.5" rx="1.2" fill="#B8875B" stroke="#7E5734" stroke-width="1.2" />
            <path
              d="M9.8 27.6 C9.8 25.8 12.2 25 16 25 C19.8 25 22.2 25.8 22.2 27.6 C22.2 28.2 21.6 28.4 16 28.4 C10.4 28.4 9.8 28.2 9.8 27.6 Z"
              fill="#C79667"
              stroke="#7E5734"
              stroke-width="1.25"
            />
            <!-- Pull cord -->
            <path d="M19.8 18 V22.2" stroke="#9A7248" stroke-width="1" stroke-linecap="round" />
            <circle cx="19.8" cy="22.8" r="1.2" fill="#F5C361" stroke="#8F6327" stroke-width="0.8" />
            <!-- Dome shade -->
            <path
              d="M6.8 17.8 C7.4 10.6 11 7.6 16 7.6 C21 7.6 24.6 10.6 25.2 17.8 Z"
              fill="#FFF2C2"
              stroke="#C98F36"
              stroke-width="1.35"
              stroke-linejoin="round"
            />
            <path d="M10.4 13.8 C11.1 11.4 12.5 10.2 14.3 9.7" stroke="#FFFFFF" stroke-width="1.4" stroke-linecap="round" opacity="0.85" />
          </svg>
        {:else if propId === 'prop-story-book'}
          <svg
            class="pet-prop-svg"
            viewBox="0 0 32 32"
            width="28"
            height="28"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
          >
            <ellipse cx="16" cy="28.4" rx="13" ry="2" fill="rgba(30, 24, 20, 0.2)" />
            <!-- Book hard cover base -->
            <path
              d="M3.6 25.2 L16 27.2 L28.4 25.2 L27.6 15.8 L16 17.6 L4.4 15.8 Z"
              fill="#6C8EB8"
              stroke="#405B7E"
              stroke-width="1.3"
              stroke-linejoin="round"
            />
            <!-- Left open page -->
            <path
              d="M5.4 14.4 C9.6 13.2 13.2 14.2 16 16.4 V25.8 C13 24.2 9.4 23.6 5.4 24.2 Z"
              fill="#FFFBF0"
              stroke="#8C7A64"
              stroke-width="1.2"
              stroke-linejoin="round"
            />
            <!-- Right open page -->
            <path
              d="M26.6 14.4 C22.4 13.2 18.8 14.2 16 16.4 V25.8 C19 24.2 22.6 23.6 26.6 24.2 Z"
              fill="#FFF6E5"
              stroke="#8C7A64"
              stroke-width="1.2"
              stroke-linejoin="round"
            />
            <!-- Tiny page lines -->
            <path d="M8.2 17.6 L13.4 18.4 M8.2 20.2 L13.2 20.9" stroke="#B8A994" stroke-width="1" stroke-linecap="round" />
            <path d="M18.6 18.4 L23.8 17.6 M18.8 20.9 L23.8 20.2" stroke="#B8A994" stroke-width="1" stroke-linecap="round" />
            <!-- Bookmark ribbon -->
            <path d="M20.2 14.6 V21.4 L21.7 20.1 L23.2 21.4 V14.2 Z" fill="#F06B84" />
          </svg>
        {/if}
      </div>
      {/if}
    {/each}
  </div>
{/if}

<style>
  /* Static ground-level prop layer anchored in the outer margins BESIDE the pet.
     z-index: 4 stays strictly behind .desktop-pet-anchor (z-index: 5) to protect Xiaoman!
     ZERO infinite animations, ZERO filter: blur, ZERO backdrop-filter, Safari 15 safe. */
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
    bottom: 2px;
    width: 28px;
    height: 28px;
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
    transform: translate3d(0, -2px, 0) scale(1.12);
    background-color: rgba(255, 248, 225, 0.32);
    box-shadow: 0 0 0 2px rgba(245, 158, 11, 0.62);
  }

  .pet-prop-slot.is-lamp-lit {
    background-color: rgba(255, 241, 184, 0.24);
  }

  .pet-prop-slot.is-left {
    left: 4px;
  }

  .pet-prop-slot.is-right {
    right: 4px;
  }

  .pet-prop-svg {
    display: block;
    width: 28px;
    height: 28px;
  }
</style>
