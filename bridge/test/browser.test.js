'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const { EventEmitter } = require('node:events');
const fs = require('node:fs');
const net = require('node:net');
const os = require('node:os');
const path = require('node:path');
const {
  BLOAT_EXCLUSIONS,
  STREAM_OUTPUT_ACTION,
  STREAM_OUTPUT_CODE,
  DEFAULT_AUDIO_DEVICE_ID,
  isDefaultAudioDeviceId,
  parsePositivePid,
  isSelfStudioWindow,
  filterEnumeratedCaptureWindows,
  mergeCaptureWindows,
  filterEnumeratedAppAudios,
  resolveAudioDeviceForChannel,
  detectDefaultAudioChanges,
  resolveAppAudioTarget,
  normalizeEnumeratedAudioEncoders,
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
  VISUAL_FILTER_TYPE,
  buildVisualFilterPayload,
  normalizeAudioMonitorType,
  normalizeAecOption,
  buildAudioSettingParam,
  buildFavCreateParam,
  buildRecordStreamConfig,
  buildCanvasTransitionFilterPayload,
  shouldUseMediaSdkSceneTransition,
  analyzeBitmapPixels,
  IM_SOCIAL_ACTION,
  IM_MEMBER_ACTION,
  createWebcastImCodec,
  collectOrderedImageUrls,
  selectPreferredImageUrl,
  isSupportedRawAvatarBuffer,
  buildImFetchUrl,
  buildImWebSocketUrl,
  buildRoomChatPayload,
  createProtoCodec,
  dispatchRpcLine,
  verifyPipeHelloLine,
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
  browserFrameArtifactFilenames,
  isManagedBrowserFrameFile,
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
} = require('../app/protocol_core.js');
const createBrowserSourceRuntime = require('../app/runtime/browser_source.js');
const { ensureProtoJsonPathOrSkip } = require('../test_support/helpers.js');

test('validateBrowserSourceUrl accepts http/https overlay links and rejects unsafe schemes', () => {
  assert.equal(
    validateBrowserSourceUrl('https://sociabuzz.com/user/tribe/alert'),
    'https://sociabuzz.com/user/tribe/alert'
  );
  assert.equal(
    validateBrowserSourceUrl('https://saweria.co/overlays/alert?streamKey=abc123'),
    'https://saweria.co/overlays/alert?streamKey=abc123'
  );
  assert.equal(validateBrowserSourceUrl('http://127.0.0.1:8080/overlay'), 'http://127.0.0.1:8080/overlay');
  assert.equal(validateBrowserSourceUrl('file:///C:/Windows/win.ini'), null);
  assert.equal(validateBrowserSourceUrl('javascript:alert(1)'), null);
  assert.equal(validateBrowserSourceUrl(''), null);
});

test('normalizeConsoleMessageArgs handles legacy positional and modern Electron event shapes', () => {
  const legacy = normalizeConsoleMessageArgs({}, 2, 'Ably reconnecting', 42, 'https://sociabuzz.com/app.js');
  assert.deepEqual(legacy, {
    level: 'warn',
    message: 'Ably reconnecting',
    line: 42,
    sourceId: 'https://sociabuzz.com/app.js',
  });

  const legacyErr = normalizeConsoleMessageArgs({}, 3, 'Uncaught ReferenceError', 0, '');
  assert.deepEqual(legacyErr, {
    level: 'error',
    message: 'Uncaught ReferenceError',
    line: 0,
    sourceId: '',
  });

  const modern = normalizeConsoleMessageArgs({
    level: 'warning',
    message: 'hidden, suara baru ikut muted.',
    lineNumber: 128,
    sourceId: 'https://sociabuzz.com/pro/tribe/alert1/v3',
  });
  assert.deepEqual(modern, {
    level: 'warn',
    message: 'hidden, suara baru ikut muted.',
    line: 128,
    sourceId: 'https://sociabuzz.com/pro/tribe/alert1/v3',
  });

  const modernLineAlias = normalizeConsoleMessageArgs({
    level: 'info',
    message: 'connected',
    line: 7,
    sourceId: 'widget.js',
  });
  assert.deepEqual(modernLineAlias, {
    level: 'info',
    message: 'connected',
    line: 7,
    sourceId: 'widget.js',
  });
});

test('truncateDebugLogBuffer returns null under limit and keeps tail with marker over limit', () => {
  const small = Buffer.from('line1\nline2\n', 'utf8');
  assert.equal(truncateDebugLogBuffer(small, 1024, 256), null);

  const lines = [];
  for (let i = 0; i < 100; i += 1) {
    lines.push(`entry-${String(i).padStart(3, '0')}: payload-data-here`);
  }
  const big = Buffer.from(lines.join('\n') + '\n', 'utf8');
  const trimmed = truncateDebugLogBuffer(big, 512, 200);
  assert.ok(Buffer.isBuffer(trimmed));
  assert.ok(trimmed.length <= 512);
  const text = trimmed.toString('utf8');
  assert.ok(text.startsWith('[log truncated]\n'));
  assert.ok(text.includes('entry-099: payload-data-here'));
  assert.ok(!text.includes('entry-000: payload-data-here'));
});

test('buildBrowserVisibilityOverrideScript overrides visibilityState, hidden, and hasFocus', () => {
  const script = buildBrowserVisibilityOverrideScript();
  assert.ok(script.includes("'visible'"));
  assert.ok(script.includes('visibilitychange'));
  assert.ok(script.includes('hasFocus'));
});

test('sanitizeBrowserLayerId matches exact Rust sanitize_browser_layer_id vectors', () => {
  // Identical vectors are asserted in `crates/studio-app/src/obs_model/mod.rs`.
  const cases = [
    ['browser_1797001119943_1', 'browser_1797001119943_1'],
    ['my-overlay_01', 'my-overlay_01'],
    ['layer with spaces', 'layer_with_spaces'],
    ['héllo 世界 🚀 123', 'h_llo______123'],
    ['', 'browser'],
    ['   ', '___'],
    ['../evil/path?a=1&b=2', '___evil_path_a_1_b_2'],
    [
      'abcdefghijklmnopqrstuvwxyz0123456789_ABCDEFGHIJKLMNOPQRST',
      'abcdefghijklmnopqrstuvwxyz0123456789_ABCDEFGHIJK',
    ],
    ['🔥'.repeat(52), '_'.repeat(48)],
  ];
  for (const [input, expected] of cases) {
    assert.equal(sanitizeBrowserLayerId(input), expected, `mismatch for input ${JSON.stringify(input)}`);
  }
});

test('clampBrowserSourceDimensions supports 1080x1920 portrait and enforces bounds', () => {
  assert.deepEqual(clampBrowserSourceDimensions(1080, 1920), { width: 1080, height: 1920 });
  assert.deepEqual(clampBrowserSourceDimensions(1920, 1920), { width: 1920, height: 1920 });
  assert.deepEqual(clampBrowserSourceDimensions(50, 40), { width: 160, height: 90 });
  assert.deepEqual(clampBrowserSourceDimensions(3840, 2160), { width: 1920, height: 1920 });
  assert.deepEqual(clampBrowserSourceDimensions(0, 0), { width: 800, height: 600 });
});

test('buildSceneLayerSignature changes when browser payload.url changes even if sourceKey is unchanged', () => {
  const base = {
    id: 'browser_1',
    kind: 'browser',
    sourceKey: 'https://sociabuzz.com/initial',
    sourceWidth: 1080,
    sourceHeight: 1920,
    cameraFps: 20,
    payload: { url: 'https://sociabuzz.com/initial', muted: false, customCss: '' },
  };
  const updatedPayloadUrl = {
    ...base,
    payload: { url: 'https://sociabuzz.com/updated', muted: false, customCss: '' },
  };
  assert.notEqual(buildSceneLayerSignature(base), buildSceneLayerSignature(updatedPayloadUrl));
});

test('deleteBrowserFrameFiles and cleanupStaleBrowserFrameFiles only delete managed browser frame files', () => {
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-bframes-'));
  try {
    const frameDir = path.join(tmpRoot, 'browser_frames');
    const outsideFile = path.join(tmpRoot, 'keep_me.txt');
    fs.mkdirSync(frameDir, { recursive: true });
    fs.writeFileSync(outsideFile, 'do not touch');

    const expectedNames = browserFrameArtifactFilenames('browser_1');
    assert.deepEqual(expectedNames, [
      'browser_browser_1_0.png',
      'browser_browser_1_1.png',
      'browser_browser_1_latest.png',
      'browser_browser_1_latest.png.tmp',
      'browser_browser_1_debug.log',
    ]);
    for (const name of expectedNames) {
      fs.writeFileSync(path.join(frameDir, name), 'x');
    }
    fs.writeFileSync(path.join(frameDir, 'browser_other_latest.png'), 'keep');
    fs.writeFileSync(path.join(frameDir, 'unrelated.png'), 'keep');

    const removed = deleteBrowserFrameFiles(frameDir, 'browser_1');
    assert.equal(removed.length, 5);
    for (const name of expectedNames) {
      assert.equal(fs.existsSync(path.join(frameDir, name)), false);
    }
    assert.equal(fs.existsSync(path.join(frameDir, 'browser_other_latest.png')), true);
    assert.equal(fs.existsSync(path.join(frameDir, 'unrelated.png')), true);

    // Age sweep (>7 days): deletes stale managed file, keeps fresh managed file and unrelated files
    const staleManaged = path.join(frameDir, 'browser_old_debug.log');
    const freshManaged = path.join(frameDir, 'browser_other_latest.png');
    const staleUnrelated = path.join(frameDir, 'unrelated.png');
    fs.writeFileSync(staleManaged, 'old log');
    const nowMs = Date.now();
    const tenDaysAgo = new Date(nowMs - 10 * 24 * 60 * 60 * 1000);
    fs.utimesSync(staleManaged, tenDaysAgo, tenDaysAgo);
    fs.utimesSync(staleUnrelated, tenDaysAgo, tenDaysAgo);
    assert.equal(isManagedBrowserFrameFile('browser_old_debug.log'), true);
    assert.equal(isManagedBrowserFrameFile('unrelated.png'), false);

    const sweep = cleanupStaleBrowserFrameFiles(frameDir, nowMs);
    assert.deepEqual(sweep.deleted, ['browser_old_debug.log']);
    assert.equal(fs.existsSync(staleManaged), false);
    assert.equal(fs.existsSync(freshManaged), true);
    assert.equal(fs.existsSync(staleUnrelated), true);
    assert.equal(fs.existsSync(outsideFile), true);
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
});

test('sanitizeBrowserUserAgent removes Electron and app tokens while preserving real Chrome version', () => {
  const spaced =
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) TikTok LIVE Studio/1.41.2 Chrome/118.0.5993.159 Electron/27.3.11 Safari/537.36';
  assert.equal(
    sanitizeBrowserUserAgent(spaced, 'TikTok LIVE Studio'),
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/118.0.5993.159 Safari/537.36'
  );

  const compact =
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) TikTokLIVEStudio/1.41.2 Chrome/120.0.6099.291 Electron/28.2.5 Safari/537.36';
  assert.equal(
    sanitizeBrowserUserAgent(compact, 'TikTok LIVE Studio'),
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.6099.291 Safari/537.36'
  );

  const customApp =
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 MyCustomApp/2.0.0 Chrome/124.0.0.0 Electron/30.0.1 Safari/537.36';
  assert.equal(
    sanitizeBrowserUserAgent(customApp, 'MyCustomApp'),
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/124.0.0.0 Safari/537.36'
  );

  assert.equal(sanitizeBrowserUserAgent(''), '');
});

test('isSolidOpaqueWhiteBgra detects full opaque white flash frames and allows transparent or colored overlays', () => {
  const w = 64;
  const h = 48;
  const solidWhite = Buffer.alloc(w * h * 4, 255);
  assert.equal(isSolidOpaqueWhiteBgra(solidWhite, w, h), true);

  const transparent = Buffer.alloc(w * h * 4, 0);
  assert.equal(isSolidOpaqueWhiteBgra(transparent, w, h), false);

  const alertCard = Buffer.alloc(w * h * 4, 0);
  for (let y = 8; y < 40; y += 1) {
    for (let x = 8; x < 56; x += 1) {
      const idx = (y * w + x) * 4;
      alertCard[idx] = 40;
      alertCard[idx + 1] = 220;
      alertCard[idx + 2] = 60;
      alertCard[idx + 3] = 255;
    }
  }
  assert.equal(isSolidOpaqueWhiteBgra(alertCard, w, h), false);
});

test('redactUrl strips query strings, fragments, and credentials while blocking non-http navigation', () => {
  assert.equal(
    redactUrl('https://saweria.co/overlays/alert?streamKey=secret123&color=red#top'),
    'https://saweria.co/overlays/alert'
  );
  assert.equal(
    redactUrl('https://user:pass@sociabuzz.com/pro/tribe/alert1/v3/6995691430?gifActive=1#hash'),
    'https://sociabuzz.com/pro/tribe/alert1/v3/6995691430'
  );
  assert.equal(
    redactUrl('http://127.0.0.1:8080/widget?token=abc'),
    'http://127.0.0.1:8080/widget'
  );
  assert.equal(redactUrl('file:///C:/Users/secret/key.txt?x=1'), 'file:[redacted]');
  assert.equal(redactUrl('javascript:alert(1)'), 'javascript:[redacted]');
  assert.equal(redactUrl('not a url?secret=1'), '[invalid-url]');
  assert.equal(redactUrl(''), '');

  assert.equal(
    redactInlineUrls(
      'Failed loading https://saweria.co/api?streamKey=SUPERSECRET and http://127.0.0.1:3000/a#frag!'
    ),
    'Failed loading https://saweria.co/api and http://127.0.0.1:3000/a'
  );

  assert.equal(isAllowedBrowserNavigationUrl('https://www.youtube.com/embed/abc?enablejsapi=1'), true);
  assert.equal(isAllowedBrowserNavigationUrl('http://127.0.0.1:8080/overlay'), true);
  assert.equal(isAllowedBrowserNavigationUrl('file:///C:/Windows/win.ini'), false);
  assert.equal(isAllowedBrowserNavigationUrl('javascript:void(0)'), false);
  assert.equal(isAllowedBrowserNavigationUrl('ms-msdt:/id'), false);
});

test('createBrowserSourceRuntime executes dom-ready, did-finish-load, subframe, paint, and shutdown cleanly', async () => {
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-browser-runtime-'));
  try {
    let shuttingDownFlag = false;
    const sdkCalls = [];
    const events = [];
    const createdWindows = [];

    class MockBrowserWindow {
      constructor(opts) {
        this.opts = opts;
        this.destroyed = false;
        this.loadedUrl = '';
        this.startPaintingCount = 0;
        this.insertedCss = [];
        this.execScripts = [];
        const wc = new EventEmitter();
        wc.session = {
          getUserAgent: () =>
            'Mozilla/5.0 Chrome/120.0.0.0 Electron/28.0.0 TikTok LIVE Studio/1.41.2 Safari/537.36',
        };
        wc.setBackgroundThrottling = () => {};
        wc.setWindowOpenHandler = (fn) => {
          this.windowOpenHandler = fn;
        };
        wc.getUserAgent = () => wc.session.getUserAgent();
        wc.setUserAgent = (ua) => {
          this.userAgent = ua;
        };
        wc.setFrameRate = (fps) => {
          this.frameRate = fps;
        };
        wc.setAudioMuted = (muted) => {
          this.muted = muted;
        };
        wc.startPainting = () => {
          this.startPaintingCount += 1;
        };
        wc.executeJavaScript = async (code) => {
          this.execScripts.push(code);
          return { before: 'visible', after: 'visible', hidden: false, hasFocus: true };
        };
        wc.insertCSS = async (css) => {
          this.insertedCss.push(css);
        };
        wc.getURL = () => this.loadedUrl;
        wc.capturePage = async () => ({
          isEmpty: () => false,
          getSize: () => ({ width: 32, height: 32 }),
          toBitmap: () => Buffer.alloc(32 * 32 * 4, 255), // initial solid white flash -> should be skipped
          toPNG: () => Buffer.from('WHITE_SHOULD_SKIP'),
        });
        this.webContents = wc;
        createdWindows.push(this);
      }
      isDestroyed() {
        return this.destroyed;
      }
      destroy() {
        this.destroyed = true;
      }
      async loadURL(url) {
        this.loadedUrl = url;
      }
    }

    const subframeScripts = [];
    const webFrameMain = {
      fromId: () => ({
        url: 'https://www.youtube.com/embed/abc?token=topsecret',
        isDestroyed: () => false,
        executeJavaScript: async (code) => {
          subframeScripts.push(code);
          return { before: 'hidden', after: 'visible', hidden: false, hasFocus: true };
        },
      }),
    };

    const state = { browserWindows: new Map() };
    const runtime = createBrowserSourceRuntime({
      BROWSER_DEBUG_LOG_KEEP_BYTES,
      BROWSER_DEBUG_LOG_MAX_BYTES,
      BROWSER_PREVIEW_MIN_INTERVAL_MS: 0,
      BROWSER_SOURCE_PARTITION: 'persist:browser-sources',
      BrowserWindow: MockBrowserWindow,
      app: { getName: () => 'TikTok LIVE Studio' },
      appDir: path.join(__dirname, '..', 'app'),
      buildBrowserVisibilityOverrideScript,
      buildVisualUniAttrFromLayer: () => ({}),
      callMediaSdk: async (method, params) => {
        sdkCalls.push({ method, params });
        if (method === 'ls_image.Create') return { visualId: 'vis_browser_1' };
        return { ok: true };
      },
      clampBrowserSourceDimensions,
      deleteBrowserFrameFiles,
      fs,
      isAllowedBrowserNavigationUrl,
      isShuttingDown: () => shuttingDownFlag,
      isSolidOpaqueWhiteBgra,
      normalizeConsoleMessageArgs,
      path,
      redactInlineUrls,
      redactUrl,
      sanitizeBrowserLayerId,
      sanitizeBrowserUserAgent,
      sendEvent: (name, data) => events.push({ name, data }),
      session: {},
      state,
      truncateDebugLogBuffer,
      userDataDir: tmpRoot,
      validateBrowserSourceUrl,
      webFrameMain,
    });

    const created = await runtime.createBrowserVisualLayer(
      { id: 'browser_test_1', sourceWidth: 800, sourceHeight: 600, cameraFps: 20 },
      { url: 'https://sociabuzz.com/pro/tribe/alert1/v3/12345?secret=tok#frag', muted: false, customCss: '' },
      1920,
      1080,
      60
    );
    assert.equal(created.visualId, 'vis_browser_1');
    assert.equal(createdWindows.length, 1);
    const win = createdWindows[0];
    assert.equal(win.opts.webPreferences.sandbox, true);
    assert.equal(win.opts.webPreferences.contextIsolation, true);
    assert.equal(win.opts.webPreferences.nodeIntegration, false);
    assert.equal(win.opts.webPreferences.partition, 'persist:browser-sources');

    win.webContents.emit('dom-ready');
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(win.startPaintingCount, 1);

    win.webContents.emit('did-frame-finish-load', {}, false, 1, 2);
    win.webContents.emit('did-finish-load');
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(subframeScripts.length, 1);
    // Initial solid-white capturePage frame should have been skipped (no SetFile yet)
    assert.equal(sdkCalls.filter((c) => c.method === 'ls_image.SetFile').length, 0);

    // Emit a real non-white overlay paint frame
    const alertPng = Buffer.from('FAKE_OVERLAY_PNG_PAYLOAD');
    const transparentBgra = Buffer.alloc(32 * 32 * 4, 0);
    win.webContents.emit('paint', {}, {}, {
      isEmpty: () => false,
      getSize: () => ({ width: 32, height: 32 }),
      toBitmap: () => transparentBgra,
      toPNG: () => alertPng,
    });
    await new Promise((r) => setTimeout(r, 20));

    const setFileCallsBeforeShutdown = sdkCalls.filter((c) => c.method === 'ls_image.SetFile').length;
    assert.equal(setFileCallsBeforeShutdown, 1);
    const latestPath = path.join(tmpRoot, 'browser_frames', 'browser_browser_test_1_latest.png');
    assert.deepEqual(fs.readFileSync(latestPath), alertPng);

    // Debug log must redact query strings & fragments on both main URL and subframe URL
    const debugLogPath = path.join(tmpRoot, 'browser_frames', 'browser_browser_test_1_debug.log');
    const debugLog = fs.readFileSync(debugLogPath, 'utf8');
    assert.equal(debugLog.includes('secret=tok'), false);
    assert.equal(debugLog.includes('token=topsecret'), false);
    assert.equal(debugLog.includes('skipped initial solid-white flash'), true);
    assert.equal(debugLog.includes('paint #1 32x32'), true);

    // Once shuttingDown flips true, all callbacks must cleanly no-op without throwing
    shuttingDownFlag = true;
    win.webContents.emit('did-frame-finish-load', {}, false, 1, 2);
    win.webContents.emit('did-finish-load');
    win.webContents.emit('paint', {}, {}, {
      isEmpty: () => false,
      getSize: () => ({ width: 32, height: 32 }),
      toBitmap: () => transparentBgra,
      toPNG: () => Buffer.from('AFTER_SHUTDOWN_SHOULD_NOT_WRITE'),
    });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(
      sdkCalls.filter((c) => c.method === 'ls_image.SetFile').length,
      setFileCallsBeforeShutdown
    );

    runtime.destroyBrowserSource('browser_test_1', { deleteFiles: true });
    assert.equal(fs.existsSync(latestPath), false);
    assert.equal(fs.existsSync(debugLogPath), false);
    assert.deepEqual(
      events.filter((e) => e.name === 'browser.status').map((e) => e.data.state),
      ['loading', 'closed']
    );
    assert.equal(events.filter((e) => e.name === 'bridge.warn').length, 0);
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
});

test('shouldSkipStSurfaceRetry enforces cooldown for repeated headless STService timeouts', () => {
  const t0 = 1_700_000_000_000;
  assert.equal(shouldSkipStSurfaceRetry('', 0, '1:1920x1080', t0), false);
  assert.equal(shouldSkipStSurfaceRetry('1:1920x1080', t0, '1:1920x1080', t0 + 1000), true);
  assert.equal(
    shouldSkipStSurfaceRetry('1:1920x1080', t0, '1:1920x1080', t0 + ST_SURFACE_RETRY_COOLDOWN_MS - 1),
    true
  );
  assert.equal(
    shouldSkipStSurfaceRetry('1:1920x1080', t0, '1:1920x1080', t0 + ST_SURFACE_RETRY_COOLDOWN_MS),
    false
  );
  // Different canvas resolution or previewId must still attempt once
  assert.equal(shouldSkipStSurfaceRetry('1:1920x1080', t0, '1:1080x1920', t0 + 1000), false);
  assert.equal(shouldSkipStSurfaceRetry('1:1920x1080', t0, '2:1920x1080', t0 + 1000), false);
});

test('pure protocol payload builders execute without main-bundle.js (catches missing cross-module helpers)', () => {
  const audioParam = buildAudioSettingParam({
    volume: 1.5,
    muted: false,
    syncOffsetMs: 120,
    mono: true,
    balance: -0.25,
    monitorType: 2,
  });
  assert.equal(audioParam.volume, 1.5);
  assert.equal(audioParam.balanceing, -0.25);
  assert.equal(audioParam.syncOffset, 120);
  assert.equal(audioParam.downMixMono, true);

  const fav = buildFavCreateParam({ mediaPath: 'C:\\video.mp4', mediaVolume: 0.8, mediaLoop: true });
  assert.equal(fav.materialParam.path, 'C:\\video.mp4');
  assert.equal(fav.audioSetting.volume, 0.8);

  const rec = buildRecordStreamConfig({
    streamId: 'rec_1',
    outputPath: 'C:\\out.mp4',
    width: 1920,
    height: 1080,
  });
  assert.equal(rec.streamConfig.streamId, 'rec_1');

  const flt = buildVisualFilterPayload({ kind: 'chroma_key', similarity: 40, opacity: 90 });
  assert.ok(flt && flt.filterType === VISUAL_FILTER_TYPE.VISUAL_FILTER_CHROMA_KEY);

  const tr = buildCanvasTransitionFilterPayload({ kind: 'fade', durationMs: 300 });
  assert.ok(tr && typeof tr === 'object');
});

test('all bridge/app JS modules have zero undeclared cross-module symbol references', () => {
  const appDir = path.join(__dirname, '..', 'app');
  const jsFiles = [];
  const walk = (d) => {
    for (const ent of fs.readdirSync(d, { withFileTypes: true })) {
      if (ent.name === 'node_modules') continue;
      const full = path.join(d, ent.name);
      if (ent.isDirectory()) walk(full);
      else if (ent.name.endsWith('.js') && ent.name !== 'browser_source_preload.js') {
        jsFiles.push(full);
      }
    }
  };
  walk(appDir);

  const stripNonCode = (src) => {
    let out = '';
    for (let i = 0; i < src.length; ) {
      const c = src[i];
      const next = src[i + 1];
      if (c === '/' && next === '/') {
        while (i < src.length && src[i] !== '\n') { out += ' '; i += 1; }
        continue;
      }
      if (c === '/' && next === '*') {
        out += '  '; i += 2;
        while (i < src.length && !(src[i] === '*' && src[i + 1] === '/')) {
          out += src[i] === '\n' ? '\n' : ' '; i += 1;
        }
        if (i < src.length) { out += '  '; i += 2; }
        continue;
      }
      if (c === "'" || c === '"') {
        const q = c; out += ' '; i += 1;
        while (i < src.length && src[i] !== q) {
          if (src[i] === '\\') { out += '  '; i += 2; continue; }
          out += src[i] === '\n' ? '\n' : ' '; i += 1;
        }
        if (i < src.length) { out += ' '; i += 1; }
        continue;
      }
      if (c === '`') {
        out += ' '; i += 1;
        while (i < src.length && src[i] !== '`') {
          if (src[i] === '\\') { out += '  '; i += 2; continue; }
          if (src[i] === '$' && src[i + 1] === '{') {
            out += '  '; i += 2;
            let depth = 1;
            while (i < src.length && depth > 0) {
              if (src[i] === '{') depth += 1;
              else if (src[i] === '}') {
                depth -= 1;
                if (depth === 0) { out += ' '; i += 1; break; }
              }
              if (src[i] === "'" || src[i] === '"') {
                const q2 = src[i]; out += ' '; i += 1;
                while (i < src.length && src[i] !== q2) {
                  if (src[i] === '\\') { out += '  '; i += 2; continue; }
                  out += src[i] === '\n' ? '\n' : ' '; i += 1;
                }
                if (i < src.length) { out += ' '; i += 1; }
                continue;
              }
              out += src[i]; i += 1;
            }
            continue;
          }
          out += src[i] === '\n' ? '\n' : ' '; i += 1;
        }
        if (i < src.length) { out += ' '; i += 1; }
        continue;
      }
      if (c === '/' && next !== '/' && next !== '*') {
        const prevTrim = out.trimEnd();
        const prevCh = prevTrim[prevTrim.length - 1] || '';
        const prevWordM = prevTrim.match(/([A-Za-z_$][A-Za-z0-9_$]*)$/);
        const prevWord = prevWordM ? prevWordM[1] : '';
        if (
          !prevCh ||
          '(=,[!&|?:;{}\n'.includes(prevCh) ||
          ['return', 'case', 'throw', 'typeof', 'void', 'in', 'of', 'new', 'else', 'do'].includes(prevWord)
        ) {
          out += ' '; i += 1;
          let inClass = false;
          while (i < src.length && (inClass || src[i] !== '/')) {
            if (src[i] === '\\') { out += '  '; i += 2; continue; }
            if (src[i] === '[') inClass = true;
            else if (src[i] === ']') inClass = false;
            if (src[i] === '\n') break;
            out += ' '; i += 1;
          }
          if (i < src.length && src[i] === '/') { out += ' '; i += 1; }
          while (i < src.length && /[a-z]/i.test(src[i])) { out += ' '; i += 1; }
          continue;
        }
      }
      out += c; i += 1;
    }
    return out;
  };

  const collectLocalDecls = (code) => {
    const decl = new Set();
    for (const m of code.matchAll(/\b(?:function\*?|class|const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)/g)) {
      decl.add(m[1]);
    }
    for (const m of code.matchAll(/\b(?:const|let|var)\s*\{([\s\S]*?)\}\s*=/g)) {
      for (const part of m[1].split(',')) {
        const name = part.split('=')[0].trim().split(':').pop().trim().replace(/^\.\.\./, '');
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) decl.add(name);
      }
    }
    for (const m of code.matchAll(/\b(?:const|let|var)\s*\[([\s\S]*?)\]\s*=/g)) {
      for (const part of m[1].split(',')) {
        const name = part.split('=')[0].trim().replace(/^\.\.\./, '');
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) decl.add(name);
      }
    }
    for (const m of code.matchAll(/(?:function\s*\w*\s*|catch\s*|\b[A-Za-z_$][A-Za-z0-9_$]*\s*)\(([^()]*)\)\s*\{/g)) {
      for (const id of m[1].matchAll(/[A-Za-z_$][A-Za-z0-9_$]*/g)) decl.add(id[0]);
    }
    for (const m of code.matchAll(/function\s*\w*\s*\(\s*\{([\s\S]*?)\}\s*=\s*\{\}\s*\)/g)) {
      for (const part of m[1].split(',')) {
        const name = part.split('=')[0].trim().split(':').pop().trim().replace(/^\.\.\./, '');
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) decl.add(name);
      }
    }
    for (const m of code.matchAll(/\(([^()]*)\)\s*=>/g)) {
      for (const id of m[1].matchAll(/[A-Za-z_$][A-Za-z0-9_$]*/g)) decl.add(id[0]);
    }
    for (const m of code.matchAll(/\b([A-Za-z_$][A-Za-z0-9_$]*)\s*=>/g)) decl.add(m[1]);
    for (const m of code.matchAll(/\bfor\s*\(\s*(?:const|let|var)\s+([^;()]+?)\s+(?:of|in)\b/g)) {
      for (const id of m[1].matchAll(/[A-Za-z_$][A-Za-z0-9_$]*/g)) decl.add(id[0]);
    }
    return decl;
  };

  // Collect every top-level function/const/let symbol defined across all bridge/app modules
  const repoCrossSymbols = new Set();
  const parsedFiles = jsFiles.map((full) => {
    const rel = path.relative(appDir, full);
    const code = stripNonCode(fs.readFileSync(full, 'utf8'));
    const decl = collectLocalDecls(code);
    for (const m of code.matchAll(/^(?:\s{0,2})(?:async\s+function|function|const|let)\s+([A-Za-z_$][A-Za-z0-9_$]*)/gm)) {
      if (m[1].length >= 3) repoCrossSymbols.add(m[1]);
    }
    return { rel, code, decl };
  });

  // Always include key Node/Electron/bridge symbols that must be imported or injected via ctx
  for (const s of [
    'fs', 'http', 'https', 'net', 'tls', 'os', 'path', 'crypto', 'execFile',
    'electron', 'app', 'session', 'BrowserWindow', 'nativeImage', 'webFrameMain',
    'shuttingDown', 'userDataDir', 'state', 'clampFinite',
  ]) {
    repoCrossSymbols.add(s);
  }

  for (const { rel, code, decl } of parsedFiles) {
    const missing = [];
    for (const sym of repoCrossSymbols) {
      if (decl.has(sym)) continue;
      const re = new RegExp(`(?<![.\\w$])${sym}\\b(?!\\s*:)`, 'g');
      let m;
      while ((m = re.exec(code)) !== null) {
        // Skip object method declarations like `sym(...) {`
        const after = code.slice(m.index + sym.length, m.index + sym.length + 40).trimStart();
        const before = code.slice(Math.max(0, m.index - 10), m.index).trimEnd();
        const prevCh = before[before.length - 1] || '';
        if (/^\([^()]*\)\s*\{/.test(after) && (prevCh === '{' || prevCh === ',' || prevCh === '}')) {
          continue;
        }
        missing.push(sym);
        break;
      }
    }
    assert.deepEqual(missing, [], `${rel} references cross-module symbols without declaring/importing them`);
  }
});

test('bridge.js passes every ctx key required by runtime/* and rpc/* with no undeclared bridge globals', () => {
  const appDir = path.join(__dirname, '..', 'app');
  const bridgeSrc = fs.readFileSync(path.join(appDir, 'bridge.js'), 'utf8');

  const extractCtxKeys = (src) => {
    const m = src.match(/const\s*\{([\s\S]*?)\}\s*=\s*ctx;/);
    return m ? m[1].split(',').map((s) => s.split(':')[0].trim()).filter(Boolean) : [];
  };

  const extractPassedKeys = (fnOrVarRegex) => {
    const m = bridgeSrc.match(fnOrVarRegex);
    assert.ok(m, `Expected wiring block matching ${fnOrVarRegex} in bridge.js`);
    return new Set(
      m[1]
        .split('\n')
        .map((line) => line.replace(/\/\/.*$/, '').trim())
        .filter(Boolean)
        .map((line) => line.split(':')[0].replace(/,$/, '').trim())
        .filter(Boolean)
    );
  };

  const runtimeChecks = [
    ['runtime/net_auth.js', /createNetAuthRuntime\(\{([\s\S]*?)\}\);/],
    ['runtime/live_im.js', /createLiveImRuntime\(\{([\s\S]*?)\}\);/],
    ['runtime/browser_source.js', /createBrowserSourceRuntime\(\{([\s\S]*?)\}\);/],
  ];
  for (const [rel, re] of runtimeChecks) {
    const src = fs.readFileSync(path.join(appDir, rel), 'utf8');
    const passed = extractPassedKeys(re);
    const missing = extractCtxKeys(src).filter((k) => !passed.has(k));
    assert.deepEqual(missing, [], `${rel} missing ctx keys from bridge.js`);
  }

  const rpcPassed = extractPassedKeys(/const rpcCtx = \{([\s\S]*?)\};/);
  for (const f of fs.readdirSync(path.join(appDir, 'rpc'))) {
    if (!f.endsWith('.js')) continue;
    const src = fs.readFileSync(path.join(appDir, 'rpc', f), 'utf8');
    const missing = extractCtxKeys(src).filter((k) => !rpcPassed.has(k));
    assert.deepEqual(missing, [], `rpc/${f} missing ctx keys from bridge.js rpcCtx`);
  }

  // Guard against bridge.js module-level bindings accidentally referenced without ctx injection
  const guardedBridgeSymbols = [
    'shuttingDown',
    'net',
    'tls',
    'fs',
    'http',
    'https',
    'os',
    'path',
    'crypto',
    'execFile',
    'electron',
    'app',
    'session',
    'BrowserWindow',
    'nativeImage',
    'webFrameMain',
    'userDataDir',
    'appDir',
    'state',
    'mediaClient',
    'protoCodec',
    'sendEvent',
    'debugBridgeCatch',
    'callMediaSdk',
    'destroyBrowserSource',
    'destroyAllBrowserSources',
    'createBrowserVisualLayer',
  ];
  const moduleFiles = [
    'runtime/net_auth.js',
    'runtime/live_im.js',
    'runtime/browser_source.js',
    ...fs
      .readdirSync(path.join(appDir, 'rpc'))
      .filter((f) => f.endsWith('.js'))
      .map((f) => `rpc/${f}`),
  ];
  for (const rel of moduleFiles) {
    const src = fs.readFileSync(path.join(appDir, rel), 'utf8');
    const stripped = src
      .replace(/\/\*[\s\S]*?\*\//g, ' ')
      .replace(/\/\/[^\n]*/g, ' ')
      .replace(/'(?:\\.|[^'\\])*'/g, "''")
      .replace(/"(?:\\.|[^"\\])*"/g, '""')
      .replace(/`(?:\\.|[^`\\])*`/g, '``');
    const declared = new Set(extractCtxKeys(src));
    for (const m of stripped.matchAll(
      /\b(?:const|let|var|async\s+function|function)\s+([A-Za-z_$][A-Za-z0-9_$]*)/g
    )) {
      declared.add(m[1]);
    }
    for (const m of stripped.matchAll(/const\s*\{([^{}]+)\}\s*=\s*require\(/g)) {
      for (const part of m[1].split(',')) {
        const k = part.split(':').pop().trim().split('=')[0].trim();
        if (k) declared.add(k);
      }
    }
    const leaked = [];
    for (const sym of guardedBridgeSymbols) {
      if (declared.has(sym)) continue;
      const re = new RegExp(`(?<![.\\w$])${sym}\\b(?!\\s*:)`, 'g');
      if (re.test(stripped)) {
        leaked.push(sym);
      }
    }
    assert.deepEqual(leaked, [], `${rel} references bridge.js symbols without ctx injection`);
  }
});
