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

const URGENT_CLIPS = new Set<ClipId>(['dangle', 'climb', 'peek']);
const SIT_ANCHOR_CLIPS = new Set<ClipId>(['groom', 'yawn', 'bat_paw', 'scratch', 'eat']);
const STAND_ANCHOR_CLIPS = new Set<ClipId>(['stretch', 'pounce', 'knead', 'walk', 'trot']);

function entryFrameOf(clip: ClipId): number {
  if (clip === 'sit') return 0;
  if (clip === 'loaf') return 2;
  if (clip === 'sleep') return 0;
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
 * When leaving `walk` or `trot` mid-stride, advance 1-2 quick frames (<=110ms) to a planted
 * 4-paw stance frame so paws never freeze mid-air before bridging into the next action.
 */
function locomotionPlantFrames(clip: 'walk' | 'trot', curFrame: number): number[] {
  const safeF = ((curFrame % 8) + 8) % 8;
  if (clip === 'walk') {
    if (safeF === 0 || safeF === 7) return [];
    if (safeF === 6) return [7];
    if (safeF === 5) return [6, 7];
    if (safeF === 4) return [6, 7];
    // Frames 1..3: take one quick planted step forward toward compact stance
    return [Math.min(7, safeF + 1), 7];
  }
  // trot: compact planted frame is 7
  if (safeF === 7) return [];
  if (safeF === 6) return [7];
  if (safeF === 5) return [6, 7];
  return [Math.min(7, safeF + 1), 7];
}

/**
 * Plan an ultra-smooth, pose-graph-routed transition from `(fromClip, fromFrame)` -> `toClip`.
 * - Shared `sleep` atlas routes (`sit <-> loaf <-> sleep`) use 100% real frames with ZERO crossfade!
 * - `belly_roll` (F0 & F7 = grounded loaf) connects seamlessly through `sleep[2]` (loaf).
 * - Urgent states (`dangle`, `climb`, `peek`) use snappy 90ms (3-step) direct bridges.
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

  // 1. Urgent physical states (drag, wall climb, edge peek): snappy 90ms direct bridge
  if (URGENT_CLIPS.has(fromClip) || URGENT_CLIPS.has(toClip)) {
    const destFrame = toClip === 'sleep' ? targetDef.settleFrame : targetEntry;
    return {
      segments: [bridgeSegment(targetDef.atlas, destFrame, 90, 3, 'snappy')],
      skipsTargetPlay: toClip === 'sleep',
      targetStartIdx: 0
    };
  }

  // 2. Phase-locked walk <-> trot switch
  if (isLocomotionClip(fromClip) && isLocomotionClip(toClip)) {
    const nextIdx = (fromFrame + 1) % targetDef.frames.length;
    const nextFrame = targetDef.frames[nextIdx] ?? 0;
    return {
      segments: [bridgeSegment(targetDef.atlas, nextFrame, 90, 3, 'snappy')],
      skipsTargetPlay: false,
      targetStartIdx: nextIdx
    };
  }

  // 3. Leaving walk / trot: plant paws first (<=110ms), then route smoothly to target
  if (fromClip === 'walk' || fromClip === 'trot') {
    const plant = locomotionPlantFrames(fromClip, fromFrame);
    const segments: TransitionSegment[] = [];
    if (plant.length > 0) {
      segments.push(framesSegment(CLIPS[fromClip].atlas, plant, 55));
    }
    if (toClip === 'stand') {
      segments.push(bridgeSegment('stand_idle', 0, 120, 4, 'gentle'));
      return { segments, skipsTargetPlay: false, targetStartIdx: 0 };
    }
    if (toClip === 'loaf') {
      segments.push(bridgeSegment('sleep', 0, 115, 4, 'gentle'));
      segments.push(framesSegment('sleep', [1, 2], 85));
      return { segments, skipsTargetPlay: false, targetStartIdx: 0 };
    }
    if (toClip === 'sleep') {
      segments.push(bridgeSegment('sleep', 0, 115, 4, 'gentle'));
      segments.push(framesSegment('sleep', [1, 2, 3, 4, 5, 6, 7], 95));
      return { segments, skipsTargetPlay: true, targetStartIdx: 0 };
    }
    if (toClip === 'belly_roll') {
      segments.push(bridgeSegment('sleep', 2, 130, 4, 'gentle'));
      return { segments, skipsTargetPlay: false, targetStartIdx: 0 };
    }
    segments.push(bridgeSegment(targetDef.atlas, targetEntry, 120, 4, 'gentle'));
    return { segments, skipsTargetPlay: false, targetStartIdx: 0 };
  }

  // 4. Shared `sleep` atlas real-frame pose-graph transitions (ZERO crossfade!)
  if (fromClip === 'sit' && toClip === 'loaf') {
    const seq = fromFrame === 0 ? [1, 2] : [0, 1, 2];
    return {
      segments: [framesSegment('sleep', seq, 95)],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'loaf' && toClip === 'sit') {
    const seq = fromFrame === 2 ? [1, 0] : [2, 1, 0];
    return {
      segments: [framesSegment('sleep', seq, 90)],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'loaf' && toClip === 'sleep') {
    return {
      segments: [framesSegment('sleep', [3, 4, 5, 6, 7], 105)],
      skipsTargetPlay: true,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'sit' && toClip === 'sleep') {
    return {
      segments: [framesSegment('sleep', [1, 2, 3, 4, 5, 6, 7], 100)],
      skipsTargetPlay: true,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'sleep' && toClip === 'sit') {
    return {
      segments: [framesSegment('sleep', [6, 5, 4, 3, 2, 1, 0], 75)],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'sleep' && toClip === 'loaf') {
    return {
      segments: [framesSegment('sleep', [5, 3, 2], 75)],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'sleep' && toClip === 'belly_roll') {
    return {
      segments: [
        framesSegment('sleep', [5, 3, 2], 75),
        bridgeSegment('belly_roll', 0, 95, 3, 'settle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'sleep') {
    // Wake from curled sleep through sitting (`sleep[7, 4, 1, 0]`) then optical bridge to target
    return {
      segments: [
        framesSegment('sleep', [4, 1, 0], 65),
        bridgeSegment(targetDef.atlas, targetEntry, 120, 4, 'gentle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 5. `belly_roll` connections (F0 and F7 are exact grounded loaf!)
  if (fromClip === 'sit' && toClip === 'belly_roll') {
    return {
      segments: [
        framesSegment('sleep', [1, 2], 85),
        bridgeSegment('belly_roll', 0, 90, 3, 'settle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'loaf' && toClip === 'belly_roll') {
    return {
      segments: [bridgeSegment('belly_roll', 0, 95, 3, 'settle')],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'belly_roll' && toClip === 'sit') {
    return {
      segments: [
        bridgeSegment('sleep', 2, 90, 3, 'settle'),
        framesSegment('sleep', [1, 0], 85)
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'belly_roll' && toClip === 'loaf') {
    return {
      segments: [bridgeSegment('sleep', 2, 95, 3, 'settle')],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'belly_roll' && toClip === 'sleep') {
    return {
      segments: [
        bridgeSegment('sleep', 2, 90, 3, 'settle'),
        framesSegment('sleep', [3, 4, 5, 6, 7], 100)
      ],
      skipsTargetPlay: true,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'belly_roll' && toClip === 'stand') {
    return {
      segments: [
        bridgeSegment('sleep', 2, 85, 3, 'settle'),
        framesSegment('sleep', [1, 0], 80),
        bridgeSegment('stand_idle', 0, 120, 4, 'gentle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 6. `stand` <-> `loaf` / `sleep` / `belly_roll`
  if (fromClip === 'stand' && toClip === 'loaf') {
    return {
      segments: [
        bridgeSegment('sleep', 0, 130, 4, 'gentle'),
        framesSegment('sleep', [1, 2], 90)
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'loaf' && toClip === 'stand') {
    return {
      segments: [
        framesSegment('sleep', [1, 0], 85),
        bridgeSegment('stand_idle', 0, 130, 4, 'gentle')
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'stand' && toClip === 'sleep') {
    return {
      segments: [
        bridgeSegment('sleep', 0, 130, 4, 'gentle'),
        framesSegment('sleep', [1, 2, 3, 4, 5, 6, 7], 95)
      ],
      skipsTargetPlay: true,
      targetStartIdx: 0
    };
  }
  if (fromClip === 'stand' && toClip === 'belly_roll') {
    return {
      segments: [bridgeSegment('belly_roll', 0, 150, 5, 'gentle')],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 7. Sitting-anchor clips (`groom`, `yawn`, `bat_paw`, `scratch`, `eat`) curling into `loaf`/`sleep`
  if (SIT_ANCHOR_CLIPS.has(fromClip) && toClip === 'sleep') {
    return {
      segments: [
        bridgeSegment('sleep', 0, 115, 4, 'gentle'),
        framesSegment('sleep', [1, 2, 3, 4, 5, 6, 7], 95)
      ],
      skipsTargetPlay: true,
      targetStartIdx: 0
    };
  }
  if (SIT_ANCHOR_CLIPS.has(fromClip) && toClip === 'loaf') {
    return {
      segments: [
        bridgeSegment('sleep', 0, 115, 4, 'gentle'),
        framesSegment('sleep', [1, 2], 90)
      ],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 8. Any other clip -> `sleep`: bridge smoothly into `sleep[0]` then curl down
  if (toClip === 'sleep') {
    return {
      segments: [
        bridgeSegment('sleep', 0, 120, 4, 'gentle'),
        framesSegment('sleep', [1, 2, 3, 4, 5, 6, 7], 95)
      ],
      skipsTargetPlay: true,
      targetStartIdx: 0
    };
  }

  // 9. Shared-anchor clips (`sit <-> groom/yawn/bat_paw/scratch/eat`, `stand <-> stretch/pounce/knead/walk/trot`, `sit <-> stand`)
  const isSharedAnchor =
    (fromClip === 'sit' && (SIT_ANCHOR_CLIPS.has(toClip) || toClip === 'stand')) ||
    (toClip === 'sit' && (SIT_ANCHOR_CLIPS.has(fromClip) || fromClip === 'stand')) ||
    (fromClip === 'stand' && STAND_ANCHOR_CLIPS.has(toClip)) ||
    (toClip === 'stand' && STAND_ANCHOR_CLIPS.has(fromClip));

  if (isSharedAnchor) {
    return {
      segments: [bridgeSegment(targetDef.atlas, targetEntry, 120, 4, 'gentle')],
      skipsTargetPlay: false,
      targetStartIdx: 0
    };
  }

  // 10. Default silky optical bridge
  return {
    segments: [bridgeSegment(targetDef.atlas, targetEntry, 135, 4, 'gentle')],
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
        bridgeSegment('sleep', 2, 105, 3, 'settle'),
        framesSegment('sleep', [3, 4, 5, 6, 7], 95)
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
        isUrgent ? 90 : 120,
        isUrgent ? 3 : 4,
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
