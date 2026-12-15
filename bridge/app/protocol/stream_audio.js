'use strict';

const BLOAT_EXCLUSIONS = Object.freeze([
  'lynx.dll',
  'lynx_core.js',
  'aisdk',
  'AISDK_Client.node',
  'ggml-vulkan.dll',
  'onnxruntime.dll',
  'static',
  'locales',
  'plugins',
  'live_interaction_sdk_rs_nodejs',
  'tt_crash_reporter.exe',
  'parfait_crash_handler.exe',
]);

const PROTO_TO_OBJECT_OPTS = {
  longs: String,
  defaults: true,
  arrays: false,
  objects: false,
  oneofs: false,
};

// Provenance: TikTok LIVE Studio 1.41.2 resources/app/electron/main-bundle.js (s8i.default_encoder_configs + rule_based_encoder_configs)
const DEFAULT_VIDEO_ENCODER_CONFIGS = Object.freeze({
  ByteVC0: Object.freeze({ b_frames: 0, key_sec: 2, preset: 'superfast', rate_control: 'ABR' }),
  ByteVC1: Object.freeze({ b_frames: 3, key_sec: 2, preset: 'ultrafast', rate_control: 'ABR' }),
  H264_QSV: Object.freeze({ b_frames: 3, key_sec: 2, rate_control: 'AVBR' }),
  H264_QSV_EX: Object.freeze({ b_frames: 0, key_sec: 2, rate_control: 'AVBR' }),
  HEVC_QSV: Object.freeze({ b_frames: 3, key_sec: 2, rate_control: 'VBR' }),
  HEVC_QSV_EX: Object.freeze({ b_frames: 3, key_sec: 2, rate_control: 'VBR' }),
  // Low-latency zero-CUDA-contention NVENC profile: lookahead=0 & temporal_aq=false keep
  // CUDA shader cores 100% free for heavy games/shaders; b_frames=0 + CBR + 1s keyframe eliminate
  // reorder delay and halve packet-loss / resync recovery time.
  H264_NVENC: Object.freeze({
    b_frames: 0,
    key_sec: 1,
    preset: 'p2',
    rate_control: 'CBR',
    lookahead: 0,
    temporal_aq: false,
  }),
  H264_NVENC_EX: Object.freeze({
    b_frames: 0,
    key_sec: 1,
    preset: 'p2',
    rate_control: 'CBR',
    lookahead: 0,
    temporal_aq: false,
  }),
  H264_AMF: Object.freeze({ b_frames: 0, key_sec: 2, preset: 'quality', rate_control: 'VBR' }),
  H264_AMF_EX: Object.freeze({
    b_frames: 2,
    key_sec: 2,
    preset: 'quality',
    rate_control: 'VBR_PEAK',
  }),
  HEVC_NVENC: Object.freeze({
    b_frames: 0,
    key_sec: 1,
    preset: 'p2',
    rate_control: 'CBR',
    temporal_aq: false,
    lookahead: 0,
  }),
  HEVC_NVENC_EX: Object.freeze({
    b_frames: 0,
    key_sec: 1,
    preset: 'p2',
    rate_control: 'CBR',
    temporal_aq: false,
    lookahead: 0,
  }),
  HEVC_AMF: Object.freeze({ b_frames: 0, key_sec: 2, preset: 'quality', rate_control: 'CBR' }),
  HEVC_AMF_EX: Object.freeze({
    b_frames: 2,
    key_sec: 2,
    preset: 'quality',
    rate_control: 'VBR_PEAK',
  }),
  H264_HW: Object.freeze({ b_frames: 0, key_sec: 2, preset: 'ultrafast', rate_control: 'ABR' }),
  H265_HW: Object.freeze({ b_frames: 0, key_sec: 2, preset: 'ultrafast', rate_control: 'ABR' }),
  H264_SW: Object.freeze({ b_frames: 0, key_sec: 2, preset: 'superfast', rate_control: 'ABR' }),
  H265_SW: Object.freeze({ b_frames: 3, key_sec: 2, preset: 'ultrafast', rate_control: 'ABR' }),
});

// H264_QSV_EX is marked disable:true in TikTok LIVE Studio 1.41.2 s8i.default_encoder_configs
const DISABLED_VIDEO_ENCODERS = new Set(['H264_QSV_EX']);

const H264_ENCODER_PRIORITY = Object.freeze([
  'H264_NVENC_EX',
  'H264_NVENC',
  'H264_QSV',
  'H264_AMF_EX',
  'H264_AMF',
  'H264_HW',
  'ByteVC0',
  'H264_SW',
  'HEVC_NVENC_EX',
  'HEVC_NVENC',
  'HEVC_QSV',
  'HEVC_AMF_EX',
  'HEVC_AMF',
  'ByteVC1',
  'H265_SW',
]);

const HEVC_ENCODER_PRIORITY = Object.freeze([
  'HEVC_NVENC_EX',
  'HEVC_NVENC',
  'HEVC_QSV',
  'HEVC_QSV_EX',
  'HEVC_AMF_EX',
  'HEVC_AMF',
  'H265_HW',
  'ByteVC1',
  'H265_SW',
]);

const SOFTWARE_ENCODER_PRIORITY = Object.freeze(['ByteVC0', 'H264_SW', 'ByteVC1', 'H265_SW']);

// Provenance: mediasdk_proto.json ls_state.STREAM_OUTPUT_ACTION & ls_state.STREAM_OUTPUT_CODE
const STREAM_OUTPUT_ACTION = Object.freeze({
  OUTPUT_ACTION_UNDEFINED: 0,
  OUTPUT_ACTION_CONNECTING: 1,
  OUTPUT_ACTION_CONNECTED: 2,
  OUTPUT_ACTION_DISCONNECTING: 3,
  OUTPUT_ACTION_DISCONNECTED: 4,
  OUTPUT_ACTION_RECONNECTING: 5,
  OUTPUT_ACTION_ENCODE_FAILED: 6,
  OUTPUT_ACTION_FIRST_FRAME: 13,
  OUTPUT_ACTION_OPTIMIZE_IP: 14,
  OUTPUT_ACTION_EVENT_TRACK: 17,
  OUTPUT_ACTION_TRANSMIT_PULL_ERROR: 18,
  OUTPUT_ACTION_TRANSMIT_NO_AUDIO_STREAM: 19,
  OUTPUT_ACTION_TRANSMIT_NO_VIDEO_STREAM: 20,
  OUTPUT_ACTION_TRANSMIT_AUDIO_VOLUME: 21,
  OUTPUT_ACTION_FALLBACK: 24,
  OUTPUT_ACTION_FALLBACK_SUCCESS: 29,
});

const STREAM_OUTPUT_ACTION_NAMES = Object.freeze(
  Object.fromEntries(Object.entries(STREAM_OUTPUT_ACTION).map(([k, v]) => [v, k]))
);

const STREAM_OUTPUT_CODE = Object.freeze({
  OUTPUT_SUCCESS: 0,
  OUTPUT_BAD_PATH: 1,
  OUTPUT_CONNECT_FAILED: 2,
  OUTPUT_INVALID_STREAM: 3,
  OUTPUT_DISCONNECTED: 4,
  OUTPUT_INVALID_VIDEO_CODEC: 5,
  OUTPUT_INVALID_PARAMETER: 6,
  OUTPUT_INVALID_CALL: 7,
  OUTPUT_UNSUPPORTED_FORMAT: 8,
  OUTPUT_FAILED: 9,
  OUTPUT_VIDEO_ENCODE_ERROR: 10,
  OUTPUT_MANUAL_RECONNECTION: 11,
  OUTPUT_CONNECT_RTMPS_FAILED: 12,
  OUTPUT_CONNECT_RTMPS_FAILED_CERT_VERIFY: 13,
  OUTPUT_CONNECT_DNS_ERROR: 14,
  OUTPUT_RECONNECT_OVERFLOW: 15,
  OUTPUT_INVALID_AUDIO_CODEC: 16,
});

const STREAM_OUTPUT_CODE_NAMES = Object.freeze(
  Object.fromEntries(Object.entries(STREAM_OUTPUT_CODE).map(([k, v]) => [v, k]))
);

const IMMEDIATE_FATAL_STREAM_CODES = new Set([
  STREAM_OUTPUT_CODE.OUTPUT_BAD_PATH,
  STREAM_OUTPUT_CODE.OUTPUT_INVALID_STREAM,
  STREAM_OUTPUT_CODE.OUTPUT_INVALID_VIDEO_CODEC,
  STREAM_OUTPUT_CODE.OUTPUT_INVALID_PARAMETER,
  STREAM_OUTPUT_CODE.OUTPUT_INVALID_CALL,
  STREAM_OUTPUT_CODE.OUTPUT_UNSUPPORTED_FORMAT,
  STREAM_OUTPUT_CODE.OUTPUT_FAILED,
  STREAM_OUTPUT_CODE.OUTPUT_VIDEO_ENCODE_ERROR,
  STREAM_OUTPUT_CODE.OUTPUT_RECONNECT_OVERFLOW,
  STREAM_OUTPUT_CODE.OUTPUT_INVALID_AUDIO_CODEC,
]);

const CONNECT_FAILURE_STREAM_CODES = new Set([
  STREAM_OUTPUT_CODE.OUTPUT_CONNECT_FAILED,
  STREAM_OUTPUT_CODE.OUTPUT_CONNECT_RTMPS_FAILED,
  STREAM_OUTPUT_CODE.OUTPUT_CONNECT_RTMPS_FAILED_CERT_VERIFY,
  STREAM_OUTPUT_CODE.OUTPUT_CONNECT_DNS_ERROR,
]);

// Provenance: MediaSDK_Server.exe (1.41.2 / LSNative 1.41.4) binary verification:
// - Layout::EnumAudioENC (file offset 7886224) emits legacy strings ["FAAC", "FFMEPG_AAC"].
// - MediaSDKControllerImplV2::MapStartStreamParam (file offset 7691960) maps:
//     "FDK_AAC"    -> "FDKAACAudioEncoderSource"
//     "FFMPEG_AAC" -> "FFmpegAACAudioEncoderSource"
//     "LYRAX_OPUS" -> "LyraxOpusAudioEncoderSource"
//   Passing raw "FAAC", "FFMEPG_AAC", or "aac" misses the C++ map and sets name:"", failing with
//   OUTPUT_INVALID_AUDIO_CODEC (code 16 / stream_director error 3).
const AUDIO_ENCODER_ENUM_NORMALIZATION = Object.freeze({
  FAAC: 'FDK_AAC',
  FDK_AAC: 'FDK_AAC',
  'FDK-AAC': 'FDK_AAC',
  FDKAACAUDIOENCODERSOURCE: 'FDK_AAC',
  FFMEPG_AAC: 'FFMPEG_AAC',
  FFMPEG_AAC: 'FFMPEG_AAC',
  FFMPEGAACAUDIOENCODERSOURCE: 'FFMPEG_AAC',
  LYRAX_OPUS: 'LYRAX_OPUS',
});

function normalizeEnumeratedAudioEncoders(enumeratedAudioEncoders) {
  if (!Array.isArray(enumeratedAudioEncoders)) return [];
  const out = [];
  const seen = new Set();
  for (const raw of enumeratedAudioEncoders) {
    const cleaned = String(raw || '').trim();
    if (!cleaned) continue;
    const mapped = AUDIO_ENCODER_ENUM_NORMALIZATION[cleaned.toUpperCase()] || cleaned;
    if (!seen.has(mapped)) {
      seen.add(mapped);
      out.push(mapped);
    }
  }
  return out;
}

function normalizeVideoCodecLabel(rawCodec, encoderName) {
  const s = String(rawCodec || '');
  if (s === '\u0001' || s === '1' || /^hevc|h265/i.test(s.trim())) {
    return 'hevc';
  }
  if (s === '\u0000' || s === '0' || /^h264|avc/i.test(s.trim())) {
    return 'h264';
  }
  const stripped = s.replace(/[\x00-\x1F\x7F]+/g, '').trim();
  if (stripped) return stripped;
  return /HEVC|H265|ByteVC1/i.test(String(encoderName || '')) ? 'hevc' : 'h264';
}

function resolveAudioEncoder(enumeratedAudioEncoders, requestedName, requestedBitrateKbps = 160) {
  const list = normalizeEnumeratedAudioEncoders(enumeratedAudioEncoders);
  const reqRaw = String(requestedName || '').trim();
  const reqMapped = reqRaw
    ? AUDIO_ENCODER_ENUM_NORMALIZATION[reqRaw.toUpperCase()] || reqRaw
    : '';
  const reqUpper = reqMapped.toUpperCase();
  const bitrate = Math.max(32, Math.round(Number(requestedBitrateKbps) || 160));

  let codecName = '';
  if (reqMapped && reqUpper !== 'AUTO' && reqUpper !== 'AAC') {
    const exact = list.find((item) => item === reqMapped);
    const ci = list.find((item) => item.toUpperCase() === reqUpper);
    if (exact) {
      codecName = exact;
    } else if (ci) {
      codecName = ci;
    } else if (reqMapped === 'FDK_AAC' || reqMapped === 'FFMPEG_AAC') {
      codecName = reqMapped;
    }
  }

  if (!codecName) {
    if (list.includes('FDK_AAC')) {
      codecName = 'FDK_AAC';
    } else if (list.includes('FFMPEG_AAC')) {
      codecName = 'FFMPEG_AAC';
    } else if (list.length > 0) {
      codecName = list[0];
    } else {
      codecName = 'FDK_AAC';
    }
  }

  return { codecName, bitrate };
}

function resolveVideoEncoder(enumeratedVideoEncoders, requestedName, requestedBitrateKbps = 6000) {
  const rawList = Array.isArray(enumeratedVideoEncoders)
    ? enumeratedVideoEncoders
        .map((item) => {
          if (typeof item === 'string') {
            const trimmed = item.trim();
            return {
              name: trimmed,
              codec: normalizeVideoCodecLabel('', trimmed),
              hardware: !/^ByteVC|_SW$/i.test(trimmed),
            };
          }
          if (!item || typeof item !== 'object') return null;
          const name = String(item.name || '').trim();
          if (!name) return null;
          return {
            name,
            codec: normalizeVideoCodecLabel(item.codec, name),
            hardware: Boolean(item.hardware),
          };
        })
        .filter(Boolean)
    : [];

  const enabledList = rawList.filter((item) => !DISABLED_VIDEO_ENCODERS.has(item.name));
  const list = enabledList.length > 0 ? enabledList : rawList;
  const bitrate = Math.max(300, Math.round(Number(requestedBitrateKbps) || 6000));

  const findByName = (candidate) => {
    if (!candidate) return null;
    const upper = candidate.toUpperCase();
    return (
      list.find((item) => item.name === candidate) ||
      list.find((item) => item.name.toUpperCase() === upper) ||
      null
    );
  };

  const pickFromPriority = (priorityNames) => {
    for (const name of priorityNames) {
      const hit = findByName(name);
      if (hit) return hit;
    }
    return null;
  };

  const req = String(requestedName || '').trim();
  const reqUpper = req.toUpperCase();
  let chosen = null;

  if (!req || reqUpper === 'AUTO' || reqUpper === 'DEFAULT' || reqUpper === 'H264' || reqUpper === 'AVC') {
    chosen = pickFromPriority(H264_ENCODER_PRIORITY);
  } else if (reqUpper === 'HEVC' || reqUpper === 'H265') {
    chosen = pickFromPriority(HEVC_ENCODER_PRIORITY) || pickFromPriority(H264_ENCODER_PRIORITY);
  } else if (reqUpper === 'SOFTWARE' || reqUpper === 'SOFT' || reqUpper === 'CPU' || reqUpper === 'X264') {
    chosen = pickFromPriority(SOFTWARE_ENCODER_PRIORITY) || pickFromPriority(H264_ENCODER_PRIORITY);
  } else if (reqUpper === 'NVENC') {
    chosen =
      pickFromPriority(['H264_NVENC_EX', 'H264_NVENC', 'HEVC_NVENC_EX', 'HEVC_NVENC']) ||
      pickFromPriority(H264_ENCODER_PRIORITY);
  } else if (reqUpper === 'QSV' || reqUpper === 'INTEL') {
    chosen =
      pickFromPriority(['H264_QSV', 'HEVC_QSV']) || pickFromPriority(H264_ENCODER_PRIORITY);
  } else if (reqUpper === 'AMF' || reqUpper === 'AMD') {
    chosen =
      pickFromPriority(['H264_AMF_EX', 'H264_AMF', 'HEVC_AMF_EX', 'HEVC_AMF']) ||
      pickFromPriority(H264_ENCODER_PRIORITY);
  } else {
    chosen = findByName(req);
    if (!chosen && !reqUpper.endsWith('_EX') && !DISABLED_VIDEO_ENCODERS.has(`${reqUpper}_EX`)) {
      chosen = findByName(`${req}_EX`);
    }
    if (!chosen && reqUpper.endsWith('_EX')) {
      chosen = findByName(req.slice(0, -3));
    }
    if (!chosen) {
      chosen = pickFromPriority(H264_ENCODER_PRIORITY);
    }
  }

  if (!chosen && list.length > 0) {
    chosen = list[0];
  }

  const codecName = chosen ? chosen.name : 'ByteVC0';
  const baseKey = codecName.replace(/_EX$/, '');
  const encodeParam =
    DEFAULT_VIDEO_ENCODER_CONFIGS[codecName] ||
    DEFAULT_VIDEO_ENCODER_CONFIGS[baseKey] ||
    DEFAULT_VIDEO_ENCODER_CONFIGS.ByteVC0;

  return {
    codecName,
    bitrate,
    codecParamJson: JSON.stringify(encodeParam),
    hardware: chosen ? Boolean(chosen.hardware) : false,
    codec: chosen ? String(chosen.codec || '') : '',
  };
}

function normalizeStartStreamConfig(params = {}, resolvedVideoCodec, resolvedAudioCodec) {
  const rawInput =
    typeof params.streamConfigJson === 'string'
      ? JSON.parse(params.streamConfigJson)
      : params.streamConfig && typeof params.streamConfig === 'object'
        ? params.streamConfig
        : {};

  const streamCfg = JSON.parse(JSON.stringify(rawInput));
  const width = Number(params.width) || 1920;
  const height = Number(params.height) || 1080;
  const isPortrait =
    typeof params.isPortrait === 'boolean' ? params.isPortrait : height > width;
  const topicType =
    params.isGameTopic !== undefined
      ? params.isGameTopic === false
        ? 0
        : 1
      : streamCfg.topicType === 0
        ? 0
        : 1;

  const videoBitrate =
    Number(params.bitrateKbps) ||
    Number(streamCfg.videoCodec && streamCfg.videoCodec.bitrate) ||
    (resolvedVideoCodec && resolvedVideoCodec.bitrate) ||
    6000;
  const audioBitrate =
    Number(params.audioBitrateKbps) ||
    Number(streamCfg.audioCodec && streamCfg.audioCodec.bitrate) ||
    (resolvedAudioCodec && resolvedAudioCodec.bitrate) ||
    160;

  const videoCodecName =
    (resolvedVideoCodec && resolvedVideoCodec.codecName) ||
    (streamCfg.videoCodec && streamCfg.videoCodec.codecName) ||
    'ByteVC0';
  const videoCodecParamJson =
    (resolvedVideoCodec && resolvedVideoCodec.codecParamJson) ||
    (streamCfg.videoCodec && streamCfg.videoCodec.codecParamJson) ||
    JSON.stringify(
      DEFAULT_VIDEO_ENCODER_CONFIGS[videoCodecName] || DEFAULT_VIDEO_ENCODER_CONFIGS.ByteVC0
    );
  const audioCodecName =
    (resolvedAudioCodec && resolvedAudioCodec.codecName) ||
    (streamCfg.audioCodec && streamCfg.audioCodec.codecName) ||
    'FDK_AAC';

  streamCfg.videoModelId = 0;
  streamCfg.codecId = String(streamCfg.codecId || 'VIDEO_CODEC_ID_0');
  streamCfg.audioTrack = Number(streamCfg.audioTrack) > 0 ? Number(streamCfg.audioTrack) : 1;
  streamCfg.flvMetadataOrientation = isPortrait ? 'vertical' : 'horizontal';
  streamCfg.topicType = topicType;

  streamCfg.videoCodec = {
    codecName: videoCodecName,
    bitrate: Math.max(300, Math.round(videoBitrate)),
    codecParamJson: videoCodecParamJson,
  };

  streamCfg.audioCodec = {
    codecName: audioCodecName,
    bitrate: Math.max(32, Math.round(audioBitrate)),
  };

  // Use ABR_SENSITIVE (2) with a wider 30% minimum bitrate floor so MediaSDK sheds bitrate
  // rapidly during signal dips before TCP/FLV send queues accumulate multi-second delay.
  const floorBitrate = Math.max(400, Math.round(streamCfg.videoCodec.bitrate * 0.3));
  if (!streamCfg.strategy || typeof streamCfg.strategy !== 'object') {
    streamCfg.strategy = {
      strategy: 2, // ABR_SENSITIVE
      minBitrate: floorBitrate,
      offset: 0,
    };
  } else {
    const curStrat = Number(streamCfg.strategy.strategy);
    if (!Number.isFinite(curStrat) || curStrat <= 1) {
      streamCfg.strategy.strategy = 2; // ABR_SENSITIVE
    }
    const curMin = Number(streamCfg.strategy.minBitrate);
    if (!Number.isFinite(curMin) || curMin <= 0 || curMin > floorBitrate) {
      streamCfg.strategy.minBitrate = floorBitrate;
    }
    if (!Number.isFinite(Number(streamCfg.strategy.offset))) {
      streamCfg.strategy.offset = 0;
    }
  }

  if (streamCfg.streamInfo && typeof streamCfg.streamInfo === 'object') {
    if (params.roomId && !streamCfg.streamInfo.cipher) {
      streamCfg.streamInfo.cipher = String(params.roomId);
    }
    if (params.rtpTokenMap && !streamCfg.streamInfo.rtpTokenMap) {
      streamCfg.streamInfo.rtpTokenMap =
        typeof params.rtpTokenMap === 'string'
          ? params.rtpTokenMap
          : JSON.stringify(params.rtpTokenMap);
    }
  }

  if (streamCfg.fallbackStreamInfo == null) {
    delete streamCfg.fallbackStreamInfo;
  }
  if (streamCfg.audioSubTrack == null) {
    delete streamCfg.audioSubTrack;
  }

  return streamCfg;
}

function classifyStreamEvent(evt = {}) {
  const action = Number(evt.action) || 0;
  const code = Number(evt.code) || 0;
  const extra = String(evt.extra || '').trim();
  const fallbackType = Number(evt.fallbackType) || 0;
  const actionName = STREAM_OUTPUT_ACTION_NAMES[action] || `ACTION_${action}`;
  const codeName = STREAM_OUTPUT_CODE_NAMES[code] || `CODE_${code}`;
  const detailSuffix = extra ? `: ${extra}` : '';

  if (action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_ENCODE_FAILED) {
    return {
      status: 'error',
      isFatal: true,
      action,
      code,
      actionName,
      codeName,
      errorMessage: `MediaSDK encoder failed (${codeName}${detailSuffix})`,
    };
  }

  if (IMMEDIATE_FATAL_STREAM_CODES.has(code)) {
    return {
      status: 'error',
      isFatal: true,
      action,
      code,
      actionName,
      codeName,
      errorMessage: `MediaSDK stream failed (${codeName}${detailSuffix})`,
    };
  }

  if (CONNECT_FAILURE_STREAM_CODES.has(code)) {
    const isTryingFallback =
      action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_FALLBACK ||
      action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_RECONNECTING ||
      (fallbackType > 0 && action !== STREAM_OUTPUT_ACTION.OUTPUT_ACTION_DISCONNECTED);
    if (isTryingFallback) {
      return {
        status: 'reconnecting',
        isFatal: false,
        action,
        code,
        actionName,
        codeName,
        errorMessage: null,
      };
    }
    return {
      status: 'error',
      isFatal: true,
      action,
      code,
      actionName,
      codeName,
      errorMessage: `MediaSDK ingest connection failed (${codeName}${detailSuffix})`,
    };
  }

  if (
    action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_CONNECTED ||
    action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_FIRST_FRAME ||
    action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_FALLBACK_SUCCESS
  ) {
    return {
      status: 'connected',
      isFatal: false,
      action,
      code,
      actionName,
      codeName,
      errorMessage: null,
    };
  }

  if (action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_DISCONNECTED) {
    if (code !== STREAM_OUTPUT_CODE.OUTPUT_SUCCESS && code !== STREAM_OUTPUT_CODE.OUTPUT_DISCONNECTED) {
      return {
        status: 'error',
        isFatal: true,
        action,
        code,
        actionName,
        codeName,
        errorMessage: `MediaSDK stream disconnected (${codeName}${detailSuffix})`,
      };
    }
    return {
      status: 'disconnected',
      isFatal: false,
      action,
      code,
      actionName,
      codeName,
      errorMessage: null,
    };
  }

  if (
    action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_CONNECTING ||
    action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_RECONNECTING ||
    action === STREAM_OUTPUT_ACTION.OUTPUT_ACTION_FALLBACK
  ) {
    return {
      status: 'connecting',
      isFatal: false,
      action,
      code,
      actionName,
      codeName,
      errorMessage: null,
    };
  }

  return {
    status: 'info',
    isFatal: false,
    action,
    code,
    actionName,
    codeName,
    errorMessage: null,
  };
}

const DEFAULT_AUDIO_DEVICE_ID = 'default';

// Provenance: TikTok LIVE Studio 1.41.2 main-bundle.js getAllAppOutputsDevices() + studio-lite self-exclusion
const SELF_AUDIO_EXCLUSION_EXES = new Set([
  'tiktok live studio.exe',
  'mediasdk_server.exe',
  'electron.exe',
  'tiktok-studio-lite.exe',
]);

function normalizeExeBasename(rawExe) {
  const s = String(rawExe || '').trim();
  if (!s) return '';
  return s.split(/[\\/]/).pop().trim().toLowerCase();
}

function normalizeHwndKey(rawHwnd) {
  if (rawHwnd === null || rawHwnd === undefined) return '';
  const s = String(rawHwnd).trim();
  if (!s || s === '0' || s === 'null' || s === 'undefined') return '';
  return s;
}

function isDefaultAudioDeviceId(rawId) {
  return String(rawId || '').trim().toLowerCase() === DEFAULT_AUDIO_DEVICE_ID;
}

function parsePositivePid(raw) {
  if (raw === null || raw === undefined) return 0;
  if (typeof raw === 'number') {
    return Number.isFinite(raw) && raw > 0 ? Math.floor(raw) : 0;
  }
  const s = String(raw).trim();
  if (!s) return 0;
  const m = /^(\d+)(?:_app_output)?$/i.exec(s);
  if (!m) return 0;
  const n = Number(m[1]);
  return Number.isSafeInteger(n) && n > 0 ? n : 0;
}

function isSelfStudioWindow(item) {
  if (!item || typeof item !== 'object') return true;
  const title = String(item.titleName || '').trim().toLowerCase();
  if (title.includes('tiktok studio lite') || title.includes('tiktok live studio lite')) {
    return true;
  }
  const exeBase = normalizeExeBasename(item.executeName || item.exePath || item.exe);
  return Boolean(
    exeBase &&
      (exeBase === 'tiktok-studio-lite.exe' ||
        exeBase.startsWith('tiktok-studio-lite.') ||
        exeBase === 'mediasdk_server.exe' ||
        exeBase === 'tiktok live studio.exe')
  );
}

const IGNORED_OS_WINDOW_TITLES = new Set([
  'program manager',
  'default ime',
  'msctfime ui',
  'windows input experience',
  'microsoft text input application',
]);

function filterEnumeratedCaptureWindows(items) {
  if (!Array.isArray(items)) return [];
  return items.filter((item) => {
    if (!item || isSelfStudioWindow(item)) return false;
    const title = String(item.titleName || '').trim();
    if (!title) return false;
    if (IGNORED_OS_WINDOW_TITLES.has(title.toLowerCase())) return false;
    return true;
  });
}

function mergeCaptureWindows(primary, secondary) {
  const out = [];
  const seen = new Set();
  const pushList = (list) => {
    for (const item of filterEnumeratedCaptureWindows(list)) {
      const hwnd = String(item.hwnd || '').trim();
      const key =
        hwnd && hwnd !== '0'
          ? `hwnd:${hwnd}`
          : `name:${normalizeExeBasename(item.executeName || item.exe)}|${String(item.titleName || '')
              .trim()
              .toLowerCase()}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(item);
    }
  };
  pushList(primary);
  pushList(secondary);
  return out;
}

function filterEnumeratedAppAudios(devices) {
  if (!Array.isArray(devices)) return [];
  const out = [];
  const seen = new Set();
  for (const item of devices) {
    if (!item || typeof item !== 'object') continue;
    const id = String(item.id || '').trim();
    if (!id || seen.has(id)) continue;
    const exeBase = normalizeExeBasename(item.exe || item.name);
    const nameBase = normalizeExeBasename(item.name);
    if (
      (exeBase && SELF_AUDIO_EXCLUSION_EXES.has(exeBase)) ||
      (nameBase && SELF_AUDIO_EXCLUSION_EXES.has(nameBase))
    ) {
      continue;
    }
    seen.add(id);
    out.push({
      id,
      name: String(item.name || '').trim(),
      exe: String(item.exe || '').trim(),
      deviceTransportType: String(item.deviceTransportType || ''),
    });
  }
  return out;
}

function resolveAudioDeviceForChannel(channel, liveAudio = {}) {
  const ch = channel && typeof channel === 'object' ? channel : {};
  const kind = String(ch.kind || 'mic').trim().toLowerCase();
  const devObj = ch.device && typeof ch.device === 'object' ? ch.device : {};
  const rawId = String(devObj.id || ch.deviceId || '').trim();

  const list =
    kind === 'speaker'
      ? Array.isArray(liveAudio.speakers)
        ? liveAudio.speakers
        : []
      : Array.isArray(liveAudio.microphones)
        ? liveAudio.microphones
        : [];
  const preferredDefault =
    kind === 'speaker' ? liveAudio.defaultOutput || null : liveAudio.defaultInput || null;

  if (isDefaultAudioDeviceId(rawId)) {
    const chosen =
      (preferredDefault && String(preferredDefault.id || '').trim() ? preferredDefault : null) ||
      list.find((d) => d && String(d.id || '').trim()) ||
      null;
    if (!chosen) {
      return { resolved: false, usesDefault: true, device: null, deviceId: '' };
    }
    const resolvedId = String(chosen.id).trim();
    return {
      resolved: true,
      usesDefault: true,
      deviceId: resolvedId,
      device: {
        id: resolvedId,
        name: String(chosen.name || devObj.name || ''),
        deviceTransportType: String(chosen.deviceTransportType || ''),
      },
    };
  }

  if (!rawId) {
    return { resolved: false, usesDefault: false, device: null, deviceId: '' };
  }

  const liveMatch = list.find((d) => d && String(d.id || '').trim() === rawId) || null;
  const resolvedDevice = liveMatch
    ? {
        ...devObj,
        id: rawId,
        name: String(liveMatch.name || devObj.name || ''),
        deviceTransportType: String(
          liveMatch.deviceTransportType || devObj.deviceTransportType || ''
        ),
      }
    : {
        ...devObj,
        id: rawId,
        name: String(devObj.name || ''),
      };

  return {
    resolved: true,
    usesDefault: false,
    deviceId: rawId,
    device: resolvedDevice,
  };
}

function resolveAppAudioTarget(channel, liveContext = {}) {
  const ch = channel && typeof channel === 'object' ? channel : {};
  const target = ch.target && typeof ch.target === 'object' ? ch.target : {};
  const devObj = ch.device && typeof ch.device === 'object' ? ch.device : {};

  const targetPid = parsePositivePid(target.pid) || parsePositivePid(devObj.id);
  const rawExe =
    target.exeName ||
    devObj.exe ||
    (/\.exe$/i.test(String(devObj.name || '').trim()) ? devObj.name : '');
  const targetExe = normalizeExeBasename(rawExe);
  const targetTitle = String(target.windowTitle || '').trim().toLowerCase();
  const fallbackName = String(
    target.exeName || devObj.name || ch.name || (targetPid ? `PID ${targetPid}` : '')
  ).trim();

  const appAudios = Array.isArray(liveContext.appAudios)
    ? liveContext.appAudios.filter((a) => a && parsePositivePid(a.id) > 0)
    : [];
  const allWindows = [
    ...(Array.isArray(liveContext.games) ? liveContext.games : []),
    ...(Array.isArray(liveContext.windows) ? liveContext.windows : []),
  ].filter((w) => w && parsePositivePid(w.pid) > 0);
  const isPidAlive = typeof liveContext.isPidAlive === 'function' ? liveContext.isPidAlive : null;

  const appExeMatches = (entry, wantExe) => {
    if (!wantExe) return true;
    const e1 = normalizeExeBasename(entry.exe);
    const e2 = normalizeExeBasename(entry.name);
    return e1 === wantExe || e2 === wantExe;
  };

  const titleScoreForPid = (pidNum) => {
    if (!targetTitle) return 0;
    let best = 0;
    for (const w of allWindows) {
      if (parsePositivePid(w.pid) !== pidNum) continue;
      const t = String(w.titleName || '').trim().toLowerCase();
      if (!t) continue;
      if (t === targetTitle) return 3;
      if (t.includes(targetTitle) || targetTitle.includes(t)) best = Math.max(best, 2);
    }
    return best;
  };

  const buildResult = (pidNum, name, exe, matchedVia) => {
    const pidStr = String(pidNum);
    const outDev = {
      id: pidStr,
      name: String(name || fallbackName || pidStr),
    };
    if (exe) outDev.exe = String(exe);
    return {
      resolved: true,
      pid: pidStr,
      deviceId: pidStr,
      device: outDev,
      matchedVia,
      reResolved: targetPid > 0 && pidNum !== targetPid,
    };
  };

  // 1. Exact PID in live EnumAppAudio (confirming exe matches when exeName is specified)
  if (targetPid > 0) {
    const exactApp = appAudios.find(
      (a) => parsePositivePid(a.id) === targetPid && appExeMatches(a, targetExe)
    );
    if (exactApp) {
      return buildResult(targetPid, exactApp.name || fallbackName, exactApp.exe || '', 'appAudioPid');
    }
  }

  // 2. Live EnumAppAudio by exeName (handles restarted games with a new PID)
  if (targetExe) {
    const exeApps = appAudios.filter((a) => appExeMatches(a, targetExe));
    if (exeApps.length > 0) {
      let bestApp = exeApps[0];
      if (exeApps.length > 1 && targetTitle) {
        let bestScore = titleScoreForPid(parsePositivePid(bestApp.id));
        for (const cand of exeApps.slice(1)) {
          const sc = titleScoreForPid(parsePositivePid(cand.id));
          if (sc > bestScore) {
            bestScore = sc;
            bestApp = cand;
          }
        }
      }
      return buildResult(
        parsePositivePid(bestApp.id),
        bestApp.name || fallbackName,
        bestApp.exe || '',
        'appAudioExe'
      );
    }
  }

  // 3. Exact PID in live windows/games (for processes that haven't played audio yet)
  if (targetPid > 0) {
    const exactWin = allWindows.find(
      (w) =>
        parsePositivePid(w.pid) === targetPid &&
        (!targetExe || normalizeExeBasename(w.executeName) === targetExe)
    );
    if (exactWin) {
      return buildResult(
        targetPid,
        exactWin.executeName || fallbackName,
        exactWin.executeName || '',
        'windowPid'
      );
    }
  }

  // 4. Live windows/games by exeName (preferring windowTitle match)
  if (targetExe) {
    const exeWins = allWindows.filter((w) => normalizeExeBasename(w.executeName) === targetExe);
    if (exeWins.length > 0) {
      let bestWin = exeWins[0];
      if (targetTitle) {
        const exactTitleWin = exeWins.find(
          (w) => String(w.titleName || '').trim().toLowerCase() === targetTitle
        );
        const partialTitleWin =
          exactTitleWin ||
          exeWins.find((w) => {
            const t = String(w.titleName || '').trim().toLowerCase();
            return t.length >= 3 && (t.includes(targetTitle) || targetTitle.includes(t));
          });
        if (partialTitleWin) bestWin = partialTitleWin;
      }
      return buildResult(
        parsePositivePid(bestWin.pid),
        bestWin.executeName || fallbackName,
        bestWin.executeName || '',
        'windowExe'
      );
    }
  }

  // 5. Live EnumAppAudio by display name when exeName wasn't provided
  const looseName = String(devObj.name || target.windowTitle || '').trim().toLowerCase();
  if (!targetExe && looseName) {
    const byName = appAudios.find((a) => String(a.name || '').trim().toLowerCase() === looseName);
    if (byName) {
      return buildResult(
        parsePositivePid(byName.id),
        byName.name || fallbackName,
        byName.exe || '',
        'appAudioName'
      );
    }
  }

  // 6. Direct PID fallback (e.g. freshly started windowless process playing audio via ProcessLoopback)
  if (targetPid > 0) {
    const alive = isPidAlive ? Boolean(isPidAlive(targetPid)) : true;
    if (alive) {
      return buildResult(targetPid, fallbackName, String(target.exeName || devObj.exe || ''), 'directPid');
    }
  }

  return {
    resolved: false,
    pid: '',
    deviceId: '',
    device: null,
    matchedVia: 'none',
    reResolved: false,
  };
}

function normalizeAudioOptions(ansOption, agcOption) {
  let ans = Number.isFinite(Number(ansOption)) ? Math.round(Number(ansOption)) : 0;
  if (ans === 4) ans = 5; // AUDIO_ANS_OPTION: 0=CLOSE, 1=LOW, 2=MEDIUM, 3=HIGH, 5=AUTO
  if (![0, 1, 2, 3, 5].includes(ans)) ans = 0;

  let agc = Number.isFinite(Number(agcOption)) ? Math.round(Number(agcOption)) : 1;
  if (![0, 1, 2].includes(agc)) agc = 1; // AUDIO_AGC_OPTION: 0=AUTO, 1=CLOSE, 2=OPEN

  return { ansOption: ans, agcOption: agc };
}


function normalizeAudioMonitorType(val) {
  const n = Number(val);
  if (n === 1 || n === 2 || n === 3) return n;
  const s = String(val || '').trim().toLowerCase();
  if (s === 'monitor_only' || s === 'device') return 2; // AUDIO_MONITOR_DEVICE
  if (s === 'monitor_and_output' || s === 'both') return 3; // AUDIO_MONITOR_STREAM_AND_DEVICE
  return 1; // AUDIO_MONITOR_STREAM (Monitor Off / Stream Only)
}

// Verified against ls_audio.AUDIO_AEC_OPTION in mediasdk_proto.json (0=CLOSE, 1=OPEN, 2=AUTO)
function normalizeAecOption(val) {
  if (typeof val === 'boolean') return val ? 1 : 0;
  const n = Number(val);
  if (n === 0 || n === 1 || n === 2) return n;
  const s = String(val || '').trim().toLowerCase();
  if (s === 'open' || s === 'on') return 1;
  if (s === 'auto') return 2;
  return 0;
}

function clampFinite(val, min, max, fallback) {
  const n = Number(val);
  if (!Number.isFinite(n)) return fallback;
  return Math.max(min, Math.min(max, n));
}

function buildAudioSettingParam(ch = {}) {
  const param = {
    volume: clampFinite(ch.volume !== undefined ? ch.volume : 1, 0, 2, 1),
    mute: Boolean(ch.muted),
    syncOffset: Math.max(0, Math.min(5000, Math.round(Number(ch.syncOffsetMs) || 0))),
    downMixMono: Boolean(ch.mono),
    balanceing: clampFinite(ch.balance !== undefined ? ch.balance : 0, -1, 1, 0),
    monitorType: normalizeAudioMonitorType(ch.monitorType),
  };
  return param;
}

// Verified against ls_fav.CreateParam in mediasdk_proto.json & 26898.5f49eb22.js

function buildRecordStreamConfig({
  streamId,
  outputPath,
  width = 1920,
  height = 1080,
  bitrateKbps = 8000,
  audioBitrateKbps = 160,
  preferredVideoCodec = '',
  preferredAudioCodec = 'FDK_AAC',
  availableVideoEncoders = [],
  availableAudioEncoders = [],
} = {}) {
  const cleanPath = String(outputPath || '').trim();
  if (!cleanPath) {
    throw new Error('Recording output path is required');
  }
  const resolvedVideo = resolveVideoEncoder(preferredVideoCodec, availableVideoEncoders);
  const resolvedAudio = resolveAudioEncoder(preferredAudioCodec, availableAudioEncoders);
  const vBitrate = Math.max(1500, Math.min(50000, Math.round(Number(bitrateKbps) || 8000)));
  const aBitrate = Math.max(64, Math.min(320, Math.round(Number(audioBitrateKbps) || 160)));
  const sid = String(streamId || `rec_${Date.now()}`);
  return {
    streamConfig: {
      videoModelId: 0,
      streamId: sid,
      streamInfo: {
        type: 2, // STREAM_RECORD_FFMPEG
        url: cleanPath,
      },
      codecId: resolvedVideo.codecId,
      audioTrack: 1, // AUDIO_TRACK_0
      videoCodec: {
        codecName: resolvedVideo.codecName,
        bitrate: vBitrate,
        codecParamJson: resolvedVideo.codecParamJson || '',
      },
      audioCodec: {
        codecName: resolvedAudio.codecName,
        bitrate: aBitrate,
      },
      strategy: {
        strategy: 1, // ABR_COMMON
        minBitrate: Math.max(1000, Math.round(vBitrate * 0.5)),
        offset: 0,
      },
    },
    resolvedVideo,
    resolvedAudio,
    width: Math.max(16, Math.round(Number(width) || 1920)),
    height: Math.max(16, Math.round(Number(height) || 1080)),
  };
}

// Verified against ls_canvasfilter.TransitionFilter in mediasdk_proto.json

function detectDefaultAudioChanges(channelEntries, defaultMicDevice, defaultSpeakerDevice) {
  const changes = [];
  const micId =
    defaultMicDevice && defaultMicDevice.id ? String(defaultMicDevice.id).trim() : '';
  const spkId =
    defaultSpeakerDevice && defaultSpeakerDevice.id
      ? String(defaultSpeakerDevice.id).trim()
      : '';

  for (const [clientAid, entry] of channelEntries || []) {
    if (!entry || !entry.usesDefault) continue;
    const kind = String(entry.kind || '').toLowerCase();
    if (kind === 'mic' && micId && String(entry.deviceId || '') !== micId) {
      changes.push({ clientAid, kind: 'mic', newDevice: defaultMicDevice, newDeviceId: micId });
    } else if (kind === 'speaker' && spkId && String(entry.deviceId || '') !== spkId) {
      changes.push({
        clientAid,
        kind: 'speaker',
        newDevice: defaultSpeakerDevice,
        newDeviceId: spkId,
      });
    }
  }
  return changes;
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/17507.154fdf0e.js, 97933.e38cb75f.js,
// 28732.2638f707.js, 40693.87793bf9.js, async/97291.67755e8f.js, async/8504.a255e9e0.js

module.exports = {
  BLOAT_EXCLUSIONS,
  PROTO_TO_OBJECT_OPTS,
  DEFAULT_VIDEO_ENCODER_CONFIGS,
  H264_ENCODER_PRIORITY,
  HEVC_ENCODER_PRIORITY,
  STREAM_OUTPUT_ACTION,
  STREAM_OUTPUT_CODE,
  DEFAULT_AUDIO_DEVICE_ID,
  isDefaultAudioDeviceId,
  normalizeExeBasename,
  normalizeHwndKey,
  parsePositivePid,
  isSelfStudioWindow,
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
  normalizeAudioMonitorType,
  normalizeAecOption,
  clampFinite,
  buildAudioSettingParam,
  buildRecordStreamConfig,
};
