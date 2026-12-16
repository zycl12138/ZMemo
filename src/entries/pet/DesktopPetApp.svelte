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
    DesktopPetAction,
    DesktopPetStateDto,
    PetBubbleKind,
    PetId,
    PetMoodKind,
    PetSignalEvent,
    PetSize,
    UnlistenFn
  } from '../../lib/ipc/types';
  import PetSprite from '../../lib/pet/PetSprite.svelte';
  import {
    getAffectionHearts,
    getAffectionTierLabel,
    getMoodMeta,
    getZmemoPerchLabel
  } from '../../lib/pet/lines';
  import {
    PET_SIZE_OPTIONS,
    normalizePetAnim,
    normalizePetSize,
    resolvePetSpecies,
    resolvePetSpriteWidth,
    resolvePetWindowSize,
    type PetAnim,
    type PetPose,
    type PetSpecies
  } from '../../lib/pet/species';
  import { applySkinAttributes, resolveSkinId } from '../../lib/skins/registry';

  const STROKE_TRIGGER_PX = 24;
  const SPECIES_CYCLE: readonly PetSpecies[] = ['puppy', 'cat', 'pixel', 'xiaoman'];
  const HEART_SLOTS = [1, 2, 3, 4, 5] as const;

  const SPECIES_SHORT_LABELS: Readonly<Record<PetSpecies, string>> = {
    puppy: '小狗',
    cat: '奶猫',
    pixel: '像素',
    xiaoman: '小满'
  };

  type MenuActionId =
    | DesktopPetAction
    | 'toggle-chase'
    | 'toggle-mischief'
    | 'switch-pet';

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
    petMischiefEnabled: true,
    petSize: 'auto',
    autoCheckUpdates: true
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
    anchoredZmemoType: null,
    spriteWidth: 68,
    windowSize: 156,
    dragTiltDeg: 0,
    landingImpact: 0,
    typingPace: 'normal'
  });

  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  let menuOpen = $state(false);
  let isDragging = $state(false);
  let actorHovered = $state(false);
  let dangleTilt = $state(0);
  let showHearts = $state(false);
  let heartsKey = $state(0);
  let showSnackBurst = $state(false);
  let snackBurstKey = $state(0);
  let emoteKey = $state(0);
  let localTypingActive = $state(false);
  let localPerkActive = $state(false);

  let actorEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);

  // Non-reactive timers & rAF handles
  let dragRaf: number | null = null;
  let clickDisambigTimer: ReturnType<typeof setTimeout> | null = null;
  let heartTimer: ReturnType<typeof setTimeout> | null = null;
  let snackTimer: ReturnType<typeof setTimeout> | null = null;
  let typingTimer: ReturnType<typeof setTimeout> | null = null;
  let perkTimer: ReturnType<typeof setTimeout> | null = null;

  let lastHeartsTriggerAt = 0;
  let lastSnackBurstAt = 0;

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
  const speciesLabel = $derived(species ? SPECIES_SHORT_LABELS[species] : '小狗');
  const currentPetSize = $derived<PetSize>(normalizePetSize(settings.petSize));
  const spriteWidth = $derived(
    Math.round(
      petState.spriteWidth ?? resolvePetSpriteWidth(settings.petSize, settings.petId)
    )
  );
  const stageSize = $derived(
    Math.round(petState.windowSize ?? resolvePetWindowSize(spriteWidth))
  );

  const effectiveDragging = $derived(isDragging || petState.surface === 'drag');
  const effectiveTilt = $derived(
    typeof petState.dragTiltDeg === 'number' && Number.isFinite(petState.dragTiltDeg)
      ? petState.dragTiltDeg
      : dangleTilt
  );
  const isSleeping = $derived((petState.sleeping && !effectiveDragging && !menuOpen) || docHidden);
  const isClimbingSurface = $derived(
    petState.surface === 'climb-left' || petState.surface === 'climb-right'
  );
  // Wall side inside the pet canvas is determined by which way the pet faces toward the gripped wall!
  const wallOnLeft = $derived(isClimbingSurface && petState.facing === 'left');
  const wallOnRight = $derived(isClimbingSurface && petState.facing === 'right');

  const safeMood = $derived<PetMoodKind>(petState.mood ?? 'cozy');
  const moodMeta = $derived(getMoodMeta(safeMood));
  const safeAffection = $derived(
    Math.max(0, Math.min(100, Math.round(Number(petState.affection ?? 20))))
  );
  const affectionTier = $derived(getAffectionTierLabel(safeAffection));
  const affectionHearts = $derived(getAffectionHearts(safeAffection));

  const safeBubbleKind = $derived<PetBubbleKind>(petState.bubbleKind ?? 'chat');
  const isInteractiveBubble = $derived(
    safeBubbleKind === 'note' || safeBubbleKind === 'mischief'
  );
  const perchLabel = $derived(getZmemoPerchLabel(petState.anchoredZmemoType));
  const isPerchedOnZmemo = $derived(petState.anchoredZmemoType !== null);

  const effectivePose = $derived.by((): PetPose => {
    if (effectiveDragging) return 'dangle';
    if (normalizePetAnim(petState.anim) === 'mantle') return 'climb';
    if (isClimbingSurface) return 'climb';
    if (petState.surface === 'air') return 'fall';
    if (localTypingActive && (petState.pose === 'sit' || petState.pose === 'stand')) {
      return 'sit';
    }
    return petState.pose;
  });

  const effectiveAnim = $derived.by((): PetAnim => {
    const backendAnim = normalizePetAnim(petState.anim);
    if (effectiveDragging) {
      return backendAnim === 'pickup' ? 'pickup' : 'dangle';
    }
    if (backendAnim === 'mantle') return 'mantle';
    if (isClimbingSurface) return 'climb';
    if (backendAnim !== 'none') return backendAnim;
    if (localTypingActive) return 'type';
    if (localPerkActive) return 'perk';
    return 'none';
  });

  const isOnekoAlert = $derived(effectiveAnim === 'alert');
  const showEmoteBadge = $derived(
    !isSleeping &&
      !menuOpen &&
      !effectiveDragging &&
      !isOnekoAlert &&
      (safeMood === 'needy' || safeMood === 'mischief')
  );
  const emoteSymbol = $derived(
    safeMood === 'mischief' ? '!' : '?'
  );

  const showPerchTooltip = $derived(
    isPerchedOnZmemo &&
      perchLabel !== null &&
      actorHovered &&
      !petState.bubbleText &&
      !menuOpen &&
      !effectiveDragging &&
      !isSleeping
  );

  const actorTitle = $derived.by(() => {
    if (perchLabel) {
      return `${perchLabel} · ${moodMeta.emoji} ${moodMeta.label}（亲密度 ${safeAffection}）`;
    }
    return `${moodMeta.emoji} ${moodMeta.label} · 亲密度 ${safeAffection}（单击互动、双击丢球、拖拽抛投、右键菜单）`;
  });

  const facingLeft = $derived.by(() => {
    if (isClimbingSurface) return wallOnLeft;
    return petState.facing === 'left';
  });

  const landImpactVars = $derived.by(() => {
    const impact = Math.max(0.15, Math.min(1, Number(petState.landingImpact ?? 0.4)));
    const sx = (1 + 0.24 * impact).toFixed(3);
    const sy = (1 - 0.22 * impact).toFixed(3);
    const rx = (1 - 0.05 * impact).toFixed(3);
    const ry = (1 + 0.07 * impact).toFixed(3);
    return `--land-sx:${sx};--land-sy:${sy};--land-rx:${rx};--land-ry:${ry};`;
  });

  const clampedBallX = $derived(
    Math.max(10, Math.min(stageSize - 18, Math.round(petState.ballX)))
  );
  const clampedBallY = $derived(
    Math.max(10, Math.min(stageSize - 18, Math.round(petState.ballY)))
  );
  const bubbleMaxWidth = $derived(Math.max(142, stageSize - 12));
  const menuBoxWidth = $derived(Math.min(192, Math.max(144, stageSize - 10)));
  const menuBoxMaxHeight = $derived(Math.max(144, stageSize - 10));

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
    if (snackTimer !== null) {
      clearTimeout(snackTimer);
      snackTimer = null;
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
    if (docHidden) return;
    const now = Date.now();
    if (now - lastHeartsTriggerAt < 220 && showHearts) return;
    lastHeartsTriggerAt = now;
    if (heartTimer !== null) clearTimeout(heartTimer);
    showHearts = true;
    heartsKey += 1;
    heartTimer = setTimeout(() => {
      heartTimer = null;
      showHearts = false;
    }, 980);
  }

  function triggerSnackBurst(): void {
    if (docHidden) return;
    const now = Date.now();
    if (now - lastSnackBurstAt < 220 && showSnackBurst) return;
    lastSnackBurstAt = now;
    if (snackTimer !== null) clearTimeout(snackTimer);
    showSnackBurst = true;
    snackBurstKey += 1;
    snackTimer = setTimeout(() => {
      snackTimer = null;
      showSnackBurst = false;
    }, 900);
  }

  function applyIncomingPetState(nextState: DesktopPetStateDto): void {
    const prevPose = petState.pose;
    const prevAnim = normalizePetAnim(petState.anim);
    const prevMood = petState.mood;
    const nextAnim = normalizePetAnim(nextState.anim);

    petState = nextState;

    // Sync local drag flag if Rust auto-released drag when mouse button went up outside WebView
    if (nextState.surface !== 'drag' && isDragging) {
      isDragging = false;
      pointerDownActive = false;
      pointerIdActive = -1;
      dangleTilt = 0;
      if (dragRaf !== null) {
        cancelAnimationFrame(dragRaf);
        dragRaf = null;
      }
    }

    if (nextState.pose === 'petted' && prevPose !== 'petted') {
      triggerHearts();
    }
    if (nextAnim === 'eat' && prevAnim !== 'eat') {
      triggerSnackBurst();
      triggerHearts();
    }
    if (
      (nextAnim === 'alert' && prevAnim !== 'alert') ||
      ((nextState.mood === 'needy' || nextState.mood === 'mischief') &&
        nextState.mood !== prevMood)
    ) {
      emoteKey += 1;
    }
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
      showSnackBurst = false;
      actorHovered = false;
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
        actorHovered = false;
      }
    };
    const onBlur = (): void => {
      menuOpen = false;
      actorHovered = false;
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
        applyIncomingPetState(initialPetState);

        const u1 = await onDesktopPetState((nextState) => {
          applyIncomingPetState(nextState);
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
    return Math.max(0, Math.min(stageSize, Math.round(v)));
  }

  function handleActorPointerEnter(): void {
    actorHovered = true;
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
            applyIncomingPetState(nextState);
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
              applyIncomingPetState(nextState);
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
        applyIncomingPetState(nextState);
      })
      .catch(() => {});
  }

  function handleActorPointerCancel(event: PointerEvent): void {
    if (!pointerDownActive || event.pointerId !== pointerIdActive) return;
    // Crossing 2x <-> 1x monitors can fire WKWebView `pointercancel` while mouse is still down!
    // Keep Rust's 60fps drag engine running; it detects actual mouse-up natively via NSEvent/GetAsyncKeyState.
    pointerDownActive = false;
    pointerIdActive = -1;
    try {
      actorEl?.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore capture release errors
    }
    if (dragRaf !== null) {
      cancelAnimationFrame(dragRaf);
      dragRaf = null;
    }
  }

  function handleActorPointerLeave(): void {
    actorHovered = false;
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
          applyIncomingPetState(nextState);
        })
        .catch(() => {});
      return;
    }

    clickDisambigTimer = setTimeout(() => {
      clickDisambigTimer = null;
      triggerHearts();
      void petTriggerAction('click')
        .then((nextState) => {
          applyIncomingPetState(nextState);
        })
        .catch(() => {});
    }, 195);
  }

  function handleInteractiveBubbleClick(event: MouseEvent): void {
    event.stopPropagation();
    if (menuOpen) {
      menuOpen = false;
      return;
    }
    triggerHearts();
    void petTriggerAction('petted')
      .then((nextState) => {
        applyIncomingPetState(nextState);
      })
      .catch(() => {});
  }

  function handleContextMenu(event: MouseEvent): void {
    event.preventDefault();
    if (isDragging) return;
    menuOpen = !menuOpen;
  }

  async function selectPetSize(nextSize: PetSize): Promise<void> {
    if (nextSize === currentPetSize) return;
    try {
      settings = await updateSettings({ petSize: nextSize });
    } catch (err) {
      console.error('[ZMemo] desktop-pet size update failed:', err);
    }
  }

  async function runMenuAction(action: MenuActionId): Promise<void> {
    if (action !== 'toggle-mischief') {
      menuOpen = false;
    }
    try {
      if (action === 'toggle-chase') {
        applyIncomingPetState(await petSetChaseCursor(!petState.chasingCursor));
        return;
      }
      if (action === 'toggle-mischief') {
        settings = await updateSettings({
          petMischiefEnabled: !settings.petMischiefEnabled
        });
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
      if (action === 'feed') {
        triggerSnackBurst();
        triggerHearts();
      }
      applyIncomingPetState(await petTriggerAction(action));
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
  class:is-menu-open={menuOpen}
  style={`width:${stageSize}px;height:${stageSize}px;`}
  data-surface={petState.surface}
  data-pose={effectivePose}
  data-mood={safeMood}
  data-anchored={petState.anchoredZmemoType ?? 'none'}
  data-sleeping={isSleeping ? 'true' : 'false'}
  onmousedown={handleStageMouseDown}
  oncontextmenu={handleContextMenu}
>
  {#if species}
    <!-- Bouncing Wool Ball (hidden when sprite renders its own bespoke ball habit) -->
    {#if petState.ballActive && effectiveAnim !== 'push-ball' && effectiveAnim !== 'fetch-ball'}
      <div
        class="desktop-ball"
        style={`transform:translate3d(${clampedBallX}px, ${clampedBallY}px, 0);`}
        aria-hidden="true"
      >
        <svg viewBox="0 0 16 16" width="15" height="15" fill="none">
          <circle
            cx="8"
            cy="8"
            r="6.5"
            fill="var(--accent, #ee8a9b)"
            stroke="rgba(0,0,0,0.24)"
            stroke-width="1"
          />
          <path
            d="M3.2 5.4 Q8 3.6 12.8 6.4"
            stroke="rgba(255,255,255,0.72)"
            stroke-width="1.2"
            stroke-linecap="round"
          />
          <path
            d="M2.8 9.2 Q8 7.5 13 10.2"
            stroke="rgba(255,255,255,0.58)"
            stroke-width="1.1"
            stroke-linecap="round"
          />
          <path
            d="M5.5 2.5 Q8.8 7.5 5.2 13.4"
            stroke="rgba(255,255,255,0.5)"
            stroke-width="1.1"
            stroke-linecap="round"
          />
        </svg>
      </div>
    {/if}

    <!-- Multi-Kind Speech Bubbles (hidden when context menu is open so nothing collides in 156x156) -->
    {#if petState.bubbleText && !menuOpen}
      {#key `${safeBubbleKind}:${petState.bubbleText}`}
        {#if isInteractiveBubble}
          <button
            type="button"
            class="desktop-bubble is-interactive"
            class:is-note={safeBubbleKind === 'note'}
            class:is-mischief={safeBubbleKind === 'mischief'}
            style={`max-width:${bubbleMaxWidth}px;`}
            title={safeBubbleKind === 'note' ? '点一下收起小纸条并摸摸头' : '点一下安抚并摸摸头'}
            aria-label={safeBubbleKind === 'note'
              ? `小纸条：${petState.bubbleText}，点击收起并摸摸头`
              : `${petState.bubbleText}，点击安抚伙伴`}
            onclick={handleInteractiveBubbleClick}
          >
            {#if safeBubbleKind === 'note'}
              <span class="note-pin" aria-hidden="true"></span>
            {/if}
            <span class="bubble-text">{petState.bubbleText}</span>
          </button>
        {:else}
          <div
            class="desktop-bubble"
            class:is-chat={safeBubbleKind === 'chat'}
            class:is-care={safeBubbleKind === 'care'}
            style={`max-width:${bubbleMaxWidth}px;`}
            role="status"
            aria-live="polite"
          >
            {#if safeBubbleKind === 'care'}
              <span class="care-sparkle-dot" aria-hidden="true"></span>
            {/if}
            <span class="bubble-text">{petState.bubbleText}</span>
          </div>
        {/if}
      {/key}
    {:else if showPerchTooltip}
      <div class="desktop-perch-tip" style={`max-width:${bubbleMaxWidth}px;`} role="status">
        <span class="perch-tip-dot" aria-hidden="true"></span>
        <span>{perchLabel}</span>
      </div>
    {/if}

    <!-- Pet Anchor Wrapper -->
    <div
      class="desktop-pet-anchor"
      class:is-climb-left={wallOnLeft}
      class:is-climb-right={wallOnRight}
      class:is-perched={isPerchedOnZmemo}
    >
      {#if effectivePose === 'sleep' && !menuOpen}
        <div class="desktop-zzz" aria-hidden="true">
          <span class="zzz-char is-z1">z</span>
          <span class="zzz-char is-z2">z</span>
          <span class="zzz-char is-z3">Z</span>
        </div>
      {/if}

      {#if showEmoteBadge}
        {#key `${safeMood}-${isOnekoAlert ? 'alert' : 'mood'}-${emoteKey}`}
          <div
            class="desktop-emote"
            class:is-needy={!isOnekoAlert && safeMood === 'needy'}
            class:is-mischief={isOnekoAlert || safeMood === 'mischief'}
            aria-hidden="true"
          >
            {emoteSymbol}
          </div>
        {/key}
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

      {#if showSnackBurst}
        {#key snackBurstKey}
          <div class="pet-snack-burst" aria-hidden="true">
            <span class="snack-crumb is-c1"></span>
            <span class="snack-crumb is-c2"></span>
            <span class="snack-crumb is-c3"></span>
            <svg class="snack-star is-s1" viewBox="0 0 12 12" width="10" height="10">
              <path
                d="M6 0.5 L7.4 4.6 L11.5 6 L7.4 7.4 L6 11.5 L4.6 7.4 L0.5 6 L4.6 4.6 Z"
                fill="#FFC857"
              />
            </svg>
            <svg class="snack-star is-s2" viewBox="0 0 12 12" width="8" height="8">
              <path
                d="M6 0.5 L7.4 4.6 L11.5 6 L7.4 7.4 L6 11.5 L4.6 7.4 L0.5 6 L4.6 4.6 Z"
                fill="#FF9F68"
              />
            </svg>
          </div>
        {/key}
      {/if}

      <button
        bind:this={actorEl}
        type="button"
        class="desktop-actor"
        class:is-dragging={effectiveDragging}
        class:is-perched={isPerchedOnZmemo}
        class:is-anim-hop={effectiveAnim === 'hop'}
        class:is-anim-celebrate={effectiveAnim === 'celebrate'}
        class:is-anim-land={effectiveAnim === 'land'}
        class:is-anim-tilt={effectiveAnim === 'tilt' && species !== 'puppy'}
        class:is-anim-shy={effectiveAnim === 'shy'}
        style={landImpactVars}
        title={actorTitle}
        aria-label="ZMemo 全桌面伙伴，拖拽抛投、单击互动、双击丢毛球、右键打开菜单"
        onpointerenter={handleActorPointerEnter}
        onpointerdown={handleActorPointerDown}
        onpointermove={handleActorPointerMove}
        onpointerup={handleActorPointerUp}
        onpointercancel={handleActorPointerCancel}
        onpointerleave={handleActorPointerLeave}
        onclick={handleActorClick}
      >
        <span
          class="desktop-tilt-wrap"
          class:is-swinging={effectiveDragging || Math.abs(effectiveTilt) > 0.25}
          style={effectiveDragging || Math.abs(effectiveTilt) > 0.25
            ? `transform:rotate(${effectiveTilt.toFixed(1)}deg);`
            : undefined}
        >
          <span class="desktop-flip" class:is-facing-left={facingLeft}>
            <PetSprite
              {species}
              pose={effectivePose}
              anim={effectiveAnim}
              size={spriteWidth}
              typingPace={petState.typingPace ?? 'normal'}
              sleeping={isSleeping && effectivePose !== 'sleep'}
            />
          </span>
        </span>
      </button>
    </div>

    <!-- Compact Scrollable Right-Click Mini Menu (scales dynamically with petSize!) -->
    {#if menuOpen}
      <div
        bind:this={menuEl}
        class="pet-mini-menu"
        style={`width:${menuBoxWidth}px;max-height:${menuBoxMaxHeight}px;`}
        role="menu"
        aria-label="桌面伙伴快捷菜单"
      >
        <div class="pet-menu-header">
          <div class="pet-menu-header-top">
            <span class="pet-mood-label">
              <span class="pet-mood-emoji" aria-hidden="true">{moodMeta.emoji}</span>
              <span>{moodMeta.label}</span>
            </span>
            <span class="pet-tier-pill">{affectionTier}</span>
          </div>
          <div class="pet-menu-header-bottom">
            <span class="pet-affection-score">亲密度 {safeAffection}</span>
            <span
              class="pet-heart-meter"
              aria-label={`亲密度 ${affectionHearts} 颗心，共 5 颗`}
            >
              {#each HEART_SLOTS as slot}
                <svg
                  class="meter-heart"
                  class:is-filled={slot <= affectionHearts}
                  viewBox="0 0 12 11"
                  width="9"
                  height="8"
                  aria-hidden="true"
                >
                  <path
                    d="M6 10.2 C6 10.2 0.8 6.9 0.8 3.4 C0.8 1.6 2.2 0.5 3.8 0.5 C4.8 0.5 5.6 1.0 6 1.9 C6.4 1.0 7.2 0.5 8.2 0.5 C9.8 0.5 11.2 1.6 11.2 3.4 C11.2 6.9 6 10.2 6 10.2 Z"
                  />
                </svg>
              {/each}
            </span>
          </div>
        </div>

        <div class="pet-menu-list">
          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            onclick={() => void runMenuAction('feed')}
          >
            <span class="menu-dot is-feed" aria-hidden="true"></span>
            <span class="menu-label">喂小零食 🍪</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            class:is-active={isPerchedOnZmemo}
            onclick={() => void runMenuAction('jump-to-zmemo')}
          >
            <span class="menu-dot is-perch" aria-hidden="true"></span>
            <span class="menu-label">跳上便签/输入框</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            onclick={() => void runMenuAction('mischief-now')}
          >
            <span class="menu-dot is-mischief" aria-hidden="true"></span>
            <span class="menu-label">逗它捣乱看看</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            onclick={() => void runMenuAction('ball')}
          >
            <span class="menu-dot is-ball" aria-hidden="true"></span>
            <span class="menu-label">丢毛线球</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            class:is-active={petState.chasingCursor}
            onclick={() => void runMenuAction('toggle-chase')}
          >
            <span class="menu-dot is-chase" aria-hidden="true"></span>
            <span class="menu-label">{petState.chasingCursor ? '停止追鼠标' : '追鼠标玩'}</span>
          </button>

          <div class="pet-menu-split">
            <button
              type="button"
              role="menuitem"
              class="pet-menu-btn is-half"
              title="爬到旁边窗口边缘"
              onclick={() => void runMenuAction('climb-nearest')}
            >
              <span class="menu-dot is-climb" aria-hidden="true"></span>
              <span class="menu-label">爬窗</span>
            </button>
            <button
              type="button"
              role="menuitem"
              class="pet-menu-btn is-half"
              title="全屏也能爬屏幕边缘"
              onclick={() => void runMenuAction('climb-edge')}
            >
              <span class="menu-dot is-edge" aria-hidden="true"></span>
              <span class="menu-label">爬屏边</span>
            </button>
          </div>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            onclick={() => void runMenuAction('dodge-corner')}
          >
            <span class="menu-dot is-dodge" aria-hidden="true"></span>
            <span class="menu-label">躲到角落不挡路</span>
          </button>

          <div class="pet-size-section" role="group" aria-label="伙伴大小">
            <span class="pet-size-title">伙伴大小</span>
            <div class="pet-size-pills">
              {#each PET_SIZE_OPTIONS as opt (opt.id)}
                <button
                  type="button"
                  class="pet-size-pill"
                  class:is-active={currentPetSize === opt.id}
                  title={opt.title}
                  aria-pressed={currentPetSize === opt.id}
                  onclick={() => void selectPetSize(opt.id)}
                >
                  {opt.label}
                </button>
              {/each}
            </div>
          </div>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn is-toggle"
            onclick={() => void runMenuAction('toggle-mischief')}
          >
            <span class="menu-dot is-toggle-dot" aria-hidden="true"></span>
            <span class="menu-label">久不理我轻捣乱</span>
            <span
              class="menu-status-pill"
              class:is-on={settings.petMischiefEnabled}
            >
              {settings.petMischiefEnabled ? '开' : '关'}
            </span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn"
            onclick={() => void runMenuAction('switch-pet')}
          >
            <span class="menu-dot is-switch" aria-hidden="true"></span>
            <span class="menu-label">切换伙伴</span>
            <span class="menu-meta-tag">{speciesLabel}</span>
          </button>

          <button
            type="button"
            role="menuitem"
            class="pet-menu-btn is-return"
            onclick={() => void runMenuAction('return-to-window')}
          >
            <span class="menu-dot is-return" aria-hidden="true"></span>
            <span class="menu-label">回到窗口内</span>
          </button>
        </div>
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
    pointer-events: none;
  }

  .desktop-pet-stage.is-menu-open {
    pointer-events: auto;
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

  /* ============================================================
   * Multi-Kind Speech Bubbles (all strictly finite entrance!)
   * ============================================================ */
  .desktop-bubble {
    position: absolute;
    top: 6px;
    left: 50%;
    transform: translateX(-50%);
    max-width: 146px;
    width: max-content;
    margin: 0;
    padding: 5px 9px;
    border-radius: 11px;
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
    animation: zm-dp-bubble-in 180ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-bubble.is-interactive {
    pointer-events: auto;
    cursor: pointer;
    outline: none;
    -webkit-tap-highlight-color: transparent;
    transition: transform 130ms ease, box-shadow 130ms ease;
  }

  .desktop-bubble.is-interactive:hover {
    transform: translateX(-50%) translateY(-1px);
  }

  .desktop-bubble.is-interactive:active {
    transform: translateX(-50%) scale(0.97);
  }

  .bubble-text {
    display: inline;
  }

  /* 1. Chat bubble: translucent pill with subtle downward tail */
  .desktop-bubble.is-chat::after {
    content: '';
    position: absolute;
    left: 50%;
    bottom: -4px;
    width: 7px;
    height: 7px;
    margin-left: -3.5px;
    background: var(--bg-popover);
    border-right: 1px solid var(--border-subtle);
    border-bottom: 1px solid var(--border-subtle);
    transform: rotate(45deg);
    pointer-events: none;
  }

  /* 2. Care bubble: warm amber/cream wellness pill with sparkle dot */
  .desktop-bubble.is-care {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 5px 10px;
    border-radius: 13px;
    background: var(--bubble-care-bg);
    border: 1px solid var(--bubble-care-border);
    color: var(--bubble-care-text);
    box-shadow: 0 6px 16px rgba(180, 120, 24, 0.16);
  }

  .care-sparkle-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--bubble-care-dot);
    box-shadow: 0 0 0 2px rgba(245, 158, 11, 0.22);
  }

  /* 3. Note bubble: Desktop Goose-inspired mini cream sticky note */
  .desktop-bubble.is-note {
    top: 8px;
    transform: translateX(-50%) rotate(-1.6deg);
    padding: 9px 10px 8px;
    border-radius: 4px 4px 10px 4px;
    background: linear-gradient(165deg, var(--bubble-note-bg) 0%, var(--bubble-note-bg-end) 100%);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    border: 1px solid var(--bubble-note-border);
    color: var(--bubble-note-text);
    font-weight: 600;
    box-shadow: 0 5px 14px rgba(82, 58, 20, 0.24), 0 1px 0 rgba(255, 255, 255, 0.85) inset;
    animation: zm-dp-note-in 240ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .desktop-bubble.is-note:hover {
    transform: translateX(-50%) rotate(-0.5deg) translateY(-1px);
    box-shadow: 0 7px 16px rgba(82, 58, 20, 0.28), 0 1px 0 rgba(255, 255, 255, 0.9) inset;
  }

  .desktop-bubble.is-note:active {
    transform: translateX(-50%) rotate(-1.6deg) scale(0.97);
  }

  .desktop-bubble.is-note::after {
    content: '';
    position: absolute;
    right: 0;
    bottom: 0;
    width: 10px;
    height: 10px;
    background: linear-gradient(135deg, var(--bubble-note-fold) 50%, rgba(255, 255, 255, 0.18) 50%);
    border-top-left-radius: 3px;
    pointer-events: none;
  }

  .note-pin {
    position: absolute;
    top: -3.5px;
    left: 50%;
    width: 7px;
    height: 7px;
    margin-left: -3.5px;
    border-radius: 50%;
    background: var(--bubble-note-pin);
    border: 1px solid rgba(140, 32, 32, 0.32);
    box-shadow: 0 1px 3px rgba(120, 24, 24, 0.35), 1px 1px 0 rgba(255, 255, 255, 0.55) inset;
    pointer-events: none;
  }

  /* 4. Mischief bubble: playful coral-pink teasing bubble with finite wiggle entrance */
  .desktop-bubble.is-mischief {
    padding: 5px 9px;
    border-radius: 12px;
    background: var(--bubble-mischief-bg);
    border: 1px solid var(--bubble-mischief-border);
    color: var(--bubble-mischief-text);
    font-weight: 600;
    box-shadow: 0 6px 16px rgba(214, 40, 81, 0.2);
    animation: zm-dp-mischief-in 420ms cubic-bezier(0.34, 1.4, 0.64, 1) 1 backwards;
  }

  .desktop-bubble.is-mischief::after {
    content: '';
    position: absolute;
    left: 50%;
    bottom: -4px;
    width: 7px;
    height: 7px;
    margin-left: -3.5px;
    background: var(--bubble-mischief-bg);
    border-right: 1px solid var(--bubble-mischief-border);
    border-bottom: 1px solid var(--bubble-mischief-border);
    transform: rotate(45deg);
    pointer-events: none;
  }

  /* Joyful ZMemo perch hover tooltip */
  .desktop-perch-tip {
    position: absolute;
    top: 22px;
    left: 50%;
    transform: translateX(-50%);
    max-width: 142px;
    width: max-content;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--bubble-perch-bg);
    -webkit-backdrop-filter: blur(14px);
    backdrop-filter: blur(14px);
    border: 1px solid var(--bubble-perch-border);
    color: var(--bubble-perch-text);
    box-shadow: 0 4px 12px rgba(15, 23, 42, 0.14);
    font-size: 9.5px;
    font-weight: 500;
    line-height: 1.3;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
    pointer-events: none;
    z-index: 11;
    animation: zm-dp-bubble-in 150ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .perch-tip-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--accent);
    flex-shrink: 0;
  }

  /* ============================================================
   * Pet Anchor & Interactive Actor
   * ============================================================ */
  .desktop-pet-anchor {
    position: absolute;
    left: 50%;
    bottom: 8px;
    transform: translateX(-50%);
    z-index: 5;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    pointer-events: none;
    transition: left 140ms cubic-bezier(0.22, 1, 0.36, 1),
      bottom 140ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 140ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .desktop-pet-anchor.is-climb-right {
    left: auto;
    right: 0px;
    bottom: 24px;
    transform: none;
  }

  .desktop-pet-anchor.is-climb-left {
    left: 0px;
    right: auto;
    bottom: 24px;
    transform: none;
  }

  .desktop-pet-anchor.is-climb-right .desktop-actor {
    padding-right: 0;
  }

  .desktop-pet-anchor.is-climb-left .desktop-actor {
    padding-left: 0;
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
    pointer-events: auto;
    -webkit-tap-highlight-color: transparent;
    transition: transform 150ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .desktop-actor.is-perched:hover {
    transform: translate3d(0, -2px, 0);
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

  .desktop-tilt-wrap.is-swinging {
    transition: transform 28ms linear;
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

  /* ============================================================
   * Upgraded Compact Right-Click Mini Menu (fits 156x156 cleanly)
   * ============================================================ */
  .pet-mini-menu {
    position: absolute;
    top: 6px;
    left: 50%;
    transform: translateX(-50%);
    width: 144px;
    max-height: 144px;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    z-index: 25;
    padding: 4px;
    border-radius: 12px;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    display: flex;
    flex-direction: column;
    gap: 3px;
    pointer-events: auto;
    animation: zm-dp-menu-in 140ms cubic-bezier(0.22, 1, 0.36, 1) 1 backwards;
  }

  .pet-mini-menu::-webkit-scrollbar {
    width: 3px;
  }

  .pet-mini-menu::-webkit-scrollbar-track {
    background: transparent;
  }

  .pet-mini-menu::-webkit-scrollbar-thumb {
    background: var(--scrollbar-thumb);
    border-radius: 3px;
  }

  .pet-menu-header {
    padding: 5px 6px;
    border-radius: 8px;
    background: var(--bg-menu-header);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex-shrink: 0;
  }

  .pet-menu-header-top,
  .pet-menu-header-bottom {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
  }

  .pet-mood-label {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-primary);
    line-height: 1.2;
  }

  .pet-mood-emoji {
    font-size: 11px;
    line-height: 1;
  }

  .pet-tier-pill {
    padding: 1px 5px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 9px;
    font-weight: 600;
    line-height: 1.3;
    flex-shrink: 0;
  }

  .pet-affection-score {
    font-size: 9.5px;
    font-weight: 500;
    color: var(--text-secondary);
    line-height: 1.2;
  }

  .pet-heart-meter {
    display: inline-flex;
    align-items: center;
    gap: 1.5px;
    flex-shrink: 0;
  }

  .meter-heart {
    display: block;
    fill: var(--heart-empty);
  }

  .meter-heart.is-filled {
    fill: var(--heart-filled);
  }

  .pet-menu-list {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .pet-menu-split {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .pet-menu-btn {
    width: 100%;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-primary);
    font-size: 10.5px;
    font-weight: 500;
    line-height: 1.25;
    padding: 4.5px 6px;
    display: flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
    text-align: left;
    transition: background-color 120ms ease, color 120ms ease;
  }

  .pet-menu-btn.is-half {
    width: 50%;
    padding: 4.5px 5px;
    justify-content: flex-start;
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
    padding-top: 5.5px;
  }

  .menu-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .menu-status-pill {
    padding: 1px 5px;
    border-radius: 999px;
    background: var(--menu-pill-off-bg);
    color: var(--menu-pill-off-text);
    font-size: 9px;
    font-weight: 600;
    line-height: 1.3;
    flex-shrink: 0;
  }

  .menu-status-pill.is-on {
    background: var(--menu-pill-on-bg);
    color: var(--menu-pill-on-text);
  }

  .menu-meta-tag {
    font-size: 9.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .menu-dot {
    width: 5.5px;
    height: 5.5px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--accent);
  }

  .menu-dot.is-feed {
    background: #f59e0b;
  }

  .menu-dot.is-perch {
    background: #38bdf8;
  }

  .menu-dot.is-mischief {
    background: #ff6b8a;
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

  .menu-dot.is-edge {
    background: #2dd4bf;
  }

  .menu-dot.is-dodge {
    background: #60a5fa;
  }

  .pet-size-section {
    padding: 4px 5px 5px;
    margin: 2px 0;
    border-radius: 7px;
    background: var(--bg-menu-header);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pet-size-title {
    font-size: 9.5px;
    font-weight: 600;
    color: var(--text-secondary);
    line-height: 1.2;
  }

  .pet-size-pills {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .pet-size-pill {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 9px;
    font-weight: 500;
    line-height: 1.2;
    padding: 3px 2px;
    text-align: center;
    cursor: pointer;
    transition: background-color 120ms ease, color 120ms ease, border-color 120ms ease;
  }

  .pet-size-pill:hover {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .pet-size-pill.is-active {
    background: var(--accent);
    border-color: var(--accent);
    color: #ffffff;
    font-weight: 600;
  }

  .menu-dot.is-toggle-dot {
    background: #f97316;
  }

  .menu-dot.is-switch {
    background: #af82ff;
  }

  .menu-dot.is-return {
    background: #ff9f43;
  }

  /* ============================================================
   * Finite Emotional Indicators & Particle Bursts
   * ============================================================ */

  /* Playful "!" / "?" emote badge (1-shot pop, zero idle CPU) */
  .desktop-emote {
    position: absolute;
    top: -6px;
    right: -4px;
    min-width: 17px;
    height: 17px;
    padding: 0 4px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 11px;
    font-weight: 800;
    line-height: 1;
    pointer-events: none;
    z-index: 9;
    box-shadow: 0 2px 6px rgba(15, 23, 42, 0.18);
    animation: zm-dp-emote-pop 460ms cubic-bezier(0.34, 1.56, 0.64, 1) 1 backwards;
  }

  .desktop-emote.is-needy {
    background: var(--emote-needy-bg);
    border: 1px solid var(--emote-needy-border);
    color: var(--emote-needy-text);
  }

  .desktop-emote.is-mischief {
    background: var(--emote-mischief-bg);
    border: 1px solid var(--emote-mischief-border);
    color: var(--emote-mischief-text);
  }

  /* Sleeping Zzz (finite 3 cycles) */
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

  /* Floating hearts (finite 1-shot) */
  .desktop-hearts {
    position: absolute;
    top: -10px;
    left: 50%;
    width: 34px;
    height: 24px;
    margin-left: -17px;
    pointer-events: none;
    z-index: 10;
  }

  .heart-item {
    position: absolute;
    bottom: 0;
    opacity: 0;
  }

  .heart-item.is-h1 {
    left: 4px;
    animation: zm-dp-heart-a 900ms ease-out 1 forwards;
  }

  .heart-item.is-h2 {
    right: 3px;
    animation: zm-dp-heart-b 900ms ease-out 140ms 1 forwards;
  }

  /* Snack crumb & sparkle burst (finite 850ms 1-shot) */
  .pet-snack-burst {
    position: absolute;
    top: 12px;
    left: 50%;
    width: 48px;
    height: 30px;
    margin-left: -24px;
    pointer-events: none;
    z-index: 10;
  }

  .snack-crumb {
    position: absolute;
    left: 50%;
    top: 52%;
    width: 4.5px;
    height: 4.5px;
    margin-left: -2.25px;
    margin-top: -2.25px;
    border-radius: 2px;
    opacity: 0;
  }

  .snack-crumb.is-c1 {
    background: #e9a94b;
    animation: zm-dp-crumb-a 850ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .snack-crumb.is-c2 {
    background: #d9822b;
    width: 4px;
    height: 4px;
    animation: zm-dp-crumb-b 850ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .snack-crumb.is-c3 {
    background: #f6c967;
    width: 3.5px;
    height: 3.5px;
    border-radius: 50%;
    animation: zm-dp-crumb-c 850ms cubic-bezier(0.22, 1, 0.36, 1) 1 forwards;
  }

  .snack-star {
    position: absolute;
    left: 50%;
    top: 44%;
    margin-left: -5px;
    margin-top: -5px;
    opacity: 0;
  }

  .snack-star.is-s1 {
    animation: zm-dp-sparkle-a 850ms ease-out 1 forwards;
  }

  .snack-star.is-s2 {
    animation: zm-dp-sparkle-b 850ms ease-out 1 forwards;
  }

  /* Actor organic animations (strictly finite) */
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

  @keyframes zm-dp-note-in {
    0% {
      opacity: 0;
      transform: translateX(-50%) translateY(-6px) rotate(-4deg) scale(0.92);
    }
    70% {
      opacity: 1;
      transform: translateX(-50%) translateY(1px) rotate(-1deg) scale(1.02);
    }
    100% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) rotate(-1.6deg) scale(1);
    }
  }

  @keyframes zm-dp-mischief-in {
    0% {
      opacity: 0;
      transform: translateX(-50%) translateY(4px) scale(0.88) rotate(0deg);
    }
    32% {
      opacity: 1;
      transform: translateX(-50%) translateY(-1px) scale(1.04) rotate(-3.2deg);
    }
    62% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) scale(1.01) rotate(2.8deg);
    }
    82% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) scale(1) rotate(-1.4deg);
    }
    100% {
      opacity: 1;
      transform: translateX(-50%) translateY(0) scale(1) rotate(0deg);
    }
  }

  @keyframes zm-dp-emote-pop {
    0% {
      opacity: 0;
      transform: translate3d(0, 6px, 0) scale(0.45) rotate(-10deg);
    }
    58% {
      opacity: 1;
      transform: translate3d(0, -3px, 0) scale(1.18) rotate(6deg);
    }
    82% {
      opacity: 1;
      transform: translate3d(0, 1px, 0) scale(0.95) rotate(-2deg);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1) rotate(0deg);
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

  @keyframes zm-dp-crumb-a {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.4) rotate(0deg);
    }
    22% {
      opacity: 1;
      transform: translate3d(-12px, -11px, 0) scale(1.05) rotate(-35deg);
    }
    100% {
      opacity: 0;
      transform: translate3d(-22px, 5px, 0) scale(0.6) rotate(-110deg);
    }
  }

  @keyframes zm-dp-crumb-b {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.4) rotate(0deg);
    }
    25% {
      opacity: 1;
      transform: translate3d(13px, -10px, 0) scale(1.08) rotate(40deg);
    }
    100% {
      opacity: 0;
      transform: translate3d(23px, 6px, 0) scale(0.55) rotate(125deg);
    }
  }

  @keyframes zm-dp-crumb-c {
    0% {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.5);
    }
    26% {
      opacity: 1;
      transform: translate3d(2px, -15px, 0) scale(1.1);
    }
    100% {
      opacity: 0;
      transform: translate3d(5px, -2px, 0) scale(0.5);
    }
  }

  @keyframes zm-dp-sparkle-a {
    0% {
      opacity: 0;
      transform: translate3d(-4px, 0, 0) scale(0.35) rotate(0deg);
    }
    30% {
      opacity: 1;
      transform: translate3d(-17px, -16px, 0) scale(1.12) rotate(45deg);
    }
    100% {
      opacity: 0;
      transform: translate3d(-22px, -22px, 0) scale(0.45) rotate(90deg);
    }
  }

  @keyframes zm-dp-sparkle-b {
    0% {
      opacity: 0;
      transform: translate3d(4px, 0, 0) scale(0.35) rotate(0deg);
    }
    32% {
      opacity: 1;
      transform: translate3d(16px, -15px, 0) scale(1.06) rotate(-40deg);
    }
    100% {
      opacity: 0;
      transform: translate3d(21px, -21px, 0) scale(0.45) rotate(-85deg);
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
      transform: scale(0.94, 1.08);
    }
    36% {
      transform: scale(var(--land-sx, 1.14), var(--land-sy, 0.86));
    }
    72% {
      transform: scale(var(--land-rx, 0.97), var(--land-ry, 1.04));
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
    .desktop-actor,
    .desktop-bubble.is-interactive,
    .pet-menu-btn {
      transition-duration: 0ms !important;
    }

    .desktop-bubble,
    .desktop-bubble.is-note,
    .desktop-bubble.is-mischief,
    .desktop-perch-tip,
    .desktop-emote,
    .pet-mini-menu,
    .zzz-char,
    .heart-item,
    .snack-crumb,
    .snack-star,
    .desktop-actor.is-anim-hop,
    .desktop-actor.is-anim-celebrate,
    .desktop-actor.is-anim-land,
    .desktop-actor.is-anim-tilt,
    .desktop-actor.is-anim-shy {
      animation: none !important;
    }
  }
</style>
