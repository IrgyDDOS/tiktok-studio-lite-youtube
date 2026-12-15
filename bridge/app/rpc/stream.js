'use strict';

const capture = require('../runtime/capture_guard.js');

module.exports = function createStreamRpcHandlers(ctx) {
  const {
    TIKTOK_STUDIO_AID,
    app,
    buildCreateRoomTopicParams,
    buildRecordStreamConfig,
    callMediaSdk,
    checkAllDynamicVisualsForSizeChanges,
    elevateMediaProcessPriorities,
    ensureCanvasReady,
    ensureHeadlessSharedTextureSurface,
    enumerateMediaEncoders,
    fs,
    gracefulShutdown,
    https,
    initMediaSdk,
    liveIm,
    normalizeEnumeratedAudioEncoders,
    normalizeStartStreamConfig,
    os,
    parseGameTagsResponse,
    path,
    pushLiveStudioSei,
    resolveAudioEncoder,
    resolveVideoEncoder,
    state,
    streamEventListeners,
    syncSessionCookiesAcrossDomains,
    ttFetchJson,
    waitForActiveVisualTextures,
  } = ctx;

  return {
  'bridge.ping': async () => ({
    pong: true,
    version: app.getVersion(),
    aid: TIKTOK_STUDIO_AID,
    ttnetReady: state.ttnetReady,
    metaSecReady: state.metaSecReady,
    mediaSdkReady: state.mediaSdkReady,
    previewEnabled: state.previewEnabled,
    pid: process.pid,
    mediaServerPid: state.mediaServerPid,
  }),

  'webcast.httpDnsSelect': async (params) => {
    const endpoint =
      params.endpointUrl || 'https://live-studio-httpdns.tiktokv.com/v1/select_node';
    return ttFetchJson(endpoint, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: String(params.requestJson || '{}'),
    });
  },

  'webcast.getLiveInfo': async () => {
    return ttFetchJson(`${state.webcastBaseUrl}/webcast/anchor/live_info/get/`);
  },

  'webcast.getCreateInfo': async () => {
    return ttFetchJson(`${state.webcastBaseUrl}/webcast/room/create_info/`);
  },

  // Exact port of module 763030 nv() in static/js/async/30186.09d686bd.js (/webcast/room/hashtag/list/)
  'webcast.getGameTags': async () => {
    await syncSessionCookiesAcrossDomains().catch(() => {});
    const hostCandidates = Array.from(
      new Set([state.webcastBaseUrl, 'https://webcast.tiktokv.com', state.regionalWebcastBaseUrl])
    ).filter(Boolean);

    let lastErr = null;
    for (const host of hostCandidates) {
      try {
        const resp = await ttFetchJson(`${host}/webcast/room/hashtag/list/`);
        if (resp && resp.status_code === 0 && resp.data) {
          state.webcastBaseUrl = host;
          return parseGameTagsResponse(resp);
        }
        if (resp && resp.status_code !== 0) {
          lastErr = new Error(
            (resp.data && (resp.data.prompts || resp.data.message)) ||
              `get hashtag list failed (status_code=${resp.status_code})`
          );
        }
      } catch (err) {
        lastErr = err;
      }
    }
    if (lastErr) {
      throw lastErr;
    }
    return { tags: [] };
  },

  // Exact port of getCreateRoomParams (H in 30186.09d686bd.js) + sr() (/webcast/room/create/ in 8504.a255e9e0.js)
  'webcast.createRoom': async (params) => {
    await syncSessionCookiesAcrossDomains().catch(() => {});

    const hostCandidates = Array.from(
      new Set(['https://webcast.tiktokv.com', state.webcastBaseUrl, state.regionalWebcastBaseUrl])
    );

    let createInfo = null;
    let activeHost = state.webcastBaseUrl || 'https://webcast.tiktokv.com';
    for (const host of hostCandidates) {
      try {
        const ci = await ttFetchJson(`${host}/webcast/room/create_info/`);
        if (ci && ci.status_code === 0 && ci.data) {
          createInfo = ci.data;
          activeHost = host;
          state.webcastBaseUrl = host;
          break;
        }
      } catch {}
    }

    const title = String(
      params.title || (createInfo && createInfo.title) || 'Live Streaming'
    ).trim();
    const coverUri = String(
      params.coverUri ||
        (createInfo && createInfo.cover && createInfo.cover.uri) ||
        ''
    );

    const { hashtagId, gameTagId } = buildCreateRoomTopicParams(params, createInfo);

    const form = new URLSearchParams();
    form.set('title', title || 'Live Streaming');
    form.set('live_studio', '1');
    form.set('gen_replay', 'true');
    form.set('chat_auth', '1');
    form.set('gift_auth', '1');
    form.set('age_restricted', '0');
    form.set('cover_uri', coverUri);
    form.set('close_room_when_close_stream', 'false');
    form.set('hashtag_id', hashtagId);
    form.set('game_tag_id', gameTagId);
    form.set('screenshot_cover_status', '1');
    form.set('multi_stream_scene', '0');
    form.set('chat_l2', '2');
    form.set('star_comment_switch', 'true');
    form.set('multi_stream_source', '1');
    form.set('open_commercial_content_toggle', 'false');
    form.set('commercial_content_promote_myself', 'false');
    form.set('commercial_content_promote_third_party', 'false');
    form.set('rtc_net_enabled', 'false');
    form.set('visible_scope_type', '0');

    const bodyStr = form.toString();
    let lastResp = null;
    for (const host of Array.from(new Set([activeHost, ...hostCandidates]))) {
      try {
        const resp = await ttFetchJson(`${host}/webcast/room/create/`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/x-www-form-urlencoded; charset=UTF-8' },
          body: bodyStr,
        });
        lastResp = resp;
        if (resp && typeof resp.status_code === 'number') {
          state.webcastBaseUrl = host;
          return resp;
        }
      } catch (err) {
        lastResp = { status_code: -1, data: { message: String(err) } };
      }
    }
    return lastResp || { status_code: -1, data: { message: 'No response from Webcast server' } };
  },

  'webcast.pingAnchor': async (params) => {
    const form = new URLSearchParams();
    form.set('room_id', String(params.roomId || ''));
    form.set('status', String(params.status || 2));
    form.set('stream_id', String(params.streamId || ''));
    return ttFetchJson(`${state.webcastBaseUrl}/webcast/room/ping/anchor/`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded; charset=UTF-8' },
      body: form.toString(),
    });
  },

  'webcast.finishRoom': async (params) => {
    liveIm.stop();
    const form = new URLSearchParams();
    form.set('room_id', String(params.roomId || ''));
    form.set('status', '4');
    return ttFetchJson(`${state.webcastBaseUrl}/webcast/room/ping/anchor/`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded; charset=UTF-8' },
      body: form.toString(),
    });
  },

  'mediasdk.init': async (params) => initMediaSdk(params),

  // Real local file recording via MediaSDK STREAM_RECORD_FFMPEG (2) + START_RECORD (1)
  'mediasdk.startRecording': async (params = {}) => {
    await initMediaSdk();
    if (!state.activeCanvasId) {
      throw new Error('Add at least one visible source before recording');
    }
    if (state.activeRecordStreamId) {
      await callMediaSdk('ls_rtmp.StopStream', {
        streamIds: [String(state.activeRecordStreamId)],
        reason: 2, // STOP_NORMAL
      }).catch(() => {});
      state.activeRecordStreamId = null;
      state.isRecording = false;
    }

    const outDir = String(
      params.outputDir || path.join(os.homedir(), 'Videos', 'TikTok Studio Lite')
    ).trim();
    const rawExt = String(params.format || 'mp4').trim().toLowerCase();
    const ext = ['mp4', 'mkv', 'flv'].includes(rawExt) ? rawExt : 'mp4';
    fs.mkdirSync(outDir, { recursive: true });

    const now = new Date();
    const pad = (n) => String(n).padStart(2, '0');
    const stamp = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}_${pad(
      now.getHours()
    )}-${pad(now.getMinutes())}-${pad(now.getSeconds())}`;
    const outputPath = String(params.outputPath || path.join(outDir, `recording_${stamp}.${ext}`));
    fs.mkdirSync(path.dirname(outputPath), { recursive: true });

    const [vEncResp, aEncResp] = await Promise.all([
      callMediaSdk('ls_layout.EnumVideoENC', {}).catch(() => ({ videoENCs: [] })),
      callMediaSdk('ls_layout.EnumAudioENC', {}).catch(() => ({ codecNames: [] })),
    ]);
    const availVideo = (vEncResp && Array.isArray(vEncResp.videoENCs) && vEncResp.videoENCs) || [];
    const availAudio = normalizeEnumeratedAudioEncoders(
      (aEncResp && Array.isArray(aEncResp.codecNames) && aEncResp.codecNames) || []
    );

    const built = buildRecordStreamConfig({
      streamId: `rec_${Date.now()}`,
      outputPath,
      width: Number(params.width) || state.canvasWidth || 1920,
      height: Number(params.height) || state.canvasHeight || 1080,
      bitrateKbps: Number(params.bitrateKbps) || 8000,
      audioBitrateKbps: Number(params.audioBitrateKbps) || 160,
      preferredVideoCodec: params.videoCodec || '',
      preferredAudioCodec: params.audioCodec || 'FDK_AAC',
      availableVideoEncoders: availVideo,
      availableAudioEncoders: availAudio,
    });

    await waitForActiveVisualTextures(300, 700).catch(() => {});
    await checkAllDynamicVisualsForSizeChanges({ forceRefresh: true }).catch(() => {});
    await callMediaSdk('ls_rtmp.StartStream', {
      streams: [built.streamConfig],
      reason: 1, // START_RECORD
    });

    state.activeRecordStreamId = built.streamConfig.streamId;
    state.activeRecordOutputPath = outputPath;
    state.isRecording = true;
    state.recordStartedAtMs = Date.now();

    return {
      started: true,
      streamId: built.streamConfig.streamId,
      outputPath,
      videoEncoder: built.resolvedVideo.codecName,
      audioEncoder: built.resolvedAudio.codecName,
    };
  },

  'mediasdk.stopRecording': async () => {
    const sid = String(state.activeRecordStreamId || '');
    const outputPath = state.activeRecordOutputPath || '';
    state.activeRecordStreamId = null;
    state.isRecording = false;
    state.recordStartedAtMs = 0;
    if (state.mediaSdkReady && sid) {
      await callMediaSdk('ls_rtmp.StopStream', {
        streamIds: [sid],
        reason: 2, // STOP_NORMAL
      }).catch(() => {});
    }
    return { stopped: true, outputPath };
  },

  'mediasdk.selfCheckEncoders': async (params = {}) => {
    await initMediaSdk({
      width: Number(params.width) || state.canvasWidth || 1920,
      height: Number(params.height) || state.canvasHeight || 1080,
      fps: Number(params.fps) || state.canvasFps || 60,
    });
    const { audioEncoders, videoEncoders } = await enumerateMediaEncoders();
    if (audioEncoders.length === 0 || videoEncoders.length === 0) {
      throw new Error(
        `MediaSDK encoder plugins missing (audioEncoders=${audioEncoders.length}, videoEncoders=${videoEncoders.length})`
      );
    }
    const resolvedAudioCodec = resolveAudioEncoder(
      audioEncoders,
      params.audioCodecName,
      params.audioBitrateKbps || 160
    );
    const resolvedVideoCodec = resolveVideoEncoder(
      videoEncoders,
      params.videoCodecName,
      params.bitrateKbps || 6000
    );
    return {
      audioEncoders,
      videoEncoders,
      resolvedAudioCodec,
      resolvedVideoCodec,
    };
  },

  'mediasdk.startBwProbe': async (params) => {
    await initMediaSdk();
    const rawStream =
      typeof params.streamConfigJson === 'string'
        ? JSON.parse(params.streamConfigJson)
        : params.stream;
    const streamObj = JSON.parse(JSON.stringify(rawStream || {}));
    if (!Number(streamObj.audioTrack)) {
      streamObj.audioTrack = 1;
    }
    if (streamObj.fallbackStreamInfo == null) delete streamObj.fallbackStreamInfo;
    if (streamObj.audioCodec == null) delete streamObj.audioCodec;
    if (streamObj.strategy == null) delete streamObj.strategy;
    return callMediaSdk('ls_rtmp.StartBwProbeStream', { stream: streamObj });
  },

  'mediasdk.stopBwProbe': async (params) => {
    if (!state.mediaSdkReady) return { stopped: true };
    return callMediaSdk('ls_rtmp.StopBwProbeStream', { streamId: String(params.streamId || '') });
  },

  'mediasdk.startStream': async (params = {}) => {
    const width = Number(params.width) || state.canvasWidth || 1920;
    const height = Number(params.height) || state.canvasHeight || 1080;
    const fps = Number(params.fps) || state.canvasFps || 60;
    const isPortrait =
      typeof params.isPortrait === 'boolean' ? params.isPortrait : height > width;
    const layoutMode = isPortrait ? 1 : 0;

    await initMediaSdk({ width, height, fps });
    elevateMediaProcessPriorities();
    await ensureCanvasReady(width, height, fps, layoutMode);
    await ensureHeadlessSharedTextureSurface(width, height);

    // av_startup_filter.cc in mediasdk.dll waits for at least 1 audio packet on track_id 1 before
    // flushing WriteVideoFirstPacket. If the scene mixer has 0 audio channels, attach a muted
    // fallback WASAPI source on track 1 so video-only streams never stall at startup.
    if (state.audioChannelMap.size === 0) {
      try {
        let fallbackDev = null;
        let inputType = 2; // render loopback
        const defOut = await callMediaSdk('ls_audio.GetDefaultOutput', {}).catch(() => null);
        if (defOut && defOut.audioDevice && defOut.audioDevice.id) {
          fallbackDev = defOut.audioDevice;
          inputType = 2;
        } else {
          const defIn = await callMediaSdk('ls_audio.GetDefaultInput', {}).catch(() => null);
          if (defIn && defIn.audioDevice && defIn.audioDevice.id) {
            fallbackDev = defIn.audioDevice;
            inputType = 1;
          }
        }
        if (fallbackDev && fallbackDev.id) {
          const silentSetting = { volume: 0, mute: true, syncOffset: 0, downMixMono: false };
          const createdSilent = await callMediaSdk('ls_audio.CreateWASAudio', {
            audioUniAttr: {
              type: 1, // AUDIO_WAS
              audioTrack: 1, // AUDIO_TRACK_0
              device: fallbackDev,
              settingParam: silentSetting,
              captureParam: {},
            },
            audioInputType: inputType,
            isLyrax: false,
          }).catch(() => null);
          if (createdSilent && createdSilent.audioId) {
            state.audioChannelMap.set('__auto_silent_track1__', {
              audioId: createdSilent.audioId,
              kind: inputType === 2 ? 'speaker' : 'mic',
              deviceId: String(fallbackDev.id),
              isLyrax: false,
            });
            state.activeAudioIds = Array.from(state.audioChannelMap.values()).map((v) => v.audioId);
            await callMediaSdk('ls_audio.StartAudioCapture', {
              audioId: createdSilent.audioId,
            }).catch(() => {});
          }
        }
      } catch {}
    }

    // ensureCanvasReady already configured the mix. Reapplying it here resets live textures.
    const { audioEncoders, videoEncoders } = await enumerateMediaEncoders();
    if (audioEncoders.length === 0 || videoEncoders.length === 0) {
      throw new Error(
        `MediaSDK encoder plugins unavailable (audio=${audioEncoders.length}, video=${videoEncoders.length})`
      );
    }

    const rawCfg =
      typeof params.streamConfigJson === 'string'
        ? JSON.parse(params.streamConfigJson)
        : params.streamConfig || {};

    const requestedVideoName =
      params.videoCodecName || (rawCfg.videoCodec && rawCfg.videoCodec.codecName) || '';
    const requestedAudioName =
      params.audioCodecName || (rawCfg.audioCodec && rawCfg.audioCodec.codecName) || '';
    const requestedVideoBitrate =
      Number(params.bitrateKbps) || Number(rawCfg.videoCodec && rawCfg.videoCodec.bitrate) || 6000;
    const requestedAudioBitrate =
      Number(params.audioBitrateKbps) ||
      Number(rawCfg.audioCodec && rawCfg.audioCodec.bitrate) ||
      160;

    const resolvedAudio = resolveAudioEncoder(
      audioEncoders,
      requestedAudioName,
      requestedAudioBitrate
    );
    const resolvedVideo = resolveVideoEncoder(
      videoEncoders,
      requestedVideoName,
      requestedVideoBitrate
    );

    const streamCfg = normalizeStartStreamConfig(
      {
        ...params,
        width,
        height,
        fps,
        isPortrait,
        streamConfig: rawCfg,
      },
      resolvedVideo,
      resolvedAudio
    );

    const streamId = String(streamCfg.streamId || '').trim();
    if (!streamId || !streamCfg.streamInfo || !streamCfg.streamInfo.url) {
      throw new Error('StartStream requires a valid streamId and ingest streamInfo.url');
    }

    if (state.activeStreamId) {
      await callMediaSdk('ls_rtmp.StopStream', {
        streamIds: [String(state.activeStreamId)],
        reason: 2, // STOP_NORMAL
      }).catch(() => {});
    }

    const roomId = String(
      params.roomId || (streamCfg.streamInfo && streamCfg.streamInfo.cipher) || ''
    ).trim();
    if (roomId) {
      await callMediaSdk('ls_rtmp.SetStreamRoomID', { roomId }).catch(() => {});
    }

    state.activeStreamId = streamId;
    state.isStreaming = false;
    state.lastStreamError = null;
    state.lastStreamEvent = null;
    state.seiSentForStreamId = null;
    state.activeVideoEncoder = resolvedVideo.codecName;
    state.activeAudioEncoder = resolvedAudio.codecName;

    await waitForActiveVisualTextures(250, 650).catch(() => {});
    await checkAllDynamicVisualsForSizeChanges({ forceRefresh: true }).catch(() => {});
    const waitTimeoutMs = Math.max(3000, Number(params.confirmTimeoutMs) || 12000);

    let cleanupWait = () => {};
    let startPollLoop = () => {};
    const confirmationPromise = new Promise((resolve, reject) => {
      let settled = false;
      let notStreamingPolls = 0;
      let pollTimer = null;

      const finishOk = (reason) => {
        if (settled) return;
        settled = true;
        cleanupWait();
        resolve(reason);
      };

      const finishErr = (err) => {
        if (settled) return;
        settled = true;
        cleanupWait();
        reject(err instanceof Error ? err : new Error(String(err)));
      };

      const timeoutTimer = setTimeout(() => {
        finishErr(
          new Error(
            state.lastStreamError ||
              'No outgoing video confirmed. Check the capture source and encoder, then try again.'
          )
        );
      }, waitTimeoutMs);

      const onStreamEvt = (evt, classified) => {
        if (evt && evt.streamId && String(evt.streamId) !== streamId) return;
        // A successful handshake does not mean the encoder has sent a video frame.
        if (classified.status === 'error') {
          finishErr(new Error(classified.errorMessage || 'MediaSDK stream start failed'));
        }
      };

      streamEventListeners.add(onStreamEvt);

      startPollLoop = () => {
        if (settled) return;
        let pollInFlight = false;
        pollTimer = setInterval(async () => {
          if (settled || pollInFlight) return;
          pollInFlight = true;
          try {
            const inProc = await callMediaSdk(
              'ls_rtmp.IsStreamInProcess',
              { streamId },
              2000
            ).catch(() => null);
            if (settled) return;

            if (state.lastStreamError) {
              finishErr(new Error(state.lastStreamError));
              return;
            }

            if (inProc && inProc.isStreaming === false) {
              notStreamingPolls += 1;
              if (notStreamingPolls >= 2) {
                finishErr(
                  new Error(
                    state.lastStreamError ||
                      `MediaSDK stream ${streamId} exited before connection completed`
                  )
                );
              }
              return;
            }

            if (inProc?.isStreaming === true || (!inProc && state.isStreaming)) {
              notStreamingPolls = 0;

              const stat = await callMediaSdk(
                'ls_rtmp.GetActiveStatistic',
                { streamId },
                2000
              ).catch(() => null);
              if (settled) return;

              if (capture.hasSentVideo(stat)) {
                state.isStreaming = true;
                finishOk('GetActiveStatistic');
              }
            }
          } finally {
            pollInFlight = false;
          }
        }, 250);
      };

      cleanupWait = () => {
        clearTimeout(timeoutTimer);
        if (pollTimer) {
          clearInterval(pollTimer);
          pollTimer = null;
        }
        streamEventListeners.delete(onStreamEvt);
      };
    });

    try {
      await callMediaSdk('ls_rtmp.StartStream', {
        streams: [streamCfg],
        reason: 0, // START_STREAM
      });
      startPollLoop();
      await confirmationPromise;

      state.isStreaming = true;
      if (state.seiSentForStreamId !== streamId) {
        state.seiSentForStreamId = streamId;
        await pushLiveStudioSei(width, height);
      }

      return {
        started: true,
        streamId,
        videoEncoder: resolvedVideo.codecName,
        audioEncoder: resolvedAudio.codecName,
        bridgePid: process.pid,
        mediaServerPid: state.mediaServerPid,
      };
    } catch (err) {
      cleanupWait();
      const errMsg = err instanceof Error ? err.message : String(err);
      state.isStreaming = false;
      state.lastStreamError = errMsg;
      state.activeStreamId = null;
      await callMediaSdk('ls_rtmp.StopStream', {
        streamIds: [streamId],
        reason: 2, // STOP_NORMAL
      }).catch(() => {});
      if (roomId) {
        await callMediaSdk('ls_rtmp.SetStreamRoomID', { roomId: '' }).catch(() => {});
      }
      throw err instanceof Error ? err : new Error(errMsg);
    }
  },

  'mediasdk.stopStream': async (params = {}) => {
    const sid = String(params.streamId || state.activeStreamId || '');
    state.isStreaming = false;
    state.activeStreamId = null;
    state.seiSentForStreamId = null;
    if (!state.mediaSdkReady || !sid) return { stopped: true };
    const res = await callMediaSdk('ls_rtmp.StopStream', {
      streamIds: [sid],
      reason: 2, // STOP_NORMAL
    });
    await callMediaSdk('ls_rtmp.SetStreamRoomID', { roomId: '' }).catch(() => {});
    return { stopped: true, sdkResult: res };
  },

  'mediasdk.setAbrConfig': async (params) => {
    return callMediaSdk('ls_rtmp.ABRConfig', {
      streamId: String(params.streamId || state.activeStreamId || ''),
      offset: Number(params.offset) || 0,
    });
  },

  'mediasdk.reconfigVideo': async (params) => {
    return callMediaSdk('ls_videoqualitymanager.ReconfigVideoOutput', {
      streamId: String(params.streamId || state.activeStreamId || ''),
      width: Number(params.width) || 1280,
      height: Number(params.height) || 720,
      fps: Number(params.fps) || 30,
      reason: String(params.reason || 'perf'),
      abrStrategy: String(params.abrStrategy || '{}'),
    });
  },

  'mediasdk.getStats': async (params = {}) => {
    if (!state.mediaSdkReady) {
      return {
        ready: false,
        isStreaming: false,
        lastStreamError: state.lastStreamError || null,
        perf: {},
        rtmp: {},
      };
    }
    const sid = String(params.streamId || state.activeStreamId || '');
    const [perf, rtmp, inProc] = await Promise.all([
      callMediaSdk('ls_config.GetPerformance', {}).catch(() => ({})),
      sid ? callMediaSdk('ls_rtmp.GetActiveStatistic', { streamId: sid }).catch(() => ({})) : {},
      sid ? callMediaSdk('ls_rtmp.IsStreamInProcess', { streamId: sid }).catch(() => null) : null,
    ]);
    let isStreaming = false;
    if (sid) {
      if (inProc && typeof inProc.isStreaming === 'boolean') {
        isStreaming = inProc.isStreaming;
        state.isStreaming = isStreaming;
      } else {
        isStreaming = Boolean(state.isStreaming);
      }
    }
    if (isStreaming) ctx.captureGuard.monitor();
    return {
      ready: true,
      isStreaming,
      lastStreamError: state.lastStreamError || null,
      videoEncoder: state.activeVideoEncoder || null,
      audioEncoder: state.activeAudioEncoder || null,
      perf,
      rtmp,
    };
  },

  'bridge.shutdown': async () => {
    await gracefulShutdown();
    return { shuttingDown: true };
  },
  };
};
