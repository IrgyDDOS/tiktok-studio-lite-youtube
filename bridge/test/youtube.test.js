'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');

const {
  YOUTUBE_DEFAULT_RTMP_URL,
  generatePkcePair,
  buildGoogleAuthUrl,
  parseOAuthCallbackQuery,
  parseGoogleOAuthClientCredentials,
  maskClientIdPreview,
  normalizeYoutubePrivacy,
  normalizeYoutubeLatency,
  normalizeYoutubeIngest,
  buildYoutubeStreamConfig,
  buildYoutubeBroadcastInsertBody,
  buildYoutubeVideoCategoryUpdateBody,
  buildYoutubeStreamInsertBody,
  detectThumbnailMime,
  normalizeUpcomingBroadcasts,
  extractYoutubeChannelInfo,
  pickReusableYoutubeStream,
  redactYoutubeStreamKey,
  resolveVideoEncoder,
  resolveAudioEncoder,
  buildCanvasTransitionFilterPayload,
} = require('../app/protocol_core.js');

const createYoutubeRpcHandlers = require('../app/rpc/youtube.js');
const createYoutubeAuthRuntime = require('../app/runtime/youtube_auth.js');

test('PKCE generator and Google OAuth URL builder produce valid S256 parameters', () => {
  const { codeVerifier, codeChallenge } = generatePkcePair();
  assert.ok(codeVerifier.length >= 43);
  assert.ok(codeChallenge.length >= 43);
  assert.notEqual(codeVerifier, codeChallenge);

  const authUrl = buildGoogleAuthUrl({
    clientId: '12345-test.apps.googleusercontent.com',
    redirectUri: 'http://127.0.0.1:45678/oauth2callback',
    state: 'csrf_token_xyz',
    codeChallenge,
  });
  const u = new URL(authUrl);
  assert.equal(u.origin, 'https://accounts.google.com');
  assert.equal(u.searchParams.get('client_id'), '12345-test.apps.googleusercontent.com');
  assert.equal(u.searchParams.get('redirect_uri'), 'http://127.0.0.1:45678/oauth2callback');
  assert.equal(u.searchParams.get('response_type'), 'code');
  assert.equal(u.searchParams.get('access_type'), 'offline');
  assert.equal(u.searchParams.get('code_challenge_method'), 'S256');
  assert.equal(u.searchParams.get('code_challenge'), codeChallenge);
  assert.equal(u.searchParams.get('state'), 'csrf_token_xyz');
  assert.match(u.searchParams.get('scope'), /youtube/);

  const cb = parseOAuthCallbackQuery('/oauth2callback?code=abc123&state=csrf_token_xyz');
  assert.equal(cb.code, 'abc123');
  assert.equal(cb.state, 'csrf_token_xyz');
  assert.equal(cb.error, '');
});

test('parseGoogleOAuthClientCredentials parses Desktop client_secret.json and raw fields', () => {
  const fromInstalledJson = parseGoogleOAuthClientCredentials(
    JSON.stringify({
      installed: {
        client_id: '9999-abc.apps.googleusercontent.com',
        client_secret: 'GOCSPX-secret-value',
      },
    })
  );
  assert.deepEqual(fromInstalledJson, {
    clientId: '9999-abc.apps.googleusercontent.com',
    clientSecret: 'GOCSPX-secret-value',
  });

  const fromObj = parseGoogleOAuthClientCredentials({
    clientId: '  my-id  ',
    clientSecret: '  my-sec ',
  });
  assert.deepEqual(fromObj, { clientId: 'my-id', clientSecret: 'my-sec' });
  assert.match(maskClientIdPreview('9999-abc.apps.googleusercontent.com'), /^9999-abc\.a\.\.\./);
});

test('normalizeYoutubeIngest and buildYoutubeStreamConfig produce clean MediaSDK RTMP output', () => {
  const norm = normalizeYoutubeIngest('', 'abcd-efgh-1234-5678');
  assert.equal(norm.baseUrl, YOUTUBE_DEFAULT_RTMP_URL);
  assert.equal(norm.key, 'abcd-efgh-1234-5678');
  assert.equal(norm.fullUrl, 'rtmp://a.rtmp.youtube.com/live2/abcd-efgh-1234-5678');
  assert.equal(norm.isRtmps, false);

  // Deduplicates key if user accidentally pasted full URL including key
  const dedup = normalizeYoutubeIngest(
    'rtmps://a.rtmps.youtube.com/live2/my-key-99/',
    'my-key-99'
  );
  assert.equal(dedup.baseUrl, 'rtmps://a.rtmps.youtube.com/live2');
  assert.equal(dedup.fullUrl, 'rtmps://a.rtmps.youtube.com/live2/my-key-99');
  assert.equal(dedup.isRtmps, true);

  assert.throws(() => normalizeYoutubeIngest('https://youtube.com', 'k1'), /rtmp/i);
  assert.throws(() => normalizeYoutubeIngest('', ''), /Stream Key/i);

  const vEnc = resolveVideoEncoder([{ name: 'H264_NVENC_EX', codec: 'h264', hardware: true }], 'h264', 6000);
  const aEnc = resolveAudioEncoder(['FDK_AAC'], 'FDK_AAC', 160);
  const built = buildYoutubeStreamConfig({
    streamId: 'yt_test_1',
    rtmpUrl: 'rtmp://a.rtmp.youtube.com/live2',
    streamKey: 'xxxx-yyyy-zzzz',
    width: 1920,
    height: 1080,
    bitrateKbps: 6000,
    audioBitrateKbps: 160,
    isPortrait: false,
    resolvedVideo: vEnc,
    resolvedAudio: aEnc,
  });

  assert.equal(built.streamConfig.streamId, 'yt_test_1');
  assert.equal(built.streamConfig.streamInfo.type, 1);
  assert.equal(built.streamConfig.streamInfo.url, 'rtmp://a.rtmp.youtube.com/live2');
  assert.equal(built.streamConfig.streamInfo.key, 'xxxx-yyyy-zzzz');
  assert.equal(built.streamConfig.streamInfo.cipher, undefined);
  assert.equal(built.streamConfig.streamInfo.plainText, undefined);
  assert.equal(built.streamConfig.codecId, 'VIDEO_CODEC_ID_0');
  assert.equal(built.streamConfig.audioTrack, 1);
  assert.equal(built.streamConfig.flvMetadataOrientation, 'horizontal');
  assert.equal(built.streamConfig.videoCodec.codecName, 'H264_NVENC_EX');
  assert.equal(built.streamConfig.audioCodec.codecName, 'FDK_AAC');

  // Redaction strips stream keys from error messages
  assert.equal(
    redactYoutubeStreamKey(
      'Failed push to rtmp://a.rtmp.youtube.com/live2/xxxx-yyyy-zzzz (key xxxx-yyyy-zzzz)',
      'xxxx-yyyy-zzzz'
    ),
    'Failed push to rtmp://a.rtmp.youtube.com/live2/[REDACTED_YT_KEY] (key [REDACTED_YT_KEY])'
  );
});

test('YouTube Data API v3 body builders and response extractors work cleanly', () => {
  assert.equal(normalizeYoutubePrivacy('UNLISTED'), 'unlisted');
  assert.equal(normalizeYoutubePrivacy('invalid'), 'public');
  assert.equal(normalizeYoutubeLatency('ultra_low'), 'ultraLow');
  assert.equal(normalizeYoutubeLatency('unknown'), 'low');

  const bc = buildYoutubeBroadcastInsertBody({
    title: 'Dual Stream Test',
    description: 'Live on TikTok + YouTube',
    privacyStatus: 'unlisted',
    latencyPreference: 'ultraLow',
    madeForKids: false,
    enableDvr: false,
    enableAutoStart: true,
    enableAutoStop: false,
    scheduledStartTime: '2026-12-15T10:00:00.000Z',
  });
  assert.equal(bc.snippet.title, 'Dual Stream Test');
  assert.equal(bc.snippet.description, 'Live on TikTok + YouTube');
  assert.equal(bc.status.privacyStatus, 'unlisted');
  assert.equal(bc.status.selfDeclaredMadeForKids, false);
  assert.equal(bc.contentDetails.enableAutoStart, true);
  assert.equal(bc.contentDetails.enableAutoStop, false);
  assert.equal(bc.contentDetails.enableDvr, false);
  assert.equal(bc.contentDetails.latencyPreference, 'ultraLow');

  const catUpdate = buildYoutubeVideoCategoryUpdateBody({
    broadcastId: 'bc_123',
    title: 'Dual Stream Test',
    description: 'Desc',
    categoryId: '20',
  });
  assert.equal(catUpdate.id, 'bc_123');
  assert.equal(catUpdate.snippet.categoryId, '20');

  const pngMagic = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00]);
  const jpgMagic = Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49]);
  assert.equal(detectThumbnailMime('thumb.png', pngMagic), 'image/png');
  assert.equal(detectThumbnailMime('thumb.jpg', jpgMagic), 'image/jpeg');
  assert.throws(() => detectThumbnailMime('bad.gif', Buffer.from('GIF89a0000')), /PNG or JPG/i);
  assert.throws(
    () => detectThumbnailMime('huge.png', Buffer.concat([pngMagic, Buffer.alloc(2 * 1024 * 1024)])),
    /2 MB/i
  );

  const upcoming = normalizeUpcomingBroadcasts({
    items: [
      {
        id: 'bc_sched_1',
        snippet: {
          title: 'Ranked Night',
          description: 'Join!',
          scheduledStartTime: '2026-12-15T15:00:00Z',
        },
        status: { privacyStatus: 'public' },
      },
    ],
  });
  assert.equal(upcoming.length, 1);
  assert.equal(upcoming[0].id, 'bc_sched_1');
  assert.equal(upcoming[0].title, 'Ranked Night');

  const st = buildYoutubeStreamInsertBody();
  assert.equal(st.cdn.ingestionType, 'rtmp');
  assert.equal(st.contentDetails.isReusable, true);

  const ch = extractYoutubeChannelInfo({
    items: [
      {
        id: 'UC123',
        snippet: {
          title: 'SzaX Live',
          customUrl: '@szaxlive',
          thumbnails: { default: { url: 'https://yt3.ggpht.com/avatar.jpg' } },
        },
      },
    ],
  });
  assert.deepEqual(ch, {
    channelId: 'UC123',
    title: 'SzaX Live',
    handle: '@szaxlive',
    avatarUrl: 'https://yt3.ggpht.com/avatar.jpg',
  });

  const picked = pickReusableYoutubeStream({
    items: [
      {
        id: 'st_other',
        snippet: { title: 'Default stream key' },
        cdn: {
          ingestionType: 'rtmp',
          ingestionInfo: {
            ingestionAddress: 'rtmp://a.rtmp.youtube.com/live2',
            streamName: 'key-default',
          },
        },
        status: { streamStatus: 'ready' },
      },
      {
        id: 'st_own',
        snippet: { title: 'TikTok Studio Lite Multistream' },
        cdn: {
          ingestionType: 'rtmp',
          ingestionInfo: {
            ingestionAddress: 'rtmp://a.rtmp.youtube.com/live2',
            streamName: 'key-own',
          },
        },
        status: { streamStatus: 'inactive' },
      },
    ],
  });
  assert.equal(picked.streamId, 'st_own');
  assert.equal(picked.streamKey, 'key-own');
});

test('youtube.startStream and youtube.stopStream run concurrently without touching TikTok activeStreamId', async () => {
  const sdkCalls = [];
  const state = {
    mediaSdkReady: true,
    activeCanvasId: 'canvas_1',
    canvasWidth: 1920,
    canvasHeight: 1080,
    canvasFps: 60,
    audioChannelMap: new Map([['mic_1', { audioId: 'a1' }]]),
    activeStreamId: 'tt_room_stream_1',
    isStreaming: true,
    youtubeStreamId: null,
    youtubeStreaming: false,
    youtubeBroadcastId: '',
    youtubeWatchUrl: '',
    lastYoutubeStreamError: null,
  };
  let finishedBroadcastId = '';
  const handlers = createYoutubeRpcHandlers({
    buildYoutubeStreamConfig,
    callMediaSdk: async (method, payload) => {
      sdkCalls.push({ method, payload });
      if (method === 'ls_rtmp.IsStreamInProcess') return { isStreaming: true };
      if (method === 'ls_rtmp.GetActiveStatistic') {
        return {
          sendBitrate: 5800,
          videoSendBitrate: 5700,
          totalVideoPackets: 120,
          videoEncFps: 60,
          totalDrops: 0,
        };
      }
      return { ok: true };
    },
    checkAllDynamicVisualsForSizeChanges: async () => {},
    elevateMediaProcessPriorities: () => {},
    ensureCanvasReady: async () => {},
    ensureHeadlessSharedTextureSurface: async () => {},
    enumerateMediaEncoders: async () => ({
      audioEncoders: ['FDK_AAC'],
      videoEncoders: [{ name: 'H264_NVENC_EX', codec: 'h264', hardware: true }],
    }),
    initMediaSdk: async () => {},
    redactYoutubeStreamKey,
    resolveAudioEncoder,
    resolveVideoEncoder,
    state,
    streamEventListeners: new Set(),
    waitForActiveVisualTextures: async () => {},
    youtubeAuth: {
      buildYoutubeAuthStatus: () => ({ loggedIn: true }),
      saveOAuthClient: () => ({ loggedIn: false }),
      startGoogleLogin: async () => ({ loggedIn: true }),
      logoutYoutube: async () => ({ loggedIn: false }),
      prepareYoutubeBroadcast: async () => ({
        broadcastId: 'bc_live_99',
        watchUrl: 'https://www.youtube.com/watch?v=bc_live_99',
        ytStreamId: 'st_99',
        rtmpUrl: 'rtmp://a.rtmp.youtube.com/live2',
        streamKey: 'yt-secret-key-99',
      }),
      finishYoutubeBroadcast: async (bid) => {
        finishedBroadcastId = bid;
        return { finished: true };
      },
    },
  });

  const started = await handlers['youtube.startStream']({
    useGoogleAccount: true,
    title: 'Dual Live Stream',
    privacy: 'unlisted',
    latency: 'low',
    width: 1920,
    height: 1080,
    fps: 60,
    bitrateKbps: 6000,
    audioBitrateKbps: 160,
    confirmTimeoutMs: 4000,
  });

  assert.equal(started.started, true);
  assert.ok(started.streamId.startsWith('yt_'));
  assert.equal(started.broadcastId, 'bc_live_99');
  assert.equal(started.watchUrl, 'https://www.youtube.com/watch?v=bc_live_99');
  // TikTok primary stream state must remain completely untouched
  assert.equal(state.activeStreamId, 'tt_room_stream_1');
  assert.equal(state.isStreaming, true);
  assert.equal(state.youtubeStreaming, true);

  const startCall = sdkCalls.find((c) => c.method === 'ls_rtmp.StartStream');
  assert.ok(startCall);
  assert.equal(startCall.payload.streams[0].streamInfo.type, 1);
  assert.equal(startCall.payload.streams[0].streamInfo.url, 'rtmp://a.rtmp.youtube.com/live2');
  assert.equal(startCall.payload.streams[0].streamInfo.key, 'yt-secret-key-99');

  const stats = await handlers['youtube.getStats']({});
  assert.equal(stats.isStreaming, true);
  assert.equal(stats.rtmp.sendBitrate, 5800);

  const stopped = await handlers['youtube.stopStream']({});
  assert.equal(stopped.stopped, true);
  assert.equal(finishedBroadcastId, 'bc_live_99');
  assert.equal(state.youtubeStreaming, false);
  assert.equal(state.youtubeStreamId, null);
  // TikTok stream still untouched after stopping YouTube
  assert.equal(state.activeStreamId, 'tt_room_stream_1');
  assert.equal(state.isStreaming, true);
});

test('youtubeAuth runtime persists OAuth client config in userDataDir', () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'tsl-yt-auth-'));
  try {
    const rt = createYoutubeAuthRuntime({
      crypto,
      debugBridgeCatch: () => {},
      electron: {},
      fs,
      http,
      https: {},
      path,
      state: {
        youtubeStreaming: false,
        youtubeStreamId: null,
        youtubeBroadcastId: '',
        youtubeWatchUrl: '',
        lastYoutubeStreamError: null,
      },
      userDataDir: tmpDir,
    });

    const before = rt.buildYoutubeAuthStatus();
    assert.equal(before.loggedIn, false);
    assert.equal(before.hasClientConfig, false);

    const saved = rt.saveOAuthClient({
      clientJson: JSON.stringify({
        installed: {
          client_id: '777777-demo.apps.googleusercontent.com',
          client_secret: 'GOCSPX-demo',
        },
      }),
    });
    assert.equal(saved.loggedIn, false);
    assert.equal(saved.hasClientConfig, true);
    assert.match(saved.clientIdPreview, /^777777-dem/);
    assert.ok(fs.existsSync(path.join(tmpDir, 'youtube_auth.json')));
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('buildCanvasTransitionFilterPayload supports Stinger, Luma Wipe, Move, and custom easing', () => {
  assert.equal(buildCanvasTransitionFilterPayload({ kind: 'stinger', filePath: '' }), null);
  const stinger = buildCanvasTransitionFilterPayload({
    kind: 'stinger',
    durationMs: 1800,
    filePath: 'C:/fx/stinger.webm',
    middleProgress: 0.4,
  });
  assert.equal(stinger.canvasFilter.transitionFilter.transitionType, 3);
  assert.equal(stinger.canvasFilter.transitionFilter.durationMs, 1800);
  assert.equal(stinger.canvasFilter.transitionFilter.cartoonTransition.filePath, 'C:/fx/stinger.webm');
  assert.equal(stinger.canvasFilter.transitionFilter.cartoonTransition.middleProgress, 0.4);

  assert.equal(buildCanvasTransitionFilterPayload({ kind: 'luma_wipe', filePath: '' }), null);
  const luma = buildCanvasTransitionFilterPayload({
    kind: 'luma_wipe',
    durationMs: 700,
    filePath: 'C:/fx/wipe.png',
    invert: true,
    softness: 0.25,
    easing: 9,
  });
  assert.equal(luma.canvasFilter.transitionFilter.transitionType, 6);
  assert.equal(luma.canvasFilter.transitionFilter.luminanceWideTransition.invert, true);
  assert.equal(luma.canvasFilter.transitionFilter.luminanceWideTransition.softness, 0.25);
  assert.equal(luma.canvasFilter.transitionFilter.luminanceWideTransition.function, 9);

  const mv = buildCanvasTransitionFilterPayload({
    kind: 'move',
    durationMs: 500,
    direction: 2,
    moveType: 2,
    easing: 24,
  });
  assert.equal(mv.canvasFilter.transitionFilter.transitionType, 7);
  assert.equal(mv.canvasFilter.transitionFilter.moveTransition.moveTransitionInfo.moveType, 2);
  assert.equal(mv.canvasFilter.transitionFilter.moveTransition.moveTransitionInfo.moveInFromDirection, 2);
  assert.equal(mv.canvasFilter.transitionFilter.moveTransition.moveTransitionInfo.moveInFunction, 24);
});
