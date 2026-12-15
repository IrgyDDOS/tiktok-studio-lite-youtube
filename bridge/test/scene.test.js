'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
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
  resolveMonitorParamForLayer,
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
  buildCameraCreateParam,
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
  createMediaSdkInitializer,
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
  truncateDebugLogBuffer,
  buildBrowserVisibilityOverrideScript,
  orderVisualIdsTopToBottom,
} = require('../app/protocol_core.js');
const { ensureProtoJsonPathOrSkip } = require('../test_support/helpers.js');

test('device scan and scene sync share one native initialization and can recover from a failed start', async () => {
  let attempts = 0;
  let release;
  const starting = new Promise(resolve => { release = resolve; });
  const init = createMediaSdkInitializer(async () => {
    const n = ++attempts;
    await starting;
    if (n === 1) throw new Error('MediaSDK dispatch failed for ls_config.Initialize');
    return { ready: true, pid: 123 };
  });
  const scan = init();
  const scene = init({width: 1280, height: 720});
  release();
  await Promise.all([assert.rejects(scan, /dispatch failed/),assert.rejects(scene, /dispatch failed/)]);
  assert.equal(attempts, 1);
  const [nextScan, nextScene] = await Promise.all([init(), init()]);
  assert.equal(attempts, 2);
  assert.equal(nextScan.pid, 123);
  assert.deepEqual(nextScene, nextScan);
});

test('display 2 is not silently rebound to display 1 on reorder or disconnect', () => {
  const a = { did: 'primary', index: 1 }, b = { did: 'secondary', index: 0 };
  const saved = { did: 'SECONDARY', index: 1 };
  assert.equal(resolveMonitorParamForLayer(saved, [a,b]), b);
  assert.equal(resolveMonitorParamForLayer({index:0}, [a,b]), b);
  assert.throws(() => resolveMonitorParamForLayer(saved, [a]), /display unavailable/);
  assert.throws(() => resolveMonitorParamForLayer(saved, []), /display unavailable/);
});
test('camera selects a supported mode without inventing a frame rate', () => {
  const hd = { size: { x: 1280, y: 720 }, format: 13, rate: 29.97 };
  const slow = { size: { x: 1920, y: 1080 }, format: 6, rate: 5 };
  const layer = { sourceWidth: 1920, sourceHeight: 1080, cameraFps: 60 };
  assert.deepEqual(buildCameraCreateParam(layer, [slow, hd]).videoCapFormat, hd);
  assert.throws(() => buildCameraCreateParam(layer, []), /No usable video format/);
});

test('ls_camera.Create preserves the selected DirectShow device and negotiated video format on the wire', (t) => {
  const proto = ensureProtoJsonPathOrSkip(t);
  if (!proto) return;
  const codec = createProtoCodec(proto);
  const device = { id: 'cam_01', name: 'USB Video' };
  const layer = { payload: device, sourceWidth: 1280, sourceHeight: 720, cameraFps: 30 };
  const mode = { size: { x: 1280, y: 720 }, format: 13, minRate: 15, maxRate: 60 };
  const createParam = buildCameraCreateParam(layer, [mode]);
  const { serializedData } = codec.encodeRpcCall('ls_camera.Create', 'test', { createParam });
  const req = codec.root.lookupType('ls_camera.Create.Request').decode(serializedData);
  assert.equal(req.createParam.videoDevice.id, device.id);
  assert.equal(req.createParam.videoCapFormat.format, 13);
  assert.equal(req.createParam.videoCapFormat.size.x, 1280);
  assert.equal(req.createParam.videoCapFormat.size.y, 720);
  assert.equal(req.createParam.videoCapFormat.rate, 30);
});
test('camera mode changes reopen the device, canvas movement does not', () => {
  const base = { kind: 'camera', sourceKey: 'cam_front', sourceWidth: 1280, sourceHeight: 720, cameraFps: 30 };
  const sig = buildSceneLayerSignature(base);
  assert.notEqual(sig, buildSceneLayerSignature({ ...base, cameraFps: 60 }));
  assert.notEqual(sig, buildSceneLayerSignature({ ...base, sourceWidth: 1920, sourceHeight: 1080 }));
  assert.equal(sig, buildSceneLayerSignature({ ...base, x: 20, width: 640 }));
});

test('shouldCaptureGameViaWindowWgc routes Electron, WebView2, browsers, and forbidGameInject to WGC while preserving real games', () => {
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'Game',
      payload: { executeName: 'msedgewebview2.exe', className: 'Chrome_WidgetWin_1' },
    }),
    true
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'C:\\Users\\App\\Antigravity.exe', className: 'Chrome_WidgetWin_1' },
    }),
    true
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'Discord.exe', className: 'Chrome_WidgetWin_1' },
    }),
    true
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      forbidGameInject: true,
      payload: { executeName: 'VALORANT-Win64-Shipping.exe', className: 'UnrealWindow' },
    }),
    true
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      forbidGameInject: false,
      payload: { executeName: 'VALORANT-Win64-Shipping.exe', className: 'UnrealWindow' },
    }),
    false
  );
});

test('resolveLiveWindowParam preserves exact live HWND and re-resolves stale HWNDs across app restarts', () => {
  const liveWindows = [
    {
      hwnd: '991122',
      pid: '4100',
      className: 'Chrome_WidgetWin_1',
      executeName: 'msedgewebview2.exe',
      titleName: '(61) WhatsApp',
      windowSize: { x: 1920, y: 1021 },
    },
    {
      hwnd: '6162614',
      pid: '2420',
      className: 'Chrome_WidgetWin_1',
      executeName: 'Antigravity.exe',
      titleName: 'tiktok-studio-lite - Antigravity',
      windowSize: { x: 1920, y: 1032 },
    },
  ];

  const exact = resolveLiveWindowParam(
    {
      hwnd: '6162614',
      pid: '2420',
      className: 'Chrome_WidgetWin_1',
      executeName: 'Antigravity.exe',
      titleName: 'Old Title',
    },
    liveWindows
  );
  assert.equal(exact.matchedLive, true);
  assert.equal(exact.reResolved, false);
  assert.equal(String(exact.windowParam.hwnd), '6162614');

  const stale = resolveLiveWindowParam(
    {
      hwnd: '592432',
      pid: '18880',
      className: 'Chrome_WidgetWin_1',
      executeName: 'msedgewebview2.exe',
      titleName: '(57) WhatsApp',
    },
    liveWindows
  );
  assert.equal(stale.matchedLive, true);
  assert.equal(stale.reResolved, true);
  assert.equal(String(stale.windowParam.hwnd), '991122');
  assert.equal(String(stale.windowParam.pid), '4100');
});

test('analyzeBitmapPixels rejects pure-black or sub-640px frames and approves real desktop BGRA frames', () => {
  const black1080 = Buffer.alloc(1920 * 1080 * 4, 0);
  for (let i = 3; i < black1080.length; i += 4) {
    black1080[i] = 255;
  }
  const blackStats = analyzeBitmapPixels(black1080, 1920, 1080);
  assert.equal(blackStats.ok, false);
  assert.equal(blackStats.nonBlackRatio, 0);
  assert.equal(blackStats.meanLuma, 0);

  const tinyNonBlack = Buffer.alloc(320 * 180 * 4, 180);
  const tinyStats = analyzeBitmapPixels(tinyNonBlack, 320, 180);
  assert.equal(tinyStats.ok, false);
  assert.ok(tinyStats.nonBlackRatio > 0.9);

  const hdDesktop = Buffer.alloc(1280 * 720 * 4);
  for (let i = 0; i < hdDesktop.length; i += 4) {
    hdDesktop[i] = 48; // B
    hdDesktop[i + 1] = 96; // G
    hdDesktop[i + 2] = 64; // R
    hdDesktop[i + 3] = 255; // A
  }
  const hdStats = analyzeBitmapPixels(hdDesktop, 1280, 720);
  assert.equal(hdStats.ok, true);
  assert.equal(hdStats.width, 1280);
  assert.equal(hdStats.height, 720);
  assert.equal(hdStats.nonBlackRatio, 1);
  assert.ok(hdStats.meanLuma > 80);
});

test('UpdateCanvasLayout, SetMixParameter BT709, and CreateSnapshot / OnSnapshotCompleted round-trip cleanly', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);

  const layoutEnv = codec.encodeRpcCall('ls_layout.UpdateCanvasLayout', 'call_layout', {
    canvasInfo: {
      sceneInfo: { layoutMode: 0, sceneId: 'obs_scene_main' },
      canvasId: '72057594926370583',
    },
    viewRect: { left: 0, top: 0, width: 1920, height: 1080 },
    layoutViewRect: { left: 0, top: 0, width: 1920, height: 1080 },
    outputSize: { x: 1920, y: 1080 },
  });
  const LayoutReq = codec.root.lookupType('ls_layout.UpdateCanvasLayout.Request');
  const decodedLayout = LayoutReq.decode(layoutEnv.serializedData);
  assert.equal(decodedLayout.canvasInfo.canvasId, '72057594926370583');
  assert.equal(decodedLayout.layoutViewRect.width, 1920);
  assert.equal(decodedLayout.layoutViewRect.height, 1080);
  assert.equal(decodedLayout.outputSize.x, 1920);
  assert.equal(decodedLayout.outputSize.y, 1080);

  const mixEnv = codec.encodeRpcCall('ls_layout.SetMixParameter', 'call_mix', {
    videoModelId: 0,
    videoMix: {
      outputSize: { x: 1920, y: 1080 },
      colorConfig: { colorRange: 1, colorSpace: 1 },
      fps: 60,
      pixelFormat: 3,
      focusNv12: false,
    },
  });
  const MixReq = codec.root.lookupType('ls_layout.SetMixParameter.Request');
  const decodedMix = MixReq.decode(mixEnv.serializedData);
  assert.equal(decodedMix.videoMix.colorConfig.colorRange, 1);
  assert.equal(decodedMix.videoMix.colorConfig.colorSpace, 1);

  const snapEnv = codec.encodeRpcCall('ls_snapshot.CreateSnapshot', 'call_snap', {
    requestId: 'snap_1',
    targetType: 2,
    targetId: '72057594926370583',
    filterStage: 2,
    outputFilePath: 'C:\\temp\\verify.png',
    format: 2,
    outputWidth: 1920,
    outputHeight: 1080,
    jpegQuality: 92,
    timeoutMs: 2500,
    notifyFrameCaptured: false,
  });
  const SnapReq = codec.root.lookupType('ls_snapshot.CreateSnapshot.Request');
  const decodedSnapReq = SnapReq.decode(snapEnv.serializedData);
  assert.equal(decodedSnapReq.requestId, 'snap_1');
  assert.equal(decodedSnapReq.targetType, 2);
  assert.equal(decodedSnapReq.format, 2);
  assert.equal(decodedSnapReq.outputWidth, 1920);
  assert.equal(decodedSnapReq.outputHeight, 1080);

  const SnapEvt = codec.root.lookupType('ls_state.Callback.Snapshot.OnSnapshotCompleted');
  const evtBuf = Buffer.from(
    SnapEvt.encode(
      SnapEvt.create({
        requestId: 'snap_1',
        snapshotId: 'sdk_snap_42',
        result: 1,
        errorCode: 0,
        failedStage: 0,
        outputFilePath: 'C:\\temp\\verify.png',
        width: 1920,
        height: 1080,
        format: 2,
        fileSize: 451234,
      })
    ).finish()
  );
  const decodedSnapEvt = codec.decodeEventPayload(
    'ls_state.Callback.Snapshot.OnSnapshotCompleted',
    evtBuf
  );
  assert.equal(decodedSnapEvt.requestId, 'snap_1');
  assert.equal(decodedSnapEvt.result, 1);
  assert.equal(decodedSnapEvt.width, 1920);
  assert.equal(decodedSnapEvt.height, 1080);
});

test('client-area window capture routes Minecraft Java/Bedrock to game hook, computes DWM client insets, and composes Fit/Fill crops', (t) => {
  // Minecraft Java (OpenGL via javaw.exe) & Bedrock (UWP Minecraft.Windows.exe) stay on ls_game hook first
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'javaw.exe', className: 'GLFW30' },
    }),
    false
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'Minecraft.Windows.exe', className: 'ApplicationFrameWindow' },
    }),
    false
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'Minecraft.Windows.exe', className: 'Windows.UI.Core.CoreWindow' },
    }),
    false
  );
  // Generic ApplicationFrameHost desktop apps still route to WGC
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'ApplicationFrameHost.exe', className: 'ApplicationFrameWindow' },
    }),
    true
  );

  // DWM extended frame bounds (986x693) vs client screen rect (984x661) -> exact [1, 31, 1, 1] crop
  const dwmCrop = computeWindowClientCrop(
    { left: 107, top: 80, right: 1093, bottom: 773 },
    { left: 108, top: 111, right: 1092, bottom: 772 },
    false
  );
  assert.deepEqual(dwmCrop, {
    valid: true,
    frameWidth: 986,
    frameHeight: 693,
    clientWidth: 984,
    clientHeight: 661,
    insetLeft: 1,
    insetTop: 31,
    insetRight: 1,
    insetBottom: 1,
  });

  const winCrop = computeWindowClientCrop(
    { left: 100, top: 80, right: 1100, bottom: 780 },
    { left: 108, top: 111, right: 1092, bottom: 772 },
    false
  );
  assert.equal(winCrop.insetLeft, 8);
  assert.equal(winCrop.insetTop, 31);
  assert.equal(winCrop.clientWidth, 984);
  assert.equal(winCrop.clientHeight, 661);

  // Prevent double-cropping if capture backend already delivered a 984x661 client-only frame
  const alreadyClient = selectWindowClientCropForCapturedSize(dwmCrop, winCrop, 984, 661);
  assert.equal(alreadyClient.insetTop, 0);
  assert.equal(alreadyClient.clientWidth, 984);
  assert.equal(alreadyClient.clientHeight, 661);

  // When WGC delivers 986x693 DWM frame, select dwmCrop; when 1000x700 WinRect, select winCrop
  assert.equal(selectWindowClientCropForCapturedSize(dwmCrop, winCrop, 986, 693).insetLeft, 1);
  assert.equal(selectWindowClientCropForCapturedSize(dwmCrop, winCrop, 1000, 700).insetLeft, 8);

  // normalizeClientCropFromVisualAttr parses MediaSDK ApplyGameWindowClientClip output
  const fromAttr = normalizeClientCropFromVisualAttr({
    size: { x: 986, y: 693 },
    transform: { clip: { x: 1, y: 31, z: 1, w: 1 } },
  });
  assert.equal(fromAttr.valid, true);
  assert.equal(fromAttr.clientWidth, 984);
  assert.equal(fromAttr.clientHeight, 661);

  // Compose client insets + Fill symmetric vertical crop (53.75px top/bottom on 984x661 client area)
  const fillAttr = composeLayerTransformWithClientCrop(
    {
      kind: 'window',
      x: 0,
      y: 0,
      width: 1920,
      height: 1080,
      sourceWidth: 984,
      sourceHeight: 661,
      cropLeft: 0,
      cropTop: 53.75,
      cropRight: 0,
      cropBottom: 53.75,
      visible: true,
    },
    1920,
    1080,
    60,
    2,
    dwmCrop
  );
  assert.deepEqual(fillAttr.size, { x: 986, y: 693 });
  assert.deepEqual(fillAttr.prepareClip, { x: 0, y: 0, z: 0, w: 0 });
  assert.deepEqual(fillAttr.transform.clip, { x: 1, y: 84.75, z: 1, w: 54.75 });
  assert.ok(Math.abs(fillAttr.transform.scale.x - 1920 / 984) < 1e-6);
  assert.ok(Math.abs(fillAttr.transform.scale.y - 1080 / 553.5) < 1e-6);

  // Client-area window create params round-trip through ls_game.Create (forbidGameInject=true)
  const params = buildClientAreaWindowCreateParams(
    { hwnd: '1640724', pid: '21832', executeName: 'Notepad.exe', titleName: 'Untitled' },
    { showCursor: false, forceWinrt: true, fps: 60 }
  );
  assert.equal(params.gameClientWindowParam.forbidGameInject, true);
  assert.equal(params.gameClientWindowParam.implVersion, 2);
  assert.equal(params.windowParam.compatiable, false);

  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const gameEnv = codec.encodeRpcCall('ls_game.Create', 'call_game_client', {
    visualUniAttr: fillAttr,
    createParam: params.gameClientWindowParam,
  });
  const GameCreateReq = codec.root.lookupType('ls_game.Create.Request');
  const decodedGame = GameCreateReq.decode(gameEnv.serializedData);
  assert.equal(decodedGame.createParam.forbidGameInject, true);
  assert.equal(decodedGame.createParam.implVersion, 2);
  assert.equal(decodedGame.visualUniAttr.transform.clip.y, 84.75);
  assert.deepEqual(
    {
      x: decodedGame.visualUniAttr.prepareClip.x,
      y: decodedGame.visualUniAttr.prepareClip.y,
      z: decodedGame.visualUniAttr.prepareClip.z,
      w: decodedGame.visualUniAttr.prepareClip.w,
    },
    { x: 0, y: 0, z: 0, w: 0 }
  );
});

test('resolveVisualClientCropState stays idempotent across repeated syncs with Fill/user crop on window and game-hook layers', () => {
  const dwmWin32Crop = computeWindowClientCrop(
    { left: 107, top: 80, right: 1093, bottom: 773 },
    { left: 108, top: 111, right: 1092, bottom: 772 },
    false
  );
  assert.equal(dwmWin32Crop.clientWidth, 984);
  assert.equal(dwmWin32Crop.clientHeight, 661);

  const fillLayer = {
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
    sourceWidth: 984,
    sourceHeight: 661,
    cropLeft: 0,
    cropTop: 53.75,
    cropRight: 0,
    cropBottom: 53.75,
  };

  // --- 1. Client-area WGC window layer: Sync 1 -> Fill -> Sync 2 -> Sync 3 ---
  // Sync 1 (untouched visual before first SetVisualUniAttr, not yet ready)
  const wSync1Probe = resolveVisualClientCropState({
    backend: 'ls_game_client_wgc',
    customUniAttrApplied: false,
    isVisualReady: false,
    visualAttr: { size: { x: 984, y: 661 }, transform: { clip: { x: 0, y: 0, z: 0, w: 0 } } },
    windowSize: { x: 984, y: 661 },
    hwnd: '19007500',
  });
  assert.equal(wSync1Probe.needsWin32Query, true);
  assert.equal(wSync1Probe.capturedWidth, 0);
  assert.equal(wSync1Probe.capturedHeight, 0);

  const wSync1 = resolveVisualClientCropState({
    backend: 'ls_game_client_wgc',
    customUniAttrApplied: false,
    isVisualReady: false,
    visualAttr: { size: { x: 984, y: 661 }, transform: { clip: { x: 0, y: 0, z: 0, w: 0 } } },
    windowSize: { x: 984, y: 661 },
    hwnd: '19007500',
    win32Crop: dwmWin32Crop,
    win32Queried: true,
  });
  assert.equal(wSync1.sourceWidth, 984);
  assert.equal(wSync1.sourceHeight, 661);
  assert.deepEqual(
    [
      wSync1.clientCrop.insetLeft,
      wSync1.clientCrop.insetTop,
      wSync1.clientCrop.insetRight,
      wSync1.clientCrop.insetBottom,
    ],
    [1, 31, 1, 1]
  );

  // Apply Fill SetVisualUniAttr -> MediaSDK now stores OUR composed clip [1, 84.75, 1, 54.75]
  const appliedFillAttr = composeLayerTransformWithClientCrop(
    fillLayer,
    1920,
    1080,
    60,
    2,
    wSync1.clientCrop
  );
  assert.deepEqual(appliedFillAttr.transform.clip, { x: 1, y: 84.75, z: 1, w: 54.75 });

  // Sync 2 & Sync 3 (both while !isVisualReady and once isVisualReady=true): GetVisualUniAttr
  // returns OUR composed clip [1, 84.75, 1, 54.75], yet clientCrop & sourceHeight must NOT shrink.
  let prevCrop = wSync1.clientCrop;
  let prevKey = wSync1.frameKey;
  for (const readyState of [false, true, true]) {
    let next = resolveVisualClientCropState({
      backend: 'ls_game_client_wgc',
      customUniAttrApplied: true,
      isVisualReady: readyState,
      visualAttr: appliedFillAttr,
      eventReadySize: readyState ? { x: 986, y: 693 } : null,
      windowSize: { x: 984, y: 661 },
      previousClientCrop: prevCrop,
      previousFrameKey: prevKey,
      hwnd: '19007500',
    });
    if (next.needsWin32Query) {
      next = resolveVisualClientCropState({
        backend: 'ls_game_client_wgc',
        customUniAttrApplied: true,
        isVisualReady: readyState,
        visualAttr: appliedFillAttr,
        eventReadySize: readyState ? { x: 986, y: 693 } : null,
        windowSize: { x: 984, y: 661 },
        previousClientCrop: prevCrop,
        previousFrameKey: prevKey,
        hwnd: '19007500',
        win32Crop: dwmWin32Crop,
        win32Queried: true,
      });
    }
    assert.equal(next.sourceWidth, 984);
    assert.equal(next.sourceHeight, 661);
    const recomposed = composeLayerTransformWithClientCrop(
      fillLayer,
      1920,
      1080,
      60,
      2,
      next.clientCrop
    );
    assert.deepEqual(recomposed.transform.clip, { x: 1, y: 84.75, z: 1, w: 54.75 });
    prevCrop = next.clientCrop;
    prevKey = next.frameKey;
  }

  // Window resize after customUniAttrApplied=true invalidates frameKey and re-queries Win32 insets
  const resizedCrop = computeWindowClientCrop(
    { left: 50, top: 50, right: 1252, bottom: 882 },
    { left: 51, top: 81, right: 1251, bottom: 881 },
    false
  );
  const wResizedProbe = resolveVisualClientCropState({
    backend: 'ls_game_client_wgc',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: { ...appliedFillAttr, size: { x: 1202, y: 832 } },
    eventReadySize: { x: 1202, y: 832 },
    windowSize: { x: 1200, y: 800 },
    previousClientCrop: prevCrop,
    previousFrameKey: prevKey,
    hwnd: '19007500',
  });
  assert.equal(wResizedProbe.needsWin32Query, true);
  const wResized = resolveVisualClientCropState({
    backend: 'ls_game_client_wgc',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: { ...appliedFillAttr, size: { x: 1202, y: 832 } },
    eventReadySize: { x: 1202, y: 832 },
    windowSize: { x: 1200, y: 800 },
    previousClientCrop: prevCrop,
    previousFrameKey: prevKey,
    hwnd: '19007500',
    win32Crop: resizedCrop,
    win32Queried: true,
  });
  assert.equal(wResized.sourceWidth, 1200);
  assert.equal(wResized.sourceHeight, 800);
  assert.equal(wResized.clientCrop.insetTop, 31);

  // --- 2. Hooked game layer (ls_game) with active Fill crop: Sync 1 -> Sync 2 -> Sync 3 ---
  const gameFillLayer = {
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
    sourceWidth: 1280,
    sourceHeight: 720,
    cropLeft: 0,
    cropTop: 53.75,
    cropRight: 0,
    cropBottom: 53.75,
  };
  const gSync1 = resolveVisualClientCropState({
    backend: 'ls_game',
    customUniAttrApplied: false,
    isVisualReady: true,
    visualAttr: { size: { x: 1280, y: 720 }, transform: { clip: { x: 0, y: 0, z: 0, w: 0 } } },
    eventReadySize: { x: 1280, y: 720 },
    windowSize: { x: 1280, y: 720 },
    hwnd: '424242',
  });
  assert.equal(gSync1.clientCrop, null);
  assert.equal(gSync1.sourceWidth, 1280);
  assert.equal(gSync1.sourceHeight, 720);

  const gameAppliedAttr = composeLayerTransformWithClientCrop(
    gameFillLayer,
    1920,
    1080,
    60,
    2,
    gSync1.clientCrop
  );
  assert.deepEqual(gameAppliedAttr.transform.clip, { x: 0, y: 53.75, z: 0, w: 53.75 });

  // Sync 2 & Sync 3 on hooked game: GetVisualUniAttr echoes our Fill clip [0, 53.75, 0, 53.75];
  // must NEVER misinterpret it as MediaSDK window fallback insets or shrink 720 -> 612 -> 504.
  for (let i = 0; i < 2; i += 1) {
    const gNext = resolveVisualClientCropState({
      backend: 'ls_game',
      customUniAttrApplied: true,
      isVisualReady: true,
      visualAttr: gameAppliedAttr,
      eventReadySize: { x: 1280, y: 720 },
      windowSize: { x: 1280, y: 720 },
      previousClientCrop: null,
      previousFrameKey: gSync1.frameKey,
      hwnd: '424242',
    });
    assert.equal(gNext.clientCrop, null);
    assert.equal(gNext.sourceWidth, 1280);
    assert.equal(gNext.sourceHeight, 720);
    const gRecomposed = composeLayerTransformWithClientCrop(
      gameFillLayer,
      1920,
      1080,
      60,
      2,
      gNext.clientCrop
    );
    assert.deepEqual(gRecomposed.transform.clip, { x: 0, y: 53.75, z: 0, w: 53.75 });
  }

  // If MediaSDK fires OnVisualCaptureTypeChangeEvent(type=2 CAPTURE_TYPE_WGC) on an ls_game layer
  // after customUniAttrApplied=true, it requests Win32 insets instead of reading composed clip.
  const gNativeFallbackProbe = resolveVisualClientCropState({
    backend: 'ls_game',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: appliedFillAttr,
    eventReadySize: { x: 986, y: 693 },
    windowSize: { x: 984, y: 661 },
    previousClientCrop: null,
    previousFrameKey: '',
    hwnd: '19007500',
    captureType: 2, // CAPTURE_TYPE_WGC
  });
  assert.equal(gNativeFallbackProbe.needsWin32Query, true);
  const gNativeFallback = resolveVisualClientCropState({
    backend: 'ls_game',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: appliedFillAttr,
    eventReadySize: { x: 986, y: 693 },
    windowSize: { x: 984, y: 661 },
    previousClientCrop: null,
    previousFrameKey: '',
    hwnd: '19007500',
    captureType: 2,
    win32Crop: dwmWin32Crop,
    win32Queried: true,
  });
  assert.equal(gNativeFallback.sourceWidth, 984);
  assert.equal(gNativeFallback.sourceHeight, 661);
  assert.equal(gNativeFallback.clientCrop.insetTop, 31);
});

test('buildVisualFilterPayload encodes Chroma Key, Color Correction, Sharpen, Corner, Border, and LUT into real MediaSDK protos', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const Req = codec.root.lookupType('ls_visualfilter.Create.Request');

  const ck = buildVisualFilterPayload({
    kind: 'chroma_key',
    enabled: true,
    color: 0x00ff00,
    similarity: 42,
    smoothness: 12,
    spill: 15,
    opacity: 95,
  });
  assert.equal(ck.filterType, VISUAL_FILTER_TYPE.VISUAL_FILTER_CHROMA_KEY);
  const decodedCk = Req.decode(codec.encodeRpcCall('ls_visualfilter.Create', 'f1', ck).serializedData);
  assert.equal(decodedCk.filterType, 5);
  assert.equal(decodedCk.visualFilter.chromaKeyFilter.color, 0x00ff00);
  assert.equal(decodedCk.visualFilter.chromaKeyFilter.similarity, 42);

  const cc = buildVisualFilterPayload({
    kind: 'color_correction',
    enabled: true,
    brightness: 10,
    contrast: 15,
    saturation: -100,
    hueShift: 30,
    opacity: 80,
  });
  const decodedCc = Req.decode(codec.encodeRpcCall('ls_visualfilter.Create', 'f2', cc).serializedData);
  assert.equal(decodedCc.filterType, 4);
  assert.equal(decodedCc.visualFilter.colorAdjustFilter.saturation, -100);
  assert.equal(decodedCc.visualFilter.colorAdjustFilter.opacity, 80);

  const sharp = buildVisualFilterPayload({ kind: 'sharpen', enabled: true, sharpness: 0.35 });
  const decodedSharp = Req.decode(codec.encodeRpcCall('ls_visualfilter.Create', 'f3', sharp).serializedData);
  assert.equal(decodedSharp.filterType, 8);
  assert.ok(Math.abs(decodedSharp.visualFilter.sharpnessFilter.sharpness - 0.35) < 1e-5);

  const corner = buildVisualFilterPayload({ kind: 'rounded_corners', enabled: true, radius: 32 });
  assert.equal(corner.filterType, 1);
  assert.equal(corner.visualFilter.cornerFilter.cornerInfo.left, 32);

  const border = buildVisualFilterPayload({ kind: 'border', enabled: true, color: 0xe11d48, width: 6, opacity: 100 });
  assert.equal(border.filterType, 2);
  assert.equal(border.visualFilter.edgeFilter.edgeWidth, 6);

  assert.equal(buildVisualFilterPayload({ kind: 'apply_lut', filePath: '' }), null);
  const lut = buildVisualFilterPayload({ kind: 'apply_lut', filePath: 'C:\\luts\\film.cube', amount: 0.75 });
  assert.equal(lut.filterType, 7);
  assert.equal(lut.visualFilter.colorLutFilter.amount, 0.75);
});

test('filterEnumeratedCaptureWindows excludes TikTok LIVE Studio Lite self windows from Game and Window capture', () => {
  const raw = [
    { hwnd: '101', titleName: 'TikTok LIVE Studio Lite', executeName: 'tiktok-studio-lite.exe' },
    { hwnd: '102', titleName: 'TikTok Studio Lite', executeName: 'C:\\app\\tiktok-studio-lite.running.120000.exe' },
    { hwnd: '103', titleName: 'Hidden Host', executeName: 'TikTok LIVE Studio.exe' },
    { hwnd: '104', titleName: 'Media Helper', executeName: 'MediaSDK_Server.exe' },
    { hwnd: '105', titleName: '   ', executeName: 'javaw.exe' },
    { hwnd: '106', titleName: 'Minecraft 1.21.4', executeName: 'javaw.exe' },
  ];
  assert.equal(isSelfStudioWindow(raw[0]), true);
  assert.equal(isSelfStudioWindow(raw[5]), false);
  const filtered = filterEnumeratedCaptureWindows(raw);
  assert.equal(filtered.length, 1);
  assert.equal(filtered[0].titleName, 'Minecraft 1.21.4');

  const merged = mergeCaptureWindows(
    [{ hwnd: '106', titleName: 'Minecraft 1.21.4', executeName: 'javaw.exe' }],
    [
      { hwnd: '106', titleName: 'Minecraft 1.21.4', executeName: 'javaw.exe' },
      { hwnd: '201', titleName: 'Discord', executeName: 'Discord.exe' },
      { hwnd: '202', titleName: 'Program Manager', executeName: 'explorer.exe' },
      { hwnd: '101', titleName: 'TikTok LIVE Studio Lite', executeName: 'tiktok-studio-lite.exe' },
    ]
  );
  assert.equal(merged.length, 2);
  assert.equal(merged[0].titleName, 'Minecraft 1.21.4');
  assert.equal(merged[1].titleName, 'Discord');
});

test('dynamic game resize 854x480 -> 1920x1009 supersedes stale OnVisualReadyEvent size and recomputes scale instead of quarter-cropping', () => {
  // Reproduces real live session bug: Minecraft starts at 854x480, then maximizes to 1920x1009
  // after OpenGL GPU hook attaches (captureType=4). Live visualAttr.size must win over stale
  // startup eventReadySize=854x480 so scale drops from 1.50x to 0.667x cleanly.
  const staleWindowCrop = {
    valid: true,
    frameWidth: 854,
    frameHeight: 480,
    clientWidth: 851,
    clientHeight: 448,
    insetLeft: 1,
    insetTop: 31,
    insetRight: 2,
    insetBottom: 0,
  };

  assert.equal(
    shouldResyncDynamicVisual({
      liveWidth: 1920,
      liveHeight: 1009,
      appliedRawWidth: 854,
      appliedRawHeight: 480,
    }),
    true
  );
  assert.equal(
    shouldResyncDynamicVisual({
      liveWidth: 1920,
      liveHeight: 1009,
      appliedRawWidth: 1920,
      appliedRawHeight: 1009,
    }),
    false
  );
  assert.equal(
    shouldResyncDynamicVisual({
      liveWidth: 854,
      liveHeight: 480,
      appliedRawWidth: 854,
      appliedRawHeight: 480,
      captureType: 4,
      appliedCaptureType: 2,
    }),
    true
  );

  const resolved = resolveVisualClientCropState({
    backend: 'ls_game',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: { size: { x: 1920, y: 1009 } },
    eventReadySize: { x: 854, y: 480 }, // stale startup size
    eventTransformSize: { x: 1920, y: 1009 },
    windowSize: { x: 854, y: 480 },
    previousClientCrop: staleWindowCrop,
    previousFrameKey: '123:854x480:854x480',
    hwnd: '123',
    captureType: 4, // CAPTURE_TYPE_GAME_INJECT_TEXTURE
  });

  assert.equal(resolved.clientCrop, null);
  assert.equal(resolved.sourceWidth, 1920);
  assert.equal(resolved.sourceHeight, 1009);

  // Even if entry.layer still carries stale 854x480 from Rust, resolveLayerWithLiveSourceSize
  // uses entry.sourceWidth/sourceHeight so scale_x immediately becomes 1280/1920 = 0.6667!
  const staleLayer = {
    x: 0,
    y: 0,
    width: 1280,
    height: 720,
    sourceWidth: 854,
    sourceHeight: 480,
  };
  const liveLayer = resolveLayerWithLiveSourceSize(staleLayer, {
    backend: 'ls_game',
    sourceWidth: resolved.sourceWidth,
    sourceHeight: resolved.sourceHeight,
  });
  const uniAttr = composeLayerTransformWithClientCrop(liveLayer, 1280, 720, 30, 2, resolved.clientCrop);
  assert.equal(uniAttr.size.x, 1920);
  assert.equal(uniAttr.size.y, 1009);
  assert.ok(Math.abs(uniAttr.transform.scale.x - 1280 / 1920) < 1e-4);
  assert.ok(Math.abs(uniAttr.transform.scale.y - 720 / 1009) < 1e-4);
  assert.deepEqual(uniAttr.transform.clip, { x: 0, y: 0, z: 0, w: 0 });
});

test('shouldUseMediaSdkSceneTransition activates dual-scene SwitchScene transitions only on real cross-scene non-cut switches', (t) => {
  const base = {
    fromClientSceneId: 'scene_1',
    toClientSceneId: 'scene_2',
    fromLayoutMode: 0,
    toLayoutMode: 0,
    usingLayoutScene: true,
    hasActiveCanvas: true,
    transition: { kind: 'fade', durationMs: 350, direction: 0, color: 0 },
  };
  assert.equal(shouldUseMediaSdkSceneTransition(base), true);
  assert.equal(
    shouldUseMediaSdkSceneTransition({
      ...base,
      transition: { kind: 'slide', durationMs: 400, direction: 1, color: 0 },
    }),
    true
  );
  assert.equal(
    shouldUseMediaSdkSceneTransition({
      ...base,
      transition: { kind: 'fade_to_color', durationMs: 500, direction: 0, color: 0x112233 },
    }),
    true
  );
  // Same scene edit must stay in-place without triggering a scene transition
  assert.equal(
    shouldUseMediaSdkSceneTransition({ ...base, toClientSceneId: 'scene_1' }),
    false
  );
  // Cut transition switches in-place
  assert.equal(
    shouldUseMediaSdkSceneTransition({
      ...base,
      transition: { kind: 'cut', durationMs: 300, direction: 0, color: 0 },
    }),
    false
  );
  // Orientation change recreates canvas cleanly instead of cross-orientation transition
  assert.equal(
    shouldUseMediaSdkSceneTransition({ ...base, toLayoutMode: 1 }),
    false
  );

  // Verify OnTransitionFinishedEvent protobuf decodes cleanly against real MediaSDK schema
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const EvtType = codec.root.lookupType('ls_state.Callback.Canvas.OnTransitionFinishedEvent');
  const buf = Buffer.from(
    EvtType.encode(
      EvtType.create({ transitionId: 'tr_9', oldCanvasId: 'canvas_old_1' })
    ).finish()
  );
  const decoded = codec.decodeEventPayload(
    'ls_state.Callback.Canvas.OnTransitionFinishedEvent',
    buf
  );
  assert.equal(decoded.transitionId, 'tr_9');
  assert.equal(decoded.oldCanvasId, 'canvas_old_1');
});

test('orderVisualIdsTopToBottom reverses bottom-to-top OBS layers for MediaSDK ResetOrder', () => {
  const bottomToTop = ['game_capture_bottom', 'display_capture_top'];
  const topToBottom = orderVisualIdsTopToBottom(bottomToTop);
  assert.deepEqual(topToBottom, ['display_capture_top', 'game_capture_bottom']);
  assert.deepEqual(bottomToTop, ['game_capture_bottom', 'display_capture_top']);
});
