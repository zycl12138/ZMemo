<script lang="ts">
  import { onMount } from 'svelte';
  import type { PetAnim, PetPose } from '../species';
  import {
    IDLE_SECONDS,
    SETTLE_SECONDS,
    idleMotionAt,
    isContinuous,
    motionAt,
    resolveClip,
    type IdleKind,
    type SceneInput
  } from './clips';
  import { drawClip, loadClip, type LoadedClip } from './renderer';

  interface Props {
    pose: PetPose;
    anim: PetAnim;
    width: number;
    height: number;
    /** Host window is dormant: hold a still photo, run no frames and no timers. */
    paused?: boolean;
    peek?: boolean;
  }

  let { pose, anim, width, height, paused = false, peek = false }: Props = $props();

  // The photo canvas is 1.3x the sprite box so a raised tail or paw is never cut off.
  const OVERSCAN = 1.3;
  const FRAME_MS = 1000 / 24;

  let canvas: HTMLCanvasElement | null = $state(null);
  const scene = $derived<SceneInput>({ pose, anim, peek });
  const clipId = $derived(resolveClip(scene));
  const showBall = $derived(anim === 'push-ball' && clipId === 'lick');

  let loaded: LoadedClip | null = null;
  let raf = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let run = 0;
  let reducedMotion = false;

  function stop(): void {
    run += 1;
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  }

  function play(current: SceneInput, idle: IdleKind | null): void {
    if (!canvas || !loaded) return;
    const id = resolveClip(current);
    const token = run;
    const target = canvas;
    const photo = loaded;
    const length = idle ? IDLE_SECONDS[idle] : SETTLE_SECONDS;
    const endless = !idle && isContinuous(current);

    const render = (t: number): boolean =>
      drawClip(target, photo, idle ? idleMotionAt(current, id, idle, t) : motionAt(current, id, t));

    if (reducedMotion) {
      render(length);
      return;
    }
    // Slow breathing needs only half the frames. Sleep between frames instead of waking every vsync.
    const gap = (idle === 'breathe' ? FRAME_MS * 2 : FRAME_MS) - 10;
    let start = 0;
    const tick = (now: number): void => {
      if (token !== run) return;
      if (!start) start = now;
      const elapsed = now - start;
      raf = 0;
      const t = elapsed / 1000;
      const animated = render(endless ? t : Math.min(t, length));
      // A still fallback photo never changes, so do not keep redrawing it.
      if (!animated) return;
      if (!endless && t >= length) {
        scheduleIdle(current);
        return;
      }
      timer = setTimeout(() => {
        if (token === run) raf = requestAnimationFrame(tick);
      }, gap);
    };
    raf = requestAnimationFrame(tick);
  }

  /** Between settles the loop is fully stopped; one timer wakes it for a blink or a tail flick. */
  function scheduleIdle(current: SceneInput): void {
    if (document.hidden || paused) return;
    const asleep = current.pose === 'sleep';
    const token = run;
    timer = setTimeout(
      () => {
        if (token !== run || document.hidden) return;
        const roll = Math.random();
        play(current, asleep ? 'breathe' : roll < 0.5 ? 'blink' : roll < 0.75 ? 'ear' : 'tail');
      },
      asleep ? 8000 : 4500 + Math.random() * 6500
    );
  }

  async function restart(current: SceneInput): Promise<void> {
    stop();
    const token = run;
    try {
      const next = await loadClip(resolveClip(current));
      if (token !== run) return;
      loaded = next;
      if (!document.hidden && !paused) play(current, null);
      else drawStill(current);
    } catch (err) {
      console.error('[ZMemo] xiaoman photo failed to load:', err);
    }
  }

  function drawStill(current: SceneInput): void {
    if (canvas && loaded) drawClip(canvas, loaded, motionAt(current, resolveClip(current), SETTLE_SECONDS));
  }

  $effect(() => {
    const current = scene;
    const el = canvas;
    void paused; // going dormant or waking up restarts the scene
    if (!el) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.round(width * OVERSCAN * dpr);
    const h = Math.round(height * OVERSCAN * dpr);
    if (el.width !== w || el.height !== h) {
      el.width = w;
      el.height = h;
    }
    void restart(current);
    return stop;
  });

  onMount(() => {
    const media = window.matchMedia('(prefers-reduced-motion: reduce)');
    reducedMotion = media.matches;
    const onMedia = (): void => {
      reducedMotion = media.matches;
      void restart(scene);
    };
    const onVisibility = (): void => {
      if (document.hidden) stop();
      else void restart(scene);
    };
    media.addEventListener('change', onMedia);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      media.removeEventListener('change', onMedia);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  });
</script>

<span class="xiaoman" style={`width:${width}px;height:${height}px;`} data-clip={clipId} aria-hidden="true">
  <canvas
    bind:this={canvas}
    style={`width:${width * OVERSCAN}px;height:${height * OVERSCAN}px;left:${(-width * (OVERSCAN - 1)) / 2}px;`}
  ></canvas>
  {#if showBall}
    <svg class="yarn" viewBox="0 0 20 20" width={width * 0.17} height={width * 0.17}>
      <circle cx="10" cy="10" r="9" fill="#d9788a" />
      <path
        d="M2.5 7 C7 4 13 4 17.5 7 M1.6 11 C7 7.5 13 7.5 18.4 11 M3.5 15 C8 11.5 12 11.5 16.5 15 M6 2.2 C4 8 5 14 9 18.6 M13 1.8 C16 7 15.5 13 12 18.6"
        fill="none"
        stroke="#f3b9c3"
        stroke-width="1.1"
        stroke-linecap="round"
      />
    </svg>
  {/if}
</span>

<style>
  .xiaoman {
    position: relative;
    display: block;
    flex: none;
  }

  canvas {
    position: absolute;
    bottom: 0;
    max-width: none;
    pointer-events: none;
  }

  .xiaoman[data-clip='peek'] canvas {
    -webkit-mask-image: linear-gradient(to top, transparent 2%, #000 17%);
    mask-image: linear-gradient(to top, transparent 2%, #000 17%);
  }

  .yarn {
    position: absolute;
    right: -4%;
    bottom: 1%;
    pointer-events: none;
    animation: xiaoman-yarn 1.9s ease-out both;
  }

  @keyframes xiaoman-yarn {
    0%,
    24% {
      transform: translateX(0) rotate(0);
      opacity: 1;
    }
    85% {
      transform: translateX(150%) rotate(420deg);
      opacity: 1;
    }
    100% {
      transform: translateX(165%) rotate(450deg);
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .yarn {
      animation: none;
    }
  }
</style>
