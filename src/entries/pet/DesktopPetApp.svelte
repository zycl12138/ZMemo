<script lang="ts">
  import {
    getDesktopPetState,
    getSettings,
    isTauriRuntime,
    onDesktopPetState,
    onPetSignal,
    onSettingsChanged,
    petDragEnd,
    petDragMove,
    petDragStart,
    petSetChaseCursor,
    petTriggerAction,
    updateSettings
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    DesktopPetStateDto,
    PetId,
    PetSignalEvent,
    UnlistenFn
  } from '../../lib/ipc/types';
  import PetSprite from '../../lib/pet/PetSprite.svelte';
  import {
    normalizePetAnim,
    resolvePetSpecies,
    type PetAnim,
    type PetPose,
    type PetSpecies
  } from '../../lib/pet/species';
  import { applySkinAttributes, resolveSkinId } from '../../lib/skins/registry';

  const STAGE_SIZE = 156;
  const STROKE_TRIGGER_PX = 24;
  const SPECIES_CYCLE: readonly PetSpecies[] = ['puppy', 'cat', 'pixel'];

  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';

  let settings = $state<AppSettingsDto>({
    skinId: 'auto',
    resolvedPlatform: 'macos',
    dockSide: 'right',
    hoverExpandDelayMs: 180,
    leaveCollapseDelayMs: 450,
    autoArchiveDoneHours: 24,
    globalShortcut: 'Alt+Space',
    soundEnabled: false,
    contentProtected: false,
    showInDockOrTaskbar: true,
    customStickerDataUrl: null,
    customStickerLabel: null,
    onboardingDone: true,
    petId: 'auto',
    petInteractive: true,
    petMode: 'desktop',
    petMischiefEnabled: true
  });

  let petState = $state<DesktopPetStateDto>({
    x: 0,
    y: 0,
    facing: 'right',
    surface: 'floor',
    pose: 'sit',
    anim: 'none',
    chasingCursor: false,
    sleeping: false,
    bubbleText: null,
    ballActive: false,
    ballX: 78,
    ballY: 120,
    mood: 'cozy',
    affection: 20,
    bubbleKind: 'chat',
    anchoredZmemoType: null
  });

  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  let menuOpen = $state(false);
  let isDragging = $state(false);
  let dangleTilt = $state(0);
  let showHearts = $state(false);
  let heartsKey = $state(0);
  let localTypingActive = $state(false);
  let localPerkActive = $state(false);

  let actorEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);

  // Non-reactive timers & rAF handles
  let dragRaf: number | null = null;
  let clickDisambigTimer: ReturnType<typeof setTimeout> | null = null;
  let heartTimer: ReturnType<typeof setTimeout> | null = null;
  let typingTimer: ReturnType<typeof setTimeout> | null = null;
  let perkTimer: ReturnType<typeof setTimeout> | null = null;

  let pointerDownActive = false;
  let pointerIdActive = -1;
  let downClientX = 0;
  let downClientY = 0;
  let lastDragClientX = 0;
  let didDragThisPointer = false;

  // Head-stroke petting state
  let strokeLastX: number | null = null;
  let strokeDir: -1 | 0 | 1 = 0;
  let strokeSegDist = 0;
  let strokeTotalDist = 0;
  let strokeReversals = 0;
  let strokeWindowStart = 0;
  let lastPettedSentAt = 0;

  const resolvedSkin = $derived(resolveSkinId(settings.skinId, settings.resolvedPlatform));
  const species = $derived.by((): PetSpecies | null => {
    if (settings.petId === 'none') return null;
    return resolvePetSpecies(settings.petId, resolvedSkin) ?? 'puppy';
  });

  const isSleeping = $derived((petState.sleeping && !isDragging && !menuOpen) || docHidden);
  const isClimbLeft = $derived(petState.surface === 'climb-left');
  const isClimbRight = $derived(petState.surface === 'climb-right');
  const isClimbingSurface = $derived(isClimbLeft || isClimbRight);

  const effectivePose = $derived.by((): PetPose => {
    if (isDragging) return 'dangle';
    if (isClimbingSurface) return 'climb';
    if (petState.surface === 'air') return 'fall';
    if (localTypingActive && (petState.pose === 'sit' || petState.pose === 'stand')) {
      return 'sit';
    }
    return petState.pose;
  });

  const effectiveAnim = $derived.by((): PetAnim => {
    if (isDragging) return 'dangle';
    if (isClimbingSurface) return 'climb';
    const backendAnim = normalizePetAnim(petState.anim);
    if (backendAnim !== 'none') return backendAnim;
    if (localTypingActive) return 'type';
    if (localPerkActive) return 'perk';
    return 'none';
  });

  const facingLeft = $derived.by(() => {
    if (isClimbLeft) return true;
    if (isClimbRight) return false;
    return petState.facing === 'left';
  });

  const clampedBallX = $derived(Math.max(10, Math.min(STAGE_SIZE - 18, Math.round(petState.ballX))));
  const clampedBallY = $derived(Math.max(10, Math.min(STAGE_SIZE - 18, Math.round(petState.ballY))));

  function clearTransientTimers(): void {
    if (dragRaf !== null) {
      cancelAnimationFrame(dragRaf);
      dragRaf = null;
    }
    if (clickDisambigTimer !== null) {
      clearTimeout(clickDisambigTimer);
      clickDisambigTimer = null;
    }
    if (heartTimer !== null) {
      clearTimeout(heartTimer);
      heartTimer = null;
    }
    if (typingTimer !== null) {
      clearTimeout(typingTimer);
      typingTimer = null;
    }
    if (perkTimer !== null) {
      clearTimeout(perkTimer);
      perkTimer = null;
    }
  }

  function triggerHearts(): void {
    if (isSleeping) return;
    if (heartTimer !== null) clearTimeout(heartTimer);
    showHearts = true;
    heartsKey += 1;
    heartTimer = setTimeout(() => {
      heartTimer = null;
      showHearts = false;
    }, 1000);
  }

  function handleIncomingSignal(evt: PetSignalEvent): void {
    if (docHidden || isDragging) return;
    if (evt.signal === 'typing') {
      localTypingActive = true;
      if (typingTimer !== null) clearTimeout(typingTimer);
      typingTimer = setTimeout(() => {
        typingTimer = null;
        localTypingActive = false;
      }, 380);
    } else if (
      evt.signal === 'note-completed' ||
      evt.signal === 'all-done' ||
      evt.signal === 'celebrate'
    ) {
      triggerHearts();
    } else if (evt.signal === 'note-added') {
      localPerkActive = true;
      if (perkTimer !== null) clearTimeout(perkTimer);
      perkTimer = setTimeout(() => {
        perkTimer = null;
        localPerkActive = false;
      }, 850);
    }
  }

  // Sync skin & zero-CPU sleep attributes onto <html>
  $effect(() => {
    if (typeof document === 'undefined') return;
    applySkinAttributes(document.documentElement, {
      skinId: resolvedSkin,
      sleeping: isSleeping,
      runtime: runtimeKind
    });
    if (isSleeping) {
      clearTransientTimers();
      localTypingActive = false;
      localPerkActive = false;
      showHearts = false;
    }
  });

  // Bootstrap state & subscribe to Tauri events
  $effect(() => {
    let active = true;
    const unlisteners: UnlistenFn[] = [];

    const onVisibility = (): void => {
      docHidden = document.hidden;
      if (document.hidden) {
        menuOpen = false;
      }
    };
    const onBlur = (): void => {
      menuOpen = false;
    };
    document.addEventListener('visibilitychange', onVisibility);
    window.addEventListener('blur', onBlur);

    void (async () => {
      try {
        const [initialSettings, initialPetState] = await Promise.all([
          getSettings(),
          getDesktopPetState()
        ]);
        if (!active) return;
        settings = initialSettings;
        petState = initialPetState;

        const u1 = await onDesktopPetState((nextState) => {
          if (nextState.pose === 'petted' && petState.pose !== 'petted') {
            triggerHearts();
          }
          petState = nextState;
        });
        const u2 = await onSettingsChanged((nextSettings) => {
          settings = nextSettings;
        });
        const u3 = await onPetSignal((evt) => {
          handleIncomingSignal(evt);
        });

        if (!active) {
          u1();
          u2();
          u3();
        } else {
          unlisteners.push(u1, u2, u3);
        }
      } catch (err) {
        console.error('[ZMemo] desktop-pet init failed:', err);
      }
    })();

    return () => {
      active = false;
      document.removeEventListener('visibilitychange', onVisibility);
      window.removeEventListener('blur', onBlur);
      unlisteners.forEach((fn) => fn());
      clearTransientTimers();
    };
  });

  function clampAnchor(v: number): number {
    return Math.max(0, Math.min(STAGE_SIZE, Math.round(v)));
  }

  function handleActorPointerDown(event: PointerEvent): void {
    if (event.button !== 0) return;
    if (menuOpen) {
      menuOpen = false;
      return;
    }

    pointerDownActive = true;
    pointerIdActive = event.pointerId;
    didDragThisPointer = false;
    downClientX = event.clientX;
    downClientY = event.clientY;
    lastDragClientX = event.clientX;

    try {
      actorEl?.setPointerCapture(event.pointerId);
    } catch {
      // Ignore synthetic capture errors
    }
  }

  function handleActorPointerMove(event: PointerEvent): void {
    // 1. Cross-screen Shimeji drag streaming via rAF
    if (pointerDownActive && event.pointerId === pointerIdActive) {
      const dx = event.clientX - downClientX;
      const dy = event.clientY - downClientY;

      if (!isDragging && Math.hypot(dx, dy) > 4) {
        isDragging = true;
        didDragThisPointer = true;
        if (clickDisambigTimer !== null) {
          clearTimeout(clickDisambigTimer);
          clickDisambigTimer = null;
        }
        const anchorX = clampAnchor(downClientX);
        const anchorY = clampAnchor(downClientY);
        void petDragStart(anchorX, anchorY)
          .then((nextState) => {
            petState = nextState;
          })
          .catch(() => {});
      }

      if (isDragging) {
        const moveDx = event.clientX - lastDragClientX;
        lastDragClientX = event.clientX;
        if (Math.abs(moveDx) > 0.5) {
          dangleTilt = Math.max(-24, Math.min(24, Number((-moveDx * 1.4).toFixed(1))));
        }

        if (dragRaf === null) {
          dragRaf = requestAnimationFrame(() => {
            dragRaf = null;
            if (!isDragging) return;
            void petDragMove().catch(() => {});
          });
        }
      }
      return;
    }

    // 2. Head-stroke petting without button pressed
    if (event.buttons === 0 && !isDragging && !menuOpen && settings.petInteractive) {
      const now = performance.now();
      if (now - strokeWindowStart > 950 || strokeLastX === null) {
        strokeWindowStart = now;
        strokeLastX = event.clientX;
        strokeDir = 0;
        strokeSegDist = 0;
        strokeTotalDist = 0;
        strokeReversals = 0;
        return;
      }

      const delta = event.clientX - strokeLastX;
      strokeLastX = event.clientX;
      if (Math.abs(delta) < 1.2) return;

      const curDir: -1 | 1 = delta > 0 ? 1 : -1;
      if (strokeDir !== 0 && curDir !== strokeDir && strokeSegDist >= 7) {
        strokeReversals += 1;
        strokeSegDist = 0;
      }
      strokeDir = curDir;
      strokeSegDist += Math.abs(delta);
      strokeTotalDist += Math.abs(delta);

      if (strokeReversals >= 1 && strokeTotalDist >= STROKE_TRIGGER_PX) {
        const nowWall = Date.now();
        if (nowWall - lastPettedSentAt >= 1100) {
          lastPettedSentAt = nowWall;
          triggerHearts();
          void petTriggerAction('petted')
            .then((nextState) => {
              petState = nextState;
            })
            .catch(() => {});
        }
        strokeTotalDist = 0;
        strokeReversals = 0;
      }
    }
  }

  function handleActorPointerUp(event: PointerEvent): void {
    if (!pointerDownActive || event.pointerId !== pointerIdActive) return;
    pointerDownActive = false;
    pointerIdActive = -1;

    try {
      actorEl?.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore capture release errors
    }

    if (!isDragging) return;
    isDragging = false;
    dangleTilt = 0;
    if (dragRaf !== null) {
      cancelAnimationFrame(dragRaf);
      dragRaf = null;
    }

    void petDragEnd()
      .then((nextState) => {
        petState = nextState;
      })
      .catch(() => {});
  }

  function handleActorPointerLeave(): void {
    strokeLastX = null;
    strokeDir = 0;
    strokeSegDist = 0;
    strokeTotalDist = 0;
    strokeReversals = 0;
  }

  function handleActorClick(): void {
    if (menuOpen) {
      menuOpen = false;
      return;
    }
    if (didDragThisPointer) {
      didDragThisPointer = false;
      return;
    }

    if (clickDisambigTimer !== null) {
      clearTimeout(clickDisambigTimer);
      clickDisambigTimer = null;
      void petTriggerAction('ball')
        .then((nextState) => {
          petState = nextState;
        })
        .catch(() => {});
      return;
    }

    clickDisambigTimer = setTimeout(() => {
      clickDisambigTimer = null;
      void petTriggerAction('click')
        .then((nextState) => {
          petState = nextState;
        })
        .catch(() => {});
    }, 195);
  }

  function handleContextMenu(event: MouseEvent): void {
    event.preventDefault();
    if (isDragging) return;
    menuOpen = !menuOpen;
  }

  async function runMenuAction(
    action: 'ball' | 'toggle-chase' | 'climb-nearest' | 'return-to-window' | 'switch-pet'
  ): Promise<void> {
    menuOpen = false;
    try {
      if (action === 'toggle-chase') {
        petState = await petSetChaseCursor(!petState.chasingCursor);
        return;
      }
      if (action === 'switch-pet') {
        const curSpecies = species ?? 'puppy';
        const curIdx = SPECIES_CYCLE.indexOf(curSpecies);
        const nextSpecies: PetId = SPECIES_CYCLE[(curIdx + 1) % SPECIES_CYCLE.length];
        settings = await updateSettings({ petId: nextSpecies });
        triggerHearts();
        return;
      }
      petState = await petTriggerAction(action);
    } catch (err) {
      console.error('[ZMemo] desktop-pet menu action failed:', err);
    }
  }

  function handleWindowKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && menuOpen) {
      menuOpen = false;
    }
  }

  function handleStageMouseDown(event: MouseEvent): void {
    if (!menuOpen) return;
    const target = event.target as Node | null;
    if (target && menuEl?.contains(target)) return;
    menuOpen = false;
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="desktop-pet-stage"
  data-surface={petState.surface}
  data-pose={effectivePose}
  data-sleeping={isSleeping ? 'true' : 'false'}
  onmousedown={handleStageMouseDown}
  oncontextmenu={handleContextMenu}
>
  {#if species}
    <!-- Bouncing Wool Ball -->
    {#if petState.ballActive}
      <div
        class="desktop-ball"
        style={`transform:translate3d(${clampedBallX}px, ${clampedBallY}px, 0);`}
        aria-hidden="true"
      >
        <svg viewBox="0 0 16 16" width="15" height="15" fill="none">
          <circle cx="8" cy="8" r="6.5" fill="var(--accent, #ee8a9b)" stroke="rgba(0,0,0,0.24)" stroke-width="1" />
          <path d="M3.2 5.4 Q8 3.6 12.8 6.4" stroke="rgba(255,255,255,0.72)" stroke-width="1.2" stroke-linecap="round" />
          <path d="M2.8 9.2 Q8 7.5 13 10.2" stroke="rgba(255,255,255,0.58)" stroke-width="1.1" stroke-linecap="round" />
          <path d="M5.5 2.5 Q8.8 7.5 5.2 13.4" stroke="rgba(255,255,255,0.5)" stroke-width="1.1" stroke-linecap="round" />
        </svg>
      </div>
    {/if}

    <!-- Speech Bubble (hidden when context menu is open so nothing collides in 156x156) -->
    {#if petState.bubbleText && !menuOpen}
      <div class="desktop-bubble" role="status" aria-live="polite">
        {petState.bubbleText}
      </div>
    {/if}

    <!-- Pet Anchor Wrapper -->
    <div
      class="desktop-pet-anchor"
      class:is-climb-left={isClimbLeft}
      class:is-climb-right={isClimbRight}
      class:is-airborne={petState.surface === 'air' || petState.surface === 'drag' || isDragging}
    >
      {#if effectivePose === 'sleep' && !menuOpen}
        <div class="desktop-zzz" aria-hidden="true">
          <span class="zzz-char is-z1">z</span>
          <span class="zzz-char is-z2">z</span>
          <span class="zzz-char is-z3">Z</span>
        </div>
      {/if}

      {#if showHearts}
        {#key heartsKey}
          <div class="desktop-hearts" aria-hidden="true">
            <svg class="heart-item is-h1" viewBox="0 0 14 12" width="12" height="10">
              <path
                d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                fill="#FF6B93"
              />
            </svg>
            <svg class="heart-item is-h2" viewBox="0 0 14 12" width="10" height="9">
              <path
                d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                fill="var(--accent, #ff84aa)"
              />
            </svg>
          </div>
        {/key}
      {/if}

      <button
        bind:this={actorEl}
        type="button"
        class="desktop-actor"
        class:is-dragging={isDragging}
        class:is-anim-hop={effectiveAnim === 'hop'}
        class:is-anim-celebrate={effectiveAnim === 'celebrate'}
        class:is-anim-land={effectiveAnim === 'land'}
        class:is-anim-tilt={effectiveAnim === 'tilt'}
        class:is-anim-shy={effectiveAnim === 'shy'}
        aria-label="ZMemo 全桌面伙伴，拖拽抛投、单击互动、双击丢毛球、右键打开菜单"
        onpointerdown={handleActorPointerDown}
        onpointermove={handleActorPointerMove}
        onpointerup={handleActorPointerUp}
        onpointercancel={handleActorPointerUp}
        onpointerleave={handleActorPointerLeave}
        onclick={handleActorClick}
      >
        <span
          class="desktop-tilt-wrap"
          style={isDragging ? `transform:rotate(${dangleTilt}deg);` : undefined}
        >
          <span class="desktop-flip" class:is-facing-left={facingLeft}>
            <PetSprite
              {species}
              pose={effectivePose}
              anim={effectiveAnim}
              size={68}
              sleeping={isSleeping}
            />
          </span>
        </span>
      </button>
    </div>

    <!-- Compact Right-Click Mini Context Menu (fits cleanly inside 156x156!) -->
    {#if menuOpen}
      <div
        bind:this={menuEl}
        class="pet-mini-menu"
        role="menu"
        aria-label="桌面伙伴快捷菜单"
      >
        <button
          type="button"
          role="menuitem"
          class="pet-menu-btn"
          onclick={() => void runMenuAction('ball')}
        >
          <span class="menu-dot is-ball" aria-hidden="true"></span>
          <span>丢毛球</span>
        </button>

        <button
          type="button"
          role="menuitem"
          class="pet-menu-btn"
          class:is-active={petState.chasingCursor}
          onclick={() => void runMenuAction('toggle-chase')}
        >
          <span class="menu-dot is-chase" aria-hidden="true"></span>
          <span>{petState.chasingCursor ? '停下追鼠标' : '追鼠标'}</span>
        </button>

        <button
          type="button"
          role="menuitem"
          class="pet-menu-btn"
          onclick={() => void runMenuAction('climb-nearest')}
        >
          <span class="menu-dot is-climb" aria-hidden="true"></span>
          <span>爬旁边窗口</span>
        </button>

        <button
          type="button"
          role="menuitem"
          class="pet-menu-btn"
          onclick={() => void runMenuAction('switch-pet')}
        >
          <span class="menu-dot is-switch" aria-hidden="true"></span>
          <span>切换伙伴</span>
        </button>

        <button
          type="button"
          role="menuitem"
          class="pet-menu-btn is-return"
          onclick={() => void runMenuAction('return-to-window')}
        >
          <span class="menu-dot is-return" aria-hidden="true"></span>
          <span>回窗口陪伴</span>
        </button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .desktop-pet-stage {
    position: relative;
    width: 156px;
    height: 156px;
    overflow: hidden;
    background: transparent;
    font-family: var(--font-sans);
    color: var(--text-primary);
  }

  .desktop-ball {
    position: absolute;
    left: 0;
    top: 0;
    width: 15px;
    height: 15px;
    pointer-events: none;
    z-index: 6;
    will-change: transform;
    filter: drop-shadow(0 2px 4px rgba(0, 0, 0, 0.28));
  }

  .desktop-bubble {
    position: absolute;
    top: 10px;
    left: 50%;
    transform: translateX(-50%);
    max-width: 142px;
    width: max-content;
    padding: 4px 8px;
    border-radius: 10px;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(18px);
    backdrop-filter: blur(18px);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    font-size: 10.5px;
    line-height: 1.35;
    font-weight: 500;
    text-align: center;
    white-space: normal;
    word-break: break-word;
    pointer-events: none;
    z-index: 12;
    animation: zm-dp-bubble-in 180ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .desktop-pet-anchor {
    position: absolute;
    left: 50%;
    bottom: 8px;
    transform: translateX(-50%);
    z-index: 5;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    transition: left 180ms cubic-bezier(0.22, 1, 0.36, 1),
      bottom 180ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .desktop-pet-anchor.is-airborne {
    bottom: 40px;
  }

  .desktop-pet-anchor.is-climb-right {
    left: auto;
    right: 2px;
    bottom: 34px;
    transform: none;
  }

  .desktop-pet-anchor.is-climb-left {
    left: 2px;
    right: auto;
    bottom: 34px;
    transform: none;
  }

  .desktop-actor {
    position: relative;
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    padding: 4px;
    margin: 0;
    border: 0;
    background: transparent;
    cursor: grab;
    touch-action: none;
    outline: none;
    -webkit-tap-highlight-color: transparent;
  }

  .desktop-actor.is-dragging {
    cursor: grabbing;
  }

  .desktop-tilt-wrap {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center top;
    transition: transform 90ms ease-out;
  }

  .desktop-flip {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
    transform: scaleX(1);
    transition: transform 240ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .desktop-flip.is-facing-left {
    transform: scaleX(-1);
  }

  /* Compact right-click floating menu designed strictly to fit inside 156x156 */
  .pet-mini-menu {
    position: absolute;
    top: 8px;
    left: 50%;
    transform: translateX(-50%);
    width: 136px;
    z-index: 25;
    padding: 4px;
    border-radius: 11px;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    display: flex;
    flex-direction: column;
    gap: 1px;
    animation: zm-dp-menu-in 140ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .pet-menu-btn {
    width: 100%;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.25;
    padding: 5px 8px;
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    text-align: left;
    transition: background-color 120ms ease, color 120ms ease;
  }

  .pet-menu-btn:hover {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .pet-menu-btn.is-active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .pet-menu-btn.is-return {
    border-top: 1px solid var(--border-subtle);
    border-radius: 0 0 7px 7px;
    margin-top: 2px;
    padding-top: 6px;
  }

  .menu-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--accent);
  }

  .menu-dot.is-ball {
    background: #ff7a90;
  }

  .menu-dot.is-chase {
    background: #5ac8fa;
  }

  .menu-dot.is-climb {
    background: #34c759;
  }

  .menu-dot.is-switch {
    background: #af82ff;
  }

  .menu-dot.is-return {
    background: #ff9f43;
  }

  /* Sleeping Zzz */
  .desktop-zzz {
    position: absolute;
    top: -10px;
    right: -2px;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    pointer-events: none;
    font-weight: 700;
    color: var(--accent);
  }

  .zzz-char {
    display: inline-block;
    line-height: 1;
    opacity: 0.72;
    animation: zm-dp-zzz 1500ms ease-in-out 3 forwards;
  }

  .zzz-char.is-z1 {
    font-size: 9px;
  }

  .zzz-char.is-z2 {
    font-size: 11px;
    animation-delay: 240ms;
  }

  .zzz-char.is-z3 {
    font-size: 13px;
    animation-delay: 480ms;
  }

  /* Floating hearts */
  .desktop-hearts {
    position: absolute;
    top: -10px;
    left: 50%;
    width: 30px;
    height: 22px;
    margin-left: -15px;
    pointer-events: none;
  }

  .heart-item {
    position: absolute;
    bottom: 0;
    opacity: 0;
  }

  .heart-item.is-h1 {
    left: 3px;
    animation: zm-dp-heart-a 900ms ease-out 1 forwards;
  }

  .heart-item.is-h2 {
    right: 2px;
    animation: zm-dp-heart-b 900ms ease-out 140ms 1 forwards;
  }

  /* Actor organic animations */
  .desktop-actor.is-anim-hop {
    transform-origin: center bottom;
    animation: zm-dp-hop 440ms cubic-bezier(0.34, 1.56, 0.64, 1) 2;
  }

  .desktop-actor.is-anim-celebrate {
    transform-origin: center bottom;
    animation: zm-dp-celebrate 920ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .desktop-actor.is-anim-land {
    transform-origin: center bottom;
    animation: zm-dp-land 340ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .desktop-actor.is-anim-tilt {
    transform-origin: center bottom;
    animation: zm-dp-tilt 720ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  .desktop-actor.is-anim-shy {
    transform-origin: center bottom;
    animation: zm-dp-tilt 780ms cubic-bezier(0.34, 1.56, 0.64, 1) 1;
  }

  @keyframes zm-dp-bubble-in {
    from {
      opacity: 0;
      transform: translateX(-50%) translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateX(-50%) translateY(0);
    }
  }

  @keyframes zm-dp-menu-in {
    from {
      opacity: 0;
      transform: translateX(-50%) scale(0.95);
    }
    to {
      opacity: 1;
      transform: translateX(-50%) scale(1);
    }
  }

  @keyframes zm-dp-zzz {
    0% {
      opacity: 0.35;
      transform: translate3d(0, 3px, 0) scale(0.9);
    }
    50% {
      opacity: 0.95;
      transform: translate3d(2px, -4px, 0) scale(1.06);
    }
    100% {
      opacity: 0.72;
      transform: translate3d(1px, -1px, 0) scale(1);
    }
  }

  @keyframes zm-dp-heart-a {
    0% {
      opacity: 0;
      transform: translate3d(0, 4px, 0) scale(0.5);
    }
    28% {
      opacity: 1;
      transform: translate3d(-2px, -6px, 0) scale(1.12);
    }
    100% {
      opacity: 0;
      transform: translate3d(-5px, -20px, 0) scale(0.85);
    }
  }

  @keyframes zm-dp-heart-b {
    0% {
      opacity: 0;
      transform: translate3d(0, 4px, 0) scale(0.45);
    }
    28% {
      opacity: 1;
      transform: translate3d(3px, -5px, 0) scale(1.08);
    }
    100% {
      opacity: 0;
      transform: translate3d(6px, -18px, 0) scale(0.82);
    }
  }

  @keyframes zm-dp-hop {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    20% {
      transform: translate3d(0, 1.5px, 0) scale(1.1, 0.9);
    }
    52% {
      transform: translate3d(0, -11px, 0) scale(0.94, 1.08);
    }
    82% {
      transform: translate3d(0, 1px, 0) scale(1.06, 0.94);
    }
  }

  @keyframes zm-dp-celebrate {
    0% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
    20% {
      transform: translate3d(0, 2px, 0) rotate(-4deg) scale(1.12, 0.88);
    }
    48% {
      transform: translate3d(0, -14px, 0) rotate(-8deg) scale(0.95, 1.07);
    }
    70% {
      transform: translate3d(0, -8px, 0) rotate(8deg) scale(1.02, 1.02);
    }
    100% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1, 1);
    }
  }

  @keyframes zm-dp-land {
    0% {
      transform: scale(0.92, 1.1);
    }
    36% {
      transform: scale(1.18, 0.82);
    }
    72% {
      transform: scale(0.96, 1.05);
    }
    100% {
      transform: scale(1, 1);
    }
  }

  @keyframes zm-dp-tilt {
    0%,
    100% {
      transform: rotate(0deg);
    }
    30% {
      transform: rotate(-9deg);
    }
    70% {
      transform: rotate(7deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .desktop-pet-anchor,
    .desktop-flip,
    .desktop-tilt-wrap,
    .pet-menu-btn {
      transition-duration: 0ms !important;
    }

    .desktop-bubble,
    .pet-mini-menu,
    .zzz-char,
    .heart-item,
    .desktop-actor.is-anim-hop,
    .desktop-actor.is-anim-celebrate,
    .desktop-actor.is-anim-land,
    .desktop-actor.is-anim-tilt,
    .desktop-actor.is-anim-shy {
      animation: none !important;
    }
  }
</style>
