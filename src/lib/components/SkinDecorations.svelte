<script lang="ts">
  import { hasActivePet } from '../pet/active.svelte';
  import { CLOUD_CAT_SVG, WASHI_TAPE_SVG } from '../skins/mascots';
  import type { ConcreteSkinId } from '../skins/types';

  interface Props {
    skinId: ConcreteSkinId;
    customStickerDataUrl?: string | null;
    customStickerLabel?: string | null;
    compact?: boolean;
    hideMascot?: boolean;
  }

  let {
    skinId,
    customStickerDataUrl = null,
    customStickerLabel = null,
    compact = false,
    hideMascot = false
  }: Props = $props();

  const petActive = $derived(hideMascot || hasActivePet());
</script>

<!-- Aurora Glass drifting mesh & mouse spotlight -->
{#if skinId === 'aurora-glass'}
  <div class="aurora-layer" aria-hidden="true">
    <div class="aurora-veil"></div>
    <div class="aurora-orb aurora-orb-a"></div>
    <div class="aurora-orb aurora-orb-b"></div>
    <div class="aurora-spotlight"></div>
  </div>
{/if}

<!-- Strawberry Journal diagonal translucent Washi Tape -->
{#if skinId === 'strawberry-journal'}
  <div class="washi-tape-wrap" class:is-compact={compact} aria-hidden="true">
    {@html WASHI_TAPE_SVG}
  </div>
{/if}

<!-- Craft Paper folded-corner triangle shadow -->
{#if skinId === 'craft-paper'}
  <div class="craft-fold-corner" aria-hidden="true"></div>
{/if}

<!-- Cloud Cat napping kitten peeking from bottom-right corner -->
{#if skinId === 'cloud-cat' && !customStickerDataUrl && !petActive}
  <div class="cloud-cat-corner" class:is-compact={compact} aria-hidden="true">
    {@html CLOUD_CAT_SVG}
  </div>
{/if}

<!-- Custom Corner Sticker Companion Badge -->
{#if customStickerDataUrl}
  <div
    class="custom-sticker-badge"
    class:is-compact={compact}
    title={customStickerLabel || '我的桌面萌物'}
  >
    <img src={customStickerDataUrl} alt={customStickerLabel || '贴纸'} draggable="false" />
    {#if customStickerLabel && !compact}
      <span class="custom-sticker-label">{customStickerLabel}</span>
    {/if}
  </div>
{/if}

<style>
  .aurora-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    z-index: 0;
  }

  .aurora-veil {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      130deg,
      rgba(45, 212, 191, 0.14) 0%,
      rgba(56, 189, 248, 0.08) 38%,
      rgba(139, 92, 246, 0.13) 74%,
      rgba(236, 72, 153, 0.06) 100%
    );
  }

  .aurora-orb {
    position: absolute;
    border-radius: 50%;
    filter: blur(34px);
    opacity: 0.62;
    will-change: transform;
  }

  .aurora-orb-a {
    width: 260px;
    height: 210px;
    top: -42px;
    left: -26px;
    background: radial-gradient(
      ellipse at 45% 45%,
      rgba(45, 212, 191, 0.85) 0%,
      rgba(56, 189, 248, 0.48) 44%,
      rgba(99, 102, 241, 0.22) 70%,
      transparent 84%
    );
    animation: zm-aurora-drift-a 16s ease-in-out infinite;
  }

  .aurora-orb-b {
    width: 270px;
    height: 230px;
    top: 30%;
    right: -54px;
    background: radial-gradient(
      ellipse at 50% 50%,
      rgba(167, 139, 250, 0.78) 0%,
      rgba(192, 132, 252, 0.42) 45%,
      rgba(236, 72, 153, 0.2) 70%,
      transparent 84%
    );
    animation: zm-aurora-drift-b 20s ease-in-out infinite;
  }

  .aurora-spotlight {
    position: absolute;
    inset: 0;
    background: radial-gradient(
      180px circle at var(--mx, 50%) var(--my, 28%),
      rgba(165, 243, 252, 0.18),
      transparent 72%
    );
    opacity: 0.9;
  }

  @media (prefers-reduced-motion: reduce) {
    .aurora-orb-a,
    .aurora-orb-b {
      animation: none;
    }
  }

  .washi-tape-wrap {
    position: absolute;
    top: -5px;
    left: 50%;
    transform: translateX(-50%) rotate(-1.5deg);
    pointer-events: none;
    z-index: 4;
    opacity: 0.92;
    filter: drop-shadow(0 1px 2px rgba(206, 118, 145, 0.16));
  }

  .washi-tape-wrap.is-compact {
    top: -5px;
    transform: translateX(-50%) rotate(-1.2deg) scale(0.8);
  }

  .craft-fold-corner {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 22px;
    height: 22px;
    pointer-events: none;
    z-index: 0;
    background: linear-gradient(
      135deg,
      rgba(220, 198, 162, 0.96) 0%,
      rgba(195, 167, 126, 0.96) 49%,
      rgba(90, 64, 38, 0.16) 50%,
      rgba(90, 64, 38, 0.05) 100%
    );
    border-top-left-radius: 4px;
    box-shadow: -2px -2px 5px rgba(74, 52, 30, 0.14);
  }

  .cloud-cat-corner {
    position: absolute;
    right: 10px;
    bottom: 36px;
    pointer-events: none;
    z-index: 1;
    opacity: 0.9;
  }

  .cloud-cat-corner.is-compact {
    transform: scale(0.74);
    transform-origin: bottom right;
    right: 4px;
    bottom: 2px;
    opacity: 0.78;
  }

  :global(.cloud-cat-zzz) {
    animation: zm-cat-zzz 3.2s ease-in-out infinite;
  }

  :global(.cloud-cat-zzz-sm) {
    animation: zm-cat-zzz 3.2s ease-in-out 0.6s infinite;
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.cloud-cat-zzz),
    :global(.cloud-cat-zzz-sm) {
      animation: none;
    }
  }

  .custom-sticker-badge {
    position: absolute;
    right: 10px;
    bottom: 10px;
    z-index: 4;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    pointer-events: none;
  }

  .custom-sticker-badge img {
    width: 48px;
    height: 48px;
    object-fit: contain;
    border-radius: 10px;
    filter: drop-shadow(0 3px 6px rgba(0, 0, 0, 0.16));
  }

  .custom-sticker-badge.is-compact {
    right: 6px;
    bottom: 6px;
  }

  .custom-sticker-badge.is-compact img {
    width: 34px;
    height: 34px;
  }

  .custom-sticker-label {
    font-size: 10px;
    line-height: 1.2;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--bg-popover);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
    max-width: 84px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
