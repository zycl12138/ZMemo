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

// 9. Neutral fast-path vs zero-clip offscreen pixel-warp verification with real pixel mock
{
  function createMockCanvas(width = 256, height = 256) {
    const calls = { clearRect: 0, drawImage: 0, clip: 0, transform: 0, putImageData: 0 };
    let buffer = new Uint8ClampedArray(width * height * 4);
    const ctx = {
      globalAlpha: 1,
      imageSmoothingEnabled: false,
      imageSmoothingQuality: 'low',
      clearRect() {
        calls.clearRect += 1;
        buffer.fill(0);
      },
      createImageData(w, h) {
        return { width: w, height: h, data: new Uint8ClampedArray(w * h * 4) };
      },
      getImageData() {
        return { width, height, data: new Uint8ClampedArray(buffer) };
      },
      putImageData(imgData) {
        calls.putImageData += 1;
        buffer.set(imgData.data.subarray(0, buffer.length));
      },
      drawImage(src, sx, sy) {
        calls.drawImage += 1;
        // Support synthetic source images (`{ __tilePixels: Map<"sx:sy", Uint8ClampedArray> }`)
        if (src && src.__tilePixels) {
          const key = `${sx}:${sy}`;
          const tile = src.__tilePixels.get(key);
          if (tile) buffer.set(tile);
        } else if (src && src.__buffer) {
          buffer.set(src.__buffer);
        }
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
      width,
      height,
      __buffer: buffer,
      getContext(type) {
        return type === '2d' ? ctx : null;
      }
    };
    return { canvas, calls };
  }

  // Build synthetic 256x256 stand tile with distinct RGB signatures on head vs floor-pinned paws
  function makeSyntheticTile(headR, pawB) {
    const buf = new Uint8ClampedArray(256 * 256 * 4);
    for (let y = 0; y < 256; y += 1) {
      for (let x = 0; x < 256; x += 1) {
        const u = x / 256;
        const v = y / 256;
        const off = (y * 256 + x) * 4;
        // Head circle near stand headCenter (0.72, 0.45)
        if (Math.hypot(u - 0.72, v - 0.45) < 0.14) {
          buf[off] = headR;
          buf[off + 1] = 120 + (x & 63);
          buf[off + 2] = 60 + (y & 63);
          buf[off + 3] = 255;
        }
        // Floor-pinned paw pad near (0.60, 0.88)
        if (u >= 0.45 && u <= 0.75 && v >= 0.82 && v <= 0.94) {
          buf[off] = 40;
          buf[off + 1] = 200;
          buf[off + 2] = pawB;
          buf[off + 3] = 255;
        }
      }
    }
    return buf;
  }

  const tile0 = makeSyntheticTile(220, 180);
  const tile5 = makeSyntheticTile(180, 180);
  const tile6 = makeSyntheticTile(100, 180);
  const mockImg = {
    __tilePixels: new Map([
      ['0:0', tile0],
      ['256:256', tile5],
      ['512:256', tile6]
    ])
  };

  // Neutral params -> single drawImage fast-path, ZERO clip/transform calls!
  const neutralMock = createMockCanvas();
  const okNeutral = drawPartDeformedFrame(
    neutralMock.canvas,
    'stand_idle',
    mockImg,
    0,
    'stand',
    NEUTRAL_PART_DEFORM
  );
  assert.equal(okNeutral, true);
  assert.equal(neutralMock.calls.drawImage, 1);
  assert.equal(neutralMock.calls.clip, 0);
  assert.equal(neutralMock.calls.transform, 0);

  // Deformed params -> ZERO ctx.clip(), ZERO ctx.transform(), SINGLE drawImage,
  // bit-for-bit identical floor-pinned paw pixels, and visibly shifted head pixels!
  const prevDoc = globalThis.document;
  globalThis.document = {
    createElement() {
      return createMockCanvas(256, 256).canvas;
    }
  };
  try {
    const deformMock = createMockCanvas();
    const okDeform = drawPartDeformedFrame(
      deformMock.canvas,
      'stand_idle',
      mockImg,
      0,
      'stand',
      { ...NEUTRAL_PART_DEFORM, headTiltDeg: 6, headDy: -0.015 }
    );
    assert.equal(okDeform, true);
    assert.equal(deformMock.calls.clip, 0, 'Zero Canvas2D ctx.clip() stencil flushes allowed');
    assert.equal(deformMock.calls.transform, 0, 'Zero Canvas2D affine transforms allowed');
    assert.equal(deformMock.calls.drawImage, 1, 'Exactly ONE target drawImage per deformed frame');

    // Floor-pinned paw region must be bit-for-bit identical to source tile
    let pawMismatches = 0;
    for (let y = 216; y < 238; y += 1) {
      for (let x = 128; x < 180; x += 1) {
        const off = (y * 256 + x) * 4;
        if (
          deformMock.canvas.__buffer[off] !== tile0[off] ||
          deformMock.canvas.__buffer[off + 1] !== tile0[off + 1] ||
          deformMock.canvas.__buffer[off + 2] !== tile0[off + 2] ||
          deformMock.canvas.__buffer[off + 3] !== tile0[off + 3]
        ) {
          pawMismatches += 1;
        }
      }
    }
    assert.equal(pawMismatches, 0, 'Floor-pinned paws must remain 100% bit-for-bit identical');

    // Head region must genuinely warp (differs from static source tile)
    let headDiffPixels = 0;
    for (let y = 76; y < 146; y += 1) {
      for (let x = 148; x < 224; x += 1) {
        const off = (y * 256 + x) * 4;
        if (
          Math.abs(deformMock.canvas.__buffer[off] - tile0[off]) > 4 ||
          Math.abs(deformMock.canvas.__buffer[off + 3] - tile0[off + 3]) > 4
        ) {
          headDiffPixels += 1;
        }
      }
    }
    assert.ok(headDiffPixels > 80, `Deformed head should move pixels (got ${headDiffPixels})`);

    // Two-frame deformed blend: ZERO ctx.clip(), SINGLE drawImage, opaque blended output
    const blendMock = createMockCanvas();
    const okBlend = drawPartDeformedBlend(
      blendMock.canvas,
      'blink_purr',
      mockImg,
      5,
      6,
      0.7,
      'sit',
      { ...NEUTRAL_PART_DEFORM, headTiltDeg: -4.5, breathe: 0.6 }
    );
    assert.equal(okBlend, true);
    assert.equal(blendMock.calls.clip, 0, 'Blended warp must also emit 0 ctx.clip() calls');
    assert.equal(blendMock.calls.drawImage, 1, 'Blended warp must emit 1 single drawImage');
    assert.equal(blendMock.canvas.getContext('2d').globalAlpha, 1);

    // Performance sanity: 20 warped frames must finish well under 80ms (< 4ms/frame in Node)
    const t0 = performance.now();
    for (let k = 0; k < 20; k += 1) {
      drawPartDeformedFrame(deformMock.canvas, 'stand_idle', mockImg, 0, 'stand', {
        ...NEUTRAL_PART_DEFORM,
        headTiltDeg: (k % 5) - 2,
        breathe: 0.5
      });
    }
    const avgMs = (performance.now() - t0) / 20;
    assert.ok(avgMs < 8, `Per-frame inverse warp must be fast (got ${avgMs.toFixed(2)}ms)`);
  } finally {
    releasePartMeshScratch();
    globalThis.document = prevDoc;
  }
}

console.log('[test-xiaoman-partmesh] PASS: all 4 rigs, floor pins, anatomical isolation & zero-clip pixel warp verified.');
