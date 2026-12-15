'use strict';

const crypto = require('node:crypto');

const YOUTUBE_DEFAULT_RTMP_URL = 'rtmp://a.rtmp.youtube.com/live2';
const YOUTUBE_OAUTH_AUTH_URL = 'https://accounts.google.com/o/oauth2/v2/auth';
const YOUTUBE_OAUTH_TOKEN_URL = 'https://oauth2.googleapis.com/token';
const YOUTUBE_OAUTH_REVOKE_URL = 'https://oauth2.googleapis.com/revoke';
const YOUTUBE_API_BASE = 'https://www.googleapis.com/youtube/v3';
const YOUTUBE_UPLOAD_BASE = 'https://www.googleapis.com/upload/youtube/v3';
const YOUTUBE_OAUTH_SCOPES = Object.freeze([
  'https://www.googleapis.com/auth/youtube',
  'https://www.googleapis.com/auth/userinfo.profile',
]);
const YOUTUBE_PRIVACY_VALUES = Object.freeze(['public', 'unlisted', 'private']);
const YOUTUBE_LATENCY_VALUES = Object.freeze(['normal', 'low', 'ultraLow']);
const YOUTUBE_MAX_THUMBNAIL_BYTES = 2 * 1024 * 1024; // 2 MB YouTube API limit
const YOUTUBE_DEFAULT_CATEGORY_ID = '20'; // Gaming

function base64UrlEncode(buf) {
  return Buffer.from(buf)
    .toString('base64')
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/g, '');
}

function generatePkcePair() {
  const codeVerifier = base64UrlEncode(crypto.randomBytes(32));
  const codeChallenge = base64UrlEncode(
    crypto.createHash('sha256').update(codeVerifier).digest()
  );
  return { codeVerifier, codeChallenge };
}

function buildGoogleAuthUrl({ clientId, redirectUri, state, codeChallenge, scopes } = {}) {
  const cleanClientId = String(clientId || '').trim();
  const cleanRedirect = String(redirectUri || '').trim();
  if (!cleanClientId) throw new Error('Google OAuth Client ID is required');
  if (!cleanRedirect) throw new Error('OAuth redirect URI is required');

  const url = new URL(YOUTUBE_OAUTH_AUTH_URL);
  url.searchParams.set('client_id', cleanClientId);
  url.searchParams.set('redirect_uri', cleanRedirect);
  url.searchParams.set('response_type', 'code');
  url.searchParams.set(
    'scope',
    (Array.isArray(scopes) && scopes.length > 0 ? scopes : YOUTUBE_OAUTH_SCOPES).join(' ')
  );
  url.searchParams.set('access_type', 'offline');
  url.searchParams.set('prompt', 'consent');
  url.searchParams.set('include_granted_scopes', 'true');
  if (state) url.searchParams.set('state', String(state));
  if (codeChallenge) {
    url.searchParams.set('code_challenge', String(codeChallenge));
    url.searchParams.set('code_challenge_method', 'S256');
  }
  return url.toString();
}

function parseOAuthCallbackQuery(requestUrl) {
  const parsed = new URL(String(requestUrl || '/'), 'http://127.0.0.1');
  return {
    pathname: parsed.pathname,
    code: String(parsed.searchParams.get('code') || '').trim(),
    state: String(parsed.searchParams.get('state') || '').trim(),
    error: String(parsed.searchParams.get('error') || '').trim(),
    errorDescription: String(parsed.searchParams.get('error_description') || '').trim(),
  };
}

function parseGoogleOAuthClientCredentials(input) {
  if (!input) return { clientId: '', clientSecret: '' };
  if (typeof input === 'string') {
    const trimmed = input.trim();
    if (!trimmed) return { clientId: '', clientSecret: '' };
    if (trimmed.startsWith('{')) {
      try {
        return parseGoogleOAuthClientCredentials(JSON.parse(trimmed));
      } catch {
        return { clientId: '', clientSecret: '' };
      }
    }
    return { clientId: trimmed, clientSecret: '' };
  }
  if (typeof input !== 'object') return { clientId: '', clientSecret: '' };
  const root = input.installed || input.web || input;
  const clientId = String(root.client_id || root.clientId || '').trim();
  const clientSecret = String(root.client_secret || root.clientSecret || '').trim();
  return { clientId, clientSecret };
}

function maskClientIdPreview(clientId) {
  const clean = String(clientId || '').trim();
  if (!clean) return '';
  if (clean.length <= 16) return `${clean.slice(0, 4)}...`;
  return `${clean.slice(0, 10)}...${clean.slice(-14)}`;
}

function normalizeYoutubePrivacy(val) {
  const s = String(val || '').trim().toLowerCase();
  if (s === 'unlisted') return 'unlisted';
  if (s === 'private') return 'private';
  return 'public';
}

function normalizeYoutubeLatency(val) {
  const s = String(val || '').trim().toLowerCase();
  if (s === 'normal') return 'normal';
  if (s === 'ultralow' || s === 'ultra_low' || s === 'ultra-low') return 'ultraLow';
  return 'low';
}

function normalizeYoutubeIngest(rtmpUrl, streamKey) {
  const rawUrl = String(rtmpUrl || '').trim() || YOUTUBE_DEFAULT_RTMP_URL;
  const key = String(streamKey || '').trim().replace(/^\/+/, '');
  if (!key) {
    throw new Error('YouTube Stream Key is required');
  }

  let baseUrl = rawUrl.replace(/\/+$/, '');
  const lower = baseUrl.toLowerCase();
  if (!lower.startsWith('rtmp://') && !lower.startsWith('rtmps://')) {
    throw new Error('YouTube RTMP URL must start with rtmp:// or rtmps://');
  }

  // If user pasted full URL including key into rtmpUrl and also passed same key, avoid duplicating
  if (baseUrl.endsWith(`/${key}`)) {
    baseUrl = baseUrl.slice(0, -(key.length + 1));
  }

  const fullUrl = `${baseUrl}/${key}`;
  const isRtmps = lower.startsWith('rtmps://');
  return { baseUrl, key, fullUrl, isRtmps };
}

function adjustCodecParamForYoutube(codecParamJson) {
  let obj = {};
  if (typeof codecParamJson === 'string' && codecParamJson.trim()) {
    try {
      const parsed = JSON.parse(codecParamJson);
      if (parsed && typeof parsed === 'object') obj = { ...parsed };
    } catch {
      obj = {};
    }
  }
  // YouTube recommends a 2-second keyframe interval for stable ingest while keeping low-latency CBR.
  if (!Number.isFinite(Number(obj.key_sec)) || Number(obj.key_sec) < 1 || Number(obj.key_sec) > 4) {
    obj.key_sec = 2;
  }
  return JSON.stringify(obj);
}

function buildYoutubeStreamConfig({
  streamId,
  rtmpUrl,
  streamKey,
  width = 1920,
  height = 1080,
  bitrateKbps = 6000,
  audioBitrateKbps = 160,
  isPortrait,
  codecId = 'VIDEO_CODEC_ID_0',
  resolvedVideo,
  resolvedAudio,
} = {}) {
  const ingest = normalizeYoutubeIngest(rtmpUrl, streamKey);
  const w = Math.max(16, Math.round(Number(width) || 1920));
  const h = Math.max(16, Math.round(Number(height) || 1080));
  const portrait = typeof isPortrait === 'boolean' ? isPortrait : h > w;

  const vBitrate = Math.max(500, Math.min(51000, Math.round(Number(bitrateKbps) || 6000)));
  const aBitrate = Math.max(64, Math.min(320, Math.round(Number(audioBitrateKbps) || 160)));
  const videoCodecName = (resolvedVideo && resolvedVideo.codecName) || 'ByteVC0';
  const audioCodecName = (resolvedAudio && resolvedAudio.codecName) || 'FDK_AAC';
  const codecParamJson = adjustCodecParamForYoutube(
    resolvedVideo && resolvedVideo.codecParamJson
  );

  const sid = String(streamId || `yt_${Date.now()}`).trim();
  return {
    streamConfig: {
      videoModelId: 0,
      streamId: sid,
      streamInfo: {
        fullUrl: ingest.fullUrl,
        url: ingest.baseUrl,
        key: ingest.key,
        reconnectCount: 5,
        reconnectTime: 5,
        type: ingest.isRtmps ? 8 : 1, // STREAM_TYPE_LIVE_BYTE_RTMPS (8) or STREAM_TYPE_LIVE_RTMP (1)
        cdnIps: '',
        delay: 0,
      },
      codecId: String(codecId || 'VIDEO_CODEC_ID_0'),
      audioTrack: 1, // AUDIO_TRACK_0
      flvMetadataOrientation: portrait ? 'vertical' : 'horizontal',
      videoCodec: {
        codecName: videoCodecName,
        bitrate: vBitrate,
        codecParamJson,
      },
      audioCodec: {
        codecName: audioCodecName,
        bitrate: aBitrate,
      },
      strategy: {
        strategy: 1, // ABR_COMMON
        minBitrate: Math.max(500, Math.round(vBitrate * 0.5)),
        offset: 0,
      },
    },
    ingest,
    width: w,
    height: h,
  };
}

function buildYoutubeBroadcastInsertBody({
  title,
  description = '',
  privacyStatus = 'public',
  latencyPreference = 'low',
  madeForKids = false,
  enableDvr = true,
  enableAutoStart = true,
  enableAutoStop = true,
  scheduledStartTime,
} = {}) {
  const cleanTitle = String(title || 'Live Stream').trim().slice(0, 100) || 'Live Stream';
  const startIso =
    typeof scheduledStartTime === 'string' && scheduledStartTime.trim()
      ? scheduledStartTime.trim()
      : new Date().toISOString();
  return {
    snippet: {
      title: cleanTitle,
      description: String(description || '').trim().slice(0, 5000),
      scheduledStartTime: startIso,
    },
    status: {
      privacyStatus: normalizeYoutubePrivacy(privacyStatus),
      selfDeclaredMadeForKids: Boolean(madeForKids),
    },
    contentDetails: {
      enableAutoStart: enableAutoStart !== false,
      enableAutoStop: enableAutoStop !== false,
      enableDvr: enableDvr !== false,
      latencyPreference: normalizeYoutubeLatency(latencyPreference),
      recordFromStart: true,
    },
  };
}

function buildYoutubeVideoCategoryUpdateBody({
  broadcastId,
  title,
  description = '',
  categoryId = YOUTUBE_DEFAULT_CATEGORY_ID,
} = {}) {
  const id = String(broadcastId || '').trim();
  if (!id) throw new Error('broadcastId is required');
  const cleanCat = /^\d+$/.test(String(categoryId || '').trim())
    ? String(categoryId).trim()
    : YOUTUBE_DEFAULT_CATEGORY_ID;
  return {
    id,
    snippet: {
      title: String(title || 'Live Stream').trim().slice(0, 100) || 'Live Stream',
      description: String(description || '').trim().slice(0, 5000),
      categoryId: cleanCat,
    },
  };
}

function detectThumbnailMime(filePath, buf) {
  if (!Buffer.isBuffer(buf) || buf.length < 8) {
    throw new Error('Thumbnail file is empty or unreadable');
  }
  if (buf.length > YOUTUBE_MAX_THUMBNAIL_BYTES) {
    throw new Error('YouTube thumbnail must be 2 MB or smaller');
  }
  // Check magic bytes first (PNG / JPEG)
  if (buf[0] === 0x89 && buf[1] === 0x50 && buf[2] === 0x4e && buf[3] === 0x47) {
    return 'image/png';
  }
  if (buf[0] === 0xff && buf[1] === 0xd8 && buf[2] === 0xff) {
    return 'image/jpeg';
  }
  const lower = String(filePath || '').toLowerCase();
  if (lower.endsWith('.png')) return 'image/png';
  if (lower.endsWith('.jpg') || lower.endsWith('.jpeg')) return 'image/jpeg';
  throw new Error('YouTube thumbnail must be a PNG or JPG image');
}

function normalizeUpcomingBroadcasts(apiResp) {
  const items = apiResp && Array.isArray(apiResp.items) ? apiResp.items : [];
  const out = [];
  for (const item of items) {
    if (!item || typeof item !== 'object') continue;
    const id = String(item.id || '').trim();
    if (!id) continue;
    const snippet = item.snippet || {};
    const status = item.status || {};
    out.push({
      id,
      title: String(snippet.title || 'Untitled Broadcast').trim(),
      description: String(snippet.description || '').trim(),
      privacyStatus: normalizeYoutubePrivacy(status.privacyStatus),
      scheduledStartTime: String(snippet.scheduledStartTime || '').trim(),
    });
  }
  return out;
}

function buildYoutubeStreamInsertBody({ title = 'TikTok Studio Lite Multistream' } = {}) {
  return {
    snippet: {
      title: String(title || 'TikTok Studio Lite Multistream').trim().slice(0, 128),
    },
    cdn: {
      frameRate: 'variable',
      ingestionType: 'rtmp',
      resolution: 'variable',
    },
    contentDetails: {
      isReusable: true,
    },
  };
}

function extractYoutubeChannelInfo(apiResp) {
  const item =
    apiResp && Array.isArray(apiResp.items) && apiResp.items.length > 0 ? apiResp.items[0] : null;
  if (!item || typeof item !== 'object') return null;
  const snippet = item.snippet || {};
  const thumbs = snippet.thumbnails || {};
  const avatarUrl =
    (thumbs.default && thumbs.default.url) ||
    (thumbs.medium && thumbs.medium.url) ||
    (thumbs.high && thumbs.high.url) ||
    '';
  return {
    channelId: String(item.id || '').trim(),
    title: String(snippet.title || '').trim(),
    handle: String(snippet.customUrl || '').trim(),
    avatarUrl: String(avatarUrl || '').trim(),
  };
}

function extractYoutubeIngestFromStream(streamItem) {
  if (!streamItem || typeof streamItem !== 'object') return null;
  const cdn = streamItem.cdn || {};
  const ingestion = cdn.ingestionInfo || {};
  const rtmpUrl = String(ingestion.ingestionAddress || '').trim();
  const streamKey = String(ingestion.streamName || '').trim();
  if (!rtmpUrl || !streamKey) return null;
  return {
    streamId: String(streamItem.id || '').trim(),
    title: String((streamItem.snippet && streamItem.snippet.title) || '').trim(),
    rtmpUrl,
    streamKey,
    status: String((streamItem.status && streamItem.status.streamStatus) || '').trim(),
  };
}

function pickReusableYoutubeStream(apiResp) {
  const items = apiResp && Array.isArray(apiResp.items) ? apiResp.items : [];
  const candidates = items
    .filter((it) => {
      const type = String((it && it.cdn && it.cdn.ingestionType) || 'rtmp').toLowerCase();
      return type === 'rtmp';
    })
    .map(extractYoutubeIngestFromStream)
    .filter(Boolean);
  if (candidates.length === 0) return null;
  // Prefer a stream previously created by this app, then any ready/inactive stream
  const own = candidates.find((c) => /tiktok studio lite/i.test(c.title));
  if (own) return own;
  const ready = candidates.find((c) => c.status === 'ready' || c.status === 'inactive');
  return ready || candidates[0];
}

function redactYoutubeStreamKey(text, streamKey) {
  let out = String(text || '');
  if (streamKey && String(streamKey).trim().length >= 4) {
    out = out.split(String(streamKey).trim()).join('[REDACTED_YT_KEY]');
  }
  out = out.replace(/(rtmps?:\/\/[^/\s]+\/live2\/)[^\s"'&]+/gi, '$1[REDACTED_YT_KEY]');
  return out;
}

module.exports = {
  YOUTUBE_DEFAULT_RTMP_URL,
  YOUTUBE_OAUTH_AUTH_URL,
  YOUTUBE_OAUTH_TOKEN_URL,
  YOUTUBE_OAUTH_REVOKE_URL,
  YOUTUBE_API_BASE,
  YOUTUBE_UPLOAD_BASE,
  YOUTUBE_OAUTH_SCOPES,
  YOUTUBE_PRIVACY_VALUES,
  YOUTUBE_LATENCY_VALUES,
  YOUTUBE_MAX_THUMBNAIL_BYTES,
  YOUTUBE_DEFAULT_CATEGORY_ID,
  generatePkcePair,
  buildGoogleAuthUrl,
  parseOAuthCallbackQuery,
  parseGoogleOAuthClientCredentials,
  maskClientIdPreview,
  normalizeYoutubePrivacy,
  normalizeYoutubeLatency,
  normalizeYoutubeIngest,
  adjustCodecParamForYoutube,
  buildYoutubeStreamConfig,
  buildYoutubeBroadcastInsertBody,
  buildYoutubeVideoCategoryUpdateBody,
  buildYoutubeStreamInsertBody,
  detectThumbnailMime,
  normalizeUpcomingBroadcasts,
  extractYoutubeChannelInfo,
  extractYoutubeIngestFromStream,
  pickReusableYoutubeStream,
  redactYoutubeStreamKey,
};
