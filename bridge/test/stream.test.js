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
  truncateDebugLogBuffer,
  buildBrowserVisibilityOverrideScript,
  orderVisualIdsTopToBottom,
} = require('../app/protocol_core.js');
const { ensureProtoJsonPathOrSkip } = require('../test_support/helpers.js');

test('BLOAT_EXCLUSIONS explicitly excludes Lynx, AISDK, static bundles, locales, and plugins', () => {
  for (const forbidden of [
    'lynx.dll',
    'aisdk',
    'static',
    'plugins',
    'live_interaction_sdk_rs_nodejs',
  ]) {
    assert.ok(BLOAT_EXCLUSIONS.includes(forbidden), `missing exclusion: ${forbidden}`);
  }
});

test('resolveAudioEncoder and resolveVideoEncoder resolve real 1.41.2 plugin names and codecParamJson', () => {
  // MediaSDK_Server.exe Layout::EnumAudioENC returns ["FAAC", "FFMEPG_AAC"], which must map to
  // MapStartStreamParam keys ["FDK_AAC", "FFMPEG_AAC"]
  const rawSdkAudioEnum = ['FAAC', 'FFMEPG_AAC'];
  assert.deepEqual(normalizeEnumeratedAudioEncoders(rawSdkAudioEnum), ['FDK_AAC', 'FFMPEG_AAC']);
  assert.deepEqual(resolveAudioEncoder(rawSdkAudioEnum, 'aac', 160), {
    codecName: 'FDK_AAC',
    bitrate: 160,
  });
  assert.deepEqual(resolveAudioEncoder(rawSdkAudioEnum, 'FFMEPG_AAC', 128), {
    codecName: 'FFMPEG_AAC',
    bitrate: 128,
  });

  const realAudioPlugins = ['FDK_AAC', 'FFMPEG_AAC'];
  assert.deepEqual(resolveAudioEncoder(realAudioPlugins, 'aac', 160), {
    codecName: 'FDK_AAC',
    bitrate: 160,
  });
  assert.deepEqual(resolveAudioEncoder(realAudioPlugins, '', 192), {
    codecName: 'FDK_AAC',
    bitrate: 192,
  });
  assert.deepEqual(resolveAudioEncoder(realAudioPlugins, 'ffmpeg_aac', 128), {
    codecName: 'FFMPEG_AAC',
    bitrate: 128,
  });

  const realVideoPlugins = [
    { name: 'ByteVC0', codec: '\u0000', hardware: false },
    { name: 'ByteVC1', codec: '\u0001', hardware: false },
    { name: 'H264_QSV_EX', codec: '\u0000', hardware: true },
    { name: 'H264_NVENC', codec: '\u0000', hardware: true },
    { name: 'H264_NVENC_EX', codec: '\u0000', hardware: true },
    { name: 'HEVC_NVENC_EX', codec: '\u0001', hardware: true },
  ];

  const autoVideo = resolveVideoEncoder(realVideoPlugins, 'auto', 6000);
  assert.equal(autoVideo.codecName, 'H264_NVENC_EX');
  assert.equal(autoVideo.codec, 'h264');
  assert.equal(autoVideo.bitrate, 6000);
  assert.equal(autoVideo.hardware, true);
  assert.deepEqual(JSON.parse(autoVideo.codecParamJson), {
    b_frames: 0,
    key_sec: 1,
    preset: 'p2',
    rate_control: 'CBR',
    lookahead: 0,
    temporal_aq: false,
  });

  const hevcVideo = resolveVideoEncoder(realVideoPlugins, 'hevc', 5000);
  assert.equal(hevcVideo.codecName, 'HEVC_NVENC_EX');
  assert.equal(JSON.parse(hevcVideo.codecParamJson).temporal_aq, false);

  const softVideo = resolveVideoEncoder(realVideoPlugins, 'software', 4000);
  assert.equal(softVideo.codecName, 'ByteVC0');
  assert.equal(JSON.parse(softVideo.codecParamJson).preset, 'superfast');

  // Disabled H264_QSV_EX is skipped when resolving QSV fallback
  const qsvFallback = resolveVideoEncoder(
    [{ name: 'H264_QSV_EX', codec: 'h264', hardware: true }, { name: 'ByteVC0', codec: 'h264', hardware: false }],
    'auto',
    3500
  );
  assert.equal(qsvFallback.codecName, 'ByteVC0');
});

test('normalizeStartStreamConfig and ls_rtmp.StartStream round-trip VideoCodec, AudioCodec, audioTrack=1, and SEI', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);

  const resolvedAudio = resolveAudioEncoder(['FDK_AAC', 'FFMPEG_AAC'], 'aac', 160);
  const resolvedVideo = resolveVideoEncoder(
    [{ name: 'H264_NVENC_EX', codec: 'h264', hardware: true }],
    '',
    6000
  );

  const normalized = normalizeStartStreamConfig(
    {
      roomId: '7717347040850955015',
      width: 1080,
      height: 1920,
      fps: 60,
      isPortrait: true,
      isGameTopic: false,
      streamConfig: {
        streamId: '2138196182345711700',
        streamInfo: {
          url: 'rtmpq://push-rtmp-f5-sg01.tiktokcdn.com/game',
          key: 'stream-2138196182345711700',
          reconnectCount: 1,
          reconnectTime: 5,
          type: 7,
          cdnIps: '203.0.113.1',
          plainText: '{"uid":"1","roomId":"7717347040850955015","aid":8311,"timestamp":"1700000000"}',
          delay: 0,
          vpaasConfig: '{}',
        },
        videoCodec: { bitrate: 6000 },
        audioCodec: { codecName: 'aac', bitrate: 160 },
        strategy: { strategy: 1, minBitrate: 3000 },
        audioTrack: 0, // Legacy broken 0 must be upgraded to 1 (AUDIO_TRACK_0)
        fallbackStreamInfo: null,
      },
    },
    resolvedVideo,
    resolvedAudio
  );

  assert.equal(normalized.audioTrack, 1);
  assert.equal(normalized.videoModelId, 0);
  assert.equal(normalized.codecId, 'VIDEO_CODEC_ID_0');
  assert.equal(normalized.flvMetadataOrientation, 'vertical');
  assert.equal(normalized.topicType, 0);
  assert.equal(normalized.audioCodec.codecName, 'FDK_AAC');
  assert.equal(normalized.videoCodec.codecName, 'H264_NVENC_EX');
  assert.equal(normalized.strategy.strategy, 2); // ABR_SENSITIVE
  assert.equal(normalized.strategy.minBitrate, 1800); // 30% of 6000 kbps
  assert.equal(normalized.fallbackStreamInfo, undefined);
  assert.equal(normalized.streamInfo.cipher, '7717347040850955015');

  const startEnv = codec.encodeRpcCall('ls_rtmp.StartStream', 'call_99', {
    streams: [normalized],
    reason: 0,
  });
  assert.ok(Buffer.isBuffer(startEnv.requestHeader));
  assert.ok(startEnv.serializedData.length > 40);

  const StartReqType = codec.root.lookupType('ls_rtmp.StartStream.Request');
  const decodedStart = StartReqType.decode(startEnv.serializedData);
  assert.equal(decodedStart.streams.length, 1);
  const wireStream = decodedStart.streams[0];
  assert.equal(wireStream.streamId, '2138196182345711700');
  assert.equal(wireStream.audioTrack, 1);
  assert.equal(wireStream.codecId, 'VIDEO_CODEC_ID_0');
  assert.equal(wireStream.flvMetadataOrientation, 'vertical');
  assert.equal(wireStream.topicType, 0);
  assert.equal(wireStream.videoCodec.codecName, 'H264_NVENC_EX');
  assert.equal(wireStream.videoCodec.bitrate, 6000);
  assert.ok(wireStream.videoCodec.codecParamJson.includes('"preset":"p2"'));
  assert.ok(wireStream.videoCodec.codecParamJson.includes('"lookahead":0'));
  assert.ok(wireStream.videoCodec.codecParamJson.includes('"key_sec":1'));
  assert.equal(wireStream.audioCodec.codecName, 'FDK_AAC');
  assert.equal(wireStream.audioCodec.bitrate, 160);
  assert.equal(Object.prototype.hasOwnProperty.call(wireStream, 'fallbackStreamInfo'), false);

  const roomEnv = codec.encodeRpcCall('ls_rtmp.SetStreamRoomID', 'call_room', {
    roomId: '7717347040850955015',
  });
  assert.ok(roomEnv.serializedData.length > 4);

  const seiEnv = codec.encodeRpcCall('ls_rtmp.SetMultipleIFrameSEI', 'call_sei', {
    seiInfos: [
      {
        videoModelId: 0,
        flushImmediately: true,
        seiOpt: 1,
        seiType: 1,
        key: 'ttls_live_scene',
        sei: 'live_studio',
      },
    ],
  });
  const SeiReqType = codec.root.lookupType('ls_rtmp.SetMultipleIFrameSEI.Request');
  const decodedSei = SeiReqType.decode(seiEnv.serializedData);
  assert.equal(decodedSei.seiInfos[0].key, 'ttls_live_scene');
  assert.equal(decodedSei.seiInfos[0].sei, 'live_studio');

  const reconfigEnv = codec.encodeRpcCall('ls_videoqualitymanager.ReconfigVideoOutput', 'call_100', {
    streamId: 'str_101',
    width: 1280,
    height: 720,
    fps: 30,
    reason: 'perf',
    abrStrategy: '{"up":2500,"down":1250}',
  });
  assert.ok(reconfigEnv.serializedData.length > 10);
});

test('OnStreamEvent decodes and classifyStreamEvent distinguishes connected, fallback, and fatal encoder/stream errors', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const StreamEvtType = codec.root.lookupType('ls_state.Callback.RTMP.OnStreamEvent');

  const connectedBuf = Buffer.from(
    StreamEvtType.encode(
      StreamEvtType.create({
        streamId: '2138196182345711700',
        action: STREAM_OUTPUT_ACTION.OUTPUT_ACTION_CONNECTED,
        code: STREAM_OUTPUT_CODE.OUTPUT_SUCCESS,
        extra: '',
        timeEpoch: 1700000000,
        curType: 7,
        fallbackType: 0,
      })
    ).finish()
  );
  const decodedConnected = codec.decodeEventPayload(
    'ls_state.Callback.RTMP.OnStreamEvent',
    connectedBuf
  );
  assert.equal(decodedConnected.streamId, '2138196182345711700');
  const clsOk = classifyStreamEvent(decodedConnected);
  assert.equal(clsOk.status, 'connected');
  assert.equal(clsOk.isFatal, false);

  const errCode3Buf = Buffer.from(
    StreamEvtType.encode(
      StreamEvtType.create({
        streamId: '2138196182345711700',
        action: STREAM_OUTPUT_ACTION.OUTPUT_ACTION_DISCONNECTED,
        code: STREAM_OUTPUT_CODE.OUTPUT_INVALID_STREAM,
        extra: 'Failed to create audio encoder',
        timeEpoch: 1700000001,
        curType: 7,
        fallbackType: 0,
      })
    ).finish()
  );
  const decodedErr3 = codec.decodeEventPayload('ls_state.Callback.RTMP.OnStreamEvent', errCode3Buf);
  const clsErr3 = classifyStreamEvent(decodedErr3);
  assert.equal(clsErr3.status, 'error');
  assert.equal(clsErr3.isFatal, true);
  assert.match(clsErr3.errorMessage, /OUTPUT_INVALID_STREAM/);

  const encodeFailCls = classifyStreamEvent({
    streamId: '2138196182345711700',
    action: STREAM_OUTPUT_ACTION.OUTPUT_ACTION_ENCODE_FAILED,
    code: STREAM_OUTPUT_CODE.OUTPUT_INVALID_AUDIO_CODEC,
    extra: 'audio encoder source failed',
  });
  assert.equal(encodeFailCls.status, 'error');
  assert.equal(encodeFailCls.isFatal, true);
  assert.match(encodeFailCls.errorMessage, /OUTPUT_INVALID_AUDIO_CODEC/);

  const fallbackCls = classifyStreamEvent({
    streamId: '2138196182345711700',
    action: STREAM_OUTPUT_ACTION.OUTPUT_ACTION_FALLBACK,
    code: STREAM_OUTPUT_CODE.OUTPUT_CONNECT_FAILED,
    curType: 7,
    fallbackType: 1,
  });
  assert.equal(fallbackCls.status, 'reconnecting');
  assert.equal(fallbackCls.isFatal, false);
});

test('Lyrax microphone vs non-Lyrax speaker loopback SetAudioUniAttr omits proto3_optional ANS/AGC on non-Lyrax', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const SetAttrReq = codec.root.lookupType('ls_audio.SetAudioUniAttr.Request');

  const normOpts = normalizeAudioOptions(4, 0);
  assert.deepEqual(normOpts, { ansOption: 5, agcOption: 0 });

  const micEnv = codec.encodeRpcCall('ls_audio.SetAudioUniAttr', 'call_mic', {
    audioId: 'aud_mic',
    audioUniAttr: {
      settingParam: { volume: 1.0, mute: false, syncOffset: 0, downMixMono: false },
      ansOption: normOpts.ansOption,
      agcOption: normOpts.agcOption,
    },
  });
  const decodedMic = SetAttrReq.decode(micEnv.serializedData);
  assert.equal(Object.prototype.hasOwnProperty.call(decodedMic.audioUniAttr, 'ansOption'), true);
  assert.equal(Object.prototype.hasOwnProperty.call(decodedMic.audioUniAttr, 'agcOption'), true);

  const spkEnv = codec.encodeRpcCall('ls_audio.SetAudioUniAttr', 'call_spk', {
    audioId: 'aud_spk',
    audioUniAttr: {
      settingParam: { volume: 1.0, mute: false, syncOffset: 0, downMixMono: false },
    },
  });
  const decodedSpk = SetAttrReq.decode(spkEnv.serializedData);
  assert.equal(Object.prototype.hasOwnProperty.call(decodedSpk.audioUniAttr, 'ansOption'), false);
  assert.equal(Object.prototype.hasOwnProperty.call(decodedSpk.audioUniAttr, 'agcOption'), false);

  const PeakType = codec.root.lookupType('ls_state.Callback.Audio.OnAudioPeakEvent');
  const peakBuf = Buffer.from(
    PeakType.encode(
      PeakType.create({
        info: [{ audioId: 'aud_mic', peak: [0.25, 0.5], devicePeak: [0.25, 0.5], isTrack: false }],
      })
    ).finish()
  );
  const decodedPeak = codec.decodeEventPayload('ls_state.Callback.Audio.OnAudioPeakEvent', peakBuf);
  assert.equal(decodedPeak.info.length, 1);
  assert.equal(decodedPeak.info[0].audioId, 'aud_mic');
});

test('resolveAudioDeviceForChannel resolves "default" mic and speaker to live system defaults and preserves explicit devices', () => {
  assert.equal(DEFAULT_AUDIO_DEVICE_ID, 'default');
  assert.equal(isDefaultAudioDeviceId('default'), true);
  assert.equal(isDefaultAudioDeviceId(' DEFAULT '), true);
  assert.equal(isDefaultAudioDeviceId('{0.0.0.00000000}.{abc}'), false);

  const liveAudio = {
    defaultInput: {
      id: '{0.0.1.00000000}.{mic-def}',
      name: 'Voicemeeter Out B1',
      deviceTransportType: '',
    },
    defaultOutput: {
      id: '{0.0.0.00000000}.{spk-def}',
      name: 'Voicemeeter Input',
      deviceTransportType: '',
    },
    microphones: [
      { id: '{0.0.1.00000000}.{mic-1}', name: 'Other Mic' },
      { id: '{0.0.1.00000000}.{mic-def}', name: 'Voicemeeter Out B1' },
    ],
    speakers: [
      { id: '{0.0.0.00000000}.{cable-in}', name: 'CABLE In 16ch' },
      { id: '{0.0.0.00000000}.{spk-def}', name: 'Voicemeeter Input' },
    ],
  };

  // Default speaker must resolve to system defaultOutput, NOT speakers[0] (CABLE In 16ch)
  const defSpk = resolveAudioDeviceForChannel(
    { id: 'aud_spk_1', kind: 'speaker', device: { id: 'default', name: 'Default' } },
    liveAudio
  );
  assert.equal(defSpk.resolved, true);
  assert.equal(defSpk.usesDefault, true);
  assert.equal(defSpk.deviceId, '{0.0.0.00000000}.{spk-def}');
  assert.equal(defSpk.device.name, 'Voicemeeter Input');

  const defMic = resolveAudioDeviceForChannel(
    { id: 'aud_mic_1', kind: 'mic', device: { id: 'default', name: 'Default' } },
    liveAudio
  );
  assert.equal(defMic.resolved, true);
  assert.equal(defMic.usesDefault, true);
  assert.equal(defMic.deviceId, '{0.0.1.00000000}.{mic-def}');
  assert.equal(defMic.device.name, 'Voicemeeter Out B1');

  // Explicit user-chosen device stays pinned and gets enriched live name
  const explicit = resolveAudioDeviceForChannel(
    { id: 'aud_spk_2', kind: 'speaker', device: { id: '{0.0.0.00000000}.{cable-in}', name: '' } },
    liveAudio
  );
  assert.equal(explicit.resolved, true);
  assert.equal(explicit.usesDefault, false);
  assert.equal(explicit.deviceId, '{0.0.0.00000000}.{cable-in}');
  assert.equal(explicit.device.name, 'CABLE In 16ch');

  // Fallback to first enumerated device only when default endpoint is unavailable
  const fallbackSpk = resolveAudioDeviceForChannel(
    { id: 'aud_spk_3', kind: 'speaker', device: { id: 'default' } },
    { defaultOutput: null, speakers: liveAudio.speakers }
  );
  assert.equal(fallbackSpk.resolved, true);
  assert.equal(fallbackSpk.deviceId, '{0.0.0.00000000}.{cable-in}');
});

test('filterEnumeratedAppAudios and resolveAppAudioTarget re-resolve live PIDs across game restarts and round-trip CreateAPPAudio', (t) => {
  assert.equal(parsePositivePid('5792'), 5792);
  assert.equal(parsePositivePid('5792_app_output'), 5792);
  assert.equal(parsePositivePid(0), 0);
  assert.equal(parsePositivePid('default'), 0);

  const filtered = filterEnumeratedAppAudios([
    { id: '100', name: 'MediaSDK_Server.exe', exe: 'C:\\app\\MediaSDK_Server.exe' },
    { id: '101', name: 'TikTok LIVE Studio.exe', exe: 'C:\\app\\TikTok LIVE Studio.exe' },
    { id: '102', name: 'tiktok-studio-lite.exe', exe: 'C:\\app\\tiktok-studio-lite.exe' },
    { id: '4200', name: 'javaw.exe', exe: '\\Device\\HarddiskVolume3\\Program Files\\Java\\bin\\javaw.exe' },
    { id: '5792', name: 'Discord.exe', exe: '\\Device\\HarddiskVolume3\\Discord\\Discord.exe' },
  ]);
  assert.equal(filtered.length, 2);
  assert.deepEqual(
    filtered.map((a) => a.id),
    ['4200', '5792']
  );

  // Restarted Minecraft: saved pid 1111 is stale, live EnumAppAudio has javaw.exe at pid 4200
  const reResolved = resolveAppAudioTarget(
    {
      id: 'aud_app_mc',
      kind: 'app',
      name: 'Minecraft Audio',
      target: { pid: 1111, exeName: 'javaw.exe', windowTitle: 'Minecraft 1.21.4' },
    },
    {
      appAudios: filtered,
      windows: [
        { pid: '4200', executeName: 'javaw.exe', titleName: 'Minecraft 1.21.4' },
      ],
      games: [],
      isPidAlive: (pid) => pid === 4200,
    }
  );
  assert.equal(reResolved.resolved, true);
  assert.equal(reResolved.pid, '4200');
  assert.equal(reResolved.device.id, '4200');
  assert.equal(reResolved.reResolved, true);
  assert.equal(reResolved.matchedVia, 'appAudioExe');

  // Game running before it has opened an audio session yet -> resolves from live games/windows list
  const silentGame = resolveAppAudioTarget(
    {
      id: 'aud_app_bedrock',
      kind: 'app',
      name: 'Minecraft Bedrock Audio',
      target: { pid: 0, exeName: 'Minecraft.Windows.exe', windowTitle: 'Minecraft' },
    },
    {
      appAudios: filtered,
      windows: [],
      games: [{ pid: '8820', executeName: 'Minecraft.Windows.exe', titleName: 'Minecraft' }],
      isPidAlive: (pid) => pid === 8820,
    }
  );
  assert.equal(silentGame.resolved, true);
  assert.equal(silentGame.pid, '8820');
  assert.equal(silentGame.matchedVia, 'windowExe');

  // Dead PID with no live exe match -> unresolved
  const dead = resolveAppAudioTarget(
    {
      id: 'aud_app_gone',
      kind: 'app',
      name: 'Closed Game',
      target: { pid: 7777, exeName: 'closedgame.exe', windowTitle: '' },
    },
    {
      appAudios: filtered,
      windows: [],
      games: [],
      isPidAlive: () => false,
    }
  );
  assert.equal(dead.resolved, false);

  // Proto round-trip for ls_audio.CreateAPPAudio and ls_audio.SystemSupportAppAudio
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const appReqEnv = codec.encodeRpcCall('ls_audio.CreateAPPAudio', 'call_app_1', {
    audioUniAttr: {
      type: 2,
      audioTrack: 1,
      device: reResolved.device,
      settingParam: { volume: 1.0, mute: false, syncOffset: 0, downMixMono: false },
      captureParam: {},
    },
    excludePid: false,
  });
  const CreateAppReq = codec.root.lookupType('ls_audio.CreateAPPAudio.Request');
  const decodedAppReq = CreateAppReq.decode(appReqEnv.serializedData);
  assert.equal(decodedAppReq.audioUniAttr.type, 2);
  assert.equal(decodedAppReq.audioUniAttr.audioTrack, 1);
  assert.equal(decodedAppReq.audioUniAttr.device.id, '4200');
  assert.equal(decodedAppReq.excludePid, false);

  const SupportResp = codec.root.lookupType('ls_audio.SystemSupportAppAudio.Response');
  const supportBuf = Buffer.from(SupportResp.encode(SupportResp.create({ support: true })).finish());
  const decodedSupport = codec.decodeResponsePayload('ls_audio.SystemSupportAppAudio', supportBuf);
  assert.equal(decodedSupport.support, true);
});

test('buildAudioSettingParam, buildFavCreateParam, buildRecordStreamConfig, and buildCanvasTransitionFilterPayload encode into 1.41.2 protos', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);

  const audioSetting = buildAudioSettingParam({
    volume: 1.25,
    muted: false,
    syncOffsetMs: 120,
    mono: true,
    balance: -0.5,
    monitorType: 'monitor_and_output',
  });
  assert.deepEqual(audioSetting, {
    volume: 1.25,
    mute: false,
    syncOffset: 120,
    downMixMono: true,
    balanceing: -0.5,
    monitorType: 3,
  });
  assert.equal(normalizeAudioMonitorType('monitor_only'), 2);
  assert.equal(normalizeAudioMonitorType('stream'), 1);
  assert.equal(normalizeAecOption('open'), 1);
  assert.equal(normalizeAecOption('auto'), 2);
  assert.equal(normalizeAecOption('off'), 0);

  const favParam = buildFavCreateParam({
    mediaPath: 'C:\\Videos\\intro.mp4',
    mediaLoop: true,
    mediaHardDecode: true,
    mediaRestartOnActive: true,
    mediaVolume: 0.8,
  });
  const favEnv = codec.encodeRpcCall('ls_fav.Create', 'fav1', {
    visualUniAttr: { type: 4, visible: true },
    createParam: favParam,
  });
  const FavReq = codec.root.lookupType('ls_fav.Create.Request');
  const decodedFav = FavReq.decode(favEnv.serializedData);
  assert.equal(decodedFav.createParam.materialParam.path, 'C:\\Videos\\intro.mp4');
  assert.equal(decodedFav.createParam.materialParam.loop, true);
  assert.equal(decodedFav.createParam.enableHardDecode, true);

  const rec = buildRecordStreamConfig({
    streamId: 'rec_test_1',
    outputPath: 'C:\\Videos\\out.mp4',
    bitrateKbps: 10000,
    preferredVideoCodec: 'H264_NVENC_EX',
    availableVideoEncoders: [{ name: 'H264_NVENC_EX', codec: 'h264', hardware: true }],
    availableAudioEncoders: ['FDK_AAC'],
  });
  const recEnv = codec.encodeRpcCall('ls_rtmp.StartStream', 'rec1', {
    streams: [rec.streamConfig],
    reason: 1, // START_RECORD
  });
  const StartReq = codec.root.lookupType('ls_rtmp.StartStream.Request');
  const decodedRec = StartReq.decode(recEnv.serializedData);
  assert.equal(decodedRec.reason, 1);
  assert.equal(decodedRec.streams[0].streamInfo.type, 2);
  assert.equal(decodedRec.streams[0].streamInfo.url, 'C:\\Videos\\out.mp4');
  assert.equal(decodedRec.streams[0].audioCodec.codecName, 'FDK_AAC');

  assert.equal(buildCanvasTransitionFilterPayload({ kind: 'cut', durationMs: 300 }), null);
  const fade = buildCanvasTransitionFilterPayload({ kind: 'fade', durationMs: 450 });
  const CfReq = codec.root.lookupType('ls_canvasfilter.Create.Request');
  const decodedFade = CfReq.decode(codec.encodeRpcCall('ls_canvasfilter.Create', 'cf1', fade).serializedData);
  assert.equal(decodedFade.filterType, 1);
  assert.equal(decodedFade.canvasFilter.transitionFilter.transitionType, 4);
  assert.equal(Number(decodedFade.canvasFilter.transitionFilter.durationMs), 450);
});

test('detectDefaultAudioChanges detects Windows default input/output switches while preserving explicit devices', () => {
  const entries = [
    ['aud_spk', { kind: 'speaker', deviceId: 'spk_old', usesDefault: true }],
    ['aud_mic', { kind: 'mic', deviceId: 'mic_old', usesDefault: true }],
    ['aud_pinned', { kind: 'mic', deviceId: 'mic_pinned', usesDefault: false }],
    ['aud_app', { kind: 'app', deviceId: '4242', usesDefault: false }],
  ];
  const changes = detectDefaultAudioChanges(
    entries,
    { id: 'mic_new_usb', name: 'USB Mic' },
    { id: 'spk_new_headset', name: 'Headset' }
  );
  assert.equal(changes.length, 2);
  assert.equal(changes[0].clientAid, 'aud_spk');
  assert.equal(changes[0].newDeviceId, 'spk_new_headset');
  assert.equal(changes[1].clientAid, 'aud_mic');
  assert.equal(changes[1].newDeviceId, 'mic_new_usb');

  // No changes when IDs already match current system defaults
  const noChanges = detectDefaultAudioChanges(
    [
      ['aud_spk', { kind: 'speaker', deviceId: 'spk_new_headset', usesDefault: true }],
      ['aud_mic', { kind: 'mic', deviceId: 'mic_new_usb', usesDefault: true }],
    ],
    { id: 'mic_new_usb', name: 'USB Mic' },
    { id: 'spk_new_headset', name: 'Headset' }
  );
  assert.equal(noChanges.length, 0);
});
