import { CLIPS, isLocomotionClip, type AtlasId, type ClipId } from './clips';

export type BridgeStyle = 'snappy' | 'gentle' | 'settle';

export type TransitionSegment =
  | {
      /** Real photographed atlas frames (0% crossfade!). */
      kind: 'frames';
      atlas: AtlasId;
      frames: readonly number[];
      frameMs: number;
    }
  | {
      /** Finite opaque-overlap 2D optical bridge (~3-5 discrete steps, 95-100% solid body). */
      kind: 'bridge';
      toAtlas: AtlasId;
      toFrame: number;
      durationMs: number;
      steps: number;
      style: BridgeStyle;
    };

export interface TransitionPlan {
  segments: TransitionSegment[];
  /** True when the route itself already lands on the target's settled pose (e.g. `sit/loaf -> sleep[7]`). */
  skipsTargetPlay: boolean;
  /** Optional starting index inside the destination clip's `frames` array (used for walk<->trot phase lock). */
  targetStartIdx: number;
}

const URGENT_CLIPS = new Set<ClipId>(['dangle', 'climb', 'peek', 'airborne']);
const SIT_ANCHOR_CLIPS = new Set<ClipId>([
  'groom',
  'yawn',
  'bat_paw',
  'scratch',
  'eat',
  'alert',
  'pet_purr'
]);
const STAND_ANCHOR_CLIPS = new Set<ClipId>(['stretch', 'pounce', 'hop', 'knead', 'walk', 'trot']);
const LOAF_ANCHOR_CLIPS = new Set<ClipId>(['belly_roll', 'pout']);

function entryFrameOf(clip: ClipId): number {
  if (clip === 'sit') return 0;
  if (clip === 'loaf') return 2;
  if (clip === 'sleep') return 0;
  if (clip === 'airborne') return 4;
  if (clip === 'hop') return 3;
  return CLIPS[clip].frames[0] ?? 0;
}

function bridgeSegment(
  toAtlas: AtlasId,
  toFrame: number,
  durationMs: number,
  steps: number,
  style: BridgeStyle
): TransitionSegment {
  return { kind: 'bridge', toAtlas, toFrame, durationMs, steps, style };
}

function framesSegment(
  atlas: AtlasId,
  frames: readonly number[],
  frameMs: number
): TransitionSegment {
  return { kind: 'frames', atlas, frames, frameMs };
}

/**
 * When leaving `walk` or `trot` mid-stride, advance 1-2 quick frames (<=120ms) to a planted
 * 4-paw stance frame so paws never freeze mid-air before bridging into the next action.
 */
function locomotionPlantFrames(clip: 'walk' | 'trot', curFrame: number): number[] {
  const safeF = ((curFrame % 8) + 8) % 8;
  if (clip === 'walk') {
    if (safeF === 0 || safeF === 7) return [];
    if (safeF === 6) return [0];
    if (safeF === 5) return [6, 0];
    return [Math.min(6, safeF + 1), 0];
  }
  if (safeF === 7 || safeF === 0) return [];
  if (safeF === 6) return [7];
  if (safeF === 5) return [6, 7];
  return [Math.min(6, safeF + 1), 7];
}

function isSitTier(clip: ClipId): boolean {
  return clip === 'sit' || SIT_ANCHOR_CLIPS.has(clip);
}

function isStandTier(clip: ClipId): boolean {
  return clip === 'stand' || STAND_ANCHOR_CLIPS.has(clip);
}

function isLoafTier(clip: ClipId): boolean {
  return clip === 'loaf' || LOAF_ANCHOR_CLIPS.has(clip);
}

/**
 * Plan a natural, real-cat-paced pose-graph transition from `(fromClip, fromFrame)` -> `toClip`.
 * - Uses the dedicated 8-frame `stand_to_lie` atlas (F0 stand -> F3 sit -> F4..F7 crouch & lie down)
 *   for authentic bidirectional stand <-> sit <-> loaf transitions (forward = lie down, reverse = stand up!).
 * - Uses the 8-frame `sleep` atlas (F3..F7) to gently lower head, close eyes, and curl asleep (and reverse on wake!).
 * - Urgent states (`dangle`, `climb`, `peek`) use snappy 90ms direct bridges.
 * - Reduced motion returns an empty instant-cut plan (0ms).
 */
export function planTransition(
  fromClip: ClipId,
  fromFrame: number,
  toClip: ClipId,
  reduced: boolean
): TransitionPlan {
  if (reduced || fromClip === toClip) {
    return { segments: [], skipsTargetPlay: false, targetStartIdx: 0 };
  }

  const targetDef = CLIPS[toClip];
  const targetEntry = entryFrameOf(toClip);

  // 1a. Landing from mid-air righting glide (`airborne -> ground`): catch 4 paws via `pounce[6]` then settle!
  if (fromClip === 'airborne' && !URGENT_CLIPS.has(toClip)) {
    const destFrame = toClip === 'sleep' ? targetDef.settleFrame : targetEntry;
    return {
      segments: [
        framesSegment('pounce', [6], 70),
        bridgeSegment(targetDef.atlas, destFrame, 110, 6, 'snappy')
      ],
      skipsTargetPlay: toClip === 'sleep',
      targetStartIdx: 0
    };
  }

  // 1b. Urgent physical states (drag, wall climb, edge peek, entering airborne): silky 100ms 5-step bridge
  if (URGENT_CLIPS.has(fromClip) || URGENT_CLIPS.has(toClip)) {
    const destFrame = toClip === 'sleep' ? targetDef.settleFrame : targetEntry;
    return {
      segments: [bridgeSegment(targetDef.atlas, destFrame, 100, 5, 'snappy')],
      skipsTargetPlay: toClip === 'sleep',
      targetStartIdx: 0
    };
  }

  // 2. Phase-locked walk <-> trot switch
  if (isLocomotionClip(fromClip) && isLocomotionClip(toClip)) {
    const nextIdx = (fromFrame + 1) % targetDef.frames.length;
    const nextFrame = targetDef.frames[nextIdx] ?? 0;
    return {
      segments: [bridgeSegment(targetDef.atlas, nextFrame, 105, 5, 'snappy')],
      skipsTargetPlay: false,
      targetStartIdx: nextIdx
    };
  }

  // 3. Leaving walk / trot: plant paws first, then transition smoothly through `stand_to_lie` when sitting/lying
  if (fromClip === 'walk' || fromClip === 'trot') {
    const plant = locomotionPlantFrames(fromClip, fromFrame);
    const segments: TransitionSegment[] = [];
    if (plant.length > 0) {
      segments.push(framesSegment(CLIPS[fromClip].atlas, plant, 60));
    }
    if (toClip === 'stand') {
      // Walk/trot carry the tail high; enter `stand_idle[2]` (tail high) so it lowers gently with a slow blink!
      segments.push(bridgeSegment('stand_idle', 2, 130, 6, 'gentle'));
      return { segments, skipsTargetPlay: false, targetStartIdx: 2 };
    }
    if (isSitTier(toClip)) {
      segments.push(bridgeSegment('stand_to_lie', 0, 115, 6, 'gentle'));
      segments.push(framesSegment('stand_to_lie', [1, 2, 3], 110));
      segments.push(bridgeSegment(targetDef.atlas, targetEntry, 115, 6, 'settle'));
      return { segments, skipsTargetPlay: false, targetStartIdx: 0 };
    }
    if (isLoafTier(toClip)) {
      segments.push(bridgeSegment('stand_to_lie', 0, 115, 6, 'gentle'));
      segments.push(framesSegment('stand_to_lie', [1, 2, 3, 4, 5, 7], 108));
      segments.push(bridgeSegment(targetDef.atlas, targetEntry, 115, 6, 'settle'));
      return { segments, skipsTargetPlay: false, targetStartIdx: 0 };
    }
    if (toClip === 'sleep') {
      segments.push(bridgeSegment('stand_to_lie', 0, 115, 6, 'gentle'));
      segments.push(framesSegment('stand_to_lie', [1, 2, 3, 4, 5, 7], 108));
      segments.push(bridgeSegment('sleep', 3, 125, 6, 'settle'));
      segments.push(framesSegment('sleep', [4, 5, 6, 7], 140));
      return { segments, skipsTargetPlay: true, targetStartIdx: 0 };
    }
    segments.push(bridgeSegment(targetDef.atlas, targetEntry, 135, 7, 'gentle'));
    return { segments, skipsTargetPlay: false, targetStartIdx: 0 };
  }

  // 4. Waking up from curled `sleep`: gently lift head & open eyes through every frame, then rise!
  if (fromClip === 'sleep') {
    if (toClip === 'loaf') {
      return {
        segments: [framesSegment('sleep', [6, 5, 4, 3, 2], 110)],
        skipsTargetPlay: false,
        targetStartIdx: 0
      };
    }
    if (isLoafTier(toClip)) {
      return {
        segments: [
          framesSegment('sleep', [6, 5, 4, 3, 2], 105),
          bridgeSegment(targetDef.atlas, targetEntry, 120, 6, 'settle')
        ],
        skipsTargetPlay: false,
        targetStartIdx: 0
      };
    }
    if (toClip === 'sit') {
      return {
        segments: [
          framesSegment('sleep', [6, 5, 4, 3, 2], 95),
          bridgeSegment('stand_to_lie', 5, 115, 6, 'settle'),
          framesSegment('stand_to_lie', [4, 3], 105),
          bridgeSegment('sleep', 0, 115, 6, 'settle')
        ],
        skipsTargetPlay: false,
        targetStartIdx: 0
      };
    }
    if (isSitTier(toClip)) {
      return {
        segments: [
          framesSegment('sleep', [6, 5, 4, 3, 2], 90),
          bridgeSegment('stand_to_lie', 5, 110, 6, 'settle'),
          framesSegment('stand_to_lie', [4, 3], 95),
          bridgeSegment(targetDef.atlas, targetEntry, 120, 6, 'gentle')
        ],
        skipsTargetPlay: false,
        targetStartIdx: 0
      };
    }
    // Waking into `stand` or any standing/locomotion clip: lift head -> sit -> push up to stand -> target
    return {
      segments: [
        framesSegment('sleep', [6, 5, 4, 3, 2], 88),
        bridgeSegment('stand_to_lie', 5, 110, 6, 'settle'),
        framesSegment('stand_to_lie', [4, 3, 2, 1, 0], 92),
        bridgeSegment(targetDef.atlas, targetEntry, 125, 6, 'gentle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 5. Falling asleep (`* -> sleep`): real crouch -> lie down (`stand_to_lie`) -> bridge -> close eyes & curl (`sleep[3..7]`)
  if (toClip === 'sleep') {
    if (fromClip === 'loaf') {
      return {
        segments: [framesSegment('sleep', [3, 4, 5, 6, 7], 150)],
        skipsTargetPlay: true,
        targetStartIdx: 0
      };
    }
    if (isLoafTier(fromClip)) {
      return {
        segments: [
          bridgeSegment('sleep', 2, 120, 6, 'settle'),
          framesSegment('sleep', [3, 4, 5, 6, 7], 150)
        ],
        skipsTargetPlay: true,
        targetStartIdx: 0
      };
    }
    if (fromClip === 'sit') {
      return {
        segments: [
          bridgeSegment('stand_to_lie', 3, 110, 6, 'settle'),
          framesSegment('stand_to_lie', [4, 5, 7], 130),
          bridgeSegment('sleep', 3, 125, 6, 'settle'),
          framesSegment('sleep', [4, 5, 6, 7], 150)
        ],
        skipsTargetPlay: true,
        targetStartIdx: 0
      };
    }
    if (isSitTier(fromClip)) {
      // E.g. `yawn -> sleep`: finish yawn -> lean forward & lie down -> bridge -> close eyes & sleep!
      return {
        segments: [
          bridgeSegment('stand_to_lie', 3, 125, 6, 'gentle'),
          framesSegment('stand_to_lie', [4, 5, 7], 130),
          bridgeSegment('sleep', 3, 125, 6, 'settle'),
          framesSegment('sleep', [4, 5, 6, 7], 150)
        ],
        skipsTargetPlay: true,
        targetStartIdx: 0
      };
    }
    // From `stand` or any standing action: sit down -> crouch & lie down -> bridge -> slowly fall asleep!
    return {
      segments: [
        bridgeSegment('stand_to_lie', 0, 120, 6, 'gentle'),
        framesSegment('stand_to_lie', [1, 2, 3, 4, 5, 7], 118),
        bridgeSegment('sleep', 3, 125, 6, 'settle'),
        framesSegment('sleep', [4, 5, 6, 7], 145)
      ],
      skipsTargetPlay: true,
      targetStartIdx: 0
    };
  }

  // 6. Stand tier -> Sit tier (bend hind legs smoothly into sit!)
  if (isStandTier(fromClip) && isSitTier(toClip)) {
    return {
      segments: [
        bridgeSegment('stand_to_lie', 0, 115, 6, 'gentle'),
        framesSegment('stand_to_lie', [1, 2, 3], 115),
        bridgeSegment(targetDef.atlas, targetEntry, 120, 6, 'settle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 7. Sit tier -> Stand tier (push up cleanly onto all 4 paws!)
  if (isSitTier(fromClip) && isStandTier(toClip)) {
    return {
      segments: [
        bridgeSegment('stand_to_lie', 3, 115, 6, 'gentle'),
        framesSegment('stand_to_lie', [2, 1, 0], 110),
        bridgeSegment(targetDef.atlas, targetEntry, 120, 6, 'gentle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 8. Sit tier -> Loaf tier (`sit/yawn/groom/... -> loaf/pout/belly_roll`): real crouch & lie-down!
  if (isSitTier(fromClip) && isLoafTier(toClip)) {
    return {
      segments: [
        bridgeSegment('stand_to_lie', 3, 115, 6, 'settle'),
        framesSegment('stand_to_lie', [4, 5, 7], 125),
        bridgeSegment(targetDef.atlas, targetEntry, 120, 6, 'settle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 9. Loaf tier -> Sit tier (`loaf/pout/belly_roll -> sit/yawn/groom/...`): rise cleanly into sit!
  if (isLoafTier(fromClip) && isSitTier(toClip)) {
    return {
      segments: [
        bridgeSegment('stand_to_lie', 7, 115, 6, 'settle'),
        framesSegment('stand_to_lie', [5, 4, 3], 120),
        bridgeSegment(targetDef.atlas, targetEntry, 120, 6, 'settle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 10. Stand tier -> Loaf tier (`stand/stretch/... -> loaf/pout/belly_roll`): full stand -> sit -> lie!
  if (isStandTier(fromClip) && isLoafTier(toClip)) {
    return {
      segments: [
        bridgeSegment('stand_to_lie', 0, 115, 6, 'gentle'),
        framesSegment('stand_to_lie', [1, 2, 3, 4, 5, 7], 115),
        bridgeSegment(targetDef.atlas, targetEntry, 120, 6, 'settle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 11. Loaf tier -> Stand tier (`loaf/pout/belly_roll -> stand/walk/trot/stretch/...`): full rise -> sit -> stand!
  if (isLoafTier(fromClip) && isStandTier(toClip)) {
    return {
      segments: [
        bridgeSegment('stand_to_lie', 7, 115, 6, 'settle'),
        framesSegment('stand_to_lie', [5, 4, 3, 2, 1, 0], 102),
        bridgeSegment(targetDef.atlas, targetEntry, 120, 6, 'gentle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 12. Same-tier transitions (`loaf <-> pout <-> belly_roll`, `sit <-> alert/yawn/groom`, `stand <-> stretch/knead/walk`)
  return {
    segments: [bridgeSegment(targetDef.atlas, targetEntry, 145, 7, 'gentle')],
    skipsTargetPlay: false,
    targetStartIdx: 0
  };
}

/**
 * Plan a clean bridge when interrupting mid-transition from the live canvas snapshot.
 */
export function planInterruptTransition(toClip: ClipId, reduced: boolean): TransitionPlan {
  if (reduced) {
    return { segments: [], skipsTargetPlay: false, targetStartIdx: 0 };
  }
  const targetDef = CLIPS[toClip];
  const isUrgent = URGENT_CLIPS.has(toClip);
  if (toClip === 'sleep') {
    return {
      segments: [
        bridgeSegment('sleep', 2, 130, 6, 'settle'),
        framesSegment('sleep', [3, 4, 5, 6, 7], 145)
      ],
      skipsTargetPlay: true,
      targetStartIdx: 0
    };
  }
  return {
    segments: [
      bridgeSegment(
        targetDef.atlas,
        entryFrameOf(toClip),
        isUrgent ? 100 : 140,
        isUrgent ? 5 : 7,
        isUrgent ? 'snappy' : 'gentle'
      )
    ],
    skipsTargetPlay: false,
    targetStartIdx: 0
  };
}

/** Collect every atlas referenced by a transition plan plus the destination clip. */
export function collectPlanAtlases(plan: TransitionPlan, toClip: ClipId): AtlasId[] {
  const seen = new Set<AtlasId>([CLIPS[toClip].atlas]);
  for (const seg of plan.segments) {
    if (seg.kind === 'frames') seen.add(seg.atlas);
    else seen.add(seg.toAtlas);
  }
  return Array.from(seen);
}
