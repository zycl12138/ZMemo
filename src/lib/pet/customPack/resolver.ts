import type { CustomPetPackDto, PetPackStateSpecDto } from '../../ipc/types';
import type { PetAnim, PetPose } from '../species';

/**
 * Pure TypeScript state resolver & frame-pacing engine for local custom pet packs.
 * - Zero DOM/browser/asset imports so Node regression tests can execute directly.
 * - Strictly enforces ZMemo AGENTS.md performance redlines:
 *   - Idle states <= 5 fps (`CUSTOM_IDLE_MIN_STEP_MS >= 200 ms`)
 *   - Interactive / locomotion states <= 30 fps (`CUSTOM_INTERACTIVE_MIN_STEP_MS >= 33 ms`)
 *   - Zero-ghosting cross-state optical bridge step >= 33 ms (`CUSTOM_BRIDGE_STEP_MS = 38 ms`)
 *   - Single-frame states return `0 ms` (0 timers / 0 idle redraws)
 */

export const CUSTOM_IDLE_MIN_STEP_MS = 200;
export const CUSTOM_INTERACTIVE_MIN_STEP_MS = 33;
export const CUSTOM_BRIDGE_STEP_MS = 38;
export const CUSTOM_LOCOMOTION_MAX_STEP_MS = 280;

export const IDLE_LIKE_CUSTOM_STATES: ReadonlySet<string> = new Set([
  'idle',
  'stand',
  'sit',
  'lie',
  'loaf',
  'sleep'
]);

export const LOCOMOTION_CUSTOM_STATES: ReadonlySet<string> = new Set([
  'walk',
  'trot',
  'run'
]);

export const CUSTOM_IDLE_MICRO_CANDIDATES = [
  'blink_purr',
  'yawn',
  'groom',
  'stretch',
  'scratch'
] as const;

export interface CustomPackSceneInput {
  pose: PetPose;
  anim?: PetAnim | string;
  peek?: boolean;
  sleeping?: boolean;
}

export interface ResolvedCustomPackState {
  stateKey: string;
  spec: PetPackStateSpecDto;
  isIdleLike: boolean;
}

export function isIdleLikeCustomState(stateKey: string): boolean {
  return IDLE_LIKE_CUSTOM_STATES.has(stateKey);
}

export function isLocomotionCustomState(stateKey: string): boolean {
  return LOCOMOTION_CUSTOM_STATES.has(stateKey);
}

function poseFallbackChain(pose: PetPose): string[] {
  switch (pose) {
    case 'sit':
      return ['sit', 'loaf', 'stand', 'idle'];
    case 'lie':
      return ['lie', 'loaf', 'sit', 'idle'];
    case 'sleep':
      return ['sleep', 'lie', 'loaf', 'idle'];
    case 'walk':
      return ['walk', 'trot', 'run', 'idle'];
    case 'happy':
      return ['happy', 'blink_purr', 'stand', 'idle'];
    case 'worried':
      return ['worried', 'pout', 'loaf', 'sit', 'idle'];
    case 'petted':
      return ['petted', 'blink_purr', 'happy', 'sit', 'idle'];
    case 'climb':
      return ['climb', 'walk', 'idle'];
    case 'dangle':
      return ['dangle', 'fall', 'walk', 'idle'];
    case 'fall':
      return ['fall', 'pounce', 'dangle', 'walk', 'idle'];
    case 'stand':
    default:
      return ['stand', 'idle'];
  }
}

function buildStateCandidates(input: CustomPackSceneInput): string[] {
  const pose = input.pose;
  const anim = (input.anim ?? 'none').trim().toLowerCase();
  const peek = Boolean(input.peek);
  const sleeping = Boolean(input.sleeping);

  // 1. High-priority physical states (drag / airborne / climb)
  if (pose === 'dangle' || anim === 'dangle' || anim === 'pickup') {
    return ['dangle', 'fall', 'walk', 'idle'];
  }
  if (pose === 'fall') {
    return ['fall', 'pounce', 'dangle', 'walk', 'idle'];
  }
  if (pose === 'climb' || anim === 'climb' || anim === 'mantle') {
    return ['climb', 'walk', 'idle'];
  }

  // 2. Edge peek (compose capsule / box-hide / peek-edge)
  if (
    peek &&
    anim !== 'hop' &&
    anim !== 'celebrate' &&
    anim !== 'land' &&
    anim !== 'walk' &&
    anim !== 'run'
  ) {
    return ['peek', 'sit', 'stand', 'idle'];
  }

  // 3. Sleep & sleepy yawn
  if (sleeping || pose === 'sleep') {
    if (anim === 'yawn') {
      return ['yawn', 'sleep', 'lie', 'loaf', 'idle'];
    }
    return ['sleep', 'lie', 'loaf', 'idle'];
  }

  // 4. Locomotion (run / trot / walk)
  if (anim === 'run') {
    return ['run', 'trot', 'walk', 'idle'];
  }
  if (anim === 'trot') {
    return ['trot', 'run', 'walk', 'idle'];
  }
  if (pose === 'walk' || anim === 'walk') {
    return ['walk', 'trot', 'run', 'idle'];
  }

  // 5. Direct petting / purring
  if (pose === 'petted' || anim === 'petted' || anim === 'blink_purr') {
    return ['petted', 'blink_purr', 'happy', 'sit', 'idle'];
  }

  // 6. Full 20+ Xiaoman-grade realistic action mapping & fallback chains
  switch (anim) {
    case 'stretch':
      return ['stretch', 'stand', 'idle'];
    case 'lick-paw':
    case 'groom':
      return ['groom', 'sit', 'idle'];
    case 'yawn':
      return ['yawn', 'sleep', 'lie', 'idle'];
    case 'knead':
      return ['knead', 'loaf', 'lie', 'happy', 'idle'];
    case 'scratch':
      return ['scratch', 'sit', 'idle'];
    case 'worried-shake':
      return ['worried', 'scratch', 'pout', 'sit', 'idle'];
    case 'eat':
    case 'munch':
      return ['eat', 'happy', 'sit', 'idle'];
    case 'push-ball':
    case 'bat-edge':
    case 'bat_paw':
    case 'wave':
    case 'greet':
      return ['bat_paw', 'happy', 'stand', 'idle'];
    case 'roll':
    case 'belly_roll':
      return ['belly_roll', 'happy', 'lie', 'idle'];
    case 'pounce':
      return ['pounce', 'happy', 'run', 'walk', 'idle'];
    case 'hop':
    case 'celebrate':
    case 'wag':
    case 'fetch-ball':
      return ['happy', 'pounce', 'bat_paw', 'stand', 'idle'];
    case 'alert':
    case 'perk':
      return ['alert', 'stand', 'sit', 'idle'];
    case 'pout':
    case 'snub':
      return ['pout', 'worried', 'sit', 'idle'];
    case 'loaf':
    case 'wait-lie':
      return ['loaf', 'sit', 'lie', 'idle'];
    case 'stand_to_lie':
      return ['stand_to_lie', 'lie', 'loaf', 'sit', 'idle'];
    case 'shy':
    case 'pat':
      return ['blink_purr', 'happy', ...poseFallbackChain(pose)];
    case 'chase-tail':
    case 'dig':
      return ['happy', 'walk', 'idle'];
    case 'pixel-beep':
    case 'pixel-scan':
      return ['alert', 'happy', 'stand', 'idle'];
    case 'pixel-charge':
      return ['eat', 'sleep', 'idle'];
    case 'tilt':
    case 'nod':
    case 'type':
    case 'land':
    case 'none':
    case '':
      break;
    default:
      // Allow direct custom state keys when provided explicitly in anim
      return [anim, ...poseFallbackChain(pose)];
  }

  return poseFallbackChain(pose);
}

/**
 * Resolve the best available state in `pack.states` for the current `(pose, anim, peek, sleeping)`
 * using intelligent fallback chains so even a 1-frame minimal `{ states: { idle } }` pack runs
 * cleanly with zero errors.
 */
export function resolveCustomPackState(
  pack: CustomPetPackDto,
  input: CustomPackSceneInput
): ResolvedCustomPackState {
  const states = pack.states ?? {};
  const candidates = buildStateCandidates(input);

  for (const key of candidates) {
    const spec = states[key];
    if (spec && typeof spec.src === 'string' && spec.src.trim().length > 0) {
      return {
        stateKey: key,
        spec,
        isIdleLike: isIdleLikeCustomState(key)
      };
    }
  }

  // Last-resort fallback: first valid state entry in pack, or safe static stub
  for (const [key, spec] of Object.entries(states)) {
    if (spec && typeof spec.src === 'string' && spec.src.trim().length > 0) {
      return {
        stateKey: key,
        spec,
        isIdleLike: isIdleLikeCustomState(key)
      };
    }
  }

  return {
    stateKey: 'idle',
    spec: {
      src: pack.previewSrc || '',
      cols: 1,
      rows: 1,
      frameCount: 1,
      fps: 1,
      loop: false
    },
    isIdleLike: true
  };
}

/**
 * Optional natural posture transition state (e.g. `stand_to_lie`) when moving from upright
 * postures into lying/sleeping postures on professional packs that supply `stand_to_lie`.
 */
export function resolveCustomTransitionState(
  pack: CustomPetPackDto,
  fromStateKey: string | null,
  toStateKey: string
): string | null {
  if (!fromStateKey || fromStateKey === toStateKey) return null;
  const fromUpright =
    fromStateKey === 'idle' ||
    fromStateKey === 'stand' ||
    fromStateKey === 'walk' ||
    fromStateKey === 'trot' ||
    fromStateKey === 'run';
  const toLying =
    toStateKey === 'lie' || toStateKey === 'loaf' || toStateKey === 'sleep';
  if (fromUpright && toLying) {
    const spec = pack.states?.stand_to_lie;
    if (spec && spec.src && spec.frameCount > 1) {
      return 'stand_to_lie';
    }
  }
  return null;
}

/**
 * Compute discrete timer interval (ms) for a resolved custom pack state.
 * - Returns `0` for single-frame states (`frameCount <= 1`) -> strictly ZERO timers.
 * - Idle-like states (`idle/stand/sit/lie/loaf/sleep`) are clamped to `>= CUSTOM_IDLE_MIN_STEP_MS` (200ms, <= 5fps).
 * - Locomotion states (`walk/trot/run`) scale dynamically by `moveSpeed / walkSpeedRef` to prevent
 *   foot-sliding, clamped to `[CUSTOM_INTERACTIVE_MIN_STEP_MS, 280]`.
 * - Other interactive states are clamped to `>= CUSTOM_INTERACTIVE_MIN_STEP_MS` (33ms, <= 30fps).
 */
export function resolveCustomStateStepMs(
  stateKey: string,
  spec: PetPackStateSpecDto,
  moveSpeed?: number,
  walkSpeedRef?: number
): number {
  if (!spec || !Number.isFinite(spec.frameCount) || spec.frameCount <= 1) {
    return 0;
  }

  const idleLike = isIdleLikeCustomState(stateKey);
  const safeFps =
    typeof spec.fps === 'number' && Number.isFinite(spec.fps) && spec.fps > 0
      ? spec.fps
      : idleLike
        ? 4
        : 8;

  const baseStepMs = Math.round(1000 / safeFps);

  if (idleLike) {
    return Math.max(CUSTOM_IDLE_MIN_STEP_MS, baseStepMs);
  }

  if (isLocomotionCustomState(stateKey)) {
    let stepMs = baseStepMs;
    if (typeof moveSpeed === 'number' && Number.isFinite(moveSpeed) && moveSpeed > 0) {
      const safeRef =
        typeof walkSpeedRef === 'number' && Number.isFinite(walkSpeedRef) && walkSpeedRef > 0
          ? walkSpeedRef
          : 72;
      const speedRatio = moveSpeed / safeRef;
      if (speedRatio > 0) {
        stepMs = Math.round(baseStepMs / speedRatio);
      }
    }
    return Math.max(
      CUSTOM_INTERACTIVE_MIN_STEP_MS,
      Math.min(CUSTOM_LOCOMOTION_MAX_STEP_MS, stepMs)
    );
  }

  return Math.max(CUSTOM_INTERACTIVE_MIN_STEP_MS, baseStepMs);
}

/**
 * Pick an occasional awake idle micro-action (`blink_purr / yawn / groom / stretch / scratch`)
 * when `pack.idleMicroActions` is enabled and the pack provides at least one such state.
 */
export function pickCustomIdleMicroState(
  pack: CustomPetPackDto,
  seed?: number
): string | null {
  if (!pack.idleMicroActions) return null;
  const states = pack.states ?? {};
  const available: string[] = [];
  for (const key of CUSTOM_IDLE_MICRO_CANDIDATES) {
    const spec = states[key];
    if (spec && typeof spec.src === 'string' && spec.src.trim().length > 0) {
      available.push(key);
    }
  }
  if (available.length === 0) return null;

  let index: number;
  if (typeof seed === 'number' && Number.isFinite(seed)) {
    if (seed >= 0 && seed < 1) {
      index = Math.floor(seed * available.length);
    } else {
      index = Math.abs(Math.trunc(seed)) % available.length;
    }
  } else {
    index = Math.floor(Math.random() * available.length);
  }
  return available[Math.max(0, Math.min(available.length - 1, index))] ?? null;
}
