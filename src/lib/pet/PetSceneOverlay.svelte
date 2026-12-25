<script lang="ts">
  import type {
    PetSceneBadgeKind,
    PetSkitPropKind,
    PetToyStateDto
  } from '../ipc/types';

  interface Props {
    activeToy?: PetToyStateDto | null;
    sceneBadge?: PetSceneBadgeKind | null;
    skitProp?: PetSkitPropKind | null;
    activeProps?: string[];
    stageSize: number;
    spriteWidth: number;
    facingLeft: boolean;
    menuOpen?: boolean;
    isClimbing?: boolean;
    isDragging?: boolean;
    isSleeping?: boolean;
    isGhostFocus?: boolean;
    oninteract?: () => void;
  }

  let {
    activeToy = null,
    sceneBadge = null,
    skitProp = null,
    activeProps = [],
    stageSize,
    spriteWidth,
    facingLeft,
    menuOpen = false,
    isClimbing = false,
    isDragging = false,
    isSleeping = false,
    isGhostFocus = false,
    oninteract
  }: Props = $props();

  const COMIC_EMOTE_KINDS: ReadonlySet<PetSceneBadgeKind> = new Set([
    'idea',
    'music',
    'sweat',
    'anger',
    'sparkle',
    'steam'
  ]);

  const GIFT_BADGE_KINDS: ReadonlySet<PetSceneBadgeKind> = new Set([
    'gift-star',
    'gift-fish',
    'gift-clover',
    'gift-crane'
  ]);

  const SKIT_TO_EQUIPPED_PROP: Readonly<Partial<Record<PetSkitPropKind, string>>> = {
    'coffee-sniff': 'prop-coffee-mug',
    'plant-poke': 'prop-mini-plant',
    'lamp-cozy': 'prop-night-lamp',
    'book-read': 'prop-story-book'
  };

  function clamp(value: number, min: number, max: number): number {
    return Math.max(min, Math.min(max, value));
  }

  function handleInteractClick(event: MouseEvent): void {
    event.stopPropagation();
    if (isGhostFocus || menuOpen) return;
    oninteract?.();
  }

  const petSpriteHeight = $derived(Math.round((spriteWidth * 52) / 60));
  const petHeadTop = $derived(Math.max(12, stageSize - petSpriteHeight - 5));

  // Active Toy derived geometry (100% Rust-driven, ZERO timers)
  const showActiveToy = $derived(
    Boolean(activeToy && activeToy.visible) && !menuOpen && !isSleeping
  );
  const toySize = $derived.by(() => {
    if (!activeToy) return { w: 28, h: 28 };
    switch (activeToy.kind) {
      case 'laser':
        return { w: 18, h: 18 };
      case 'butterfly':
        return { w: 34, h: 30 };
      case 'bubbles':
        return { w: 44, h: 44 };
      case 'paper-plane':
        return { w: 30, h: 24 };
      case 'frisbee':
        return { w: 30, h: 18 };
      case 'ufo':
        return { w: 34, h: 34 };
    }
  });
  const toyPos = $derived.by(() => {
    if (!activeToy) return { x: 0, y: 0 };
    const halfW = toySize.w * 0.5;
    const halfH = toySize.h * 0.5;
    const cx = clamp(activeToy.x, halfW + 2, stageSize - halfW - 2);
    const cy = clamp(activeToy.y, halfH + 2, stageSize - halfH - 2);
    return {
      x: Math.round(cx - halfW),
      y: Math.round(cy - halfH)
    };
  });
  const toyPhaseMod3 = $derived(
    activeToy ? ((Math.floor(activeToy.phase) % 3) + 3) % 3 : 0
  );
  const toyFacingLeft = $derived(Boolean(activeToy && activeToy.vx < -0.5));
  const toyTiltDeg = $derived.by(() => {
    if (!activeToy) return 0;
    const absVx = Math.max(4, Math.abs(activeToy.vx));
    const deg = (Math.atan2(activeToy.vy, absVx) * 180) / Math.PI;
    if (activeToy.kind === 'frisbee') {
      return Math.round(clamp(deg * 0.45, -24, 24));
    }
    return Math.round(clamp(deg, -38, 38));
  });
  const bubbleCount = $derived(
    activeToy ? clamp(Math.round(activeToy.count || 1), 1, 3) : 1
  );
  const bubbleDrift = $derived.by(() => {
    const p = activeToy ? Math.floor(activeToy.phase) : 0;
    const dx = ((p % 4) - 1.5) * 1.1;
    const dy = (((p + 1) % 3) - 1) * 1.1;
    return { dx, dy };
  });

  // Comic emote / contextual badge / clickable gift flags
  const showComicEmote = $derived(
    Boolean(sceneBadge && COMIC_EMOTE_KINDS.has(sceneBadge)) &&
      !menuOpen &&
      !isSleeping &&
      !isDragging
  );
  const comicEmotePos = $derived.by(() => {
    const halfStage = stageSize * 0.5;
    const sideOffset = Math.round(spriteWidth * 0.36);
    const rawLeft = facingLeft ? halfStage - sideOffset - 22 : halfStage + sideOffset;
    const left = Math.round(clamp(rawLeft, 6, stageSize - 30));
    const top = Math.round(clamp(petHeadTop - 16, 10, stageSize - 36));
    return { left, top };
  });

  const showWorkLaptop = $derived(
    sceneBadge === 'work-laptop' && !menuOpen && !isSleeping && !isDragging && !isClimbing
  );
  const showNightMoon = $derived(sceneBadge === 'night-moon' && !menuOpen && !isDragging);
  const nightMoonPos = $derived.by(() => {
    const halfStage = stageSize * 0.5;
    const left = Math.round(clamp(halfStage - spriteWidth * 0.46 - 8, 8, stageSize - 36));
    const top = Math.round(clamp(petHeadTop - 22, 8, stageSize - 42));
    return { left, top };
  });
  const showConfetti = $derived(
    sceneBadge === 'confetti' && !menuOpen && !isSleeping && !isDragging
  );
  const confettiTop = $derived(Math.round(clamp(petHeadTop - 26, 6, stageSize - 56)));

  const showGiftBadge = $derived(
    Boolean(sceneBadge && GIFT_BADGE_KINDS.has(sceneBadge)) &&
      !menuOpen &&
      !isSleeping &&
      !isDragging &&
      !isClimbing
  );
  const giftOnLeft = $derived(!facingLeft);
  const giftBottomPx = $derived(activeProps.length > 0 ? 34 : 6);

  // Interactive skit prop logic (no duplicate if already equipped in activeProps!)
  const skitGroundActive = $derived(
    Boolean(skitProp) && !menuOpen && !isSleeping && !isDragging && !isClimbing
  );
  const showSkitBoxHide = $derived(skitGroundActive && skitProp === 'box-hide');
  const showSkitBoxPop = $derived(skitGroundActive && skitProp === 'box-pop');
  const skitBoxDims = $derived.by(() => {
    const width = Math.round(clamp(spriteWidth * 0.88, 54, stageSize - 16));
    const height = Math.round(clamp(petSpriteHeight * 0.42, 24, 58));
    return { width, height };
  });

  const tempSkitPropKind = $derived.by((): PetSkitPropKind | null => {
    if (!skitGroundActive || !skitProp) return null;
    const mapped = SKIT_TO_EQUIPPED_PROP[skitProp];
    if (!mapped) return null;
    if (activeProps.includes(mapped)) return null;
    return skitProp;
  });

  const tempSkitPropSide = $derived.by((): 'left' | 'right' => {
    // PetPropOverlay puts index 0 on left and index 1 on right; place temp prop on free side.
    if (activeProps.length === 1) return 'right';
    return facingLeft ? 'left' : 'right';
  });
  const tempSkitPropInset = $derived(activeProps.length >= 2);

  const showLampCone = $derived(skitGroundActive && skitProp === 'lamp-cozy');
  const lampConeOnLeft = $derived.by(() => {
    const idx = activeProps.indexOf('prop-night-lamp');
    if (idx === 0) return true;
    if (idx === 1) return false;
    return tempSkitPropSide === 'left';
  });

  // Off-work / return-to-work yellow TAXI commute overlay (Rust-driven phase a/b, 0 timers!)
  const showTaxiHail = $derived(skitGroundActive && skitProp === 'taxi-hail');
  const showTaxiBoard = $derived(skitGroundActive && skitProp === 'taxi-board');
  const showTaxiRide = $derived(
    skitGroundActive && (skitProp === 'taxi-ride-a' || skitProp === 'taxi-ride-b')
  );
  const showTaxiCar = $derived(showTaxiBoard || showTaxiRide);
  const taxiPhaseB = $derived(skitProp === 'taxi-ride-b');
  const taxiDims = $derived.by(() => {
    const width = Math.round(clamp(spriteWidth * 1.48, 108, stageSize - 8));
    const height = Math.round(width * 0.54);
    return { width, height };
  });
</script>

<!-- Back Layer (z-index: 4, strictly behind .desktop-pet-anchor z-index: 5) -->
{#if tempSkitPropKind || showLampCone || showWorkLaptop || showTaxiCar}
  <div class="pet-scene-back" aria-hidden="true">
    {#if showTaxiCar}
      <div
        class="desktop-taxi-back"
        class:is-flipped={facingLeft}
        class:is-boarding={showTaxiBoard}
        class:is-bounce={showTaxiRide && taxiPhaseB}
        style={`width:${taxiDims.width}px;height:${taxiDims.height}px;`}
      >
        <svg
          class="taxi-svg"
          viewBox="0 0 128 70"
          width={taxiDims.width}
          height={taxiDims.height}
          fill="none"
        >
          <!-- Soft ground shadow -->
          <ellipse cx="64" cy="65.5" rx="52" ry="3.6" fill="rgba(15, 23, 42, 0.24)" />
          <!-- Cabin interior dark backdrop behind pet sitting inside window -->
          <path
            d="M32 34 L42 15 H84 L96 34 Z"
            fill="#1E293B"
            opacity="0.88"
          />
          <!-- Rear seat silhouette inside cabin -->
          <path
            d="M37 34 L43 22 H55 L52 34 Z"
            fill="#334155"
          />
        </svg>
      </div>
    {/if}
    {#if showLampCone}
      <svg
        class="scene-lamp-cone"
        class:is-left={lampConeOnLeft}
        class:is-right={!lampConeOnLeft}
        viewBox="0 0 96 84"
        width="96"
        height="84"
        fill="none"
      >
        <defs>
          <radialGradient id="zmSceneLampWarmGlow" cx="50%" cy="62%" r="54%">
            <stop offset="0%" stop-color="#FFE58F" stop-opacity="0.46" />
            <stop offset="55%" stop-color="#FFD166" stop-opacity="0.18" />
            <stop offset="100%" stop-color="#FFD166" stop-opacity="0" />
          </radialGradient>
        </defs>
        <ellipse cx="48" cy="52" rx="46" ry="30" fill="url(#zmSceneLampWarmGlow)" />
      </svg>
    {/if}

    {#if showWorkLaptop}
      <div
        class="scene-ground-prop is-laptop"
        class:is-left={facingLeft}
        class:is-right={!facingLeft}
        class:is-inset={activeProps.length >= 2}
      >
        <svg viewBox="0 0 34 28" width="32" height="26" fill="none">
          <ellipse cx="17" cy="25.5" rx="13" ry="1.8" fill="rgba(20, 26, 38, 0.2)" />
          <!-- Screen lid -->
          <rect
            x="6.5"
            y="4"
            width="21"
            height="14.5"
            rx="2"
            fill="#334155"
            stroke="#1E293B"
            stroke-width="1.2"
          />
          <rect x="8.3" y="5.8" width="17.4" height="10.8" rx="1" fill="#0F172A" />
          <!-- Static glowing code lines -->
          <path d="M10.4 8.5 H16.4" stroke="#38BDF8" stroke-width="1.3" stroke-linecap="round" />
          <path d="M10.4 11.2 H21.6" stroke="#A78BFA" stroke-width="1.3" stroke-linecap="round" />
          <path d="M10.4 13.8 H18.2" stroke="#34D399" stroke-width="1.3" stroke-linecap="round" />
          <!-- Base deck -->
          <path
            d="M3.2 19.2 H30.8 L32.4 23.6 C32.6 24.2 32.1 24.8 31.4 24.8 H2.6 C1.9 24.8 1.4 24.2 1.6 23.6 Z"
            fill="#CBD5E1"
            stroke="#64748B"
            stroke-width="1.15"
            stroke-linejoin="round"
          />
          <rect x="13.5" y="21.5" width="7" height="1.4" rx="0.7" fill="#94A3B8" />
        </svg>
      </div>
    {/if}

    {#if tempSkitPropKind}
      <div
        class="scene-ground-prop is-temp-skit"
        class:is-left={tempSkitPropSide === 'left'}
        class:is-right={tempSkitPropSide === 'right'}
        class:is-inset={tempSkitPropInset}
      >
        {#if tempSkitPropKind === 'coffee-sniff'}
          <svg viewBox="0 0 32 32" width="28" height="28" fill="none">
            <ellipse cx="15" cy="28.6" rx="10.5" ry="2" fill="rgba(30, 24, 20, 0.2)" />
            <path
              d="M11.5 9.2 Q10.6 7.1 12 5.4 M15.6 8.4 Q16.6 6.4 15.2 4.6 M19.2 9.4 Q19.9 7.6 18.8 6.1"
              stroke="#C9A882"
              stroke-width="1.25"
              stroke-linecap="round"
              opacity="0.78"
            />
            <path
              d="M21.8 14.5 C25.8 14.5 26.2 22.2 21.6 22.4"
              stroke="#B8936C"
              stroke-width="2.4"
              stroke-linecap="round"
            />
            <path
              d="M7.6 12.2 H22.4 V23.6 C22.4 26.4 20.1 28.2 15 28.2 C9.9 28.2 7.6 26.4 7.6 23.6 Z"
              fill="#FFF8EE"
              stroke="#B8936C"
              stroke-width="1.4"
              stroke-linejoin="round"
            />
            <ellipse cx="15" cy="12.2" rx="7.4" ry="2.2" fill="#F3E4CE" stroke="#B8936C" stroke-width="1.3" />
            <ellipse cx="15" cy="12.4" rx="5.5" ry="1.4" fill="#6F472B" />
          </svg>
        {:else if tempSkitPropKind === 'plant-poke'}
          <svg viewBox="0 0 32 32" width="28" height="28" fill="none">
            <ellipse cx="16" cy="28.6" rx="10" ry="2" fill="rgba(30, 24, 20, 0.2)" />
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
            <path
              d="M9.6 18.4 H22.4 L20.6 27.6 C20.4 28.2 19.6 28.5 16 28.5 C12.4 28.5 11.6 28.2 11.4 27.6 Z"
              fill="#D97B54"
              stroke="#994B2D"
              stroke-width="1.3"
              stroke-linejoin="round"
            />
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
          </svg>
        {:else if tempSkitPropKind === 'lamp-cozy'}
          <svg viewBox="0 0 32 32" width="28" height="28" fill="none">
            <defs>
              <radialGradient id="zmSceneTempLampGlow" cx="50%" cy="46%" r="50%">
                <stop offset="0%" stop-color="#FFE58F" stop-opacity="0.82" />
                <stop offset="65%" stop-color="#FFD066" stop-opacity="0.3" />
                <stop offset="100%" stop-color="#FFD066" stop-opacity="0" />
              </radialGradient>
            </defs>
            <circle cx="16" cy="14" r="14.5" fill="url(#zmSceneTempLampGlow)" />
            <ellipse cx="16" cy="28.6" rx="9.2" ry="1.9" fill="rgba(30, 24, 20, 0.2)" />
            <rect x="14.2" y="17.5" width="3.6" height="8.5" rx="1.2" fill="#B8875B" stroke="#7E5734" stroke-width="1.2" />
            <path
              d="M9.8 27.6 C9.8 25.8 12.2 25 16 25 C19.8 25 22.2 25.8 22.2 27.6 C22.2 28.2 21.6 28.4 16 28.4 C10.4 28.4 9.8 28.2 9.8 27.6 Z"
              fill="#C79667"
              stroke="#7E5734"
              stroke-width="1.25"
            />
            <path
              d="M6.8 17.8 C7.4 10.6 11 7.6 16 7.6 C21 7.6 24.6 10.6 25.2 17.8 Z"
              fill="#FFF2C2"
              stroke="#C98F36"
              stroke-width="1.35"
              stroke-linejoin="round"
            />
          </svg>
        {:else if tempSkitPropKind === 'book-read'}
          <svg viewBox="0 0 32 32" width="28" height="28" fill="none">
            <ellipse cx="16" cy="28.4" rx="13" ry="2" fill="rgba(30, 24, 20, 0.2)" />
            <path
              d="M3.6 25.2 L16 27.2 L28.4 25.2 L27.6 15.8 L16 17.6 L4.4 15.8 Z"
              fill="#6C8EB8"
              stroke="#405B7E"
              stroke-width="1.3"
              stroke-linejoin="round"
            />
            <path
              d="M5.4 14.4 C9.6 13.2 13.2 14.2 16 16.4 V25.8 C13 24.2 9.4 23.6 5.4 24.2 Z"
              fill="#FFFBF0"
              stroke="#8C7A64"
              stroke-width="1.2"
              stroke-linejoin="round"
            />
            <path
              d="M26.6 14.4 C22.4 13.2 18.8 14.2 16 16.4 V25.8 C19 24.2 22.6 23.6 26.6 24.2 Z"
              fill="#FFF6E5"
              stroke="#8C7A64"
              stroke-width="1.2"
              stroke-linejoin="round"
            />
            <path d="M20.2 14.6 V21.4 L21.7 20.1 L23.2 21.4 V14.2 Z" fill="#F06B84" />
          </svg>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<!-- Front Layer (z-index: 6, above pet ground base, cleanly below .pet-mini-menu z-index: 25) -->
{#if showActiveToy || showComicEmote || showNightMoon || showConfetti || showGiftBadge || showSkitBoxHide || showSkitBoxPop || showTaxiHail || showTaxiCar}
  <div class="pet-scene-front" class:is-ghost={isGhostFocus}>
    <!-- 0. Off-work Yellow Taxi Commute Foreground (open window cutout frames the real pet inside!) -->
    {#if showTaxiHail}
      <div
        class="desktop-taxi-sign"
        class:is-left={facingLeft}
        class:is-right={!facingLeft}
        aria-hidden="true"
      >
        <span class="taxi-sign-dot"></span>
        <span>TAXI</span>
      </div>
    {:else if showTaxiCar}
      <div
        class="desktop-taxi"
        class:is-flipped={facingLeft}
        class:is-boarding={showTaxiBoard}
        class:is-bounce={showTaxiRide && taxiPhaseB}
        style={`width:${taxiDims.width}px;height:${taxiDims.height}px;`}
        aria-hidden="true"
      >
        <svg
          class="taxi-svg"
          viewBox="0 0 128 70"
          width={taxiDims.width}
          height={taxiDims.height}
          fill="none"
        >
          <!-- Animated exhaust clouds trailing behind rear bumper while driving -->
          {#if showTaxiRide}
            {#if taxiPhaseB}
              <circle cx="8" cy="54" r="4.6" fill="#E2E8F0" opacity="0.86" />
              <circle cx="14.5" cy="51.5" r="3.4" fill="#F1F5F9" opacity="0.82" />
              <circle cx="3.2" cy="49.5" r="2.5" fill="#CBD5E1" opacity="0.65" />
            {:else}
              <circle cx="11" cy="55" r="3.8" fill="#E2E8F0" opacity="0.84" />
              <circle cx="5.5" cy="52" r="2.8" fill="#F1F5F9" opacity="0.72" />
            {/if}
          {/if}
          <!-- Warm headlight cone ahead of bumper -->
          <polygon
            points="115,43 127,37 127,54 115,49"
            fill="#FEF08A"
            opacity={showTaxiRide ? '0.52' : '0.32'}
          />
          <!-- Glowing TAXI roof lamp -->
          <rect
            x="53"
            y="6"
            width="20"
            height="7.5"
            rx="2.6"
            fill="#FEF08A"
            stroke="#92400E"
            stroke-width="1.4"
          />
          <path d="M57 9.8 H69" stroke="#78350F" stroke-width="1.5" stroke-linecap="round" />
          <!-- Roof top & A/C pillars with OPEN transparent side window cutout so pet peeks out! -->
          <path
            d="M30 34 L41 14.5 C42 13.5 43.4 13 44.8 13 H82.5 C84 13 85.4 13.7 86.3 14.9 L98.5 34 H92.5 L82.6 18.2 H45.2 L36.4 34 Z"
            fill="#FBBF24"
            stroke="#78350F"
            stroke-width="1.8"
            stroke-linejoin="round"
          />
          <!-- Rear quarter glass tint (keeps main passenger window wide open for pet) -->
          <polygon
            points="37.5,33 45.4,19 52.5,19 48.5,33"
            fill="#BAE6FD"
            opacity="0.45"
          />
          <!-- Main yellow lower taxi body (front hood + door + trunk) -->
          <path
            d="M17 51 V40.5 C17 36.8 20 34 23.8 34 H103.5 C110 34 115.5 38.2 116.5 44.4 L117.2 51 C117.4 53.4 115.6 55.4 113.2 55.4 H21.2 C18.9 55.4 17 53.5 17 51 Z"
            fill="#FACC15"
            stroke="#78350F"
            stroke-width="1.9"
            stroke-linejoin="round"
          />
          <!-- Gloss highlight along hood/door shoulder -->
          <path
            d="M24 37.5 H103"
            stroke="#FEF9C3"
            stroke-width="2"
            stroke-linecap="round"
            opacity="0.85"
          />
          <!-- Classic black & white checkered TAXI stripe -->
          <g>
            <rect x="34" y="42.5" width="6" height="3.2" fill="#1E293B" />
            <rect x="40" y="42.5" width="6" height="3.2" fill="#FFFFFF" />
            <rect x="46" y="42.5" width="6" height="3.2" fill="#1E293B" />
            <rect x="52" y="42.5" width="6" height="3.2" fill="#FFFFFF" />
            <rect x="58" y="42.5" width="6" height="3.2" fill="#1E293B" />
            <rect x="64" y="42.5" width="6" height="3.2" fill="#FFFFFF" />
            <rect x="70" y="42.5" width="6" height="3.2" fill="#1E293B" />
            <rect x="76" y="42.5" width="6" height="3.2" fill="#FFFFFF" />
            <rect x="82" y="42.5" width="6" height="3.2" fill="#1E293B" />
            <rect x="88" y="42.5" width="6" height="3.2" fill="#FFFFFF" />
          </g>
          <!-- Door handle -->
          <rect x="61" y="39" width="7" height="2" rx="1" fill="#92400E" />
          <!-- Front headlight & rear taillight -->
          <rect x="111.5" y="41.5" width="5" height="5.5" rx="1.6" fill="#FEF08A" stroke="#92400E" stroke-width="1.1" />
          <rect x="17" y="41.5" width="4.4" height="5.5" rx="1.4" fill="#F43F5E" stroke="#881337" stroke-width="1.1" />
          <!-- Bumpers -->
          <rect x="14.5" y="51" width="7.5" height="4.2" rx="1.8" fill="#64748B" stroke="#334155" stroke-width="1.2" />
          <rect x="111.5" y="51" width="7.5" height="4.2" rx="1.8" fill="#64748B" stroke="#334155" stroke-width="1.2" />
          <!-- Rear wheel (phase a/b alternating spoke cross) -->
          <g transform="translate(38 56)">
            <circle cx="0" cy="0" r="9.2" fill="#1E293B" stroke="#0F172A" stroke-width="1.6" />
            <circle cx="0" cy="0" r="4.6" fill="#E2E8F0" stroke="#475569" stroke-width="1.2" />
            {#if taxiPhaseB}
              <path d="M-2.6 -2.6 L2.6 2.6 M-2.6 2.6 L2.6 -2.6" stroke="#475569" stroke-width="1.2" stroke-linecap="round" />
            {:else}
              <path d="M-3.4 0 H3.4 M0 -3.4 V3.4" stroke="#475569" stroke-width="1.2" stroke-linecap="round" />
            {/if}
          </g>
          <!-- Front wheel -->
          <g transform="translate(94 56)">
            <circle cx="0" cy="0" r="9.2" fill="#1E293B" stroke="#0F172A" stroke-width="1.6" />
            <circle cx="0" cy="0" r="4.6" fill="#E2E8F0" stroke="#475569" stroke-width="1.2" />
            {#if taxiPhaseB}
              <path d="M-2.6 -2.6 L2.6 2.6 M-2.6 2.6 L2.6 -2.6" stroke="#475569" stroke-width="1.2" stroke-linecap="round" />
            {:else}
              <path d="M-3.4 0 H3.4 M0 -3.4 V3.4" stroke="#475569" stroke-width="1.2" stroke-linecap="round" />
            {/if}
          </g>
        </svg>
      </div>
    {/if}
    <!-- 1. Interactive Cardboard Box Skit Front Flap (~42% sprite height: head/eyes stay 100% visible!) -->
    {#if showSkitBoxHide}
      <button
        type="button"
        class="desktop-skit-box"
        style={`width:${skitBoxDims.width}px;height:${skitBoxDims.height}px;`}
        title="点一下看看箱子里是谁～"
        aria-label="神秘纸箱，点击看看箱子里是谁"
        onclick={handleInteractClick}
      >
        <svg
          class="skit-box-svg"
          viewBox="0 0 80 38"
          width={skitBoxDims.width}
          height={skitBoxDims.height}
          preserveAspectRatio="none"
          fill="none"
          aria-hidden="true"
        >
          <!-- Open left & right flaps -->
          <polygon
            points="9,8 2,14 10,16 15,8"
            fill="#E7C291"
            stroke="#946639"
            stroke-width="1.4"
            stroke-linejoin="round"
          />
          <polygon
            points="71,8 78,14 70,16 65,8"
            fill="#DFB680"
            stroke="#946639"
            stroke-width="1.4"
            stroke-linejoin="round"
          />
          <!-- Box front wall -->
          <rect
            x="9"
            y="8"
            width="62"
            height="28.5"
            rx="2.6"
            fill="#D8A972"
            stroke="#8F6135"
            stroke-width="1.5"
          />
          <!-- Top rim inner shadow line -->
          <path d="M10.5 11.2 H69.5" stroke="#B6834D" stroke-width="1.2" opacity="0.7" />
          <!-- Kraft tape strip -->
          <rect x="34.5" y="8" width="11" height="9.5" fill="#F4DBB4" opacity="0.92" />
          <!-- Cute paw mark on box front -->
          <g fill="#8F6135" opacity="0.68">
            <ellipse cx="40" cy="28.5" rx="4.2" ry="2.6" />
            <circle cx="35.6" cy="24.5" r="1.5" />
            <circle cx="40" cy="23.4" r="1.6" />
            <circle cx="44.4" cy="24.5" r="1.5" />
          </g>
          <!-- Subtle shipping barcode detail -->
          <rect x="55" y="25" width="10" height="6.5" rx="1" fill="#F7E8CF" opacity="0.86" />
          <path d="M57 27 H63 M57 29.4 H61.5" stroke="#9C7146" stroke-width="1.1" stroke-linecap="round" />
        </svg>
      </button>
    {:else if showSkitBoxPop}
      <div
        class="desktop-skit-box-pop"
        style={`width:${skitBoxDims.width}px;height:${skitBoxDims.height + 10}px;`}
        aria-hidden="true"
      >
        <svg
          class="skit-box-svg"
          viewBox="0 0 88 48"
          width={skitBoxDims.width}
          height={skitBoxDims.height + 10}
          preserveAspectRatio="none"
          fill="none"
        >
          <!-- Comic surprise burst lines above box -->
          <path
            d="M14 9 L8 3 M44 6 V1 M74 9 L80 3"
            stroke="#F59E0B"
            stroke-width="2"
            stroke-linecap="round"
          />
          <!-- Splayed open flaps -->
          <polygon
            points="13,18 2,11 7,24 14,24"
            fill="#ECC999"
            stroke="#946639"
            stroke-width="1.4"
            stroke-linejoin="round"
          />
          <polygon
            points="75,18 86,11 81,24 74,24"
            fill="#E2B882"
            stroke="#946639"
            stroke-width="1.4"
            stroke-linejoin="round"
          />
          <!-- Front wall -->
          <rect
            x="13"
            y="18"
            width="62"
            height="28.5"
            rx="2.6"
            fill="#D8A972"
            stroke="#8F6135"
            stroke-width="1.5"
          />
          <rect x="38.5" y="18" width="11" height="8.5" fill="#F4DBB4" opacity="0.92" />
        </svg>
      </div>
    {/if}

    <!-- 2. Active Toy Layer (laser / butterfly / bubbles / paper-plane / frisbee / ufo) -->
    {#if showActiveToy && activeToy}
      {#if activeToy.kind === 'laser'}
        <div
          class="desktop-toy-passive is-laser"
          style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
          aria-hidden="true"
        >
          <svg viewBox="0 0 18 18" width="18" height="18" fill="none">
            <circle cx="9" cy="9" r="8.2" fill="#FF3B5C" opacity="0.22" />
            <circle cx="9" cy="9" r="5.4" fill="#FF2447" opacity="0.48" />
            <circle cx="9" cy="9" r="3" fill="#FF1744" />
            <circle cx="8" cy="7.9" r="1.1" fill="#FFFFFF" opacity="0.92" />
          </svg>
        </div>
      {:else if activeToy.kind === 'butterfly'}
        {#if activeToy.clickable && !activeToy.caught}
          <button
            type="button"
            class="desktop-toy-target is-butterfly"
            style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
            title="点一下抓住小蝴蝶！"
            aria-label="飞舞的蝴蝶，点击捕捉"
            onclick={handleInteractClick}
          >
            <span class="toy-orient" class:is-flipped={toyFacingLeft}>
              <svg viewBox="0 0 34 30" width="34" height="30" fill="none" aria-hidden="true">
                {#if toyPhaseMod3 === 0}
                  <!-- Wings wide open -->
                  <path
                    d="M17 15 C12 7 4 6 3.5 13 C3.2 17 9 18.5 15.5 16.5 Z"
                    fill="#FF8FAB"
                    stroke="#C94B6D"
                    stroke-width="1.15"
                  />
                  <path
                    d="M17 15 C22 7 30 6 30.5 13 C30.8 17 25 18.5 18.5 16.5 Z"
                    fill="#FF8FAB"
                    stroke="#C94B6D"
                    stroke-width="1.15"
                  />
                  <path
                    d="M16 17 C11 18.5 6.5 23 10 25.5 C13 27 16 23.5 16.8 19 Z"
                    fill="#FFD166"
                    stroke="#C97B2B"
                    stroke-width="1.1"
                  />
                  <path
                    d="M18 17 C23 18.5 27.5 23 24 25.5 C21 27 18 23.5 17.2 19 Z"
                    fill="#FFD166"
                    stroke="#C97B2B"
                    stroke-width="1.1"
                  />
                  <circle cx="9.2" cy="12.5" r="2" fill="#FFF0F5" opacity="0.8" />
                  <circle cx="24.8" cy="12.5" r="2" fill="#FFF0F5" opacity="0.8" />
                {:else if toyPhaseMod3 === 1}
                  <!-- Wings mid-flap -->
                  <path
                    d="M17 15 C13 8.5 7.5 8 7.8 13.5 C8 16.8 12.2 17.8 16 16.5 Z"
                    fill="#FF8FAB"
                    stroke="#C94B6D"
                    stroke-width="1.15"
                  />
                  <path
                    d="M17 15 C21 8.5 26.5 8 26.2 13.5 C26 16.8 21.8 17.8 18 16.5 Z"
                    fill="#FF8FAB"
                    stroke="#C94B6D"
                    stroke-width="1.15"
                  />
                  <path
                    d="M16.2 17 C12.5 18.5 10.5 22 12.8 23.8 C14.8 25 16.2 22 16.8 19 Z"
                    fill="#FFD166"
                    stroke="#C97B2B"
                    stroke-width="1.1"
                  />
                  <path
                    d="M17.8 17 C21.5 18.5 23.5 22 21.2 23.8 C19.2 25 17.8 22 17.2 19 Z"
                    fill="#FFD166"
                    stroke="#C97B2B"
                    stroke-width="1.1"
                  />
                {:else}
                  <!-- Wings closed up-stroke -->
                  <path
                    d="M17 15 C14.5 7 12 6.5 13 12.8 C13.5 15.8 15.2 16.8 16.6 16.2 Z"
                    fill="#FF8FAB"
                    stroke="#C94B6D"
                    stroke-width="1.15"
                  />
                  <path
                    d="M17 15 C19.5 7 22 6.5 21 12.8 C20.5 15.8 18.8 16.8 17.4 16.2 Z"
                    fill="#FFB3C6"
                    stroke="#C94B6D"
                    stroke-width="1.15"
                  />
                  <path
                    d="M16.6 17 C14.6 18.8 14 22 15.4 23 C16.3 23.5 16.8 21.2 17 19 Z"
                    fill="#FFD166"
                    stroke="#C97B2B"
                    stroke-width="1"
                  />
                  <path
                    d="M17.4 17 C19.4 18.8 20 22 18.6 23 C17.7 23.5 17.2 21.2 17 19 Z"
                    fill="#FFE08A"
                    stroke="#C97B2B"
                    stroke-width="1"
                  />
                {/if}
                <!-- Body & antennae -->
                <rect x="15.8" y="11" width="2.4" height="10.5" rx="1.2" fill="#4A3548" />
                <path
                  d="M16.5 11 C15.2 8.2 13.6 7.4 12.8 7.8 M17.5 11 C18.8 8.2 20.4 7.4 21.2 7.8"
                  stroke="#4A3548"
                  stroke-width="1"
                  stroke-linecap="round"
                />
              </svg>
            </span>
          </button>
        {:else}
          <div
            class="desktop-toy-passive is-butterfly"
            class:is-caught={activeToy.caught}
            style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
            aria-hidden="true"
          >
            {#if activeToy.caught}
              <svg class="toy-catch-burst" viewBox="0 0 34 30" width="34" height="30" fill="none">
                <path d="M17 3 L18.9 11.1 L27 13 L18.9 14.9 L17 23 L15.1 14.9 L7 13 L15.1 11.1 Z" fill="#FBBF24" />
                <circle cx="8" cy="7" r="2.2" fill="#F472B6" />
                <circle cx="26" cy="8" r="1.9" fill="#38BDF8" />
                <circle cx="25" cy="23" r="2" fill="#A78BFA" />
                <circle cx="9" cy="22" r="1.7" fill="#34D399" />
              </svg>
            {:else}
              <span class="toy-orient" class:is-flipped={toyFacingLeft}>
                <svg viewBox="0 0 34 30" width="34" height="30" fill="none">
                  <path
                    d="M17 15 C12 7 4 6 3.5 13 C3.2 17 9 18.5 15.5 16.5 Z"
                    fill="#FF8FAB"
                    stroke="#C94B6D"
                    stroke-width="1.15"
                  />
                  <path
                    d="M17 15 C22 7 30 6 30.5 13 C30.8 17 25 18.5 18.5 16.5 Z"
                    fill="#FF8FAB"
                    stroke="#C94B6D"
                    stroke-width="1.15"
                  />
                  <rect x="15.8" y="11" width="2.4" height="10.5" rx="1.2" fill="#4A3548" />
                </svg>
              </span>
            {/if}
          </div>
        {/if}
      {:else if activeToy.kind === 'bubbles'}
        {#if activeToy.clickable && !activeToy.caught}
          <button
            type="button"
            class="desktop-toy-target is-bubbles"
            style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
            title="点一下戳泡泡！"
            aria-label={`飘浮的泡泡（剩余 ${bubbleCount} 个），点击戳破`}
            onclick={handleInteractClick}
          >
            <svg viewBox="0 0 44 44" width="44" height="44" fill="none" aria-hidden="true">
              <!-- Primary bubble -->
              <g transform={`translate(${bubbleDrift.dx.toFixed(1)}, ${bubbleDrift.dy.toFixed(1)})`}>
                <circle
                  cx="20"
                  cy="23"
                  r="10.5"
                  fill="rgba(186, 230, 253, 0.34)"
                  stroke="#7DD3FC"
                  stroke-width="1.35"
                />
                <circle cx="20" cy="23" r="9.2" stroke="#F9A8D4" stroke-width="0.9" opacity="0.65" />
                <path
                  d="M14.2 19 C15 16.5 17 15.2 19.6 15"
                  stroke="#FFFFFF"
                  stroke-width="1.7"
                  stroke-linecap="round"
                  opacity="0.92"
                />
                <circle cx="24.5" cy="27.2" r="1.4" fill="#FFFFFF" opacity="0.72" />
              </g>
              {#if bubbleCount >= 2}
                <!-- Second bubble -->
                <g transform={`translate(${(-bubbleDrift.dx * 0.8).toFixed(1)}, ${(bubbleDrift.dy * 0.9).toFixed(1)})`}>
                  <circle
                    cx="33"
                    cy="15"
                    r="7"
                    fill="rgba(245, 208, 254, 0.34)"
                    stroke="#C084FC"
                    stroke-width="1.25"
                  />
                  <path
                    d="M29.4 12.6 C30 11 31.3 10.2 33 10.1"
                    stroke="#FFFFFF"
                    stroke-width="1.4"
                    stroke-linecap="round"
                    opacity="0.9"
                  />
                </g>
              {/if}
              {#if bubbleCount >= 3}
                <!-- Third mini bubble -->
                <g transform={`translate(${(bubbleDrift.dx * 0.7).toFixed(1)}, ${(-bubbleDrift.dy * 0.8).toFixed(1)})`}>
                  <circle
                    cx="32"
                    cy="32"
                    r="5.2"
                    fill="rgba(167, 243, 208, 0.36)"
                    stroke="#5EEAD4"
                    stroke-width="1.2"
                  />
                  <path
                    d="M29.6 30.2 C30.1 29.1 31 28.6 32.1 28.5"
                    stroke="#FFFFFF"
                    stroke-width="1.25"
                    stroke-linecap="round"
                    opacity="0.9"
                  />
                </g>
              {/if}
            </svg>
          </button>
        {:else}
          <div
            class="desktop-toy-passive is-bubbles"
            class:is-caught={activeToy.caught}
            style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
            aria-hidden="true"
          >
            <svg class="toy-catch-burst" viewBox="0 0 44 44" width="44" height="44" fill="none">
              <circle cx="22" cy="22" r="12" stroke="#7DD3FC" stroke-width="1.6" stroke-dasharray="3 4" />
              <circle cx="11" cy="14" r="2" fill="#7DD3FC" />
              <circle cx="33" cy="13" r="1.8" fill="#F9A8D4" />
              <circle cx="31" cy="32" r="2" fill="#5EEAD4" />
              <circle cx="13" cy="31" r="1.6" fill="#C4B5FD" />
            </svg>
          </div>
        {/if}
      {:else if activeToy.kind === 'paper-plane'}
        <div
          class="desktop-toy-passive is-paper-plane"
          style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
          aria-hidden="true"
        >
          <span
            class="toy-orient"
            style={`transform:${toyFacingLeft ? 'scaleX(-1) ' : ''}rotate(${toyTiltDeg}deg);`}
          >
            <svg viewBox="0 0 30 24" width="30" height="24" fill="none">
              <!-- Upper wing -->
              <polygon
                points="28,11 3,3 9.5,12.2"
                fill="#FFFFFF"
                stroke="#64748B"
                stroke-width="1.15"
                stroke-linejoin="round"
              />
              <!-- Inner shaded fold -->
              <polygon
                points="28,11 9.5,12.2 12.2,18.8"
                fill="#CBD5E1"
                stroke="#64748B"
                stroke-width="1.1"
                stroke-linejoin="round"
              />
              <!-- Lower wing -->
              <polygon
                points="28,11 12.2,18.8 16.5,14.8"
                fill="#F1F5F9"
                stroke="#64748B"
                stroke-width="1.05"
                stroke-linejoin="round"
              />
            </svg>
          </span>
        </div>
      {:else if activeToy.kind === 'frisbee'}
        <div
          class="desktop-toy-passive is-frisbee"
          style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
          aria-hidden="true"
        >
          <span
            class="toy-orient"
            style={`transform:rotate(${toyFacingLeft ? -toyTiltDeg : toyTiltDeg}deg);`}
          >
            <svg viewBox="0 0 30 18" width="30" height="18" fill="none">
              <ellipse
                cx="15"
                cy="10"
                rx="13.2"
                ry="5.5"
                fill="#F97316"
                stroke="#C2410C"
                stroke-width="1.2"
              />
              <ellipse cx="15" cy="8.8" rx="11.2" ry="4.1" fill="#FB923C" />
              <ellipse
                cx="15"
                cy="8.6"
                rx="7.4"
                ry="2.5"
                fill="#FDE047"
                stroke="#EA580C"
                stroke-width="0.9"
              />
              <path
                d="M7.5 7.4 C10.2 5.9 14.2 5.5 18.2 6"
                stroke="#FFFFFF"
                stroke-width="1.3"
                stroke-linecap="round"
                opacity="0.82"
              />
            </svg>
          </span>
        </div>
      {:else if activeToy.kind === 'ufo'}
        <div
          class="desktop-toy-passive is-ufo"
          style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
          aria-hidden="true"
        >
          <svg viewBox="0 0 34 34" width="34" height="34" fill="none">
            {#if activeToy.caught}
              <defs>
                <linearGradient id="zmUfoBeam" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stop-color="#2DD4BF" stop-opacity="0.52" />
                  <stop offset="100%" stop-color="#2DD4BF" stop-opacity="0.02" />
                </linearGradient>
              </defs>
              <polygon points="11,17 23,17 30,33 4,33" fill="url(#zmUfoBeam)" />
            {/if}
            <!-- Retro pixel glass dome -->
            <rect x="12" y="5" width="10" height="3" fill="#67E8F9" />
            <rect x="10" y="8" width="14" height="3" fill="#22D3EE" />
            <rect x="12" y="6" width="3" height="2" fill="#ECFEFF" />
            <!-- Pixel saucer hull -->
            <rect x="6" y="11" width="22" height="3" fill="#94A3B8" />
            <rect x="4" y="14" width="26" height="3" fill="#64748B" />
            <rect x="9" y="17" width="16" height="2" fill="#475569" />
            <!-- Pixel rim lights shifted by phase -->
            <rect x="8" y="14" width="3" height="2" fill={toyPhaseMod3 === 0 ? '#FDE047' : '#38BDF8'} />
            <rect x="15.5" y="14" width="3" height="2" fill={toyPhaseMod3 === 1 ? '#F472B6' : '#FDE047'} />
            <rect x="23" y="14" width="3" height="2" fill={toyPhaseMod3 === 2 ? '#34D399' : '#F472B6'} />
          </svg>
        </div>
      {/if}
    {/if}

    <!-- 3. Comic Emote Badges (above-right/left of head, NEVER covering Xiaoman's face!) -->
    {#if showComicEmote && sceneBadge}
      {#key sceneBadge}
        <div
          class="scene-comic-emote"
          style={`left:${comicEmotePos.left}px;top:${comicEmotePos.top}px;`}
          aria-hidden="true"
        >
          {#if sceneBadge === 'idea'}
            <svg viewBox="0 0 24 24" width="22" height="22" fill="none">
              <path
                d="M12 1.8 V4 M4.6 5 L6.2 6.6 M19.4 5 L17.8 6.6 M2.4 11.4 H4.6 M19.4 11.4 H21.6"
                stroke="#F59E0B"
                stroke-width="1.6"
                stroke-linecap="round"
              />
              <path
                d="M12 6.2 C8.8 6.2 6.8 8.5 6.8 11.2 C6.8 13.1 7.9 14.5 9.2 15.6 V17.2 H14.8 V15.6 C16.1 14.5 17.2 13.1 17.2 11.2 C17.2 8.5 15.2 6.2 12 6.2 Z"
                fill="#FEF08A"
                stroke="#D97706"
                stroke-width="1.4"
                stroke-linejoin="round"
              />
              <rect x="9.5" y="17.5" width="5" height="2.4" rx="1" fill="#94A3B8" stroke="#475569" stroke-width="1" />
              <path d="M10.4 10.6 C10.8 9.2 11.8 8.6 13 8.6" stroke="#FFFFFF" stroke-width="1.3" stroke-linecap="round" />
            </svg>
          {:else if sceneBadge === 'music'}
            <svg viewBox="0 0 24 24" width="22" height="22" fill="none">
              <path
                d="M9.5 16.8 V6.6 L19 4.6 V14.6"
                stroke="#EC4899"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <path d="M9.5 9.5 L19 7.5" stroke="#EC4899" stroke-width="1.6" />
              <ellipse cx="7.2" cy="17.2" rx="3" ry="2.2" transform="rotate(-14 7.2 17.2)" fill="#F472B6" stroke="#BE185D" stroke-width="1.1" />
              <ellipse cx="16.7" cy="15.2" rx="3" ry="2.2" transform="rotate(-14 16.7 15.2)" fill="#38BDF8" stroke="#0369A1" stroke-width="1.1" />
            </svg>
          {:else if sceneBadge === 'sweat'}
            <svg viewBox="0 0 24 24" width="20" height="20" fill="none">
              <path
                d="M12 3.2 C12 3.2 17.8 10.4 17.8 14.8 C17.8 18.2 15.2 20.8 12 20.8 C8.8 20.8 6.2 18.2 6.2 14.8 C6.2 10.4 12 3.2 12 3.2 Z"
                fill="#7DD3FC"
                stroke="#0284C7"
                stroke-width="1.5"
                stroke-linejoin="round"
              />
              <path d="M9.6 13.5 C9.4 15.3 10.2 16.8 11.4 17.5" stroke="#FFFFFF" stroke-width="1.6" stroke-linecap="round" />
            </svg>
          {:else if sceneBadge === 'anger'}
            <svg viewBox="0 0 24 24" width="21" height="21" fill="none">
              <path
                d="M9.5 4.5 Q10.5 9.5 5 10.2 M14.5 4.5 Q13.5 9.5 19 10.2 M9.5 19.5 Q10.5 14.5 5 13.8 M14.5 19.5 Q13.5 14.5 19 13.8"
                stroke="#EF4444"
                stroke-width="2.4"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          {:else if sceneBadge === 'sparkle'}
            <svg viewBox="0 0 24 24" width="22" height="22" fill="none">
              <path
                d="M10.5 2.5 L12.4 8.6 L18.5 10.5 L12.4 12.4 L10.5 18.5 L8.6 12.4 L2.5 10.5 L8.6 8.6 Z"
                fill="#FBBF24"
                stroke="#D97706"
                stroke-width="0.9"
                stroke-linejoin="round"
              />
              <path
                d="M18.5 14 L19.4 16.8 L22.2 17.7 L19.4 18.6 L18.5 21.4 L17.6 18.6 L14.8 17.7 L17.6 16.8 Z"
                fill="#FDE047"
              />
            </svg>
          {:else if sceneBadge === 'steam'}
            <svg viewBox="0 0 24 24" width="22" height="22" fill="none">
              <path
                d="M7.5 19 C5.6 16.2 9.4 13.6 7.5 10.6 C6.5 9 6.8 7.2 8 5.8"
                stroke="#E29578"
                stroke-width="2"
                stroke-linecap="round"
              />
              <path
                d="M12.5 19.5 C10.6 16.4 14.4 13.4 12.5 10.2 C11.4 8.3 11.8 6.2 13.2 4.6"
                stroke="#F2B880"
                stroke-width="2.1"
                stroke-linecap="round"
              />
              <path
                d="M17.4 18.8 C15.8 16.4 19 14 17.4 11.4 C16.6 10 16.8 8.4 17.8 7.2"
                stroke="#E29578"
                stroke-width="1.9"
                stroke-linecap="round"
              />
            </svg>
          {/if}
        </div>
      {/key}
    {/if}

    <!-- 4. Peaceful Night Moon + Static Mini Stars (tucked cleanly top-left of sleeping/cozy pet) -->
    {#if showNightMoon}
      <div
        class="scene-night-moon"
        style={`left:${nightMoonPos.left}px;top:${nightMoonPos.top}px;`}
        aria-hidden="true"
      >
        <svg viewBox="0 0 28 24" width="26" height="22" fill="none">
          <path
            d="M15.8 4.4 C11.6 4.8 8.6 8.3 8.8 12.5 C9 16.8 12.6 20 16.8 19.7 C18.6 19.6 20.1 18.8 21.2 17.6 C17.6 18.2 14.4 15.6 14.2 12 C14 9 15.8 6.4 18.4 5.2 C17.6 4.6 16.7 4.3 15.8 4.4 Z"
            fill="#FDE68A"
            stroke="#D97706"
            stroke-width="1.15"
            stroke-linejoin="round"
          />
          <path d="M5 7 L5.7 9 L7.7 9.7 L5.7 10.4 L5 12.4 L4.3 10.4 L2.3 9.7 L4.3 9 Z" fill="#FDE047" />
          <path d="M23 5 L23.5 6.5 L25 7 L23.5 7.5 L23 9 L22.5 7.5 L21 7 L22.5 6.5 Z" fill="#BAE6FD" />
        </svg>
      </div>
    {/if}

    <!-- 5. Finite 1.1s One-Shot Celebratory Confetti Burst (NO infinite!) -->
    {#if showConfetti}
      <div
        class="scene-confetti-burst"
        style={`top:${confettiTop}px;`}
        aria-hidden="true"
      >
        <svg viewBox="0 0 84 44" width="84" height="44" fill="none">
          <rect x="12" y="16" width="5" height="3" rx="1" transform="rotate(-24 12 16)" fill="#F43F5E" />
          <rect x="26" y="7" width="4.5" height="3" rx="1" transform="rotate(18 26 7)" fill="#38BDF8" />
          <circle cx="42" cy="6" r="2.6" fill="#FBBF24" />
          <rect x="54" y="8" width="5" height="3" rx="1" transform="rotate(-16 54 8)" fill="#34D399" />
          <rect x="68" y="16" width="4.8" height="3" rx="1" transform="rotate(28 68 16)" fill="#A78BFA" />
          <circle cx="20" cy="28" r="2.1" fill="#FDE047" />
          <circle cx="64" cy="27" r="2.1" fill="#FB7185" />
          <path d="M35 19 L39 14" stroke="#F97316" stroke-width="2" stroke-linecap="round" />
          <path d="M49 19 L45 14" stroke="#60A5FA" stroke-width="2" stroke-linecap="round" />
        </svg>
      </div>
    {/if}

    <!-- 6. Clickable Treasure Gift Badge (tucked cleanly beside pet, NEVER obscuring Xiaoman's face) -->
    {#if showGiftBadge && sceneBadge}
      {#key sceneBadge}
        <button
          type="button"
          class="desktop-gift-badge"
          class:is-left={giftOnLeft}
          class:is-right={!giftOnLeft}
          style={`bottom:${giftBottomPx}px;`}
          title="点一下收下小礼物"
          aria-label="桌面小礼物，点击收下"
          onclick={handleInteractClick}
        >
          {#if sceneBadge === 'gift-star'}
            <svg viewBox="0 0 20 20" width="16" height="16" fill="none" aria-hidden="true">
              <path
                d="M10 2.2 L12.3 7.1 L17.6 7.8 L13.7 11.4 L14.7 16.7 L10 14.1 L5.3 16.7 L6.3 11.4 L2.4 7.8 L7.7 7.1 Z"
                fill="#FDE047"
                stroke="#D97706"
                stroke-width="1.3"
                stroke-linejoin="round"
              />
            </svg>
          {:else if sceneBadge === 'gift-fish'}
            <svg viewBox="0 0 20 20" width="16" height="16" fill="none" aria-hidden="true">
              <path
                d="M3 10 C5.5 6.4 10.6 5.8 14.2 9 L17.4 6.6 V13.4 L14.2 11 C10.6 14.2 5.5 13.6 3 10 Z"
                fill="#FDBA74"
                stroke="#C2410C"
                stroke-width="1.25"
                stroke-linejoin="round"
              />
              <circle cx="7" cy="9.4" r="1" fill="#7C2D12" />
            </svg>
          {:else if sceneBadge === 'gift-clover'}
            <svg viewBox="0 0 20 20" width="16" height="16" fill="none" aria-hidden="true">
              <circle cx="7.4" cy="7.4" r="3.1" fill="#4ADE80" stroke="#15803D" stroke-width="1.1" />
              <circle cx="12.6" cy="7.4" r="3.1" fill="#4ADE80" stroke="#15803D" stroke-width="1.1" />
              <circle cx="7.4" cy="12.2" r="3.1" fill="#22C55E" stroke="#15803D" stroke-width="1.1" />
              <circle cx="12.6" cy="12.2" r="3.1" fill="#22C55E" stroke="#15803D" stroke-width="1.1" />
              <path d="M10 13.5 C10 15.8 11.2 17.2 12.8 18" stroke="#15803D" stroke-width="1.4" stroke-linecap="round" />
            </svg>
          {:else if sceneBadge === 'gift-crane'}
            <svg viewBox="0 0 20 20" width="16" height="16" fill="none" aria-hidden="true">
              <polygon
                points="2.5,11.5 10,8.5 13.5,13 7,14.5"
                fill="#FBCFE8"
                stroke="#DB2777"
                stroke-width="1.15"
                stroke-linejoin="round"
              />
              <polygon
                points="10,8.5 14.8,3.2 13.5,13"
                fill="#F9A8D4"
                stroke="#DB2777"
                stroke-width="1.15"
                stroke-linejoin="round"
              />
              <polygon
                points="10,8.5 5.2,4.4 8.2,11.6"
                fill="#FCE7F3"
                stroke="#DB2777"
                stroke-width="1.15"
                stroke-linejoin="round"
              />
              <path d="M14.8 3.2 L17.6 4.6" stroke="#DB2777" stroke-width="1.2" stroke-linecap="round" />
            </svg>
          {/if}
          <span class="gift-badge-label">收礼</span>
        </button>
      {/key}
    {/if}
  </div>
{/if}

<style>
  /* Strictly ZERO infinite CSS animations, ZERO filter: drop-shadow/blur, ZERO backdrop-filter,
     ZERO color-mix/:has/@property/nesting, ZERO unconditional will-change (Safari 15 safe). */
  .pet-scene-back {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    left: 0;
    pointer-events: none;
    z-index: 4;
  }

  .pet-scene-front {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    left: 0;
    pointer-events: none;
    z-index: 6;
  }

  .pet-scene-front.is-ghost .desktop-toy-target,
  .pet-scene-front.is-ghost .desktop-skit-box,
  .pet-scene-front.is-ghost .desktop-gift-badge {
    pointer-events: none;
  }

  .scene-lamp-cone {
    position: absolute;
    bottom: 0;
    pointer-events: none;
    animation: zm-scene-pop-in 240ms ease-out 1 backwards;
  }

  .scene-lamp-cone.is-left {
    left: -14px;
  }

  .scene-lamp-cone.is-right {
    right: -14px;
  }

  .scene-ground-prop {
    position: absolute;
    bottom: 2px;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    pointer-events: none;
    animation: zm-scene-pop-in 220ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .scene-ground-prop.is-left {
    left: 4px;
  }

  .scene-ground-prop.is-right {
    right: 4px;
  }

  .scene-ground-prop.is-left.is-inset {
    left: 34px;
  }

  .scene-ground-prop.is-right.is-inset {
    right: 34px;
  }

  /* Yellow TAXI off-work commute vehicle (zero infinite animations, Safari 15 safe).
     IMPORTANT: never apply transform-animating keyframes directly on .desktop-taxi-back/.desktop-taxi
     because they own translateX(-50%) / scaleX(-1); animate the inner .taxi-svg only on boarding. */
  .desktop-taxi-back,
  .desktop-taxi {
    position: absolute;
    left: 50%;
    bottom: 0;
    transform: translateX(-50%);
    pointer-events: none;
  }

  .desktop-taxi-back.is-boarding .taxi-svg,
  .desktop-taxi.is-boarding .taxi-svg {
    animation: zm-scene-pop-in 200ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-taxi-back.is-flipped,
  .desktop-taxi.is-flipped {
    transform: translateX(-50%) scaleX(-1);
  }

  .desktop-taxi-back.is-bounce,
  .desktop-taxi.is-bounce {
    transform: translateX(-50%) translateY(-1.5px);
  }

  .desktop-taxi-back.is-flipped.is-bounce,
  .desktop-taxi.is-flipped.is-bounce {
    transform: translateX(-50%) translateY(-1.5px) scaleX(-1);
  }

  .taxi-svg {
    display: block;
    width: 100%;
    height: 100%;
  }

  .desktop-taxi-sign {
    position: absolute;
    bottom: 42px;
    padding: 3px 7px;
    border-radius: 999px;
    background: #fef08a;
    border: 1.5px solid #b45309;
    color: #78350f;
    font-size: 9.5px;
    font-weight: 800;
    letter-spacing: 0.06em;
    line-height: 1.1;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    pointer-events: none;
    box-shadow: 0 2px 6px rgba(120, 53, 15, 0.2);
    animation: zm-scene-pop-in 200ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-taxi-sign.is-left {
    left: 8px;
  }

  .desktop-taxi-sign.is-right {
    right: 8px;
  }

  .taxi-sign-dot {
    width: 5px;
    height: 5px;
    border-radius: 999px;
    background: #f59e0b;
  }

  /* Cardboard Box Skit Front Flap */
  .desktop-skit-box {
    position: absolute;
    left: 50%;
    bottom: 0;
    transform: translateX(-50%);
    padding: 0;
    margin: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
    pointer-events: auto;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    transition: transform 150ms cubic-bezier(0.22, 1, 0.36, 1);
    animation: zm-scene-box-in 220ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-skit-box:hover {
    transform: translateX(-50%) translateY(-1.5px) scale(1.03);
  }

  .desktop-skit-box:active {
    transform: translateX(-50%) scale(0.96);
  }

  .desktop-skit-box-pop {
    position: absolute;
    left: 50%;
    bottom: 0;
    transform: translateX(-50%);
    pointer-events: none;
    animation: zm-scene-box-pop 350ms cubic-bezier(0.34, 1.48, 0.64, 1) 1 forwards;
  }

  .skit-box-svg {
    display: block;
    width: 100%;
    height: 100%;
  }

  /* Toys: passive & clickable targets */
  .desktop-toy-passive {
    position: absolute;
    top: 0;
    left: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  .desktop-toy-target {
    position: absolute;
    top: 0;
    left: 0;
    padding: 0;
    margin: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    pointer-events: auto;
    outline: none;
    -webkit-tap-highlight-color: transparent;
  }

  .toy-orient {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transform-origin: center center;
  }

  .toy-orient.is-flipped {
    transform: scaleX(-1);
  }

  .toy-catch-burst {
    display: block;
    animation: zm-scene-catch-burst 550ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  /* Comic Emotes */
  .scene-comic-emote {
    position: absolute;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    animation: zm-scene-emote-in 220ms cubic-bezier(0.34, 1.56, 0.64, 1) 1 backwards;
  }

  .scene-night-moon {
    position: absolute;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    animation: zm-scene-pop-in 260ms ease-out 1 backwards;
  }

  .scene-confetti-burst {
    position: absolute;
    left: 50%;
    margin-left: -42px;
    width: 84px;
    height: 44px;
    pointer-events: none;
    animation: zm-scene-confetti 1100ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  /* Clickable Treasure Gift Badge */
  .desktop-gift-badge {
    position: absolute;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 3px 7px 3px 5px;
    margin: 0;
    border-radius: 999px;
    border: 1px solid var(--box-border, rgba(217, 119, 6, 0.45));
    background: var(--box-bg, rgba(255, 248, 235, 0.97));
    color: var(--bubble-care-text, #92400e);
    box-shadow: 0 3px 10px rgba(180, 120, 24, 0.22);
    font-size: 9.5px;
    font-weight: 700;
    line-height: 1.2;
    white-space: nowrap;
    cursor: pointer;
    pointer-events: auto;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    transition: transform 140ms ease;
    animation: zm-scene-emote-in 240ms cubic-bezier(0.34, 1.56, 0.64, 1) 1 backwards;
  }

  .desktop-gift-badge.is-left {
    left: 6px;
  }

  .desktop-gift-badge.is-right {
    right: 6px;
  }

  .desktop-gift-badge:hover {
    transform: translate3d(0, -2px, 0) scale(1.06);
  }

  .desktop-gift-badge:active {
    transform: scale(0.94);
  }

  .gift-badge-label {
    display: inline-block;
  }

  @keyframes zm-scene-pop-in {
    0% {
      opacity: 0;
      transform: scale(0.86);
    }
    100% {
      opacity: 1;
      transform: scale(1);
    }
  }

  @keyframes zm-scene-emote-in {
    0% {
      opacity: 0;
      transform: translate3d(0, 6px, 0) scale(0.5);
    }
    70% {
      opacity: 1;
      transform: translate3d(0, -2px, 0) scale(1.1);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  @keyframes zm-scene-box-in {
    0% {
      opacity: 0;
      transform: translateX(-50%) translateY(6px) scale(0.92);
    }
    100% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) scale(1);
    }
  }

  @keyframes zm-scene-box-pop {
    0% {
      opacity: 0.9;
      transform: translateX(-50%) scale(0.94, 0.88);
    }
    45% {
      opacity: 1;
      transform: translateX(-50%) translateY(-4px) scale(1.08, 1.06);
    }
    100% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) scale(1, 1);
    }
  }

  @keyframes zm-scene-catch-burst {
    0% {
      opacity: 0.2;
      transform: scale(0.45);
    }
    35% {
      opacity: 1;
      transform: scale(1.18);
    }
    100% {
      opacity: 0;
      transform: scale(1.42);
    }
  }

  @keyframes zm-scene-confetti {
    0% {
      opacity: 0;
      transform: translate3d(0, 10px, 0) scale(0.55);
    }
    24% {
      opacity: 1;
      transform: translate3d(0, -6px, 0) scale(1.08);
    }
    75% {
      opacity: 1;
      transform: translate3d(0, 4px, 0) scale(1);
    }
    100% {
      opacity: 0;
      transform: translate3d(0, 14px, 0) scale(0.94);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .scene-lamp-cone,
    .scene-ground-prop,
    .desktop-skit-box,
    .desktop-skit-box-pop,
    .toy-catch-burst,
    .scene-comic-emote,
    .scene-night-moon,
    .scene-confetti-burst,
    .desktop-gift-badge {
      animation: none !important;
      transition-duration: 0ms !important;
    }
  }
</style>
