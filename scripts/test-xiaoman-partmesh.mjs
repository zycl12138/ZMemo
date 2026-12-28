import assert from 'node:assert/strict';

import {
  NEUTRAL_PART_DEFORM,
  PART_MESH_GRID,
  PART_RIGS,
  addPartDeforms,
  deformVertex,
  drawPartDeformedBlend,
  drawPartDeformedFrame,
  evaluatePartWeights,
  isNeutralPartDeform,
  releasePartMeshScratch,
  rigIdForClip
} from '../src/lib/pet/xiaoman/partMesh.ts';

const RIG_IDS = ['stand', 'sit', 'loaf', 'peek'];

const MAX_POS_PARAMS = {
  headTiltDeg: 8,
  headDx: 0.025,
  headDy: -0.025,
  earLTwitch: 1,
  earRTwitch: 1,
  tailSway: 1,
  tailLift: 1,
  breathe: 1
};

const MAX_NEG_PARAMS = {
  headTiltDeg: -8,
  headDx: -0.025,
  headDy: 0.025,
  earLTwitch: 1,
  earRTwitch: 1,
  tailSway: -1,
  tailLift: -1,
  breathe: -1
};

// 1. Neutral fast-path detection
{
  assert.equal(isNeutralPartDeform(NEUTRAL_PART_DEFORM), true);
  assert.equal(isNeutralPartDeform(null), true);
  assert.equal(isNeutralPartDeform(undefined), true);
  assert.equal(
    isNeutralPartDeform({
      headTiltDeg: 0.01,
      headDx: 0.0001,
      headDy: -0.0001,
      earLTwitch: 0.001,
      earRTwitch: 0.001,
      tailSway: 0.001,
      tailLift: -0.001,
      breathe: 0.001
    }),
    true
  );
  assert.equal(
    isNeutralPartDeform({ ...NEUTRAL_PART_DEFORM, headTiltDeg: 0.5 }),
    false
  );
  assert.equal(
    isNeutralPartDeform({ ...NEUTRAL_PART_DEFORM, earLTwitch: 0.2 }),
    false
  );
  assert.equal(
    isNeutralPartDeform({ ...NEUTRAL_PART_DEFORM, tailSway: 0.15 }),
    false
  );
  assert.equal(
    isNeutralPartDeform({ ...NEUTRAL_PART_DEFORM, breathe: 0.15 }),
    false
  );
}

// 2. Rig resolution & clamping
{
  assert.equal(rigIdForClip('stand'), 'stand');
  assert.equal(rigIdForClip('sit'), 'sit');
  assert.equal(rigIdForClip('pet_purr'), 'sit');
  assert.equal(rigIdForClip('loaf'), 'loaf');
  assert.equal(rigIdForClip('peek'), 'peek');
  assert.equal(rigIdForClip('walk'), null);
  assert.equal(rigIdForClip('sleep'), null);

  const combined = addPartDeforms(MAX_POS_PARAMS, MAX_POS_PARAMS);
  assert.ok(combined.headTiltDeg <= 8.5 && combined.headTiltDeg >= -8.5);
  assert.ok(combined.earLTwitch <= 1 && combined.earLTwitch >= 0);
  assert.ok(combined.tailSway <= 1 && combined.tailSway >= -1);
  assert.ok(combined.breathe <= 1 && combined.breathe >= -1);
}

// 3. Finite vertex deformation across all 4 rigs & all 13x13 mesh vertices
for (const rigId of RIG_IDS) {
  const rig = PART_RIGS[rigId];
  assert.equal(rig.activeMask.length, PART_MESH_GRID);
  const { u0, v0, u1, v1 } = rig.bbox;

  for (const params of [NEUTRAL_PART_DEFORM, MAX_POS_PARAMS, MAX_NEG_PARAMS]) {
    for (let row = 0; row <= PART_MESH_GRID; row += 1) {
      const v = v0 + ((v1 - v0) * row) / PART_MESH_GRID;
      for (let col = 0; col <= PART_MESH_GRID; col += 1) {
        const u = u0 + ((u1 - u0) * col) / PART_MESH_GRID;
        const out = deformVertex(rigId, u, v, params);
        assert.ok(Number.isFinite(out.u), `${rigId}: u finite`);
        assert.ok(Number.isFinite(out.v), `${rigId}: v finite`);
        assert.ok(Number.isFinite(out.dx), `${rigId}: dx finite`);
        assert.ok(Number.isFinite(out.dy), `${rigId}: dy finite`);
      }
    }
  }
}

// 4. Strict floor-pinned paw lock (|dx| < 1e-6 && |dy| < 1e-6 under MAXIMUM combined deform!)
const PAW_PIN_SAMPLES = {
  stand: [
    [0.26, 0.79],
    [0.35, 0.82],
    [0.5, 0.85],
    [0.68, 0.88],
    [0.75, 0.93],
    [0.6, 0.94]
  ],
  sit: [
    [0.32, 0.85],
    [0.36, 0.88],
    [0.48, 0.9],
    [0.62, 0.91],
    [0.74, 0.94]
  ],
  loaf: [
    [0.3, 0.87],
    [0.38, 0.89],
    [0.52, 0.91],
    [0.7, 0.93],
    [0.82, 0.94]
  ],
  peek: [
    [0.15, 0.86],
    [0.35, 0.88],
    [0.5, 0.91],
    [0.7, 0.94],
    [0.85, 0.97]
  ]
};

for (const rigId of RIG_IDS) {
  for (const [u, v] of PAW_PIN_SAMPLES[rigId]) {
    for (const params of [MAX_POS_PARAMS, MAX_NEG_PARAMS]) {
      const out = deformVertex(rigId, u, v, params);
      assert.ok(
        Math.abs(out.dx) < 1e-6 && Math.abs(out.dy) < 1e-6,
        `${rigId} paw (${u},${v}) MUST stay 100% floor-pinned! Got dx=${out.dx}, dy=${out.dy}`
      );
    }
  }
}

// 5. Head tilt genuinely pivots head & ears while torso/chest and paws remain stationary
for (const rigId of RIG_IDS) {
  const rig = PART_RIGS[rigId];
  const tiltParams = { ...NEUTRAL_PART_DEFORM, headTiltDeg: 8 };
  const [earLu, earLv] = rig.earL;
  const [earRu, earRv] = rig.earR;
  const [headCu, headCv] = rig.headCenter;
  const [chestCu, chestCv] = rig.chestCenter;

  const earLDef = deformVertex(rigId, earLu, earLv, tiltParams);
  const earRDef = deformVertex(rigId, earRu, earRv, tiltParams);
  const headDef = deformVertex(rigId, headCu, headCv, tiltParams);
  const chestDef = deformVertex(rigId, chestCu, chestCv, tiltParams);

  const earLDisp = Math.hypot(earLDef.dx, earLDef.dy);
  const earRDisp = Math.hypot(earRDef.dx, earRDef.dy);
  const headDisp = Math.hypot(headDef.dx, headDef.dy);
  const chestDisp = Math.hypot(chestDef.dx, chestDef.dy);

  assert.ok(earLDisp > 0.015, `${rigId} left ear should pivot with head (${earLDisp})`);
  assert.ok(earRDisp > 0.015, `${rigId} right ear should pivot with head (${earRDisp})`);
  assert.ok(headDisp > 0.008, `${rigId} head center should pivot (${headDisp})`);
  assert.ok(
    chestDisp < headDisp * 0.2,
    `${rigId} torso/chest (${chestDisp}) should stay stationary relative to head (${headDisp})`
  );

  // Verify ears stay tightly coupled to skull (wHead >= 0.95 at both ear tips)
  const wL = evaluatePartWeights(rigId, earLu, earLv);
  const wR = evaluatePartWeights(rigId, earRu, earRv);
  assert.ok(wL.wHead >= 0.95, `${rigId} left ear wHead=${wL.wHead} should move solidly with skull`);
  assert.ok(wR.wHead >= 0.95, `${rigId} right ear wHead=${wR.wHead} should move solidly with skull`);
}

// 6. Independent single-ear twitches move ONLY the targeted ear
for (const rigId of RIG_IDS) {
  const rig = PART_RIGS[rigId];
  const leftOnly = { ...NEUTRAL_PART_DEFORM, earLTwitch: 1 };
  const rightOnly = { ...NEUTRAL_PART_DEFORM, earRTwitch: 1 };

  const lOnL = deformVertex(rigId, rig.earL[0], rig.earL[1], leftOnly);
  const rOnL = deformVertex(rigId, rig.earR[0], rig.earR[1], leftOnly);
  assert.ok(Math.hypot(lOnL.dx, lOnL.dy) > 0.02, `${rigId} left ear flick moves left ear`);
  assert.ok(Math.hypot(rOnL.dx, rOnL.dy) < 1e-6, `${rigId} left ear flick leaves right ear still`);

  const lOnR = deformVertex(rigId, rig.earL[0], rig.earL[1], rightOnly);
  const rOnR = deformVertex(rigId, rig.earR[0], rig.earR[1], rightOnly);
  assert.ok(Math.hypot(rOnR.dx, rOnR.dy) > 0.02, `${rigId} right ear flick moves right ear`);
  assert.ok(Math.hypot(lOnR.dx, lOnR.dy) < 1e-6, `${rigId} right ear flick leaves left ear still`);
}

// 7. Tail tip moves strictly more than tail root (`tailTipDisp > tailRootDisp * 3`) on all tailed rigs
for (const rigId of ['stand', 'sit', 'loaf']) {
  const rig = PART_RIGS[rigId];
  assert.ok(rig.tail, `${rigId} has tail rig`);
  const tailParams = { ...NEUTRAL_PART_DEFORM, tailSway: 1, tailLift: 0.8 };
  const [rootU, rootV] = rig.tail.root;
  const [tipU, tipV] = rig.tail.tip;
  // Also sample slightly past root (20% along tail) to verify progressive wave falloff
  const nearRootU = rootU + (tipU - rootU) * 0.2;
  const nearRootV = rootV + (tipV - rootV) * 0.2;

  const rootDef = deformVertex(rigId, rootU, rootV, tailParams);
  const nearRootDef = deformVertex(rigId, nearRootU, nearRootV, tailParams);
  const tipDef = deformVertex(rigId, tipU, tipV, tailParams);

  const rootDisp = Math.hypot(rootDef.dx, rootDef.dy);
  const nearRootDisp = Math.hypot(nearRootDef.dx, nearRootDef.dy);
  const tipDisp = Math.hypot(tipDef.dx, tipDef.dy);

  assert.ok(rootDisp < 1e-6, `${rigId} tail root stays anchored (${rootDisp})`);
  assert.ok(tipDisp > 0.025, `${rigId} tail tip visibly swishes (${tipDisp})`);
  assert.ok(
    tipDisp > nearRootDisp * 3,
    `${rigId} tail tip (${tipDisp}) must move > 3x more than near-root (${nearRootDisp})`
  );
}

// 8. Localized chest breathing moves torso/flank while head & paws stay strictly locked
for (const rigId of ['stand', 'sit', 'loaf']) {
  const rig = PART_RIGS[rigId];
  const breatheParams = { ...NEUTRAL_PART_DEFORM, breathe: 1 };
  const chestDef = deformVertex(rigId, rig.chestCenter[0], rig.chestCenter[1], breatheParams);
  const headDef = deformVertex(rigId, rig.headCenter[0], rig.headCenter[1], breatheParams);

  assert.ok(Math.hypot(chestDef.dx, chestDef.dy) > 0.008, `${rigId} chest expands on inhale`);
  assert.ok(
    Math.hypot(headDef.dx, headDef.dy) < 1e-6,
    `${rigId} head MUST NOT move with breathing (got ${headDef.dx}, ${headDef.dy})`
  );
}

// 9. Neutral fast-path vs deformed triangle mesh draw verification with mock Canvas2D context
{
  function createMockCanvas() {
    const calls = { clearRect: 0, drawImage: 0, clip: 0, transform: 0 };
    const ctx = {
      globalAlpha: 1,
      imageSmoothingEnabled: false,
      imageSmoothingQuality: 'low',
      clearRect() {
        calls.clearRect += 1;
      },
      drawImage() {
        calls.drawImage += 1;
      },
      save() {},
      restore() {},
      beginPath() {},
      rect() {},
      moveTo() {},
      lineTo() {},
      closePath() {},
      clip() {
        calls.clip += 1;
      },
      transform() {
        calls.transform += 1;
      }
    };
    const canvas = {
      width: 256,
      height: 256,
      getContext(type) {
        return type === '2d' ? ctx : null;
      }
    };
    return { canvas, calls };
  }

  // Neutral params -> single drawImage fast-path, ZERO clip/transform calls!
  const neutralMock = createMockCanvas();
  const okNeutral = drawPartDeformedFrame(
    neutralMock.canvas,
    'stand_idle',
    {},
    0,
    'stand',
    NEUTRAL_PART_DEFORM
  );
  assert.equal(okNeutral, true);
  assert.equal(neutralMock.calls.drawImage, 1);
  assert.equal(neutralMock.calls.clip, 0);
  assert.equal(neutralMock.calls.transform, 0);

  // Deformed params -> skips transparent cells & undeformed quads use unclipped blit while deformed cells clip!
  const deformMock = createMockCanvas();
  const okDeform = drawPartDeformedFrame(
    deformMock.canvas,
    'stand_idle',
    {},
    0,
    'stand',
    { ...NEUTRAL_PART_DEFORM, headTiltDeg: 6 }
  );
  assert.equal(okDeform, true);
  assert.ok(deformMock.calls.clip > 10, 'Deformed head cells should emit clipped affine triangles');
  // Static undeformed quads (floor-pinned paws/torso) render in ONE unified clipped full-tile drawImage
  // pass (1 clip + 1 drawImage), plus 1 clip + 1 transform + 1 drawImage per deformed triangle!
  assert.equal(deformMock.calls.clip, deformMock.calls.transform + 1);
  assert.equal(deformMock.calls.drawImage, deformMock.calls.transform + 1);
  // 119 active quads max => at most 238 triangles; undeformed body/paw cells use single blit
  assert.ok(
    deformMock.calls.drawImage < 240,
    `Active cell skipping keeps draw calls bounded (got ${deformMock.calls.drawImage})`
  );

  // Two-frame deformed blend: verify scratch canvas renders each deformed frame at globalAlpha === 1
  const prevDoc = globalThis.document;
  const alphasDuringClip = [];
  globalThis.document = {
    createElement() {
      const scratch = createMockCanvas();
      const sCtx = scratch.canvas.getContext('2d');
      const origClip = sCtx.clip.bind(sCtx);
      sCtx.clip = () => {
        alphasDuringClip.push(sCtx.globalAlpha);
        origClip();
      };
      return scratch.canvas;
    }
  };
  try {
    const blendMock = createMockCanvas();
    const okBlend = drawPartDeformedBlend(
      blendMock.canvas,
      'blink_purr',
      {},
      5,
      6,
      0.7,
      'sit',
      { ...NEUTRAL_PART_DEFORM, headTiltDeg: -4.5, breathe: 0.6 }
    );
    assert.equal(okBlend, true);
    assert.ok(alphasDuringClip.length > 0, 'Scratch canvas rendered deformed blend triangles');
    assert.ok(
      alphasDuringClip.every((a) => a === 1),
      'All deformed blend triangles must draw at opaque globalAlpha=1 to prevent hairline grid seams'
    );
    assert.equal(blendMock.canvas.getContext('2d').globalAlpha, 1);
  } finally {
    releasePartMeshScratch();
    globalThis.document = prevDoc;
  }
}

console.log('[test-xiaoman-partmesh] PASS: all 4 rigs, floor pins, anatomical isolation & fast-path verified.');
