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
    walkCycles?: number;
  }

  let {
    species,
    pose,
    anim = 'none',
    mode = 'normal',
    eyeX = 0,
    eyeY = 0,
    compact = false,
    walkCycles = 8
  }: Props = $props();

  const pxEyeX = $derived(Math.max(-1, Math.min(1, Math.round(eyeX * 0.7))));
  const pxEyeY = $derived(Math.max(-1, Math.min(1, Math.round(eyeY * 0.7))));
  const isWalking = $derived(pose === 'walk' || anim === 'walk');
  const isWagging = $derived(anim === 'wag' || anim === 'celebrate' || anim === 'hop');
  const isPerking = $derived(anim === 'perk');
  const isPatting = $derived(anim === 'pat');
  const isYawning = $derived(anim === 'yawn');
  const isWorriedShake = $derived(anim === 'worried-shake');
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
      <!-- Subtle floor shadow -->
      <ellipse cx="48" cy="67" rx="31" ry="4.5" fill="var(--text-primary, #43362b)" opacity="0.1" />
      <!-- Curled tail peeking left -->
      <path
        d="M24 55 C16 53 13 46 16.5 42 C18.8 39.6 22 41.8 21 45 C20.4 47.4 22.4 49.8 26 51"
        fill="#FFFDF7"
        stroke="#46372A"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <!-- Floppy ears -->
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
      <!-- Puppy head peeking above basket -->
      <path
        d="M31 38 C30.5 22 37.5 13 48 13 C58.5 13 65.5 22 65 38 Z"
        fill="#FFFDF7"
        stroke="#46372A"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <!-- Eyes & rosy cheeks -->
      <circle cx="41.5" cy="24.5" r="2.1" fill="#3E3024" />
      <circle cx="54.5" cy="24.5" r="2.1" fill="#3E3024" />
      <circle cx="40.8" cy="23.8" r="0.7" fill="#FFFDF7" />
      <circle cx="53.8" cy="23.8" r="0.7" fill="#FFFDF7" />
      <ellipse cx="36.8" cy="28.2" rx="3" ry="1.6" fill="#F7B3C0" opacity="0.85" />
      <ellipse cx="59.2" cy="28.2" rx="3" ry="1.6" fill="#F7B3C0" opacity="0.85" />
      <!-- Nose & gentle smile -->
      <path d="M46 26.5 C46 25.3 50 25.3 50 26.5 C50 27.6 48 28.7 48 28.7 C48 28.7 46 27.6 46 26.5 Z" fill="#3E3024" />
      <path d="M44.8 30.2 C46 31.6 47.4 31.1 48 29.8 C48.6 31.1 50 31.6 51.2 30.2" stroke="#46372A" stroke-width="1.6" stroke-linecap="round" />
      <!-- Empty woven basket -->
      <path
        d="M26 42 L70 42 L64.5 64 C63.8 66.2 61.8 67 59.5 67 L36.5 67 C34.2 67 32.2 66.2 31.5 64 Z"
        fill="#E9C796"
        stroke="#46372A"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <!-- Basket rim & empty interior oval -->
      <ellipse cx="48" cy="42" rx="23" ry="4.6" fill="#F4DCBA" stroke="#46372A" stroke-width="2" />
      <ellipse cx="48" cy="42" rx="17.5" ry="2.2" fill="#CFA670" opacity="0.65" />
      <!-- Basket weave lines -->
      <path d="M30 51 Q48 54 66 51" stroke="#A67946" stroke-width="1.35" stroke-linecap="round" />
      <path d="M32 59 Q48 61.5 64 59" stroke="#A67946" stroke-width="1.35" stroke-linecap="round" />
      <path d="M39 46.5 L40.5 66" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <path d="M48 47 L48 66.5" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <path d="M57 46.5 L55.5 66" stroke="#A67946" stroke-width="1.2" opacity="0.65" />
      <!-- Little paws hugging the basket rim -->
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
      <!-- Curled cat tail peeking right -->
      <path
        d="M69 57 C78 56 82 49 79 44 C77 41 73.2 43 74.2 46 C75 48.5 72.5 51.5 67.5 52.5"
        fill="#FFFFFF"
        stroke="#5A7DA6"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <!-- Cat head & pointed ears -->
      <path
        d="M32 23 L29 11.5 L40 17.5 C44.5 15.8 51.5 15.8 56 17.5 L67 11.5 L64 23 C67.5 27 68 33.5 64.5 39 L31.5 39 C28 33.5 28.5 27 32 23 Z"
        fill="#FFFFFF"
        stroke="#5A7DA6"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <path d="M33 20.5 L31.8 15 L37.2 18 Z" fill="#FFD3DF" />
      <path d="M63 20.5 L64.2 15 L58.8 18 Z" fill="#FFD3DF" />
      <!-- Gentle storybook eyes & whiskers -->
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
      <!-- Empty woven picnic basket -->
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
      <!-- Paws resting on rim -->
      <ellipse cx="34.5" cy="42.5" rx="4.9" ry="3.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" />
      <ellipse cx="61.5" cy="42.5" rx="4.9" ry="3.2" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.9" />
    </svg>
  {:else}
    <!-- Pixel critter holding an empty pixel basket -->
    <svg
      class="pet-svg pet-empty-svg"
      viewBox="0 0 38 30"
      width="84"
      height="66"
      shape-rendering="crispEdges"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <!-- Floor pixel shadow -->
      <rect x="8" y="27" width="22" height="2" fill="var(--text-primary, #344640)" opacity="0.14" />
      <!-- Sprout -->
      <rect x="18" y="2" width="2" height="3" fill="#3FA877" />
      <rect x="20" y="2" width="3" height="2" fill="#63D29E" />
      <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
      <!-- Head outline -->
      <rect x="14" y="5" width="10" height="2" fill="#344640" />
      <rect x="12" y="7" width="2" height="2" fill="#344640" />
      <rect x="24" y="7" width="2" height="2" fill="#344640" />
      <rect x="11" y="9" width="2" height="7" fill="#344640" />
      <rect x="25" y="9" width="2" height="7" fill="#344640" />
      <!-- Head fill -->
      <rect x="14" y="7" width="10" height="9" fill="#FFFDF7" />
      <rect x="13" y="9" width="12" height="7" fill="#FFFDF7" />
      <!-- Eyes & cheeks -->
      <rect x="15" y="10" width="2" height="2" fill="#24342F" />
      <rect x="21" y="10" width="2" height="2" fill="#24342F" />
      <rect x="13" y="12" width="2" height="1" fill="#FF84AA" />
      <rect x="23" y="12" width="2" height="1" fill="#FF84AA" />
      <rect x="18" y="12" width="2" height="1" fill="#344640" />
      <!-- Empty pixel basket -->
      <rect x="9" y="16" width="20" height="2" fill="#344640" />
      <rect x="10" y="18" width="18" height="8" fill="#E8C287" />
      <rect x="11" y="17" width="16" height="1" fill="#C9995A" />
      <!-- Basket border -->
      <rect x="9" y="18" width="2" height="8" fill="#344640" />
      <rect x="27" y="18" width="2" height="8" fill="#344640" />
      <rect x="11" y="26" width="16" height="2" fill="#344640" />
      <!-- Weave pixels -->
      <rect x="13" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="18" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="23" y="20" width="3" height="1" fill="#B5844A" />
      <rect x="15" y="23" width="3" height="1" fill="#B5844A" />
      <rect x="20" y="23" width="3" height="1" fill="#B5844A" />
      <!-- Cute pixel paws gripping basket top -->
      <rect x="11" y="15" width="3" height="3" fill="#FFFDF7" />
      <rect x="11" y="15" width="3" height="1" fill="#344640" />
      <rect x="24" y="15" width="3" height="3" fill="#FFFDF7" />
      <rect x="24" y="15" width="3" height="1" fill="#344640" />
    </svg>
  {/if}
{:else if species === 'puppy'}
  <!-- Creamy Puppy: 6 distinct poses (stand, walk, sit, sleep, happy, worried) -->
  <svg
    class="pet-svg"
    class:is-walking={isWalking}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    style={`--pet-walk-cycles:${walkCycles}`}
    viewBox="0 0 60 52"
    width={compact ? 42 : 52}
    height={compact ? 36 : 45}
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    <!-- Soft ground shadow -->
    <ellipse
      class="pet-shadow"
      cx="30"
      cy="48.5"
      rx={pose === 'sleep' ? 21 : pose === 'happy' ? 12 : 16}
      ry="2.6"
      fill="var(--text-primary, #46372a)"
      opacity={pose === 'happy' ? 0.08 : 0.13}
    />

    {#if pose === 'sleep'}
      <!-- Curled sleeping puppy -->
      <g class="pet-body-group">
        <!-- Relaxed tail -->
        <path
          d="M11 39 C7 37 6.5 32.5 9.5 31 C11.5 30 13 32 12.2 34.2"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linecap="round"
        />
        <!-- Flat cozy curled body -->
        <path
          d="M12 43 C11 33 18 28 28 29 C34 29.5 39 33 41 38 L47 41 C49 42 49 46 45 46.5 L16 46.5 C12.5 46.5 11.5 45 12 43 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <!-- Soft caramel back patch -->
        <ellipse cx="23" cy="35.5" rx="6.5" ry="4" fill="#F3DFC1" opacity="0.85" />
        <!-- Accent collar -->
        <path d="M33 34 C35.5 36 37 38.5 37 41" stroke="var(--accent, #ee8a9b)" stroke-width="2.4" stroke-linecap="round" />
        <!-- Resting head on paws -->
        <ellipse cx="42" cy="36" rx="10.5" ry="8.5" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <!-- Flopped ear -->
        <path
          d="M35 31 C30.5 33 29.5 39 32.5 41.5 C34.8 43 37.5 40.5 37.5 36.5"
          fill="#F3DFC1"
          stroke="#46372A"
          stroke-width="1.9"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
        <!-- Closed peaceful eyes -->
        <path d="M38.8 36.2 C40 37.8 42.2 37.8 43.4 36.2" stroke="#3E3024" stroke-width="1.65" stroke-linecap="round" />
        <path d="M46 36.2 C47.2 37.8 49.4 37.8 50.4 36.2" stroke="#3E3024" stroke-width="1.65" stroke-linecap="round" />
        <ellipse cx="38.5" cy="39.2" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.82" />
        <ellipse cx="49.5" cy="39.2" rx="2.3" ry="1.2" fill="#F7B3C0" opacity="0.82" />
        <circle cx="45.2" cy="38.4" r="1.4" fill="#3E3024" />
        <!-- Tucked front paws -->
        <ellipse cx="45" cy="45.5" rx="4.5" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="52.5" cy="45.5" rx="3.8" ry="2.2" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
      </g>
    {:else if pose === 'sit'}
      <!-- Adorable seated puppy -->
      <g class="pet-body-group">
        <!-- Tail wagging beside body -->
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
        <!-- Seated round lower body -->
        <path
          d="M18 44 C17 34 22 27.5 31 27.5 C39.5 27.5 43.5 34.5 42.5 44 C42.2 46.2 40.5 47 38 47 L22 47 C19.5 47 18.2 46 18 44 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <!-- Seated back thigh curve -->
        <path d="M21 43 C20 38 22.5 35.5 25.5 36.5" stroke="#46372A" stroke-width="1.6" stroke-linecap="round" opacity="0.65" />
        <!-- Collar -->
        <path d="M24.5 29.5 Q31.5 32.5 38.5 29.5" stroke="var(--accent, #ee8a9b)" stroke-width="2.6" stroke-linecap="round" />
        <circle cx="31.5" cy="32.2" r="1.8" fill="var(--accent, #ee8a9b)" stroke="#46372A" stroke-width="1.1" />
        <!-- Front paws planted together -->
        <ellipse cx="27.5" cy="45.8" rx="3.9" ry="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="36" cy="45.8" rx="3.9" ry="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <!-- Head & ears -->
        <g class="pet-head">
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
            <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
              <circle cx="27" cy="18" r="1.95" fill="#3E3024" />
              <circle cx="36" cy="18" r="1.95" fill="#3E3024" />
              <circle cx="26.4" cy="17.3" r="0.65" fill="#FFFDF7" />
              <circle cx="35.4" cy="17.3" r="0.65" fill="#FFFDF7" />
            </g>
            <path d="M28.8 23.2 C29.8 24.4 30.9 24 31.5 22.8 C32.1 24 33.2 24.4 34.2 23.2" stroke="#46372A" stroke-width="1.55" stroke-linecap="round" />
          {/if}
          <ellipse cx="23.2" cy="21.4" rx="2.5" ry="1.35" fill="#F7B3C0" opacity="0.82" />
          <ellipse cx="39.8" cy="21.4" rx="2.5" ry="1.35" fill="#F7B3C0" opacity="0.82" />
          <path d="M29.8 20.1 C29.8 19.1 33.2 19.1 33.2 20.1 C33.2 21.1 31.5 22 31.5 22 C31.5 22 29.8 21.1 29.8 20.1 Z" fill="#3E3024" />
        </g>
      </g>
    {:else if pose === 'happy'}
      <!-- Joyful leaping puppy -->
      <g class="pet-body-group">
        <g class="pet-tail" style="transform-origin: 16px 32px;">
          <path
            d="M16 33 C9 30 7 23 10.5 19.5 C12.8 17.5 15.5 20 14.2 22.8 C13 25.5 15 28.5 18 30"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <!-- Back legs kicking happily -->
        <ellipse cx="22" cy="40.5" rx="3.4" ry="4.5" transform="rotate(18 22 40.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="36.5" cy="40.5" rx="3.4" ry="4.5" transform="rotate(-18 36.5 40.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <!-- Stretched happy torso -->
        <ellipse cx="30" cy="32.5" rx="11.5" ry="9.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <path d="M22.5 26 Q30 29 37.5 26" stroke="var(--accent, #ee8a9b)" stroke-width="2.5" stroke-linecap="round" />
        <!-- Raised front paws -->
        <ellipse cx="20.5" cy="27.5" rx="3.3" ry="4.3" transform="rotate(-38 20.5 27.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <ellipse cx="40.5" cy="27.5" rx="3.3" ry="4.3" transform="rotate(38 40.5 27.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        <!-- Head with flying ears & happy ^ ^ eyes -->
        <g class="pet-head">
          <g class="pet-ear-l" style="transform-origin: 20px 12px;">
            <path
              d="M20 12.5 C12.5 11.5 9.5 17 12 21.5 C14.2 23.6 19 22 20.8 17.8"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="2"
              stroke-linecap="round"
            />
          </g>
          <g class="pet-ear-r" style="transform-origin: 40px 12px;">
            <path
              d="M40 12.5 C47.5 11.5 50.5 17 48 21.5 C45.8 23.6 41 22 39.2 17.8"
              fill="#F3DFC1"
              stroke="#46372A"
              stroke-width="2"
              stroke-linecap="round"
            />
          </g>
          <ellipse cx="30" cy="15.5" rx="11.5" ry="10" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <path d="M23.8 15.2 C24.8 13.4 26.8 13.4 27.8 15.2" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <path d="M32.2 15.2 C33.2 13.4 35.2 13.4 36.2 15.2" stroke="#3E3024" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22" cy="18.2" rx="2.6" ry="1.4" fill="#F79EB0" opacity="0.9" />
          <ellipse cx="38" cy="18.2" rx="2.6" ry="1.4" fill="#F79EB0" opacity="0.9" />
          <path d="M28.4 17.2 C28.4 16.2 31.6 16.2 31.6 17.2 C31.6 18.2 30 19 30 19 C30 19 28.4 18.2 28.4 17.2 Z" fill="#3E3024" />
          <!-- Happy open smile with tiny tongue -->
          <path d="M27.2 20 Q30 24.4 32.8 20 Z" fill="#F79EB0" stroke="#46372A" stroke-width="1.45" stroke-linejoin="round" />
        </g>
      </g>
    {:else if pose === 'worried'}
      <!-- Worried / anxious puppy -->
      <g class="pet-body-group">
        <path
          d="M17 41 C12.5 41.5 11 38 13.2 36"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
          stroke-linecap="round"
        />
        <!-- Slightly hunched upright body -->
        <path
          d="M19 45 C18.5 34.5 23 28.5 30.5 28.5 C38 28.5 42 34.5 41.5 45 C41.2 46.6 39.5 47 37 47 L23.5 47 C21 47 19.3 46.5 19 45 Z"
          fill="#FFFDF7"
          stroke="#46372A"
          stroke-width="2"
        />
        <path d="M24 30.5 Q30.5 33 37 30.5" stroke="var(--danger, #e5484d)" stroke-width="2.4" stroke-linecap="round" />
        <!-- Anxious raised front paws -->
        <ellipse cx="25" cy="36.5" rx="3.4" ry="2.7" transform="rotate(-18 25 36.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.8" />
        <ellipse cx="36" cy="36.5" rx="3.4" ry="2.7" transform="rotate(18 36 36.5)" fill="#FFFDF7" stroke="#46372A" stroke-width="1.8" />
        <!-- Feet -->
        <ellipse cx="25" cy="46.2" rx="3.6" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <ellipse cx="36" cy="46.2" rx="3.6" ry="2.4" fill="#FFFDF7" stroke="#46372A" stroke-width="1.85" />
        <!-- Head with worried brows & sweat drop -->
        <g class="pet-head">
          <path
            d="M20.5 17 C14.5 19 12.5 25.5 15 29.8 C17 31.8 21 29.5 22 24"
            fill="#F3DFC1"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
          <path
            d="M40.5 17 C46.5 19 48.5 25.5 46 29.8 C44 31.8 40 29.5 39 24"
            fill="#F3DFC1"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
          <ellipse cx="30.5" cy="19.5" rx="11.5" ry="10.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
          <!-- Worried tilted eyebrows -->
          <path d="M24 15 L28 16.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
          <path d="M37 15 L33 16.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
          <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
            <circle cx="26.3" cy="19" r="2.05" fill="#3E3024" />
            <circle cx="34.7" cy="19" r="2.05" fill="#3E3024" />
            <circle cx="25.7" cy="18.3" r="0.7" fill="#FFFDF7" />
            <circle cx="34.1" cy="18.3" r="0.7" fill="#FFFDF7" />
          </g>
          <path d="M29 21.1 C29 20.2 32 20.2 32 21.1 C32 22 30.5 22.8 30.5 22.8 C30.5 22.8 29 22 29 21.1 Z" fill="#3E3024" />
          <!-- Wavy worried mouth -->
          <path d="M27.4 24.8 Q29 23.4 30.5 24.8 Q32 26 33.6 24.6" stroke="#46372A" stroke-width="1.55" stroke-linecap="round" />
          <!-- Blue sweat drop -->
          <path
            d="M44.5 11.2 C44.5 11.2 47.4 14.8 47.4 16.6 C47.4 18.2 46.1 19.3 44.5 19.3 C42.9 19.3 41.6 18.2 41.6 16.6 C41.6 14.8 44.5 11.2 44.5 11.2 Z"
            fill="#6CC4FF"
            stroke="#3B7BB5"
            stroke-width="1.2"
          />
        </g>
      </g>
    {:else}
      <!-- Stand & Walk poses (side 3/4 view, legs grouped for walking gait!) -->
      <g class="pet-body-group">
        <!-- Back-layer legs (Group B) -->
        <g class="pet-leg-b" style="transform-origin: 21px 36px;">
          <rect x="18" y="36" width="5.2" height="10.5" rx="2.6" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        </g>
        <g class="pet-leg-b" style="transform-origin: 36px 36px;">
          <rect x="33.5" y="36" width="5.2" height="10.5" rx="2.6" fill="#F3DFC1" stroke="#46372A" stroke-width="1.85" />
        </g>
        <!-- Tail -->
        <g class="pet-tail" style="transform-origin: 15px 30px;">
          <path
            d="M15.5 31 C9 29.5 6.8 23.5 9.5 20 C11.4 17.8 14.4 19.8 13.6 22.6 C12.8 25.2 14.8 27.8 18 28.8"
            fill="#FFFDF7"
            stroke="#46372A"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <!-- Torso -->
        <rect x="14.5" y="25.5" width="26.5" height="14.5" rx="7.2" fill="#FFFDF7" stroke="#46372A" stroke-width="2" />
        <ellipse cx="22.5" cy="30.5" rx="4.5" ry="2.8" fill="#F3DFC1" opacity="0.75" />
        <!-- Collar -->
        <path d="M32 26.5 Q37.5 30 39.8 35" stroke="var(--accent, #ee8a9b)" stroke-width="2.5" stroke-linecap="round" />
        <!-- Front-layer legs (Group A) -->
        <g class="pet-leg-a" style="transform-origin: 17px 36px;">
          <rect x="14.5" y="36" width="5.4" height="11" rx="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
        </g>
        {#if isPatting}
          <!-- Raised playful paw patting right toward checkbox -->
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
        {:else}
          <g class="pet-leg-a" style="transform-origin: 39px 36px;">
            <rect x="36.2" y="36" width="5.4" height="11" rx="2.7" fill="#FFFDF7" stroke="#46372A" stroke-width="1.9" />
          </g>
        {/if}
        <!-- Head -->
        <g class="pet-head">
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
          <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
            <circle cx="37.2" cy="17.5" r="1.9" fill="#3E3024" />
            <circle cx="45.2" cy="17.5" r="1.9" fill="#3E3024" />
            <circle cx="36.6" cy="16.8" r="0.62" fill="#FFFDF7" />
            <circle cx="44.6" cy="16.8" r="0.62" fill="#FFFDF7" />
          </g>
          <ellipse cx="34.2" cy="20.7" rx="2.2" ry="1.2" fill="#F7B3C0" opacity="0.82" />
          <ellipse cx="48.2" cy="20.7" rx="2.2" ry="1.2" fill="#F7B3C0" opacity="0.82" />
          <path d="M40.3 19.5 C40.3 18.6 43.3 18.6 43.3 19.5 C43.3 20.4 41.8 21.2 41.8 21.2 C41.8 21.2 40.3 20.4 40.3 19.5 Z" fill="#3E3024" />
          <path d="M39.2 22.5 C40.1 23.6 41.2 23.2 41.8 22.2 C42.4 23.2 43.5 23.6 44.4 22.5" stroke="#46372A" stroke-width="1.5" stroke-linecap="round" />
        </g>
      </g>
    {/if}
  </svg>
{:else if species === 'cat'}
  <!-- Cloud Cat: 6 distinct poses (stand, walk, sit, sleep, happy, worried) -->
  <svg
    class="pet-svg"
    class:is-walking={isWalking}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    style={`--pet-walk-cycles:${walkCycles}`}
    viewBox="0 0 60 52"
    width={compact ? 42 : 52}
    height={compact ? 36 : 45}
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    <ellipse
      class="pet-shadow"
      cx="30"
      cy="48.5"
      rx={pose === 'sleep' ? 21 : pose === 'happy' ? 12 : 16}
      ry="2.6"
      fill="var(--text-primary, #354a66)"
      opacity={pose === 'happy' ? 0.08 : 0.13}
    />

    {#if pose === 'sleep'}
      <!-- Marshmallow cloud loaf sleeping kitten -->
      <g class="pet-body-group">
        <!-- Fluffy curled loaf body -->
        <path
          d="M11 43 C11 32 19 27 31 28 C42 29 49 34 49 42.5 C49 45.5 46.5 46.8 43 46.8 L16.5 46.8 C12.8 46.8 11 45.5 11 43 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <!-- Wrapped curled tail -->
        <path d="M16 44 C10 43 8 37.5 12 34.5 C15 32.2 18 35.5 16.2 38" stroke="#5A7DA6" stroke-width="2" stroke-linecap="round" />
        <!-- Resting cat head with ears -->
        <path
          d="M32 30.5 L30.5 23 L37.2 27 C40.2 26 44.8 26 47.5 27.4 L53.5 23.5 L52 31.2 C54.5 34.2 54.5 39.5 51.5 42.8 C48 46.2 35.5 46.2 32 42.8 C29 39.5 29.5 33.8 32 30.5 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <path d="M32.6 29 L32 25.5 L35.6 27.6 Z" fill="#FFD3DF" />
        <path d="M51 29.5 L51.8 26 L48.4 28 Z" fill="#FFD3DF" />
        <!-- Peaceful closed sleeping eyes -->
        <path d="M36.5 36.2 C37.8 37.9 40 37.9 41.2 36.2" stroke="#3A5372" stroke-width="1.65" stroke-linecap="round" />
        <path d="M44.5 36.2 C45.8 37.9 48 37.9 49.2 36.2" stroke="#3A5372" stroke-width="1.65" stroke-linecap="round" />
        <ellipse cx="35.6" cy="39.2" rx="2.3" ry="1.2" fill="#FFB8C9" opacity="0.85" />
        <ellipse cx="49.8" cy="39.2" rx="2.3" ry="1.2" fill="#FFB8C9" opacity="0.85" />
        <path d="M41.8 38.2 L44.2 38.2 L43 39.5 Z" fill="#F291AA" />
      </g>
    {:else if pose === 'sit'}
      <!-- Sitting cloud cat -->
      <g class="pet-body-group">
        <!-- Curled graceful tail -->
        <g class="pet-tail" style="transform-origin: 18px 42px;">
          <path
            d="M19 43 C11 43 7.5 36.5 10.5 31 C12.5 27.5 16.2 29.8 14.8 33.2 C13.8 35.8 16 38.8 20 39.6"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <!-- Soft rounded sitting body -->
        <path
          d="M19 44 C18 33.5 23 27 31 27 C39 27 43.5 33.5 42.5 44 C42.2 46.2 40 47 37.5 47 L24 47 C21.2 47 19.3 46 19 44 Z"
          fill="#FFFFFF"
          stroke="#5A7DA6"
          stroke-width="2"
          stroke-linejoin="round"
        />
        <ellipse cx="31" cy="39" rx="6" ry="5.5" fill="#E8F2FC" opacity="0.8" />
        <!-- Ribbon & bell -->
        <path d="M24.5 28.8 Q31 31.6 37.5 28.8" stroke="var(--accent, #6da7e8)" stroke-width="2.4" stroke-linecap="round" />
        <circle cx="31" cy="31.3" r="1.9" fill="#FFD97D" stroke="#5A7DA6" stroke-width="1.1" />
        <!-- Neat front paws -->
        <ellipse cx="27.8" cy="45.8" rx="3.4" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="34.6" cy="45.8" rx="3.4" ry="2.4" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <!-- Head with pointed ears -->
        <g class="pet-head">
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
            <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
              <circle cx="26.5" cy="19" r="1.9" fill="#3A5372" />
              <circle cx="35.5" cy="19" r="1.9" fill="#3A5372" />
              <circle cx="25.9" cy="18.3" r="0.65" fill="#FFFFFF" />
              <circle cx="34.9" cy="18.3" r="0.65" fill="#FFFFFF" />
            </g>
            <path d="M28.4 23.4 C29.4 24.4 30.4 24 31 22.9 C31.6 24 32.6 24.4 33.6 23.4" stroke="#5A7DA6" stroke-width="1.45" stroke-linecap="round" />
          {/if}
          <ellipse cx="22.8" cy="22" rx="2.4" ry="1.3" fill="#FFB8C9" opacity="0.85" />
          <ellipse cx="39.2" cy="22" rx="2.4" ry="1.3" fill="#FFB8C9" opacity="0.85" />
          <path d="M29.8 20.8 L32.2 20.8 L31 22.1 Z" fill="#F291AA" />
          <path d="M15 20 L19.8 20.8 M15 23 L19.8 22.6" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
          <path d="M47 20 L42.2 20.8 M47 23 L42.2 22.6" stroke="#7E9EC4" stroke-width="1.15" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'happy'}
      <!-- Happy springing kitten -->
      <g class="pet-body-group">
        <g class="pet-tail" style="transform-origin: 16px 31px;">
          <path
            d="M17 32 C9 29 7 21 11.5 17.5 C14.5 15.2 17.2 18.5 15 21.5 C13.5 23.5 15 27 18.5 29"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <ellipse cx="22.5" cy="40" rx="3.1" ry="4.2" transform="rotate(20 22.5 40)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="37.5" cy="40" rx="3.1" ry="4.2" transform="rotate(-20 37.5 40)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="30" cy="32.5" rx="11" ry="9" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="20.5" cy="26.8" rx="3" ry="4" transform="rotate(-38 20.5 26.8)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <ellipse cx="39.5" cy="26.8" rx="3" ry="4" transform="rotate(38 39.5 26.8)" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
        <path d="M23.5 26 Q30 28.8 36.5 26" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <g class="pet-head">
          <path
            d="M20.5 12.5 L18 5 L25.5 9.2 C28.5 8.2 31.5 8.2 34.5 9.2 L42 5 L39.5 12.5 C42.4 15.5 42.5 20.5 39.5 23.8 C36.5 27 23.5 27 20.5 23.8 C17.5 20.5 17.6 15.5 20.5 12.5 Z"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linejoin="round"
          />
          <path d="M21.2 11.2 L20.2 7.5 L24.2 9.8 Z" fill="#FFD3DF" />
          <path d="M38.8 11.2 L39.8 7.5 L35.8 9.8 Z" fill="#FFD3DF" />
          <path d="M23.8 16.5 C24.8 14.6 26.8 14.6 27.8 16.5" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <path d="M32.2 16.5 C33.2 14.6 35.2 14.6 36.2 16.5" stroke="#3A5372" stroke-width="1.8" stroke-linecap="round" />
          <ellipse cx="22.2" cy="19.2" rx="2.5" ry="1.4" fill="#FFB8C9" opacity="0.92" />
          <ellipse cx="37.8" cy="19.2" rx="2.5" ry="1.4" fill="#FFB8C9" opacity="0.92" />
          <path d="M28.8 18 L31.2 18 L30 19.3 Z" fill="#F291AA" />
          <path d="M27.2 20.6 C28.2 22 29.4 21.5 30 20.2 C30.6 21.5 31.8 22 32.8 20.6" stroke="#5A7DA6" stroke-width="1.5" stroke-linecap="round" />
        </g>
      </g>
    {:else if pose === 'worried'}
      <!-- Worried fluffed kitten -->
      <g class="pet-body-group">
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
          <!-- Slightly flattened worried ears -->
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
          <!-- Sweat drop -->
          <path
            d="M45 11.5 C45 11.5 47.8 15 47.8 16.8 C47.8 18.3 46.5 19.4 45 19.4 C43.5 19.4 42.2 18.3 42.2 16.8 C42.2 15 45 11.5 45 11.5 Z"
            fill="#6CC4FF"
            stroke="#3B7BB5"
            stroke-width="1.2"
          />
        </g>
      </g>
    {:else}
      <!-- Stand & Walk cloud cat (grouped legs for walking gait) -->
      <g class="pet-body-group">
        <!-- Back-layer legs (Group B) -->
        <g class="pet-leg-b" style="transform-origin: 21px 36px;">
          <rect x="18.2" y="36" width="4.8" height="10.5" rx="2.4" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
        </g>
        <g class="pet-leg-b" style="transform-origin: 35px 36px;">
          <rect x="33" y="36" width="4.8" height="10.5" rx="2.4" fill="#E8F2FC" stroke="#5A7DA6" stroke-width="1.8" />
        </g>
        <!-- Graceful S-curve cat tail -->
        <g class="pet-tail" style="transform-origin: 15px 30px;">
          <path
            d="M15.5 31 C9 29 7 21.5 10.5 17.5 C12.8 15 16.2 17.5 14.5 20.6 C13 23.2 14.5 27.5 18 28.8"
            fill="#FFFFFF"
            stroke="#5A7DA6"
            stroke-width="2"
            stroke-linecap="round"
          />
        </g>
        <!-- Cloud body -->
        <rect x="14.5" y="25.5" width="26.5" height="14" rx="7" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="2" />
        <ellipse cx="26" cy="35" rx="8" ry="3" fill="#E8F2FC" opacity="0.8" />
        <path d="M32 26.5 Q37.5 30 39.5 35" stroke="var(--accent, #6da7e8)" stroke-width="2.3" stroke-linecap="round" />
        <!-- Front-layer legs (Group A) -->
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
        {:else}
          <g class="pet-leg-a" style="transform-origin: 38px 36px;">
            <rect x="35.8" y="36" width="5" height="11" rx="2.5" fill="#FFFFFF" stroke="#5A7DA6" stroke-width="1.85" />
          </g>
        {/if}
        <!-- Head -->
        <g class="pet-head">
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
          <g class="pet-eyes" transform={`translate(${eyeX}, ${eyeY})`}>
            <circle cx="37.5" cy="18" r="1.85" fill="#3A5372" />
            <circle cx="45.5" cy="18" r="1.85" fill="#3A5372" />
            <circle cx="36.9" cy="17.3" r="0.6" fill="#FFFFFF" />
            <circle cx="44.9" cy="17.3" r="0.6" fill="#FFFFFF" />
          </g>
          <ellipse cx="34.4" cy="20.8" rx="2.1" ry="1.15" fill="#FFB8C9" opacity="0.85" />
          <ellipse cx="48.5" cy="20.8" rx="2.1" ry="1.15" fill="#FFB8C9" opacity="0.85" />
          <path d="M40.5 19.6 L42.9 19.6 L41.7 20.8 Z" fill="#F291AA" />
          <path d="M39.3 22 C40.2 23 41.2 22.6 41.7 21.7 C42.2 22.6 43.2 23 44.1 22" stroke="#5A7DA6" stroke-width="1.4" stroke-linecap="round" />
          <path d="M51 19 L55.5 19.6 M51 21.8 L55.5 21.5" stroke="#7E9EC4" stroke-width="1.1" stroke-linecap="round" />
        </g>
      </g>
    {/if}
  </svg>
{:else}
  <!-- Pixel Pet: 6 crisp pixel-art poses -->
  <svg
    class="pet-svg pet-pixel-svg"
    class:is-walking={isWalking}
    class:is-wagging={isWagging}
    class:is-perking={isPerking}
    class:is-patting={isPatting}
    class:is-worried-shake={isWorriedShake}
    style={`--pet-walk-cycles:${walkCycles}`}
    viewBox="0 0 28 24"
    width={compact ? 42 : 52}
    height={compact ? 36 : 45}
    shape-rendering="crispEdges"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    <!-- Pixel shadow -->
    <rect
      x={pose === 'sleep' ? 5 : 7}
      y="22"
      width={pose === 'sleep' ? 18 : 14}
      height="2"
      fill="var(--text-primary, #344640)"
      opacity={pose === 'happy' ? 0.08 : 0.16}
    />

    {#if pose === 'sleep'}
      <!-- Squished cozy sleeping pixel mochi -->
      <g class="pet-body-group">
        <!-- Drooped sprout -->
        <rect x="13" y="9" width="2" height="2" fill="#3FA877" />
        <rect x="15" y="8" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="9" width="3" height="2" fill="#63D29E" />
        <!-- Wide flat outline -->
        <rect x="7" y="11" width="14" height="2" fill="#344640" />
        <rect x="5" y="13" width="2" height="2" fill="#344640" />
        <rect x="21" y="13" width="2" height="2" fill="#344640" />
        <rect x="4" y="15" width="2" height="5" fill="#344640" />
        <rect x="22" y="15" width="2" height="5" fill="#344640" />
        <rect x="6" y="20" width="16" height="2" fill="#344640" />
        <!-- Body fill -->
        <rect x="7" y="13" width="14" height="7" fill="#FFFDF7" />
        <rect x="6" y="15" width="16" height="5" fill="#FFFDF7" />
        <rect x="7" y="18" width="14" height="2" fill="#DDF5E8" />
        <!-- Closed pixel sleeping eyes -->
        <rect x="9" y="16" width="3" height="1" fill="#24342F" />
        <rect x="16" y="16" width="3" height="1" fill="#24342F" />
        <rect x="7" y="17" width="2" height="1" fill="#FF84AA" />
        <rect x="19" y="17" width="2" height="1" fill="#FF84AA" />
      </g>
    {:else if pose === 'sit'}
      <!-- Plump seated pixel mochi -->
      <g class="pet-body-group">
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
          <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
            <rect x="10" y="12" width="2" height="2" fill="#24342F" />
            <rect x="16" y="12" width="2" height="2" fill="#24342F" />
          </g>
          <rect x="13" y="14" width="2" height="1" fill="#344640" />
        {/if}
        <rect x="8" y="14" width="2" height="1" fill="#FF84AA" />
        <rect x="18" y="14" width="2" height="1" fill="#FF84AA" />
        <!-- Tucked seated pink pixel paws -->
        <rect x="9" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="16" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else if pose === 'happy'}
      <!-- Joyful leaping pixel mochi -->
      <g class="pet-body-group">
        <!-- Sparkle pixels -->
        <rect x="5" y="4" width="2" height="2" fill="var(--accent, #ff5d8f)" />
        <rect x="21" y="3" width="2" height="2" fill="#FFD166" />
        <g class="pet-ear-l" style="transform-origin: 14px 4px;">
          <rect x="13" y="1" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="1" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="1" width="3" height="2" fill="#63D29E" />
        </g>
        <!-- Raised nub arms -->
        <rect x="4" y="9" width="2" height="3" fill="#FFFDF7" />
        <rect x="4" y="8" width="2" height="1" fill="#344640" />
        <rect x="22" y="9" width="2" height="3" fill="#FFFDF7" />
        <rect x="22" y="8" width="2" height="1" fill="#344640" />
        <!-- Lifted body -->
        <rect x="9" y="4" width="10" height="2" fill="#344640" />
        <rect x="7" y="6" width="2" height="2" fill="#344640" />
        <rect x="19" y="6" width="2" height="2" fill="#344640" />
        <rect x="6" y="8" width="2" height="8" fill="#344640" />
        <rect x="20" y="8" width="2" height="8" fill="#344640" />
        <rect x="8" y="16" width="12" height="2" fill="#344640" />
        <rect x="9" y="6" width="10" height="10" fill="#FFFDF7" />
        <rect x="8" y="8" width="12" height="8" fill="#FFFDF7" />
        <rect x="9" y="14" width="10" height="2" fill="#DDF5E8" />
        <!-- Happy ^ ^ pixel eyes -->
        <rect x="10" y="10" width="1" height="1" fill="#24342F" />
        <rect x="11" y="9" width="1" height="1" fill="#24342F" />
        <rect x="12" y="10" width="1" height="1" fill="#24342F" />
        <rect x="15" y="10" width="1" height="1" fill="#24342F" />
        <rect x="16" y="9" width="1" height="1" fill="#24342F" />
        <rect x="17" y="10" width="1" height="1" fill="#24342F" />
        <rect x="8" y="12" width="2" height="1" fill="#FF84AA" />
        <rect x="18" y="12" width="2" height="1" fill="#FF84AA" />
        <rect x="13" y="12" width="2" height="2" fill="#FF7EA7" />
        <!-- Kicking feet -->
        <rect x="8" y="18" width="3" height="2" fill="#FF7EA7" />
        <rect x="17" y="18" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else if pose === 'worried'}
      <!-- Worried pixel mochi with pixel sweat drop -->
      <g class="pet-body-group">
        <!-- Pixel sweat drop -->
        <rect x="23" y="5" width="2" height="1" fill="#5BC0FF" />
        <rect x="22" y="6" width="3" height="3" fill="#5BC0FF" />
        <rect x="23" y="9" width="2" height="1" fill="#3B82C4" />
        <!-- Sprout -->
        <rect x="13" y="2" width="2" height="3" fill="#3FA877" />
        <rect x="15" y="3" width="3" height="2" fill="#63D29E" />
        <rect x="10" y="3" width="3" height="2" fill="#63D29E" />
        <!-- Outline & body -->
        <rect x="9" y="5" width="10" height="2" fill="#344640" />
        <rect x="7" y="7" width="2" height="2" fill="#344640" />
        <rect x="19" y="7" width="2" height="2" fill="#344640" />
        <rect x="6" y="9" width="2" height="9" fill="#344640" />
        <rect x="20" y="9" width="2" height="9" fill="#344640" />
        <rect x="8" y="18" width="12" height="2" fill="#344640" />
        <rect x="9" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="8" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="9" y="16" width="10" height="2" fill="#DDF5E8" />
        <!-- Worried brows & wide eyes -->
        <rect x="9" y="9" width="2" height="1" fill="#344640" />
        <rect x="17" y="9" width="2" height="1" fill="#344640" />
        <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
          <rect x="10" y="11" width="2" height="2" fill="#24342F" />
          <rect x="16" y="11" width="2" height="2" fill="#24342F" />
        </g>
        <!-- Worried open pixel mouth -->
        <rect x="13" y="14" width="2" height="2" fill="#344640" />
        <rect x="9" y="20" width="3" height="2" fill="#FF7EA7" />
        <rect x="16" y="20" width="3" height="2" fill="#FF7EA7" />
      </g>
    {:else}
      <!-- Stand & Walk pixel mochi (grouped pixel feet for stride gait!) -->
      <g class="pet-body-group">
        <g class="pet-ear-l" style="transform-origin: 14px 5px;">
          <rect x="13" y="2" width="2" height="3" fill="#3FA877" />
          <rect x="15" y="2" width="3" height="2" fill="#63D29E" />
          <rect x="10" y="3" width="3" height="2" fill="#63D29E" />
        </g>
        <!-- Tiny pixel tail wag -->
        <g class="pet-tail" style="transform-origin: 7px 15px;">
          <rect x="4" y="14" width="2" height="2" fill="#FFFDF7" />
          <rect x="3" y="13" width="2" height="1" fill="#344640" />
          <rect x="3" y="16" width="2" height="1" fill="#344640" />
        </g>
        <!-- Body -->
        <rect x="9" y="5" width="10" height="2" fill="#344640" />
        <rect x="7" y="7" width="2" height="2" fill="#344640" />
        <rect x="19" y="7" width="2" height="2" fill="#344640" />
        <rect x="6" y="9" width="2" height="9" fill="#344640" />
        <rect x="20" y="9" width="2" height="9" fill="#344640" />
        <rect x="8" y="18" width="12" height="2" fill="#344640" />
        <rect x="9" y="7" width="10" height="11" fill="#FFFDF7" />
        <rect x="8" y="9" width="12" height="9" fill="#FFFDF7" />
        <rect x="9" y="16" width="10" height="2" fill="#DDF5E8" />
        <!-- Eyes & rosy cheeks -->
        <g class="pet-eyes" transform={`translate(${pxEyeX}, ${pxEyeY})`}>
          <rect x="10" y="11" width="2" height="2" fill="#24342F" />
          <rect x="16" y="11" width="2" height="2" fill="#24342F" />
        </g>
        <rect x="8" y="13" width="2" height="1" fill="#FF84AA" />
        <rect x="18" y="13" width="2" height="1" fill="#FF84AA" />
        <rect x="13" y="13" width="2" height="1" fill="#344640" />
        <!-- Playful pixel pat paw -->
        {#if isPatting}
          <g class="pet-pat-paw" style="transform-origin: 21px 14px;">
            <rect x="21" y="13" width="5" height="2" fill="#FFFDF7" />
            <rect x="21" y="12" width="5" height="1" fill="#344640" />
            <rect x="21" y="15" width="5" height="1" fill="#344640" />
            <rect x="26" y="13" width="1" height="2" fill="#FF7EA7" />
          </g>
        {/if}
        <!-- Grouped pixel feet -->
        <g class="pet-leg-a" style="transform-origin: 10.5px 19px;">
          <rect x="9" y="19" width="3" height="3" fill="#FF7EA7" />
          <rect x="9" y="21" width="3" height="1" fill="#344640" />
        </g>
        <g class="pet-leg-b" style="transform-origin: 17.5px 19px;">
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

  /* Finite-count walking gait animations */
  .pet-svg.is-walking .pet-leg-a {
    animation: zm-pet-leg-a 320ms ease-in-out var(--pet-walk-cycles, 8);
  }

  .pet-svg.is-walking .pet-leg-b {
    animation: zm-pet-leg-b 320ms ease-in-out var(--pet-walk-cycles, 8);
  }

  .pet-svg.is-walking .pet-body-group {
    animation: zm-pet-walk-bob 320ms ease-in-out var(--pet-walk-cycles, 8);
  }

  .pet-svg.is-walking .pet-tail {
    animation: zm-pet-tail-wag 420ms ease-in-out var(--pet-walk-cycles, 6);
  }

  /* Excited tail wag & ear perk (finite) */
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

  /* Playful paw patting gesture (finite) */
  .pet-svg.is-patting .pet-pat-paw {
    animation: zm-pet-paw-pat 320ms ease-in-out 3;
  }

  .pet-svg.is-patting .pet-tail {
    animation: zm-pet-tail-wag 280ms ease-in-out 3;
  }

  /* Brief worried tremble (finite, then holds still) */
  .pet-svg.is-worried-shake .pet-body-group {
    animation: zm-pet-worried-shake 220ms ease-in-out 3;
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

  @media (prefers-reduced-motion: reduce) {
    .pet-eyes {
      transition: none;
    }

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
    .pet-svg.is-worried-shake .pet-body-group {
      animation: none;
    }
  }
</style>
