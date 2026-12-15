'use strict';

// Headless official runtime bridge for TikTok Studio Lite.
// Runs inside staged TikTok LIVE Studio 1.41.2 runtime with 0 persistent BrowserWindows,
// No Lynx views or AISDK. MediaSDK requires the universal visual filter for camera layers.

const fs = require('node:fs');
const http = require('node:http');
const https = require('node:https');
const net = require('node:net');
const tls = require('node:tls');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFile } = require('node:child_process');
const electron = require('electron');
const { app, session, BrowserWindow, nativeImage, webFrameMain } = electron;
const {
  createMediaSdkInitializer,
  createProtoCodec,
  dispatchRpcLine,
  createAuthenticatedPipeServers,
  validateBrowserSourceUrl,
  isAllowedBrowserNavigationUrl,
  redactUrl,
  redactInlineUrls,
  sanitizeBrowserLayerId,
  clampBrowserSourceDimensions,
  sanitizeBrowserUserAgent,
  isSolidOpaqueWhiteBgra,
  buildSceneLayerSignature,
  deleteBrowserFrameFiles,
  cleanupStaleBrowserFrameFiles,
  normalizeConsoleMessageArgs,
  BROWSER_DEBUG_LOG_MAX_BYTES,
  BROWSER_DEBUG_LOG_KEEP_BYTES,
  truncateDebugLogBuffer,
  buildBrowserVisibilityOverrideScript,
  ST_SURFACE_RETRY_COOLDOWN_MS,
  shouldSkipStSurfaceRetry,
  orderVisualIdsTopToBottom,
  DEFAULT_AUDIO_DEVICE_ID,
  isDefaultAudioDeviceId,
  filterEnumeratedCaptureWindows,
  mergeCaptureWindows,
  filterEnumeratedAppAudios,
  resolveAudioDeviceForChannel,
  detectDefaultAudioChanges,
  resolveAppAudioTarget,
  normalizeEnumeratedAudioEncoders,
  normalizeVideoCodecLabel,
  resolveAudioEncoder,
  resolveVideoEncoder,
  normalizeStartStreamConfig,
  classifyStreamEvent,
  normalizeAudioOptions,
  shouldCaptureGameViaWindowWgc,
  resolveLiveWindowParam,
  computeWindowClientCrop,
  selectWindowClientCropForCapturedSize,
  normalizeClientCropFromVisualAttr,
  resolveVisualClientCropState,
  buildClientAreaWindowCreateParams,
  resolveLayerWithLiveSourceSize,
  shouldResyncDynamicVisual,
  composeLayerTransformWithClientCrop,
  parseGameTagsResponse,
  buildCreateRoomTopicParams,
  buildBoostCardListQuery,
  normalizeBoostCardListResponse,
  buildConsumeBoostCardPayload,
  normalizeConsumeBoostCardResponse,
  buildAckBoostCardPayload,
  normalizeAckBoostCardResponse,
  buildBoostedUsersQuery,
  normalizeBoostedUsersResponse,
  buildVisualFilterPayload,
  normalizeAecOption,
  buildAudioSettingParam,
  resolveMonitorParamForLayer,
  buildCameraCreateParam,
  buildFavCreateParam,
  buildRecordStreamConfig,
  buildCanvasTransitionFilterPayload,
  shouldUseMediaSdkSceneTransition,
  analyzeBitmapPixels,
  createWebcastImCodec,
  selectPreferredImageUrl,
  detectAvatarImageMime,
  isSupportedRawAvatarBuffer,
  buildImFetchUrl,
  buildImWebSocketUrl,
  buildRoomChatPayload,
  buildYoutubeStreamConfig,
  redactYoutubeStreamKey,
} = require('./protocol_core.js');

const GAME_HOOK_FALLBACK_TIMEOUT_MS = 3000;
const BRIDGE_DEBUG_ENABLED = process.env.TTL_BRIDGE_DEBUG === '1';

function debugBridgeCatch(context, err) {
  if (!BRIDGE_DEBUG_ENABLED) return;
  const raw = err && err.message ? err.message : String(err || 'unknown');
  const safe = redactInlineUrls(raw).slice(0, 400);
  try {
    process.stderr.write(`[bridge:debug] ${context}: ${safe}\n`);
  } catch {
    // Best-effort stderr output; parent process may have closed stdio pipes.
  }
}
const BROWSER_SOURCE_PARTITION = 'persist:browser-sources';
const BROWSER_PREVIEW_MIN_INTERVAL_MS = 16; // ~60 fps preview updates for _latest.png

const TIKTOK_STUDIO_AID = 8311;
const MSSDK_DISPATCH_URL = 'https://mssdk-sg.tiktokv.com/';
// Verified from TikTok LIVE Studio 1.41.2 resources/app/electron/main-bundle.js (win32 license)
const WIN32_METASEC_LICENSE =
  'lryhz5gpXkOUjl1KMJKmoa/P0Ah8Fhe2Fpcu31ICqdOEobkMZqERd4eBfBqoudz5uxXFV0U9ZW/jVb6HdVEK0mk7gUQS6chM3UxDfX0Fd29dyNU93uUpA8XcDkScP2BFGQ1iiUceZPT+nrjTUyL4o+3oZm1j2ScTlu3LAqf/hlUF0l8MG71HtAQYuSZnUxbrP4Bn9EyBcAUn7uS8VLKedkDArZahKxRM8x/0DaM6ECb7hAddSs2cyhpwR0lXuJxqHWdRq9frQ7rbr22APga20vf5rQtuSWA2k8tyD5fuZPzfeKlM3expC+McFAzCIQyxYBW60g==';

// Verified from main.041f3e00.js (_loginAssuranceDomain M) and main-bundle.js (pse cookie domains)
const QR_ASSURANCE_DOMAINS = [
  'api16-normal-c-alisg.tiktokv.com',
  'api16-normal-useast5.tiktokv.us',
  'api16-normal-no1a.tiktokv.eu',
  'api.tiktokv.com',
  'www.tiktok.com',
];

const SYNC_COOKIE_DOMAINS = [
  '.tiktok.com',
  '.tiktokv.com',
  '.tiktokv.us',
  '.tiktokv.eu',
  '.tiktokw.us',
  '.tiktokw.eu',
];

const AUTH_COOKIE_NAMES = new Set([
  'sessionid',
  'sessionid_ss',
  'sid_tt',
  'sid_guard',
  'uid_tt',
  'uid_tt_ss',
  'odin_tt',
  'sid_ucp_v1',
  'ssid_ucp_v1',
  'store-idc',
  'tt-target-idc',
  'store-country-code',
  'cmpl_token',
  'passport_csrf_token',
  'passport_csrf_token_default',
  'ttwid',
  'msToken',
]);

const userDataDir =
  process.env.TTL_USERDATA_DIR || path.resolve(__dirname, '..', '..', '..', '.userdata');
fs.mkdirSync(userDataDir, { recursive: true });
app.setPath('userData', userDataDir);

// Headless bridge never renders UI except on-demand Browser Login & offscreen Browser Sources.
// Keep software compositing enabled (no --disable-gpu-compositing) so offscreen `paint` events fire.
app.disableHardwareAcceleration();
for (const [flag, val] of [
  ['disable-gpu', null],
  ['in-process-gpu', null],
  ['disable-background-networking', null],
  ['disable-component-update', null],
  ['disable-domain-reliability', null],
  ['disable-sync', null],
  ['disable-extensions', null],
  ['disable-speech-api', null],
  ['disable-default-apps', null],
  ['autoplay-policy', 'no-user-gesture-required'],
  [
    'disable-features',
    'MediaRouter,OptimizationHints,Translate,BackForwardCache,SpareRendererForSitePerProcess,AudioServiceOutOfProcess',
  ],
  // Keep enough disk cache for Browser Source overlay CDN scripts/fonts/GIFs across cold starts.
  ['disk-cache-size', '33554432'],
  ['media-cache-size', '16777216'],
  ['renderer-process-limit', '4'],
]) {
  if (val === null) {
    app.commandLine.appendSwitch(flag);
  } else {
    app.commandLine.appendSwitch(flag, val);
  }
}

// Keep headless process alive with zero BrowserWindows open
app.on('window-all-closed', () => {});
app.on('child-process-gone', (_e, details) => {
  if (!details) return;
  const line = `child-process-gone type=${details.type} reason=${details.reason} exitCode=${details.exitCode} name=${details.name || ''}`;
  for (const rec of state.browserWindows.values()) {
    if (rec && typeof rec.logDebug === 'function') {
      rec.logDebug(line);
    }
  }
  if (details.reason === 'launch-failed' || details.reason === 'crashed' || details.reason === 'oom') {
    sendEvent('bridge.warn', {
      stage: 'childProcessGone',
      message: line,
    });
  }
});

const state = {
  ttnetReady: false,
  metaSecReady: false,
  mediaSdkReady: false,
  mediaServerPid: null,
  dxFeatureLevel: null,
  deviceId: '',
  installId: '',
  userRegion: '',
  webcastBaseUrl: 'https://webcast.tiktokv.com',
  regionalWebcastBaseUrl: 'https://webcast16-normal-c-alisg.tiktokv.com',
  passportBaseUrl: 'https://api16-normal-c-alisg.tiktokv.com',
  previewEnabled: false,
  activeSceneId: 'obs_scene_main',
  activeClientSceneId: '',
  sceneSwitchSeq: 0,
  activeLayoutMode: 0, // 0 = LIVE_MODE_LANDSCAPE, 1 = LIVE_MODE_PORTRAIT
  activeCanvasId: null,
  usingLayoutScene: false,
  canvasWidth: 1920,
  canvasHeight: 1080,
  canvasFps: 60,
  mixParamApplied: false,
  lastLayoutWidth: 0,
  lastLayoutHeight: 0,
  lastSceneSyncAt: 0,
  stChannelName: '',
  stConnected: false,
  stPreviewId: 0,
  stTextureWidth: 0,
  stTextureHeight: 0,
  stTextureId: '',
  stTextureSeq: 0,
  stFailedKey: '',
  stFailedAt: 0,
  // clientLayerId -> { visualId, kind, effectiveType, backend, method, windowParam, matchedLive, clientCrop, sourceWidth, sourceHeight, layer, signature }
  visualLayerMap: new Map(),
  // clientLayerId -> { win, visualId, slot, lastPaintAt, frameDir, safeId, url }
  browserWindows: new Map(),
  // visualId -> { ready, size, visualSize, transform, captureType, capturePid, captureHwnd, updatedAt }
  visualRuntimeState: new Map(),
  // clientLayerId -> Timeout handle for 3s game-hook -> client-area WGC fallback
  gameFallbackTimers: new Map(),
  // visualId -> Timeout handle for debounced dynamic game/window resize resync
  visualResyncTimers: new Map(),
  allVisualSizeCheckTimer: null,
  visualSizeWatchInflight: false,
  // clientAudioId -> { audioId, kind, deviceId, usesDefault, isLyrax }
  audioChannelMap: new Map(),
  // audioId -> { leftDbNorm, rightDbNorm, updatedAt }
  rawAudioPeaks: new Map(),
  activeVisualIds: [],
  activeAudioIds: [],
  activeStreamId: null,
  isStreaming: false,
  youtubeStreamId: null,
  youtubeStreaming: false,
  youtubeBroadcastId: '',
  youtubeWatchUrl: '',
  lastYoutubeStreamError: null,
  activeRecordStreamId: null,
  activeRecordOutputPath: '',
  isRecording: false,
  recordStartedAtMs: 0,
  activeCanvasTransitionFilterId: null,
  activeCanvasTransitionType: 0,
  activeCanvasTransitionKey: '',
  activeTransitionConfig: { kind: 'fade', durationMs: 300, direction: 0, color: 0 },
  // oldCanvasId -> { sceneId, canvasId, layoutMode, visualEntries, filterId, timer }
  pendingTransitionCleanups: new Map(),
  // Temporary top-most ls_fav overlay active during OBS-style Stinger scene transition
  activeStingerOverlay: null,
  // Pre-warmed paused ls_fav visual ready for instant 0ms Stinger playback on live canvas
  prewarmedStinger: null,
  lastStreamError: null,
  lastStreamEvent: null,
  activeVideoEncoder: null,
  activeAudioEncoder: null,
  seiSentForStreamId: null,
  mediaSdkInitAt: 0,
  snapshotCounter: 0,
  recentPassportSetCookies: [],
  resSocket: null,
};

let shuttingDown = false;

function sendEvent(eventName, data) {
  if (state.resSocket && !state.resSocket.destroyed) {
    state.resSocket.write(JSON.stringify({ event: eventName, data }) + '\n');
  }
}

// Peak linear (0..1) -> OBS logarithmic dB scale (-60 dB .. 0 dB => 0.0 .. 1.0), matching SI() in main-bundle.js
function peakToDbNormalized(linear) {
  const v = Number(linear) || 0;
  if (v <= 0.000001) return 0;
  const norm = (60 + 20 * Math.log10(Math.min(1, v))) / 60;
  if (!Number.isFinite(norm) || norm <= 0) return 0;
  if (norm >= 1) return 1;
  return Number(norm.toFixed(4));
}

const createNetAuthRuntime = require('./runtime/net_auth.js');
const createLiveImRuntime = require('./runtime/live_im.js');
const createBrowserSourceRuntime = require('./runtime/browser_source.js');
const createYoutubeAuthRuntime = require('./runtime/youtube_auth.js');

const {
  loadOrCreateDeviceIds,
  installPassportWebRequestHooks,
  syncSessionCookiesAcrossDomains,
  getInstalledStudioVersion,
  initTtnetBeforeReady,
  initTtnetAndMetaSec,
  ttFetchJson,
  ttFetchWithMeta,
  ttFetchBinary,
  fetchRawHttpsBinary,
  fetchRawCdnBinary,
  generateClientSecret,
  injectClientSecretIntoQrUrl,
  qrStatusPriority,
  buildAuthStatus,
} = createNetAuthRuntime({
  AUTH_COOKIE_NAMES,
  MSSDK_DISPATCH_URL,
  SYNC_COOKIE_DOMAINS,
  TIKTOK_STUDIO_AID,
  WIN32_METASEC_LICENSE,
  app,
  crypto,
  debugBridgeCatch,
  electron,
  fs,
  http,
  https,
  path,
  sanitizeBrowserUserAgent,
  selectPreferredImageUrl,
  sendEvent,
  session,
  state,
  userDataDir,
});

const { liveIm } = createLiveImRuntime({
  TIKTOK_STUDIO_AID,
  app,
  buildImFetchUrl,
  buildImWebSocketUrl,
  createWebcastImCodec,
  crypto,
  debugBridgeCatch,
  getInstalledStudioVersion,
  net,
  sendEvent,
  session,
  state,
  syncSessionCookiesAcrossDomains,
  tls,
  ttFetchBinary,
});

const youtubeAuth = createYoutubeAuthRuntime({
  crypto,
  debugBridgeCatch,
  electron,
  fs,
  http,
  https,
  path,
  state,
  userDataDir,
});

// ---- MediaSDK Client Manager -------------------------------------------------------------------

let mediaClient = null;
let protoCodec = null;
const pendingSdkCalls = new Map();
const pendingSnapshots = new Map();
const streamEventListeners = new Set();
let stPendingConfirm = null;
let callSeq = 0;

function handleStNativeMessage(rawJson) {
  if (!rawJson || !mediaClient) return;
  let msg = null;
  try {
    msg = JSON.parse(String(rawJson));
  } catch {
    return;
  }
  if (!msg || !msg.contentType) return;
  const content = msg.content || {};
  const displayId = msg.displayId || 'headless_display_0';

  if (msg.contentType === 'createTextureRsp') {
    if (content.success && content.textureId) {
      try {
        mediaClient.NativeBridgeSendMessage(
          JSON.stringify({
            displayId,
            contentType: 'selectTextureReq',
            content: {
              type: 'selectTextureReq',
              textureId: content.textureId,
            },
          })
        );
      } catch (err) {
        debugBridgeCatch('stService.selectTextureReq', err);
      }
    } else if (stPendingConfirm && stPendingConfirm.textureId === content.textureId) {
      const waiter = stPendingConfirm;
      stPendingConfirm = null;
      clearTimeout(waiter.timer);
      waiter.resolve({ ok: false, stage: 'createTextureRsp' });
    }
  } else if (msg.contentType === 'selectTextureRsp') {
    if (content.success && content.textureId) {
      try {
        mediaClient.NativeBridgeSendMessage(
          JSON.stringify({
            displayId,
            contentType: 'confirmTextureReq',
            content: {
              type: 'confirmTextureReq',
              textureId: content.textureId,
            },
          })
        );
      } catch (err) {
        debugBridgeCatch('stService.confirmTextureReq', err);
      }
    } else if (stPendingConfirm && stPendingConfirm.textureId === content.textureId) {
      const waiter = stPendingConfirm;
      stPendingConfirm = null;
      clearTimeout(waiter.timer);
      waiter.resolve({ ok: false, stage: 'selectTextureRsp' });
    }
  } else if (msg.contentType === 'confirmTextureRsp') {
    if (stPendingConfirm && stPendingConfirm.textureId === content.textureId) {
      const waiter = stPendingConfirm;
      stPendingConfirm = null;
      clearTimeout(waiter.timer);
      if (content.success) {
        state.stTextureId = String(content.textureId);
      }
      waiter.resolve({ ok: Boolean(content.success), textureId: content.textureId });
    }
  } else if (msg.contentType === 'previewTextureInfo') {
    if (content.previewId && !state.stPreviewId) {
      state.stPreviewId = Number(content.previewId) || 0;
    }
  }
}

function ensureProtoCodec() {
  if (!protoCodec) {
    protoCodec = createProtoCodec(path.join(__dirname, 'proto', 'mediasdk_proto.json'));
  }
  return protoCodec;
}

function loadMediaSdkAddon() {
  if (mediaClient) return mediaClient;
  const addonPath = path.join(__dirname, 'electron', 'sdk', 'lib', 'MediaSDK_Client.node');
  mediaClient = require(addonPath);
  const codec = ensureProtoCodec();

  if (typeof mediaClient.NativeBridgeSetRecvMessageHandler === 'function') {
    try {
      mediaClient.NativeBridgeSetRecvMessageHandler((rawMsg) => {
        handleStNativeMessage(rawMsg);
      });
    } catch (err) {
      debugBridgeCatch('loadMediaSdkAddon.setRecvMessageHandler', err);
    }
  }

  mediaClient.MS_API_SetCallback((code, _callId, _success, payload) => {
    if (code === 3001 && payload && payload.eventHeader) {
      try {
        const evt = codec.decodeBaseEvent(payload.eventHeader);
        if (evt.response && evt.response.callid) {
          const entry = pendingSdkCalls.get(evt.response.callid);
          if (!entry) return;
          pendingSdkCalls.delete(evt.response.callid);
          clearTimeout(entry.timer);
          if (evt.response.result) {
            const decoded = codec.decodeResponsePayload(entry.method, payload.serializedData);
            entry.resolve(decoded);
          } else {
            entry.reject(
              new Error(evt.response.errorMessage || `MediaSDK ${entry.method} failed`)
            );
          }
        } else if (evt.name) {
          if (evt.name === 'ls_state.Callback.Audio.OnAudioPeakEvent') {
            const peakData = codec.decodeEventPayload(evt.name, payload.serializedData);
            if (peakData && Array.isArray(peakData.info)) {
              const now = Date.now();
              for (const item of peakData.info) {
                if (!item || !item.audioId) continue;
                const src =
                  Array.isArray(item.peak) && item.peak.length > 0
                    ? item.peak
                    : item.devicePeak || [0, 0];
                const left = peakToDbNormalized(src[0] || 0);
                const right = peakToDbNormalized(src[1] !== undefined ? src[1] : src[0] || 0);
                state.rawAudioPeaks.set(String(item.audioId), {
                  left,
                  right,
                  updatedAt: now,
                });
              }
            }
          } else if (evt.name === 'ls_state.Callback.RTMP.OnStreamEvent') {
            const streamEvt = codec.decodeEventPayload(evt.name, payload.serializedData);
            const classified = classifyStreamEvent(streamEvt);
            const evtSid = streamEvt && streamEvt.streamId ? String(streamEvt.streamId) : '';
            const matchesYoutube =
              Boolean(state.youtubeStreamId) &&
              Boolean(evtSid) &&
              evtSid === String(state.youtubeStreamId);

            if (matchesYoutube) {
              if (classified.status === 'connected') {
                state.youtubeStreaming = true;
                state.lastYoutubeStreamError = null;
              } else if (classified.status === 'error') {
                state.youtubeStreaming = false;
                state.lastYoutubeStreamError = classified.errorMessage;
              } else if (classified.status === 'disconnected') {
                state.youtubeStreaming = false;
              }
            } else {
              state.lastStreamEvent = { ...streamEvt, ...classified };

              const matchesActive =
                !state.activeStreamId ||
                !evtSid ||
                evtSid === String(state.activeStreamId);

              if (matchesActive) {
                if (classified.status === 'connected') {
                  state.isStreaming = true;
                  state.lastStreamError = null;
                  if (state.activeStreamId && state.seiSentForStreamId !== state.activeStreamId) {
                    state.seiSentForStreamId = state.activeStreamId;
                    pushLiveStudioSei(state.canvasWidth, state.canvasHeight).catch((err) =>
                      debugBridgeCatch('streamConnected.pushSei', err)
                    );
                  }
                } else if (classified.status === 'error') {
                  state.isStreaming = false;
                  state.lastStreamError = classified.errorMessage;
                } else if (classified.status === 'disconnected') {
                  state.isStreaming = false;
                }
              }
            }

            for (const listener of Array.from(streamEventListeners)) {
              try {
                listener(streamEvt, classified);
              } catch (err) {
                debugBridgeCatch('streamEventListener', err);
              }
            }

            sendEvent(matchesYoutube ? 'youtube.streamEvent' : 'mediasdk.streamEvent', {
              ...streamEvt,
              status: classified.status,
              actionName: classified.actionName,
              codeName: classified.codeName,
              errorMessage: classified.errorMessage,
            });
          } else if (evt.name === 'ls_state.Callback.RTMP.OnStreamEncodeEvent') {
            const encodeEvt = codec.decodeEventPayload(evt.name, payload.serializedData);
            sendEvent('mediasdk.streamEncodeEvent', encodeEvt);
          } else if (evt.name === 'ls_state.Callback.Snapshot.OnSnapshotCompleted') {
            const snapEvt = codec.decodeEventPayload(evt.name, payload.serializedData);
            const reqKey = snapEvt && snapEvt.requestId ? String(snapEvt.requestId) : '';
            const pending = reqKey ? pendingSnapshots.get(reqKey) : null;
            if (pending) {
              pendingSnapshots.delete(reqKey);
              clearTimeout(pending.timer);
              pending.resolve(snapEvt);
            }
          } else if (evt.name === 'ls_state.Callback.Visual.OnCameraOpenErrorEvent') {
            const event = codec.decodeEventPayload(evt.name, payload.serializedData);
            const match = findVisualEntryByVisualId(event.visualId);
            if (event.errorType && match) {
              sendEvent('bridge.warn', {
                stage: 'createVisual', layerId: match[0],
                message: event.errorType === 2 ? 'Camera already in use' : `Camera open failed (code ${event.errorCode})`,
              });
            }
          } else if (evt.name === 'ls_state.Callback.Visual.OnVisualReadyEvent') {
            const readyEvt = codec.decodeEventPayload(evt.name, payload.serializedData);
            const vid = readyEvt && readyEvt.visualId ? String(readyEvt.visualId) : '';
            if (vid) {
              const prev = state.visualRuntimeState.get(vid) || {};
              state.visualRuntimeState.set(vid, {
                ...prev,
                ready: true,
                size: readyEvt.size || prev.size || null,
                updatedAt: Date.now(),
              });
              const matched = findVisualEntryByVisualId(vid);
              if (matched) {
                scheduleVisualSizeResync(vid, 80);
              } else {
                scheduleAllDynamicVisualsSizeCheck(120);
              }
            }
          } else if (evt.name === 'ls_state.Callback.Visual.OnVisualTransformChangedEvent') {
            const txEvt = codec.decodeEventPayload(evt.name, payload.serializedData);
            const vid = txEvt && txEvt.visualId ? String(txEvt.visualId) : '';
            if (vid) {
              const prev = state.visualRuntimeState.get(vid) || {};
              const prevSize = prev.visualSize || null;
              const nextSize = txEvt.visualSize || prevSize || null;
              state.visualRuntimeState.set(vid, {
                ...prev,
                visualSize: nextSize,
                transform: txEvt.transform || prev.transform || null,
                updatedAt: Date.now(),
              });
              const matched = findVisualEntryByVisualId(vid);
              if (matched) {
                const [, entry] = matched;
                if (
                  nextSize &&
                  shouldResyncDynamicVisual({
                    liveWidth: Number(nextSize.x) || 0,
                    liveHeight: Number(nextSize.y) || 0,
                    appliedRawWidth: entry.lastAppliedRawWidth || 0,
                    appliedRawHeight: entry.lastAppliedRawHeight || 0,
                  })
                ) {
                  scheduleVisualSizeResync(vid, 90);
                }
              } else if (
                nextSize &&
                (!prevSize ||
                  Math.abs((Number(nextSize.x) || 0) - (Number(prevSize.x) || 0)) >= 2 ||
                  Math.abs((Number(nextSize.y) || 0) - (Number(prevSize.y) || 0)) >= 2)
              ) {
                scheduleAllDynamicVisualsSizeCheck(120);
              }
            }
          } else if (evt.name === 'ls_state.Callback.Visual.OnVisualCaptureTypeChangeEvent') {
            const capEvt = codec.decodeEventPayload(evt.name, payload.serializedData);
            const vid = capEvt && capEvt.visualId ? String(capEvt.visualId) : '';
            if (vid) {
              const prev = state.visualRuntimeState.get(vid) || {};
              state.visualRuntimeState.set(vid, {
                ...prev,
                captureType: capEvt.type,
                capturePid: capEvt.capturePid,
                captureHwnd: capEvt.captureHwnd,
                updatedAt: Date.now(),
              });
              const matched = findVisualEntryByVisualId(vid);
              if (matched) {
                matched[1].lastCropFrameKey = '';
                scheduleVisualSizeResync(vid, 60);
              } else {
                for (const entry of state.visualLayerMap.values()) {
                  if (isDynamicResizeVisualEntry(entry)) {
                    entry.lastCropFrameKey = '';
                  }
                }
                scheduleAllDynamicVisualsSizeCheck(100);
              }
            }
          } else if (evt.name === 'ls_state.Callback.Canvas.OnTransitionFinishedEvent') {
            const trEvt = codec.decodeEventPayload(evt.name, payload.serializedData);
            const oldCid = trEvt && trEvt.oldCanvasId ? String(trEvt.oldCanvasId) : '';
            if (oldCid && state.pendingTransitionCleanups.has(oldCid)) {
              setTimeout(() => {
                cleanupDeferredTransitionScene(oldCid).catch((err) =>
                  debugBridgeCatch('cleanupDeferredTransitionScene', err)
                );
              }, 80);
            }
          } else {
            sendEvent('mediasdk.event', { name: evt.name });
          }
        }
      } catch (err) {
        sendEvent('bridge.warn', { stage: 'mediasdk.callback', message: String(err) });
      }
    } else if (code === 13) {
      state.mediaSdkReady = false;
      state.isStreaming = false;
      state.activeClientSceneId = '';
      state.activeCanvasTransitionFilterId = null;
      state.activeCanvasTransitionType = 0;
      state.activeCanvasTransitionKey = '';
      for (const entry of state.pendingTransitionCleanups.values()) {
        if (entry && entry.timer) clearTimeout(entry.timer);
      }
      state.pendingTransitionCleanups.clear();
      if (state.activeStingerOverlay && state.activeStingerOverlay.timer) {
        clearTimeout(state.activeStingerOverlay.timer);
      }
      state.activeStingerOverlay = null;
      state.prewarmedStinger = null;
      state.activeStreamId = null;
      state.lastStreamError = 'MediaSDK_Server IPC disconnected';
      state.youtubeStreamId = null;
      state.youtubeStreaming = false;
      state.lastYoutubeStreamError = 'MediaSDK_Server IPC disconnected';
      state.activeCanvasId = null;
      state.mixParamApplied = false;
      state.lastLayoutWidth = 0;
      state.lastLayoutHeight = 0;
      state.stConnected = false;
      state.stPreviewId = 0;
      state.stTextureWidth = 0;
      state.stTextureHeight = 0;
      state.stTextureId = '';
      state.stFailedKey = '';
      state.stFailedAt = 0;
      if (stPendingConfirm) {
        clearTimeout(stPendingConfirm.timer);
        stPendingConfirm.resolve({ ok: false, stage: 'disconnected' });
        stPendingConfirm = null;
      }
      clearAllGameFallbackTimers();
      clearAllVisualResyncTimers();
      state.visualLayerMap.clear();
      state.visualRuntimeState.clear();
      state.audioChannelMap.clear();
      for (const listener of Array.from(streamEventListeners)) {
        try {
          listener(
            { streamId: '' },
            {
              status: 'error',
              isFatal: true,
              actionName: 'IPC_DISCONNECTED',
              codeName: 'IPC_DISCONNECTED',
              errorMessage: 'MediaSDK_Server IPC disconnected',
            }
          );
        } catch (err) {
          debugBridgeCatch('ipcDisconnect.streamListener', err);
        }
      }
      for (const [id, entry] of pendingSdkCalls.entries()) {
        clearTimeout(entry.timer);
        entry.reject(new Error('MediaSDK_Server IPC disconnected'));
        pendingSdkCalls.delete(id);
      }
      for (const [reqId, snapEntry] of pendingSnapshots.entries()) {
        clearTimeout(snapEntry.timer);
        snapEntry.reject(new Error('MediaSDK_Server IPC disconnected'));
        pendingSnapshots.delete(reqId);
      }
      sendEvent('mediasdk.disconnected', {});
    }
  });
  return mediaClient;
}

function callMediaSdk(methodName, paramsObj = {}, timeoutMs = 20000) {
  const rc = loadMediaSdkAddon();
  const codec = ensureProtoCodec();
  const callId = `${methodName}__${++callSeq}_${Date.now()}`;
  const { requestHeader, serializedData } = codec.encodeRpcCall(methodName, callId, paramsObj);

  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pendingSdkCalls.delete(callId);
      reject(new Error(`MediaSDK ${methodName} timed out after ${timeoutMs}ms`));
    }, timeoutMs);

    pendingSdkCalls.set(callId, { method: methodName, resolve, reject, timer });

    const ok =
      methodName === 'ls_config.Initialize'
        ? rc.MS_API_Initialize({ requestHeader, serializedData })
        : rc.pbCall({ requestHeader, serializedData }, callId);

    if (!ok) {
      clearTimeout(timer);
      pendingSdkCalls.delete(callId);
      reject(new Error(`MediaSDK dispatch failed for ${methodName}`));
    }
  });
}

function elevateMediaProcessPriorities() {
  const prio =
    os.constants &&
    os.constants.priority &&
    typeof os.constants.priority.PRIORITY_ABOVE_NORMAL === 'number'
      ? os.constants.priority.PRIORITY_ABOVE_NORMAL
      : -7;
  try {
    os.setPriority(process.pid, prio);
  } catch {
    // Best-effort OS priority elevation; may be denied under restricted tokens.
  }
  if (state.mediaServerPid && Number(state.mediaServerPid) > 0) {
    try {
      os.setPriority(Number(state.mediaServerPid), prio);
    } catch {
      // Best-effort OS priority elevation for MediaSDK_Server child process.
    }
  }
}

const initMediaSdk = createMediaSdkInitializer(startMediaSdk);

async function startMediaSdk(params = {}) {
  const width = Number(params.width) || state.canvasWidth || 1920;
  const height = Number(params.height) || state.canvasHeight || 1080;
  const fps = Number(params.fps) || state.canvasFps || 60;

  if (state.mediaSdkReady) {
    return {
      ready: true,
      pid: state.mediaServerPid,
      dxFeatureLevel: state.dxFeatureLevel,
    };
  }

  const sdkLibDir = path.join(__dirname, 'electron', 'sdk', 'lib');
  const exeDir = path.dirname(app.getPath('exe'));
  const logsDir = path.join(userDataDir, 'logs');
  fs.mkdirSync(logsDir, { recursive: true });
  try {
    const oldLogs = fs
      .readdirSync(logsDir)
      .filter((name) => /\.(txt|dmp)$/i.test(name))
      .map((name) => {
        const full = path.join(logsDir, name);
        let mtimeMs = 0;
        try {
          mtimeMs = fs.statSync(full).mtimeMs;
        } catch {
          // Best-effort log rotation stat; treat unreadable files as oldest.
        }
        return { full, mtimeMs };
      })
      .sort((a, b) => b.mtimeMs - a.mtimeMs);
    for (const stale of oldLogs.slice(12)) {
      try {
        fs.unlinkSync(stale.full);
      } catch {
        // Best-effort log prune; file may still be open by another process.
      }
    }
  } catch (err) {
    debugBridgeCatch('initMediaSdk.pruneLogs', err);
  }

  const ts = new Date().toISOString().replace(/[:.]/g, '-');

  const initResp = await callMediaSdk(
    'ls_config.Initialize',
    {
      administrator: false,
      hwnd: 0,
      hwndMain: 0,
      workDirectory: sdkLibDir,
      resourceDirectory: sdkLibDir,
      installDirectory: exeDir,
      crashpad: {},
      reporter: {
        aid: '2021',
        uid: '0',
        did: state.deviceId || '7451138041828034064',
        osVersion: os.release(),
        oversea: true,
        reportType: 'mediasdk_log',
        dllRootPath: exeDir,
        host: '',
        reportInterval: 30000,
        parfaitCrash: false,
      },
      clientDebug: {
        logFile: path.join(logsDir, `${ts}-client.txt`),
        dumpFile: path.join(logsDir, `${ts}-client.dmp`),
      },
      serverDebug: {
        logFile: path.join(logsDir, `${ts}-server.txt`),
        dumpFile: path.join(logsDir, `${ts}-server.dmp`),
      },
      videoMix: {
        outputSize: { x: width, y: height },
        colorConfig: { colorRange: 1, colorSpace: 1 }, // VIDEO_RANGE_PARTIAL (1), COLOR_SPACE_BT709 (1)
        fps,
        pixelFormat: 3, // PIXEL_FORMAT_NV12
        focusNv12: false,
      },
      audioConfig: {
        sampleRate: 48000,
        audioChannel: 2,
      },
      audioPeakInterval: 160,
      jsonConfig: JSON.stringify({
        global_config: {
          abr: {
            common_step: 6,
            common_up_fast: 5,
            common_up_slow: 10,
            disable_quic_strategy: true,
          },
          anchor_network: { enable: true },
          async_log: { enable: true },
          capture_config: { wgc_thread: true },
          encoder_probe_timeout: { enable_10s_timeout: true },
          end_to_end_delay: { enable: true },
          graphics_impl: { graphics_enable_agfx: true },
          label: 'vbv_factor',
          lyrax_log:
            process.env.TTL_DEBUG_MEDIASDK === '1'
              ? { enable: true, min_level: 3 }
              : { enable: false, min_level: 5 },
          lyrax_stream: { disable_cuda_ctx: true },
          mediasdk: {
            dev_test: false,
            display_impl_ver: 2,
            effect_close_wait_time_ms: 0,
            enable_IME: false,
            enc_impl_ver_h264_nvenc_ex: 2,
            enc_impl_ver_hevc_nvenc_ex: 2,
            live_core_director_base_optim: false,
            live_core_director_intel_optim: false,
            nvidia_hang_recover: true,
            nvidia_hang_recover_retry_interval_ms: 5000,
            nvidia_hang_recover_timeout_ms: 3000,
            retry_audio_create: true,
            rtc_frame_optimize: true,
            vfr_encode_impl_ver: 2,
          },
          qsv_dts: { use_encoder_dts: true },
          rebuild_lyrax_when_update_config: { enable: false },
          render_config: { force_mix_once: true },
          rtc_visual_delayed_binding: { enable: true },
          safe_nv12_slot_retire: { enable: true },
          session_id: { concat_session_id: true },
          stream_config: { enable_av_sync_offset: true },
          visual_setting: { optimize_tick: true },
        },
        lyrax_audio_config: {
          abLabel: JSON.stringify({
            enable_lyrax: { val: 1 },
            enable_lyrax_agc: { val: 1 },
            enable_lyrax_auto_aec: { val: 0 },
            enable_lyrax_auto_ans: { val: 0 },
            ls_audio_codec_experiment: { val: 1 },
            lyrax_support_device_api_ctl: { val: true },
            lyrax_enable_audio_mix: { val: true },
            lyrax_enable_audio_source_process: { val: true },
            lyrax_enable_audio_source_render: { val: true },
          }),
          accessHost: [
            'https://rtc-access-sg.tiktokv.com/',
            'https://rtcpc-access-sg.tiktokv.com/',
          ],
          appId: '5dad71914d894800389238d8',
          appVersion: app.getVersion(),
          deviceId: state.deviceId || '7451138041828034064',
          logSdkWebsocketUrl: 'wss://rtc-logger-va.tiktokv.com/report',
        },
      }),
      version: app.getVersion(),
      nativeBridgeChannelName:
        state.stChannelName ||
        (state.stChannelName = `st_channel_${process.pid.toString(36)}_0`),
      enableTransition: true,
    },
    40000
  );

  state.mediaSdkReady = true;
  state.mediaSdkInitAt = Date.now();
  state.mediaServerPid = initResp.pid || null;
  elevateMediaProcessPriorities();
  state.dxFeatureLevel = initResp.dxFeatureLevel || null;
  state.canvasWidth = width;
  state.canvasHeight = height;
  state.canvasFps = fps;

  // Connect STService SharedTexture native IPC channel so display_impl_ver=2 Preview::Display
  // receives a confirmed full-resolution DX11 shared render target without opening any BrowserWindow.
  try {
    const rc = loadMediaSdkAddon();
    if (typeof rc.NativeBridgeConnect === 'function') {
      try {
        rc.NativeBridgeDisconnect();
      } catch {
        // Best-effort reset of any prior STService connection before reconnecting.
      }
      const started = rc.NativeBridgeConnect(state.stChannelName);
      if (started) {
        const deadline = Date.now() + 3000;
        while (Date.now() < deadline) {
          if (rc.NativeBridgeIsConnected()) {
            state.stConnected = true;
            break;
          }
          await new Promise((r) => setTimeout(r, 35));
        }
      }
    }
  } catch (err) {
    debugBridgeCatch('initMediaSdk.stConnect', err);
  }

  // Keep EnablePreview false until ensureHeadlessSharedTextureSurface confirms the STService
  // DX11 shared texture, preventing any 0x0 preview.cc(134) tick before scene layout is set.
  await callMediaSdk('ls_config.EnablePreview', { enable: false }).catch((err) =>
    debugBridgeCatch('initMediaSdk.disablePreview', err)
  );

  return {
    ready: true,
    pid: state.mediaServerPid,
    dxFeatureLevel: state.dxFeatureLevel,
  };
}

async function enumerateMediaEncoders() {
  const [audioRes, videoResInitial] = await Promise.all([
    callMediaSdk('ls_layout.EnumAudioENC', {}).catch(() => ({ audioEncoders: [] })),
    callMediaSdk('ls_layout.EnumVideoENC', {}).catch(() => ({ videoEncoders: [] })),
  ]);

  let rawVideoList = Array.isArray(videoResInitial && videoResInitial.videoEncoders)
    ? videoResInitial.videoEncoders
    : [];

  // NVENC plugins run async nv_encoder_availability_check.exe (~350ms) right after ls_config.Initialize.
  // If queried immediately after cold boot before hardware probe finishes, wait once and re-query.
  if (
    !rawVideoList.some((e) => e && e.hardware) &&
    state.mediaSdkInitAt > 0 &&
    Date.now() - state.mediaSdkInitAt < 1200
  ) {
    await new Promise((r) => setTimeout(r, 420));
    const retryVideo = await callMediaSdk('ls_layout.EnumVideoENC', {}).catch(() => null);
    if (
      retryVideo &&
      Array.isArray(retryVideo.videoEncoders) &&
      retryVideo.videoEncoders.length > 0
    ) {
      rawVideoList = retryVideo.videoEncoders;
    }
  }

  const rawAudioList = Array.isArray(audioRes && audioRes.audioEncoders)
    ? audioRes.audioEncoders.map((s) => String(s || '').trim()).filter(Boolean)
    : [];
  const audioEncoders = normalizeEnumeratedAudioEncoders(rawAudioList);

  const videoEncoders = rawVideoList
    .map((item) => {
      if (!item || !item.name) return null;
      const name = String(item.name).trim();
      return {
        name,
        codec: normalizeVideoCodecLabel(item.codec, name),
        hardware: Boolean(item.hardware),
      };
    })
    .filter(Boolean);

  return { audioEncoders, rawAudioEncoders: rawAudioList, videoEncoders };
}

async function pushLiveStudioSei(width, height) {
  if (!state.mediaSdkReady) return false;
  const w = Math.max(1, Math.round(Number(width) || state.canvasWidth || 1920));
  const h = Math.max(1, Math.round(Number(height) || state.canvasHeight || 1080));
  try {
    await callMediaSdk('ls_rtmp.SetMultipleIFrameSEI', {
      seiInfos: [
        {
          videoModelId: 0,
          flushImmediately: true,
          seiOpt: 1, // SEI_OPT_UPDATE
          seiType: 1, // SEI_VALUE_TYPE.STRING
          key: 'ttls_live_scene',
          sei: 'live_studio',
        },
        {
          videoModelId: 0,
          flushImmediately: true,
          seiOpt: 1, // SEI_OPT_UPDATE
          seiType: 3, // SEI_VALUE_TYPE.INTEGER
          key: 'push_video_width',
          sei: String(w),
        },
        {
          videoModelId: 0,
          flushImmediately: true,
          seiOpt: 1, // SEI_OPT_UPDATE
          seiType: 3, // SEI_VALUE_TYPE.INTEGER
          key: 'push_video_height',
          sei: String(h),
        },
      ],
    });
    return true;
  } catch {
    return false;
  }
}

function visualTypeForKind(kind) {
  switch (String(kind || 'monitor').trim().toLowerCase()) {
    case 'window':
      return 1; // VISUAL_WINDOW
    case 'game':
      return 2; // VISUAL_GAME
    case 'monitor':
      return 3; // VISUAL_MONITOR
    case 'media':
      return 4; // VISUAL_FAV
    case 'image':
    case 'color':
    case 'text':
    case 'slideshow':
    case 'browser':
      return 5; // VISUAL_IMAGE
    case 'camera':
      return 6; // VISUAL_CAMERA
    case 'mobile_cast':
      return 9; // VISUAL_BYTELINK (iOS / Android Wired & Wireless Casting)
    default:
      return 3;
  }
}

function buildVisualUniAttrFromLayer(layer, canvasW, canvasH, fps, overrideType, clientCrop = null) {
  const visualType = Number(overrideType) || visualTypeForKind(layer.kind);
  return composeLayerTransformWithClientCrop(layer, canvasW, canvasH, fps, visualType, clientCrop);
}

function buildVisualUniAttrForEntry(entry, layerOverride, canvasW, canvasH, fps) {
  const effectiveLayer = resolveLayerWithLiveSourceSize(layerOverride || (entry && entry.layer) || {}, entry);
  return buildVisualUniAttrFromLayer(
    effectiveLayer,
    canvasW,
    canvasH,
    fps,
    entry && entry.effectiveType,
    entry && entry.clientCrop
  );
}

function formatUniAttrClipKey(uniAttr) {
  const c = (uniAttr && uniAttr.transform && uniAttr.transform.clip) || {};
  return [
    Math.round((Number(c.x) || 0) * 10),
    Math.round((Number(c.y) || 0) * 10),
    Math.round((Number(c.z) || 0) * 10),
    Math.round((Number(c.w) || 0) * 10),
  ].join(',');
}

function recordAppliedVisualUniAttr(entry, uniAttr) {
  if (!entry) return;
  const rt = entry.visualId ? state.visualRuntimeState.get(entry.visualId) : null;
  entry.customUniAttrApplied = true;
  if (uniAttr) {
    entry.lastAppliedUniAttr = uniAttr;
  }
  entry.lastAppliedRawWidth = Math.round(
    Number(uniAttr && uniAttr.size && uniAttr.size.x) || Number(entry.sourceWidth) || 0
  );
  entry.lastAppliedRawHeight = Math.round(
    Number(uniAttr && uniAttr.size && uniAttr.size.y) || Number(entry.sourceHeight) || 0
  );
  entry.lastAppliedClipKey = formatUniAttrClipKey(uniAttr);
  entry.lastAppliedCaptureType =
    rt && rt.captureType !== undefined && rt.captureType !== null ? Number(rt.captureType) : null;
}

function isDynamicResizeVisualEntry(entry) {
  return Boolean(
    entry &&
      entry.visualId &&
      (entry.backend === 'ls_game' ||
        entry.backend === 'ls_game_client_wgc' ||
        entry.backend === 'ls_window')
  );
}

function findVisualEntryByVisualId(visualId) {
  if (!visualId) return null;
  const target = String(visualId);
  for (const pair of state.visualLayerMap.entries()) {
    if (pair[1] && String(pair[1].visualId) === target) {
      return pair;
    }
  }
  return null;
}

function clearVisualResyncTimer(visualId) {
  if (!visualId) return;
  const key = String(visualId);
  const t = state.visualResyncTimers.get(key);
  if (t) {
    clearTimeout(t);
    state.visualResyncTimers.delete(key);
  }
}

function clearAllVisualResyncTimers() {
  for (const t of state.visualResyncTimers.values()) {
    clearTimeout(t);
  }
  state.visualResyncTimers.clear();
  if (state.allVisualSizeCheckTimer) {
    clearTimeout(state.allVisualSizeCheckTimer);
    state.allVisualSizeCheckTimer = null;
  }
}

async function resyncVisualEntryForLiveSize(clientId, entry, { forceNotify = false } = {}) {
  if (!state.mediaSdkReady || !isDynamicResizeVisualEntry(entry)) return false;
  if (entry.resyncInFlight || entry.fallbackInFlight) return false;
  if (state.visualLayerMap.get(clientId) !== entry) return false;

  entry.resyncInFlight = true;
  try {
    const prevSourceW = Math.round(Number(entry.sourceWidth) || 0);
    const prevSourceH = Math.round(Number(entry.sourceHeight) || 0);
    const prevRawW = Number(entry.lastAppliedRawWidth) || 0;
    const prevRawH = Number(entry.lastAppliedRawHeight) || 0;
    const prevClipKey = String(entry.lastAppliedClipKey || '');
    const prevCapType =
      entry.lastAppliedCaptureType === undefined ? null : entry.lastAppliedCaptureType;

    await refreshVisualClientCrop(entry, { waitForFrameMs: 0 }).catch((err) =>
    debugBridgeCatch('resyncVisualEntry.refreshClientCrop', err)
  );
    if (state.visualLayerMap.get(clientId) !== entry) return false;

    const nextUniAttr = buildVisualUniAttrForEntry(
      entry,
      entry.layer,
      state.canvasWidth,
      state.canvasHeight,
      state.canvasFps
    );
    const nextRawW = Math.round(
      Number(nextUniAttr && nextUniAttr.size && nextUniAttr.size.x) || 0
    );
    const nextRawH = Math.round(
      Number(nextUniAttr && nextUniAttr.size && nextUniAttr.size.y) || 0
    );
    const nextClipKey = formatUniAttrClipKey(nextUniAttr);
    const rt = state.visualRuntimeState.get(entry.visualId);
    const curCapType =
      rt && rt.captureType !== undefined && rt.captureType !== null ? Number(rt.captureType) : null;

    const nextSourceW = Math.round(Number(entry.sourceWidth) || 0);
    const nextSourceH = Math.round(Number(entry.sourceHeight) || 0);
    const rawChanged = shouldResyncDynamicVisual({
      liveWidth: nextRawW,
      liveHeight: nextRawH,
      appliedRawWidth: prevRawW,
      appliedRawHeight: prevRawH,
      captureType: curCapType,
      appliedCaptureType: prevCapType,
    });
    const sourceChanged =
      nextSourceW >= 16 &&
      nextSourceH >= 16 &&
      (Math.abs(nextSourceW - prevSourceW) >= 2 || Math.abs(nextSourceH - prevSourceH) >= 2);
    const clipChanged = nextClipKey !== prevClipKey;

    if (!rawChanged && !sourceChanged && !clipChanged) {
      return false;
    }

    await callMediaSdk('ls_visual.SetVisualUniAttr', {
      visualId: entry.visualId,
      visualUniAttr: nextUniAttr,
    });
    recordAppliedVisualUniAttr(entry, nextUniAttr);
    if (entry.layer && nextSourceW >= 16 && nextSourceH >= 16) {
      entry.layer.sourceWidth = nextSourceW;
      entry.layer.sourceHeight = nextSourceH;
    }

    if (sourceChanged || forceNotify) {
      sendEvent('mediasdk.layerUpdated', {
        id: clientId,
        sourceWidth: nextSourceW || state.canvasWidth,
        sourceHeight: nextSourceH || state.canvasHeight,
        method: String(entry.method || entry.backend || entry.kind || 'unknown'),
      });
    }
    return true;
  } catch {
    return false;
  } finally {
    entry.resyncInFlight = false;
  }
}

function scheduleVisualSizeResync(visualId, delayMs = 80) {
  if (!visualId) return;
  const key = String(visualId);
  clearVisualResyncTimer(key);
  const timer = setTimeout(() => {
    state.visualResyncTimers.delete(key);
    const matched = findVisualEntryByVisualId(key);
    if (!matched) return;
    resyncVisualEntryForLiveSize(matched[0], matched[1]).catch((err) =>
      debugBridgeCatch('scheduleVisualResync', err)
    );
  }, Math.max(10, Number(delayMs) || 80));
  if (typeof timer.unref === 'function') timer.unref();
  state.visualResyncTimers.set(key, timer);
}

async function checkAllDynamicVisualsForSizeChanges({ forceRefresh = false } = {}) {
  if (!state.mediaSdkReady || state.visualSizeWatchInflight || state.visualLayerMap.size === 0) {
    return false;
  }
  const dynamicEntries = [];
  for (const [clientId, entry] of state.visualLayerMap.entries()) {
    if (isDynamicResizeVisualEntry(entry) && !entry.resyncInFlight && !entry.fallbackInFlight) {
      dynamicEntries.push([clientId, entry]);
    }
  }
  if (dynamicEntries.length === 0) return false;

  state.visualSizeWatchInflight = true;
  let updatedAny = false;
  try {
    for (const [clientId, entry] of dynamicEntries) {
      if (state.visualLayerMap.get(clientId) !== entry) continue;
      if (forceRefresh) {
        const changed = await resyncVisualEntryForLiveSize(clientId, entry).catch(() => false);
        if (changed) updatedAny = true;
        continue;
      }
      const attrRes = await callMediaSdk(
        'ls_visual.GetVisualUniAttr',
        { visualId: entry.visualId },
        1000
      ).catch(() => null);
      const sz = attrRes && attrRes.visualUniAttr && attrRes.visualUniAttr.size;
      const rt = state.visualRuntimeState.get(entry.visualId);
      const curCapType =
        rt && rt.captureType !== undefined && rt.captureType !== null
          ? Number(rt.captureType)
          : null;
      if (
        shouldResyncDynamicVisual({
          liveWidth: sz ? Number(sz.x) || 0 : 0,
          liveHeight: sz ? Number(sz.y) || 0 : 0,
          appliedRawWidth: entry.lastAppliedRawWidth || 0,
          appliedRawHeight: entry.lastAppliedRawHeight || 0,
          captureType: curCapType,
          appliedCaptureType:
            entry.lastAppliedCaptureType === undefined ? null : entry.lastAppliedCaptureType,
        })
      ) {
        const changed = await resyncVisualEntryForLiveSize(clientId, entry).catch(() => false);
        if (changed) updatedAny = true;
      }
    }
  } finally {
    state.visualSizeWatchInflight = false;
  }
  return updatedAny;
}

function scheduleAllDynamicVisualsSizeCheck(delayMs = 120) {
  if (state.allVisualSizeCheckTimer) {
    clearTimeout(state.allVisualSizeCheckTimer);
  }
  state.allVisualSizeCheckTimer = setTimeout(() => {
    state.allVisualSizeCheckTimer = null;
    checkAllDynamicVisualsForSizeChanges({ forceRefresh: false }).catch((err) =>
      debugBridgeCatch('scheduleAllVisualSizeCheck', err)
    );
  }, Math.max(20, Number(delayMs) || 120));
  if (typeof state.allVisualSizeCheckTimer.unref === 'function') {
    state.allVisualSizeCheckTimer.unref();
  }
}

function isProcessPidAlive(pid) {
  const n = Number(pid);
  if (!Number.isSafeInteger(n) || n <= 0) return false;
  try {
    process.kill(n, 0);
    return true;
  } catch (err) {
    return Boolean(err && err.code === 'EPERM');
  }
}

const win32ClientCropCache = new Map();

function queryWin32WindowClientCrop(hwnd, capturedW = 0, capturedH = 0, bypassCache = false) {
  const hwndStr = String(hwnd || '').trim();
  if (!/^\d+$/.test(hwndStr) || hwndStr === '0') {
    return Promise.resolve(null);
  }
  const cacheKey = `${hwndStr}:${Math.round(Number(capturedW) || 0)}x${Math.round(Number(capturedH) || 0)}`;
  const cached = !bypassCache && win32ClientCropCache.get(cacheKey);
  if (cached && Date.now() - cached.ts < 2000) {
    return Promise.resolve(cached.value);
  }

  const psScript = `
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class TtlWinRect {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT pt);
  [DllImport("user32.dll", EntryPoint="GetWindowLongPtrW")] public static extern IntPtr GetWindowLongPtr(IntPtr hWnd, int nIndex);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr hWnd, int attr, out RECT r, int size);
}
"@
[TtlWinRect]::SetProcessDPIAware() | Out-Null
$h = [IntPtr]::new([Int64]'${hwndStr}')
if (-not [TtlWinRect]::IsWindow($h)) { exit 0 }
$dwm = New-Object TtlWinRect+RECT
$hr = [TtlWinRect]::DwmGetWindowAttribute($h, 9, [ref]$dwm, [System.Runtime.InteropServices.Marshal]::SizeOf($dwm))
$wr = New-Object TtlWinRect+RECT
$wrOk = [TtlWinRect]::GetWindowRect($h, [ref]$wr)
$cr = New-Object TtlWinRect+RECT
if (-not [TtlWinRect]::GetClientRect($h, [ref]$cr)) { exit 0 }
$p1 = New-Object TtlWinRect+POINT; $p1.X = $cr.Left; $p1.Y = $cr.Top
$p2 = New-Object TtlWinRect+POINT; $p2.X = $cr.Right; $p2.Y = $cr.Bottom
if (-not [TtlWinRect]::ClientToScreen($h, [ref]$p1)) { exit 0 }
if (-not [TtlWinRect]::ClientToScreen($h, [ref]$p2)) { exit 0 }
$ex = [TtlWinRect]::GetWindowLongPtr($h, -20).ToInt64()
$rtl = (($ex -band 0x400000) -ne 0)
$obj = @{
  hasDwm = ($hr -eq 0);
  dwm = @{ left = $dwm.Left; top = $dwm.Top; right = $dwm.Right; bottom = $dwm.Bottom };
  hasWin = $wrOk;
  win = @{ left = $wr.Left; top = $wr.Top; right = $wr.Right; bottom = $wr.Bottom };
  client = @{ left = $p1.X; top = $p1.Y; right = $p2.X; bottom = $p2.Y };
  isRtl = $rtl
}
$obj | ConvertTo-Json -Compress
`;

  return new Promise((resolve) => {
    execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', psScript],
      { timeout: 2200, windowsHide: true },
      (err, stdout) => {
        if (err || !stdout) {
          resolve(null);
          return;
        }
        try {
          const data = JSON.parse(String(stdout).trim());
          const capW = Math.round(Number(capturedW) || 0);
          const capH = Math.round(Number(capturedH) || 0);
          const dwmCrop = data.hasDwm
            ? computeWindowClientCrop(data.dwm, data.client, Boolean(data.isRtl))
            : null;
          const winCrop = data.hasWin
            ? computeWindowClientCrop(data.win, data.client, Boolean(data.isRtl))
            : null;
          const chosen = selectWindowClientCropForCapturedSize(dwmCrop, winCrop, capW, capH);
          win32ClientCropCache.set(cacheKey, { ts: Date.now(), value: chosen });
          resolve(chosen);
        } catch {
          resolve(null);
        }
      }
    );
  });
}

function clearGameFallbackTimer(clientId) {
  const timer = state.gameFallbackTimers.get(clientId);
  if (timer) {
    clearTimeout(timer);
    state.gameFallbackTimers.delete(clientId);
  }
}

function clearAllGameFallbackTimers() {
  for (const timer of state.gameFallbackTimers.values()) {
    clearTimeout(timer);
  }
  state.gameFallbackTimers.clear();
}

async function createClientAreaWindowVisual(effectiveLayer, rawWindowParam, canvasW, canvasH, fps) {
  const { forceWinrt, windowParam, gameClientWindowParam, windowFallbackParam } =
    buildClientAreaWindowCreateParams(rawWindowParam, {
      showCursor: effectiveLayer.showCursor !== false,
      forceWinrt: effectiveLayer.forceWinrt !== false,
      fps,
    });

  // When WGC is enabled (default), prefer ls_game.Create with forbidGameInject=true (implVersion=2)
  // so MediaSDK_Server.exe uses WGC window capture AND runs native SourceMgr::ApplyGameWindowClientClip.
  if (forceWinrt) {
    const gameClientAttr = buildVisualUniAttrFromLayer(effectiveLayer, canvasW, canvasH, fps, 2);
    try {
      const res = await callMediaSdk('ls_game.Create', {
        visualUniAttr: gameClientAttr,
        createParam: gameClientWindowParam,
      });
      if (res && res.visualId) {
        return {
          visualId: res.visualId,
          effectiveType: 2,
          backend: 'ls_game_client_wgc',
          method: 'window_wgc_client',
          windowParam,
          uniAttr: gameClientAttr,
        };
      }
    } catch (err) {
      debugBridgeCatch('createClientAreaWindowVisual.gameWgc', err);
    }
  }

  const winUniAttr = buildVisualUniAttrFromLayer(effectiveLayer, canvasW, canvasH, fps, 1);
  const res = await callMediaSdk('ls_window.Create', {
    visualUniAttr: winUniAttr,
    createParam: windowFallbackParam,
  });
  return {
    visualId: (res && res.visualId) || null,
    effectiveType: 1,
    backend: 'ls_window',
    method: forceWinrt ? 'window_wgc_client' : 'window_gdi_client',
    windowParam,
    uniAttr: winUniAttr,
  };
}

const {
  destroyBrowserSource,
  destroyAllBrowserSources,
  createBrowserVisualLayer,
} = createBrowserSourceRuntime({
  BROWSER_DEBUG_LOG_KEEP_BYTES,
  BROWSER_DEBUG_LOG_MAX_BYTES,
  BROWSER_PREVIEW_MIN_INTERVAL_MS,
  BROWSER_SOURCE_PARTITION,
  BrowserWindow,
  app,
  appDir: __dirname,
  buildBrowserVisibilityOverrideScript,
  buildVisualUniAttrFromLayer,
  callMediaSdk,
  clampBrowserSourceDimensions,
  deleteBrowserFrameFiles,
  fs,
  isAllowedBrowserNavigationUrl,
  isShuttingDown: () => shuttingDown,
  isSolidOpaqueWhiteBgra,
  normalizeConsoleMessageArgs,
  path,
  redactInlineUrls,
  redactUrl,
  sanitizeBrowserLayerId,
  sanitizeBrowserUserAgent,
  sendEvent,
  session,
  state,
  truncateDebugLogBuffer,
  userDataDir,
  validateBrowserSourceUrl,
  webFrameMain,
});

async function createVisualForLayer(layer, canvasW, canvasH, fps, liveSources = {}, monitorType = 0) {
  const kind = String(layer.kind || 'monitor').trim().toLowerCase();
  const payload = layer.payload && typeof layer.payload === 'object' ? layer.payload : {};

  if (kind === 'game') {
    const { windowParam, matchedLive } = resolveLiveWindowParam(payload, liveSources.windows || []);
    windowParam.showCursor = layer.showCursor !== false;

    const effectiveLayer = { ...layer };
    if (
      !Number(effectiveLayer.sourceWidth) &&
      windowParam.windowSize &&
      Number(windowParam.windowSize.x) > 0
    ) {
      effectiveLayer.sourceWidth = Number(windowParam.windowSize.x);
    }
    if (
      !Number(effectiveLayer.sourceHeight) &&
      windowParam.windowSize &&
      Number(windowParam.windowSize.y) > 0
    ) {
      effectiveLayer.sourceHeight = Number(windowParam.windowSize.y);
    }

    const routeToWgc = shouldCaptureGameViaWindowWgc({ ...effectiveLayer, payload: windowParam });
    if (routeToWgc) {
      const created = await createClientAreaWindowVisual(
        effectiveLayer,
        windowParam,
        canvasW,
        canvasH,
        fps
      );
      return {
        ...created,
        matchedLive,
      };
    }

    const gameUniAttr = buildVisualUniAttrFromLayer(effectiveLayer, canvasW, canvasH, fps, 2);
    try {
      const res = await callMediaSdk('ls_game.Create', {
        visualUniAttr: gameUniAttr,
        createParam: {
          gameParam: windowParam,
          limitFps: fps,
          implVersion: 2,
          enableCpu: false,
          enableLimit: true,
          errorReportTime: 5,
          forbidGameInject: false,
        },
      });
      if (res && res.visualId) {
        return {
          visualId: res.visualId,
          effectiveType: 2,
          backend: 'ls_game',
          method: 'game_hook',
          windowParam,
          matchedLive,
          uniAttr: gameUniAttr,
        };
      }
    } catch (err) {
      debugBridgeCatch('createVisualForLayer.lsGameCreate', err);
    }

    const fallbackCreated = await createClientAreaWindowVisual(
      effectiveLayer,
      windowParam,
      canvasW,
      canvasH,
      fps
    );
    return {
      ...fallbackCreated,
      matchedLive,
    };
  }

  if (kind === 'window') {
    const { windowParam, matchedLive } = resolveLiveWindowParam(payload, liveSources.windows || []);
    windowParam.showCursor = layer.showCursor !== false;

    const effectiveLayer = { ...layer };
    if (
      !Number(effectiveLayer.sourceWidth) &&
      windowParam.windowSize &&
      Number(windowParam.windowSize.x) > 0
    ) {
      effectiveLayer.sourceWidth = Number(windowParam.windowSize.x);
    }
    if (
      !Number(effectiveLayer.sourceHeight) &&
      windowParam.windowSize &&
      Number(windowParam.windowSize.y) > 0
    ) {
      effectiveLayer.sourceHeight = Number(windowParam.windowSize.y);
    }

    const created = await createClientAreaWindowVisual(
      effectiveLayer,
      windowParam,
      canvasW,
      canvasH,
      fps
    );
    return {
      ...created,
      matchedLive,
    };
  }

  if (kind === 'browser') {
    return createBrowserVisualLayer(layer, payload, canvasW, canvasH, fps);
  }

  if (kind === 'mobile_cast') {
    const protoNum = Number(payload && payload.protocol);
    const castmateProtocolType = Number.isInteger(protoNum) && protoNum >= 0 && protoNum <= 6 ? protoNum : 1;
    const castName = String((payload && payload.castName) || 'TikTok LIVE Studio Lite').trim() || 'TikTok LIVE Studio Lite';
    const monitorType = Number.isInteger(Number(payload && payload.monitorType))
      ? Number(payload.monitorType)
      : 3; // AUDIO_MONITOR_STREAM_AND_DEVICE (both PC headphones + LIVE stream)
    const volRaw = Number(payload && payload.volume);
    const volume = Number.isFinite(volRaw) ? Math.max(0, Math.min(2, volRaw)) : 1.0;
    const mute = Boolean(payload && payload.muted);
    const uniAttr = buildVisualUniAttrFromLayer(layer, canvasW, canvasH, fps, 9);
    const res = await callMediaSdk('ls_bytelink.Create', {
      visualUniAttr: uniAttr,
      createParam: {
        castmateProtocolType,
        name: castName,
        format: 0,
        bufferType: 1,
        latency: 0,
        audioTrack: 1, // AUDIO_TRACK_0
        audioSubTrack: 1, // AUDIO_SUB_TRACK_0
        audioSetting: {
          volume,
          mute,
          syncOffset: 0,
          monitorType,
        },
        fps: Number(layer.cameraFps) || 60,
        optionConfigs: [
          { castmateOptionType: 4, optionConfig: '1' },  // CASTMATE_OPTION_ENABLE_SERVER
          { castmateOptionType: 10, optionConfig: '1' }, // CASTMATE_OPTION_ENABLE_NEW_MUXD
          { castmateOptionType: 11, optionConfig: '1' }, // CASTMATE_OPTION_ENABLE_NEW_ANDROID_WIREDCAST
          { castmateOptionType: 12, optionConfig: '1' }, // CASTMATE_OPTION_ENABLE_FAST_MIRROR
        ],
      },
    });
    return {
      visualId: (res && res.visualId) || null,
      sourceId: (res && res.sourceId) || null,
      effectiveType: 9,
      backend: 'ls_bytelink',
      method: 'mobile_cast',
      windowParam: null,
      matchedLive: true,
      sourceWidth: Number(layer.sourceWidth) || 720,
      sourceHeight: Number(layer.sourceHeight) || 1280,
      uniAttr,
    };
  }

  if (kind === 'camera') {
    const v2 = path.join(__dirname, 'electron', 'sdk', 'lib', 'MediaSDK_V2');
    if (!fs.existsSync(path.join(v2, 'plugins', 'effect_universal_visual_filter.dll')) ||
        !fs.existsSync(path.join(v2, 'libeffect', 'effect.dll'))) {
      throw new Error('Install Camera Support in Tools > Extension Hub, then restart Studio Lite.');
    }
    const { videoCapFormats } = await callMediaSdk('ls_camera.EnumFormats', { device: payload });
    const createParam = buildCameraCreateParam(layer, videoCapFormats);
    const { x: sourceWidth, y: sourceHeight } = createParam.videoCapFormat.size;
    const uniAttr = buildVisualUniAttrFromLayer({ ...layer, sourceWidth, sourceHeight }, canvasW, canvasH, fps, 6);
    const res = await callMediaSdk('ls_camera.Create', { visualUniAttr: uniAttr, createParam });
    if (!res.visualId) {
      throw new Error(`Camera initialization failed (reason ${res.reason}, code ${res.errorCode})`);
    }
    return {
      visualId: res.visualId,
      effectiveType: 6,
      backend: 'ls_camera',
      method: 'camera',
      windowParam: null,
      matchedLive: true,
      sourceWidth,
      sourceHeight,
      uniAttr,
    };
  }

  if (kind === 'media') {
    const createParam = buildFavCreateParam(layer);
    const filePath = createParam.materialParam.path;
    if (!filePath || !fs.existsSync(filePath)) {
      throw new Error(`Media file not found: ${filePath}`);
    }
    const uniAttr = buildVisualUniAttrFromLayer(layer, canvasW, canvasH, fps, 4);
    const res = await callMediaSdk('ls_fav.Create', {
      visualUniAttr: uniAttr,
      createParam,
    });
    if (res && res.visualId) {
      await callMediaSdk('ls_fav.EnableLoop', {
        visualId: res.visualId,
        loop: Boolean(createParam.materialParam.loop),
      }).catch((err) => debugBridgeCatch('createVisualForLayer.favEnableLoop', err));
    }
    return {
      visualId: (res && res.visualId) || null,
      effectiveType: 4,
      backend: 'ls_fav',
      method: 'media',
      windowParam: null,
      matchedLive: true,
      sourceWidth: Number(layer.sourceWidth) || 1280,
      sourceHeight: Number(layer.sourceHeight) || 720,
      uniAttr,
    };
  }

  if (
    kind === 'image' ||
    kind === 'color' ||
    kind === 'text' ||
    kind === 'slideshow' ||
    kind === 'alert_box'
  ) {
    const filePath = String(layer.imagePath || payload.path || '');
    if (!filePath || !fs.existsSync(filePath)) {
      throw new Error(`Image file not found: ${filePath}`);
    }
    const uniAttr = buildVisualUniAttrFromLayer(layer, canvasW, canvasH, fps, 5);
    const res = await callMediaSdk('ls_image.Create', {
      visualUniAttr: uniAttr,
      createParam: {
        materialParam: {
          path: filePath,
          size: {
            x: Number(layer.sourceWidth) || 512,
            y: Number(layer.sourceHeight) || 512,
          },
          loop: true,
        },
      },
    });
    return {
      visualId: res.visualId || null,
      effectiveType: 5,
      backend: 'ls_image',
      method: kind,
      windowParam: null,
      matchedLive: true,
      sourceWidth: Number(layer.sourceWidth) || 512,
      sourceHeight: Number(layer.sourceHeight) || 512,
      uniAttr,
    };
  }

  const monitorParam = resolveMonitorParamForLayer(payload, liveSources.monitors || []);
  const effectiveMonitorLayer = { ...layer };
  if (
    !Number(effectiveMonitorLayer.sourceWidth) &&
    monitorParam.rect &&
    Number(monitorParam.rect.width) > 0
  ) {
    effectiveMonitorLayer.sourceWidth = Number(monitorParam.rect.width);
  }
  if (
    !Number(effectiveMonitorLayer.sourceHeight) &&
    monitorParam.rect &&
    Number(monitorParam.rect.height) > 0
  ) {
    effectiveMonitorLayer.sourceHeight = Number(monitorParam.rect.height);
  }
  const uniAttr = buildVisualUniAttrFromLayer(effectiveMonitorLayer, canvasW, canvasH, fps, 3);
  let preferredMonitorType = monitorType || (process.env.TTL_FORCE_WGC_MONITOR === '1' ? 2 : 1);
  let res = null;
  try {
    res = await callMediaSdk('ls_monitor.Create', {
      visualUniAttr: uniAttr,
      createParam: {
        monitorParam,
        showCursor: layer.showCursor !== false,
        monitorType: preferredMonitorType,
        implVersion: 1,
      },
    });
  } catch (err) {
    debugBridgeCatch('createVisualForLayer.monitorCreatePrimary', err);
  }
  if ((!res || !res.visualId) && preferredMonitorType !== 2) {
    preferredMonitorType = 2;
    res = await callMediaSdk('ls_monitor.Create', {
      visualUniAttr: uniAttr,
      createParam: {
        monitorParam,
        showCursor: layer.showCursor !== false,
        monitorType: 2,
        implVersion: 1,
      },
    });
  }
  return {
    visualId: res?.visualId || null,
    effectiveType: 3,
    backend: 'ls_monitor',
    monitorType: preferredMonitorType,
    method: preferredMonitorType === 2 ? 'monitor_wgc' : 'monitor',
    windowParam: null,
    matchedLive: true,
    sourceWidth:
      (monitorParam.rect && Number(monitorParam.rect.width)) ||
      Number(effectiveMonitorLayer.sourceWidth) ||
      canvasW,
    sourceHeight:
      (monitorParam.rect && Number(monitorParam.rect.height)) ||
      Number(effectiveMonitorLayer.sourceHeight) ||
      canvasH,
    uniAttr,
  };
}

async function refreshVisualClientCrop(entry, { waitForFrameMs = 0 } = {}) {
  if (!entry || !entry.visualId || !state.mediaSdkReady) return entry;
  const isClientWindowBackend =
    entry.backend === 'ls_game_client_wgc' || entry.backend === 'ls_window';
  const isGameHook = entry.backend === 'ls_game';

  if (!isClientWindowBackend && !isGameHook) {
    return entry;
  }

  let visualAttr = null;
  let isVisualReady = false;
  const deadline = Date.now() + Math.max(0, Number(waitForFrameMs) || 0);
  do {
    const [readyRes, attrRes] = await Promise.all([
      callMediaSdk('ls_visual.VisualIsReady', { visualId: entry.visualId }, 1200).catch(() => null),
      callMediaSdk('ls_visual.GetVisualUniAttr', { visualId: entry.visualId }, 1200).catch(
        () => null
      ),
    ]);
    if (attrRes && attrRes.visualUniAttr) {
      visualAttr = attrRes.visualUniAttr;
    }
    const rt = state.visualRuntimeState.get(entry.visualId);
    const hasReadySize = Boolean(
      visualAttr &&
        visualAttr.size &&
        Number(visualAttr.size.x) >= 16 &&
        Number(visualAttr.size.y) >= 16
    );
    isVisualReady = Boolean((readyRes && readyRes.isReady) || (rt && rt.ready));
    if (isVisualReady && hasReadySize) {
      break;
    }
    if (Date.now() >= deadline) break;
    await new Promise((r) => setTimeout(r, 60));
  } while (Date.now() <= deadline);

  const rt = state.visualRuntimeState.get(entry.visualId);
  const hwnd = String((entry.windowParam && entry.windowParam.hwnd) || '');
  const windowSize = (entry.windowParam && entry.windowParam.windowSize) || null;
  const baseArgs = {
    backend: entry.backend,
    customUniAttrApplied: Boolean(entry.customUniAttrApplied),
    isVisualReady,
    visualAttr,
    eventReadySize: (rt && rt.size) || null,
    eventTransformSize: (rt && rt.visualSize) || null,
    windowSize,
    previousClientCrop: entry.clientCrop || null,
    previousFrameKey: entry.lastCropFrameKey || '',
    hwnd,
    captureType: rt && rt.captureType !== undefined ? rt.captureType : null,
    fallbackSourceWidth: entry.sourceWidth || 0,
    fallbackSourceHeight: entry.sourceHeight || 0,
  };

  let resolved = resolveVisualClientCropState(baseArgs);
  if (resolved.needsWin32Query && hwnd) {
    const bypassCache = Boolean(
      entry.lastCropFrameKey && entry.lastCropFrameKey !== resolved.frameKey
    );
    const win32Crop = await queryWin32WindowClientCrop(
      hwnd,
      resolved.capturedWidth,
      resolved.capturedHeight,
      bypassCache
    );
    resolved = resolveVisualClientCropState({
      ...baseArgs,
      win32Crop,
      win32Queried: true,
    });
  }

  entry.clientCrop = resolved.clientCrop;
  entry.lastCropFrameKey = resolved.frameKey;
  if (resolved.sourceWidth > 0) {
    entry.sourceWidth = resolved.sourceWidth;
  }
  if (resolved.sourceHeight > 0) {
    entry.sourceHeight = resolved.sourceHeight;
  }

  return entry;
}

async function ensureHeadlessSharedTextureSurface(width, height) {
  if (!state.mediaSdkReady) return false;

  await callMediaSdk('ls_layout.SetDisplay', {
    videoModelId: 0,
    showView: true,
  }).catch((err) => debugBridgeCatch('ensureHeadlessSharedTextureSurface.setDisplay', err));

  const prevResp = await callMediaSdk('ls_layout.GetPreviewIdFromVideoModel', {
    videoModelId: 0,
  }).catch(() => null);

  const previewIdNum =
    prevResp && Array.isArray(prevResp.previewIds) && prevResp.previewIds.length > 0
      ? Number(prevResp.previewIds[0]) || 0
      : state.stPreviewId || 0;

  if (!state.stConnected || previewIdNum <= 0) {
    return false;
  }

  if (
    state.stPreviewId === previewIdNum &&
    state.stTextureWidth === width &&
    state.stTextureHeight === height &&
    state.stTextureId
  ) {
    await callMediaSdk('ls_config.EnablePreview', { enable: true }).catch((err) =>
      debugBridgeCatch('ensureHeadlessSharedTextureSurface.enablePreviewCached', err)
    );
    return true;
  }

  const targetKey = `${previewIdNum}:${width}x${height}`;
  if (
    shouldSkipStSurfaceRetry(
      state.stFailedKey,
      state.stFailedAt,
      targetKey,
      Date.now(),
      ST_SURFACE_RETRY_COOLDOWN_MS
    )
  ) {
    return false;
  }

  const rc = loadMediaSdkAddon();
  const textureId = `texture_${process.pid}_${++state.stTextureSeq}`;
  if (stPendingConfirm) {
    clearTimeout(stPendingConfirm.timer);
    stPendingConfirm.resolve({ ok: false, stage: 'superseded' });
    stPendingConfirm = null;
  }

  const confirmPromise = new Promise((resolve) => {
    const timer = setTimeout(() => {
      if (stPendingConfirm && stPendingConfirm.textureId === textureId) {
        stPendingConfirm = null;
      }
      resolve({ ok: false, stage: 'timeout' });
    }, 500);
    stPendingConfirm = { textureId, resolve, timer };
  });

  try {
    rc.NativeBridgeSendMessage(
      JSON.stringify({
        displayId: 'headless_display_0',
        contentType: 'createTextureReq',
        content: {
          type: 'createTextureReq',
          textureId,
          previewId: previewIdNum,
          width,
          height,
        },
      })
    );
  } catch {
    if (stPendingConfirm && stPendingConfirm.textureId === textureId) {
      clearTimeout(stPendingConfirm.timer);
      stPendingConfirm = null;
    }
    state.stFailedKey = targetKey;
    state.stFailedAt = Date.now();
    return false;
  }

  const confirmed = await confirmPromise;
  if (confirmed && confirmed.ok) {
    state.stPreviewId = previewIdNum;
    state.stTextureWidth = width;
    state.stTextureHeight = height;
    state.stFailedKey = '';
    state.stFailedAt = 0;
    await callMediaSdk('ls_config.EnablePreview', { enable: true }).catch((err) =>
      debugBridgeCatch('ensureHeadlessSharedTextureSurface.enablePreview', err)
    );
    return true;
  }
  state.stFailedKey = targetKey;
  state.stFailedAt = Date.now();
  return false;
}

async function applyLayoutCanvasViewport(width, height) {
  if (!state.activeCanvasId || !state.usingLayoutScene) return;
  const layoutCanvasInfo = {
    sceneInfo: { layoutMode: state.activeLayoutMode, sceneId: state.activeSceneId },
    canvasId: state.activeCanvasId,
  };
  await callMediaSdk('ls_layout.UpdateCanvasLayout', {
    canvasInfo: layoutCanvasInfo,
    viewRect: { left: 0, top: 0, width, height },
    layoutViewRect: { left: 0, top: 0, width, height },
    outputSize: { x: width, y: height },
  });
  await ensureHeadlessSharedTextureSurface(width, height);
  state.lastLayoutWidth = width;
  state.lastLayoutHeight = height;
}

async function ensureCanvasReady(width, height, fps, layoutMode) {
  if (
    !state.mixParamApplied ||
    state.canvasWidth !== width ||
    state.canvasHeight !== height ||
    state.canvasFps !== fps
  ) {
    await callMediaSdk('ls_layout.SetMixParameter', {
      videoModelId: 0,
      videoMix: {
        outputSize: { x: width, y: height },
        colorConfig: { colorRange: 1, colorSpace: 1 }, // VIDEO_RANGE_PARTIAL (1), COLOR_SPACE_BT709 (1)
        fps,
        pixelFormat: 3, // PIXEL_FORMAT_NV12
        focusNv12: false,
      },
    });
    state.canvasWidth = width;
    state.canvasHeight = height;
    state.canvasFps = fps;
    state.mixParamApplied = true;
  }

  if (
    state.activeCanvasId &&
    state.usingLayoutScene &&
    state.activeLayoutMode !== layoutMode
  ) {
    await flushAllDeferredTransitionScenes();
    const existingVisuals = Array.from(state.visualLayerMap.values())
      .map((v) => v.visualId)
      .filter(Boolean);
    if (existingVisuals.length > 0) {
      await callMediaSdk('ls_canvas.RemoveLayers', {
        canvasId: state.activeCanvasId,
        layerIds: existingVisuals,
      }).catch(() => {
        // Best-effort cleanup of previous layout mode layers.
      });
      await callMediaSdk('ls_visual.Remove', {
        visualIds: existingVisuals,
      }).catch(() => {
        // Best-effort cleanup of previous layout mode visuals.
      });
    }
    state.visualLayerMap.clear();
    state.activeVisualIds = [];
    state.activeCanvasId = null;
    state.activeClientSceneId = '';
    state.lastLayoutWidth = 0;
    state.lastLayoutHeight = 0;
  }

  const canvasInfo = {
    videoModel: 0,
    viewRect: { left: 0, top: 0, width, height },
    layoutViewRect: { left: 0, top: 0, width, height },
    outputSize: { x: width, y: height },
    fps,
    bkColor: 0,
    previewId: 0,
  };

  if (!state.activeCanvasId) {
    const desiredSceneId = layoutMode === 1 ? 'obs_scene_portrait' : 'obs_scene_main';
    state.activeSceneId = desiredSceneId;
    const sceneInfo = { layoutMode, sceneId: desiredSceneId };
    try {
      await callMediaSdk('ls_layout.SwitchMode', { layoutMode }).catch((err) =>
        debugBridgeCatch('ensureCanvasReady.switchMode', err)
      );
      const sc = await callMediaSdk('ls_layout.CreateScene', { sceneInfo });
      if (sc && Array.isArray(sc.canvasIds) && sc.canvasIds.length > 0) {
        if (sc.sceneId) {
          state.activeSceneId = String(sc.sceneId);
        }
        state.activeCanvasId = sc.canvasIds[0];
        state.activeLayoutMode = layoutMode;
        state.usingLayoutScene = true;
        await callMediaSdk('ls_layout.SwitchScene', {
          sceneInfo: { layoutMode, sceneId: state.activeSceneId },
        }).catch((err) => debugBridgeCatch('ensureCanvasReady.switchScene', err));
        await applyLayoutCanvasViewport(width, height);
      }
    } catch (err) {
      debugBridgeCatch('ensureCanvasReady.layoutSceneFallback', err);
    }

    if (!state.activeCanvasId) {
      const created = await callMediaSdk('ls_canvas.CreateCanvas', { canvasInfo });
      state.activeCanvasId = created.canvasId || null;
      state.usingLayoutScene = false;
      if (state.activeCanvasId) {
        await callMediaSdk('ls_canvas.Select', {
          canvasId: state.activeCanvasId,
          videoModel: 0,
        }).catch((err) => debugBridgeCatch('ensureCanvasReady.canvasSelect', err));
      }
    }
  } else if (state.usingLayoutScene) {
    if (state.lastLayoutWidth !== width || state.lastLayoutHeight !== height) {
      await applyLayoutCanvasViewport(width, height).catch((err) =>
        debugBridgeCatch('ensureCanvasReady.applyLayoutViewport', err)
      );
    }
  } else {
    await callMediaSdk('ls_canvas.SetCanvasInfo', {
      canvasId: state.activeCanvasId,
      canvasInfo,
    }).catch((err) => debugBridgeCatch('ensureCanvasReady.setCanvasInfo', err));
  }
}

async function cleanupDeferredTransitionScene(oldCanvasId) {
  const key = String(oldCanvasId || '');
  const entry = state.pendingTransitionCleanups.get(key);
  if (!entry) return;
  state.pendingTransitionCleanups.delete(key);
  if (entry.timer) {
    clearTimeout(entry.timer);
  }
  const visualIds = [];
  for (const [clientId, vEntry] of entry.visualEntries || []) {
    clearGameFallbackTimer(clientId);
    clearVisualResyncTimer(vEntry.visualId);
    await destroyEntryVisualFilters(vEntry).catch(() => {
      // Best-effort deferred scene visual filter cleanup.
    });
    state.visualRuntimeState.delete(vEntry.visualId);
    if (vEntry.visualId) {
      visualIds.push(vEntry.visualId);
    }
  }
  if (visualIds.length > 0 && entry.canvasId) {
    await callMediaSdk('ls_canvas.RemoveLayers', {
      canvasId: entry.canvasId,
      layerIds: visualIds,
    }).catch(() => {
      // Best-effort deferred scene layer detach.
    });
    await callMediaSdk('ls_visual.Remove', {
      visualIds,
    }).catch(() => {
      // Best-effort deferred scene visual disposal.
    });
  }
  if (
    entry.filterId &&
    entry.canvasId &&
    String(entry.filterId) !== String(state.activeCanvasTransitionFilterId || '')
  ) {
    await callMediaSdk('ls_canvas.RemoveFilter', {
      canvasId: entry.canvasId,
      filterId: entry.filterId,
    }).catch(() => {
      // Best-effort deferred scene transition filter detach.
    });
  }
  if (entry.sceneId) {
    await callMediaSdk('ls_layout.RemoveScene', {
      sceneInfos: [{ layoutMode: entry.layoutMode, sceneId: entry.sceneId }],
    }).catch(() => {
      // Best-effort deferred scene removal.
    });
  }
}

async function cleanupPrewarmedStinger() {
  const cur = state.prewarmedStinger;
  if (!cur) return;
  state.prewarmedStinger = null;
  if (!state.mediaSdkReady || !cur.visualId) return;
  await callMediaSdk('ls_visual.Remove', {
    visualIds: [String(cur.visualId)],
  }).catch(() => {});
  state.visualRuntimeState.delete(String(cur.visualId));
}

async function prewarmStingerVisual(filePath, width, height, fps) {
  const cleanPath = String(filePath || '').trim();
  if (!state.mediaSdkReady || !cleanPath || !fs.existsSync(cleanPath)) return null;
  const w = Math.max(16, Math.round(Number(width) || state.canvasWidth || 1920));
  const h = Math.max(16, Math.round(Number(height) || state.canvasHeight || 1080));
  const f = Math.max(15, Math.round(Number(fps) || state.canvasFps || 60));
  if (
    state.prewarmedStinger &&
    state.prewarmedStinger.filePath === cleanPath &&
    state.prewarmedStinger.width === w &&
    state.prewarmedStinger.height === h &&
    state.prewarmedStinger.visualId
  ) {
    return state.prewarmedStinger;
  }
  await cleanupPrewarmedStinger().catch(() => {});
  const stingerLayer = {
    id: '__stinger_overlay__',
    kind: 'media',
    mediaPath: cleanPath,
    mediaLoop: false,
    mediaHardDecode: false,
    mediaVolume: 1.0,
    x: 0,
    y: 0,
    width: w,
    height: h,
    sourceWidth: w,
    sourceHeight: h,
    visible: true,
    opacity: 100,
  };
  const created = await createVisualForLayer(stingerLayer, w, h, f, {}, null).catch(() => null);
  if (!created || !created.visualId) return null;
  const visualId = String(created.visualId);
  await callMediaSdk('ls_fav.SetRestartWhenBecomeActive', {
    visualId,
    restartWhenBecomeActive: true,
  }).catch(() => {});
  await callMediaSdk('ls_fav.Pause', { visualId }).catch(() => {});
  state.prewarmedStinger = {
    filePath: cleanPath,
    width: w,
    height: h,
    visualId,
    uniAttr: created.uniAttr || null,
  };
  return state.prewarmedStinger;
}

async function cleanupActiveStingerOverlay(expectedVisualId = null) {
  const cur = state.activeStingerOverlay;
  if (!cur) return;
  if (expectedVisualId && String(cur.visualId) !== String(expectedVisualId)) return;
  state.activeStingerOverlay = null;
  if (cur.timer) {
    clearTimeout(cur.timer);
  }
  if (!state.mediaSdkReady || !cur.visualId) return;
  const canvasId = cur.canvasId || state.activeCanvasId;
  if (canvasId) {
    await callMediaSdk('ls_canvas.RemoveLayers', {
      canvasId: String(canvasId),
      layerIds: [String(cur.visualId)],
    }).catch(() => {});
  }
  const activeCfg = state.activeTransitionConfig || {};
  const stillSameStinger =
    cur.reusable &&
    cur.filePath &&
    String(activeCfg.filePath || '').trim() === cur.filePath &&
    !state.prewarmedStinger &&
    !shuttingDown;
  if (stillSameStinger) {
    await callMediaSdk('ls_fav.Pause', { visualId: String(cur.visualId) }).catch(() => {});
    await callMediaSdk('ls_fav.Seek', {
      visualId: String(cur.visualId),
      seekTime: 0,
      absolute: true,
    }).catch(() => {});
    state.prewarmedStinger = {
      filePath: cur.filePath,
      width: cur.width,
      height: cur.height,
      visualId: String(cur.visualId),
      uniAttr: cur.uniAttr || null,
    };
    return;
  }
  await callMediaSdk('ls_visual.Remove', {
    visualIds: [String(cur.visualId)],
  }).catch(() => {});
  state.visualRuntimeState.delete(String(cur.visualId));
}

async function flushAllDeferredTransitionScenes() {
  const keys = Array.from(state.pendingTransitionCleanups.keys());
  for (const key of keys) {
    await cleanupDeferredTransitionScene(key).catch(() => {
      // Best-effort flush of deferred transition scenes.
    });
  }
}

async function ensureCanvasTransitionFilter(transitionParams, canvasIds = []) {
  const payload = buildCanvasTransitionFilterPayload(transitionParams || {});
  if (!payload) {
    if (state.activeCanvasTransitionFilterId) {
      for (const cid of canvasIds.filter(Boolean)) {
        await callMediaSdk('ls_canvas.RemoveFilter', {
          canvasId: cid,
          filterId: state.activeCanvasTransitionFilterId,
        }).catch(() => {
          // Best-effort transition filter detach from canvas.
        });
      }
      await callMediaSdk('ls_canvasfilter.Remove', {
        filterId: state.activeCanvasTransitionFilterId,
      }).catch(() => {
        // Best-effort transition filter disposal.
      });
      state.activeCanvasTransitionFilterId = null;
      state.activeCanvasTransitionType = 0;
      state.activeCanvasTransitionKey = '';
    }
    return null;
  }

  const nextType = Number(payload.canvasFilter?.transitionFilter?.transitionType) || 0;
  const nextKey = JSON.stringify(payload);
  let filterId = state.activeCanvasTransitionFilterId;

  if (filterId && state.activeCanvasTransitionType === nextType) {
    if (state.activeCanvasTransitionKey !== nextKey) {
      let setOk = true;
      await callMediaSdk('ls_canvasfilter.SetCanvasFilter', {
        filterId,
        canvasFilter: payload.canvasFilter,
      }).catch((err) => {
        setOk = false;
        debugBridgeCatch('ensureCanvasTransitionFilter.setFilter', err);
      });
      if (setOk) {
        state.activeCanvasTransitionKey = nextKey;
      } else {
        // Filter ID was invalidated inside MediaSDK; recreate fresh below.
        state.activeCanvasTransitionFilterId = null;
        state.activeCanvasTransitionType = 0;
        state.activeCanvasTransitionKey = '';
        filterId = null;
      }
    }
  }
  if (!filterId || state.activeCanvasTransitionType !== nextType) {
    if (filterId) {
      if (state.activeCanvasId) {
        await callMediaSdk('ls_canvas.RemoveFilter', {
          canvasId: state.activeCanvasId,
          filterId,
        }).catch(() => {
          // Best-effort detach before replacing transition filter.
        });
      }
      await callMediaSdk('ls_canvasfilter.Remove', { filterId }).catch(() => {
        // Best-effort disposal before replacing transition filter.
      });
      state.activeCanvasTransitionFilterId = null;
    }
    const created = await callMediaSdk('ls_canvasfilter.Create', payload).catch(() => null);
    if (created && created.filterId) {
      filterId = String(created.filterId);
      state.activeCanvasTransitionFilterId = filterId;
      state.activeCanvasTransitionType = nextType;
      state.activeCanvasTransitionKey = nextKey;
    } else {
      return null;
    }
  }

  for (const cid of canvasIds.filter(Boolean)) {
    await callMediaSdk('ls_canvas.AddFilter', {
      canvasId: cid,
      filterId,
    }).catch((err) => debugBridgeCatch('ensureCanvasTransitionFilter.addFilter', err));
  }
  return filterId;
}

async function takeMediaSdkSnapshot({
  targetType = 2,
  targetId,
  outputFilePath,
  format = 1,
  outputWidth,
  outputHeight,
  jpegQuality = 92,
  timeoutMs = 2500,
}) {
  if (!state.mediaSdkReady || !targetId) {
    return { ok: false, reason: 'no_canvas' };
  }

  const reqId = `snap_${++state.snapshotCounter}_${Date.now()}`;
  const ext = format === 2 ? '.png' : '.jpg';
  const tmpPath = `${outputFilePath}.${reqId}${ext}`;

  try {
    if (fs.existsSync(tmpPath)) fs.unlinkSync(tmpPath);
  } catch {
    // Best-effort stale temp snapshot cleanup before capture.
  }

  let clearWaitTimer = () => {};
  const completionPromise = new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pendingSnapshots.delete(reqId);
      reject(new Error(`Snapshot ${reqId} timed out after ${timeoutMs}ms`));
    }, timeoutMs + 800);
    clearWaitTimer = () => clearTimeout(timer);
    pendingSnapshots.set(reqId, { resolve, reject, timer });
  });

  try {
    const createResp = await callMediaSdk(
      'ls_snapshot.CreateSnapshot',
      {
        requestId: reqId,
        targetType,
        targetId: String(targetId),
        filterStage: 2, // FILTER_STAGE_POST_FILTER
        outputFilePath: tmpPath,
        format, // 1 = IMAGE_FORMAT_JPEG, 2 = IMAGE_FORMAT_PNG
        outputWidth: Math.max(16, Math.round(Number(outputWidth) || state.canvasWidth || 1920)),
        outputHeight: Math.max(16, Math.round(Number(outputHeight) || state.canvasHeight || 1080)),
        jpegQuality: Math.max(1, Math.min(100, Math.round(Number(jpegQuality) || 92))),
        timeoutMs,
        notifyFrameCaptured: false,
      },
      timeoutMs + 1000
    );

    if (createResp && createResp.accepted) {
      const doneEvt = await completionPromise;
      if (
        doneEvt &&
        Number(doneEvt.result) === 1 &&
        fs.existsSync(tmpPath) &&
        fs.statSync(tmpPath).size > 128
      ) {
        try {
          fs.renameSync(tmpPath, outputFilePath);
        } catch {
          fs.copyFileSync(tmpPath, outputFilePath);
          try {
            fs.unlinkSync(tmpPath);
          } catch {
            // Best-effort temp snapshot removal after fallback copy.
          }
        }
        return {
          ok: true,
          path: outputFilePath,
          width: Number(doneEvt.width) || outputWidth,
          height: Number(doneEvt.height) || outputHeight,
          method: 'CreateSnapshot',
        };
      }
    } else {
      clearWaitTimer();
      pendingSnapshots.delete(reqId);
    }
  } catch {
    clearWaitTimer();
    pendingSnapshots.delete(reqId);
  } finally {
    try {
      if (fs.existsSync(tmpPath)) fs.unlinkSync(tmpPath);
    } catch {
      // Best-effort temp snapshot cleanup in finally.
    }
  }

  // Fallback to ls_layout.CanvasToImage when targeting a full canvas
  if (targetType === 2 && state.activeCanvasId) {
    try {
      if (fs.existsSync(outputFilePath)) fs.unlinkSync(outputFilePath);
    } catch {
      // Best-effort removal of previous snapshot before CanvasToImage.
    }
    try {
      await callMediaSdk(
        'ls_layout.CanvasToImage',
        {
          canvasId: String(state.activeCanvasId),
          filePath: outputFilePath,
          fileFormat: format === 2 ? 2 : 1,
        },
        2000
      );
      if (fs.existsSync(outputFilePath) && fs.statSync(outputFilePath).size > 128) {
        const reqW = Math.max(16, Math.round(Number(outputWidth) || state.canvasWidth || 1920));
        const reqH = Math.max(16, Math.round(Number(outputHeight) || state.canvasHeight || 1080));
        let finalW = state.canvasWidth;
        let finalH = state.canvasHeight;
        if (
          (reqW < state.canvasWidth || reqH < state.canvasHeight) &&
          electron.nativeImage &&
          typeof electron.nativeImage.createFromPath === 'function'
        ) {
          try {
            const decoded = electron.nativeImage.createFromPath(outputFilePath);
            const sz = decoded.getSize();
            if (sz && sz.width > 0 && sz.height > 0 && (reqW < sz.width || reqH < sz.height)) {
              const resized = decoded.resize({ width: reqW, height: reqH, quality: 'better' });
              const encodedBuf =
                format === 2
                  ? resized.toPNG()
                  : resized.toJPEG(Math.max(1, Math.min(100, Math.round(Number(jpegQuality) || 92))));
              fs.writeFileSync(outputFilePath, encodedBuf);
              finalW = reqW;
              finalH = reqH;
            } else if (sz && sz.width > 0 && sz.height > 0) {
              finalW = sz.width;
              finalH = sz.height;
            }
          } catch (err) {
            debugBridgeCatch('takeMediaSdkSnapshot.resize', err);
          }
        }
        return {
          ok: true,
          path: outputFilePath,
          width: finalW,
          height: finalH,
          method: 'CanvasToImage',
        };
      }
    } catch (err) {
      debugBridgeCatch('takeMediaSdkSnapshot.canvasToImage', err);
    }
  }

  return { ok: false, reason: 'snapshot_unavailable' };
}

const { createCaptureGuard } = require('./runtime/capture_guard.js');
const captureGuard = createCaptureGuard({
  state, callMediaSdk, destroyEntryVisualFilters, clearVisualResyncTimer, clearGameFallbackTimer,
  orderVisualIdsTopToBottom, sendEvent, debugBridgeCatch,
  async createReplacement(entry) {
    const { canvasWidth: w, canvasHeight: h, canvasFps: fps } = state;
    if (entry.backend === 'ls_monitor') {
      const { monitorParam } = await callMediaSdk('ls_monitor.EnumMonitors', {});
      return createVisualForLayer(entry.layer, w, h, fps, { monitors: monitorParam || [] }, 2);
    }
    return createClientAreaWindowVisual({ ...entry.layer, forceWinrt: true }, entry.windowParam, w, h, fps);
  },
  async configureReplacement(entry) {
    await refreshVisualClientCrop(entry, { waitForFrameMs: 420 });
    const attr = buildVisualUniAttrForEntry(entry, entry.layer, state.canvasWidth, state.canvasHeight, state.canvasFps);
    await callMediaSdk('ls_visual.SetVisualUniAttr', { visualId: entry.visualId, visualUniAttr: attr });
    recordAppliedVisualUniAttr(entry, attr);
    await syncVisualFiltersForEntry(entry, entry.layer.filters);
  },
});

async function destroyEntryVisualFilters(entry) {
  if (!entry || !entry.filterMap || entry.filterMap.size === 0) return;
  for (const f of entry.filterMap.values()) {
    if (entry.visualId && f.sdkFilterId) {
      await callMediaSdk('ls_visual.RemoveFilter', {
        visualId: entry.visualId,
        filterId: f.sdkFilterId,
      }).catch(() => {
        // Best-effort filter detach during visual teardown.
      });
    }
    if (f.sdkFilterId) {
      await callMediaSdk('ls_visualfilter.Remove', {
        filterId: f.sdkFilterId,
      }).catch(() => {
        // Best-effort filter disposal during visual teardown.
      });
    }
  }
  entry.filterMap.clear();
}

async function syncVisualFiltersForEntry(entry, rawFilters) {
  if (!entry || !entry.visualId || !state.mediaSdkReady) return;
  if (!entry.filterMap) {
    entry.filterMap = new Map();
  }
  const desiredList = Array.isArray(rawFilters) ? rawFilters : [];
  const desiredIds = new Set();

  for (const spec of desiredList) {
    if (!spec || typeof spec !== 'object') continue;
    const fid = String(spec.id || '').trim();
    if (!fid) continue;
    const built = buildVisualFilterPayload(spec);
    if (!built) continue;
    desiredIds.add(fid);
    const payloadSig = JSON.stringify(built);
    const prev = entry.filterMap.get(fid);

    if (prev && prev.filterType !== built.filterType) {
      await callMediaSdk('ls_visual.RemoveFilter', {
        visualId: entry.visualId,
        filterId: prev.sdkFilterId,
      }).catch(() => {
        // Best-effort detach before replacing changed filter type.
      });
      await callMediaSdk('ls_visualfilter.Remove', {
        filterId: prev.sdkFilterId,
      }).catch(() => {
        // Best-effort disposal before replacing changed filter type.
      });
      entry.filterMap.delete(fid);
    }

    const active = entry.filterMap.get(fid);
    if (!active) {
      try {
        const created = await callMediaSdk('ls_visualfilter.Create', {
          filterType: built.filterType,
          visualFilter: built.visualFilter,
        });
        if (created && created.filterId) {
          await callMediaSdk('ls_visual.AddFilter', {
            visualId: entry.visualId,
            filterId: created.filterId,
          }).catch((err) => debugBridgeCatch('syncVisualFilters.addFilter', err));
          entry.filterMap.set(fid, {
            sdkFilterId: created.filterId,
            filterType: built.filterType,
            signature: payloadSig,
          });
        }
      } catch (err) {
        debugBridgeCatch('syncVisualFilters.create', err);
      }
    } else if (active.signature !== payloadSig) {
      await callMediaSdk('ls_visualfilter.SetVisualFilter', {
        filterId: active.sdkFilterId,
        visualFilter: built.visualFilter,
      }).catch((err) => debugBridgeCatch('syncVisualFilters.update', err));
      active.signature = payloadSig;
    }
  }

  for (const [fid, prev] of Array.from(entry.filterMap.entries())) {
    if (!desiredIds.has(fid)) {
      await callMediaSdk('ls_visual.RemoveFilter', {
        visualId: entry.visualId,
        filterId: prev.sdkFilterId,
      }).catch(() => {
        // Best-effort detach of removed visual filter.
      });
      await callMediaSdk('ls_visualfilter.Remove', {
        filterId: prev.sdkFilterId,
      }).catch(() => {
        // Best-effort disposal of removed visual filter.
      });
      entry.filterMap.delete(fid);
    }
  }
}

function scheduleGameHookFallback(clientId, visualId) {
  clearGameFallbackTimer(clientId);
  const timer = setTimeout(() => {
    state.gameFallbackTimers.delete(clientId);
    const entry = state.visualLayerMap.get(clientId);
    if (!entry || entry.visualId !== visualId || entry.backend !== 'ls_game') {
      return;
    }
    captureGuard.serialize(() => captureGuard.recover(clientId, entry)).catch((err) =>
      debugBridgeCatch('scheduleGameHookFallback', err)
    );
  }, GAME_HOOK_FALLBACK_TIMEOUT_MS);
  if (typeof timer.unref === 'function') timer.unref();
  state.gameFallbackTimers.set(clientId, timer);
}

async function fallbackStuckGameVisualsToWindowWgc() {
  if (!state.mediaSdkReady || !state.activeCanvasId) return false;
  let swappedAny = false;

  for (const [clientId, entry] of Array.from(state.visualLayerMap.entries())) {
    if (!entry || entry.backend !== 'ls_game' || !entry.matchedLive || !entry.windowParam) {
      continue;
    }
    const swapped = await captureGuard.serialize(() => captureGuard.recover(clientId, entry));
    if (swapped) swappedAny = true;
  }

  return swappedAny;
}

async function waitForActiveVisualTextures(minWaitMs = 450, maxWaitMs = 900) {
  const sinceSync = state.lastSceneSyncAt > 0 ? Date.now() - state.lastSceneSyncAt : maxWaitMs;
  if (sinceSync < minWaitMs) {
    await new Promise((r) => setTimeout(r, minWaitMs - sinceSync));
  }
  if (!state.mediaSdkReady || state.activeVisualIds.length === 0) {
    return;
  }

  const deadline = Date.now() + Math.max(100, maxWaitMs - minWaitMs);
  while (Date.now() < deadline) {
    const checks = await Promise.all(
      state.activeVisualIds.map((visualId) =>
        callMediaSdk('ls_visual.CheckVisualTexture', { visualId }, 1000).catch(() => null)
      )
    );
    if (checks.some((c) => c && c.textureReady)) {
      break;
    }
    await new Promise((r) => setTimeout(r, 90));
  }

  const swapped = await fallbackStuckGameVisualsToWindowWgc();
  if (swapped) {
    await new Promise((r) => setTimeout(r, 450));
  }
}

// ---- RPC Method Table --------------------------------------------------------------------------

const createAuthRpcHandlers = require('./rpc/auth.js');
const createStreamRpcHandlers = require('./rpc/stream.js');
const createAudioRpcHandlers = require('./rpc/audio.js');
const createSceneRpcHandlers = require('./rpc/scene.js');
const createBoostRpcHandlers = require('./rpc/boost.js');
const createFeedRpcHandlers = require('./rpc/feed.js');
const createYoutubeRpcHandlers = require('./rpc/youtube.js');

let rpcHandlers = {};
const rpcCtx = {
  captureGuard,
  BrowserWindow,
  QR_ASSURANCE_DOMAINS,
  TIKTOK_STUDIO_AID,
  analyzeBitmapPixels,
  app,
  applyLayoutCanvasViewport,
  buildAckBoostCardPayload,
  buildAudioSettingParam,
  buildAuthStatus,
  buildBoostCardListQuery,
  buildBoostedUsersQuery,
  buildConsumeBoostCardPayload,
  buildCreateRoomTopicParams,
  buildRecordStreamConfig,
  buildRoomChatPayload,
  buildSceneLayerSignature,
  buildVisualUniAttrForEntry,
  buildYoutubeStreamConfig,
  callMediaSdk,
  checkAllDynamicVisualsForSizeChanges,
  cleanupActiveStingerOverlay,
  cleanupDeferredTransitionScene,
  cleanupPrewarmedStinger,
  clearGameFallbackTimer,
  clearVisualResyncTimer,
  createVisualForLayer,
  destroyBrowserSource,
  destroyEntryVisualFilters,
  detectAvatarImageMime,
  electron,
  elevateMediaProcessPriorities,
  ensureCanvasReady,
  ensureCanvasTransitionFilter,
  ensureHeadlessSharedTextureSurface,
  enumerateMediaEncoders,
  fallbackStuckGameVisualsToWindowWgc,
  fetchRawCdnBinary,
  fetchRawHttpsBinary,
  filterEnumeratedAppAudios,
  flushAllDeferredTransitionScenes,
  fs,
  generateClientSecret,
  gracefulShutdown,
  http,
  https,
  initMediaSdk,
  injectClientSecretIntoQrUrl,
  isDefaultAudioDeviceId,
  isProcessPidAlive,
  isSupportedRawAvatarBuffer,
  liveIm,
  mergeCaptureWindows,
  nativeImage,
  normalizeAckBoostCardResponse,
  normalizeAecOption,
  normalizeAudioOptions,
  normalizeBoostCardListResponse,
  normalizeBoostedUsersResponse,
  normalizeConsumeBoostCardResponse,
  normalizeEnumeratedAudioEncoders,
  normalizeStartStreamConfig,
  orderVisualIdsTopToBottom,
  os,
  parseGameTagsResponse,
  selectPreferredImageUrl,
  path,
  prewarmStingerVisual,
  pushLiveStudioSei,
  qrStatusPriority,
  recordAppliedVisualUniAttr,
  redactUrl,
  redactYoutubeStreamKey,
  refreshVisualClientCrop,
  resolveAppAudioTarget,
  resolveAudioDeviceForChannel,
  resolveAudioEncoder,
  resolveLiveWindowParam,
  resolveVideoEncoder,
  scheduleGameHookFallback,
  sendEvent,
  session,
  shouldUseMediaSdkSceneTransition,
  state,
  streamEventListeners,
  syncSessionCookiesAcrossDomains,
  syncVisualFiltersForEntry,
  takeMediaSdkSnapshot,
  ttFetchJson,
  ttFetchWithMeta,
  userDataDir,
  waitForActiveVisualTextures,
  youtubeAuth,
  getRpcHandlers: () => rpcHandlers,
};

rpcHandlers = {
  ...createAuthRpcHandlers(rpcCtx),
  ...createStreamRpcHandlers(rpcCtx),
  ...createAudioRpcHandlers(rpcCtx),
  ...createSceneRpcHandlers(rpcCtx),
  ...createBoostRpcHandlers(rpcCtx),
  ...createFeedRpcHandlers(rpcCtx),
  ...createYoutubeRpcHandlers(rpcCtx),
};

// Independent RPC lines can overlap: never swap captures while another scene is attaching.
for (const name of ['mediasdk.syncObsScene', 'mediasdk.setImageFile']) {
  const handler = rpcHandlers[name];
  rpcHandlers[name] = params => captureGuard.serialize(() => handler(params));
}

async function gracefulShutdown() {
  if (shuttingDown) return;
  shuttingDown = true;
  liveIm.stop();
  youtubeAuth.closeActiveOAuthServer();
  destroyAllBrowserSources();
  await cleanupActiveStingerOverlay().catch(() => {});
  await cleanupPrewarmedStinger().catch(() => {});
  if (state.avatarDecoderWin && !state.avatarDecoderWin.isDestroyed()) {
    try {
      state.avatarDecoderWin.destroy();
    } catch {
      // Best-effort cleanup of offscreen avatar decoder window on shutdown.
    }
    state.avatarDecoderWin = null;
  }
  clearAllGameFallbackTimers();
  clearAllVisualResyncTimers();
  try {
    if (state.mediaSdkReady && state.activeRecordStreamId) {
      await callMediaSdk('ls_rtmp.StopStream', {
        streamIds: [state.activeRecordStreamId],
        reason: 2,
      }).catch(() => {
        // Best-effort recording stop during shutdown.
      });
      state.activeRecordStreamId = null;
      state.isRecording = false;
    }
    if (state.mediaSdkReady && state.youtubeStreamId) {
      await callMediaSdk('ls_rtmp.StopStream', {
        streamIds: [state.youtubeStreamId],
        reason: 2,
      }).catch(() => {
        // Best-effort YouTube stream stop during shutdown.
      });
      state.youtubeStreamId = null;
      state.youtubeStreaming = false;
    }
    if (state.youtubeBroadcastId) {
      const bid = state.youtubeBroadcastId;
      state.youtubeBroadcastId = '';
      state.youtubeWatchUrl = '';
      await youtubeAuth.finishYoutubeBroadcast(bid).catch(() => {});
    }
    if (state.mediaSdkReady && state.activeStreamId) {
      await callMediaSdk('ls_rtmp.StopStream', {
        streamIds: [state.activeStreamId],
        reason: 2,
      }).catch(() => {
        // Best-effort live stream stop during shutdown.
      });
    }
    if (mediaClient && state.mediaSdkReady) {
      try {
        if (typeof mediaClient.NativeBridgeDisconnect === 'function') {
          mediaClient.NativeBridgeDisconnect();
        }
      } catch {
        // Best-effort STService disconnect during shutdown.
      }
      try {
        mediaClient.MS_API_PreUninitialize(`pre_${Date.now()}`);
        mediaClient.MS_API_Uninitialize(0, `uninit_${Date.now()}`);
      } catch {
        // Best-effort MediaSDK uninitialize during shutdown.
      }
    }
  } finally {
    setTimeout(() => app.exit(0), 100);
  }
}

initTtnetBeforeReady();

app.whenReady().then(async () => {
  session.defaultSession.clearCache().catch(() => {
    // Best-effort startup HTTP cache trim on defaultSession.
  });
  const browserSourceSession = session.fromPartition(BROWSER_SOURCE_PARTITION);
  // Deny all sensitive browser permissions (camera, mic, geolocation, clipboard, notifications, etc.)
  // for Browser Source overlays; audio/video playback does not use permission prompts.
  browserSourceSession.setPermissionRequestHandler((_webContents, _permission, callback) => {
    callback(false);
  });
  if (typeof browserSourceSession.setPermissionCheckHandler === 'function') {
    browserSourceSession.setPermissionCheckHandler(() => false);
  }
  // Clear HTTP cache only for the isolated browser-source partition; keep overlay cookies intact.
  browserSourceSession.clearCache().catch(() => {
    // Best-effort startup cache trim for isolated browser sources.
  });
  // Sweep stale (>7 days) orphan frame/log artifacts inside browser_frames only.
  cleanupStaleBrowserFrameFiles(path.join(userDataDir, 'browser_frames'));
  await initTtnetAndMetaSec();

  // One-shot read-only Webcast precheck diagnostic mode (verifies 1.41.2 version_code/sdk headers without going live)
  if (process.argv.includes('--ttl-webcast-precheck')) {
    const outFile = process.env.TTL_PRECHECK_OUT;
    await syncSessionCookiesAcrossDomains().catch((err) =>
      debugBridgeCatch('webcastPrecheck.syncCookies', err)
    );
    const auth = await buildAuthStatus().catch((e) => ({ error: String(e) }));
    const createInfo = await ttFetchJson(
      'https://webcast.tiktokv.com/webcast/room/create_info/'
    ).catch((e) => ({ error: String(e) }));
    const podcastInfo = await ttFetchJson(
      'https://webcast.tiktokv.com/webcast/room/live_podcast/'
    ).catch((e) => ({ error: String(e) }));
    const report = {
      version: app.getVersion(),
      ttnetReady: state.ttnetReady,
      metaSecReady: state.metaSecReady,
      userRegion: state.userRegion,
      webcastBaseUrl: state.webcastBaseUrl,
      auth,
      createInfoStatus: createInfo && createInfo.status_code,
      createInfoPrompts: createInfo && createInfo.data && createInfo.data.prompts,
      hasCoverUri: Boolean(
        createInfo && createInfo.data && createInfo.data.cover && createInfo.data.cover.uri
      ),
      podcastStatus: podcastInfo && podcastInfo.status_code,
      canBeLivePodcast: Boolean(
        podcastInfo && podcastInfo.data && podcastInfo.data.can_be_live_podcast
      ),
    };
    if (outFile) {
      fs.writeFileSync(outFile, JSON.stringify(report, null, 2), 'utf8');
    } else {
      process.stdout.write('@@TTL_PRECHECK@@' + JSON.stringify(report) + '\n');
    }
    app.exit(0);
    return;
  }
  if (process.argv.includes('--ttl-smoke-check')) {
    const outFile = process.env.TTL_SMOKE_OUT;
    let mediaAddonLoaded = false;
    let mediaAddonError = null;
    try {
      const addon = loadMediaSdkAddon();
      mediaAddonLoaded = typeof addon.MS_API_Initialize === 'function';
    } catch (err) {
      mediaAddonError = String(err);
    }
    const report = {
      ok: true,
      version: app.getVersion(),
      aid: TIKTOK_STUDIO_AID,
      ttnetReady: state.ttnetReady,
      metaSecReady: state.metaSecReady,
      mediaAddonLoaded,
      mediaAddonError,
      browserWindowCount: BrowserWindow.getAllWindows().length,
    };
    if (outFile) {
      fs.writeFileSync(outFile, JSON.stringify(report, null, 2), 'utf8');
    } else {
      process.stdout.write('@@TTL_SMOKE@@' + JSON.stringify(report) + '\n');
    }
    app.exit(0);
    return;
  }

  const reqPipe = process.env.TTL_REQ_PIPE;
  const resPipe = process.env.TTL_RES_PIPE;
  const pipeSecret = process.env.TTL_PIPE_SECRET || '';
  delete process.env.TTL_PIPE_SECRET;
  if (!reqPipe || !resPipe || !pipeSecret) {
    app.exit(2);
    return;
  }

  const parentPid = Number(process.env.TTL_PARENT_PID) || 0;
  if (parentPid > 0) {
    setInterval(() => {
      try {
        process.kill(parentPid, 0);
      } catch {
        gracefulShutdown();
      }
    }, 2000).unref();
  }

  // Lightweight 1s dynamic visual size watcher so games/windows that resize after launch
  // (e.g. Minecraft 854x480 -> 1920x1009 maximize or F11 fullscreen) immediately recalculate
  // MediaSDK SetVisualUniAttr scale & client clip instead of zooming into the top-left corner.
  setInterval(() => {
    checkAllDynamicVisualsForSizeChanges({ forceRefresh: false }).catch((err) =>
      debugBridgeCatch('dynamicVisualWatcher', err)
    );
  }, 1000).unref();

  // Lightweight auto-detection for Windows default input/output audio hot-swaps (headsets/mics)
  let defaultAudioCheckInflight = false;
  setInterval(async () => {
    if (defaultAudioCheckInflight || !state.mediaSdkReady || state.audioChannelMap.size === 0) {
      return;
    }
    let hasDefaultChannel = false;
    for (const entry of state.audioChannelMap.values()) {
      if (entry && entry.usesDefault) {
        hasDefaultChannel = true;
        break;
      }
    }
    if (!hasDefaultChannel) return;
    defaultAudioCheckInflight = true;
    try {
      const [defIn, defOut] = await Promise.all([
        callMediaSdk('ls_audio.GetDefaultInput', {}).catch(() => null),
        callMediaSdk('ls_audio.GetDefaultOutput', {}).catch(() => null),
      ]);
      const defaultMicDevice =
        (defIn && defIn.audioDevice && defIn.audioDevice.id && defIn.audioDevice) || null;
      const defaultSpeakerDevice =
        (defOut && defOut.audioDevice && defOut.audioDevice.id && defOut.audioDevice) || null;
      const changes = detectDefaultAudioChanges(
        Array.from(state.audioChannelMap.entries()),
        defaultMicDevice,
        defaultSpeakerDevice
      );
      if (changes.length === 0) return;

      for (const chg of changes) {
        const existing = state.audioChannelMap.get(chg.clientAid);
        if (!existing || !existing.usesDefault) continue;
        const ch = existing.lastChannel || {};
        const settingParam = buildAudioSettingParam(ch);
        const { ansOption, agcOption } = normalizeAudioOptions(ch.ansOption, ch.agcOption);
        const aecOption = normalizeAecOption(ch.aecOption);
        const wantLyrax = Boolean(existing.isLyrax);
        const inputType = chg.kind === 'speaker' ? 2 : 1;

        await callMediaSdk('ls_audio.StopAudioCapture', { audioId: existing.audioId }).catch(() => {
          // Best-effort stop of previous default audio device before hot-swap.
        });
        await callMediaSdk('ls_audio.RemoveAudio', { audioId: existing.audioId }).catch(() => {
          // Best-effort removal of previous default audio device before hot-swap.
        });
        state.rawAudioPeaks.delete(existing.audioId);

        const baseWasReq = {
          audioUniAttr: {
            type: 1, // AUDIO_WAS
            audioTrack: 1, // AUDIO_TRACK_0
            device: chg.newDevice,
            settingParam,
            captureParam: {},
          },
          audioInputType: inputType,
          isLyrax: wantLyrax,
        };
        let createdRes = await callMediaSdk('ls_audio.CreateWASAudio', baseWasReq).catch(
          () => null
        );
        let actualIsLyrax = wantLyrax;
        if ((!createdRes || !createdRes.audioId) && wantLyrax) {
          createdRes = await callMediaSdk('ls_audio.CreateWASAudio', {
            ...baseWasReq,
            isLyrax: false,
          }).catch(() => null);
          actualIsLyrax = false;
        }
        if (createdRes && createdRes.audioId) {
          state.audioChannelMap.set(chg.clientAid, {
            audioId: createdRes.audioId,
            kind: chg.kind,
            deviceId: chg.newDeviceId,
            usesDefault: true,
            isLyrax: actualIsLyrax,
            lastChannel: ch,
          });
          await callMediaSdk('ls_audio.StartAudioCapture', {
            audioId: createdRes.audioId,
          }).catch((err) => debugBridgeCatch('defaultAudioHotSwap.startCapture', err));
          const uniAttrUpdate = actualIsLyrax
            ? { settingParam, ansOption, agcOption, aecOption }
            : { settingParam };
          await callMediaSdk('ls_audio.SetAudioUniAttr', {
            audioId: createdRes.audioId,
            audioUniAttr: uniAttrUpdate,
          }).catch((err) => debugBridgeCatch('defaultAudioHotSwap.setUniAttr', err));
        } else {
          state.audioChannelMap.delete(chg.clientAid);
        }
      }
      state.activeAudioIds = Array.from(state.audioChannelMap.values()).map((v) => v.audioId);
      sendEvent('audio.defaultDeviceChanged', {
        defaultMicId: defaultMicDevice ? String(defaultMicDevice.id) : '',
        defaultMicName: defaultMicDevice ? String(defaultMicDevice.name || '') : '',
        defaultSpeakerId: defaultSpeakerDevice ? String(defaultSpeakerDevice.id) : '',
        defaultSpeakerName: defaultSpeakerDevice ? String(defaultSpeakerDevice.name || '') : '',
      });
    } catch {
      // Non-fatal; retry on next poll tick
    } finally {
      defaultAudioCheckInflight = false;
    }
  }, 4000).unref();

  createAuthenticatedPipeServers({
    reqPipe,
    resPipe,
    secret: pipeSecret,
    handshakeTimeoutMs: 5000,
    onBothReady: (authedResSocket) => {
      state.resSocket = authedResSocket;
      let pkgVersion = '';
      try {
        const pkg = JSON.parse(fs.readFileSync(path.join(__dirname, 'package.json'), 'utf8'));
        if (pkg && typeof pkg.version === 'string') pkgVersion = pkg.version.trim();
      } catch (err) {
        debugBridgeCatch('bridgeReady.readPackageJson', err);
      }
      const runtimeVersion = pkgVersion || app.getVersion();
      sendEvent('bridge.ready', {
        version: runtimeVersion,
        runtimeVersion,
        ttnetReady: state.ttnetReady,
        metaSecReady: state.metaSecReady,
      });
    },
    onRpcLine: (line) => {
      dispatchRpcLine(line, rpcHandlers).then((respLine) => {
        if (state.resSocket && !state.resSocket.destroyed) {
          state.resSocket.write(respLine + '\n');
        }
      });
    },
    onReqDisconnect: () => {
      gracefulShutdown();
    },
  });
});
