'use strict';

module.exports = function createSceneRpcHandlers(ctx) {
  const {
    analyzeBitmapPixels,
    app,
    applyLayoutCanvasViewport,
    buildAudioSettingParam,
    buildSceneLayerSignature,
    buildVisualUniAttrForEntry,
    callMediaSdk,
    cleanupActiveStingerOverlay,
    cleanupDeferredTransitionScene,
    cleanupPrewarmedStinger,
    clearGameFallbackTimer,
    clearVisualResyncTimer,
    createVisualForLayer,
    destroyBrowserSource,
    destroyEntryVisualFilters,
    electron,
    elevateMediaProcessPriorities,
    ensureCanvasReady,
    ensureCanvasTransitionFilter,
    ensureHeadlessSharedTextureSurface,
    enumerateMediaEncoders,
    fallbackStuckGameVisualsToWindowWgc,
    filterEnumeratedAppAudios,
    flushAllDeferredTransitionScenes,
    fs,
    initMediaSdk,
    isDefaultAudioDeviceId,
    isProcessPidAlive,
    mergeCaptureWindows,
    nativeImage,
    normalizeAecOption,
    normalizeAudioOptions,
    orderVisualIdsTopToBottom,
    path,
    prewarmStingerVisual,
    recordAppliedVisualUniAttr,
    refreshVisualClientCrop,
    resolveAppAudioTarget,
    resolveAudioDeviceForChannel,
    resolveLiveWindowParam,
    scheduleGameHookFallback,
    sendEvent,
    shouldUseMediaSdkSceneTransition,
    state,
    syncVisualFiltersForEntry,
    takeMediaSdkSnapshot,
    userDataDir,
    waitForActiveVisualTextures,
  } = ctx;

  const warnScene = (stage, err, extra = {}) => {
    sendEvent('bridge.warn', {
      stage,
      ...extra,
      message: String(err),
    });
  };

  return {
  'mediasdk.listSources': async () => {
    await initMediaSdk();
    const [
      monitors,
      games,
      windows,
      cameras,
      encoders,
      mics,
      defIn,
      speakers,
      defOut,
      appAudiosRaw,
      appAudioSupportRes,
    ] = await Promise.all([
      callMediaSdk('ls_monitor.EnumMonitors', {}).catch(() => ({ monitorParam: [] })),
      callMediaSdk('ls_game.EnumGames', { showIcon: false }).catch(() => ({ gameParams: [] })),
      callMediaSdk('ls_window.EnumWindows', {
        includeMinimized: true,
        showIcon: false,
      }).catch(() => ({ windowParams: [] })),
      callMediaSdk('ls_camera.EnumInputs', {}).catch(() => ({ devices: [] })),
      enumerateMediaEncoders(),
      callMediaSdk('ls_audio.EnumCaptureAudio', {}).catch(() => null),
      callMediaSdk('ls_audio.GetDefaultInput', {}).catch(() => null),
      callMediaSdk('ls_audio.EnumRenderAudio', {}).catch(() => null),
      callMediaSdk('ls_audio.GetDefaultOutput', {}).catch(() => null),
      callMediaSdk('ls_audio.EnumAppAudio', {}).catch(() => ({ audioDevices: [] })),
      callMediaSdk('ls_audio.SystemSupportAppAudio', {}).catch(() => ({ support: false })),
    ]);

    const { audioEncoders, videoEncoders } = encoders;
    const defaultMicDevice = (defIn && defIn.audioDevice && defIn.audioDevice.id && defIn.audioDevice) || null;
    const defaultSpeakerDevice =
      (defOut && defOut.audioDevice && defOut.audioDevice.id && defOut.audioDevice) || null;

    let micList =
      mics && Array.isArray(mics.audioDevices) && mics.audioDevices.length > 0
        ? mics.audioDevices
        : defaultMicDevice
          ? [defaultMicDevice]
          : [];

    let speakerList =
      speakers && Array.isArray(speakers.audioDevices) && speakers.audioDevices.length > 0
        ? speakers.audioDevices
        : defaultSpeakerDevice
          ? [defaultSpeakerDevice]
          : [];

    const defaultMicId = defaultMicDevice ? String(defaultMicDevice.id) : '';
    const defaultSpeakerId = defaultSpeakerDevice ? String(defaultSpeakerDevice.id) : '';
    const appAudioSupported = Boolean(appAudioSupportRes && appAudioSupportRes.support);
    const appAudios = filterEnumeratedAppAudios(
      (appAudiosRaw && appAudiosRaw.audioDevices) || []
    );

    // Merge gameParams + windowParams so EVERY open and minimized game/window is detectable
    // in both Game Capture (games prioritized at top) and Window Capture, just like OBS Studio.
    const rawGames = (games && games.gameParams) || [];
    const rawWindows = (windows && windows.windowParams) || [];
    const gameList = mergeCaptureWindows(rawGames, rawWindows);
    const windowList = mergeCaptureWindows(rawWindows, rawGames);

    return {
      monitors: monitors.monitorParam || [],
      games: gameList,
      windows: windowList,
      cameras: cameras.devices || [],
      microphones: micList,
      speakers: speakerList,
      appAudios,
      defaultMicId,
      defaultSpeakerId,
      appAudioSupported,
      videoEncoders,
      audioEncoders,
      bridgePid: process.pid,
      mediaServerPid: state.mediaServerPid,
    };
  },

  // Full OBS Studio multi-layer scene + multi-channel audio mixer synchronizer
  'mediasdk.syncObsScene': async (params) => {
    const width = Number(params.width) || 1920;
    const height = Number(params.height) || 1080;
    const fps = Number(params.fps) || 60;
    const layoutMode = height > width ? 1 : 0;
    const previewEnabled = Boolean(params.previewEnabled);
    const desiredClientSceneId = params.sceneId ? String(params.sceneId) : '';
    if (params.transition && typeof params.transition === 'object') {
      state.activeTransitionConfig = { ...params.transition };
    }

    await initMediaSdk({ width, height, fps });
    elevateMediaProcessPriorities();
    await ensureCanvasReady(width, height, fps, layoutMode);

    state.previewEnabled = previewEnabled;
    // Run STService shared-texture negotiation concurrently with layer creation so adding a
    // Browser Source spawns its offscreen BrowserWindow immediately without waiting on STService.
    const stSurfacePromise = ensureHeadlessSharedTextureSurface(width, height).catch(() => false);

    // Detach hidden sources, including flattened group and nested scene children.
    // A visibility flag alone can leave the last captured texture on the canvas.
    const desiredLayers = Array.isArray(params.layers)
      ? params.layers.filter((layer) => layer.visible !== false)
      : [];
    const desiredIds = new Set(desiredLayers.map((l) => String(l.id)));
    const desiredAudios = Array.isArray(params.audioChannels) ? params.audioChannels : [];

    // Real OBS-style Stinger Transition: mount a temporary full-canvas top-most `ls_fav` video
    // overlay playing the user's .webm/.mov/.mp4/.gif on the active canvas, wait until the
    // configured Cut Point (middleProgress * durationMs), swap underlying scene layers underneath
    // the stinger, and dispose the stinger cleanly once playback completes.
    let activeStingerVisualId = null;
    let stingerCutAt = 0;
    let stingerEndAt = 0;
    let deferredStingerRemovals = [];
    const activeTr = state.activeTransitionConfig || {};
    const activeTrKind = String(activeTr.kind || '').trim().toLowerCase();
    const isCrossSceneSwitch =
      Boolean(state.activeClientSceneId) &&
      Boolean(desiredClientSceneId) &&
      state.activeClientSceneId !== desiredClientSceneId &&
      Boolean(state.activeCanvasId) &&
      Number(state.activeLayoutMode) === Number(layoutMode);

    if (
      isCrossSceneSwitch &&
      (activeTrKind === 'stinger' || activeTrKind === 'cartoon') &&
      typeof activeTr.filePath === 'string' &&
      activeTr.filePath.trim() &&
      fs.existsSync(activeTr.filePath.trim())
    ) {
      await cleanupActiveStingerOverlay().catch(() => {});
      const stingerDurMs = Math.max(
        200,
        Math.min(10000, Math.round(Number(activeTr.durationMs) || 1200))
      );
      const midRaw = Number(activeTr.middleProgress);
      const stingerMid = Number.isFinite(midRaw) ? Math.max(0.05, Math.min(0.95, midRaw)) : 0.5;
      const cutDelayMs = Math.max(80, Math.round(stingerDurMs * stingerMid));
      const stingerStartedAt = Date.now();
      stingerCutAt = stingerStartedAt + cutDelayMs;
      stingerEndAt = stingerStartedAt + stingerDurMs + 180;

      const stingerFile = activeTr.filePath.trim();
      let createdStinger = null;
      let wasPrewarmed = false;
      if (
        state.prewarmedStinger &&
        state.prewarmedStinger.filePath === stingerFile &&
        state.prewarmedStinger.width === width &&
        state.prewarmedStinger.height === height &&
        state.prewarmedStinger.visualId
      ) {
        createdStinger = state.prewarmedStinger;
        state.prewarmedStinger = null;
        wasPrewarmed = true;
      } else {
        const stingerLayer = {
          id: '__stinger_overlay__',
          kind: 'media',
          mediaPath: stingerFile,
          mediaLoop: false,
          mediaHardDecode: false,
          mediaVolume: 1.0,
          x: 0,
          y: 0,
          width,
          height,
          sourceWidth: width,
          sourceHeight: height,
          visible: true,
          opacity: 100,
        };
        createdStinger = await createVisualForLayer(
          stingerLayer,
          width,
          height,
          fps,
          {},
          null
        ).catch((err) => {
          warnScene('createStingerVisual', err);
          return null;
        });
      }
      if (createdStinger && createdStinger.visualId) {
        activeStingerVisualId = String(createdStinger.visualId);
        state.activeStingerOverlay = {
          visualId: activeStingerVisualId,
          canvasId: String(state.activeCanvasId),
          filePath: stingerFile,
          width,
          height,
          uniAttr: createdStinger.uniAttr || null,
          reusable: true,
          timer: null,
        };
        const canvasInfo = {
          canvasId: state.activeCanvasId,
          sceneInfo: { layoutMode: state.activeLayoutMode, sceneId: state.activeSceneId },
        };
        if (state.usingLayoutScene) {
          await callMediaSdk('ls_layout.AddVisuals', {
            canvasInfo,
            visualIds: [activeStingerVisualId],
          }).catch(() =>
            callMediaSdk('ls_canvas.AddLayers', {
              canvasId: state.activeCanvasId,
              layerIds: [activeStingerVisualId],
            })
          );
          if (createdStinger.uniAttr) {
            await callMediaSdk('ls_visual.SetVisualUniAttr', {
              visualId: activeStingerVisualId,
              visualUniAttr: createdStinger.uniAttr,
            }).catch(() => {});
          }
          await callMediaSdk('ls_layout.ResetOrder', {
            canvasInfo,
            visualIds: orderVisualIdsTopToBottom([...state.activeVisualIds, activeStingerVisualId]),
          }).catch(() => {});
        } else {
          await callMediaSdk('ls_canvas.AddLayers', {
            canvasId: state.activeCanvasId,
            layerIds: [activeStingerVisualId],
          }).catch(() => {});
          if (createdStinger.uniAttr) {
            await callMediaSdk('ls_visual.SetVisualUniAttr', {
              visualId: activeStingerVisualId,
              visualUniAttr: createdStinger.uniAttr,
            }).catch(() => {});
          }
        }
        if (wasPrewarmed) {
          // Pre-warmed visual is already parked at 0s with restartWhenBecomeActive=true; resume cleanly without mid-start seek stall.
          await callMediaSdk('ls_fav.Resume', { visualId: activeStingerVisualId }).catch(() => {});
        }
        // Do NOT sleep here: pre-enumerate & create incoming Scene B visuals off-canvas while the
        // Stinger sweeps in, then swap atomically at exact `stingerCutAt` with zero post-stinger lag!
      }
    }

    // Real MediaSDK dual-scene GPU transition when switching to a different scene with a non-Cut transition.
    // Verified against TikTok LIVE Studio 1.41.2 (8504.a255e9e0.js): attach CANVAS_FILTER_TRANSITION
    // to both outgoing & incoming canvases, populate incoming canvas, then call ls_layout.SwitchScene.
    let pendingSceneSwitchTransition = null;
    if (
      shouldUseMediaSdkSceneTransition({
        fromClientSceneId: state.activeClientSceneId,
        toClientSceneId: desiredClientSceneId,
        fromLayoutMode: state.activeLayoutMode,
        toLayoutMode: layoutMode,
        usingLayoutScene: state.usingLayoutScene,
        hasActiveCanvas: Boolean(state.activeCanvasId),
        transition: state.activeTransitionConfig,
      })
    ) {
      await flushAllDeferredTransitionScenes();
      const oldSceneId = state.activeSceneId;
      const oldCanvasId = state.activeCanvasId;
      const oldLayoutMode = state.activeLayoutMode;
      const nextSdkSceneId = `obs_scene_${layoutMode}_${++state.sceneSwitchSeq}`;
      const sc = await callMediaSdk('ls_layout.CreateScene', {
        sceneInfo: { layoutMode, sceneId: nextSdkSceneId },
      }).catch(() => null);
      if (sc && Array.isArray(sc.canvasIds) && sc.canvasIds.length > 0) {
        const newSceneId = sc.sceneId ? String(sc.sceneId) : nextSdkSceneId;
        const newCanvasId = sc.canvasIds[0];
        const filterId = await ensureCanvasTransitionFilter(state.activeTransitionConfig, [
          oldCanvasId,
          newCanvasId,
        ]);

        // Release exclusive hardware camera devices from outgoing scene if also needed in incoming scene
        const incomingCameraKeys = new Set(
          desiredLayers
            .filter((l) => String(l.kind || '').trim().toLowerCase() === 'camera')
            .map((l) => String(l.sourceKey || ''))
        );
        const retainedOldEntries = [];
        const releaseOldCameraIds = [];
        for (const [cid, entry] of state.visualLayerMap.entries()) {
          if (entry.kind === 'camera' && incomingCameraKeys.has(String(entry.layer?.sourceKey || ''))) {
            clearVisualResyncTimer(entry.visualId);
            await destroyEntryVisualFilters(entry).catch(() => {
              // Best-effort cleanup of outgoing camera filters during scene transition.
            });
            releaseOldCameraIds.push(entry.visualId);
            state.visualRuntimeState.delete(entry.visualId);
          } else {
            retainedOldEntries.push([cid, entry]);
          }
        }
        if (releaseOldCameraIds.length > 0) {
          await callMediaSdk('ls_canvas.RemoveLayers', {
            canvasId: oldCanvasId,
            layerIds: releaseOldCameraIds,
          }).catch(() => {
            // Best-effort cleanup: outgoing camera layers may already be detached.
          });
          await callMediaSdk('ls_visual.Remove', {
            visualIds: releaseOldCameraIds,
          }).catch(() => {
            // Best-effort cleanup: outgoing camera visuals may already be removed.
          });
        }

        state.activeSceneId = newSceneId;
        state.activeCanvasId = newCanvasId;
        state.activeLayoutMode = layoutMode;
        state.visualLayerMap = new Map();
        await applyLayoutCanvasViewport(width, height).catch((err) =>
          warnScene('applyLayoutCanvasViewport', err)
        );

        const durMs = Math.max(
          50,
          Math.min(10000, Math.round(Number(state.activeTransitionConfig?.durationMs) || 300))
        );
        pendingSceneSwitchTransition = {
          newSceneId,
          layoutMode,
          durMs,
          outgoing: {
            sceneId: oldSceneId,
            canvasId: oldCanvasId,
            layoutMode: oldLayoutMode,
            visualEntries: retainedOldEntries,
            filterId,
          },
        };
      }
    }

    const discardIncomingScene = async () => {
      if (!pendingSceneSwitchTransition) return;
      const { outgoing } = pendingSceneSwitchTransition;
      const failed = String(state.activeCanvasId);
      state.pendingTransitionCleanups.set(failed, {
        sceneId: state.activeSceneId, canvasId: state.activeCanvasId,
        layoutMode: state.activeLayoutMode, visualEntries: [...state.visualLayerMap],
        filterId: outgoing.filterId,
      });
      state.activeSceneId = outgoing.sceneId;
      state.activeCanvasId = outgoing.canvasId;
      state.activeLayoutMode = outgoing.layoutMode;
      state.visualLayerMap = new Map(outgoing.visualEntries);
      state.activeVisualIds = outgoing.visualEntries.map(([, entry]) => entry.visualId);
      await cleanupDeferredTransitionScene(failed);
      await applyLayoutCanvasViewport(width, height);
    };

    // 1. Remove layers no longer in the active scene (only when updating the same canvas in-place).
    // During an active Stinger transition, keep outgoing Scene A layers visible under the incoming
    // Stinger until exact `stingerCutAt`, while Scene B layers are pre-created off-canvas below!
    const toRemoveVisuals = [];
    for (const [clientId, entry] of state.visualLayerMap.entries()) {
      if (!desiredIds.has(clientId)) {
        if (activeStingerVisualId) {
          deferredStingerRemovals.push([clientId, entry]);
          state.visualLayerMap.delete(clientId);
        } else {
          clearGameFallbackTimer(clientId);
          clearVisualResyncTimer(entry.visualId);
          await destroyEntryVisualFilters(entry);
          toRemoveVisuals.push(entry.visualId);
          destroyBrowserSource(clientId, { deleteFiles: entry.kind === 'browser' });
          state.visualRuntimeState.delete(entry.visualId);
          state.visualLayerMap.delete(clientId);
        }
      }
    }
    if (toRemoveVisuals.length > 0 && state.activeCanvasId) {
      await callMediaSdk('ls_canvas.RemoveLayers', {
        canvasId: state.activeCanvasId,
        layerIds: toRemoveVisuals,
      }).catch(() => {
        // Best-effort cleanup: removed layers may already be detached from canvas.
      });
      await callMediaSdk('ls_visual.Remove', {
        visualIds: toRemoveVisuals,
      }).catch(() => {
        // Best-effort cleanup: removed visuals may already be destroyed.
      });
    }

    const needsMonitors = desiredLayers.some((l) => {
      if (String(l.kind || 'monitor').trim().toLowerCase() !== 'monitor') return false;
      const ex = state.visualLayerMap.get(String(l.id));
      return !ex || ex.signature !== buildSceneLayerSignature(l);
    });
    const hasAppAudio = desiredAudios.some(
      (a) => a && String(a.kind || '').trim().toLowerCase() === 'app'
    );
    const needsWindows =
      hasAppAudio ||
      desiredLayers.some((l) => {
        const k = String(l.kind || '').trim().toLowerCase();
        return k === 'window' || k === 'game';
      });
    const needsDefaultMic = desiredAudios.some((a) => {
      if (!a) return false;
      const k = String(a.kind || 'mic').trim().toLowerCase();
      return k !== 'speaker' && k !== 'app' && isDefaultAudioDeviceId(a.device && a.device.id);
    });
    const needsDefaultSpeaker = desiredAudios.some((a) => {
      if (!a) return false;
      const k = String(a.kind || 'mic').trim().toLowerCase();
      return k === 'speaker' && isDefaultAudioDeviceId(a.device && a.device.id);
    });

    const [
      enumMonResp,
      enumWinResp,
      enumGameResp,
      enumAppAudioResp,
      defInResp,
      defOutResp,
    ] = await Promise.all([
      needsMonitors
        ? callMediaSdk('ls_monitor.EnumMonitors', {}).catch(() => ({ monitorParam: [] }))
        : Promise.resolve({ monitorParam: [] }),
      needsWindows
        ? callMediaSdk('ls_window.EnumWindows', {
            includeMinimized: true,
            showIcon: false,
          }).catch(() => ({ windowParams: [] }))
        : Promise.resolve({ windowParams: [] }),
      needsWindows
        ? callMediaSdk('ls_game.EnumGames', { showIcon: false }).catch(() => ({ gameParams: [] }))
        : Promise.resolve({ gameParams: [] }),
      hasAppAudio
        ? callMediaSdk('ls_audio.EnumAppAudio', {}).catch(() => ({ audioDevices: [] }))
        : Promise.resolve({ audioDevices: [] }),
      needsDefaultMic
        ? callMediaSdk('ls_audio.GetDefaultInput', {}).catch(() => null)
        : Promise.resolve(null),
      needsDefaultSpeaker
        ? callMediaSdk('ls_audio.GetDefaultOutput', {}).catch(() => null)
        : Promise.resolve(null),
    ]);

    const liveWindowList =
      enumWinResp && Array.isArray(enumWinResp.windowParams) ? enumWinResp.windowParams : [];
    const liveGameList =
      enumGameResp && Array.isArray(enumGameResp.gameParams) ? enumGameResp.gameParams : [];

    const combinedWindows = [];
    const seenHwnds = new Set();
    for (const w of [...liveWindowList, ...liveGameList]) {
      if (!w) continue;
      const key = String(w.hwnd || '');
      if (key && seenHwnds.has(key)) continue;
      if (key) seenHwnds.add(key);
      combinedWindows.push(w);
    }
    const liveSources = {
      monitors: enumMonResp && Array.isArray(enumMonResp.monitorParam) ? enumMonResp.monitorParam : [],
      windows: combinedWindows,
    };

    // 2. Create or update each layer in Z-order (bottom to top)
    const orderedVisualIds = [];
    const newlyAddedVisuals = [];

    for (const layer of desiredLayers) {
      const clientId = String(layer.id);
      const normKind = String(layer.kind || 'monitor').trim().toLowerCase();
      const sig = buildSceneLayerSignature(layer);

      let existing = state.visualLayerMap.get(clientId);
      if (existing && existing.signature !== sig) {
        clearGameFallbackTimer(clientId);
        clearVisualResyncTimer(existing.visualId);
        await destroyEntryVisualFilters(existing);
        await callMediaSdk('ls_canvas.RemoveLayers', {
          canvasId: state.activeCanvasId,
          layerIds: [existing.visualId],
        }).catch(() => {
          // Best-effort cleanup before recreating layer after signature change.
        });
        await callMediaSdk('ls_visual.Remove', {
          visualIds: [existing.visualId],
        }).catch(() => {
          // Best-effort cleanup before recreating layer after signature change.
        });
        destroyBrowserSource(clientId);
        state.visualRuntimeState.delete(existing.visualId);
        state.visualLayerMap.delete(clientId);
        existing = null;
      }

      if (!existing) {
        try {
          const created = await createVisualForLayer(layer, width, height, fps, liveSources);
          if (created && created.visualId) {
            const entry = {
              visualId: created.visualId,
              kind: normKind,
              effectiveType: created.effectiveType,
              backend: created.backend,
              monitorType: created.monitorType,
              method: created.method || normKind,
              windowParam: created.windowParam,
              matchedLive: created.matchedLive,
              clientCrop: null,
              lastCropFrameKey: '',
              customUniAttrApplied: false,
              filterMap: new Map(),
              sourceWidth:
                Number(created.sourceWidth) ||
                Number(created.windowParam && created.windowParam.windowSize && created.windowParam.windowSize.x) ||
                Number(layer.sourceWidth) ||
                width,
              sourceHeight:
                Number(created.sourceHeight) ||
                Number(created.windowParam && created.windowParam.windowSize && created.windowParam.windowSize.y) ||
                Number(layer.sourceHeight) ||
                height,
              layer: { ...layer },
              signature: sig,
            };
            state.visualLayerMap.set(clientId, entry);
            orderedVisualIds.push(created.visualId);
            newlyAddedVisuals.push({
              clientId,
              entry,
              visualId: created.visualId,
            });
          }
        } catch (err) {
          sendEvent('bridge.warn', {
            stage: 'createVisual',
            layerId: clientId,
            message: String(err),
          });
        }
      } else {
        existing.layer = { ...layer };
        if (
          (existing.backend === 'ls_game_client_wgc' ||
            existing.backend === 'ls_window' ||
            existing.backend === 'ls_game') &&
          existing.matchedLive
        ) {
          const liveRefreshed = resolveLiveWindowParam(
            existing.windowParam || layer.payload || {},
            liveSources.windows || []
          );
          if (liveRefreshed.matchedLive) {
            existing.windowParam = liveRefreshed.windowParam;
          }
          await refreshVisualClientCrop(existing, { waitForFrameMs: 0 }).catch((err) =>
            warnScene('refreshVisualClientCrop', err, { visualId: existing.visualId })
          );
        }
        const uniAttr = buildVisualUniAttrForEntry(existing, layer, width, height, fps);
        orderedVisualIds.push(existing.visualId);
        await callMediaSdk('ls_visual.SetVisualUniAttr', {
          visualId: existing.visualId,
          visualUniAttr: uniAttr,
        })
          .then(() => {
            recordAppliedVisualUniAttr(existing, uniAttr);
          })
          .catch((err) =>
            warnScene('setVisualUniAttr', err, { layerId: clientId, visualId: existing.visualId })
          );
        await syncVisualFiltersForEntry(existing, layer.filters).catch((err) =>
          warnScene('syncVisualFilters', err, { layerId: clientId, visualId: existing.visualId })
        );
      }
    }

    if (state.activeCanvasId) {
      if (activeStingerVisualId && stingerCutAt > 0) {
        // Wait only the remaining time until the Stinger reaches 100% cover (Cut Point).
        // Incoming Scene B visuals were already created off-canvas above, so the swap below is instant!
        const remainingCutMs = Math.max(0, stingerCutAt - Date.now());
        if (remainingCutMs > 0) {
          await new Promise((r) => setTimeout(r, remainingCutMs));
        }
      }

      const layoutCanvasInfo = {
        sceneInfo: { layoutMode: state.activeLayoutMode, sceneId: state.activeSceneId },
        canvasId: state.activeCanvasId,
      };
      const stingerAsyncCropVisuals = [];
      if (newlyAddedVisuals.length > 0) {
        const newlyAddedVisualIds = newlyAddedVisuals.map((item) => item.visualId);
        const attach = () => callMediaSdk('ls_canvas.AddLayers', {
          canvasId: state.activeCanvasId, layerIds: newlyAddedVisualIds,
        });
        try {
          if (state.usingLayoutScene) {
            await callMediaSdk('ls_layout.AddVisuals', {
              canvasInfo: layoutCanvasInfo, visualIds: newlyAddedVisualIds,
            }).catch(attach);
          } else {
            await attach();
          }
        } catch (err) {
          // Do not report unattached textures as usable or cache them as a successful sync.
          for (const { clientId, entry } of newlyAddedVisuals) {
            state.visualLayerMap.delete(clientId);
            state.visualRuntimeState.delete(entry.visualId);
            if (entry.kind === 'browser') destroyBrowserSource(clientId);
          }
          await callMediaSdk('ls_visual.Remove', { visualIds: newlyAddedVisualIds })
            .catch(cleanupErr => warnScene('removeUnattachedVisuals', cleanupErr));
          await discardIncomingScene();
          throw err;
        }

        // Wait briefly for newly added window/game sources to deliver their first frame and
        // native ApplyGameWindowClientClip insets BEFORE applying SetVisualUniAttr so we never
        // overwrite client-area clipping and can report exact client sourceWidth/sourceHeight.
        // During an active Stinger cut, apply transform immediately (0ms wait) and refine DWM
        // client crop asynchronously so Scene B appears instantaneously behind the Stinger!
        for (const added of newlyAddedVisuals) {
          const isWinOrGame =
            added.entry.backend === 'ls_game_client_wgc' ||
            added.entry.backend === 'ls_window' ||
            added.entry.backend === 'ls_game';
          if (isWinOrGame) {
            if (activeStingerVisualId) {
              await refreshVisualClientCrop(added.entry, { waitForFrameMs: 0 }).catch(() => {});
              stingerAsyncCropVisuals.push(added);
            } else {
              await refreshVisualClientCrop(added.entry, { waitForFrameMs: 420 }).catch((err) =>
                warnScene('refreshVisualClientCrop', err, { visualId: added.visualId })
              );
            }
          }
          const finalUniAttr = buildVisualUniAttrForEntry(
            added.entry,
            added.entry.layer,
            width,
            height,
            fps
          );
          await callMediaSdk('ls_visual.SetVisualUniAttr', {
            visualId: added.visualId,
            visualUniAttr: finalUniAttr,
          })
            .then(() => {
              recordAppliedVisualUniAttr(added.entry, finalUniAttr);
            })
            .catch((err) =>
              warnScene('setVisualUniAttr', err, { layerId: added.clientId, visualId: added.visualId })
            );

          await syncVisualFiltersForEntry(added.entry, added.entry.layer.filters).catch((err) =>
            warnScene('syncVisualFilters', err, { layerId: added.clientId, visualId: added.visualId })
          );

          if (added.entry.backend === 'ls_game' && added.entry.matchedLive && added.entry.windowParam) {
            scheduleGameHookFallback(added.clientId, added.visualId);
          }
        }
      }

      // Atomically detach outgoing Scene A layers right at the Stinger Cut Point
      if (deferredStingerRemovals.length > 0) {
        const deferredIds = [];
        for (const [clientId, entry] of deferredStingerRemovals) {
          clearGameFallbackTimer(clientId);
          clearVisualResyncTimer(entry.visualId);
          await destroyEntryVisualFilters(entry).catch(() => {});
          deferredIds.push(entry.visualId);
          destroyBrowserSource(clientId, { deleteFiles: entry.kind === 'browser' });
          state.visualRuntimeState.delete(entry.visualId);
        }
        if (deferredIds.length > 0) {
          await callMediaSdk('ls_canvas.RemoveLayers', {
            canvasId: state.activeCanvasId,
            layerIds: deferredIds,
          }).catch(() => {});
          // Destroy old visuals asynchronously so syncObsScene returns immediately after the cut
          callMediaSdk('ls_visual.Remove', { visualIds: deferredIds }).catch(() => {});
        }
      }

      const finalOrderIds = activeStingerVisualId
        ? [...orderedVisualIds, activeStingerVisualId]
        : orderedVisualIds;
      const orderChanged =
        Boolean(activeStingerVisualId) ||
        orderedVisualIds.length !== state.activeVisualIds.length ||
        orderedVisualIds.some((id, i) => id !== state.activeVisualIds[i]);
      if (orderChanged && finalOrderIds.length > 1 && state.usingLayoutScene) {
        await callMediaSdk('ls_layout.ResetOrder', {
          canvasInfo: layoutCanvasInfo,
          visualIds: orderVisualIdsTopToBottom(finalOrderIds),
        }).catch((err) => warnScene('resetLayerOrder', err));
      }
      if (stingerAsyncCropVisuals.length > 0) {
        // Refine DWM client crop in background right after cut without stalling the transition
        Promise.all(
          stingerAsyncCropVisuals.map(async (added) => {
            if (state.visualLayerMap.get(added.clientId) !== added.entry) return;
            await refreshVisualClientCrop(added.entry, { waitForFrameMs: 320 }).catch(() => {});
            if (state.visualLayerMap.get(added.clientId) !== added.entry) return;
            const refined = buildVisualUniAttrForEntry(
              added.entry,
              added.entry.layer,
              width,
              height,
              fps
            );
            await callMediaSdk('ls_visual.SetVisualUniAttr', {
              visualId: added.visualId,
              visualUniAttr: refined,
            })
              .then(() => recordAppliedVisualUniAttr(added.entry, refined))
              .catch(() => {});
          })
        ).catch(() => {});
      }
      if (activeStingerVisualId && state.activeStingerOverlay) {
        const stingerVid = activeStingerVisualId;
        const remainingTailMs = Math.max(120, stingerEndAt - Date.now());
        state.activeStingerOverlay.timer = setTimeout(() => {
          cleanupActiveStingerOverlay(stingerVid).catch(() => {});
        }, remainingTailMs);
      }
    }

    if (pendingSceneSwitchTransition) {
      const { newSceneId, layoutMode: switchMode, durMs, outgoing } = pendingSceneSwitchTransition;
      try {
        if (desiredLayers.length && !orderedVisualIds.length) {
          throw new Error('No sources could be attached to the incoming scene.');
        }
        await callMediaSdk('ls_layout.SwitchScene', {
          sceneInfo: { layoutMode: switchMode, sceneId: newSceneId },
        });
      } catch (err) {
        // The current canvas is still on air. Never schedule it for deletion on failure.
        await discardIncomingScene();
        throw err;
      }
      await applyLayoutCanvasViewport(width, height).catch((err) =>
        warnScene('applyLayoutCanvasViewport', err)
      );
      const oldCidKey = String(outgoing.canvasId || '');
      if (oldCidKey) {
        const timer = setTimeout(() => {
          cleanupDeferredTransitionScene(oldCidKey).catch(() => {
            // Best-effort cleanup of expired deferred transition scene.
          });
        }, durMs + 500);
        state.pendingTransitionCleanups.set(oldCidKey, { ...outgoing, timer });
      }
    }
    if (desiredClientSceneId) {
      state.activeClientSceneId = desiredClientSceneId;
    }

    state.activeVisualIds = orderedVisualIds;
    state.lastSceneSyncAt = Date.now();

    if (params.prepareLive) await ctx.captureGuard.beforeLive(desiredLayers);

    const syncedLayers = desiredLayers
      .map((layer) => {
        const clientId = String(layer.id);
        const entry = state.visualLayerMap.get(clientId);
        if (!entry) return null;
        return {
          id: clientId,
          sourceWidth: Math.round(
            Number(entry.sourceWidth) || Number(layer.sourceWidth) || width
          ),
          sourceHeight: Math.round(
            Number(entry.sourceHeight) || Number(layer.sourceHeight) || height
          ),
          method: String(entry.method || entry.backend || entry.kind || 'unknown'),
        };
      })
      .filter(Boolean);

    // 3. Synchronize Audio Mixer channels
    // Matching TikTok LIVE Studio 1.41.2 uot (Lve) & Ove: at most one primary microphone uses
    // Lyrax (isLyrax: true) and receives ANS/AGC options; speaker loopback and app audio use
    // non-Lyrax WASAPI/APP sources without ANS/AGC fields to prevent LyraxEngine errors.
    const desiredAudioIds = new Set(desiredAudios.map((a) => String(a.id)));

    for (const [clientAid, entry] of state.audioChannelMap.entries()) {
      if (!desiredAudioIds.has(clientAid)) {
        await callMediaSdk('ls_audio.StopAudioCapture', { audioId: entry.audioId }).catch(() => {
          // Best-effort audio teardown: removed channel may already be stopped.
        });
        await callMediaSdk('ls_audio.RemoveAudio', { audioId: entry.audioId }).catch(() => {
          // Best-effort audio teardown: removed channel may already be gone.
        });
        state.rawAudioPeaks.delete(entry.audioId);
        state.audioChannelMap.delete(clientAid);
      }
    }

    let fallbackMics = [];
    let fallbackSpeakers = [];
    if (needsDefaultMic && !(defInResp && defInResp.audioDevice && defInResp.audioDevice.id)) {
      const m = await callMediaSdk('ls_audio.EnumCaptureAudio', {}).catch(() => null);
      fallbackMics = (m && Array.isArray(m.audioDevices) && m.audioDevices) || [];
    }
    if (needsDefaultSpeaker && !(defOutResp && defOutResp.audioDevice && defOutResp.audioDevice.id)) {
      const s = await callMediaSdk('ls_audio.EnumRenderAudio', {}).catch(() => null);
      fallbackSpeakers = (s && Array.isArray(s.audioDevices) && s.audioDevices) || [];
    }

    const liveAudioDevices = {
      defaultInput: (defInResp && defInResp.audioDevice) || null,
      defaultOutput: (defOutResp && defOutResp.audioDevice) || null,
      microphones: fallbackMics,
      speakers: fallbackSpeakers,
    };
    const liveAppAudioList = filterEnumeratedAppAudios(
      (enumAppAudioResp && enumAppAudioResp.audioDevices) || []
    );

    const resolvedChannels = desiredAudios.map((ch) => {
      const clientAid = String(ch.id);
      const normKind = String(ch.kind || 'mic').trim().toLowerCase();
      if (normKind === 'app') {
        const res = resolveAppAudioTarget(ch, {
          appAudios: liveAppAudioList,
          windows: liveWindowList,
          games: liveGameList,
          isPidAlive: isProcessPidAlive,
        });
        return {
          ch,
          clientAid,
          normKind,
          resolved: res.resolved,
          usesDefault: false,
          deviceId: res.deviceId,
          device: res.device,
        };
      }
      const res = resolveAudioDeviceForChannel(ch, liveAudioDevices);
      return {
        ch,
        clientAid,
        normKind,
        resolved: res.resolved,
        usesDefault: res.usesDefault,
        deviceId: res.deviceId,
        device: res.device,
      };
    });

    const channelNeedsLyraxDsp = (ch) => {
      if (!ch || ch.isLyrax === false) return false;
      const { ansOption, agcOption } = normalizeAudioOptions(ch.ansOption, ch.agcOption);
      const aecOption = normalizeAecOption(ch.aecOption);
      return ansOption !== 0 || agcOption !== 1 || aecOption !== 0;
    };

    let lyraxOwnerClientId = null;
    for (const item of resolvedChannels) {
      if (
        !item.resolved ||
        item.normKind === 'speaker' ||
        item.normKind === 'app' ||
        !channelNeedsLyraxDsp(item.ch)
      ) {
        continue;
      }
      const existing = state.audioChannelMap.get(item.clientAid);
      if (
        existing &&
        existing.isLyrax &&
        existing.deviceId === item.deviceId &&
        existing.kind === item.normKind
      ) {
        lyraxOwnerClientId = item.clientAid;
        break;
      }
    }
    if (!lyraxOwnerClientId) {
      for (const item of resolvedChannels) {
        if (
          !item.resolved ||
          item.normKind === 'speaker' ||
          item.normKind === 'app' ||
          !channelNeedsLyraxDsp(item.ch)
        ) {
          continue;
        }
        lyraxOwnerClientId = item.clientAid;
        break;
      }
    }

    for (const item of resolvedChannels) {
      const { ch, clientAid, normKind, resolved, usesDefault, deviceId: devId, device: devObj } = item;

      let existing = state.audioChannelMap.get(clientAid);
      if (!resolved || !devId || !devObj) {
        if (existing) {
          await callMediaSdk('ls_audio.StopAudioCapture', { audioId: existing.audioId }).catch(() => {
            // Best-effort audio teardown when device becomes unavailable.
          });
          await callMediaSdk('ls_audio.RemoveAudio', { audioId: existing.audioId }).catch(() => {
            // Best-effort audio teardown when device becomes unavailable.
          });
          state.rawAudioPeaks.delete(existing.audioId);
          state.audioChannelMap.delete(clientAid);
        }
        continue;
      }

      const wantLyrax = clientAid === lyraxOwnerClientId;

      if (
        existing &&
        (existing.deviceId !== devId ||
          existing.kind !== normKind ||
          Boolean(existing.isLyrax) !== wantLyrax)
      ) {
        await callMediaSdk('ls_audio.StopAudioCapture', { audioId: existing.audioId }).catch(() => {
          // Best-effort audio teardown before switching device/mode.
        });
        await callMediaSdk('ls_audio.RemoveAudio', { audioId: existing.audioId }).catch(() => {
          // Best-effort audio teardown before switching device/mode.
        });
        state.rawAudioPeaks.delete(existing.audioId);
        state.audioChannelMap.delete(clientAid);
        existing = null;
      }

      const settingParam = buildAudioSettingParam(ch);
      const { ansOption, agcOption } = normalizeAudioOptions(ch.ansOption, ch.agcOption);
      const aecOption = normalizeAecOption(ch.aecOption);

      if (!existing) {
        let createdRes = null;
        let actualIsLyrax = false;
        if (normKind === 'app') {
          createdRes = await callMediaSdk('ls_audio.CreateAPPAudio', {
            audioUniAttr: {
              type: 2, // AUDIO_APP
              audioTrack: 1, // AUDIO_TRACK_0
              device: devObj,
              settingParam,
              captureParam: {},
            },
            excludePid: false,
          }).catch(() => null);
        } else {
          const inputType = normKind === 'speaker' ? 2 : 1;
          const baseWasReq = {
            audioUniAttr: {
              type: 1, // AUDIO_WAS
              audioTrack: 1, // AUDIO_TRACK_0
              device: devObj,
              settingParam,
              captureParam: {},
            },
            audioInputType: inputType,
            isLyrax: wantLyrax,
          };
          createdRes = await callMediaSdk('ls_audio.CreateWASAudio', baseWasReq).catch(() => null);
          if (createdRes && createdRes.audioId) {
            actualIsLyrax = wantLyrax;
          } else if (wantLyrax) {
            createdRes = await callMediaSdk('ls_audio.CreateWASAudio', {
              ...baseWasReq,
              isLyrax: false,
            }).catch(() => null);
            actualIsLyrax = false;
          }
        }

        if (createdRes && createdRes.audioId) {
          state.audioChannelMap.set(clientAid, {
            audioId: createdRes.audioId,
            kind: normKind,
            deviceId: devId,
            usesDefault,
            isLyrax: actualIsLyrax,
            lastChannel: ch,
          });
          await callMediaSdk('ls_audio.StartAudioCapture', {
            audioId: createdRes.audioId,
          }).catch((err) => warnScene('startAudioCapture', err, { audioId: createdRes.audioId }));
          const uniAttrUpdate = actualIsLyrax
            ? { settingParam, ansOption, agcOption, aecOption }
            : { settingParam };
          await callMediaSdk('ls_audio.SetAudioUniAttr', {
            audioId: createdRes.audioId,
            audioUniAttr: uniAttrUpdate,
          }).catch((err) => warnScene('setAudioUniAttr', err, { audioId: createdRes.audioId }));
        }
      } else {
        existing.lastChannel = ch;
        existing.usesDefault = usesDefault;
        const uniAttrUpdate = existing.isLyrax
          ? { settingParam, ansOption, agcOption, aecOption }
          : { settingParam };
        await callMediaSdk('ls_audio.SetAudioUniAttr', {
          audioId: existing.audioId,
          audioUniAttr: uniAttrUpdate,
        }).catch((err) => warnScene('setAudioUniAttr', err, { audioId: existing.audioId }));
      }
    }

    state.activeAudioIds = Array.from(state.audioChannelMap.values()).map((v) => v.audioId);
    await stSurfacePromise;

    return {
      synced: true,
      canvasId: state.activeCanvasId,
      visualCount: state.activeVisualIds.length,
      audioCount: state.activeAudioIds.length,
      layers: syncedLayers,
      bridgePid: process.pid,
      mediaServerPid: state.mediaServerPid,
    };
  },

  // Fast single-layer transform update for smooth OBS canvas drag/resize
  'mediasdk.updateLayerTransform': async (params) => {
    const clientId = String(params.id || '');
    const entry = state.visualLayerMap.get(clientId);
    if (!entry || !state.mediaSdkReady) {
      return { updated: false };
    }
    const nextLayer = params.layer || {};
    entry.layer = { ...(entry.layer || {}), ...nextLayer };
    const uniAttr = buildVisualUniAttrForEntry(
      entry,
      entry.layer,
      state.canvasWidth,
      state.canvasHeight,
      state.canvasFps
    );
    await callMediaSdk('ls_visual.SetVisualUniAttr', {
      visualId: entry.visualId,
      visualUniAttr: uniAttr,
    });
    recordAppliedVisualUniAttr(entry, uniAttr);
    return { updated: true, visualId: entry.visualId };
  },

  'mediasdk.refreshBrowserSource': async (params = {}) => {
    const clientId = String(params.clientId || '').trim();
    const rec = state.browserWindows.get(clientId);
    if (!rec || !rec.win || rec.win.isDestroyed()) {
      return { refreshed: false };
    }
    sendEvent('browser.status', { layerId: clientId, state: 'loading' });
    rec.win.webContents.reloadIgnoringCache();
    return { refreshed: true };
  },

  'mediasdk.setImageFile': async (params = {}) => {
    const clientId = String(params.clientId || params.id || '').trim();
    const filePath = String(params.path || '').trim();
    const entry = state.visualLayerMap.get(clientId);
    if (!entry || !entry.visualId || !state.mediaSdkReady || !filePath) {
      return { updated: false };
    }
    if (!fs.existsSync(filePath)) {
      return { updated: false, error: 'file not found' };
    }
    const createdSrc = await callMediaSdk('ls_source.CreateSource', {
      sourceType: 5, // SOURCE_TYPE_IMAGE
      sourceInfo: {
        imageInfo: {
          materialParam: {
            path: filePath,
            size: {
              x: Math.max(16, Math.round(Number(entry.sourceWidth) || state.canvasWidth || 1920)),
              y: Math.max(16, Math.round(Number(entry.sourceHeight) || state.canvasHeight || 1080)),
            },
            loop: false,
          },
        },
      },
    }).catch(() => null);
    if (createdSrc && createdSrc.sourceId) {
      const nextSourceId = String(createdSrc.sourceId);
      await callMediaSdk('ls_layer.UpdateLayerSource', {
        layerId: entry.visualId,
        targetSourceId: nextSourceId,
      });
      if (entry.lastAppliedUniAttr) {
        await callMediaSdk('ls_visual.SetVisualUniAttr', {
          visualId: entry.visualId,
          visualUniAttr: entry.lastAppliedUniAttr,
        }).catch(() => {});
      }
      if (entry.activeSourceId && entry.activeSourceId !== nextSourceId) {
        callMediaSdk('ls_source.DestorySource', { sourceIds: [entry.activeSourceId] }).catch(() => {});
      }
      entry.activeSourceId = nextSourceId;
    } else {
      await callMediaSdk('ls_image.SetFile', {
        visualId: entry.visualId,
        path: filePath,
      });
    }
    if (entry.layer) {
      entry.layer.imagePath = filePath;
      if (entry.kind === 'alert_box') {
        entry.layer.sourceKey = filePath;
        entry.layer.payload = { path: filePath };
      }
      entry.signature = buildSceneLayerSignature(entry.layer);
    }
    return { updated: true, visualId: entry.visualId };
  },

  'mediasdk.applySceneTransition': async (params = {}) => {
    state.activeTransitionConfig = { ...params };
    if (!state.mediaSdkReady || !state.activeCanvasId) {
      return { applied: false };
    }
    const normKind = String(params.kind || '').trim().toLowerCase();
    if (normKind === 'stinger' || normKind === 'cartoon') {
      // Stinger uses the canvas-level ls_fav overlay engine; clear any prior canvas transition filter
      // and pre-warm the stinger visual so the first scene switch starts at 0ms with zero cold-open lag.
      await ensureCanvasTransitionFilter({ kind: 'cut' }, [state.activeCanvasId]).catch(() => {});
      const fp = String(params.filePath || '').trim();
      if (fp && fs.existsSync(fp)) {
        prewarmStingerVisual(
          fp,
          state.canvasWidth || 1920,
          state.canvasHeight || 1080,
          state.canvasFps || 60
        ).catch(() => {});
      }
      return { applied: true, kind: 'stinger' };
    }
    cleanupPrewarmedStinger().catch(() => {});
    try {
      const filterId = await ensureCanvasTransitionFilter(params, [state.activeCanvasId]);
      if (!filterId) {
        return { applied: true, kind: 'cut' };
      }
      return { applied: true, filterId };
    } catch (err) {
      warnScene('applySceneTransition', err);
    }
    return { applied: false };
  },

  'mediasdk.prepareStingerPreview': async (params = {}) => {
    const filePath = String(params.filePath || '').trim();
    if (!filePath || !fs.existsSync(filePath)) {
      return { ok: false, reason: 'file_not_found' };
    }
    const maxW = Math.max(160, Math.min(960, Math.round(Number(params.maxWidth) || 640)));
    const maxH = Math.max(90, Math.min(960, Math.round(Number(params.maxHeight) || 360)));
    const targetFps = Math.max(15, Math.min(60, Math.round(Number(params.fps) || 30)));
    const st = fs.statSync(filePath);
    const nodeCrypto = require('node:crypto');
    const hash = nodeCrypto
      .createHash('sha1')
      .update(`${filePath}|${st.size}|${Math.round(st.mtimeMs)}|${maxW}x${maxH}@${targetFps}`)
      .digest('hex')
      .slice(0, 16);

    const cacheRoot = path.join(userDataDir, 'stinger_cache');
    const outDir = path.join(cacheRoot, hash);
    const metaPath = path.join(outDir, 'meta.json');
    fs.mkdirSync(outDir, { recursive: true });

    if (fs.existsSync(metaPath)) {
      try {
        const cached = JSON.parse(fs.readFileSync(metaPath, 'utf8'));
        if (
          cached &&
          Array.isArray(cached.framePaths) &&
          cached.framePaths.length >= 2 &&
          cached.framePaths.every((p) => fs.existsSync(p))
        ) {
          return {
            ok: true,
            cached: true,
            framePaths: cached.framePaths,
            durationMs: Number(cached.durationMs) || 0,
            fps: Number(cached.fps) || targetFps,
          };
        }
      } catch {
        // Corrupt cache manifest; re-extract below.
      }
    }

    // Evict oldest sibling stinger cache dirs (keep up to 4 others)
    try {
      const dirs = fs
        .readdirSync(cacheRoot, { withFileTypes: true })
        .filter((d) => d.isDirectory() && d.name !== hash)
        .map((d) => ({
          dir: path.join(cacheRoot, d.name),
          mtime: fs.statSync(path.join(cacheRoot, d.name)).mtimeMs,
        }))
        .sort((a, b) => b.mtime - a.mtime);
      for (const old of dirs.slice(4)) {
        fs.rmSync(old.dir, { recursive: true, force: true });
      }
    } catch {
      // Best-effort cache pruning.
    }

    let framePaths = [];
    let durationMs = 0;

    // Strategy 1: local ffmpeg (fast scaled RGBA PNG extraction with exact alpha & duration)
    const cp = require('node:child_process');
    const findFfmpegBin = () => {
      try {
        const probe = cp.spawnSync('ffmpeg', ['-version'], { windowsHide: true, timeout: 2500 });
        if (!probe.error && probe.status === 0) return 'ffmpeg';
      } catch {}
      const candidates = [
        'C:\\ffmpeg\\bin\\ffmpeg.exe',
        path.join(process.env.LOCALAPPDATA || '', 'Microsoft', 'WinGet', 'Links', 'ffmpeg.exe'),
      ];
      for (const c of candidates) {
        if (c && fs.existsSync(c)) return c;
      }
      return null;
    };

    const ffmpegBin = findFfmpegBin();
    if (ffmpegBin) {
      await new Promise((resolve) => {
        const outPattern = path.join(outDir, 'f_%04d.png');
        const vf = `fps=${targetFps},scale='min(${maxW},iw)':'min(${maxH},ih)':force_original_aspect_ratio=decrease:flags=fast_bilinear,format=rgba`;
        const args = [
          '-y',
          '-hide_banner',
          '-i',
          filePath,
          '-vf',
          vf,
          '-frames:v',
          '120',
          '-compression_level',
          '1',
          outPattern,
        ];
        const child = cp.spawn(ffmpegBin, args, { windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'] });
        let stderr = '';
        child.stderr.on('data', (chunk) => {
          if (stderr.length < 16384) stderr += chunk.toString('utf8');
        });
        const killTimer = setTimeout(() => {
          try {
            child.kill();
          } catch {}
        }, 12000);
        child.on('close', () => {
          clearTimeout(killTimer);
          const durMatch = stderr.match(/Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)/);
          if (durMatch) {
            durationMs = Math.round(
              (Number(durMatch[1]) * 3600 + Number(durMatch[2]) * 60 + Number(durMatch[3])) * 1000
            );
          }
          resolve();
        });
        child.on('error', () => {
          clearTimeout(killTimer);
          resolve();
        });
      });

      framePaths = fs
        .readdirSync(outDir)
        .filter((f) => /^f_\d+\.png$/i.test(f))
        .sort()
        .map((f) => path.join(outDir, f));
    }

    // Strategy 2: fallback to MediaSDK built-in ls_image.ExtractVideoFrames (zero external deps)
    if (framePaths.length < 2 && state.mediaSdkReady) {
      const requestedDur = Math.max(300, Math.min(5000, Number(params.durationMs) || 1600));
      const intervalMs = Math.max(25, Math.round(1000 / targetFps));
      const frameCount = Math.max(8, Math.min(90, Math.ceil(requestedDur / intervalMs)));
      const res = await callMediaSdk(
        'ls_image.ExtractVideoFrames',
        {
          videoPath: filePath,
          outputDir: outDir,
          frameCount,
          intervalMs,
          imageFormat: 'png',
          filenamePrefix: 'sdk_',
        },
        12000
      ).catch(() => null);
      if (res && res.success && Array.isArray(res.frames) && res.frames.length >= 2) {
        framePaths = res.frames
          .map((fr) => fr && fr.imagePath)
          .filter((p) => typeof p === 'string' && fs.existsSync(p));
        const lastPts = Number(res.frames[res.frames.length - 1]?.ptsMs) || 0;
        if (lastPts > 0 && durationMs === 0) {
          durationMs = lastPts + intervalMs;
        }
      }
    }

    if (framePaths.length < 2) {
      return { ok: false, reason: 'extract_failed' };
    }
    if (durationMs <= 0) {
      durationMs = Math.round((framePaths.length / targetFps) * 1000);
    }

    const meta = { filePath, framePaths, durationMs, fps: targetFps };
    try {
      fs.writeFileSync(metaPath, JSON.stringify(meta));
    } catch {
      // Best-effort cache manifest write.
    }
    return { ok: true, cached: false, framePaths, durationMs, fps: targetFps };
  },

  // Capture real composited canvas frame for OBS Display Stage preview
  'mediasdk.capturePreviewFrame': async (params = {}) => {
    if (!state.mediaSdkReady || !state.activeCanvasId) {
      return { ok: false, reason: 'no_canvas' };
    }
    state.previewEnabled = true;

    const previewPath = path.join(userDataDir, 'obs_preview_frame.jpg');
    const maxW = Math.max(64, Number(params.maxWidth) || 1920);
    const maxH = Math.max(64, Number(params.maxHeight) || 1080);
    const jpegQuality = Math.max(1, Math.min(100, Math.round(Number(params.jpegQuality) || 80)));

    const canvasW = Math.max(1, Number(state.canvasWidth) || 1920);
    const canvasH = Math.max(1, Number(state.canvasHeight) || 1080);
    const fitScale = Math.min(1, maxW / canvasW, maxH / canvasH);
    const outW = Math.max(16, Math.round(canvasW * fitScale));
    const outH = Math.max(16, Math.round(canvasH * fitScale));

    const snap = await takeMediaSdkSnapshot({
      targetType: 2, // TARGET_CANVAS
      targetId: String(state.activeCanvasId),
      outputFilePath: previewPath,
      format: 1, // IMAGE_FORMAT_JPEG
      outputWidth: outW,
      outputHeight: outH,
      jpegQuality,
      timeoutMs: 1800,
    });

    if (snap && snap.ok) {
      return {
        ok: true,
        path: snap.path,
        width: snap.width || outW,
        height: snap.height || outH,
        method: snap.method,
      };
    }

    return { ok: false, reason: (snap && snap.reason) || 'snapshot_unavailable' };
  },

  // Verify that MediaSDK_Server.exe compositor renders real non-black pixels on the active canvas
  'mediasdk.verifyCanvasPixels': async (params = {}) => {
    if (!state.mediaSdkReady || !state.activeCanvasId) {
      return {
        ok: false,
        width: 0,
        height: 0,
        nonBlackRatio: 0,
        meanLuma: 0,
        method: 'no_canvas',
      };
    }

    const settleMs = Math.max(400, Math.min(2000, Number(params.settleMs) || 550));
    await waitForActiveVisualTextures(settleMs, settleMs + 450);

    const snapPath = path.join(userDataDir, 'canvas_verify_snapshot.png');
    const outW = Math.max(16, Number(state.canvasWidth) || 1920);
    const outH = Math.max(16, Number(state.canvasHeight) || 1080);

    let lastResult = {
      ok: false,
      width: 0,
      height: 0,
      nonBlackRatio: 0,
      meanLuma: 0,
      method: 'snapshot_unavailable',
    };

    for (let attempt = 0; attempt < 2; attempt++) {
      const snap = await takeMediaSdkSnapshot({
        targetType: 2, // TARGET_CANVAS
        targetId: String(state.activeCanvasId),
        outputFilePath: snapPath,
        format: 2, // IMAGE_FORMAT_PNG
        outputWidth: outW,
        outputHeight: outH,
        jpegQuality: 95,
        timeoutMs: 2800,
      });

      if (snap && snap.ok && fs.existsSync(snap.path)) {
        const img = electron.nativeImage.createFromPath(snap.path);
        const size = img.getSize();
        const bmp = img.toBitmap();
        const stats = analyzeBitmapPixels(bmp, size.width, size.height);
        lastResult = {
          ok: stats.ok,
          width: stats.width,
          height: stats.height,
          nonBlackRatio: stats.nonBlackRatio,
          meanLuma: stats.meanLuma,
          method: snap.method,
        };
        if (lastResult.ok) {
          return lastResult;
        }
      }

      if (attempt === 0) {
        await fallbackStuckGameVisualsToWindowWgc();
        await new Promise((r) => setTimeout(r, 500));
      }
    }

    return lastResult;
  },

  'mediasdk.setPreviewEnabled': async (params) => {
    state.previewEnabled = Boolean(params.enabled);
    if (state.mediaSdkReady) {
      await ensureHeadlessSharedTextureSurface(state.canvasWidth, state.canvasHeight).catch((err) =>
        warnScene('setPreviewEnabled', err)
      );
    }
    return { previewEnabled: state.previewEnabled };
  },

  // Backward-compatible single-source configureScene
  'mediasdk.configureScene': async (params) => {
    const width = Number(params.width) || 1920;
    const height = Number(params.height) || 1080;
    const fps = Number(params.fps) || 60;
    const layers = [];
    if (params.sourcePayload) {
      layers.push({
        id: 'legacy_layer_1',
        kind: params.sourceKind || 'monitor',
        payload: params.sourcePayload,
        x: 0,
        y: 0,
        width,
        height,
        sourceWidth: width,
        sourceHeight: height,
        visible: true,
      });
    }
    const audioChannels = [];
    if (params.micDevice) {
      audioChannels.push({
        id: 'legacy_mic',
        kind: 'mic',
        device: params.micDevice,
        volume: 1.0,
        muted: false,
      });
    }
    if (params.speakerDevice) {
      audioChannels.push({
        id: 'legacy_spk',
        kind: 'speaker',
        device: params.speakerDevice,
        volume: 1.0,
        muted: false,
      });
    }
    return ctx.getRpcHandlers()['mediasdk.syncObsScene']({
      width,
      height,
      fps,
      previewEnabled: Boolean(params.previewEnabled),
      layers,
      audioChannels,
    });
  },

  };
};
