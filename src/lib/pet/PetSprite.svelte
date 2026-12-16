<script lang="ts">
  import type { PetAnim, PetPose, PetSpecies } from './species';

  interface Props {
    species: PetSpecies;
    pose: PetPose;
    anim?: PetAnim;
    mode?: 'normal' | 'empty';
    eyeX?: number;
    eyeY?: number;
    compact?: boolean;
    size?: number;
    sleeping?: boolean;
    walkCycles?: number;
    typingPace?: 'normal' | 'fast';
  }

  let {
    species,
    pose,
    anim = 'none',
    mode = 'normal',
    eyeX = 0,
    eyeY = 0,
    compact = false,
    size,
    sleeping = false,
    walkCycles = 8,
    typingPace = 'normal'
  }: Props = $props();

  const renderWidth = $derived(size ?? (compact ? 42 : 52));
  const renderHeight = $derived(
    size ? Math.round((size * 52) / 60) : compact ? 36 : 45
  );

  const pxEyeX = $derived(Math.max(-1, Math.min(1, Math.round(eyeX * 0.7))));
  const pxEyeY = $derived(Math.max(-1, Math.min(1, Math.round(eyeY * 0.7))));
  const isWalking = $derived(pose === 'walk' || anim === 'walk');
  const isWagging = $derived(
    anim === 'wag' ||
      anim === 'celebrate' ||
      anim === 'hop' ||
      anim === 'tilt' ||
      anim === 'shy' ||
      anim === 'greet' ||
      anim === 'fetch-ball'
  );
  const isPerking = $derived(anim === 'perk' || anim === 'tilt' || anim === 'alert');
  const isPatting = $derived(anim === 'pat' || anim === 'bat-edge' || anim === 'push-ball');
  const isYawning = $derived(anim === 'yawn');
  const isWorriedShake = $derived(anim === 'worried-shake');
  const isTyping = $derived(anim === 'type');
  const isTypingFast = $derived(anim === 'type' && typingPace === 'fast');
  const isDangling = $derived(pose === 'dangle' || anim === 'dangle');
  const isPickup = $derived(anim === 'pickup');
  const isClimbing = $derived(pose === 'climb' || anim === 'climb');
  const isMantling = $derived(anim === 'mantle');
  const isFalling = $derived(pose === 'fall');
  const isPetted = $derived(pose === 'petted' || anim === 'petted');
  const isEating = $derived(anim === 'eat');
  const isPouting = $derived(anim === 'pout');
  const isRolling = $derived(anim === 'roll');
  const isWaving = $derived(anim === 'wave' || anim === 'greet');
  const isAlert = $derived(anim === 'alert');
  const isScratching = $derived(anim === 'scratch');
  const isLickingPaw = $derived(anim === 'lick-paw');
  const isStretching = $derived(anim === 'stretch');
  const isKneading = $derived(anim === 'knead');
  const isLoafing = $derived(anim === 'loaf');
  const isPouncing = $derived(anim === 'pounce');
  const isBatting = $derived(anim === 'bat-edge' || anim === 'push-ball');
  const isSnubbing = $derived(anim === 'snub');
  const isChasingTail = $derived(anim === 'chase-tail');
  const isDigging = $derived(anim === 'dig');
  const isWaitLying = $derived(anim === 'wait-lie');
  const isGreeting = $derived(anim === 'greet');
  const isFetchingBall = $derived(anim === 'fetch-ball');
  const isPixelBeep = $derived(anim === 'pixel-beep');
  const isPixelScan = $derived(anim === 'pixel-scan');
  const isPixelCharge = $derived(anim === 'pixel-charge');
  const isBreathing = $derived(
    !sleeping &&
      mode === 'normal' &&
      (pose === 'sit' || pose === 'stand') &&
      anim === 'none'
  );
  const isBlinking = $derived(
    !sleeping &&
      mode === 'normal' &&
      !isYawning &&
      !isEating &&
      !isRolling &&
      !isSnubbing &&
      (pose === 'sit' || pose === 'stand' || pose === 'walk')
  );
  const hideShadow = $derived(
    pose === 'dangle' || pose === 'climb' || pose === 'fall'
  );

  const animClassSuffix = $derived.by(() => {
    const classes: string[] = [];
    if (isTypingFast) classes.push('is-typing-fast');
    if (isPickup) classes.push('is-pickup');
    if (isMantling) classes.push('is-mantling');
    if (isAlert) classes.push('is-alert');
    if (isScratching) classes.push('is-scratching');
    if (isLickingPaw) classes.push('is-lick-paw');
    if (isStretching) classes.push('is-stretch');
    if (isKneading) classes.push('is-knead');
    if (isLoafing) classes.push('is-loaf');
    if (isPouncing) classes.push('is-pounce');
    if (isBatting) classes.push('is-bat-edge');
    if (isSnubbing) classes.push('is-snub');
    if (isChasingTail) classes.push('is-chase-tail');
    if (isDigging) classes.push('is-dig');
    if (isWaitLying) classes.push('is-wait-lie');
    if (isGreeting) classes.push('is-greet');
    if (isFetchingBall) classes.push('is-fetch-ball');
    if (isPixelBeep) classes.push('is-pixel-beep');
    if (isPixelScan) classes.push('is-pixel-scan');
    if (isPixelCharge) classes.push('is-pixel-charge');
    return classes.join(' ');
  });
</script>

{#if mode === 'empty'}
  {#if species === 'puppy'}
    <svg
      class="pet-svg pet-empty-svg"
      viewBox="0 0 96 74"
      width="88"
      height="68"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <ellipse cx="48" cy="67" rx="31" ry="4.5" fill="var(--text-primary, #43362b)" opacity="0.1" />
      <path
        d="M24 55 C16 53 13 46 16.5 42 C18.8 39.6 22 41.8 21 45 C20.4 47.4 22.4 49.8 26 51"
        fill="#FFFDF7"
        stroke="#46372A"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M33 21 C25 22.5 22 30 25 35.5 C27.4 38.5 33 36.2 34.5 29.8"
        fill="#F3DFC1"
        stroke="#46372A"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M63 21 C71 22.5 74 30 71 35.5 C68.6 38.5 63 36.2 61.5 29.8"
        fill="#F3DFC1"
        stroke="#46372A"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M31 38 C30.5 22 37.5 13 48 13 C58.5 13 65.5 22 65 38 Z"
        fill="#FFFDF7"
        stroke="#46372A"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <circle cx="41.5" cy="24.5" r="2.1" fill="#3E3024" />
      <circle cx="54.5" cy="24.5" r="2.1" fill="#3E3024" />
      <circle cx="40.8" cy="23.8" r="0.7" fill="#FFFDF7" />
      <circle cx="53.8" cy="23.8" r="0.7" fill="#FFFDF7" />
      <ellipse cx="36.8" cy="28.2" rx="3" ry="1.6" fill="#F7B3C0" opacity="0.85" />
      <ellipse cx="59.2" cy="28.2" rx="3" ry="1.6" fill="#F7B3C0" opacity="0.85" />
      <path d="M46 26.5 C46 25.3 50 25.3 50 26.5 C50 27.6 48 28.7 48 28.7 C48 28.7 46 27.6 46 26.5 Z" fill="#3E3024" />
      <path d="M44.8 30.2 C46 31.6 47.4 31.1 48 29.8 C48.6 31.1 50 31.6 51.2 30.2" stroke="#46372A" stroke-width="1.6" stroke-linecap="round" />
      <path
        d="M26 42 L70 42 L64.5 64 C63.8 66.2 61.8 67 59.5 67 L36.5 67 C34.2 67 32.2 66.2 31.5 64 Z"
        fill="#E9C796"
        stroke="#46372A"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <ellipse cx="48" cy="42" rx="23" ry="4.6" fill="#F4DCBA" stroke="#46372A" stroke-width="2" />
      <ellipse cx="48" cy="42" rx="17.5" ry="2.2" fill="#CFA670" opacity="0.65" />
      <path d="M30 51 Q48 54 66 51" stroke="#A67946" stroke-width="1.35" stroke-linecap="round" />
      <path d="M32 59 Q48 61.5 64 59" stroke="#A67946" stroke-width="1.35" stroke-linecap="round" />
      <path d="M39 46.5 L40.5 66" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <path d="M48 47 L48 66.5" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <path d="M57 46.5 L55.5 66" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <ellipse cx="34" cy="42.5" rx="5.2" ry="3.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
      <ellipse cx="62" cy="42.5" rx="5.2" ry="3.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
    </svg>
  {:else if species === 'cat'}
    <svg
      class="pet-svg pet-empty-svg"
      viewBox="0 0 96 74"
      width="88"
      height="68"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <ellipse cx="48" cy="67" rx="31" ry="4.5" fill="var(--text-primary, #354a66)" opacity="0.1" />
      <path
        d="M69 57 C78 56 82 49 79 44 C77 41 73.2 43 74.2 46 C75 48.5 72.5 51.5 67.5 52.5"
        fill="#FFFFFF"
        stroke="#5A7DA6"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M32 23 L29 11.5 L40 17.5 C44.5 15.8 51.5 15.8 56 17.5 L67 11.5 L64 23 C67.5 27 68 33.5 64.5 39 L31.5 39 C28 33.5 28.5 27 32 23 Z"
        fill="#FFFFFF"
        stroke="#5A7DA6"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <path d="M33 20.5 L31.8 15 L37.2 18 Z" fill="#FFD3DF" />
      <path d="M63 20.5 L64.2 15 L58.8 18 Z" fill="#FFD3DF" />
      <circle cx="41.5" cy="26.5" r="2.05" fill="#3A5372" />
      <circle cx="54.5" cy="26.5" r="2.05" fill="#3A5372" />
      <circle cx="40.8" cy="25.8" r="0.7" fill="#FFFFFF" />
      <circle cx="53.8" cy="25.8" r="0.7" fill="#FFFFFF" />
      <ellipse cx="36.2" cy="29.8" rx="3" ry="1.6" fill="#FFB8C9" opacity="0.85" />
      <ellipse cx="59.8" cy="29.8" rx="3" ry="1.6" fill="#FFB8C9" opacity="0.85" />
      <path d="M46.6 28.2 L49.4 28.2 L48 29.8 Z" fill="#F291AA" />
      <path d="M45.2 31.3 C46.4 32.4 47.4 31.9 48 30.8 C48.6 31.9 49.6 32.4 50.8 31.3" stroke="#5A7DA6" stroke-width="1.5" stroke-linecap="round" />
      <path d="M25.5 27 L31.5 28 M25.5 30.5 L31.5 30.2" stroke="#7E9EC4" stroke-width="1.2" stroke-linecap="round" />
      <path d="M70.5 27 L64.5 28 M70.5 30.5 L64.5 30.2" stroke="#7E9EC4" stroke-width="1.2" stroke-linecap="round" />
      <path
        d="M26 42 L70 42 L64.5 64 C63.8 66.2 61.8 67 59.5 67 L36.5 67 C34.2 67 32.2 66.2 31.5 64 Z"
        fill="#DCEBFF"
        stroke="#5A7DA6"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <ellipse cx="48" cy="42" rx="23" ry="4.6" fill="#EFF7FF" stroke="#5A7DA6" stroke-width="2" />
      <ellipse cx="48" cy="42" rx="17.5" ry="2.2" fill="#BDD7F5" opacity="0.75" />
      <path d="M30 51 Q48 54 66 51" stroke="#8EB1D9" stroke-width="1.35" stroke-linecap="round" />
      <path d="M32 59 Q48 61.5 64 59" stroke="#8EB1D9" stroke-width="1.35" stroke-linecap="round" />
      <path d="M40 46.5 L41 66 M48 47 L48 66.5 M56 46.5 L55 66" stroke="#8EB1D9" stroke-width="1.2" opacity="0.7" />
      <ellipse cx="34.5" cy="42.5" rx="4.9" ry="3.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" />
      <ellipse cx="61.5" cy="42.5" rx="4.9" ry="3.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" />
    </svg>
  {:else}
    <svg
      class="pet-svg pet-empty-svg"
      viewBox="0 0 38 30"
      width="84"
      height="66"
      shape-rendering="crispEdges"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <rect x="8" y="27" width="22" height="2" fill="var(--text-primary, #344640)" opacity="0.14" />
      <rect x="18" y="2" width="2" height="3" fill="#3FA877" />
      <rect x="20" y="2" width="3" height="2" fill="#63D29E" />
      <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
      <rect x="14" y="5" width="10" height="2" fill="#344640" />
      <rect x="12" y="7" width="2" height="2" fill="#344640" />
      <rect x="24" y="7" width="2" height="2" fill="#344640" />
      <rect x="11" y="9" width="2" height="7" fill="#344640" />
      <rect x="25" y="9" width="2" height="7" fill="#344640" />
      <rect x="14" y="7" width="10" height="9" fill="#FFFDF7" />
      <rect x="13" y="9" width="12" height="7" fill="#FFFDF7" />
      <rect x="15" y="10" width="2" height="2" fill="#24342F" />
      <rect x="21" y="10" width="2" height="2" fill="#24342F" />
      <rect x="13" y="12" width="2" height="1" fill="#FF84AA" />
      <rect x="23" y="12" width="2" height="1" fill="#FF84AA" />
      <rect x="18" y="12" width="2" height="1" fill="#344640" />
      <rect x="9" y="16" width="20" height="2" fill="#344640" />
      <rect x="10" y="18" width="18" height="8" fill="#E8C287" />
      <rect x="11" y="17" width="16" height="1" fill="#C9995A" />
      <rect x="9" y="18" width="2" height="8" fill="#344640" />
      <rect x="27" y="18" width="2" height="8" fill="#344640" />
      <rect x="11" y="26" width="16" height="2" fill="#344640" />
      <rect x="13" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="18" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="23" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="15" y="23" width="3" height="1" fill="#B5844A" />
      <rect x="20" y="23" width="3" height="1" fill="#B5844A" />
      <rect x="11" y="15" width="3" height="3" fill="#FFFDF7" />
      <rect x="11" y="15" width="3" height="1" fill="#344640" />
      <rect x="24" y="15" width="3" height="3" fill="#FFFDF7" />
      <rect x="24" y="15" width="3" height="1" fill="#344640" />
    </svg>
  {/if}
{:else if species === 'puppy'}
  <!-- Creamy Puppy: 10 distinct poses (stand, walk, sit, sleep, happy, worried, dangle, climb, fall, petted) -->
  <svg
    class={`pet-svg ${animClassSuffix}`}
    class:is-walking={isWalking}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    class:is-typing={isTyping}
    class:is-dangling={isDangling}
    class:is-climbing={isClimbing}
    class:is-falling={isFalling}
    class:is-petted={isPetted}
    class:is-eating={isEating}
    class:is-pouting={isPouting}
    class:is-rolling={isRolling}
    class:is-waving={isWaving}
    class:is-breathing={isBreathing}
    class:is-blinking={isBlinking}
    style={`--pet-walk-cycles:${walkCycles}`}
    viewBox="0 0 60 52"
    width={renderWidth}
    height={renderHeight}
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    {#if !hideShadow}
      <ellipse
        class="pet-shadow"
        style="transform-origin: 30px 48.5px;"
        cx="30"
        cy="48.5"
        rx={pose === 'sleep' ? 21 : pose === 'happy' ? 12 : pose === 'petted' ? 18 : 16}
        ry="2.6"
        fill="var(--text-primary, #46372a)"
        opacity={pose === 'happy' ? 0.08 : 0.13}
      />
    {/if}

    {#if pose === 'sleep'}
      <g class="pet-body-group" style="transform-origin: 30px 46px;">
        <path
          d="M11 39 C7 37 6.5 32.5 9.5 31 C11.5 30 13 32 12.2 34.2"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linecap="round"
        />
        <path
          d="M12 43 C11 33 18 28 28 29 C34 29.5 39 33 41 38 L47 41 C49 42 49 46 45 46.5 L16 46.5 C12.5 46.5 11.5 45 12 43 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <ellipse cx="23" cy="35.5" rx="6.5" ry="4" fill="#F3DFC1" opacity="0.85" />
        <path d="M33 34 C35.5 36 37 38.5 37 41" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <ellipse cx="42" cy="36" rx="10.5" ry="8.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path
          d="M35 31 C30.5 33 29.5 39 32.5 41.5 C34.8 43 37.5 40.5 37.5 36.5"
          fill="#F3DFC1"
          stroke="#46372A"
          stroke-width="1.9"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
        <path d="M38.8 36.2 C40 37.8 42.2 37.8 43.4 36.2" stroke="#3E3024" stroke-width="1.65" stroke-linecap="round" />
        <path d="M46 36.2 C47.2 37.8 49.4 37.8 50.4 36.2" stroke="#3E3024" stroke-width="1.65" stroke-linecap="round" />
        <ellipse cx="38.5" cy="39.2" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.82" />
        <ellipse cx="49.5" cy="39.2" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.82" />
        <circle cx="45.2" cy="38.4" r="1.4" fill="#3E3024" />
        <ellipse cx="45" cy="45.5" rx="4.5" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="52.5" cy="45.5" rx="3.8" ry="2.2" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
      </g>
    {:else if pose === 'dangle'}
      <!-- Lifted by scruff, kicking dangling paws, wide cute surprised eyes -->
      <g class="pet-body-group" style="transform-origin: 30px 10px;">
        <!-- Subtle scruff pinch mark at top -->
        <path d="M26.5 7.5 Q30 4 33.5 7.5" stroke="#46372A" stroke-width="1.8" stroke-linecap="round" />
        <!-- Wiggling tail -->
        <g class="pet-tail" style="transform-origin: 20px 36px;">
          <path d="M21 36 C15 37.5 13 33 16 30.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" stroke-linecap="round" />
        </g>
        <!-- Elongated dangling torso -->
        <rect x="21.5" y="23" width="17" height="19.5" rx="8.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path d="M23.5 25.5 Q30 28.5 36.5 25.5" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <!-- Dangling kicking hind paws -->
        <g class="pet-dangle-paw-a" style="transform-origin: 25.5px 41px;">
          <ellipse cx="25" cy="45.5" rx="3.3" ry="4.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 34.5px 41px;">
          <ellipse cx="35" cy="45.5" rx="3.3" ry="4.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Dangling front paws -->
        <g class="pet-dangle-paw-b" style="transform-origin: 21px 30px;">
          <ellipse cx="18.5" cy="33.5" rx="3" ry="4.1" transform="rotate(24 18.5 33.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-a" style="transform-origin: 39px 30px;">
          <ellipse cx="41.5" cy="33.5" rx="3" ry="4.1" transform="rotate(-24 41.5 33.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Head with wide cute eyes -->
        <g class="pet-head">
          <path d="M20 12.5 C13.5 14.5 12 21 15 24.8 C17.2 26.8 20.5 24.5 21.4 19.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <path d="M40 12.5 C46.5 14.5 48 21 45 24.8 C42.8 26.8 39.5 24.5 38.6 19.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <ellipse cx="30" cy="16" rx="11.2" ry="9.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <!-- Wide surprised sparkly eyes -->
          <circle cx="25.5" cy="15.5" r="2.4" fill="#3E3024" />
          <circle cx="34.5" cy="15.5" r="2.4" fill="#3E3024" />
          <circle cx="24.7" cy="14.7" r="0.9" fill="#FFFDF7" />
          <circle cx="33.7" cy="14.7" r="0.9" fill="#FFFDF7" />
          <circle cx="26.2" cy="16.4" r="0.45" fill="#FFFDF7" />
          <circle cx="35.2" cy="16.4" r="0.45" fill="#FFFDF7" />
          <ellipse cx="22" cy="18.8" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.85" />
          <ellipse cx="38" cy="18.8" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.85" />
          <path d="M28.5 17.6 C28.5 16.7 31.5 16.7 31.5 17.6 C31.5 18.5 30 19.2 30 19.2 C30 19.2 28.5 18.5 28.5 17.6 Z" fill="#3E3024" />
          <!-- Tiny surprised 'o' mouth -->
          <circle cx="30" cy="21.4" r="1.45" fill="#F79EB0" stroke="#46372A" stroke-width="1.3" />
        </g>
      </g>
    {:else if pose === 'climb'}
      <!-- Shimeji wall-climbing puppy clinging to right side edge -->
      <g class="pet-body-group" style="transform-origin: 42px 26px;">
        <!-- Tail curled out to the left -->
        <g class="pet-tail" style="transform-origin: 27px 38px;">
          <path d="M27 38 C20 39 17 34 20 30.5 C22 28.5 24.5 31 23.5 33.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        </g>
        <!-- Lower climbing hind paw -->
        <g class="pet-climb-paw-b" style="transform-origin: 43px 39px;">
          <ellipse cx="47.5" cy="40.5" rx="4.4" ry="2.9" transform="rotate(-14 47.5 40.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Vertical clinging torso -->
        <rect x="26" y="21" width="18" height="22" rx="8.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <ellipse cx="31.5" cy="31" rx="3.4" ry="5.5" fill="#F3DFC1" opacity="0.78" />
        <path d="M28.5 24 Q36 27 42.5 24" stroke="var(--accent, #ee8a9b)" stroke-width="2.3" stroke-linecap="round" />
        <!-- Upper gripping front paw reaching up along the wall -->
        <g class="pet-climb-paw-a" style="transform-origin: 43px 23px;">
          <ellipse cx="48.5" cy="18.5" rx="4.6" ry="3" transform="rotate(-34 48.5 18.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        </g>
        <g class="pet-climb-paw-b" style="transform-origin: 43px 29px;">
          <ellipse cx="48.5" cy="29" rx="4.3" ry="2.8" transform="rotate(-8 48.5 29)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        </g>
        <!-- Head peeking up & sideways -->
        <g class="pet-head">
          <path d="M27 12 C21.5 14 20.5 20.5 23.5 24 C25.5 26 28.5 24 29 19.2" fill="#F3DFC1" stroke="#46372A" stroke-width="1.95" stroke-linecap="round" />
          <ellipse cx="35.5" cy="15.5" rx="10.2" ry="9.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M42.5 11 C47 12.5 48.5 18 46.2 21.2 C44.5 23 42 21.5 41.5 17.5" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" stroke-linecap="round" />
          <circle cx="32.8" cy="14.5" r="1.9" fill="#3E3024" />
          <circle cx="40.2" cy="14.5" r="1.9" fill="#3E3024" />
          <circle cx="32.2" cy="13.8" r="0.65" fill="#FFFDF7" />
          <circle cx="39.6" cy="13.8" r="0.65" fill="#FFFDF7" />
          <ellipse cx="30" cy="17.8" rx="2.1" ry="1.1" fill="#F7B3C0" opacity="0.82" />
          <ellipse cx="42.5" cy="17.8" rx="2.1" ry="1.1" fill="#F7B3C0" opacity="0.82" />
          <path d="M35.5 16.5 C35.5 15.6 38.3 15.6 38.3 16.5 C38.3 17.4 36.9 18.1 36.9 18.1 C36.9 18.1 35.5 17.4 35.5 16.5 Z" fill="#3E3024" />
          <path d="M34.6 19.4 Q36.9 21 39.2 19.4" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'fall'}
      <!-- Airborne cute falling puppy with flailing paws & fluttering ears -->
      <g class="pet-body-group" style="transform-origin: 30px 26px;">
        <!-- Wind speed lines -->
        <path d="M11 8 L11 14 M49 7 L49 13" stroke="var(--text-muted, #868a94)" stroke-width="1.4" stroke-linecap="round" opacity="0.55" />
        <g class="pet-tail" style="transform-origin: 17px 31px;">
          <path d="M17 31 C10 27 9 20 13 18" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        </g>
        <!-- Flailing hind paws -->
        <g class="pet-flail-a" style="transform-origin: 21px 38px;">
          <ellipse cx="17.5" cy="41.5" rx="3.4" ry="4.5" transform="rotate(34 17.5 41.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-flail-b" style="transform-origin: 39px 38px;">
          <ellipse cx="42.5" cy="41.5" rx="3.4" ry="4.5" transform="rotate(-34 42.5 41.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Airborne plump body -->
        <ellipse cx="30" cy="33" rx="11.2" ry="8.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path d="M23 26.5 Q30 29.5 37 26.5" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <!-- Outstretched flailing front paws -->
        <g class="pet-flail-b" style="transform-origin: 20px 29px;">
          <ellipse cx="15.5" cy="27" rx="3.2" ry="4.4" transform="rotate(-55 15.5 27)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-flail-a" style="transform-origin: 40px 29px;">
          <ellipse cx="44.5" cy="27" rx="3.2" ry="4.4" transform="rotate(55 44.5 27)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Head with flying ears & surprised eyes -->
        <g class="pet-head">
          <g class="pet-ear-l" style="transform-origin: 20px 13px;">
            <path d="M20 13 C12 10 9.5 14 11.8 18.8 C14 21 18.5 20 20.5 16.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 40px 13px;">
            <path d="M40 13 C48 10 50.5 14 48.2 18.8 C46 21 41.5 20 39.5 16.5" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <ellipse cx="30" cy="17.5" rx="11.2" ry="9.6" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <circle cx="25.5" cy="17" r="2.2" fill="#3E3024" />
          <circle cx="34.5" cy="17" r="2.2" fill="#3E3024" />
          <circle cx="24.8" cy="16.2" r="0.85" fill="#FFFDF7" />
          <circle cx="33.8" cy="16.2" r="0.85" fill="#FFFDF7" />
          <path d="M28.6 19 C28.6 18.1 31.4 18.1 31.4 19 C31.4 19.9 30 20.6 30 20.6 C30 20.6 28.6 19.9 28.6 19 Z" fill="#3E3024" />
          <ellipse cx="30" cy="22.8" rx="1.9" ry="2.2" fill="#F79EB0" stroke="#46372A" stroke-width="1.35" />
        </g>
      </g>
    {:else if pose === 'petted'}
      <!-- Blissful stroked puppy: squished happy posture, curved eyes, deeper rosy blush -->
      <g class="pet-body-group" style="transform-origin: 31px 46px;">
        <g class="pet-tail" style="transform-origin: 18px 40px;">
          <path
            d="M18 41 C10.5 39.5 7.8 33.5 10.5 29.5 C12.4 27.4 15.2 29.2 14.4 32 C13.6 34.8 15.8 37.4 19.5 38.4"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <path
          d="M17.5 44.5 C16.5 35.5 22 29 31.5 29 C40.5 29 44.5 35.5 43.5 44.5 C43.2 46.4 41.2 47 38.5 47 L22 47 C19.3 47 17.8 46.2 17.5 44.5 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M24.5 31 Q31.5 33.8 38.5 31" stroke="var(--accent, #ee8a9b)" stroke-width="2.6" stroke-linecap="round" />
        <ellipse cx="27.5" cy="45.8" rx="4" ry="2.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="36" cy="45.8" rx="4" ry="2.5" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <g class="pet-head" style="transform-origin: 31.5px 28px;">
          <g class="pet-ear-l" style="transform-origin: 21px 18px;">
            <path d="M21 17.5 C14 19.5 11.8 25.5 14.5 29.8 C16.6 31.8 21.2 30 22.4 24.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 42px 18px;">
            <path d="M42 17.5 C49 19.5 51.2 25.5 48.5 29.8 C46.4 31.8 41.8 30 40.6 24.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <!-- Gently squished happy head -->
          <ellipse cx="31.5" cy="20.2" rx="12.5" ry="9.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <!-- Blissful happy curved eyes -->
          <path d="M24.6 19.5 C25.8 17.4 28.2 17.4 29.4 19.5" stroke="#3E3024" stroke-width="1.85" stroke-linecap="round" />
          <path d="M33.6 19.5 C34.8 17.4 37.2 17.4 38.4 19.5" stroke="#3E3024" stroke-width="1.85" stroke-linecap="round" />
          <!-- Deeper rosy blush -->
          <ellipse cx="22.8" cy="22.5" rx="3.1" ry="1.7" fill="#FF8AA6" opacity="0.95" />
          <ellipse cx="40.2" cy="22.5" rx="3.1" ry="1.7" fill="#FF8AA6" opacity="0.95" />
          <path d="M29.8 21.4 C29.8 20.5 33.2 20.5 33.2 21.4 C33.2 22.3 31.5 23.1 31.5 23.1 C31.5 23.1 29.8 22.3 29.8 21.4 Z" fill="#3E3024" />
          <path d="M28.2 24.2 C29.5 25.8 30.8 25.2 31.5 23.9 C32.2 25.2 33.5 25.8 34.8 24.2" stroke="#46372A" stroke-width="1.65" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'sit'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 30px;' : 'transform-origin: 31px 46px;'}>
        <g class="pet-tail" style="transform-origin: 18px 39px;">
          <path
            d="M18 40 C11 39 8 33 10.5 29 C12.2 26.8 15.2 28.5 14.5 31.4 C13.8 34 15.8 36.5 19.5 37.4"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </g>
        <path
          d="M18 44 C17 34 22 27.5 31 27.5 C39.5 27.5 43.5 34.5 42.5 44 C42.2 46.2 40.5 47 38 47 L22 47 C19.5 47 18.2 46 18 44 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M21 43 C20 38 22.5 35.5 25.5 36.5" stroke="#46372A" stroke-width="1.6" stroke-linecap="round" opacity="0.65" />
        <path d="M24.5 29.5 Q31.5 32.5 38.5 29.5" stroke="var(--accent, #ee8a9b)" stroke-width="2.6" stroke-linecap="round" />
        <circle cx="31.5" cy="32.2" r="1.8" fill="var(--accent, #ee8a9b)" stroke="#46372A" stroke-width="1.1" />
        {#if isTyping}
          <!-- BongoCat alternating tapping paws -->
          <g class="pet-type-paw-l" style="transform-origin: 25px 41px;">
            <ellipse cx="24" cy="43.5" rx="4.2" ry="3" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
          <g class="pet-type-paw-r" style="transform-origin: 38px 41px;">
            <ellipse cx="39" cy="43.5" rx="4.2" ry="3" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
        {:else if isWaving}
          <ellipse cx="27.5" cy="45.8" rx="3.9" ry="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          <g class="pet-wave-paw" style="transform-origin: 41px 36px;">
            <ellipse cx="45.5" cy="30.5" rx="3.4" ry="4.4" transform="rotate(34 45.5 30.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
            <circle cx="46.2" cy="29.5" r="1.05" fill="#F7B3C0" />
          </g>
        {:else}
          <ellipse cx="27.5" cy="45.8" rx="3.9" ry="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          <g class="pet-tap-paw" style="transform-origin: 36px 46px;">
            <ellipse cx="36" cy="45.8" rx="3.9" ry="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
        {/if}
        <g class="pet-head" style="transform-origin: 31.5px 27px;">
          <g class="pet-ear-l" style="transform-origin: 21px 16px;">
            <path
              d="M21 15 C14.5 16.5 12 23 14.5 27.8 C16.6 30.2 21.2 28.4 22.4 22.8"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </g>
          <g class="pet-ear-r" style="transform-origin: 42px 16px;">
            <path
              d="M42 15 C48.5 16.5 51 23 48.5 27.8 C46.4 30.2 41.8 28.4 40.6 22.8"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </g>
          <ellipse cx="31.5" cy="18.5" rx="12" ry="10.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          {#if isYawning}
            <path d="M25.5 17.8 C26.6 16.5 28.2 16.5 29.2 17.8" stroke="#3E3024" stroke-width="1.7" stroke-linecap="round" />
            <path d="M33.8 17.8 C34.8 16.5 36.4 16.5 37.5 17.8" stroke="#3E3024" stroke-width="1.7" stroke-linecap="round" />
            <ellipse cx="31.5" cy="23.4" rx="2.6" ry="3.1" fill="#F48AA0" stroke="#3E3024" stroke-width="1.5" />
          {:else}
            <g class="pet-blink-wrap" style="transform-origin: 31.5px 18px;">
              <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
                <circle cx="27" cy="18" r="1.95" fill="#3E3024" />
                <circle cx="36" cy="18" r="1.95" fill="#3E3024" />
                <circle cx="26.4" cy="17.3" r="0.65" fill="#FFFDF7" />
                <circle cx="35.4" cy="17.3" r="0.65" fill="#FFFDF7" />
              </g>
            </g>
            <path d="M28.8 23.2 C29.8 24.4 30.9 24 31.5 22.8 C32.1 24 33.2 24.4 34.2 23.2" stroke="#46372A" stroke-width="1.55" stroke-linecap="round" />
          {/if}
          <ellipse cx="23.2" cy="21.4" rx={isPouting ? 3.2 : 2.5} ry={isPouting ? 1.85 : 1.35} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.82} />
          <ellipse cx="39.8" cy="21.4" rx={isPouting ? 3.2 : 2.5} ry={isPouting ? 1.85 : 1.35} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.82} />
          <path d="M29.8 20.1 C29.8 19.1 33.2 19.1 33.2 20.1 C33.2 21.1 31.5 22 31.5 22 C31.5 22 29.8 21.1 29.8 20.1 Z" fill="#3E3024" />
        </g>
      </g>
    {:else if pose === 'happy'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 28px;' : 'transform-origin: 30px 44px;'}>
        <g class="pet-tail" style="transform-origin: 16px 32px;">
          <path
            d="M16 33 C9 30 7 23 10.5 19.5 C12.8 17.5 15.5 20 14.2 22.8 C13 25.5 15 28.5 18 30"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <ellipse cx="22" cy="40.5" rx="3.4" ry="4.5" transform="rotate(18 22 40.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="36.5" cy="40.5" rx="3.4" ry="4.5" transform="rotate(-18 36.5 40.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="30" cy="32.5" rx="11.5" ry="9.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path d="M22.5 26 Q30 29 37.5 26" stroke="var(--accent, #ee8a9b)" stroke-width="2.5" stroke-linecap="round" />
        <ellipse cx="20.5" cy="27.5" rx="3.3" ry="4.3" transform="rotate(-38 20.5 27.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <g class="pet-wave-paw pet-tap-paw" style="transform-origin: 38px 30px;">
          <ellipse cx="40.5" cy="27.5" rx="3.3" ry="4.3" transform="rotate(38 40.5 27.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        </g>
        <g class="pet-head" style="transform-origin: 30px 24px;">
          <g class="pet-ear-l" style="transform-origin: 20px 12px;">
            <path d="M20 12.5 C12.5 11.5 9.5 17 12 21.5 C14.2 23.6 19 22 20.8 17.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 40px 12px;">
            <path d="M40 12.5 C47.5 11.5 50.5 17 48 21.5 C45.8 23.6 41 22 39.2 17.8" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          </g>
          <ellipse cx="30" cy="15.5" rx="11.5" ry="10" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M23.8 15.2 C24.8 13.4 26.8 13.4 27.8 15.2" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <path d="M32.2 15.2 C33.2 13.4 35.2 13.4 36.2 15.2" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22" cy="18.2" rx={isPouting ? 3.2 : 2.6} ry={isPouting ? 1.85 : 1.4} fill={isPouting ? '#FF8AA6' : '#F79EB0'} opacity={isPouting ? 0.96 : 0.9} />
          <ellipse cx="38" cy="18.2" rx={isPouting ? 3.2 : 2.6} ry={isPouting ? 1.85 : 1.4} fill={isPouting ? '#FF8AA6' : '#F79EB0'} opacity={isPouting ? 0.96 : 0.9} />
          <path d="M28.4 17.2 C28.4 16.2 31.6 16.2 31.6 17.2 C31.6 18.2 30 19 30 19 C30 19 28.4 18.2 28.4 17.2 Z" fill="#3E3024" />
          <path d="M27.2 20 Q30 24.4 32.8 20 Z" fill="#F79EB0" stroke="#46372A" stroke-width="1.45" stroke-linejoin="round" />
        </g>
      </g>
    {:else if pose === 'worried'}
      <g class="pet-body-group" style="transform-origin: 30px 46px;">
        <path d="M17 41 C12.5 41.5 11 38 13.2 36" fill="#FFFDF7" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
        <path
          d="M19 45 C18.5 34.5 23 28.5 30.5 28.5 C38 28.5 42 34.5 41.5 45 C41.2 46.6 39.5 47 37 47 L23.5 47 C21 47 19.3 46.5 19 45 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
        />
        <path d="M24 30.5 Q30.5 33 37 30.5" stroke="var(--danger, #e5484d)" stroke-width="2.4" stroke-linecap="round" />
        <ellipse cx="25" cy="36.5" rx="3.4" ry="2.7" transform="rotate(-18 25 36.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.8" />
        <ellipse cx="36" cy="36.5" rx="3.4" ry="2.7" transform="rotate(18 36 36.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.8" />
        <ellipse cx="25" cy="46.2" rx="3.6" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="36" cy="46.2" rx="3.6" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <g class="pet-head">
          <path d="M20.5 17 C14.5 19 12.5 25.5 15 29.8 C17 31.8 21 29.5 22 24" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <path d="M40.5 17 C46.5 19 48.5 25.5 46 29.8 C44 31.8 40 29.5 39 24" fill="#F3DFC1" stroke="#46372A" stroke-width="2" stroke-linecap="round" />
          <ellipse cx="30.5" cy="19.5" rx="11.5" ry="10.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M24 15 L28 16.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
          <path d="M37 15 L33 16.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
          <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
            <circle cx="26.3" cy="19" r="2.05" fill="#3E3024" />
            <circle cx="34.7" cy="19" r="2.05" fill="#3E3024" />
            <circle cx="25.7" cy="18.3" r="0.7" fill="#FFFDF7" />
            <circle cx="34.1" cy="18.3" r="0.7" fill="#FFFDF7" />
          </g>
          <path d="M29 21.1 C29 20.2 32 20.2 32 21.1 C32 22 30.5 22.8 30.5 22.8 C30.5 22.8 29 22 29 21.1 Z" fill="#3E3024" />
          <path d="M27.4 24.8 Q29 23.4 30.5 24.8 Q32 26 33.6 24.6" stroke="#46372A" stroke-width="1.55" stroke-linecap="round" />
          <path
            d="M44.5 11.2 C44.5 11.2 47.4 14.8 47.4 16.6 C47.4 18.2 46.1 19.3 44.5 19.3 C42.9 19.3 41.6 18.2 41.6 16.6 C41.6 14.8 44.5 11.2 44.5 11.2 Z"
            fill="#6CC4FF"
            stroke="#3B7BB5"
            stroke-width="1.2"
          />
        </g>
      </g>
    {:else}
      <!-- Stand & Walk poses -->
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 30px;' : 'transform-origin: 30px 46px;'}>
        <g class="pet-leg-b" style="transform-origin: 21px 36px;">
          <rect x="18" y="36" width="5.2" height="10.5" rx="2.6" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-leg-b" style="transform-origin: 36px 36px;">
          <rect x="33.5" y="36" width="5.2" height="10.5" rx="2.6" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-tail" style="transform-origin: 15px 30px;">
          <path
            d="M15.5 31 C9 29.5 6.8 23.5 9.5 20 C11.4 17.8 14.4 19.8 13.6 22.6 C12.8 25.2 14.8 27.8 18 28.8"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <rect x="14.5" y="25.5" width="26.5" height="14.5" rx="7.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <ellipse cx="22.5" cy="30.5" rx="4.5" ry="2.8" fill="#F3DFC1" opacity="0.75" />
        <path d="M32 26.5 Q37.5 30 39.8 35" stroke="var(--accent, #ee8a9b)" stroke-width="2.5" stroke-linecap="round" />
        <g class="pet-leg-a" style="transform-origin: 17px 36px;">
          <rect x="14.5" y="36" width="5.4" height="11" rx="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        </g>
        {#if isPatting}
          <g class="pet-pat-paw" style="transform-origin: 40px 33px;">
            <path
              d="M39 33 C45 31 51.5 29.5 55 31.5 C57.2 32.8 56.5 36 53.5 36.2 C49.5 36.4 44.5 36.5 39.5 36.8"
              fill="#FFFDF7"
              stroke="#46372A"
              stroke-width="1.9"
              stroke-linecap="round"
            />
            <circle cx="53.5" cy="33.8" r="1.2" fill="#F7B3C0" />
          </g>
        {:else if isWaving}
          <g class="pet-wave-paw" style="transform-origin: 40px 34px;">
            <path
              d="M39.5 34.5 C44.5 31 49.5 26 52.8 27.6 C55.2 28.8 54.4 32.4 51.4 33.4 C47.8 34.6 43.8 36 39.8 37.2"
              fill="#FFFDF7"
              stroke="#46372A"
              stroke-width="1.9"
              stroke-linecap="round"
            />
            <circle cx="51.6" cy="29.8" r="1.2" fill="#F7B3C0" />
          </g>
        {:else}
          <g class="pet-leg-a pet-tap-paw" style="transform-origin: 39px 36px;">
            <rect x="36.2" y="36" width="5.4" height="11" rx="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
        {/if}
        <g class="pet-head" style="transform-origin: 40px 26px;">
          <g class="pet-ear-l" style="transform-origin: 31px 14px;">
            <path
              d="M31 14 C25.5 16 24 22.5 26.8 26.2 C29 28.2 32.6 26.2 33.2 21.2"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </g>
          <ellipse cx="40.5" cy="18" rx="11.2" ry="9.8" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <g class="pet-ear-r" style="transform-origin: 48px 14px;">
            <path
              d="M48 14 C53 16 54.5 22 52 25.5 C50.2 27.5 47.4 25.5 47 20.8"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="1.9"
              stroke-linecap="round"
            />
          </g>
          <g class="pet-blink-wrap" style="transform-origin: 41.2px 17.5px;">
            <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
              <circle cx="37.2" cy="17.5" r="1.9" fill="#3E3024" />
              <circle cx="45.2" cy="17.5" r="1.9" fill="#3E3024" />
              <circle cx="36.6" cy="16.8" r="0.62" fill="#FFFDF7" />
              <circle cx="44.6" cy="16.8" r="0.62" fill="#FFFDF7" />
            </g>
          </g>
          <ellipse cx="34.2" cy="20.7" rx={isPouting ? 2.9 : 2.2} ry={isPouting ? 1.65 : 1.2} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.82} />
          <ellipse cx="48.2" cy="20.7" rx={isPouting ? 2.9 : 2.2} ry={isPouting ? 1.65 : 1.2} fill={isPouting ? '#FF8AA6' : '#F7B3C0'} opacity={isPouting ? 0.95 : 0.82} />
          <path d="M40.3 19.5 C40.3 18.6 43.3 18.6 43.3 19.5 C43.3 20.4 41.8 21.2 41.8 21.2 C41.8 21.2 40.3 20.4 40.3 19.5 Z" fill="#3E3024" />
          <path d="M39.2 22.5 C40.1 23.6 41.2 23.2 41.8 22.2 C42.4 23.2 43.5 23.6 44.4 22.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
        </g>
      </g>
    {/if}
  </svg>
{:else if species === 'cat'}
  <!-- Cloud Cat: 10 distinct poses -->
  <svg
    class={`pet-svg ${animClassSuffix}`}
    class:is-walking={isWalking}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    class:is-typing={isTyping}
    class:is-dangling={isDangling}
    class:is-climbing={isClimbing}
    class:is-falling={isFalling}
    class:is-petted={isPetted}
    class:is-eating={isEating}
    class:is-pouting={isPouting}
    class:is-rolling={isRolling}
    class:is-waving={isWaving}
    class:is-breathing={isBreathing}
    class:is-blinking={isBlinking}
    style={`--pet-walk-cycles:${walkCycles}`}
    viewBox="0 0 60 52"
    width={renderWidth}
    height={renderHeight}
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    {#if !hideShadow}
      <ellipse
        class="pet-shadow"
        style="transform-origin: 30px 48.5px;"
        cx="30"
        cy="48.5"
        rx={pose === 'sleep' ? 21 : pose === 'happy' ? 12 : pose === 'petted' ? 18 : 16}
        ry="2.6"
        fill="var(--text-primary, #354a66)"
        opacity={pose === 'happy' ? 0.08 : 0.13}
      />
    {/if}

    {#if pose === 'sleep'}
      <g class="pet-body-group" style="transform-origin: 30px 46px;">
        <path
          d="M11 43 C11 32 19 27 31 28 C42 29 49 34 49 42.5 C49 45.5 46.5 46.8 43 46.8 L16.5 46.8 C12.8 46.8 11 45.5 11 43 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M16 44 C10 43 8 37.5 12 34.5 C15 32.2 18 35.5 16.2 38" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <path
          d="M32 30.5 L30.5 23 L37.2 27 C40.2 26 44.8 26 47.5 27.4 L53.5 23.5 L52 31.2 C54.5 34.2 54.5 39.5 51.5 42.8 C48 46.2 35.5 46.2 32 42.8 C29 39.5 29.5 33.8 32 30.5 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M32.6 29 L32 25.5 L35.6 27.6 Z" fill="#FFD3DF" />
        <path d="M51 29.5 L51.8 26 L48.4 28 Z" fill="#FFD3DF" />
        <path d="M36.5 36.2 C37.8 37.9 40 37.9 41.2 36.2" stroke="#3A5372" stroke-width="1.65" stroke-linecap="round" />
        <path d="M44.5 36.2 C45.8 37.9 48 37.9 49.2 36.2" stroke="#3A5372" stroke-width="1.65" stroke-linecap="round" />
        <ellipse cx="35.6" cy="39.2" rx="2.3" ry="1.2" fill="#FFB8C9" opacity="0.85" />
        <ellipse cx="49.8" cy="39.2" rx="2.3" ry="1.2" fill="#FFB8C9" opacity="0.85" />
        <path d="M41.8 38.2 L44.2 38.2 L43 39.5 Z" fill="#F291AA" />
      </g>
    {:else if pose === 'dangle'}
      <!-- Lifted kitten dangling playfully with kicking paws -->
      <g class="pet-body-group" style="transform-origin: 30px 9px;">
        <g class="pet-tail" style="transform-origin: 22px 37px;">
          <path d="M22 37 C14 39 11 33 14.5 29.5 C16.5 27.5 18.8 30 17.5 32.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.95" stroke-linecap="round" />
        </g>
        <rect x="22" y="23" width="16" height="19.5" rx="8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="30" cy="34" rx="4.6" ry="5.5" fill="#E8F2FC" opacity="0.82" />
        <path d="M24 25.2 Q30 28 36 25.2" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <g class="pet-dangle-paw-a" style="transform-origin: 25.5px 41px;">
          <ellipse cx="25" cy="45.5" rx="3" ry="4.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 34.5px 41px;">
          <ellipse cx="35" cy="45.5" rx="3" ry="4.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 21.5px 29px;">
          <ellipse cx="19" cy="32.5" rx="2.8" ry="4" transform="rotate(24 19 32.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-dangle-paw-a" style="transform-origin: 38.5px 29px;">
          <ellipse cx="41" cy="32.5" rx="2.8" ry="4" transform="rotate(-24 41 32.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-head">
          <path
            d="M21 12.2 L18.5 5 L25.8 9.2 C28.5 8.2 31.5 8.2 34.2 9.2 L41.5 5 L39 12.2 C41.8 15 41.8 20 39 23.2 C36 26.4 24 26.4 21 23.2 C18.2 20 18.2 15 21 12.2 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M21.6 11 L20.6 7.4 L24.4 9.6 Z" fill="#FFD3DF" />
          <path d="M38.4 11 L39.4 7.4 L35.6 9.6 Z" fill="#FFD3DF" />
          <circle cx="25.5" cy="16.2" r="2.35" fill="#3A5372" />
          <circle cx="34.5" cy="16.2" r="2.35" fill="#3A5372" />
          <circle cx="24.8" cy="15.4" r="0.9" fill="#FFFFFF" />
          <circle cx="33.8" cy="15.4" r="0.9" fill="#FFFFFF" />
          <ellipse cx="22.2" cy="19.2" rx="2.2" ry="1.15" fill="#FFB8C9" opacity="0.88" />
          <ellipse cx="37.8" cy="19.2" rx="2.2" ry="1.15" fill="#FFB8C9" opacity="0.88" />
          <path d="M28.8 18 L31.2 18 L30 19.2 Z" fill="#F291AA" />
          <circle cx="30" cy="21.4" r="1.4" fill="#FFB8C9" stroke="#5A7DA6" stroke-width="1.25" />
        </g>
      </g>
    {:else if pose === 'climb'}
      <!-- Shimeji wall-climbing kitten clinging to right edge -->
      <g class="pet-body-group" style="transform-origin: 42px 26px;">
        <g class="pet-tail" style="transform-origin: 27px 38px;">
          <path d="M27 38 C18.5 40 15.5 33 19.5 29 C22 26.5 24.8 29.5 23 32.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <g class="pet-climb-paw-b" style="transform-origin: 43px 39px;">
          <ellipse cx="47.8" cy="40.5" rx="4.2" ry="2.7" transform="rotate(-14 47.8 40.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <rect x="26.5" y="21" width="17.5" height="22" rx="8.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="32.5" cy="31.5" rx="3.4" ry="5.5" fill="#E8F2FC" opacity="0.85" />
        <path d="M29 24 Q36 26.8 42.5 24" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <g class="pet-climb-paw-a" style="transform-origin: 43px 22px;">
          <ellipse cx="48.5" cy="18" rx="4.4" ry="2.8" transform="rotate(-34 48.5 18)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-climb-paw-b" style="transform-origin: 43px 29px;">
          <ellipse cx="48.5" cy="29" rx="4.1" ry="2.7" transform="rotate(-8 48.5 29)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-head">
          <path
            d="M27.5 12 L25.8 5.4 L32.2 9.4 C34.8 8.5 37.8 8.5 40.2 9.4 L46.2 5.4 L44.5 12 C47 14.8 47 19.2 44.2 22.2 C41.5 25 30.8 25 28 22.2 C25.2 19.2 25.2 14.8 27.5 12 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M28.2 10.8 L27.4 7.6 L30.8 9.6 Z" fill="#FFD3DF" />
          <path d="M43.8 10.8 L44.6 7.6 L41.2 9.6 Z" fill="#FFD3DF" />
          <circle cx="32.5" cy="15.8" r="1.85" fill="#3A5372" />
          <circle cx="39.8" cy="15.8" r="1.85" fill="#3A5372" />
          <circle cx="31.9" cy="15.1" r="0.62" fill="#FFFFFF" />
          <circle cx="39.2" cy="15.1" r="0.62" fill="#FFFFFF" />
          <ellipse cx="29.6" cy="18.6" rx="2" ry="1.1" fill="#FFB8C9" opacity="0.86" />
          <ellipse cx="42.4" cy="18.6" rx="2" ry="1.1" fill="#FFB8C9" opacity="0.86" />
          <path d="M35.2 17.5 L37.4 17.5 L36.3 18.6 Z" fill="#F291AA" />
        </g>
      </g>
    {:else if pose === 'fall'}
      <!-- Airborne falling kitten with flailing paws -->
      <g class="pet-body-group" style="transform-origin: 30px 26px;">
        <path d="M11 8 L11 14 M49 7 L49 13" stroke="var(--text-muted, #868a94)" stroke-width="1.4" stroke-linecap="round" opacity="0.55" />
        <g class="pet-tail" style="transform-origin: 17px 31px;">
          <path d="M17 31 C10 26 9 18 14 16.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <g class="pet-flail-a" style="transform-origin: 21px 38px;">
          <ellipse cx="17.5" cy="41.5" rx="3.1" ry="4.3" transform="rotate(34 17.5 41.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-flail-b" style="transform-origin: 39px 38px;">
          <ellipse cx="42.5" cy="41.5" rx="3.1" ry="4.3" transform="rotate(-34 42.5 41.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <ellipse cx="30" cy="33" rx="10.8" ry="8.6" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <path d="M23.5 26.5 Q30 29.2 36.5 26.5" stroke="var(--accent, #6da7e8)" stroke-width="2.2" stroke-linecap="round" />
        <g class="pet-flail-b" style="transform-origin: 20px 29px;">
          <ellipse cx="15.5" cy="27" rx="3" ry="4.2" transform="rotate(-55 15.5 27)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-flail-a" style="transform-origin: 40px 29px;">
          <ellipse cx="44.5" cy="27" rx="3" ry="4.2" transform="rotate(55 44.5 27)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <g class="pet-head">
          <path
            d="M20.5 13 L17.5 5.6 L25.5 9.8 C28.5 8.8 31.5 8.8 34.5 9.8 L42.5 5.6 L39.5 13 C42.4 16 42.4 21 39.5 24.2 C36.5 27.4 23.5 27.4 20.5 24.2 C17.6 21 17.6 16 20.5 13 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M21 11.8 L19.8 8 L24 10.4 Z" fill="#FFD3DF" />
          <path d="M39 11.8 L40.2 8 L36 10.4 Z" fill="#FFD3DF" />
          <circle cx="25.5" cy="17.2" r="2.2" fill="#3A5372" />
          <circle cx="34.5" cy="17.2" r="2.2" fill="#3A5372" />
          <circle cx="24.8" cy="16.4" r="0.85" fill="#FFFFFF" />
          <circle cx="33.8" cy="16.4" r="0.85" fill="#FFFFFF" />
          <path d="M28.8 19 L31.2 19 L30 20.2 Z" fill="#F291AA" />
          <ellipse cx="30" cy="22.8" rx="1.8" ry="2.1" fill="#FFB8C9" stroke="#5A7DA6" stroke-width="1.3" />
        </g>
      </g>
    {:else if pose === 'petted'}
      <!-- Blissful stroked kitten -->
      <g class="pet-body-group" style="transform-origin: 31px 46px;">
        <g class="pet-tail" style="transform-origin: 18px 42px;">
          <path d="M19 43 C11 43 7.5 36.5 10.5 31 C12.5 27.5 16.2 29.8 14.8 33.2 C13.8 35.8 16 38.8 20 39.6" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <path
          d="M18.5 44.5 C17.5 35 22.8 28.8 31 28.8 C39.2 28.8 44 35 43 44.5 C42.8 46.4 40.5 47 38 47 L23.5 47 C20.8 47 18.8 46.2 18.5 44.5 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <ellipse cx="31" cy="39.5" rx="6.2" ry="5" fill="#E8F2FC" opacity="0.82" />
        <path d="M24.5 30.2 Q31 33 37.5 30.2" stroke="var(--accent, #6da7e8)" stroke-width="2.4" stroke-linecap="round" />
        <circle cx="31" cy="32.6" r="1.85" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.1" />
        <ellipse cx="27.8" cy="45.8" rx="3.5" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="34.6" cy="45.8" rx="3.5" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <g class="pet-head" style="transform-origin: 31px 28px;">
          <path
            d="M20.6 17 L18 9.2 L26.2 13.4 C29.2 12.4 32.8 12.4 35.8 13.4 L44 9.2 L41.4 17 C44.2 19.8 44.4 24.5 41.2 27.8 C37.8 31 24.2 31 20.8 27.8 C17.6 24.5 17.8 19.8 20.6 17 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M21.4 15.6 L20.4 11.8 L24.6 14 Z" fill="#FFD3DF" />
          <path d="M40.6 15.6 L41.6 11.8 L37.4 14 Z" fill="#FFD3DF" />
          <path d="M24.2 20.5 C25.4 18.4 27.8 18.4 29 20.5" stroke="#3A5372" stroke-width="1.85" stroke-linecap="round" />
          <path d="M33 20.5 C34.2 18.4 36.6 18.4 37.8 20.5" stroke="#3A5372" stroke-width="1.85" stroke-linecap="round" />
          <ellipse cx="22.4" cy="23.2" rx="3" ry="1.65" fill="#FF98B4" opacity="0.95" />
          <ellipse cx="39.6" cy="23.2" rx="3" ry="1.65" fill="#FF98B4" opacity="0.95" />
          <path d="M29.8 22.1 L32.2 22.1 L31 23.4 Z" fill="#F291AA" />
          <path d="M28 24.8 C29.2 26 30.3 25.5 31 24.3 C31.7 25.5 32.8 26 34 24.8" stroke="#5A7DA6" stroke-width="1.55" stroke-linecap="round" />
          <path d="M14.8 21.2 L19.6 22 M14.8 24.2 L19.6 23.8" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
          <path d="M47.2 21.2 L42.4 22 M47.2 24.2 L42.4 23.8" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'sit'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 30px;' : 'transform-origin: 31px 46px;'}>
        <g class="pet-tail" style="transform-origin: 18px 42px;">
          <path
            d="M19 43 C11 43 7.5 36.5 10.5 31 C12.5 27.5 16.2 29.8 14.8 33.2 C13.8 35.8 16 38.8 20 39.6"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <path
          d="M19 44 C18 33.5 23 27 31 27 C39 27 43.5 33.5 42.5 44 C42.2 46.2 40 47 37.5 47 L24 47 C21.2 47 19.3 46 19 44 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <ellipse cx="31" cy="39" rx="6" ry="5.5" fill="#E8F2FC" opacity="0.8" />
        <path d="M24.5 28.8 Q31 31.6 37.5 28.8" stroke="var(--accent, #6da7e8)" stroke-width="2.4" stroke-linecap="round" />
        <circle cx="31" cy="31.3" r="1.9" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.1" />
        {#if isTyping}
          <g class="pet-type-paw-l" style="transform-origin: 25px 41px;">
            <ellipse cx="24.5" cy="43.5" rx="3.8" ry="2.8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
          <g class="pet-type-paw-r" style="transform-origin: 37px 41px;">
            <ellipse cx="37.8" cy="43.5" rx="3.8" ry="2.8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
        {:else if isWaving}
          <ellipse cx="27.8" cy="45.8" rx="3.4" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          <g class="pet-wave-paw" style="transform-origin: 40px 36px;">
            <ellipse cx="44.8" cy="30.5" rx="3.1" ry="4.2" transform="rotate(34 44.8 30.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
            <circle cx="45.4" cy="29.4" r="1.05" fill="#FFB8C9" />
          </g>
        {:else}
          <ellipse cx="27.8" cy="45.8" rx="3.4" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          <g class="pet-tap-paw" style="transform-origin: 34.6px 46px;">
            <ellipse cx="34.6" cy="45.8" rx="3.4" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
        {/if}
        <g class="pet-head" style="transform-origin: 31px 27px;">
          <path
            d="M21 15 L18.5 7 L26.5 11.4 C29.5 10.4 32.5 10.4 35.5 11.4 L43.5 7 L41 15 C43.8 18 44 23.2 41 26.8 C37.8 30.2 24.2 30.2 21 26.8 C18 23.2 18.2 18 21 15 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <g class="pet-ear-l" style="transform-origin: 22px 13px;">
            <path d="M21.8 13.6 L20.8 9.6 L25 12 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 40px 13px;">
            <path d="M40.2 13.6 L41.2 9.6 L37 12 Z" fill="#FFD3DF" />
          </g>
          {#if isYawning}
            <path d="M24.8 18.5 C26 17.2 27.6 17.2 28.6 18.5" stroke="#3A5372" stroke-width="1.7" stroke-linecap="round" />
            <path d="M33.4 18.5 C34.4 17.2 36 17.2 37.2 18.5" stroke="#3A5372" stroke-width="1.7" stroke-linecap="round" />
            <ellipse cx="31" cy="23.5" rx="2.4" ry="2.9" fill="#FF9BB5" stroke="#5A7DA6" stroke-width="1.4" />
          {:else}
            <g class="pet-blink-wrap" style="transform-origin: 31px 19px;">
              <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
                <circle cx="26.5" cy="19" r="1.9" fill="#3A5372" />
                <circle cx="35.5" cy="19" r="1.9" fill="#3A5372" />
                <circle cx="25.9" cy="18.3" r="0.65" fill="#FFFFFF" />
                <circle cx="34.9" cy="18.3" r="0.65" fill="#FFFFFF" />
              </g>
            </g>
            <path d="M28.4 23.4 C29.4 24.4 30.4 24 31 22.9 C31.6 24 32.6 24.4 33.6 23.4" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
          {/if}
          <ellipse cx="22.8" cy="22" rx={isPouting ? 3.1 : 2.4} ry={isPouting ? 1.8 : 1.3} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.85} />
          <ellipse cx="39.2" cy="22" rx={isPouting ? 3.1 : 2.4} ry={isPouting ? 1.8 : 1.3} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.85} />
          <path d="M29.8 20.8 L32.2 20.8 L31 22.1 Z" fill="#F291AA" />
          <path d="M15 20 L19.8 20.8 M15 23 L19.8 22.6" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
          <path d="M47 20 L42.2 20.8 M47 23 L42.2 22.6" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'happy'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 28px;' : 'transform-origin: 30px 44px;'}>
        <g class="pet-tail" style="transform-origin: 16px 31px;">
          <path d="M17 32 C9 29 7 21 11.5 17.5 C14.5 15.2 17.2 18.5 15 21.5 C13.5 23.5 15 27 18.5 29" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <ellipse cx="22.5" cy="40" rx="3.1" ry="4.2" transform="rotate(20 22.5 40)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="37.5" cy="40" rx="3.1" ry="4.2" transform="rotate(-20 37.5 40)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="30" cy="32.5" rx="11" ry="9" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="20.5" cy="26.8" rx="3" ry="4" transform="rotate(-38 20.5 26.8)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <g class="pet-wave-paw pet-tap-paw" style="transform-origin: 37px 29px;">
          <ellipse cx="39.5" cy="26.8" rx="3" ry="4" transform="rotate(38 39.5 26.8)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        <path d="M23.5 26 Q30 28.8 36.5 26" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <g class="pet-head" style="transform-origin: 30px 24px;">
          <path
            d="M20.5 12.5 L18 5 L25.5 9.2 C28.5 8.2 31.5 8.2 34.5 9.2 L42 5 L39.5 12.5 C42.4 15.5 42.5 20.5 39.5 23.8 C36.5 27 23.5 27 20.5 23.8 C17.5 20.5 17.6 15.5 20.5 12.5 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <g class="pet-ear-l" style="transform-origin: 21px 11px;">
            <path d="M21.2 11.2 L20.2 7.5 L24.2 9.8 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 39px 11px;">
            <path d="M38.8 11.2 L39.8 7.5 L35.8 9.8 Z" fill="#FFD3DF" />
          </g>
          <path d="M23.8 16.5 C24.8 14.6 26.8 14.6 27.8 16.5" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <path d="M32.2 16.5 C33.2 14.6 35.2 14.6 36.2 16.5" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22.2" cy="19.2" rx={isPouting ? 3.1 : 2.5} ry={isPouting ? 1.85 : 1.4} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.96 : 0.92} />
          <ellipse cx="37.8" cy="19.2" rx={isPouting ? 3.1 : 2.5} ry={isPouting ? 1.85 : 1.4} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.96 : 0.92} />
          <path d="M28.8 18 L31.2 18 L30 19.3 Z" fill="#F291AA" />
          <path d="M27.2 20.6 C28.2 22 29.4 21.5 30 20.2 C30.6 21.5 31.8 22 32.8 20.6" stroke="#5A7DA6" stroke-width="1.5" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'worried'}
      <g class="pet-body-group" style="transform-origin: 30px 46px;">
        <path d="M18 41 C12.5 39 11 33 14.5 31" stroke="#5A7DA6" stroke-width="2.2" stroke-linecap="round" />
        <path
          d="M19.5 45 C19 34.5 23.5 28.5 30.5 28.5 C37.5 28.5 41.5 34.5 41 45 C40.8 46.6 39 47 36.5 47 L24 47 C21.5 47 19.8 46.5 19.5 45 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
        />
        <path d="M24.5 30.2 Q30.5 32.8 36.5 30.2" stroke="var(--danger, #e5484d)" stroke-width="2.3" stroke-linecap="round" />
        <ellipse cx="25.5" cy="36.5" rx="3.1" ry="2.5" transform="rotate(-15 25.5 36.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.8" />
        <ellipse cx="35.5" cy="36.5" rx="3.1" ry="2.5" transform="rotate(15 35.5 36.5)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.8" />
        <ellipse cx="25.5" cy="46.2" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.8" />
        <ellipse cx="35.5" cy="46.2" rx="3.4" ry="2.3" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.8" />
        <g class="pet-head">
          <path
            d="M20 17 L15 10.5 L24.5 13 C28 11.8 33 11.8 36.5 13 L46 10.5 L41 17 C43.5 20 43.2 24.8 40.5 27.8 C37.2 31 23.8 31 20.5 27.8 C17.8 24.8 17.5 20 20 17 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M20.6 15.8 L18.2 12.6 L23.2 14 Z" fill="#FFD3DF" />
          <path d="M40.4 15.8 L42.8 12.6 L37.8 14 Z" fill="#FFD3DF" />
          <path d="M24 16.5 L28 17.8" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
          <path d="M37 16.5 L33 17.8" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
          <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
            <circle cx="26.2" cy="20.4" r="2" fill="#3A5372" />
            <circle cx="34.8" cy="20.4" r="2" fill="#3A5372" />
            <circle cx="25.6" cy="19.7" r="0.68" fill="#FFFFFF" />
            <circle cx="34.2" cy="19.7" r="0.68" fill="#FFFFFF" />
          </g>
          <path d="M29.4 22.1 L31.6 22.1 L30.5 23.2 Z" fill="#F291AA" />
          <circle cx="30.5" cy="25.8" r="1.4" fill="#FFB8C9" stroke="#5A7DA6" stroke-width="1.3" />
          <path
            d="M45 11.5 C45 11.5 47.8 15 47.8 16.8 C47.8 18.3 46.5 19.4 45 19.4 C43.5 19.4 42.2 18.3 42.2 16.8 C42.2 15 45 11.5 45 11.5 Z"
            fill="#6CC4FF"
            stroke="#3B7BB5"
            stroke-width="1.2"
          />
        </g>
      </g>
    {:else}
      <!-- Stand & Walk cloud cat -->
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 30px 30px;' : 'transform-origin: 30px 46px;'}>
        <g class="pet-leg-b" style="transform-origin: 21px 36px;">
          <rect x="18.2" y="36" width="4.8" height="10.5" rx="2.4" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
        </g>
        <g class="pet-leg-b" style="transform-origin: 35px 36px;">
          <rect x="33" y="36" width="4.8" height="10.5" rx="2.4" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
        </g>
        <g class="pet-tail" style="transform-origin: 15px 30px;">
          <path d="M15.5 31 C9 29 7 21.5 10.5 17.5 C12.8 15 16.2 17.5 14.5 20.6 C13 23.2 14.5 27.5 18 28.8" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        </g>
        <rect x="14.5" y="25.5" width="26.5" height="14" rx="7" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="26" cy="35" rx="8" ry="3" fill="#E8F2FC" opacity="0.8" />
        <path d="M32 26.5 Q37.5 30 39.5 35" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <g class="pet-leg-a" style="transform-origin: 17px 36px;">
          <rect x="15" y="36" width="5" height="11" rx="2.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        </g>
        {#if isPatting}
          <g class="pet-pat-paw" style="transform-origin: 39px 33px;">
            <path
              d="M39 33 C45 31 51.5 29.5 55 31.5 C57 32.8 56.2 35.8 53.5 36 C49.5 36.2 44.5 36.5 39.5 36.6"
              fill="#FFFFFF"
              stroke="#5A7DA6"
              stroke-width="1.85"
              stroke-linecap="round"
            />
            <circle cx="53.5" cy="33.8" r="1.2" fill="#FFB8C9" />
          </g>
        {:else if isWaving}
          <g class="pet-wave-paw" style="transform-origin: 39px 34px;">
            <path
              d="M39 34.5 C44 31 49.5 26 52.8 27.6 C55 28.8 54.2 32.2 51.2 33.4 C47.6 34.6 43.5 36 39.5 37"
              fill="#FFFFFF"
              stroke="#5A7DA6"
              stroke-width="1.85"
              stroke-linecap="round"
            />
            <circle cx="51.6" cy="29.8" r="1.2" fill="#FFB8C9" />
          </g>
        {:else}
          <g class="pet-leg-a pet-tap-paw" style="transform-origin: 38px 36px;">
            <rect x="35.8" y="36" width="5" height="11" rx="2.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
        {/if}
        <g class="pet-head" style="transform-origin: 41px 26px;">
          <path
            d="M32 13.5 L30.2 6.5 L37.2 10.6 C39.8 9.8 43.2 9.8 45.8 10.6 L52.5 6.5 L50.5 13.5 C53 16.5 53 21.5 50 24.8 C47 28 35.5 28 32.5 24.8 C29.5 21.5 29.5 16.5 32 13.5 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <g class="pet-ear-l" style="transform-origin: 33px 12px;">
            <path d="M32.8 12.2 L32 8.8 L35.8 11 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-ear-r" style="transform-origin: 49px 12px;">
            <path d="M49.6 12.2 L50.5 8.8 L46.8 11 Z" fill="#FFD3DF" />
          </g>
          <g class="pet-blink-wrap" style="transform-origin: 41.5px 18px;">
            <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
              <circle cx="37.5" cy="18" r="1.85" fill="#3A5372" />
              <circle cx="45.5" cy="18" r="1.85" fill="#3A5372" />
              <circle cx="36.9" cy="17.3" r="0.6" fill="#FFFFFF" />
              <circle cx="44.9" cy="17.3" r="0.6" fill="#FFFFFF" />
            </g>
          </g>
          <ellipse cx="34.4" cy="20.8" rx={isPouting ? 2.8 : 2.1} ry={isPouting ? 1.6 : 1.15} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.85} />
          <ellipse cx="48.5" cy="20.8" rx={isPouting ? 2.8 : 2.1} ry={isPouting ? 1.6 : 1.15} fill={isPouting ? '#FF8AA6' : '#FFB8C9'} opacity={isPouting ? 0.95 : 0.85} />
          <path d="M40.5 19.6 L42.9 19.6 L41.7 20.8 Z" fill="#F291AA" />
          <path d="M39.3 22 C40.2 23 41.2 22.6 41.7 21.7 C42.2 22.6 43.2 23 44.1 22" stroke="#5A7DA6" stroke-width="1.4" stroke-linecap="round" />
          <path d="M51 19 L55.5 19.6 M51 21.8 L55.5 21.5" stroke="#7E9EC4" stroke-width="1.1" stroke-linecap="round" />
        </g>
      </g>
    {/if}
  </svg>
{:else}
  <!-- Pixel Pet: 10 crisp pixel-art poses -->
  <svg
    class={`pet-svg pet-pixel-svg ${animClassSuffix}`}
    class:is-walking={isWalking}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    class:is-typing={isTyping}
    class:is-dangling={isDangling}
    class:is-climbing={isClimbing}
    class:is-falling={isFalling}
    class:is-petted={isPetted}
    class:is-eating={isEating}
    class:is-pouting={isPouting}
    class:is-rolling={isRolling}
    class:is-waving={isWaving}
    class:is-breathing={isBreathing}
    class:is-blinking={isBlinking}
    style={`--pet-walk-cycles:${walkCycles}`}
    viewBox="0 0 28 24"
    width={renderWidth}
    height={renderHeight}
    shape-rendering="crispEdges"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    {#if !hideShadow}
      <rect
        class="pet-shadow"
        style="transform-origin: 14px 23px;"
        x={pose === 'sleep' ? 5 : 7}
        y="22"
        width={pose === 'sleep' ? 18 : 14}
        height="2"
        fill="var(--text-primary, #344640)"
        opacity={pose === 'happy' ? 0.08 : 0.16}
      />
    {/if}

    {#if pose === 'sleep'}
      <g class="pet-body-group" style="transform-origin: 14px 21px;">
        <rect x="13" y="9" width="2" height="2" fill="#3FA877" />
        <rect x="15" y="8" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="9" width="3" height="2" fill="#63D29E" />
        <rect x="7" y="11" width="14" height="2" fill="#344640" />
        <rect x="5" y="13" width="2" height="2" fill="#344640" />
        <rect x="21" y="13" width="2" height="2" fill="#344640" />
        <rect x="4" y="15" width="2" height="5" fill="#344640" />
        <rect x="22" y="15" width="2" height="5" fill="#344640" />
        <rect x="6" y="20" width="16" height="2" fill="#344640" />
        <rect x="7" y="13" width="14" height="7" fill="#FFFDF7" />
        <rect x="6" y="15" width="16" height="5" fill="#FFFDF7" />
        <rect x="7" y="18" width="14" height="2" fill="#DDF5E8" />
        <rect x="9" y="16" width="3" height="1" fill="#24342F" />
        <rect x="16" y="16" width="3" height="1" fill="#24342F" />
        <rect x="7" y="17" width="2" height="1" fill="#FF84AA" />
        <rect x="19" y="17" width="2" height="1" fill="#FF84AA" />
      </g>
    {:else if pose === 'dangle'}
      <!-- Stretched dangling pixel mochi held by sprout -->
      <g class="pet-body-group" style="transform-origin: 14px 4px;">
        <rect x="13" y="1" width="2" height="4" fill="#3FA877" />
        <rect x="15" y="1" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="1" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="5" width="8" height="2" fill="#344640" />
        <rect x="8" y="7" width="2" height="11" fill="#344640" />
        <rect x="18" y="7" width="2" height="11" fill="#344640" />
        <rect x="10" y="18" width="8" height="2" fill="#344640" />
        <rect x="10" y="7" width="8" height="11" fill="#FFFDF7" />
        <rect x="10" y="16" width="8" height="2" fill="#DDF5E8" />
        <!-- Wide pixel O_O eyes -->
        <rect x="10" y="9" width="3" height="3" fill="#24342F" />
        <rect x="15" y="9" width="3" height="3" fill="#24342F" />
        <rect x="10" y="9" width="1" height="1" fill="#FFFDF7" />
        <rect x="15" y="9" width="1" height="1" fill="#FFFDF7" />
        <rect x="13" y="13" width="2" height="2" fill="#FF7EA7" />
        <!-- Dangling pixel arms & kicking feet -->
        <g class="pet-dangle-paw-a" style="transform-origin: 8px 12px;">
          <rect x="6" y="12" width="2" height="3" fill="#FFFDF7" />
          <rect x="5" y="12" width="1" height="3" fill="#344640" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 20px 12px;">
          <rect x="20" y="12" width="2" height="3" fill="#FFFDF7" />
          <rect x="22" y="12" width="1" height="3" fill="#344640" />
        </g>
        <g class="pet-dangle-paw-a" style="transform-origin: 11px 19px;">
          <rect x="10" y="20" width="2" height="3" fill="#FF7EA7" />
        </g>
        <g class="pet-dangle-paw-b" style="transform-origin: 17px 19px;">
          <rect x="16" y="20" width="2" height="3" fill="#FF7EA7" />
        </g>
      </g>
    {:else if pose === 'climb'}
      <!-- Shimeji wall-climbing pixel mochi clinging right -->
      <g class="pet-body-group" style="transform-origin: 18px 12px;">
        <rect x="15" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="12" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="17" y="2" width="3" height="2" fill="#63D29E" />
        <rect x="12" y="5" width="9" height="2" fill="#344640" />
        <rect x="10" y="7" width="2" height="11" fill="#344640" />
        <rect x="21" y="7" width="2" height="11" fill="#344640" />
        <rect x="12" y="18" width="9" height="2" fill="#344640" />
        <rect x="12" y="7" width="9" height="11" fill="#FFFDF7" />
        <rect x="12" y="16" width="9" height="2" fill="#DDF5E8" />
        <!-- Looking right/up -->
        <rect x="15" y="10" width="2" height="2" fill="#24342F" />
        <rect x="19" y="10" width="2" height="2" fill="#24342F" />
        <rect x="13" y="12" width="2" height="1" fill="#FF84AA" />
        <rect x="17" y="13" width="2" height="1" fill="#344640" />
        <!-- Climbing gripping pixel paws -->
        <g class="pet-climb-paw-a" style="transform-origin: 22px 9px;">
          <rect x="22" y="7" width="3" height="3" fill="#FF7EA7" />
          <rect x="24" y="7" width="1" height="3" fill="#344640" />
        </g>
        <g class="pet-climb-paw-b" style="transform-origin: 22px 17px;">
          <rect x="22" y="15" width="3" height="3" fill="#FF7EA7" />
          <rect x="24" y="15" width="1" height="3" fill="#344640" />
        </g>
      </g>
    {:else if pose === 'fall'}
      <!-- Airborne falling pixel mochi -->
      <g class="pet-body-group" style="transform-origin: 14px 12px;">
        <rect x="4" y="3" width="1" height="4" fill="var(--text-muted, #868a94)" opacity="0.6" />
        <rect x="23" y="2" width="1" height="4" fill="var(--text-muted, #868a94)" opacity="0.6" />
        <rect x="13" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="15" y="1" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="1" width="3" height="2" fill="#63D29E" />
        <g class="pet-flail-a" style="transform-origin: 7px 10px;">
          <rect x="4" y="8" width="3" height="2" fill="#FFFDF7" />
          <rect x="4" y="7" width="3" height="1" fill="#344640" />
        </g>
        <g class="pet-flail-b" style="transform-origin: 21px 10px;">
          <rect x="21" y="8" width="3" height="2" fill="#FFFDF7" />
          <rect x="21" y="7" width="3" height="1" fill="#344640" />
        </g>
        <rect x="9" y="5" width="10" height="2" fill="#344640" />
        <rect x="7" y="7" width="2" height="9" fill="#344640" />
        <rect x="19" y="7" width="2" height="9" fill="#344640" />
        <rect x="9" y="16" width="10" height="2" fill="#344640" />
        <rect x="9" y="7" width="10" height="9" fill="#FFFDF7" />
        <rect x="9" y="14" width="10" height="2" fill="#DDF5E8" />
        <rect x="10" y="9" width="2" height="3" fill="#24342F" />
        <rect x="16" y="9" width="2" height="3" fill="#24342F" />
        <rect x="13" y="13" width="2" height="2" fill="#FF7EA7" />
        <g class="pet-flail-b" style="transform-origin: 10px 18px;">
          <rect x="8" y="18" width="3" height="2" fill="#FF7EA7" />
        </g>
        <g class="pet-flail-a" style="transform-origin: 18px 18px;">
          <rect x="17" y="18" width="3" height="2" fill="#FF7EA7" />
        </g>
      </g>
    {:else if pose === 'petted'}
      <!-- Blissful squished pixel mochi being stroked -->
      <g class="pet-body-group" style="transform-origin: 14px 21px;">
        <g class="pet-ear-l" style="transform-origin: 14px 8px;">
          <rect x="13" y="5" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="5" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="6" width="3" height="2" fill="#63D29E" />
        </g>
        <rect x="8" y="8" width="12" height="2" fill="#344640" />
        <rect x="6" y="10" width="2" height="9" fill="#344640" />
        <rect x="20" y="10" width="2" height="9" fill="#344640" />
        <rect x="8" y="19" width="12" height="2" fill="#344640" />
        <rect x="8" y="10" width="12" height="9" fill="#FFFDF7" />
        <rect x="8" y="17" width="12" height="2" fill="#DDF5E8" />
        <!-- Blissful ^ ^ pixel eyes -->
        <rect x="9" y="13" width="1" height="1" fill="#24342F" />
        <rect x="10" y="12" width="1" height="1" fill="#24342F" />
        <rect x="11" y="13" width="1" height="1" fill="#24342F" />
        <rect x="16" y="13" width="1" height="1" fill="#24342F" />
        <rect x="17" y="12" width="1" height="1" fill="#24342F" />
        <rect x="18" y="13" width="1" height="1" fill="#24342F" />
        <!-- Deeper rosy blush -->
        <rect x="7" y="14" width="3" height="2" fill="#FF6B93" />
        <rect x="18" y="14" width="3" height="2" fill="#FF6B93" />
        <rect x="13" y="15" width="2" height="1" fill="#344640" />
        <rect x="9" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="16" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else if pose === 'sit'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 14px 13px;' : 'transform-origin: 14px 21px;'}>
        <g class="pet-ear-l" style="transform-origin: 14px 6px;">
          <rect x="13" y="3" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="4" width="3" height="2" fill="#63D29E" />
        </g>
        <rect x="9" y="6" width="10" height="2" fill="#344640" />
        <rect x="7" y="8" width="2" height="2" fill="#344640" />
        <rect x="19" y="8" width="2" height="2" fill="#344640" />
        <rect x="6" y="10" width="2" height="9" fill="#344640" />
        <rect x="20" y="10" width="2" height="9" fill="#344640" />
        <rect x="8" y="19" width="12" height="2" fill="#344640" />
        <rect x="9" y="8" width="10" height="11" fill="#FFFDF7" />
        <rect x="8" y="10" width="12" height="9" fill="#FFFDF7" />
        <rect x="9" y="17" width="10" height="2" fill="#DDF5E8" />
        {#if isYawning}
          <rect x="10" y="12" width="2" height="1" fill="#24342F" />
          <rect x="16" y="12" width="2" height="1" fill="#24342F" />
          <rect x="13" y="14" width="2" height="2" fill="#FF7EA7" />
        {:else}
          <g class="pet-blink-wrap" style="transform-origin: 14px 13px;">
            <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
              <rect x="10" y="12" width="2" height="2" fill="#24342F" />
              <rect x="16" y="12" width="2" height="2" fill="#24342F" />
            </g>
          </g>
          <rect x="13" y="14" width="2" height="1" fill="#344640" />
        {/if}
        <rect x={isPouting ? 7 : 8} y="14" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="18" y="14" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        {#if isWaving}
          <g class="pet-wave-paw" style="transform-origin: 21px 14px;">
            <rect x="22" y="10" width="2" height="4" fill="#FFFDF7" />
            <rect x="22" y="9" width="2" height="1" fill="#344640" />
            <rect x="24" y="10" width="1" height="3" fill="#344640" />
            <rect x="22" y="10" width="1" height="1" fill="#FF7EA7" />
          </g>
        {/if}
        {#if isTyping}
          <g class="pet-type-paw-l" style="transform-origin: 9px 19px;">
            <rect x="7" y="19" width="4" height="3" fill="#FF7EA7" />
          </g>
          <g class="pet-type-paw-r" style="transform-origin: 19px 19px;">
            <rect x="17" y="19" width="4" height="3" fill="#FF7EA7" />
          </g>
        {:else}
          <rect x="9" y="20" width="3" height="2" fill="#FF7EA7" />
          <g class="pet-tap-paw" style="transform-origin: 17.5px 21px;">
            <rect x="16" y="20" width="3" height="2" fill="#FF7EA7" />
          </g>
        {/if}
      </g>
    {:else if pose === 'happy'}
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 14px 12px;' : 'transform-origin: 14px 20px;'}>
        <rect x="5" y="4" width="2" height="2" fill="var(--accent, #ff5d8f)" />
        <rect x="21" y="3" width="2" height="2" fill="#FFD166" />
        <g class="pet-ear-l" style="transform-origin: 14px 4px;">
          <rect x="13" y="1" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="1" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="1" width="3" height="2" fill="#63D29E" />
        </g>
        <rect x="4" y="9" width="2" height="3" fill="#FFFDF7" />
        <rect x="4" y="8" width="2" height="1" fill="#344640" />
        <g class="pet-wave-paw pet-tap-paw" style="transform-origin: 21px 11px;">
          <rect x="22" y="9" width="2" height="3" fill="#FFFDF7" />
          <rect x="22" y="8" width="2" height="1" fill="#344640" />
        </g>
        <rect x="9" y="4" width="10" height="2" fill="#344640" />
        <rect x="7" y="6" width="2" height="2" fill="#344640" />
        <rect x="19" y="6" width="2" height="2" fill="#344640" />
        <rect x="6" y="8" width="2" height="8" fill="#344640" />
        <rect x="20" y="8" width="2" height="8" fill="#344640" />
        <rect x="8" y="16" width="12" height="2" fill="#344640" />
        <rect x="9" y="6" width="10" height="10" fill="#FFFDF7" />
        <rect x="8" y="8" width="12" height="8" fill="#FFFDF7" />
        <rect x="9" y="14" width="10" height="2" fill="#DDF5E8" />
        <rect x="10" y="10" width="1" height="1" fill="#24342F" />
        <rect x="11" y="9" width="1" height="1" fill="#24342F" />
        <rect x="12" y="10" width="1" height="1" fill="#24342F" />
        <rect x="15" y="10" width="1" height="1" fill="#24342F" />
        <rect x="16" y="9" width="1" height="1" fill="#24342F" />
        <rect x="17" y="10" width="1" height="1" fill="#24342F" />
        <rect x={isPouting ? 7 : 8} y="12" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="18" y="12" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="13" y="12" width="2" height="2" fill="#FF7EA7" />
        <rect x="8" y="18" width="3" height="2" fill="#FF7EA7" />
        <rect x="17" y="18" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else if pose === 'worried'}
      <g class="pet-body-group" style="transform-origin: 14px 21px;">
        <rect x="23" y="5" width="2" height="1" fill="#5BC0FF" />
        <rect x="22" y="6" width="3" height="3" fill="#5BC0FF" />
        <rect x="23" y="9" width="2" height="1" fill="#3B82C4" />
        <rect x="13" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="9" y="5" width="10" height="2" fill="#344640" />
        <rect x="7" y="7" width="2" height="2" fill="#344640" />
        <rect x="19" y="7" width="2" height="2" fill="#344640" />
        <rect x="6" y="9" width="2" height="9" fill="#344640" />
        <rect x="20" y="9" width="2" height="9" fill="#344640" />
        <rect x="8" y="18" width="12" height="2" fill="#344640" />
        <rect x="9" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="8" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="9" y="16" width="10" height="2" fill="#DDF5E8" />
        <rect x="9" y="9" width="2" height="1" fill="#344640" />
        <rect x="17" y="9" width="2" height="1" fill="#344640" />
        <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
          <rect x="10" y="11" width="2" height="2" fill="#24342F" />
          <rect x="16" y="11" width="2" height="2" fill="#24342F" />
        </g>
        <rect x="13" y="14" width="2" height="2" fill="#344640" />
        <rect x="9" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="16" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else}
      <!-- Stand & Walk pixel mochi -->
      <g class="pet-body-group" style={isRolling ? 'transform-origin: 14px 13px;' : 'transform-origin: 14px 21px;'}>
        <g class="pet-ear-l" style="transform-origin: 14px 5px;">
          <rect x="13" y="2" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="2" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="3" width="3" height="2" fill="#63D29E" />
        </g>
        <g class="pet-tail" style="transform-origin: 7px 15px;">
          <rect x="4" y="14" width="2" height="2" fill="#FFFDF7" />
          <rect x="3" y="13" width="2" height="1" fill="#344640" />
          <rect x="3" y="16" width="2" height="1" fill="#344640" />
        </g>
        <rect x="9" y="5" width="10" height="2" fill="#344640" />
        <rect x="7" y="7" width="2" height="2" fill="#344640" />
        <rect x="19" y="7" width="2" height="2" fill="#344640" />
        <rect x="6" y="9" width="2" height="9" fill="#344640" />
        <rect x="20" y="9" width="2" height="9" fill="#344640" />
        <rect x="8" y="18" width="12" height="2" fill="#344640" />
        <rect x="9" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="8" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="9" y="16" width="10" height="2" fill="#DDF5E8" />
        <g class="pet-blink-wrap" style="transform-origin: 14px 12px;">
          <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
            <rect x="10" y="11" width="2" height="2" fill="#24342F" />
            <rect x="16" y="11" width="2" height="2" fill="#24342F" />
          </g>
        </g>
        <rect x={isPouting ? 7 : 8} y="13" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="18" y="13" width={isPouting ? 3 : 2} height={isPouting ? 2 : 1} fill={isPouting ? '#FF6B93' : '#FF84AA'} />
        <rect x="13" y="13" width="2" height="1" fill="#344640" />
        {#if isPatting}
          <g class="pet-pat-paw" style="transform-origin: 21px 14px;">
            <rect x="21" y="13" width="5" height="2" fill="#FFFDF7" />
            <rect x="21" y="12" width="5" height="1" fill="#344640" />
            <rect x="21" y="15" width="5" height="1" fill="#344640" />
            <rect x="26" y="13" width="1" height="2" fill="#FF7EA7" />
          </g>
        {:else if isWaving}
          <g class="pet-wave-paw" style="transform-origin: 21px 13px;">
            <rect x="22" y="9" width="2" height="4" fill="#FFFDF7" />
            <rect x="22" y="8" width="2" height="1" fill="#344640" />
            <rect x="24" y="9" width="1" height="3" fill="#344640" />
            <rect x="22" y="9" width="1" height="1" fill="#FF7EA7" />
          </g>
        {/if}
        <g class="pet-leg-a" style="transform-origin: 10.5px 19px;">
          <rect x="9" y="19" width="3" height="3" fill="#FF7EA7" />
          <rect x="9" y="21" width="3" height="1" fill="#344640" />
        </g>
        <g class="pet-leg-b pet-tap-paw" style="transform-origin: 17.5px 19px;">
          <rect x="16" y="19" width="3" height="3" fill="#FF7EA7" />
          <rect x="16" y="21" width="3" height="1" fill="#344640" />
        </g>
      </g>
    {/if}
  </svg>
{/if}

<style>
  .pet-svg {
    display: block;
    overflow: visible;
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.14));
  }

  /* High-contrast crisp rim on dark skins so outlines & ears remain clear */
  :global(html[data-skin="cyber-neon"]) .pet-svg,
  :global(html[data-skin="aurora-glass"]) .pet-svg {
    filter: drop-shadow(0 0 1px rgba(255, 255, 255, 0.78)) drop-shadow(0 2px 6px rgba(0, 0, 0, 0.48));
  }

  @media (prefers-color-scheme: dark) {
    :global(html[data-skin="macos-native"]) .pet-svg,
    :global(html[data-skin="windows-native"]) .pet-svg {
      filter: drop-shadow(0 0 1px rgba(255, 255, 255, 0.72)) drop-shadow(0 2px 5px rgba(0, 0, 0, 0.45));
    }
  }

  .pet-eyes {
    transition: transform 75ms ease-out;
  }

  /* Organic awake breathing & periodic natural blink (finite settle cycles so idle WebKit CPU drops to 0.0%) */
  .pet-svg.is-breathing .pet-body-group {
    animation: zm-pet-breathe 3.2s ease-in-out 2;
  }

  .pet-svg.is-blinking .pet-blink-wrap {
    animation: zm-pet-blink 4.2s ease-in-out 2;
  }

  /* Walking gait animations */
  .pet-svg.is-walking .pet-leg-a {
    animation: zm-pet-leg-a 310ms ease-in-out var(--pet-walk-cycles, 8);
  }

  .pet-svg.is-walking .pet-leg-b {
    animation: zm-pet-leg-b 310ms ease-in-out var(--pet-walk-cycles, 8);
  }

  .pet-svg.is-walking .pet-body-group {
    animation: zm-pet-walk-bob 310ms ease-in-out var(--pet-walk-cycles, 8);
  }

  .pet-svg.is-walking .pet-tail {
    animation: zm-pet-tail-wag 400ms ease-in-out var(--pet-walk-cycles, 6);
  }

  /* Excited tail wag & ear perk */
  .pet-svg.is-wagging .pet-tail {
    animation: zm-pet-tail-wag 240ms ease-in-out 4;
  }

  .pet-svg.is-wagging .pet-ear-l,
  .pet-svg.is-wagging .pet-ear-r {
    animation: zm-pet-ear-bounce 280ms ease-in-out 3;
  }

  .pet-svg.is-perking .pet-ear-l,
  .pet-svg.is-perking .pet-ear-r {
    animation: zm-pet-ear-bounce 300ms ease-in-out 2;
  }

  .pet-svg.is-perking .pet-tail {
    animation: zm-pet-tail-wag 280ms ease-in-out 3;
  }

  /* Playful paw patting gesture */
  .pet-svg.is-patting .pet-pat-paw {
    animation: zm-pet-paw-pat 300ms ease-in-out 3;
  }

  .pet-svg.is-patting .pet-tail {
    animation: zm-pet-tail-wag 280ms ease-in-out 3;
  }

  /* Brief worried tremble */
  .pet-svg.is-worried-shake .pet-body-group {
    animation: zm-pet-worried-shake 220ms ease-in-out 3;
  }

  /* BongoCat alternating paw-tap while typing (finite burst, faster rhythm on rapid typing!) */
  .pet-svg.is-typing .pet-type-paw-l {
    animation: zm-pet-type-l 220ms ease-in-out 6;
  }

  .pet-svg.is-typing .pet-type-paw-r {
    animation: zm-pet-type-r 220ms ease-in-out 6;
  }

  .pet-svg.is-typing .pet-head {
    animation: zm-pet-type-bob 220ms ease-in-out 6;
  }

  .pet-svg.is-typing .pet-tail {
    animation: zm-pet-tail-wag 320ms ease-in-out 5;
  }

  .pet-svg.is-typing-fast .pet-type-paw-l {
    animation: zm-pet-type-l 118ms ease-in-out 8;
  }

  .pet-svg.is-typing-fast .pet-type-paw-r {
    animation: zm-pet-type-r 118ms ease-in-out 8;
  }

  .pet-svg.is-typing-fast .pet-head {
    animation: zm-pet-type-bob 118ms ease-in-out 8;
  }

  .pet-svg.is-typing-fast .pet-tail {
    animation: zm-pet-tail-wag 180ms ease-in-out 6;
  }

  /* Dangle kicking paws */
  .pet-svg.is-dangling .pet-dangle-paw-a {
    animation: zm-pet-dangle-a 320ms ease-in-out infinite;
  }

  .pet-svg.is-dangling .pet-dangle-paw-b {
    animation: zm-pet-dangle-b 320ms ease-in-out infinite;
  }

  .pet-svg.is-dangling .pet-tail {
    animation: zm-pet-tail-wag 360ms ease-in-out infinite;
  }

  /* Shimeji side-wall climbing grip cycle */
  .pet-svg.is-climbing .pet-climb-paw-a {
    animation: zm-pet-climb-a 420ms ease-in-out infinite;
  }

  .pet-svg.is-climbing .pet-climb-paw-b {
    animation: zm-pet-climb-b 420ms ease-in-out infinite;
  }

  .pet-svg.is-climbing .pet-body-group {
    animation: zm-pet-climb-shimmy 420ms ease-in-out infinite;
  }

  /* Airborne flailing fall */
  .pet-svg.is-falling .pet-flail-a {
    animation: zm-pet-flail-a 240ms ease-in-out infinite;
  }

  .pet-svg.is-falling .pet-flail-b {
    animation: zm-pet-flail-b 240ms ease-in-out infinite;
  }

  .pet-svg.is-falling .pet-ear-l,
  .pet-svg.is-falling .pet-ear-r {
    animation: zm-pet-ear-bounce 220ms ease-in-out infinite;
  }

  /* Blissful stroked petting purr sway */
  .pet-svg.is-petted .pet-head {
    animation: zm-pet-petted-sway 780ms ease-in-out infinite;
  }

  .pet-svg.is-petted .pet-tail {
    animation: zm-pet-tail-wag 460ms ease-in-out infinite;
  }

  /* V3 Finite Emotional Animations (strictly finite so idle WebKit CPU drops to 0.0%) */

  /* Happy munching snack animation (3 finite cycles) */
  .pet-svg.is-eating .pet-body-group {
    animation: zm-pet-eat-body 320ms ease-in-out 3;
  }

  .pet-svg.is-eating .pet-head {
    animation: zm-pet-eat-head 320ms ease-in-out 3;
  }

  .pet-svg.is-eating .pet-tail {
    animation: zm-pet-tail-wag 240ms ease-in-out 3;
  }

  .pet-svg.is-eating .pet-ear-l,
  .pet-svg.is-eating .pet-ear-r {
    animation: zm-pet-ear-bounce 320ms ease-in-out 3;
  }

  /* Cute sulky puffed-cheek tilt + paw tap (2 finite cycles) */
  .pet-svg.is-pouting .pet-body-group {
    animation: zm-pet-pout-body 540ms ease-in-out 2;
  }

  .pet-svg.is-pouting .pet-head {
    animation: zm-pet-pout-head 540ms ease-in-out 2;
  }

  .pet-svg.is-pouting .pet-ear-l,
  .pet-svg.is-pouting .pet-ear-r {
    animation: zm-pet-pout-ear 540ms ease-in-out 2;
  }

  .pet-svg.is-pouting .pet-tap-paw {
    animation: zm-pet-paw-tap 270ms ease-in-out 2;
  }

  /* Joyful playful tummy roll / spin (1 finite 520ms cycle) */
  .pet-svg.is-rolling .pet-body-group {
    animation: zm-pet-roll 520ms cubic-bezier(0.34, 1.24, 0.64, 1) 1;
  }

  .pet-svg.is-rolling .pet-shadow {
    animation: zm-pet-roll-shadow 520ms ease-in-out 1;
  }

  /* Energetic greeting paw wave + ear bounce (3 finite cycles) */
  .pet-svg.is-waving .pet-body-group {
    animation: zm-pet-wave-bob 280ms ease-in-out 3;
  }

  .pet-svg.is-waving .pet-wave-paw {
    animation: zm-pet-paw-wave 280ms ease-in-out 3;
  }

  .pet-svg.is-waving .pet-ear-l,
  .pet-svg.is-waving .pet-ear-r {
    animation: zm-pet-ear-bounce 280ms ease-in-out 3;
  }

  .pet-svg.is-waving .pet-tail {
    animation: zm-pet-tail-wag 280ms ease-in-out 3;
  }

  @keyframes zm-pet-breathe {
    0%,
    100% {
      transform: scale(1, 1);
    }
    50% {
      transform: scale(0.988, 1.028);
    }
  }

  @keyframes zm-pet-blink {
    0%,
    93%,
    100% {
      transform: scaleY(1);
    }
    96.5% {
      transform: scaleY(0.12);
    }
  }

  @keyframes zm-pet-leg-a {
    0%,
    100% {
      transform: rotate(0deg);
    }
    25% {
      transform: rotate(16deg);
    }
    75% {
      transform: rotate(-16deg);
    }
  }

  @keyframes zm-pet-leg-b {
    0%,
    100% {
      transform: rotate(0deg);
    }
    25% {
      transform: rotate(-16deg);
    }
    75% {
      transform: rotate(16deg);
    }
  }

  @keyframes zm-pet-walk-bob {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    50% {
      transform: translate3d(0, -1.6px, 0);
    }
  }

  @keyframes zm-pet-tail-wag {
    0%,
    100% {
      transform: rotate(0deg);
    }
    25% {
      transform: rotate(15deg);
    }
    75% {
      transform: rotate(-13deg);
    }
  }

  @keyframes zm-pet-ear-bounce {
    0%,
    100% {
      transform: rotate(0deg);
    }
    45% {
      transform: rotate(-12deg);
    }
    75% {
      transform: rotate(6deg);
    }
  }

  @keyframes zm-pet-paw-pat {
    0%,
    100% {
      transform: rotate(0deg);
    }
    40% {
      transform: rotate(-18deg);
    }
    70% {
      transform: rotate(10deg);
    }
  }

  @keyframes zm-pet-worried-shake {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    25% {
      transform: translate3d(-1.5px, 0, 0);
    }
    75% {
      transform: translate3d(1.5px, 0, 0);
    }
  }

  @keyframes zm-pet-type-l {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(0, -3.5px, 0) rotate(-14deg);
    }
  }

  @keyframes zm-pet-type-r {
    0%,
    100% {
      transform: translate3d(0, -3.5px, 0) rotate(14deg);
    }
    50% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
  }

  @keyframes zm-pet-type-bob {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(-1.5deg);
    }
    50% {
      transform: translate3d(0, 1.1px, 0) rotate(1.5deg);
    }
  }

  @keyframes zm-pet-dangle-a {
    0%,
    100% {
      transform: rotate(-14deg);
    }
    50% {
      transform: rotate(16deg);
    }
  }

  @keyframes zm-pet-dangle-b {
    0%,
    100% {
      transform: rotate(16deg);
    }
    50% {
      transform: rotate(-14deg);
    }
  }

  @keyframes zm-pet-climb-a {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    50% {
      transform: translate3d(0, -3.5px, 0) rotate(-10deg);
    }
  }

  @keyframes zm-pet-climb-b {
    0%,
    100% {
      transform: translate3d(0, -2.5px, 0) rotate(8deg);
    }
    50% {
      transform: translate3d(0, 1px, 0) rotate(-6deg);
    }
  }

  @keyframes zm-pet-climb-shimmy {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    50% {
      transform: translate3d(0, -1.5px, 0);
    }
  }

  @keyframes zm-pet-flail-a {
    0%,
    100% {
      transform: rotate(-18deg);
    }
    50% {
      transform: rotate(18deg);
    }
  }

  @keyframes zm-pet-flail-b {
    0%,
    100% {
      transform: rotate(18deg);
    }
    50% {
      transform: rotate(-18deg);
    }
  }

  @keyframes zm-pet-petted-sway {
    0%,
    100% {
      transform: rotate(-2.5deg) scale(1.02, 0.98);
    }
    50% {
      transform: rotate(2.5deg) scale(1.03, 0.97);
    }
  }

  @keyframes zm-pet-eat-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    40% {
      transform: translate3d(0, 1.4px, 0) scale(1.07, 0.93);
    }
    75% {
      transform: translate3d(0, -1.2px, 0) scale(0.96, 1.05);
    }
  }

  @keyframes zm-pet-eat-head {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    42% {
      transform: translate3d(0, 1.6px, 0) rotate(-3.5deg) scale(1.06, 0.94);
    }
    76% {
      transform: translate3d(0, -1px, 0) rotate(2.5deg) scale(0.98, 1.03);
    }
  }

  @keyframes zm-pet-pout-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    30% {
      transform: translate3d(-1px, 0.8px, 0) rotate(-5.5deg) scale(1.04, 0.96);
    }
    68% {
      transform: translate3d(1px, 0.4px, 0) rotate(4deg) scale(1.03, 0.97);
    }
  }

  @keyframes zm-pet-pout-head {
    0%,
    100% {
      transform: rotate(0deg) scale(1, 1);
    }
    32% {
      transform: rotate(-7deg) scale(1.05, 0.97);
    }
    70% {
      transform: rotate(5deg) scale(1.04, 0.98);
    }
  }

  @keyframes zm-pet-pout-ear {
    0%,
    100% {
      transform: rotate(0deg);
    }
    40% {
      transform: rotate(10deg);
    }
    75% {
      transform: rotate(-6deg);
    }
  }

  @keyframes zm-pet-paw-tap {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(0, -2.6px, 0) rotate(-14deg);
    }
    80% {
      transform: translate3d(0, 0.8px, 0) rotate(6deg);
    }
  }

  @keyframes zm-pet-roll {
    0% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    18% {
      transform: translate3d(0, -5px, 0) rotate(72deg) scale(0.94, 1.06);
    }
    52% {
      transform: translate3d(0, -8px, 0) rotate(205deg) scale(1.04, 0.96);
    }
    84% {
      transform: translate3d(0, 1.4px, 0) rotate(360deg) scale(1.12, 0.88);
    }
    100% {
      transform: translate3d(0, 0, 0) rotate(360deg) scale(1, 1);
    }
  }

  @keyframes zm-pet-roll-shadow {
    0%,
    100% {
      opacity: 0.14;
      transform: scaleX(1);
    }
    50% {
      opacity: 0.06;
      transform: scaleX(0.65);
    }
  }

  @keyframes zm-pet-wave-bob {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(0, -1.8px, 0) rotate(-3deg);
    }
    75% {
      transform: translate3d(0, 0.5px, 0) rotate(2deg);
    }
  }

  @keyframes zm-pet-paw-wave {
    0%,
    100% {
      transform: rotate(0deg);
    }
    30% {
      transform: rotate(-22deg);
    }
    68% {
      transform: rotate(16deg);
    }
  }

  /* V4 Finite Motion Transitions & Species Habit Animations (0% idle CPU, Safari 15 safe) */

  .pet-svg.is-pickup .pet-body-group {
    animation: zm-pet-pickup 180ms cubic-bezier(0.34, 1.4, 0.64, 1) 1;
  }

  .pet-svg.is-mantling .pet-body-group {
    animation: zm-pet-mantle 340ms cubic-bezier(0.25, 0.9, 0.35, 1) 1;
  }

  .pet-svg.is-alert .pet-body-group {
    animation: zm-pet-alert-hop 280ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .pet-svg.is-scratching .pet-body-group {
    animation: zm-pet-scratch 240ms ease-in-out 4;
  }

  .pet-svg.is-scratching .pet-ear-l {
    animation: zm-pet-ear-bounce 240ms ease-in-out 4;
  }

  /* Cat habits: lick-paw, stretch, knead, loaf, pounce, bat-edge/push-ball, snub */
  .pet-svg.is-lick-paw .pet-head {
    animation: zm-pet-lick-head 440ms ease-in-out 4;
  }

  .pet-svg.is-lick-paw .pet-tap-paw {
    animation: zm-pet-lick-paw 440ms ease-in-out 4;
  }

  .pet-svg.is-stretch .pet-body-group {
    animation: zm-pet-stretch 1500ms cubic-bezier(0.4, 0, 0.2, 1) 1;
  }

  .pet-svg.is-stretch .pet-tail {
    animation: zm-pet-tail-wag 450ms ease-in-out 3;
  }

  .pet-svg.is-knead .pet-body-group {
    animation: zm-pet-knead-body 480ms ease-in-out 4;
  }

  .pet-svg.is-knead .pet-tap-paw {
    animation: zm-pet-paw-tap 240ms ease-in-out 6;
  }

  .pet-svg.is-loaf .pet-body-group {
    animation: zm-pet-loaf 2200ms ease-in-out 1;
  }

  .pet-svg.is-pounce .pet-body-group {
    animation: zm-pet-pounce 680ms cubic-bezier(0.34, 1.35, 0.64, 1) 1;
  }

  .pet-svg.is-bat-edge .pet-body-group {
    animation: zm-pet-bat-body 360ms ease-in-out 3;
  }

  .pet-svg.is-snub .pet-head {
    animation: zm-pet-snub-head 950ms ease-in-out 1;
  }

  .pet-svg.is-snub .pet-tail {
    animation: zm-pet-tail-wag 360ms ease-in-out 2;
  }

  /* Puppy habits: chase-tail, dig, wait-lie, greet, fetch-ball */
  .pet-svg.is-chase-tail .pet-body-group {
    animation: zm-pet-chase-tail 480ms ease-in-out 3;
  }

  .pet-svg.is-chase-tail .pet-tail {
    animation: zm-pet-tail-wag 180ms ease-in-out 6;
  }

  .pet-svg.is-dig .pet-body-group {
    animation: zm-pet-dig-body 260ms ease-in-out 5;
  }

  .pet-svg.is-dig .pet-leg-a,
  .pet-svg.is-dig .pet-tap-paw {
    animation: zm-pet-paw-tap 160ms ease-in-out 7;
  }

  .pet-svg.is-wait-lie .pet-body-group {
    animation: zm-pet-wait-lie 2200ms ease-in-out 1;
  }

  .pet-svg.is-wait-lie .pet-tail {
    animation: zm-pet-tail-wag 420ms ease-in-out 4;
  }

  .pet-svg.is-greet .pet-body-group {
    animation: zm-pet-greet-bounce 340ms cubic-bezier(0.34, 1.56, 0.64, 1) 4;
  }

  .pet-svg.is-fetch-ball .pet-body-group {
    animation: zm-pet-fetch-sprint 360ms ease-in-out 4;
  }

  /* Pixel handheld habits: beep, scan, charge */
  .pet-svg.is-pixel-beep .pet-body-group {
    animation: zm-pet-pixel-beep 340ms steps(4, end) 3;
  }

  .pet-svg.is-pixel-scan .pet-body-group {
    animation: zm-pet-pixel-scan 720ms steps(6, end) 2;
  }

  .pet-svg.is-pixel-charge .pet-body-group {
    animation: zm-pet-pixel-charge 520ms steps(4, end) 3;
  }

  @keyframes zm-pet-pickup {
    0% {
      transform: scale(1.08, 0.9);
    }
    55% {
      transform: scale(0.9, 1.14) translate3d(0, -2px, 0);
    }
    100% {
      transform: scale(1, 1);
    }
  }

  @keyframes zm-pet-mantle {
    0% {
      transform: rotate(-16deg) scale(0.94, 1.06);
    }
    48% {
      transform: rotate(8deg) translate3d(0, -3px, 0) scale(1.06, 0.94);
    }
    100% {
      transform: rotate(0deg) scale(1, 1);
    }
  }

  @keyframes zm-pet-alert-hop {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    35% {
      transform: translate3d(0, -5px, 0) scale(0.94, 1.1);
    }
    70% {
      transform: translate3d(0, 1px, 0) scale(1.06, 0.94);
    }
  }

  @keyframes zm-pet-scratch {
    0%,
    100% {
      transform: rotate(0deg) translate3d(0, 0, 0);
    }
    35% {
      transform: rotate(-7deg) translate3d(-1px, 0.8px, 0);
    }
    70% {
      transform: rotate(-3deg) translate3d(0.8px, -0.5px, 0);
    }
  }

  @keyframes zm-pet-lick-head {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    40% {
      transform: translate3d(1.6px, 2.4px, 0) rotate(11deg);
    }
    75% {
      transform: translate3d(0.6px, 0.8px, 0) rotate(4deg);
    }
  }

  @keyframes zm-pet-lick-paw {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(-1.5px, -6.5px, 0) rotate(-32deg);
    }
  }

  @keyframes zm-pet-stretch {
    0%,
    100% {
      transform: scale(1, 1) translate3d(0, 0, 0);
    }
    25% {
      transform: scale(1.16, 0.84) translate3d(0, 2px, 0);
    }
    62% {
      transform: scale(1.2, 0.82) translate3d(1.5px, 2.2px, 0);
    }
    85% {
      transform: scale(0.96, 1.05) translate3d(0, -0.5px, 0);
    }
  }

  @keyframes zm-pet-knead-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    30% {
      transform: translate3d(-1px, 1.4px, 0) scale(1.06, 0.94);
    }
    70% {
      transform: translate3d(1px, 1.4px, 0) scale(1.05, 0.95);
    }
  }

  @keyframes zm-pet-loaf {
    0%,
    100% {
      transform: scale(1, 1) translate3d(0, 0, 0);
    }
    18%,
    82% {
      transform: scale(1.1, 0.88) translate3d(0, 2px, 0);
    }
  }

  @keyframes zm-pet-pounce {
    0% {
      transform: scale(1, 1) translate3d(0, 0, 0);
    }
    28% {
      transform: scale(1.14, 0.82) translate3d(-2px, 2.5px, 0);
    }
    60% {
      transform: scale(0.94, 1.1) translate3d(5px, -7px, 0) rotate(8deg);
    }
    85% {
      transform: scale(1.08, 0.92) translate3d(2px, 1px, 0);
    }
    100% {
      transform: scale(1, 1) translate3d(0, 0, 0);
    }
  }

  @keyframes zm-pet-bat-body {
    0%,
    100% {
      transform: rotate(0deg) translate3d(0, 0, 0);
    }
    40% {
      transform: rotate(7deg) translate3d(2.5px, -1px, 0);
    }
    75% {
      transform: rotate(-4deg) translate3d(-1px, 0.5px, 0);
    }
  }

  @keyframes zm-pet-snub-head {
    0%,
    100% {
      transform: rotate(0deg) translate3d(0, 0, 0);
    }
    22%,
    72% {
      transform: rotate(-14deg) translate3d(-2px, -1px, 0);
    }
  }

  @keyframes zm-pet-chase-tail {
    0% {
      transform: scaleX(1) translate3d(0, 0, 0) rotate(0deg);
    }
    25% {
      transform: scaleX(0.6) translate3d(-2px, -2px, 0) rotate(-10deg);
    }
    50% {
      transform: scaleX(-1) translate3d(0, -1px, 0) rotate(8deg);
    }
    75% {
      transform: scaleX(-0.6) translate3d(2px, -2px, 0) rotate(-8deg);
    }
    100% {
      transform: scaleX(1) translate3d(0, 0, 0) rotate(0deg);
    }
  }

  @keyframes zm-pet-dig-body {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    45% {
      transform: translate3d(1.5px, 2.2px, 0) rotate(9deg) scale(1.04, 0.95);
    }
  }

  @keyframes zm-pet-wait-lie {
    0%,
    100% {
      transform: scale(1, 1) translate3d(0, 0, 0);
    }
    16%,
    84% {
      transform: scale(1.12, 0.86) translate3d(0, 2.5px, 0);
    }
  }

  @keyframes zm-pet-greet-bounce {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    35% {
      transform: translate3d(0, -6.5px, 0) scale(0.95, 1.09) rotate(-4deg);
    }
    70% {
      transform: translate3d(0, 1px, 0) scale(1.07, 0.93) rotate(3deg);
    }
  }

  @keyframes zm-pet-fetch-sprint {
    0%,
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    40% {
      transform: translate3d(3px, -4px, 0) rotate(6deg);
    }
    75% {
      transform: translate3d(-2px, 0.5px, 0) rotate(-4deg);
    }
  }

  @keyframes zm-pet-pixel-beep {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    50% {
      transform: translate3d(0, -4px, 0) scale(1.06, 0.94);
    }
  }

  @keyframes zm-pet-pixel-scan {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    25% {
      transform: translate3d(-3px, 0, 0);
    }
    75% {
      transform: translate3d(3px, 0, 0);
    }
  }

  @keyframes zm-pet-pixel-charge {
    0%,
    100% {
      transform: scale(1, 1);
      filter: brightness(1);
    }
    50% {
      transform: scale(1.08, 0.92);
      filter: brightness(1.16);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pet-eyes {
      transition: none;
    }

    .pet-svg.is-breathing .pet-body-group,
    .pet-svg.is-blinking .pet-blink-wrap,
    .pet-svg.is-walking .pet-leg-a,
    .pet-svg.is-walking .pet-leg-b,
    .pet-svg.is-walking .pet-body-group,
    .pet-svg.is-walking .pet-tail,
    .pet-svg.is-wagging .pet-tail,
    .pet-svg.is-wagging .pet-ear-l,
    .pet-svg.is-wagging .pet-ear-r,
    .pet-svg.is-perking .pet-ear-l,
    .pet-svg.is-perking .pet-ear-r,
    .pet-svg.is-perking .pet-tail,
    .pet-svg.is-patting .pet-pat-paw,
    .pet-svg.is-patting .pet-tail,
    .pet-svg.is-worried-shake .pet-body-group,
    .pet-svg.is-typing .pet-type-paw-l,
    .pet-svg.is-typing .pet-type-paw-r,
    .pet-svg.is-typing .pet-head,
    .pet-svg.is-typing .pet-tail,
    .pet-svg.is-dangling .pet-dangle-paw-a,
    .pet-svg.is-dangling .pet-dangle-paw-b,
    .pet-svg.is-climbing .pet-climb-paw-a,
    .pet-svg.is-climbing .pet-climb-paw-b,
    .pet-svg.is-climbing .pet-body-group,
    .pet-svg.is-falling .pet-flail-a,
    .pet-svg.is-falling .pet-flail-b,
    .pet-svg.is-petted .pet-head,
    .pet-svg.is-eating .pet-body-group,
    .pet-svg.is-eating .pet-head,
    .pet-svg.is-eating .pet-tail,
    .pet-svg.is-eating .pet-ear-l,
    .pet-svg.is-eating .pet-ear-r,
    .pet-svg.is-pouting .pet-body-group,
    .pet-svg.is-pouting .pet-head,
    .pet-svg.is-pouting .pet-ear-l,
    .pet-svg.is-pouting .pet-ear-r,
    .pet-svg.is-pouting .pet-tap-paw,
    .pet-svg.is-rolling .pet-body-group,
    .pet-svg.is-rolling .pet-shadow,
    .pet-svg.is-waving .pet-body-group,
    .pet-svg.is-waving .pet-wave-paw,
    .pet-svg.is-waving .pet-ear-l,
    .pet-svg.is-waving .pet-ear-r,
    .pet-svg.is-waving .pet-tail,
    .pet-svg.is-typing-fast .pet-type-paw-l,
    .pet-svg.is-typing-fast .pet-type-paw-r,
    .pet-svg.is-typing-fast .pet-head,
    .pet-svg.is-typing-fast .pet-tail,
    .pet-svg.is-pickup .pet-body-group,
    .pet-svg.is-mantling .pet-body-group,
    .pet-svg.is-alert .pet-body-group,
    .pet-svg.is-scratching .pet-body-group,
    .pet-svg.is-scratching .pet-ear-l,
    .pet-svg.is-lick-paw .pet-head,
    .pet-svg.is-lick-paw .pet-tap-paw,
    .pet-svg.is-stretch .pet-body-group,
    .pet-svg.is-stretch .pet-tail,
    .pet-svg.is-knead .pet-body-group,
    .pet-svg.is-knead .pet-tap-paw,
    .pet-svg.is-loaf .pet-body-group,
    .pet-svg.is-pounce .pet-body-group,
    .pet-svg.is-bat-edge .pet-body-group,
    .pet-svg.is-snub .pet-head,
    .pet-svg.is-snub .pet-tail,
    .pet-svg.is-chase-tail .pet-body-group,
    .pet-svg.is-chase-tail .pet-tail,
    .pet-svg.is-dig .pet-body-group,
    .pet-svg.is-dig .pet-leg-a,
    .pet-svg.is-dig .pet-tap-paw,
    .pet-svg.is-wait-lie .pet-body-group,
    .pet-svg.is-wait-lie .pet-tail,
    .pet-svg.is-greet .pet-body-group,
    .pet-svg.is-fetch-ball .pet-body-group,
    .pet-svg.is-pixel-beep .pet-body-group,
    .pet-svg.is-pixel-scan .pet-body-group,
    .pet-svg.is-pixel-charge .pet-body-group {
      animation: none;
    }
  }
</style>
