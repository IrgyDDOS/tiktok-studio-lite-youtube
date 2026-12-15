'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { createCaptureGuard, hasSentVideo } = require('../app/runtime/capture_guard.js');
const createSceneRpcHandlers = require('../app/rpc/scene.js');
const { orderVisualIdsTopToBottom, buildSceneLayerSignature } = require('../app/protocol_core.js');

function capture(backend = 'ls_monitor') {
  const layer = { id: 'screen', kind: backend === 'ls_game' ? 'game' : 'monitor' };
  const original = { layer, visualId: 'old', backend, matchedLive: true, monitorType: 1, windowParam: { hwnd: 11 } };
  const state = {
    activeCanvasId: 'canvas', activeSceneId: 'program', activeLayoutMode: 0, isStreaming: true,
    activeClientSceneId: 'scene1', usingLayoutScene: true, mediaSdkReady: true,
    activeVisualIds: ['old', 'alert'], visualRuntimeState: new Map(),
    visualLayerMap: new Map([['screen', original], ['overlay', { visualId: 'alert', backend: 'ls_image' }]]),
    pendingTransitionCleanups: new Map(), audioChannelMap: new Map(), sceneSwitchSeq: 0,
  };
  const calls = [];
  const textures = { old: false, replacement: true, alert: true };
  const failures = new Set();
  const trace = name => (...args) => calls.push([name, ...args]);
  const ctx = {
    state, orderVisualIdsTopToBottom, buildSceneLayerSignature,
    clearVisualResyncTimer: trace('clear'), clearGameFallbackTimer: trace('clearGame'),
    destroyEntryVisualFilters: trace('removeFilters'), configureReplacement: trace('configure'),
    debugBridgeCatch: trace('error'), sendEvent: trace('event'),
    createReplacement: async entry => ({ visualId: 'replacement', backend: entry.backend, monitorType: 2 }),
    async callMediaSdk(method, params) {
      calls.push([method, params]);
      if (failures.has(method)) throw new Error(method);
      if (method === 'ls_visual.CheckVisualTexture') return { textureReady: textures[params.visualId] };
      if (method === 'ls_layout.CreateScene') return { sceneId: 'incoming', canvasIds: ['next'] };
      return {};
    },
  };
  return { ctx, state, calls, failures, textures, original, layer, guard: createCaptureGuard(ctx) };
}

test('audio-only traffic and a connected socket are not outgoing LIVE video', () => {
  assert.equal(hasSentVideo({ sendBitrate: 160, audioSendBitrate: 160, totalVideoPackets: '0' }), false);
  assert.equal(hasSentVideo({ videoSendBitrate: 2100 }), true);
  assert.equal(hasSentVideo({ totalVideoPackets: '1' }), true);
});

test('a transparent alert cannot satisfy preflight when screen capture creation failed', async () => {
  const { state, guard, layer } = capture();
  state.visualLayerMap.delete('screen');
  state.activeVisualIds = ['alert'];
  await assert.rejects(guard.beforeLive([layer, { kind: 'alert_box', id: 'overlay' }]), /No video frame/);
  const ready = capture();
  ready.textures.old = true;
  await ready.guard.beforeLive([ready.layer]);
  assert.deepEqual(ready.state.activeVisualIds, ['old', 'alert']);
});

test('a fast Alert Box file swap stays attached on the next full sync', async () => {
  const { ctx, state } = capture();
  const entry = state.visualLayerMap.get('overlay');
  const layer = { kind: 'alert_box', id: 'overlay', sourceKey: 'old.png', imagePath: 'old.png', payload: { path: 'old.png' } };
  Object.assign(entry, { kind: layer.kind, layer, signature: buildSceneLayerSignature(layer) });
  const handlers = createSceneRpcHandlers({ ...ctx, fs: require('node:fs') });
  const result = await handlers['mediasdk.setImageFile']({ id: 'overlay', path: __filename });
  assert.equal(result.visualId, 'alert');
  assert.equal(entry.signature, buildSceneLayerSignature({ kind: 'alert_box', id: 'overlay',
    sourceKey: __filename, imagePath: __filename, payload: { path: __filename } }));
});

test('one late frame does not switch backends; sustained loss preserves overlay order', async () => {
  const { guard, state, textures, calls } = capture();
  await guard.monitor();
  textures.old = true;
  await guard.monitor();
  textures.old = false;
  await guard.monitor();
  assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
  await guard.monitor();
  assert.deepEqual(state.activeVisualIds, ['replacement', 'alert']);
  const finalOrder = calls.filter(([op]) => op === 'ls_layout.ResetOrder').at(-1)[1].visualIds;
  assert.deepEqual(finalOrder.filter(id => id !== 'old'), ['alert', 'replacement']);
  const ready = calls.findIndex(([op, data]) => op === 'ls_visual.CheckVisualTexture' && data.visualId === 'replacement');
  assert.ok(ready >= 0 && ready < calls.findIndex(([op]) => op === 'ls_canvas.RemoveLayers'));
});

test('failed fallback attachment or missing texture preserves the original game layer', async () => {
  for (const mode of ['attach', 'texture']) {
    const { guard, failures, state, calls, original, textures } = capture('ls_game');
    if (mode === 'attach') {
      failures.add('ls_layout.AddVisuals');
      failures.add('ls_canvas.AddLayers');
    } else {
      textures.replacement = undefined;
    }
    assert.equal(await guard.recover('screen', original), false);
    assert.equal(state.visualLayerMap.get('screen'), original);
    assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
    assert.deepEqual(calls.filter(([op]) => op === 'ls_visual.Remove').map(([, data]) => data.visualIds), [['replacement']]);
  }
});

test('a failed scene switch releases the failed canvas, never the outgoing program', async () => {
  const { ctx, failures, state, calls } = capture();
  failures.add('ls_layout.SwitchScene');
  const record = op => async (...args) => { calls.push([op, ...args]); };
  const handlers = createSceneRpcHandlers({ ...ctx,
    initMediaSdk: record('init'), elevateMediaProcessPriorities: record('priority'),
    ensureCanvasReady: record('canvas'), ensureHeadlessSharedTextureSurface: record('surface'),
    shouldUseMediaSdkSceneTransition: () => true, flushAllDeferredTransitionScenes: record('flush'),
    ensureCanvasTransitionFilter: record('transition'), applyLayoutCanvasViewport: record('viewport'),
    cleanupDeferredTransitionScene: record('dispose'),
  });
  await assert.rejects(handlers['mediasdk.syncObsScene']({ sceneId: 'scene2', layers: [] }), /SwitchScene/);
  assert.equal(state.activeCanvasId, 'canvas');
  assert.equal(state.activeSceneId, 'program');
  assert.deepEqual(calls.filter(([op]) => op === 'dispose'), [['dispose', 'next']]);
  assert.equal(state.visualLayerMap.get('screen').visualId, 'old');
});
