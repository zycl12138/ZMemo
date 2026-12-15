<script lang="ts">
  import { untrack } from 'svelte';
  import type { ConcreteSkinId } from '../skins/types';
  import PetSprite from './PetSprite.svelte';
  import {
    clearPetInstanceActive,
    hasEmptyPetActive,
    setEmptyPetActive,
    setPetInstanceActive
  } from './active.svelte';
  import { onPet, type PetEvent } from './bus';
  import {
    ALL_DONE_LINES,
    EMPTY_STATE_TEXT,
    LATE_NIGHT_LINE,
    OVERDUE_SIGN_TEXT,
    WARM_LINES,
    pickRandomLine
  } from './lines';
  import {
    isLateNight,
    resolvePetSpecies,
    type PetAnim,
    type PetContext,
    type PetPose
  } from './species';

  interface Props {
    petId: string;
    skinId: ConcreteSkinId;
    context: PetContext;
    interactive: boolean;
    sleeping: boolean;
  }

  let { petId, skinId, context, interactive, sleeping }: Props = $props();

  const PET_WIDTH = 52;
  const MISCHIEF_COOLDOWN_MS = 20_000;
  const MISCHIEF_CHANCE = 0.3;
  const IDLE_WANDER_MIN_MS = 45_000;
  const IDLE_WANDER_RANGE_MS = 45_000;
  const IDLE_SLEEP_MS = 180_000;
  const EYE_TRACK_RADIUS = 80;

  let instanceId = `pet-${Math.random().toString(36).slice(2, 10)}`;

  const species = $derived(resolvePetSpecies(petId, skinId));

  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  const effectiveSleeping = $derived(sleeping || docHidden);
  const hiddenByEmpty = $derived(context === 'drawer' && hasEmptyPetActive());

  // Core presentation state
  let pose = $state<PetPose>('sit');
  let anim = $state<PetAnim>('none');
  let facing = $state<'left' | 'right'>('right');
  let petX = $state(244);
  let petBottom = $state(30);
  let moveDurationMs = $state(0);
  let walkCycles = $state(6);

  let eyeX = $state(0);
  let eyeY = $state(0);
  let lookingUp = $state(false);
  let petAsleep = $state(false);
  let mischiefActive = $state(false);
  let showPatPuff = $state(false);
  let overdueCount = $state(0);

  let bubbleText = $state('');
  let bubbleKey = $state(0);
  let heartsKey = $state(0);
  let showHearts = $state(false);
  let activeTimerCount = $state(0);

  let stageEl = $state<HTMLDivElement | null>(null);
  let actorEl = $state<HTMLButtonElement | null>(null);

  // Non-reactive bookkeeping
  const trackedTimers = new Set<ReturnType<typeof setTimeout>>();
  let wanderTimer: ReturnType<typeof setTimeout> | null = null;
  let sleepTimer: ReturnType<typeof setTimeout> | null = null;
  let actionTimer: ReturnType<typeof setTimeout> | null = null;
  let stepTimer: ReturnType<typeof setTimeout> | null = null;
  let bubbleTimer: ReturnType<typeof setTimeout> | null = null;
  let heartTimer: ReturnType<typeof setTimeout> | null = null;
  let mischiefTimer: ReturnType<typeof setTimeout> | null = null;

  let lastActivityAt = Date.now();
  let lastMouseActivityAt = 0;
  let lastMischiefAt = -MISCHIEF_COOLDOWN_MS;
  let lastStickyHoverAt = 0;
  let lastWarmLineIdx = -1;
  let lastAllDoneLineIdx = -1;
  let lastClickReaction = -1;
  let yawnedThisOpen = false;
  let returnHomeX = 244;
  let stageWidth = $state(348);

  function prefersReducedMotion(): boolean {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function scheduleTimer(fn: () => void, ms: number): ReturnType<typeof setTimeout> {
    const id = setTimeout(() => {
      trackedTimers.delete(id);
      activeTimerCount = trackedTimers.size;
      fn();
    }, ms);
    trackedTimers.add(id);
    activeTimerCount = trackedTimers.size;
    return id;
  }

  function cancelTimer(id: ReturnType<typeof setTimeout> | null): null {
    if (id !== null) {
      clearTimeout(id);
      trackedTimers.delete(id);
      activeTimerCount = trackedTimers.size;
    }
    return null;
  }

  function clearAllTimers(): void {
    trackedTimers.forEach((id) => clearTimeout(id));
    trackedTimers.clear();
    wanderTimer = null;
    sleepTimer = null;
    actionTimer = null;
    stepTimer = null;
    bubbleTimer = null;
    heartTimer = null;
    mischiefTimer = null;
    activeTimerCount = 0;
  }

  function getDockSide(): 'left' | 'right' {
    if (typeof document === 'undefined') return 'right';
    return document.documentElement.getAttribute('data-dock-side') === 'left' ? 'left' : 'right';
  }

  function measurePromenade(): { width: number; height: number; floorBottom: number } {
    const width = stageEl?.clientWidth || 348;
    const height = stageEl?.clientHeight || 580;
    stageWidth = width;
    const footer = stageEl?.parentElement?.querySelector('.drawer-footer') as HTMLElement | null;
    const footerH = footer ? footer.offsetHeight : 24;
    const bezelOffset = skinId === 'pixel-pet' ? 8 : 2;
    const floorBottom = Math.max(footerH, 6) + bezelOffset;
    return { width, height, floorBottom };
  }

  function clampPromenadeX(x: number, width: number): number {
    const minX = skinId === 'pixel-pet' ? 14 : 10;
    const maxX = Math.max(minX, width - PET_WIDTH - (skinId === 'pixel-pet' ? 14 : 10));
    return Math.max(minX, Math.min(maxX, Math.round(x)));
  }

  function showSpeechBubble(text: string, durationMs = 3400): void {
    bubbleTimer = cancelTimer(bubbleTimer);
    bubbleText = text;
    bubbleKey += 1;
    bubbleTimer = scheduleTimer(() => {
      bubbleTimer = null;
      bubbleText = '';
    }, durationMs);
  }

  function triggerHearts(): void {
    heartTimer = cancelTimer(heartTimer);
    showHearts = true;
    heartsKey += 1;
    heartTimer = scheduleTimer(() => {
      heartTimer = null;
      showHearts = false;
    }, 1050);
  }

  function settleToRestPose(): void {
    anim = 'none';
    moveDurationMs = 0;
    lookingUp = false;
    showPatPuff = false;
    if (overdueCount > 0 && interactive && context === 'drawer') {
      pose = 'worried';
    } else {
      pose = 'sit';
    }
  }

  function wakeIfAsleep(): void {
    if (petAsleep) {
      petAsleep = false;
      pose = overdueCount > 0 && interactive ? 'worried' : 'sit';
      anim = 'none';
    }
  }

  function scheduleIdleCycle(): void {
    wanderTimer = cancelTimer(wanderTimer);
    sleepTimer = cancelTimer(sleepTimer);

    if (
      context !== 'drawer' ||
      !interactive ||
      effectiveSleeping ||
      !species ||
      petAsleep ||
      hiddenByEmpty
    ) {
      return;
    }

    const elapsed = Date.now() - lastActivityAt;
    const remainingToSleep = Math.max(1000, IDLE_SLEEP_MS - elapsed);

    sleepTimer = scheduleTimer(() => {
      sleepTimer = null;
      enterSleepPose();
    }, remainingToSleep);

    const wanderDelay = Math.round(IDLE_WANDER_MIN_MS + Math.random() * IDLE_WANDER_RANGE_MS);
    if (wanderDelay + 3500 < remainingToSleep) {
      wanderTimer = scheduleTimer(() => {
        wanderTimer = null;
        startIdleWander();
      }, wanderDelay);
    }
  }

  function markUserActivity(): void {
    lastActivityAt = Date.now();
    wakeIfAsleep();
    scheduleIdleCycle();
  }

  function enterSleepPose(): void {
    if (context !== 'drawer' || !interactive || effectiveSleeping || !species || hiddenByEmpty) return;
    clearAllTimers();

    if (mischiefActive) {
      const { floorBottom } = measurePromenade();
      mischiefActive = false;
      petBottom = floorBottom;
      petX = returnHomeX;
    }

    petAsleep = true;
    pose = 'sleep';
    anim = 'none';
    moveDurationMs = 0;
    eyeX = 0;
    eyeY = 0;
    lookingUp = false;
    showPatPuff = false;
    bubbleText = '';
  }

  function startIdleWander(): void {
    if (
      context !== 'drawer' ||
      !interactive ||
      effectiveSleeping ||
      petAsleep ||
      mischiefActive ||
      anim !== 'none' ||
      overdueCount > 0
    ) {
      return;
    }

    const { width, floorBottom } = measurePromenade();
    const minX = skinId === 'pixel-pet' ? 16 : 14;
    const maxX = Math.max(minX + 10, width - PET_WIDTH - (skinId === 'pixel-pet' ? 16 : 14));
    let targetX = minX + Math.random() * (maxX - minX);
    if (Math.abs(targetX - petX) < 42) {
      targetX = petX > (minX + maxX) / 2 ? minX + 18 : maxX - 18;
    }
    targetX = clampPromenadeX(targetX, width);

    const dist = Math.abs(targetX - petX);
    const duration = prefersReducedMotion()
      ? 0
      : Math.max(1100, Math.min(2800, Math.round(dist * 14)));

    facing = targetX >= petX ? 'right' : 'left';
    petBottom = floorBottom;
    walkCycles = Math.max(3, Math.min(9, Math.ceil(duration / 320)));
    pose = 'walk';
    anim = 'walk';
    moveDurationMs = duration;
    petX = targetX;

    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose();
      // Schedule next wander if still well before 3-min sleep threshold
      const remainingToSleep = IDLE_SLEEP_MS - (Date.now() - lastActivityAt);
      if (!effectiveSleeping && interactive && !petAsleep && remainingToSleep > 50_000) {
        const nextDelay = Math.round(IDLE_WANDER_MIN_MS + Math.random() * IDLE_WANDER_RANGE_MS);
        if (nextDelay + 3500 < remainingToSleep) {
          wanderTimer = cancelTimer(wanderTimer);
          wanderTimer = scheduleTimer(() => {
            wanderTimer = null;
            startIdleWander();
          }, nextDelay);
        }
      }
    }, Math.max(80, duration + 40));
  }

  function runDrawerOpenedWalkIn(): void {
    const { width, floorBottom } = measurePromenade();
    const side = getDockSide();
    const startX = side === 'right' ? width - 10 : -PET_WIDTH + 10;
    const restX =
      side === 'right'
        ? clampPromenadeX(width - PET_WIDTH - 52, width)
        : clampPromenadeX(48, width);

    actionTimer = cancelTimer(actionTimer);
    stepTimer = cancelTimer(stepTimer);
    mischiefTimer = cancelTimer(mischiefTimer);
    mischiefActive = false;
    showPatPuff = false;
    petAsleep = false;
    petBottom = floorBottom;
    facing = side === 'right' ? 'left' : 'right';

    if (prefersReducedMotion()) {
      moveDurationMs = 0;
      petX = restX;
      settleToRestPose();
      maybeLateNightYawn();
      return;
    }

    // Teleport to docked edge first, then walk onto the promenade
    moveDurationMs = 0;
    petX = startX;
    walkCycles = 5;
    pose = 'walk';
    anim = 'walk';

    stepTimer = scheduleTimer(() => {
      stepTimer = null;
      moveDurationMs = 1350;
      petX = restX;

      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
        maybeLateNightYawn();
      }, 1380);
    }, 30);
  }

  function maybeLateNightYawn(): void {
    if (yawnedThisOpen || !interactive || effectiveSleeping) return;
    if (!isLateNight()) return;
    yawnedThisOpen = true;
    pose = 'sit';
    anim = 'yawn';
    showSpeechBubble(LATE_NIGHT_LINE, 3800);
    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose();
    }, 1150);
  }

  function triggerNoteAddedReaction(): void {
    if (!interactive || effectiveSleeping || mischiefActive) return;
    wakeIfAsleep();
    actionTimer = cancelTimer(actionTimer);
    pose = 'stand';
    anim = 'perk';
    lookingUp = true;
    eyeX = 0;
    eyeY = -1.9;
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      lookingUp = false;
      eyeX = 0;
      eyeY = 0;
      settleToRestPose();
    }, 1100);
  }

  function triggerNoteCompletedReaction(): void {
    if (effectiveSleeping) return;
    triggerHearts();
    if (!interactive) return;

    wakeIfAsleep();
    if (mischiefActive) {
      mischiefTimer = cancelTimer(mischiefTimer);
      stepTimer = cancelTimer(stepTimer);
      const { floorBottom } = measurePromenade();
      mischiefActive = false;
      showPatPuff = false;
      moveDurationMs = prefersReducedMotion() ? 0 : 220;
      petBottom = floorBottom;
      petX = returnHomeX;
    }
    actionTimer = cancelTimer(actionTimer);
    pose = 'happy';
    anim = 'hop';
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose();
    }, 950);
  }

  function triggerAllDoneCelebration(): void {
    if (effectiveSleeping) return;
    overdueCount = 0;
    triggerHearts();
    if (!interactive) return;

    wakeIfAsleep();
    mischiefTimer = cancelTimer(mischiefTimer);
    stepTimer = cancelTimer(stepTimer);
    if (mischiefActive) {
      const { floorBottom } = measurePromenade();
      mischiefActive = false;
      showPatPuff = false;
      moveDurationMs = prefersReducedMotion() ? 0 : 220;
      petBottom = floorBottom;
      petX = returnHomeX;
    }

    actionTimer = cancelTimer(actionTimer);
    pose = 'happy';
    anim = 'celebrate';
    const picked = pickRandomLine(ALL_DONE_LINES, lastAllDoneLineIdx);
    lastAllDoneLineIdx = picked.index;
    showSpeechBubble(picked.text, 3800);

    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      settleToRestPose();
    }, 1150);
  }

  function triggerRowHoverMischief(top: number, left: number, height: number): void {
    if (
      context !== 'drawer' ||
      !interactive ||
      effectiveSleeping ||
      mischiefActive ||
      anim !== 'none'
    ) {
      return;
    }

    const now = Date.now();
    if (now - lastMischiefAt < MISCHIEF_COOLDOWN_MS) return;
    if (Math.random() >= MISCHIEF_CHANCE) return;

    lastMischiefAt = now;
    wakeIfAsleep();

    const { width, height: stageH, floorBottom } = measurePromenade();
    returnHomeX = clampPromenadeX(petX, width);

    // Position pet right beside the left edge of the row's checkbox so the raised paw playfully taps it
    const targetX = Math.max(0, Math.min(width - PET_WIDTH - 12, Math.round(left - 14)));
    const rowMidY = top + Math.min(height, 36) * 0.5;
    const rawBottom = Math.round(stageH - (rowMidY + 15));
    const targetBottom = Math.max(floorBottom + 6, Math.min(stageH - 96, rawBottom));

    const dashMs = prefersReducedMotion() ? 0 : 280;

    actionTimer = cancelTimer(actionTimer);
    stepTimer = cancelTimer(stepTimer);
    mischiefTimer = cancelTimer(mischiefTimer);

    mischiefActive = true;
    showPatPuff = false;
    facing = 'right';
    walkCycles = 2;
    pose = 'walk';
    anim = 'walk';
    moveDurationMs = dashMs;
    petX = targetX;
    petBottom = targetBottom;

    // Arrive beside checkbox and playfully pat with paw (pure visual, never clicks!)
    stepTimer = scheduleTimer(() => {
      stepTimer = null;
      pose = 'stand';
      anim = 'pat';
      showPatPuff = true;
    }, Math.max(16, dashMs));

    // After 1.2s, walk right back down to the promenade
    mischiefTimer = scheduleTimer(() => {
      mischiefTimer = null;
      showPatPuff = false;
      const returnMs = prefersReducedMotion() ? 0 : 320;
      facing = returnHomeX < petX ? 'left' : 'right';
      walkCycles = 2;
      pose = 'walk';
      anim = 'walk';
      moveDurationMs = returnMs;
      petX = returnHomeX;
      petBottom = floorBottom;

      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        mischiefActive = false;
        settleToRestPose();
      }, Math.max(20, returnMs + 20));
    }, 1200);
  }

  function handleOverdueEvent(count: number): void {
    const nextCount = Math.max(0, count);
    const prevCount = overdueCount;
    overdueCount = nextCount;
    if (context !== 'drawer') return;

    if (nextCount === 0) {
      if (pose === 'worried') {
        pose = 'sit';
        if (anim === 'worried-shake') {
          actionTimer = cancelTimer(actionTimer);
          anim = 'none';
        }
      }
      return;
    }

    if (!interactive || effectiveSleeping) return;

    wakeIfAsleep();
    if (mischiefActive || anim === 'walk') return;
    if (prevCount === 0 || pose !== 'worried') {
      actionTimer = cancelTimer(actionTimer);
      pose = 'worried';
      anim = 'worried-shake';
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        anim = 'none';
        if (overdueCount > 0 && !petAsleep) {
          pose = 'worried';
        }
      }, 680);
    }
  }

  function triggerClickReaction(): void {
    if (!interactive || effectiveSleeping || mischiefActive) return;
    if (context === 'drawer') {
      markUserActivity();
    }

    // Choose randomly among wag (0), roll (1), warm quote (2), avoiding immediate repeat
    let choice = Math.floor(Math.random() * 3);
    if (choice === lastClickReaction) {
      choice = (choice + 1) % 3;
    }
    lastClickReaction = choice;

    actionTimer = cancelTimer(actionTimer);

    if (choice === 0) {
      pose = context === 'sticky' ? 'sit' : 'stand';
      anim = 'wag';
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
      }, 950);
    } else if (choice === 1) {
      pose = 'happy';
      anim = 'roll';
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
      }, 950);
    } else {
      pose = 'happy';
      anim = 'nod';
      const picked = pickRandomLine(WARM_LINES, lastWarmLineIdx);
      lastWarmLineIdx = picked.index;
      showSpeechBubble(picked.text, 3600);
      actionTimer = scheduleTimer(() => {
        actionTimer = null;
        settleToRestPose();
      }, 900);
    }
  }

  function handleStickyHover(): void {
    if (context !== 'sticky' || !interactive || effectiveSleeping) return;
    const now = Date.now();
    if (now - lastStickyHoverAt < 2200 || anim !== 'none') return;
    lastStickyHoverAt = now;
    anim = 'wag';
    actionTimer = cancelTimer(actionTimer);
    actionTimer = scheduleTimer(() => {
      actionTimer = null;
      anim = 'none';
    }, 800);
  }

  function handlePetEvent(evt: PetEvent): void {
    if (!species || context === 'empty') return;

    if (evt.type === 'overdue') {
      handleOverdueEvent(evt.count);
      return;
    }

    if (effectiveSleeping) return;

    if (context === 'sticky') {
      if (evt.type === 'note-completed' || evt.type === 'all-done') {
        triggerNoteCompletedReaction();
      }
      return;
    }

    // context === 'drawer'
    switch (evt.type) {
      case 'drawer-opened':
        lastActivityAt = Date.now();
        yawnedThisOpen = false;
        if (interactive) {
          runDrawerOpenedWalkIn();
          scheduleIdleCycle();
        }
        break;
      case 'note-added':
        markUserActivity();
        triggerNoteAddedReaction();
        break;
      case 'note-completed':
        markUserActivity();
        triggerNoteCompletedReaction();
        break;
      case 'all-done':
        markUserActivity();
        triggerAllDoneCelebration();
        break;
      case 'note-deleted':
        markUserActivity();
        break;
      case 'row-hover':
        markUserActivity();
        triggerRowHoverMischief(evt.top, evt.left, evt.height);
        break;
      case 'onboarding':
        if (interactive) {
          markUserActivity();
          actionTimer = cancelTimer(actionTimer);
          pose = 'happy';
          anim = 'hop';
          actionTimer = scheduleTimer(() => {
            actionTimer = null;
            settleToRestPose();
          }, 750);
        }
        break;
    }
  }

  // Register active pet presence before paint so SkinHeaderAccent / SkinDecorations deduplicate without flicker
  $effect.pre(() => {
    const curContext = context;
    const curSpecies = species;
    untrack(() => {
      if (curContext === 'drawer' || curContext === 'sticky') {
        setPetInstanceActive(instanceId, curSpecies);
        setEmptyPetActive(instanceId, false);
      } else if (curContext === 'empty') {
        setEmptyPetActive(instanceId, curSpecies !== null);
        clearPetInstanceActive(instanceId);
      }
    });
  });

  // Clean up active/empty registry entries only when this component unmounts
  $effect.pre(() => {
    return () => {
      untrack(() => {
        clearPetInstanceActive(instanceId);
        setEmptyPetActive(instanceId, false);
      });
    };
  });

  // Track document visibility so background tabs immediately clear all timers
  $effect(() => {
    if (typeof document === 'undefined' || context === 'empty') return;
    const onVisibility = (): void => {
      docHidden = document.hidden;
    };
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      document.removeEventListener('visibilitychange', onVisibility);
    };
  });

  // Subscribe to PetEvent bus when mounted and active
  $effect(() => {
    if (context === 'empty' || !species) return;
    return onPet(handlePetEvent);
  });

  // React to sleeping, interactive, species, empty-state takeover, and skin layout changes
  $effect(() => {
    const curSpecies = species;
    const curSleeping = effectiveSleeping;
    const curInteractive = interactive;
    const curSkin = skinId;
    const curHiddenByEmpty = hiddenByEmpty;

    if (context === 'empty') return;

    untrack(() => {
      if (!curSpecies || curSleeping || curHiddenByEmpty) {
        clearAllTimers();
        anim = 'none';
        moveDurationMs = 0;
        eyeX = 0;
        eyeY = 0;
        lookingUp = false;
        showHearts = false;
        showPatPuff = false;
        bubbleText = '';
        if (mischiefActive) {
          mischiefActive = false;
          petX = returnHomeX;
        }
        if (curSleeping) {
          yawnedThisOpen = false;
        }
        if (context === 'sticky') {
          pose = 'sit';
        }
        return;
      }

      if (context === 'drawer') {
        const { width, floorBottom } = measurePromenade();
        if (!mischiefActive) {
          petBottom = floorBottom;
          petX = clampPromenadeX(petX, width);
        }

        if (!curInteractive) {
          clearAllTimers();
          petAsleep = false;
          mischiefActive = false;
          pose = 'sit';
          anim = 'none';
          moveDurationMs = 0;
          eyeX = 0;
          eyeY = 0;
          lookingUp = false;
          bubbleText = '';
          showPatPuff = false;
          overdueCount = 0;
          petBottom = floorBottom;
          return;
        }

        // Active drawer: ensure idle schedule is running
        lastActivityAt = Date.now();
        scheduleIdleCycle();
      } else if (context === 'sticky') {
        pose = 'sit';
        if (!curInteractive) {
          clearAllTimers();
          anim = 'none';
          bubbleText = '';
        }
      }
    });

    // Reference curSkin so floor offset updates on skin switches (e.g. pixel-pet bezel)
    void curSkin;
  });

  // Drawer shell listeners: 80px eye tracking (mousemove) & idle activity reset (only when awake!)
  $effect(() => {
    if (context !== 'drawer' || !species || effectiveSleeping || hiddenByEmpty || !stageEl) return;
    const shell = stageEl.parentElement;
    if (!shell) return;

    const handleMouseMove = (event: MouseEvent): void => {
      const now = Date.now();
      if (interactive && now - lastMouseActivityAt > 2000) {
        lastMouseActivityAt = now;
        markUserActivity();
      }

      if (
        !interactive ||
        petAsleep ||
        lookingUp ||
        prefersReducedMotion() ||
        !actorEl ||
        pose === 'happy' ||
        pose === 'sleep'
      ) {
        return;
      }

      const rect = actorEl.getBoundingClientRect();
      const cx = rect.left + rect.width * 0.5;
      const cy = rect.top + rect.height * 0.36;
      const dx = event.clientX - cx;
      const dy = event.clientY - cy;
      const dist = Math.hypot(dx, dy);

      if (dist <= EYE_TRACK_RADIUS && dist > 1) {
        const ratio = Math.min(1, dist / EYE_TRACK_RADIUS);
        const rawX = (dx / dist) * 1.8 * Math.max(0.35, ratio);
        const rawY = (dy / dist) * 1.4 * Math.max(0.35, ratio);
        // Compensate horizontal flip when facing left so eyes still look toward the real cursor
        eyeX = Number((facing === 'left' ? -rawX : rawX).toFixed(2));
        eyeY = Number(rawY.toFixed(2));
      } else if (eyeX !== 0 || eyeY !== 0) {
        eyeX = 0;
        eyeY = 0;
      }
    };

    const handleMouseLeave = (): void => {
      if (!lookingUp && (eyeX !== 0 || eyeY !== 0)) {
        eyeX = 0;
        eyeY = 0;
      }
    };

    const handleInteract = (): void => {
      if (interactive) {
        markUserActivity();
      }
    };

    shell.addEventListener('mousemove', handleMouseMove, { passive: true });
    shell.addEventListener('mouseleave', handleMouseLeave, { passive: true });
    shell.addEventListener('pointerdown', handleInteract, { passive: true });
    shell.addEventListener('keydown', handleInteract, { passive: true });

    return () => {
      shell.removeEventListener('mousemove', handleMouseMove);
      shell.removeEventListener('mouseleave', handleMouseLeave);
      shell.removeEventListener('pointerdown', handleInteract);
      shell.removeEventListener('keydown', handleInteract);
    };
  });

  // Final cleanup on unmount
  $effect(() => {
    return () => {
      clearAllTimers();
    };
  });

  const bubbleAlign = $derived.by(() => {
    if (context === 'sticky') return 'right';
    if (petX < 88) return 'left';
    if (petX > stageWidth - 136) return 'right';
    return 'center';
  });

  const stickyOffsetClass = $derived(
    skinId === 'craft-paper' ? 'is-craft-offset' : skinId === 'pixel-pet' ? 'is-pixel-offset' : ''
  );
</script>

{#if species}
  {#if context === 'empty'}
    <div
      class="pet-empty-box"
      data-pet={petId}
      data-species={species}
      data-ctx="empty"
      data-active-timers="0"
    >
      <PetSprite {species} pose="sit" mode="empty" />
      <p class="pet-empty-caption">{EMPTY_STATE_TEXT}</p>
    </div>
  {:else if context === 'sticky'}
    <div
      class={`pet-sticky-stage ${stickyOffsetClass}`}
      data-pet={petId}
      data-species={species}
      data-ctx="sticky"
      data-pose={pose}
      data-anim={anim}
      data-sleeping={effectiveSleeping ? 'true' : 'false'}
      data-active-timers={activeTimerCount}
    >
      {#if bubbleText}
        {#key bubbleKey}
          <div class="pet-bubble is-align-right is-sticky-bubble" role="status" aria-live="polite">
            {bubbleText}
          </div>
        {/key}
      {/if}

      {#if showHearts}
        {#key heartsKey}
          <div class="pet-hearts" aria-hidden="true">
            <svg class="pet-heart-item is-h1" viewBox="0 0 14 12" width="11" height="10">
              <path
                d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                fill="#FF6B93"
              />
            </svg>
            <svg class="pet-heart-item is-h2" viewBox="0 0 14 12" width="9" height="8">
              <path
                d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                fill="var(--accent, #ff84aa)"
              />
            </svg>
          </div>
        {/key}
      {/if}

      <button
        type="button"
        class="pet-actor is-sticky-actor"
        class:is-noninteractive={!interactive}
        class:is-anim-hop={anim === 'hop'}
        class:is-anim-roll={anim === 'roll'}
        class:is-anim-nod={anim === 'nod'}
        aria-label="桌面伙伴"
        tabindex={interactive ? 0 : -1}
        onmouseenter={handleStickyHover}
        onclick={triggerClickReaction}
      >
        <PetSprite {species} {pose} {anim} compact={true} />
      </button>
    </div>
  {:else if !hiddenByEmpty}
    <!-- context === 'drawer' -->
    <div
      bind:this={stageEl}
      class="pet-drawer-stage"
      data-pet={petId}
      data-species={species}
      data-ctx="drawer"
      data-pose={pose}
      data-anim={anim}
      data-sleeping={effectiveSleeping ? 'true' : 'false'}
      data-interactive={interactive ? 'true' : 'false'}
      data-active-timers={activeTimerCount}
    >
      <div
        class="pet-mover"
        class:is-mischief={mischiefActive}
        style={`transform:translate3d(${petX}px, ${-petBottom}px, 0);transition-duration:${moveDurationMs}ms;`}
      >
        <!-- Speech bubble (outside flipped container so text stays readable) -->
        {#if bubbleText}
          {#key bubbleKey}
            <div
              class="pet-bubble"
              class:is-align-left={bubbleAlign === 'left'}
              class:is-align-center={bubbleAlign === 'center'}
              class:is-align-right={bubbleAlign === 'right'}
              role="status"
              aria-live="polite"
            >
              {bubbleText}
            </div>
          {/key}
        {:else if pose === 'worried' && overdueCount > 0}
          <div
            class="pet-overdue-sign"
            class:is-align-left={bubbleAlign === 'left'}
            class:is-align-center={bubbleAlign === 'center'}
            class:is-align-right={bubbleAlign === 'right'}
            role="status"
          >
            <span class="overdue-badge-dot" aria-hidden="true">!</span>
            <span>{OVERDUE_SIGN_TEXT}</span>
            <span class="overdue-stick" aria-hidden="true"></span>
          </div>
        {/if}

        <!-- Sleeping Zzz bubble (finite 3-cycle float, then rests statically) -->
        {#if pose === 'sleep'}
          <div class="pet-zzz" aria-hidden="true">
            <span class="zzz-char is-z1">z</span>
            <span class="zzz-char is-z2">z</span>
            <span class="zzz-char is-z3">Z</span>
          </div>
        {/if}

        <!-- Completion floating hearts -->
        {#if showHearts}
          {#key heartsKey}
            <div class="pet-hearts" aria-hidden="true">
              <svg class="pet-heart-item is-h1" viewBox="0 0 14 12" width="12" height="10">
                <path
                  d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                  fill="#FF6B93"
                />
              </svg>
              <svg class="pet-heart-item is-h2" viewBox="0 0 14 12" width="10" height="9">
                <path
                  d="M7 11.2 C7 11.2 1 7.6 1 3.8 C1 1.8 2.6 0.5 4.4 0.5 C5.6 0.5 6.5 1.1 7 2.1 C7.5 1.1 8.4 0.5 9.6 0.5 C11.4 0.5 13 1.8 13 3.8 C13 7.6 7 11.2 7 11.2 Z"
                  fill="var(--accent, #ff84aa)"
                />
              </svg>
            </div>
          {/key}
        {/if}

        <!-- Mischief paw-pat sparkle indicator -->
        {#if showPatPuff}
          <span class="pet-pat-puff" aria-hidden="true">✦</span>
        {/if}

        <button
          bind:this={actorEl}
          type="button"
          class="pet-actor"
          class:is-noninteractive={!interactive || mischiefActive}
          class:is-anim-hop={anim === 'hop'}
          class:is-anim-celebrate={anim === 'celebrate'}
          class:is-anim-roll={anim === 'roll'}
          class:is-anim-nod={anim === 'nod'}
          class:is-anim-yawn={anim === 'yawn'}
          aria-label="桌面伙伴，点击互动"
          tabindex={interactive ? 0 : -1}
          onclick={triggerClickReaction}
        >
          <span class="pet-flip" class:is-facing-left={facing === 'left'}>
            <PetSprite {species} {pose} {anim} {eyeX} {eyeY} {walkCycles} />
          </span>
        </button>
      </div>
    </div>
  {/if}
{/if}

<style>
  /* Drawer full-overlay stage: strictly pointer-events: none outside pet body, below popovers (z-index 29) */
  .pet-drawer-stage {
    position: absolute;
    inset: 0;
    z-index: 12;
    pointer-events: none;
    overflow: hidden;
  }

  .pet-mover {
    position: absolute;
    left: 0;
    bottom: 0;
    width: 52px;
    height: 45px;
    pointer-events: none;
    will-change: transform;
    transition-property: transform;
    transition-timing-function: cubic-bezier(0.25, 0.8, 0.35, 1);
  }

  .pet-mover.is-mischief {
    z-index: 14;
  }

  .pet-mover.is-mischief .pet-actor {
    transform: scale(0.84);
    transform-origin: left bottom;
    pointer-events: none;
    cursor: default;
  }

  .pet-actor {
    position: relative;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    width: 52px;
    height: 45px;
    padding: 0;
    margin: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
    pointer-events: auto;
    outline: none;
    -webkit-tap-highlight-color: transparent;
  }

  .pet-actor.is-noninteractive {
    pointer-events: none;
    cursor: default;
  }

  .pet-actor:focus-visible {
    border-radius: 10px;
    box-shadow: 0 0 0 2px var(--accent);
  }

  .pet-flip {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    transform-origin: center bottom;
  }

  .pet-flip.is-facing-left {
    transform: scaleX(-1);
  }

  /* Sticky note corner stage (z-index 6, below skin picker 25 & never blocks toolbar/content) */
  .pet-sticky-stage {
    position: absolute;
    right: 6px;
    bottom: 4px;
    z-index: 6;
    width: 42px;
    height: 36px;
    pointer-events: none;
  }

  .pet-sticky-stage.is-craft-offset {
    right: 22px;
  }

  .pet-sticky-stage.is-pixel-offset {
    right: 10px;
    bottom: 8px;
  }

  .pet-actor.is-sticky-actor {
    width: 42px;
    height: 36px;
  }

  /* Empty state static illustration */
  .pet-empty-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 6px 8px 4px;
    pointer-events: none;
  }

  .pet-empty-caption {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--text-muted);
    text-align: center;
  }

  /* Speech Bubble (theme-token driven -> legible on all 9 skins) */
  .pet-bubble {
    position: absolute;
    bottom: calc(100% + 6px);
    max-width: 214px;
    width: max-content;
    padding: 5px 9px;
    border-radius: 10px;
    background: var(--bg-popover);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    font-size: 11px;
    line-height: 1.4;
    font-weight: 500;
    white-space: normal;
    word-break: break-word;
    pointer-events: none;
    animation: zm-pet-bubble-in 200ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .pet-bubble.is-sticky-bubble {
    max-width: 178px;
    font-size: 10.5px;
    padding: 4px 8px;
  }

  .pet-bubble.is-align-left,
  .pet-overdue-sign.is-align-left {
    left: 0;
    right: auto;
  }

  .pet-bubble.is-align-center,
  .pet-overdue-sign.is-align-center {
    left: 50%;
    transform: translateX(-50%);
  }

  .pet-bubble.is-align-right,
  .pet-overdue-sign.is-align-right {
    right: 0;
    left: auto;
  }

  /* Overdue Mini Signboard ("有事过期啦") */
  .pet-overdue-sign {
    position: absolute;
    bottom: calc(100% + 7px);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    width: max-content;
    padding: 3px 8px;
    border-radius: 7px;
    background: var(--bg-popover);
    color: var(--danger);
    border: 1.5px solid var(--danger);
    box-shadow: var(--shadow-popover);
    font-size: 10.5px;
    font-weight: 700;
    line-height: 1.3;
    white-space: nowrap;
    pointer-events: none;
    animation: zm-pet-bubble-in 220ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  .overdue-badge-dot {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--danger);
    color: #ffffff;
    font-size: 9px;
    font-weight: 800;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .overdue-stick {
    position: absolute;
    left: 50%;
    bottom: -7px;
    width: 2.5px;
    height: 7px;
    margin-left: -1.25px;
    border-radius: 1px;
    background: var(--danger);
  }

  /* Sleeping Zzz (FINITE 3 cycles -> completely static once asleep) */
  .pet-zzz {
    position: absolute;
    top: -12px;
    right: -4px;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    pointer-events: none;
    font-family: var(--font-sans);
    font-weight: 700;
    color: var(--accent);
  }

  .zzz-char {
    display: inline-block;
    line-height: 1;
    opacity: 0.72;
    animation: zm-pet-zzz-finite 1500ms ease-in-out 3 forwards;
  }

  .zzz-char.is-z1 {
    font-size: 9px;
    animation-delay: 0ms;
  }

  .zzz-char.is-z2 {
    font-size: 11px;
    animation-delay: 240ms;
  }

  .zzz-char.is-z3 {
    font-size: 13px;
    animation-delay: 480ms;
  }

  /* Floating completion hearts (FINITE 1 iteration) */
  .pet-hearts {
    position: absolute;
    top: -12px;
    left: 50%;
    width: 30px;
    height: 22px;
    margin-left: -15px;
    pointer-events: none;
  }

  .pet-heart-item {
    position: absolute;
    bottom: 0;
    opacity: 0;
  }

  .pet-heart-item.is-h1 {
    left: 3px;
    animation: zm-pet-heart-rise 900ms ease-out 1 forwards;
  }

  .pet-heart-item.is-h2 {
    right: 2px;
    animation: zm-pet-heart-rise-b 900ms ease-out 140ms 1 forwards;
  }

  /* Playful paw pat puff (FINITE 2 iterations) */
  .pet-pat-puff {
    position: absolute;
    right: -8px;
    top: 22px;
    font-size: 12px;
    line-height: 1;
    color: var(--accent);
    pointer-events: none;
    animation: zm-pet-puff 420ms ease-out 2 forwards;
  }

  /* Actor body animations — ALL strictly FINITE */
  .pet-actor.is-anim-hop {
    animation: zm-pet-hop 460ms cubic-bezier(0.22, 1, 0.36, 1) 2;
  }

  .pet-actor.is-anim-celebrate {
    animation: zm-pet-celebrate 980ms cubic-bezier(0.22, 1, 0.36, 1) 1;
  }

  .pet-actor.is-anim-roll {
    animation: zm-pet-roll 900ms cubic-bezier(0.32, 0.9, 0.35, 1) 1;
  }

  .pet-actor.is-anim-nod {
    animation: zm-pet-nod 420ms ease-in-out 2;
  }

  .pet-actor.is-anim-yawn {
    animation: zm-pet-yawn 1100ms ease-in-out 1;
  }

  @keyframes zm-pet-bubble-in {
    from {
      opacity: 0;
      margin-bottom: -4px;
    }
    to {
      opacity: 1;
      margin-bottom: 0;
    }
  }

  @keyframes zm-pet-zzz-finite {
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

  @keyframes zm-pet-heart-rise {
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

  @keyframes zm-pet-heart-rise-b {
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

  @keyframes zm-pet-puff {
    0% {
      opacity: 0;
      transform: scale(0.5);
    }
    45% {
      opacity: 1;
      transform: translate3d(3px, -2px, 0) scale(1.15);
    }
    100% {
      opacity: 0;
      transform: translate3d(6px, -4px, 0) scale(0.8);
    }
  }

  @keyframes zm-pet-hop {
    0%,
    100% {
      transform: translate3d(0, 0, 0) scale(1, 1);
    }
    20% {
      transform: translate3d(0, 1px, 0) scale(1.06, 0.94);
    }
    52% {
      transform: translate3d(0, -10px, 0) scale(0.96, 1.05);
    }
    82% {
      transform: translate3d(0, 1px, 0) scale(1.04, 0.96);
    }
  }

  @keyframes zm-pet-celebrate {
    0% {
      transform: translate3d(0, 0, 0) rotate(0deg) scale(1);
    }
    25% {
      transform: translate3d(0, -11px, 0) rotate(-14deg) scale(1.05);
    }
    55% {
      transform: translate3d(0, -14px, 0) rotate(360deg) scale(1.08);
    }
    82% {
      transform: translate3d(0, 1px, 0) rotate(360deg) scale(1.04, 0.95);
    }
    100% {
      transform: translate3d(0, 0, 0) rotate(360deg) scale(1);
    }
  }

  @keyframes zm-pet-roll {
    0% {
      transform: translate3d(0, 0, 0) rotate(0deg);
    }
    30% {
      transform: translate3d(-4px, -2px, 0) rotate(-150deg);
    }
    68% {
      transform: translate3d(5px, -1px, 0) rotate(-360deg);
    }
    100% {
      transform: translate3d(0, 0, 0) rotate(-360deg);
    }
  }

  @keyframes zm-pet-nod {
    0%,
    100% {
      transform: translate3d(0, 0, 0);
    }
    45% {
      transform: translate3d(0, -4px, 0);
    }
  }

  @keyframes zm-pet-yawn {
    0%,
    100% {
      transform: scale(1, 1);
    }
    40% {
      transform: scale(1.04, 1.07);
    }
    70% {
      transform: scale(1.02, 1.05);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pet-mover {
      transition-duration: 0ms !important;
    }

    .pet-bubble,
    .pet-overdue-sign,
    .zzz-char,
    .pet-heart-item,
    .pet-pat-puff,
    .pet-actor.is-anim-hop,
    .pet-actor.is-anim-celebrate,
    .pet-actor.is-anim-roll,
    .pet-actor.is-anim-nod,
    .pet-actor.is-anim-yawn {
      animation: none !important;
    }

    .pet-heart-item.is-h1 {
      opacity: 1;
      transform: translate3d(0, -6px, 0);
    }
  }
</style>
