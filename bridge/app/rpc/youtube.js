'use strict';

const capture = require('../runtime/capture_guard.js');

module.exports = function createYoutubeRpcHandlers(ctx) {
  const {
    buildYoutubeStreamConfig,
    callMediaSdk,
    checkAllDynamicVisualsForSizeChanges,
    elevateMediaProcessPriorities,
    ensureCanvasReady,
    ensureHeadlessSharedTextureSurface,
    enumerateMediaEncoders,
    initMediaSdk,
    redactYoutubeStreamKey,
    resolveAudioEncoder,
    resolveVideoEncoder,
    state,
    streamEventListeners,
    waitForActiveVisualTextures,
    youtubeAuth,
  } = ctx;

  return {
    'youtube.getAuthStatus': async () => youtubeAuth.buildYoutubeAuthStatus(),

    'youtube.saveOAuthClient': async (params = {}) => youtubeAuth.saveOAuthClient(params),

    'youtube.startGoogleLogin': async (params = {}) => youtubeAuth.startGoogleLogin(params),

    'youtube.logout': async () => youtubeAuth.logoutYoutube(),

    'youtube.listBroadcasts': async () => youtubeAuth.listUpcomingBroadcasts(),

    'youtube.startStream': async (params = {}) => {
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

      if (!state.activeCanvasId) {
        throw new Error('Add at least one visible source before starting YouTube stream');
      }

      // Ensure at least one audio source exists on track 1 so MediaSDK av_startup_filter flushes video
      if (state.audioChannelMap.size === 0) {
        try {
          let fallbackDev = null;
          let inputType = 2;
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
                type: 1,
                audioTrack: 1,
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

      let rtmpUrl = String(params.rtmpUrl || '').trim();
      let streamKey = String(params.streamKey || '').trim();
      let broadcastId = '';
      let watchUrl = '';

      if (params.useGoogleAccount) {
        const prepared = await youtubeAuth.prepareYoutubeBroadcast({
          title: params.title,
          description: params.description,
          privacy: params.privacy,
          latency: params.latency,
          categoryId: params.categoryId,
          madeForKids: params.madeForKids,
          enableDvr: params.enableDvr,
          enableAutoStart: params.enableAutoStart,
          enableAutoStop: params.enableAutoStop,
          thumbnailPath: params.thumbnailPath,
          existingBroadcastId: params.existingBroadcastId,
        });
        rtmpUrl = prepared.rtmpUrl;
        streamKey = prepared.streamKey;
        broadcastId = prepared.broadcastId;
        watchUrl = prepared.watchUrl;
      }

      const { audioEncoders, videoEncoders } = await enumerateMediaEncoders();
      if (audioEncoders.length === 0 || videoEncoders.length === 0) {
        throw new Error(
          `MediaSDK encoder plugins unavailable (audio=${audioEncoders.length}, video=${videoEncoders.length})`
        );
      }

      const resolvedAudio = resolveAudioEncoder(
        audioEncoders,
        params.audioCodecName || 'FDK_AAC',
        Number(params.audioBitrateKbps) || 160
      );
      const resolvedVideo = resolveVideoEncoder(
        videoEncoders,
        params.videoCodecName || '',
        Number(params.bitrateKbps) || 6000
      );

      const streamId = `yt_${Date.now()}`;
      const built = buildYoutubeStreamConfig({
        streamId,
        rtmpUrl,
        streamKey,
        width,
        height,
        bitrateKbps: Number(params.bitrateKbps) || 6000,
        audioBitrateKbps: Number(params.audioBitrateKbps) || 160,
        isPortrait,
        codecId: 'VIDEO_CODEC_ID_0',
        resolvedVideo,
        resolvedAudio,
      });

      if (state.youtubeStreamId) {
        await callMediaSdk('ls_rtmp.StopStream', {
          streamIds: [String(state.youtubeStreamId)],
          reason: 2, // STOP_NORMAL
        }).catch(() => {});
        state.youtubeStreamId = null;
        state.youtubeStreaming = false;
      }

      state.youtubeStreamId = streamId;
      state.youtubeStreaming = false;
      state.youtubeBroadcastId = broadcastId;
      state.youtubeWatchUrl = watchUrl;
      state.lastYoutubeStreamError = null;

      await waitForActiveVisualTextures(250, 650).catch(() => {});
      await checkAllDynamicVisualsForSizeChanges({ forceRefresh: true }).catch(() => {});

      const waitTimeoutMs = Math.max(4000, Number(params.confirmTimeoutMs) || 15000);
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
          const msg = redactYoutubeStreamKey(
            err instanceof Error ? err.message : String(err),
            streamKey
          );
          reject(new Error(msg));
        };

        const timeoutTimer = setTimeout(() => {
          finishErr(
            new Error(
              state.lastYoutubeStreamError ||
                'YouTube stream did not confirm outgoing video. Check Stream Key / internet connection.'
            )
          );
        }, waitTimeoutMs);

        const onStreamEvt = (evt, classified) => {
          if (!evt || String(evt.streamId || '') !== streamId) return;
          if (classified.status === 'error') {
            finishErr(new Error(classified.errorMessage || 'YouTube stream failed'));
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

              if (state.lastYoutubeStreamError) {
                finishErr(new Error(state.lastYoutubeStreamError));
                return;
              }

              if (inProc && inProc.isStreaming === false) {
                notStreamingPolls += 1;
                if (notStreamingPolls >= 2) {
                  finishErr(
                    new Error(
                      state.lastYoutubeStreamError ||
                        'YouTube RTMP stream disconnected before handshake completed'
                    )
                  );
                }
                return;
              }

              if (inProc?.isStreaming === true || (!inProc && state.youtubeStreaming)) {
                notStreamingPolls = 0;
                const stat = await callMediaSdk(
                  'ls_rtmp.GetActiveStatistic',
                  { streamId },
                  2000
                ).catch(() => null);
                if (settled) return;

                if (capture.hasSentVideo(stat)) {
                  state.youtubeStreaming = true;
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
          streams: [built.streamConfig],
          reason: 0, // START_STREAM
        });
        startPollLoop();
        await confirmationPromise;

        state.youtubeStreaming = true;
        return {
          started: true,
          streamId,
          broadcastId,
          watchUrl,
          videoEncoder: resolvedVideo.codecName,
          audioEncoder: resolvedAudio.codecName,
        };
      } catch (err) {
        cleanupWait();
        const errMsg = redactYoutubeStreamKey(
          err instanceof Error ? err.message : String(err),
          streamKey
        );
        state.youtubeStreaming = false;
        state.lastYoutubeStreamError = errMsg;
        state.youtubeStreamId = null;
        await callMediaSdk('ls_rtmp.StopStream', {
          streamIds: [streamId],
          reason: 2, // STOP_NORMAL
        }).catch(() => {});
        if (broadcastId) {
          await youtubeAuth.finishYoutubeBroadcast(broadcastId).catch(() => {});
          state.youtubeBroadcastId = '';
          state.youtubeWatchUrl = '';
        }
        throw new Error(errMsg);
      }
    },

    'youtube.stopStream': async (params = {}) => {
      const sid = String(params.streamId || state.youtubeStreamId || '');
      const bid = String(params.broadcastId || state.youtubeBroadcastId || '');
      state.youtubeStreaming = false;
      state.youtubeStreamId = null;
      state.youtubeBroadcastId = '';
      state.youtubeWatchUrl = '';

      if (state.mediaSdkReady && sid) {
        await callMediaSdk('ls_rtmp.StopStream', {
          streamIds: [sid],
          reason: 2, // STOP_NORMAL
        }).catch(() => {});
      }
      if (bid) {
        await youtubeAuth.finishYoutubeBroadcast(bid).catch(() => {});
      }
      return { stopped: true, streamId: sid, broadcastId: bid };
    },

    'youtube.getStats': async (params = {}) => {
      if (!state.mediaSdkReady) {
        return {
          ready: false,
          isStreaming: false,
          streamId: '',
          broadcastId: state.youtubeBroadcastId || '',
          watchUrl: state.youtubeWatchUrl || '',
          lastStreamError: state.lastYoutubeStreamError || null,
          rtmp: {},
        };
      }
      const sid = String(params.streamId || state.youtubeStreamId || '');
      const [rtmp, inProc] = await Promise.all([
        sid ? callMediaSdk('ls_rtmp.GetActiveStatistic', { streamId: sid }).catch(() => ({})) : {},
        sid ? callMediaSdk('ls_rtmp.IsStreamInProcess', { streamId: sid }).catch(() => null) : null,
      ]);
      let isStreaming = false;
      if (sid) {
        if (inProc && typeof inProc.isStreaming === 'boolean') {
          isStreaming = inProc.isStreaming;
          state.youtubeStreaming = isStreaming;
        } else {
          isStreaming = Boolean(state.youtubeStreaming);
        }
      }
      return {
        ready: true,
        isStreaming,
        streamId: sid,
        broadcastId: state.youtubeBroadcastId || '',
        watchUrl: state.youtubeWatchUrl || '',
        lastStreamError: state.lastYoutubeStreamError || null,
        rtmp,
      };
    },
  };
};
