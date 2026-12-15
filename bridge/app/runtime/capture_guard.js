'use strict';

// A local preview, an RTMP connection and a transparent overlay can all be healthy
// while the capture used by the encoder has no texture.
function hasSentVideo(stat) {
  return Number(stat?.totalVideoPackets) > 0 || Number(stat?.videoSendBitrate) > 0;
}

function createCaptureGuard({ state, callMediaSdk, createReplacement, configureReplacement,
  destroyEntryVisualFilters, clearVisualResyncTimer, clearGameFallbackTimer,
  orderVisualIdsTopToBottom, sendEvent, debugBridgeCatch }) {
  const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
  let tail = Promise.resolve();
  function serialize(change) {
    const result = tail.then(change);
    tail = result.catch(() => {});
    return result;
  }

  async function texture(visualId) {
    const reply = await callMediaSdk('ls_visual.CheckVisualTexture', { visualId }, 850).catch(() => null);
    // A timeout is not evidence of a lost texture. Never tear down a working source on it.
    return reply?.textureReady;
  }

  async function waitForTexture(id, timeoutMs) {
    const deadline = Date.now() + timeoutMs;
    for (;;) {
      const ready = await texture(id);
      if (ready !== false || Date.now() >= deadline) return ready;
      await sleep(100);
    }
  }

  async function dispose(canvasId, entry) {
    const id = entry.visualId;
    clearVisualResyncTimer(id);
    await destroyEntryVisualFilters(entry);
    await callMediaSdk('ls_canvas.RemoveLayers', { canvasId, layerIds: [id] })
      .catch(err => debugBridgeCatch('capture.detach', err));
    await callMediaSdk('ls_visual.Remove', { visualIds: [id] })
      .catch(err => debugBridgeCatch('capture.remove', err));
    state.visualRuntimeState.delete(id);
  }

  // Called inside serialize(): do not publish the replacement until it has a frame.
  async function recover(clientId, entry) {
    if (!entry || entry.fallbackInFlight || !state.mediaSdkReady || !state.activeCanvasId ||
        state.visualLayerMap.get(clientId) !== entry) return false;
    const canSwitch = (entry.backend === 'ls_game' && entry.matchedLive && entry.windowParam) ||
      (entry.backend === 'ls_monitor' && entry.monitorType === 1);
    const oldId = entry.visualId;
    if (!canSwitch || await texture(oldId) !== false) return false;
    const canvasId = state.activeCanvasId;
    const canvasInfo = { canvasId, sceneInfo: { layoutMode: state.activeLayoutMode, sceneId: state.activeSceneId } };
    const current = () => state.activeCanvasId === canvasId && state.visualLayerMap.get(clientId) === entry;
    entry.fallbackInFlight = true;
    let candidate;
    try {
      const created = await createReplacement(entry);
      const id = created?.visualId;
      if (!id || id === oldId) return false;
      candidate = { ...entry, ...created, filterMap: new Map(), clientCrop: null,
        lastCropFrameKey: '', customUniAttrApplied: false, fallbackInFlight: false, missedTextures: 0 };
      if (!current()) return false;
      const add = () => callMediaSdk('ls_canvas.AddLayers', { canvasId, layerIds: [id] });
      if (state.usingLayoutScene) {
        await callMediaSdk('ls_layout.AddVisuals', { canvasInfo, visualIds: [id] }).catch(add);
      } else {
        await add();
      }
      if (state.usingLayoutScene) {
        // Keep the warming texture underneath the current picture and its overlays.
        await callMediaSdk('ls_layout.ResetOrder', {
          canvasInfo, visualIds: orderVisualIdsTopToBottom([id, ...state.activeVisualIds]),
        });
      }
      if (await waitForTexture(id, 1200) !== true || !current()) return false;
      await configureReplacement(candidate);
      if (!current() || await texture(oldId) !== false) return false;
      const ids = state.activeVisualIds.map(v => v === oldId ? id : v);
      if (state.usingLayoutScene) {
        await callMediaSdk('ls_layout.ResetOrder', {
          canvasInfo, visualIds: orderVisualIdsTopToBottom([oldId, ...ids]),
        });
      }
      if (!current()) return false;
      state.visualLayerMap.set(clientId, candidate);
      state.activeVisualIds = ids;
      const active = candidate;
      candidate = null;
      clearGameFallbackTimer(clientId);
      await dispose(canvasId, entry);
      sendEvent('mediasdk.layerUpdated', { id: clientId, sourceWidth: active.sourceWidth,
        sourceHeight: active.sourceHeight, method: active.method });
      return true;
    } catch (err) {
      debugBridgeCatch('capture.recover', err);
      return false;
    } finally {
      entry.fallbackInFlight = false;
      if (candidate) await dispose(canvasId, candidate);
    }
  }

  async function beforeLive(layers) {
    const screens = layers.filter(l => ['game', 'window', 'monitor'].includes(l.kind));
    const required = screens.length ? screens : layers.filter(l => ['camera', 'mobile_cast', 'media'].includes(l.kind));
    if (!state.activeVisualIds.length) throw new Error('No visible source reached the LIVE canvas. Check Sources.');
    if (!required.length) return;
    const checks = await Promise.all(required.map(layer => {
      const entry = state.visualLayerMap.get(String(layer.id));
      return entry && waitForTexture(entry.visualId, 1500);
    }));
    if (checks.some(Boolean)) return;
    // Texture reads are independent, but replacements mutate a single ordered canvas.
    for (const [index, ready] of checks.entries()) {
      if (ready !== false) continue;
      const id = String(required[index].id);
      const entry = state.visualLayerMap.get(id);
      if (entry && (await recover(id, entry) || await texture(entry.visualId))) return;
    }
    throw new Error('No video frame from the LIVE capture. Restore the window or reselect the display/device in Properties before going LIVE.');
  }

  let checking = false;
  function monitor() {
    if (checking || !state.isStreaming) return;
    checking = true;
    // Telemetry runs every few seconds. Only attempt a swap on sustained loss, never on a dark scene.
    const checks = [];
    for (const [id, entry] of state.visualLayerMap) {
      if (!['ls_game', 'ls_monitor', 'ls_window', 'ls_game_client_wgc'].includes(entry.backend)) continue;
      checks.push(texture(entry.visualId).then(async ready => {
        if (!state.isStreaming || state.visualLayerMap.get(id) !== entry) return;
        entry.missedTextures = ready === false ? (entry.missedTextures || 0) + 1 : 0;
        if (entry.missedTextures !== 2) return;
        await serialize(async () => {
          if (!state.isStreaming || state.visualLayerMap.get(id) !== entry) return;
          if (!await recover(id, entry) && await texture(entry.visualId) === false) {
            sendEvent('bridge.warn', { stage: 'createVisual', layerId: id, message: 'LIVE capture has no frames' });
          }
        });
      }));
    }
    return Promise.all(checks).catch(err => debugBridgeCatch('capture.monitor', err))
      .finally(() => { checking = false; });
  }

  return { serialize, recover, beforeLive, monitor };
}

module.exports = { createCaptureGuard, hasSentVideo };
