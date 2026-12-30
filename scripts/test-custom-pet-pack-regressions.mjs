import assert from 'node:assert/strict';

import {
  CUSTOM_BRIDGE_STEP_MS,
  CUSTOM_IDLE_MIN_STEP_MS,
  CUSTOM_INTERACTIVE_MIN_STEP_MS,
  isIdleLikeCustomState,
  isLocomotionCustomState,
  pickCustomIdleMicroState,
  resolveCustomPackState,
  resolveCustomStateStepMs,
  resolveCustomTransitionState
} from '../src/lib/pet/customPack/resolver.ts';

import {
  MAX_CUSTOM_PACK_IMAGES,
  bindXiaomanAtlasEviction,
  evictUnusedCustomPackImages,
  getCachedCustomPackImage,
  getCustomPackCacheStats,
  loadCustomPackImage,
  releaseAllCustomPackImages
} from '../src/lib/pet/customPack/cache.ts';

function makeSpec(src, overrides = {}) {
  return {
    src,
    cols: 1,
    rows: 1,
    frameCount: 1,
    fps: 8,
    loop: true,
    ...overrides
  };
}

function makePack(id, states, overrides = {}) {
  return {
    id,
    petId: `custom:${id}`,
    name: id,
    author: 'tester',
    version: '1.0.0',
    description: null,
    schemaVersion: 1,
    previewSrc: states.idle?.src ?? 'idle.png',
    previewUrl: `zmemo-pet://localhost/${id}/${states.idle?.src ?? 'idle.png'}`,
    defaultWidth: 110,
    habitProfile: 'cat',
    groundY: 0.95,
    facing: 'right',
    smoothTransition: true,
    walkSpeedRef: 72,
    idleMicroActions: true,
    updatedAtMs: 1_700_000_000_000,
    totalBytes: 120_000,
    fileCount: Object.keys(states).length + 1,
    animated: Object.values(states).some((s) => s.frameCount > 1) || Object.keys(states).length > 1,
    states,
    ...overrides
  };
}

// 1. Performance redline constants
{
  assert.ok(CUSTOM_IDLE_MIN_STEP_MS >= 200, 'idle min step must enforce <= 5 fps');
  assert.ok(CUSTOM_INTERACTIVE_MIN_STEP_MS >= 33, 'interactive min step must enforce <= 30 fps');
  assert.ok(CUSTOM_BRIDGE_STEP_MS >= 33, 'bridge step must enforce <= 30 fps');
  assert.ok(MAX_CUSTOM_PACK_IMAGES <= 5, 'custom pack LRU cap must be <= 5');
}

// 2. Minimal 1-frame static pack (`idle` only) — zero errors & zero timers
{
  const minimalPack = makePack('minimal-cat', {
    idle: makeSpec('idle.png', { frameCount: 1, fps: 1, loop: false })
  });

  const scenes = [
    { pose: 'stand', anim: 'none' },
    { pose: 'sit', anim: 'none' },
    { pose: 'walk', anim: 'walk' },
    { pose: 'walk', anim: 'run' },
    { pose: 'sleep', anim: 'none', sleeping: true },
    { pose: 'petted', anim: 'petted' },
    { pose: 'climb', anim: 'climb' },
    { pose: 'dangle', anim: 'dangle' },
    { pose: 'fall', anim: 'none' },
    { pose: 'sit', anim: 'lick-paw' },
    { pose: 'stand', anim: 'push-ball' },
    { pose: 'lie', anim: 'roll' },
    { pose: 'sit', anim: 'none', peek: true }
  ];

  for (const s of scenes) {
    const res = resolveCustomPackState(minimalPack, s);
    assert.equal(res.stateKey, 'idle', `minimal pack should fallback to idle for ${JSON.stringify(s)}`);
    assert.equal(res.isIdleLike, true);
    assert.equal(
      resolveCustomStateStepMs(res.stateKey, res.spec, 120, minimalPack.walkSpeedRef),
      0,
      '1-frame static pack must return 0ms (zero timers)'
    );
  }

  assert.equal(pickCustomIdleMicroState(minimalPack, 0), null);
}

// 3. Professional 20+ action pack — exact Xiaoman-grade state mapping
{
  const allKeys = [
    'idle',
    'stand',
    'sit',
    'lie',
    'loaf',
    'sleep',
    'walk',
    'run',
    'trot',
    'happy',
    'worried',
    'climb',
    'dangle',
    'fall',
    'eat',
    'petted',
    'peek',
    'blink_purr',
    'stand_to_lie',
    'stretch',
    'groom',
    'yawn',
    'knead',
    'scratch',
    'bat_paw',
    'belly_roll',
    'pounce',
    'alert',
    'pout'
  ];
  const proStates = {};
  for (const k of allKeys) {
    proStates[k] = makeSpec(`${k}.webp`, {
      cols: 4,
      rows: 2,
      frameCount: 8,
      fps: isIdleLikeCustomState(k) ? 4 : 10,
      loop: k === 'walk' || k === 'run' || k === 'trot' || k === 'climb' || k === 'dangle'
    });
  }
  const proPack = makePack('pro-xiaoman', proStates);

  const expectations = [
    [{ pose: 'stand', anim: 'stretch' }, 'stretch'],
    [{ pose: 'sit', anim: 'lick-paw' }, 'groom'],
    [{ pose: 'sleep', anim: 'yawn', sleeping: true }, 'yawn'],
    [{ pose: 'lie', anim: 'knead' }, 'knead'],
    [{ pose: 'sit', anim: 'scratch' }, 'scratch'],
    [{ pose: 'stand', anim: 'push-ball' }, 'bat_paw'],
    [{ pose: 'stand', anim: 'bat-edge' }, 'bat_paw'],
    [{ pose: 'lie', anim: 'roll' }, 'belly_roll'],
    [{ pose: 'stand', anim: 'pounce' }, 'pounce'],
    [{ pose: 'stand', anim: 'alert' }, 'alert'],
    [{ pose: 'sit', anim: 'pout' }, 'pout'],
    [{ pose: 'sit', anim: 'snub' }, 'pout'],
    [{ pose: 'sit', anim: 'shy' }, 'blink_purr'],
    [{ pose: 'stand', anim: 'stand_to_lie' }, 'stand_to_lie'],
    [{ pose: 'walk', anim: 'walk' }, 'walk'],
    [{ pose: 'walk', anim: 'run' }, 'run'],
    [{ pose: 'walk', anim: 'trot' }, 'trot'],
    [{ pose: 'sit', anim: 'none' }, 'sit'],
    [{ pose: 'lie', anim: 'none' }, 'lie'],
    [{ pose: 'lie', anim: 'loaf' }, 'loaf'],
    [{ pose: 'sleep', anim: 'none', sleeping: true }, 'sleep'],
    [{ pose: 'happy', anim: 'celebrate' }, 'happy'],
    [{ pose: 'worried', anim: 'none' }, 'worried'],
    [{ pose: 'climb', anim: 'climb' }, 'climb'],
    [{ pose: 'dangle', anim: 'dangle' }, 'dangle'],
    [{ pose: 'fall', anim: 'none' }, 'fall'],
    [{ pose: 'sit', anim: 'eat' }, 'eat'],
    [{ pose: 'petted', anim: 'petted' }, 'petted'],
    [{ pose: 'sit', anim: 'none', peek: true }, 'peek'],
    [{ pose: 'stand', anim: 'none' }, 'stand']
  ];

  for (const [scene, expectedKey] of expectations) {
    const resolved = resolveCustomPackState(proPack, scene);
    assert.equal(
      resolved.stateKey,
      expectedKey,
      `expected ${expectedKey} for ${JSON.stringify(scene)}, got ${resolved.stateKey}`
    );
  }

  // Natural stand -> lie/sleep transition helper
  assert.equal(resolveCustomTransitionState(proPack, 'stand', 'lie'), 'stand_to_lie');
  assert.equal(resolveCustomTransitionState(proPack, 'walk', 'sleep'), 'stand_to_lie');
  assert.equal(resolveCustomTransitionState(proPack, 'sit', 'lie'), null);

  // Idle micro action selection & disabled toggle
  assert.equal(pickCustomIdleMicroState(proPack, 0), 'blink_purr');
  assert.equal(pickCustomIdleMicroState(proPack, 1), 'yawn');
  assert.equal(pickCustomIdleMicroState(proPack, 2), 'groom');
  assert.equal(pickCustomIdleMicroState(proPack, 3), 'stretch');
  assert.equal(pickCustomIdleMicroState(proPack, 4), 'scratch');

  const noMicroPack = makePack('pro-no-micro', proStates, { idleMicroActions: false });
  assert.equal(pickCustomIdleMicroState(noMicroPack, 0), null);
}

// 4. Intelligent fallback chains on partial packs
{
  // trot/run -> walk -> idle
  const walkOnly = makePack('walk-only', {
    idle: makeSpec('idle.png'),
    walk: makeSpec('walk.png', { cols: 4, rows: 1, frameCount: 4, fps: 8 })
  });
  assert.equal(resolveCustomPackState(walkOnly, { pose: 'walk', anim: 'run' }).stateKey, 'walk');
  assert.equal(resolveCustomPackState(walkOnly, { pose: 'walk', anim: 'trot' }).stateKey, 'walk');
  assert.equal(resolveCustomPackState(walkOnly, { pose: 'climb', anim: 'climb' }).stateKey, 'walk');
  assert.equal(resolveCustomPackState(walkOnly, { pose: 'dangle', anim: 'dangle' }).stateKey, 'walk');
  assert.equal(resolveCustomPackState(walkOnly, { pose: 'fall', anim: 'none' }).stateKey, 'walk');

  // push-ball / bat-edge / roll / petted -> happy -> idle
  const happyFallback = makePack('happy-fb', {
    idle: makeSpec('idle.png'),
    happy: makeSpec('happy.png', { frameCount: 4, cols: 4, fps: 8 })
  });
  assert.equal(resolveCustomPackState(happyFallback, { pose: 'stand', anim: 'push-ball' }).stateKey, 'happy');
  assert.equal(resolveCustomPackState(happyFallback, { pose: 'stand', anim: 'bat-edge' }).stateKey, 'happy');
  assert.equal(resolveCustomPackState(happyFallback, { pose: 'lie', anim: 'roll' }).stateKey, 'happy');
  assert.equal(resolveCustomPackState(happyFallback, { pose: 'petted', anim: 'petted' }).stateKey, 'happy');

  // petted -> blink_purr before happy
  const purrFallback = makePack('purr-fb', {
    idle: makeSpec('idle.png'),
    blink_purr: makeSpec('purr.png', { frameCount: 4, cols: 4, fps: 8 }),
    happy: makeSpec('happy.png', { frameCount: 4, cols: 4, fps: 8 })
  });
  assert.equal(resolveCustomPackState(purrFallback, { pose: 'petted', anim: 'petted' }).stateKey, 'blink_purr');

  // sleep -> lie -> idle; loaf -> sit -> lie -> idle
  const restFallback = makePack('rest-fb', {
    idle: makeSpec('idle.png'),
    lie: makeSpec('lie.png'),
    sit: makeSpec('sit.png')
  });
  assert.equal(resolveCustomPackState(restFallback, { pose: 'sleep', sleeping: true }).stateKey, 'lie');
  assert.equal(resolveCustomPackState(restFallback, { pose: 'lie', anim: 'loaf' }).stateKey, 'sit');

  const lieOnlyRest = makePack('lie-only', {
    idle: makeSpec('idle.png'),
    lie: makeSpec('lie.png')
  });
  assert.equal(resolveCustomPackState(lieOnlyRest, { pose: 'lie', anim: 'loaf' }).stateKey, 'lie');
}

// 5. Frame-rate redlines & slip-free walk cadence sync
{
  const fastIdleSpec = makeSpec('idle.webp', { cols: 4, rows: 1, frameCount: 4, fps: 60 });
  for (const idleKey of ['idle', 'stand', 'sit', 'lie', 'loaf', 'sleep']) {
    const ms = resolveCustomStateStepMs(idleKey, fastIdleSpec);
    assert.ok(ms >= CUSTOM_IDLE_MIN_STEP_MS, `${idleKey} must clamp >= 200ms (got ${ms}ms)`);
  }

  const fastInteractiveSpec = makeSpec('happy.webp', { cols: 4, rows: 2, frameCount: 8, fps: 120 });
  assert.equal(resolveCustomStateStepMs('happy', fastInteractiveSpec), CUSTOM_INTERACTIVE_MIN_STEP_MS);
  assert.equal(resolveCustomStateStepMs('bat_paw', fastInteractiveSpec), CUSTOM_INTERACTIVE_MIN_STEP_MS);

  const singleFrameSpec = makeSpec('static.webp', { cols: 1, rows: 1, frameCount: 1, fps: 24 });
  assert.equal(resolveCustomStateStepMs('walk', singleFrameSpec, 100, 72), 0);
  assert.equal(resolveCustomStateStepMs('idle', singleFrameSpec), 0);

  // Locomotion speed sync: faster speed -> shorter step, slower speed -> longer step, clamped to [33, 280]
  assert.equal(isLocomotionCustomState('walk'), true);
  assert.equal(isLocomotionCustomState('trot'), true);
  assert.equal(isLocomotionCustomState('run'), true);

  const walkSpec = makeSpec('walk.webp', { cols: 4, rows: 2, frameCount: 8, fps: 10 }); // base 100ms
  const refStep = resolveCustomStateStepMs('walk', walkSpec, 72, 72);
  const fastStep = resolveCustomStateStepMs('walk', walkSpec, 144, 72);
  const slowStep = resolveCustomStateStepMs('walk', walkSpec, 36, 72);
  const extremeFastStep = resolveCustomStateStepMs('run', walkSpec, 2000, 72);
  const extremeSlowStep = resolveCustomStateStepMs('walk', walkSpec, 5, 72);

  assert.equal(refStep, 100);
  assert.equal(fastStep, 50);
  assert.equal(slowStep, 200);
  assert.ok(fastStep < refStep && refStep < slowStep, 'walk step must scale inversely with moveSpeed');
  assert.equal(extremeFastStep, CUSTOM_INTERACTIVE_MIN_STEP_MS, 'upper speed clamps at >= 33ms');
  assert.equal(extremeSlowStep, 280, 'lower speed clamps at <= 280ms');
}

// 6. Strict 5-image LRU cache cap & mutual Xiaoman eviction hook
{
  releaseAllCustomPackImages();
  let xiaomanEvictCalls = 0;
  bindXiaomanAtlasEviction(() => {
    xiaomanEvictCalls += 1;
  });

  const fakeLoader = async (url) => ({
    src: url,
    naturalWidth: 512,
    naturalHeight: 512,
    width: 512,
    height: 512
  });

  for (let i = 1; i <= 5; i += 1) {
    await loadCustomPackImage(`zmemo-pet://localhost/cat/s${i}.webp`, fakeLoader);
  }
  assert.equal(getCustomPackCacheStats().loadedCount, 5);
  assert.ok(xiaomanEvictCalls >= 5, 'loading custom pack images must trigger Xiaoman eviction hook');

  // Touch s1 so s2 becomes the least-recently-used image
  assert.ok(getCachedCustomPackImage('zmemo-pet://localhost/cat/s1.webp'));

  // Load s6 and s7 -> LRU cap must stay strictly <= 5; s2 and s3 evicted, s1 retained!
  await loadCustomPackImage('zmemo-pet://localhost/cat/s6.webp', fakeLoader);
  await loadCustomPackImage('zmemo-pet://localhost/cat/s7.webp', fakeLoader);

  const stats = getCustomPackCacheStats();
  assert.equal(stats.loadedCount, MAX_CUSTOM_PACK_IMAGES);
  assert.ok(getCachedCustomPackImage('zmemo-pet://localhost/cat/s1.webp'), 'recently touched s1 kept');
  assert.equal(getCachedCustomPackImage('zmemo-pet://localhost/cat/s2.webp'), null, 'oldest s2 evicted');
  assert.equal(getCachedCustomPackImage('zmemo-pet://localhost/cat/s3.webp'), null, 'second oldest s3 evicted');
  assert.ok(getCachedCustomPackImage('zmemo-pet://localhost/cat/s7.webp'), 'newest s7 kept');

  // Selective eviction keeps protected URLs only
  const keep = new Set(['zmemo-pet://localhost/cat/s1.webp', 'zmemo-pet://localhost/cat/s7.webp']);
  const evictedCount = evictUnusedCustomPackImages(keep, 0);
  assert.equal(evictedCount, 3);
  assert.equal(getCustomPackCacheStats().loadedCount, 2);

  // Full release
  releaseAllCustomPackImages();
  assert.equal(getCustomPackCacheStats().loadedCount, 0);
  assert.equal(getCustomPackCacheStats().estimatedMemoryMb, 0);
}

console.log('[test-custom-pet-pack-regressions] PASS (all 6 suites green)');
