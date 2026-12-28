<script lang="ts">
  import type {
    PetSceneBadgeKind,
    PetSkitPropKind,
    PetToyStateDto
  } from '../ipc/types';
  import boxBackUrl from './props/assets/box_back.webp';
  import boxFrontUrl from './props/assets/box_front.webp';
  import taxiBackUrl from './props/assets/taxi_back.webp';
  import taxiFrontAUrl from './props/assets/taxi_front_a.webp';
  import taxiFrontBUrl from './props/assets/taxi_front_b.webp';
  import propCoffeeMugUrl from './props/assets/prop_coffee_mug.webp';
  import propMiniPlantUrl from './props/assets/prop_mini_plant.webp';
  import propNightLampUrl from './props/assets/prop_night_lamp.webp';
  import propStoryBookUrl from './props/assets/prop_story_book.webp';
  import propLaptopUrl from './props/assets/prop_laptop.webp';
  import toyButterflyUrl from './props/assets/toy_butterfly.webp';
  import toyPaperPlaneUrl from './props/assets/toy_paper_plane.webp';
  import toyFrisbeeUrl from './props/assets/toy_frisbee.webp';
  import toyUfoUrl from './props/assets/toy_ufo.webp';
  import giftFishUrl from './props/assets/gift_fish.webp';
  import giftCloverUrl from './props/assets/gift_clover.webp';
  import giftCraneUrl from './props/assets/gift_crane.webp';
  import giftStarUrl from './props/assets/gift_star.webp';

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

  const GIFT_BADGE_IMAGES: Readonly<Partial<Record<PetSceneBadgeKind, string>>> = {
    'gift-star': giftStarUrl,
    'gift-fish': giftFishUrl,
    'gift-clover': giftCloverUrl,
    'gift-crane': giftCraneUrl
  };

  const SKIT_TO_EQUIPPED_PROP: Readonly<Partial<Record<PetSkitPropKind, string>>> = {
    'coffee-sniff': 'prop-coffee-mug',
    'plant-poke': 'prop-mini-plant',
    'lamp-cozy': 'prop-night-lamp',
    'book-read': 'prop-story-book'
  };

  const TEMP_SKIT_PROP_IMAGES: Readonly<Partial<Record<PetSkitPropKind, string>>> = {
    'coffee-sniff': propCoffeeMugUrl,
    'plant-poke': propMiniPlantUrl,
    'lamp-cozy': propNightLampUrl,
    'book-read': propStoryBookUrl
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

  // Active Toy derived geometry (100% Rust-driven, ZERO timers; fallback when native overlay is off)
  const showActiveToy = $derived(
    Boolean(activeToy && activeToy.visible) && !menuOpen && !isSleeping
  );
  const toySize = $derived.by(() => {
    if (!activeToy) return { w: 32, h: 32 };
    switch (activeToy.kind) {
      case 'laser':
        return { w: 22, h: 22 };
      case 'butterfly':
        return { w: 42, h: 38 };
      case 'bubbles':
        return { w: 48, h: 48 };
      case 'paper-plane':
        return { w: 38, h: 28 };
      case 'frisbee':
        return { w: 36, h: 22 };
      case 'ufo':
        return { w: 40, h: 40 };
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
  const butterflyFlapScaleX = $derived(
    toyPhaseMod3 === 0 ? 1 : toyPhaseMod3 === 1 ? 0.66 : 0.36
  );
  const butterflyPitchDeg = $derived(
    (toyFacingLeft ? -34 : 34) + Math.round(clamp(toyTiltDeg * 0.45, -16, 16))
  );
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

  const giftBadgeImg = $derived(sceneBadge ? (GIFT_BADGE_IMAGES[sceneBadge] ?? null) : null);
  const showGiftBadge = $derived(
    Boolean(giftBadgeImg) && !menuOpen && !isSleeping && !isDragging && !isClimbing
  );
  const giftOnLeft = $derived(!facingLeft);
  const giftBottomPx = $derived(activeProps.length > 0 ? 38 : 6);

  // Interactive skit prop logic (no duplicate if already equipped in activeProps!)
  const skitGroundActive = $derived(
    Boolean(skitProp) && !menuOpen && !isSleeping && !isDragging && !isClimbing
  );
  const showSkitBoxHide = $derived(skitGroundActive && skitProp === 'box-hide');
  const showSkitBoxPop = $derived(skitGroundActive && skitProp === 'box-pop');
  const showSkitBoxAny = $derived(showSkitBoxHide || showSkitBoxPop);
  // Real two-layer corrugated box (256x152 shared frame): front lip covers ~42% pet height while
  // upright back flap rises behind Xiaoman's ears so she genuinely sits INSIDE the cardboard box!
  const skitBoxDims = $derived.by(() => {
    const width = Math.round(clamp(spriteWidth * 1.12, 74, stageSize - 8));
    const height = Math.round(width * (152 / 256));
    return { width, height };
  });

  const tempSkitPropKind = $derived.by((): PetSkitPropKind | null => {
    if (!skitGroundActive || !skitProp) return null;
    const mapped = SKIT_TO_EQUIPPED_PROP[skitProp];
    if (!mapped) return null;
    if (activeProps.includes(mapped)) return null;
    return skitProp;
  });
  const tempSkitPropImg = $derived(
    tempSkitPropKind ? (TEMP_SKIT_PROP_IMAGES[tempSkitPropKind] ?? null) : null
  );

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

  // Off-work / return-to-work realistic yellow TAXI commute overlay (Rust-driven phase a/b, 0 timers!)
  const showTaxiHail = $derived(skitGroundActive && skitProp === 'taxi-hail');
  const showTaxiBoard = $derived(skitGroundActive && skitProp === 'taxi-board');
  const showTaxiRide = $derived(
    skitGroundActive && (skitProp === 'taxi-ride-a' || skitProp === 'taxi-ride-b')
  );
  const showTaxiCar = $derived(showTaxiBoard || showTaxiRide);
  const taxiPhaseB = $derived(skitProp === 'taxi-ride-b');
  const taxiDims = $derived.by(() => {
    const width = Math.round(clamp(spriteWidth * 1.62, 118, stageSize - 4));
    const height = Math.round(width * 0.5375);
    return { width, height };
  });
</script>

<!-- Back Layer (z-index: 4, strictly behind .desktop-pet-anchor z-index: 5) -->
{#if tempSkitPropImg || showLampCone || showWorkLaptop || showTaxiCar || showSkitBoxAny}
  <div class="pet-scene-back" aria-hidden="true">
    {#if showSkitBoxAny}
      <div
        class="desktop-skit-box-back"
        class:is-pop={showSkitBoxPop}
        style={`width:${skitBoxDims.width}px;height:${skitBoxDims.height}px;`}
      >
        <img
          class="skit-box-img"
          src={boxBackUrl}
          width={skitBoxDims.width}
          height={skitBoxDims.height}
          alt=""
          draggable="false"
          decoding="async"
        />
      </div>
    {/if}

    {#if showTaxiCar}
      <div
        class="desktop-taxi-back"
        class:is-flipped={facingLeft}
        class:is-boarding={showTaxiBoard}
        class:is-bounce={showTaxiRide && taxiPhaseB}
        style={`width:${taxiDims.width}px;height:${taxiDims.height}px;`}
      >
        <img
          class="taxi-img"
          src={taxiBackUrl}
          width={taxiDims.width}
          height={taxiDims.height}
          alt=""
          draggable="false"
          decoding="async"
        />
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
        <img
          class="scene-prop-img is-laptop-img"
          src={propLaptopUrl}
          width="40"
          height="36"
          alt=""
          draggable="false"
          decoding="async"
        />
      </div>
    {/if}

    {#if tempSkitPropImg}
      <div
        class="scene-ground-prop is-temp-skit"
        class:is-left={tempSkitPropSide === 'left'}
        class:is-right={tempSkitPropSide === 'right'}
        class:is-inset={tempSkitPropInset}
      >
        {#if tempSkitPropKind === 'lamp-cozy'}
          <svg class="scene-temp-lamp-glow" viewBox="0 0 38 38" width="38" height="38" fill="none">
            <defs>
              <radialGradient id="zmSceneTempLampGlow" cx="50%" cy="44%" r="50%">
                <stop offset="0%" stop-color="#FFE58F" stop-opacity="0.82" />
                <stop offset="65%" stop-color="#FFD066" stop-opacity="0.28" />
                <stop offset="100%" stop-color="#FFD066" stop-opacity="0" />
              </radialGradient>
            </defs>
            <circle cx="19" cy="15" r="16" fill="url(#zmSceneTempLampGlow)" />
          </svg>
        {/if}
        <img
          class="scene-prop-img"
          src={tempSkitPropImg}
          width="34"
          height="34"
          alt=""
          draggable="false"
          decoding="async"
        />
      </div>
    {/if}
  </div>
{/if}

<!-- Front Layer (z-index: 6, above pet ground base, cleanly below .pet-mini-menu z-index: 25) -->
{#if showActiveToy || showComicEmote || showNightMoon || showConfetti || showGiftBadge || showSkitBoxHide || showSkitBoxPop || showTaxiHail || showTaxiCar}
  <div class="pet-scene-front" class:is-ghost={isGhostFocus}>
    <!-- 0. Off-work Yellow Taxi Commute Foreground (real miniature yellow cab with open passenger window!) -->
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
        <div class="taxi-layer">
          {#if showTaxiRide}
            <!-- Subtle warm headlight cone + soft exhaust puffs -->
            <svg
              class="taxi-fx-svg"
              viewBox="0 0 320 172"
              width={taxiDims.width}
              height={taxiDims.height}
              fill="none"
            >
              <defs>
                <linearGradient id="zmTaxiHeadlight" x1="0" y1="0.5" x2="1" y2="0.5">
                  <stop offset="0%" stop-color="#FEF08A" stop-opacity="0.46" />
                  <stop offset="100%" stop-color="#FEF08A" stop-opacity="0" />
                </linearGradient>
              </defs>
              <polygon points="300,104 320,90 320,136 300,122" fill="url(#zmTaxiHeadlight)" />
              {#if taxiPhaseB}
                <circle cx="14" cy="138" r="8" fill="#E2E8F0" opacity="0.55" />
                <circle cx="26" cy="133" r="5.5" fill="#F1F5F9" opacity="0.5" />
              {:else}
                <circle cx="19" cy="139" r="6.5" fill="#E2E8F0" opacity="0.52" />
                <circle cx="8" cy="134" r="4.5" fill="#F1F5F9" opacity="0.42" />
              {/if}
            </svg>
          {/if}
          <img
            class="taxi-img"
            src={taxiPhaseB ? taxiFrontBUrl : taxiFrontAUrl}
            width={taxiDims.width}
            height={taxiDims.height}
            alt=""
            draggable="false"
            decoding="async"
          />
        </div>
      </div>
    {/if}

    <!-- 1. Interactive Real Corrugated Cardboard Box Front Wall (Xiaoman sits between box_back & box_front!) -->
    {#if showSkitBoxHide}
      <button
        type="button"
        class="desktop-skit-box"
        style={`width:${skitBoxDims.width}px;height:${skitBoxDims.height}px;`}
        title="点一下看看箱子里是谁～"
        aria-label="神秘纸箱，点击看看箱子里是谁"
        onclick={handleInteractClick}
      >
        <img
          class="skit-box-img"
          src={boxFrontUrl}
          width={skitBoxDims.width}
          height={skitBoxDims.height}
          alt=""
          draggable="false"
          decoding="async"
        />
      </button>
    {:else if showSkitBoxPop}
      <div
        class="desktop-skit-box-pop"
        style={`width:${skitBoxDims.width}px;height:${skitBoxDims.height}px;`}
        aria-hidden="true"
      >
        <svg class="skit-box-burst" viewBox="0 0 88 22" width={skitBoxDims.width} height="18" fill="none">
          <path
            d="M16 14 L9 5 M44 10 V2 M72 14 L79 5"
            stroke="#F59E0B"
            stroke-width="2.1"
            stroke-linecap="round"
          />
        </svg>
        <img
          class="skit-box-img"
          src={boxFrontUrl}
          width={skitBoxDims.width}
          height={skitBoxDims.height}
          alt=""
          draggable="false"
          decoding="async"
        />
      </div>
    {/if}

    <!-- 2. Active Toy Fallback Layer (laser / butterfly / bubbles / paper-plane / frisbee / ufo) -->
    {#if showActiveToy && activeToy}
      {#if activeToy.kind === 'laser'}
        <div
          class="desktop-toy-passive is-laser"
          style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
          aria-hidden="true"
        >
          <svg viewBox="0 0 22 22" width="22" height="22" fill="none">
            <defs>
              <radialGradient id="zmFallbackLaser" cx="50%" cy="50%" r="50%">
                <stop offset="0%" stop-color="#FFF5F7" stop-opacity="1" />
                <stop offset="18%" stop-color="#FF2E54" stop-opacity="0.96" />
                <stop offset="48%" stop-color="#FF1744" stop-opacity="0.45" />
                <stop offset="100%" stop-color="#FF1744" stop-opacity="0" />
              </radialGradient>
            </defs>
            <circle cx="11" cy="11" r="10.5" fill="url(#zmFallbackLaser)" />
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
            <span
              class="toy-orient"
              style={`transform:rotate(${butterflyPitchDeg}deg) scaleX(${butterflyFlapScaleX});`}
            >
              <img
                class="toy-photo-img"
                src={toyButterflyUrl}
                width={toySize.w}
                height={toySize.h}
                alt=""
                draggable="false"
                decoding="async"
              />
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
              <span
                class="toy-orient"
                style={`transform:rotate(${butterflyPitchDeg}deg) scaleX(${butterflyFlapScaleX});`}
              >
                <img
                  class="toy-photo-img"
                  src={toyButterflyUrl}
                  width={toySize.w}
                  height={toySize.h}
                  alt=""
                  draggable="false"
                  decoding="async"
                />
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
            <svg viewBox="0 0 48 48" width="48" height="48" fill="none" aria-hidden="true">
              <defs>
                <radialGradient id="zmSoapBub1" cx="44%" cy="42%" r="56%">
                  <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.04" />
                  <stop offset="68%" stop-color="#A5F3FC" stop-opacity="0.16" />
                  <stop offset="88%" stop-color="#F9A8D4" stop-opacity="0.52" />
                  <stop offset="96%" stop-color="#67E8F9" stop-opacity="0.78" />
                  <stop offset="100%" stop-color="#FFFFFF" stop-opacity="0.88" />
                </radialGradient>
                <radialGradient id="zmSoapBub2" cx="44%" cy="42%" r="56%">
                  <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.04" />
                  <stop offset="70%" stop-color="#E9D5FF" stop-opacity="0.18" />
                  <stop offset="90%" stop-color="#67E8F9" stop-opacity="0.56" />
                  <stop offset="100%" stop-color="#F9A8D4" stop-opacity="0.82" />
                </radialGradient>
              </defs>
              <g transform={`translate(${bubbleDrift.dx.toFixed(1)}, ${bubbleDrift.dy.toFixed(1)})`}>
                <circle cx="21" cy="25" r="11.5" fill="url(#zmSoapBub1)" />
                <path
                  d="M14.4 20.6 C15.4 17.5 17.8 16 20.8 15.8"
                  stroke="#FFFFFF"
                  stroke-width="1.8"
                  stroke-linecap="round"
                  opacity="0.92"
                />
                <circle cx="25.8" cy="29.5" r="1.4" fill="#FDE7F3" opacity="0.78" />
              </g>
              {#if bubbleCount >= 2}
                <g transform={`translate(${(-bubbleDrift.dx * 0.8).toFixed(1)}, ${(bubbleDrift.dy * 0.9).toFixed(1)})`}>
                  <circle cx="35" cy="16" r="7.4" fill="url(#zmSoapBub2)" />
                  <path
                    d="M31.1 13.4 C31.8 11.7 33.2 10.8 35 10.7"
                    stroke="#FFFFFF"
                    stroke-width="1.45"
                    stroke-linecap="round"
                    opacity="0.9"
                  />
                </g>
              {/if}
              {#if bubbleCount >= 3}
                <g transform={`translate(${(bubbleDrift.dx * 0.7).toFixed(1)}, ${(-bubbleDrift.dy * 0.8).toFixed(1)})`}>
                  <circle cx="34" cy="35" r="5.6" fill="url(#zmSoapBub1)" />
                  <path
                    d="M31.4 33 C31.9 31.8 32.9 31.2 34.1 31.1"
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
              <circle cx="22" cy="22" r="12" stroke="#7DD3FC" stroke-width="1.3" stroke-dasharray="3 4" />
              <circle cx="11" cy="14" r="2" fill="#7DD3FC" />
              <circle cx="33" cy="13" r="1.8" fill="#BAE6FD" />
              <circle cx="31" cy="32" r="2" fill="#7DD3FC" />
              <circle cx="13" cy="31" r="1.6" fill="#E0F2FE" />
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
            <img
              class="toy-photo-img"
              src={toyPaperPlaneUrl}
              width={toySize.w}
              height={toySize.h}
              alt=""
              draggable="false"
              decoding="async"
            />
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
            <img
              class="toy-photo-img"
              src={toyFrisbeeUrl}
              width={toySize.w}
              height={toySize.h}
              alt=""
              draggable="false"
              decoding="async"
            />
          </span>
        </div>
      {:else if activeToy.kind === 'ufo'}
        <div
          class="desktop-toy-passive is-ufo"
          style={`width:${toySize.w}px;height:${toySize.h}px;transform:translate3d(${toyPos.x}px, ${toyPos.y}px, 0);`}
          aria-hidden="true"
        >
          <div class="toy-ufo-wrap">
            {#if activeToy.caught}
              <svg class="toy-ufo-beam" viewBox="0 0 40 40" width="40" height="40" fill="none">
                <defs>
                  <linearGradient id="zmUfoBeam" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0%" stop-color="#2DD4BF" stop-opacity="0.52" />
                    <stop offset="100%" stop-color="#2DD4BF" stop-opacity="0.02" />
                  </linearGradient>
                </defs>
                <polygon points="13,20 27,20 35,39 5,39" fill="url(#zmUfoBeam)" />
              </svg>
            {/if}
            <img
              class="toy-photo-img"
              src={toyUfoUrl}
              width={toySize.w}
              height={toySize.h}
              alt=""
              draggable="false"
              decoding="async"
            />
          </div>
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

    <!-- 6. Clickable Treasure Gift Badge (real miniature studio photo icons!) -->
    {#if showGiftBadge && giftBadgeImg && sceneBadge}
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
          <img
            class="gift-badge-img"
            src={giftBadgeImg}
            width="18"
            height="18"
            alt=""
            draggable="false"
            decoding="async"
          />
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
    bottom: 1px;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    pointer-events: none;
    animation: zm-scene-pop-in 220ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .scene-ground-prop.is-left {
    left: 3px;
  }

  .scene-ground-prop.is-right {
    right: 3px;
  }

  .scene-ground-prop.is-left.is-inset {
    left: 36px;
  }

  .scene-ground-prop.is-right.is-inset {
    right: 36px;
  }

  .scene-temp-lamp-glow {
    position: absolute;
    left: -2px;
    bottom: 0;
    pointer-events: none;
  }

  .scene-prop-img {
    position: relative;
    display: block;
    width: 34px;
    height: 34px;
    object-fit: contain;
    object-position: center bottom;
    user-select: none;
    -webkit-user-drag: none;
  }

  .scene-prop-img.is-laptop-img {
    width: 40px;
    height: 36px;
  }

  /* Yellow TAXI off-work commute vehicle (zero infinite animations, Safari 15 safe).
     Center vehicle horizontally inside the stage (translateX(-50%)) so neither bumper ever clips;
     DesktopPetApp aligns the rider with --taxi-shift-x (+4.7% right / -4.7% flipped) dead-center
     inside the open passenger window (54.7% of car width). */
  .desktop-taxi-back,
  .desktop-taxi {
    position: absolute;
    left: 50%;
    bottom: 0;
    transform: translateX(-50%);
    pointer-events: none;
  }

  .desktop-taxi-back.is-boarding .taxi-img,
  .desktop-taxi.is-boarding .taxi-layer {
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

  .taxi-layer {
    position: relative;
    width: 100%;
    height: 100%;
  }

  .taxi-fx-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  .taxi-img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
    object-position: center bottom;
    user-select: none;
    -webkit-user-drag: none;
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

  /* Real Two-Layer Cardboard Box Skit (back flap behind pet, front wall in front of pet) */
  .desktop-skit-box-back {
    position: absolute;
    left: 50%;
    bottom: 0;
    transform: translateX(-50%);
    pointer-events: none;
    animation: zm-scene-box-in 220ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-skit-box-back.is-pop {
    animation: zm-scene-box-pop 350ms cubic-bezier(0.34, 1.48, 0.64, 1) 1 forwards;
  }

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

  .skit-box-burst {
    position: absolute;
    left: 0;
    top: -12px;
    pointer-events: none;
  }

  .skit-box-img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
    object-position: center bottom;
    user-select: none;
    -webkit-user-drag: none;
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

  .toy-photo-img {
    display: block;
    object-fit: contain;
    user-select: none;
    -webkit-user-drag: none;
  }

  .toy-ufo-wrap {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
  }

  .toy-ufo-beam {
    position: absolute;
    inset: 0;
    pointer-events: none;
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
    padding: 3px 7px 3px 4px;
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

  .gift-badge-img {
    display: block;
    width: 18px;
    height: 18px;
    object-fit: contain;
    user-select: none;
    -webkit-user-drag: none;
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
    .desktop-skit-box-back,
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
