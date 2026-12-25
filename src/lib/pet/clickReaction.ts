import type { HabitProfile, PetAnim, PetPose, PetSpecies } from './species';
import { isRestPose, type RestPose } from './restPose';
import { isRollAllowedForSpecies } from './xiaoman/clips';

/** Minimum time between consecutive small-reaction anim changes to prevent sub-200ms jitter on rapid spam clicks. */
export const SMALL_CLICK_LOCK_MS = 220;
/** Click streak expires if user pauses clicking longer than this window. */
export const CLICK_COMBO_RESET_MS = 5500;
/** Minimum interval between bubble text updates during rapid clicks so text does not flicker. */
export const CLICK_BUBBLE_THROTTLE_MS = 650;

/**
 * Canonical visual completion duration (ms) for every finite `PetAnim`.
 * Guarantees neither SVG CSS animations nor Xiaoman sprite-sheet animations are cut off before finishing.
 */
export function resolveAnimDurationMs(anim: PetAnim, species: PetSpecies): number {
  const isXiaoman = species === 'xiaoman';
  switch (anim) {
    case 'perk':
      return 1500;
    case 'tilt':
      return 1550;
    case 'nod':
      return 1650;
    case 'shy':
      return 1500;
    case 'pat':
      return 1500;
    case 'hop':
      return isXiaoman ? 1450 : 1050;
    case 'celebrate':
      return isXiaoman ? 1500 : 1150;
    case 'land':
      return 400;
    case 'pickup':
      return 190;
    case 'mantle':
      return 360;
    case 'alert':
      return isXiaoman ? 1350 : 580;
    case 'stretch':
      return isXiaoman ? 3000 : 2150;
    case 'lick-paw':
      return isXiaoman ? 2550 : 1950;
    case 'knead':
      return isXiaoman ? 2750 : 1920;
    case 'loaf':
      return 2550;
    case 'pounce':
      return isXiaoman ? 2200 : 1400;
    case 'push-ball':
      return isXiaoman ? 2200 : 1550;
    case 'bat-edge':
      return isXiaoman ? 2200 : 1550;
    case 'snub':
      return isXiaoman ? 2000 : 1750;
    case 'chase-tail':
      return 1950;
    case 'dig':
      return 1550;
    case 'wait-lie':
      return 2400;
    case 'fetch-ball':
      return 2050;
    case 'greet':
      return 1850;
    case 'wag':
      return 1800;
    case 'pixel-beep':
      return 1750;
    case 'pixel-scan':
      return 1800;
    case 'pixel-charge':
      return 1850;
    case 'roll':
      return isXiaoman ? 3050 : 1100;
    case 'eat':
      return isXiaoman ? 2650 : 1350;
    case 'wave':
      return isXiaoman ? 2200 : 1550;
    case 'yawn':
      return isXiaoman ? 2950 : 2350;
    case 'pout':
      return isXiaoman ? 2000 : 1800;
    case 'worried-shake':
      return isXiaoman ? 2200 : 1250;
    case 'scratch':
      return isXiaoman ? 2200 : 1750;
    default:
      return 1000;
  }
}

export function isSmallClickReactionAnim(anim: PetAnim): boolean {
  return (
    anim === 'tilt' ||
    anim === 'perk' ||
    anim === 'nod' ||
    anim === 'shy' ||
    anim === 'pat'
  );
}

export function isBigActionAnim(anim: PetAnim): boolean {
  return (
    anim === 'stretch' ||
    anim === 'lick-paw' ||
    anim === 'roll' ||
    anim === 'hop' ||
    anim === 'celebrate' ||
    anim === 'eat' ||
    anim === 'knead' ||
    anim === 'pounce' ||
    anim === 'push-ball' ||
    anim === 'bat-edge' ||
    anim === 'snub' ||
    anim === 'chase-tail' ||
    anim === 'dig' ||
    anim === 'fetch-ball' ||
    anim === 'greet' ||
    anim === 'wag' ||
    anim === 'wave' ||
    anim === 'scratch' ||
    anim === 'yawn' ||
    anim === 'pixel-beep' ||
    anim === 'pixel-scan' ||
    anim === 'pixel-charge'
  );
}

/**
 * Progressive small in-place reactions (steps 0..3).
 * Pose ALWAYS remains the current rest pose (`stand` / `sit` / `lie`), never swapping to another pose.
 */
export const SMALL_CLICK_ANIMS: Readonly<Record<HabitProfile, readonly PetAnim[]>> = {
  cat: ['perk', 'tilt', 'pat', 'shy'],
  puppy: ['perk', 'nod', 'tilt', 'pat'],
  pixel: ['perk', 'nod', 'tilt', 'shy']
};

export interface BigClickActionDef {
  pose: PetPose;
  anim: PetAnim;
}

/**
 * Big click actions triggered only after several consecutive clicks (step 4 of every 5-click cycle).
 * Must play to full visual completion without being interrupted by further clicks.
 */
export const BIG_CLICK_ACTIONS: Readonly<Record<HabitProfile, readonly BigClickActionDef[]>> = {
  cat: [
    { pose: 'stand', anim: 'stretch' },
    { pose: 'sit', anim: 'lick-paw' },
    { pose: 'happy', anim: 'roll' },
    { pose: 'lie', anim: 'knead' },
    { pose: 'sit', anim: 'scratch' },
    { pose: 'sit', anim: 'wave' },
    { pose: 'sit', anim: 'yawn' },
    { pose: 'happy', anim: 'pounce' }
  ],
  puppy: [
    { pose: 'happy', anim: 'hop' },
    { pose: 'happy', anim: 'chase-tail' },
    { pose: 'happy', anim: 'roll' },
    { pose: 'happy', anim: 'wag' },
    { pose: 'sit', anim: 'wave' },
    { pose: 'sit', anim: 'scratch' },
    { pose: 'stand', anim: 'dig' },
    { pose: 'sit', anim: 'yawn' }
  ],
  pixel: [
    { pose: 'happy', anim: 'pixel-beep' },
    { pose: 'stand', anim: 'pixel-scan' },
    { pose: 'happy', anim: 'hop' },
    { pose: 'happy', anim: 'roll' },
    { pose: 'sit', anim: 'wave' },
    { pose: 'happy', anim: 'pixel-charge' }
  ]
};

/** Fallback big click actions if Xiaoman roll is ever disabled (matches Rust `species_big_action_sequence`). */
const XIAOMAN_NO_ROLL_BIG_ACTIONS: readonly BigClickActionDef[] = [
  { pose: 'stand', anim: 'stretch' },
  { pose: 'sit', anim: 'lick-paw' },
  { pose: 'sit', anim: 'knead' },
  { pose: 'sit', anim: 'scratch' },
  { pose: 'sit', anim: 'wave' },
  { pose: 'sit', anim: 'yawn' },
  { pose: 'stand', anim: 'pounce' }
];

export function getBigClickActions(
  profile: HabitProfile,
  species: PetSpecies
): readonly BigClickActionDef[] {
  if (species === 'xiaoman' && !isRollAllowedForSpecies(species)) {
    return XIAOMAN_NO_ROLL_BIG_ACTIONS;
  }
  return BIG_CLICK_ACTIONS[profile];
}

export interface ClickState {
  combo: number;
  bigCycle: number;
  lastClickAt: number;
  smallLockUntil: number;
  bigActionUntil: number;
  lastBubbleAt: number;
}

export function createClickState(): ClickState {
  return {
    combo: 0,
    bigCycle: 0,
    lastClickAt: 0,
    smallLockUntil: 0,
    bigActionUntil: 0,
    lastBubbleAt: 0
  };
}

export interface ClickReactionResult {
  kind: 'busy-big' | 'throttled-small' | 'small' | 'big';
  pose: PetPose;
  anim: PetAnim;
  durationMs: number;
  shouldEmitHearts: boolean;
  shouldUpdateBubble: boolean;
  affectionDelta: number;
}

/**
 * Pure progressive click evaluator (mirrors Rust `PetRuntime::handle_species_click`).
 * - Clicks 1..4: distinct in-place small reactions (`perk`/`tilt`/`nod`/`shy`/`pat`) keeping current `stand`/`sit`/`lie`.
 * - Click 5: one full non-interruptible big action (`stretch`/`lick-paw`/`roll`/`hop`/etc.).
 * - Clicks while a big action is active: hearts + throttled bubble only, NEVER interrupts pose/anim.
 */
export function evaluateProgressiveClick(
  state: ClickState,
  opts: {
    now: number;
    profile: HabitProfile;
    species: PetSpecies;
    currentPose: PetPose;
    currentAnim: PetAnim;
    lastRestPose: RestPose;
    composeMode?: boolean;
  }
): ClickReactionResult {
  const { now, profile, species, currentPose, currentAnim, lastRestPose, composeMode = false } =
    opts;

  // 1. Active big action -> NEVER interrupt; give lightweight feedback only
  if (now < state.bigActionUntil) {
    state.lastClickAt = now;
    const shouldUpdateBubble = now - state.lastBubbleAt >= CLICK_BUBBLE_THROTTLE_MS;
    if (shouldUpdateBubble) state.lastBubbleAt = now;
    return {
      kind: 'busy-big',
      pose: currentPose,
      anim: currentAnim,
      durationMs: Math.max(0, state.bigActionUntil - now),
      shouldEmitHearts: true,
      shouldUpdateBubble,
      affectionDelta: 1
    };
  }

  // Reset streak after calm pause
  if (state.lastClickAt > 0 && now - state.lastClickAt > CLICK_COMBO_RESET_MS) {
    state.combo = 0;
  }
  state.lastClickAt = now;

  // 2. Sub-220ms spam during small reaction -> keep current in-place anim steady, still give hearts
  if (now < state.smallLockUntil && isSmallClickReactionAnim(currentAnim)) {
    return {
      kind: 'throttled-small',
      pose: currentPose,
      anim: currentAnim,
      durationMs: 0,
      shouldEmitHearts: true,
      shouldUpdateBubble: false,
      affectionDelta: 1
    };
  }

  const baseRestPose: RestPose = composeMode
    ? 'sit'
    : isRestPose(currentPose)
      ? currentPose
      : lastRestPose;

  const step = state.combo % 5;
  state.combo += 1;

  if (step < 4) {
    const seq = SMALL_CLICK_ANIMS[profile];
    const anim = seq[step % seq.length];
    const durationMs = resolveAnimDurationMs(anim, species);
    state.smallLockUntil = now + SMALL_CLICK_LOCK_MS;
    const shouldUpdateBubble = step === 0 || step === 2 || now - state.lastBubbleAt >= 2000;
    if (shouldUpdateBubble) state.lastBubbleAt = now;
    return {
      kind: 'small',
      pose: baseRestPose,
      anim,
      durationMs,
      shouldEmitHearts: true,
      shouldUpdateBubble,
      affectionDelta: 1
    };
  }

  // Step 4 -> full non-interruptible big action
  const bigList = getBigClickActions(profile, species);
  const chosen = bigList[state.bigCycle % bigList.length];
  state.bigCycle += 1;
  const pose: PetPose = composeMode && chosen.pose === 'stand' ? 'sit' : chosen.pose;
  const durationMs = resolveAnimDurationMs(chosen.anim, species);
  state.bigActionUntil = now + durationMs;
  state.smallLockUntil = 0;
  state.lastBubbleAt = now;

  return {
    kind: 'big',
    pose,
    anim: chosen.anim,
    durationMs,
    shouldEmitHearts: true,
    shouldUpdateBubble: true,
    affectionDelta: chosen.anim === 'roll' ? 2 : 1
  };
}
