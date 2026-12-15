'use strict';

const crypto = require('node:crypto');
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const protobuf = require('protobufjs');
const { PROTO_TO_OBJECT_OPTS } = require('./stream_audio.js');

function createProtoCodec(protoJsonPath) {
  const raw = JSON.parse(fs.readFileSync(protoJsonPath, 'utf8'));
  const root = protobuf.Root.fromJSON(raw);

  const BaseRequest = root.lookupType('ls_base.Request');
  const BaseEvent = root.lookupType('ls_base.Event');

  function lookupMethodType(methodName, suffix) {
    return root.lookupType(`${methodName}.${suffix}`);
  }

  function encodeRpcCall(methodName, callId, paramsObj) {
    const ReqType = lookupMethodType(methodName, 'Request');
    const err = ReqType.verify(paramsObj || {});
    // Note: protobufjs verify can be strict on enum names vs numbers; create() handles coerced fields matching main-bundle.js
    void err;
    const reqMsg = ReqType.create(paramsObj || {});
    const serializedData = Buffer.from(ReqType.encode(reqMsg).finish());

    const headerMsg = BaseRequest.create({
      timestamp: Date.now(),
      callid: String(callId),
      version: 0,
      name: String(methodName),
      debugInfo: {
        printArgs: false,
        printCost: false,
        printDbgview: false,
        printLog: false,
        jsonBody: false,
      },
    });
    const requestHeader = Buffer.from(BaseRequest.encode(headerMsg).finish());
    return { requestHeader, serializedData };
  }

  function decodeResponsePayload(methodName, payloadBuf) {
    try {
      const RespType = lookupMethodType(methodName, 'Response');
      const decoded = RespType.decode(Buffer.from(payloadBuf));
      return RespType.toObject(decoded, PROTO_TO_OBJECT_OPTS);
    } catch {
      // Methods without a nested Response message return empty ack
      return {};
    }
  }

  function decodeBaseEvent(eventHeaderBuf) {
    const decoded = BaseEvent.decode(Buffer.from(eventHeaderBuf));
    return BaseEvent.toObject(decoded, PROTO_TO_OBJECT_OPTS);
  }

  function decodeEventPayload(eventName, payloadBuf) {
    if (!eventName || !payloadBuf || payloadBuf.length === 0) {
      return {};
    }
    try {
      const EvtType = root.lookupType(eventName);
      const decoded = EvtType.decode(Buffer.from(payloadBuf));
      return EvtType.toObject(decoded, PROTO_TO_OBJECT_OPTS);
    } catch {
      return {};
    }
  }

  return {
    root,
    encodeRpcCall,
    decodeResponsePayload,
    decodeBaseEvent,
    decodeEventPayload,
  };
}

async function dispatchRpcLine(rawLine, handlers) {
  let msg;
  try {
    msg = JSON.parse(rawLine);
  } catch (err) {
    return JSON.stringify({
      id: null,
      ok: false,
      result: null,
      error: `Invalid JSON: ${err instanceof Error ? err.message : String(err)}`,
    });
  }

  const id = msg && Object.prototype.hasOwnProperty.call(msg, 'id') ? msg.id : null;
  const method = msg && typeof msg.method === 'string' ? msg.method : '';
  const params = msg && typeof msg.params === 'object' && msg.params !== null ? msg.params : {};

  const fn = handlers[method];
  if (typeof fn !== 'function') {
    return JSON.stringify({
      id,
      ok: false,
      result: null,
      error: `Unknown RPC method: ${method}`,
    });
  }

  try {
    const result = await fn(params);
    return JSON.stringify({
      id,
      ok: true,
      result: result === undefined ? null : result,
      error: null,
    });
  } catch (err) {
    return JSON.stringify({
      id,
      ok: false,
      result: null,
      error: err instanceof Error ? err.message : String(err),
    });
  }
}

/**
 * Detects channels following Windows Default audio (`usesDefault === true`) whose live
 * system default device ID has changed (e.g., plugging in headphones/USB mic or switching
 * Windows default playback/recording device).
 */

function verifyPipeHelloLine(line, expectedSecret) {
  if (typeof line !== 'string' || typeof expectedSecret !== 'string' || !expectedSecret) {
    return false;
  }
  let parsed;
  try {
    parsed = JSON.parse(line);
  } catch {
    return false;
  }
  if (!parsed || typeof parsed !== 'object' || typeof parsed.hello !== 'string') {
    return false;
  }
  const actualBuf = Buffer.from(parsed.hello, 'utf8');
  const expectedBuf = Buffer.from(expectedSecret, 'utf8');
  if (actualBuf.length !== expectedBuf.length) {
    return false;
  }
  return crypto.timingSafeEqual(actualBuf, expectedBuf);
}

function createAuthenticatedPipeServers({
  reqPipe,
  resPipe,
  secret,
  handshakeTimeoutMs = 5000,
  onBothReady = () => {},
  onRpcLine = () => {},
  onReqDisconnect = () => {},
} = {}) {
  let resAuthedSocket = null;
  let reqAuthedSocket = null;
  let bothReady = false;
  const pendingRpcLines = [];

  const maybeActivate = () => {
    if (bothReady || !resAuthedSocket || !reqAuthedSocket) {
      return;
    }
    bothReady = true;
    onBothReady(resAuthedSocket);
    while (pendingRpcLines.length > 0) {
      const queued = pendingRpcLines.shift();
      onRpcLine(queued);
    }
  };

  const resServer = net.createServer((sock) => {
    if (resAuthedSocket) {
      sock.destroy();
      return;
    }
    let buf = '';
    let authed = false;
    sock.setEncoding('utf8');
    const timer = setTimeout(() => {
      if (!authed && !sock.destroyed) {
        sock.destroy();
      }
    }, handshakeTimeoutMs);
    if (typeof timer.unref === 'function') {
      timer.unref();
    }

    sock.on('data', (chunk) => {
      if (authed) return;
      buf += chunk;
      const nl = buf.indexOf('\n');
      if (nl < 0) {
        if (buf.length > 4096) {
          clearTimeout(timer);
          sock.destroy();
        }
        return;
      }
      clearTimeout(timer);
      const helloLine = buf.slice(0, nl).trim();
      buf = '';
      if (resAuthedSocket || !verifyPipeHelloLine(helloLine, secret)) {
        sock.destroy();
        return;
      }
      authed = true;
      resAuthedSocket = sock;
      resServer.close();
      maybeActivate();
    });

    sock.on('close', () => {
      clearTimeout(timer);
    });
    sock.on('error', () => {
      clearTimeout(timer);
    });
  });

  const reqServer = net.createServer((sock) => {
    if (reqAuthedSocket) {
      sock.destroy();
      return;
    }
    let buf = '';
    let authed = false;
    sock.setEncoding('utf8');
    const timer = setTimeout(() => {
      if (!authed && !sock.destroyed) {
        sock.destroy();
      }
    }, handshakeTimeoutMs);
    if (typeof timer.unref === 'function') {
      timer.unref();
    }

    sock.on('data', (chunk) => {
      buf += chunk;
      if (!authed && buf.indexOf('\n') < 0 && buf.length > 4096) {
        clearTimeout(timer);
        sock.destroy();
        return;
      }
      let nl;
      while ((nl = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, nl).trim();
        buf = buf.slice(nl + 1);
        if (!authed) {
          clearTimeout(timer);
          if (reqAuthedSocket || !verifyPipeHelloLine(line, secret)) {
            sock.destroy();
            return;
          }
          authed = true;
          reqAuthedSocket = sock;
          reqServer.close();
          maybeActivate();
          continue;
        }
        if (!line) continue;
        if (bothReady) {
          onRpcLine(line);
        } else {
          pendingRpcLines.push(line);
        }
      }
    });

    sock.on('close', () => {
      clearTimeout(timer);
      if (authed && sock === reqAuthedSocket) {
        onReqDisconnect();
      }
    });
    sock.on('error', () => {
      clearTimeout(timer);
      if (authed && sock === reqAuthedSocket) {
        onReqDisconnect();
      }
    });
  });

  resServer.listen(resPipe);
  reqServer.listen(reqPipe);

  return {
    resServer,
    reqServer,
    getResSocket: () => resAuthedSocket,
    getReqSocket: () => reqAuthedSocket,
    isBothReady: () => bothReady,
    closeAll: () => {
      try {
        resServer.close();
      } catch {}
      try {
        reqServer.close();
      } catch {}
      if (resAuthedSocket && !resAuthedSocket.destroyed) {
        resAuthedSocket.destroy();
      }
      if (reqAuthedSocket && !reqAuthedSocket.destroyed) {
        reqAuthedSocket.destroy();
      }
    },
  };
}

function validateBrowserSourceUrl(raw) {
  const s = String(raw || '').trim();
  if (!s) return null;
  try {
    const u = new URL(s);
    if (u.protocol !== 'http:' && u.protocol !== 'https:') {
      return null;
    }
    return u.toString();
  } catch {
    return null;
  }
}

function isAllowedBrowserNavigationUrl(raw) {
  return validateBrowserSourceUrl(raw) !== null;
}

// Strips query strings, fragments, and embedded credentials from URLs before logging so overlay
// tokens (e.g. Saweria streamKey, SociaBuzz params) never leak to debug logs or events.
function redactUrl(raw) {
  const s = String(raw === undefined || raw === null ? '' : raw).trim();
  if (!s) return '';
  try {
    const u = new URL(s);
    if (u.protocol === 'http:' || u.protocol === 'https:') {
      return `${u.origin}${u.pathname}`;
    }
    return `${u.protocol}[redacted]`;
  } catch {
    return '[invalid-url]';
  }
}

function redactInlineUrls(text) {
  return String(text === undefined || text === null ? '' : text).replace(
    /https?:\/\/[^\s"'<>)\]]+/gi,
    (match) => redactUrl(match)
  );
}

// Must stay in lockstep with `sanitize_browser_layer_id` in
// `crates/studio-app/src/obs_model/scene.rs` (tested with identical vectors on both sides).
function sanitizeBrowserLayerId(clientId) {
  const cleaned = String(clientId === undefined || clientId === null ? '' : clientId)
    .replace(/[^A-Za-z0-9_-]/gu, '_')
    .slice(0, 48);
  return cleaned || 'browser';
}

function clampBrowserSourceDimensions(rawWidth, rawHeight) {
  const width = Math.max(160, Math.min(1920, Math.round(Number(rawWidth) || 800)));
  const height = Math.max(90, Math.min(1920, Math.round(Number(rawHeight) || 600)));
  return { width, height };
}

function escapeRegExp(str) {
  return String(str).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

// Removes Electron and app-name tokens from the real session User-Agent so the
// genuine Chromium version is preserved instead of spoofing a hardcoded Chrome version.
function sanitizeBrowserUserAgent(rawUa, appName = '') {
  let ua = String(rawUa || '').trim();
  if (!ua) return '';
  ua = ua.replace(/\s*Electron\/\S+/gi, '');
  ua = ua.replace(/\s*TikTok(?:\s*LIVE\s*Studio(?:\s*Lite)?)?\/\S+/gi, '');
  const trimmedApp = String(appName || '').trim();
  if (trimmedApp) {
    const compactApp = trimmedApp.replace(/\s+/g, '');
    for (const token of new Set([trimmedApp, compactApp])) {
      if (!token) continue;
      const re = new RegExp(`\\s*${escapeRegExp(token)}\\/\\S+`, 'gi');
      ua = ua.replace(re, '');
    }
  }
  return ua.replace(/\s{2,}/g, ' ').trim();
}

// Detects solid opaque white BGRA frames produced during initial Chromium offscreen navigation
// before transparent background styles take effect, so they never flash white on stream/preview.
function isSolidOpaqueWhiteBgra(bgra, width, height) {
  if (!bgra || width <= 0 || height <= 0 || bgra.length < width * height * 4) {
    return false;
  }
  const stepX = Math.max(1, Math.floor(width / 24));
  const stepY = Math.max(1, Math.floor(height / 24));
  let sampled = 0;
  let whiteCount = 0;
  for (let y = 0; y < height; y += stepY) {
    const rowOff = y * width * 4;
    for (let x = 0; x < width; x += stepX) {
      const idx = rowOff + x * 4;
      sampled += 1;
      if (bgra[idx] >= 250 && bgra[idx + 1] >= 250 && bgra[idx + 2] >= 250 && bgra[idx + 3] >= 250) {
        whiteCount += 1;
      }
    }
  }
  return sampled > 0 && whiteCount / sampled >= 0.98;
}

function buildSceneLayerSignature(layer) {
  const normKind = String((layer && layer.kind) || 'monitor').trim().toLowerCase();
  const payload = layer && layer.payload && typeof layer.payload === 'object' ? layer.payload : null;
  return JSON.stringify({
    kind: normKind,
    sourceKey: (layer && layer.sourceKey) || '',
    imagePath: (layer && layer.imagePath) || '',
    mediaPath: (layer && layer.mediaPath) || '',
    mediaLoop: !layer || layer.mediaLoop !== false,
    mediaHardDecode: !layer || layer.mediaHardDecode !== false,
    mediaRestartOnActive: Boolean(layer && layer.mediaRestartOnActive),
    showCursor: !layer || layer.showCursor !== false,
    forceWinrt: !layer || layer.forceWinrt !== false,
    forbidGameInject: Boolean(layer && layer.forbidGameInject),
    browserUrl:
      normKind === 'browser' ? String((payload && payload.url) || (layer && layer.sourceKey) || '') : '',
    browserMuted: normKind === 'browser' ? Boolean(payload && payload.muted) : false,
    browserCss: normKind === 'browser' ? String((payload && payload.customCss) || '') : '',
    cameraMode: normKind === 'camera'
      ? [Number(layer.sourceWidth) || 1280, Number(layer.sourceHeight) || 720, Number(layer.cameraFps) || 30]
      : undefined,
    browserDims:
      normKind === 'browser'
        ? `${Number(layer && layer.sourceWidth) || 800}x${Number(layer && layer.sourceHeight) || 600}@${Number(layer && layer.cameraFps) || 20}`
        : '',
  });
}

const BROWSER_FRAME_ARTIFACT_SUFFIXES = Object.freeze([
  '_0.png',
  '_1.png',
  '_latest.png',
  '_latest.png.tmp',
  '_debug.log',
]);

const MANAGED_BROWSER_FRAME_FILE_RE =
  /^browser_[A-Za-z0-9_-]{1,48}_(?:0\.png|1\.png|latest\.png|latest\.png\.tmp|debug\.log)$/;

const BROWSER_FRAME_STALE_MAX_AGE_MS = 7 * 24 * 60 * 60 * 1000;

function browserFrameArtifactFilenames(clientId) {
  const safeId = sanitizeBrowserLayerId(clientId);
  return BROWSER_FRAME_ARTIFACT_SUFFIXES.map((suffix) => `browser_${safeId}${suffix}`);
}

function isManagedBrowserFrameFile(filename) {
  return typeof filename === 'string' && MANAGED_BROWSER_FRAME_FILE_RE.test(filename);
}

function deleteBrowserFrameFiles(frameDir, clientId, onError) {
  if (!frameDir) return [];
  const removed = [];
  for (const name of browserFrameArtifactFilenames(clientId)) {
    const fullPath = path.join(frameDir, name);
    try {
      fs.unlinkSync(fullPath);
      removed.push(name);
    } catch (err) {
      if (err && err.code === 'ENOENT') continue;
      if (typeof onError === 'function') {
        onError(name, err);
      }
    }
  }
  return removed;
}

function cleanupStaleBrowserFrameFiles(
  frameDir,
  nowMs = Date.now(),
  maxAgeMs = BROWSER_FRAME_STALE_MAX_AGE_MS,
  onError
) {
  const deleted = [];
  const kept = [];
  if (!frameDir || !fs.existsSync(frameDir)) {
    return { deleted, kept };
  }
  let entries;
  try {
    entries = fs.readdirSync(frameDir, { withFileTypes: true });
  } catch (err) {
    if (typeof onError === 'function') onError(frameDir, err);
    return { deleted, kept };
  }
  const cutoff = nowMs - Math.max(0, Number(maxAgeMs) || 0);
  for (const entry of entries) {
    // Only consider direct regular files inside browser_frames; never touch directories or symlinks.
    if (!entry.isFile()) continue;
    if (!isManagedBrowserFrameFile(entry.name)) {
      kept.push(entry.name);
      continue;
    }
    const fullPath = path.join(frameDir, entry.name);
    try {
      const st = fs.lstatSync(fullPath);
      if (!st.isFile()) continue;
      if (st.mtimeMs < cutoff) {
        fs.unlinkSync(fullPath);
        deleted.push(entry.name);
      } else {
        kept.push(entry.name);
      }
    } catch (err) {
      if (err && err.code === 'ENOENT') continue;
      if (typeof onError === 'function') onError(entry.name, err);
    }
  }
  return { deleted, kept };
}

const CONSOLE_MESSAGE_LEVELS = Object.freeze({
  0: 'verbose',
  1: 'info',
  2: 'warn',
  3: 'error',
});

// Supports both legacy Electron `console-message` signature (event, level, message, line, sourceId)
// and newer Electron object signature (eventWithLevelAndMessage).
function normalizeConsoleMessageArgs(event, level, message, line, sourceId) {
  let rawLevel = level;
  let rawMessage = message;
  let rawLine = line;
  let rawSourceId = sourceId;

  if (
    rawMessage === undefined &&
    event &&
    typeof event === 'object' &&
    ('message' in event || 'level' in event)
  ) {
    rawLevel = event.level;
    rawMessage = event.message;
    rawLine = event.lineNumber !== undefined ? event.lineNumber : event.line;
    rawSourceId = event.sourceId;
  }

  let levelName;
  if (typeof rawLevel === 'number' && Number.isFinite(rawLevel)) {
    levelName = CONSOLE_MESSAGE_LEVELS[rawLevel] || String(rawLevel);
  } else {
    const s = String(rawLevel === undefined || rawLevel === null ? 'info' : rawLevel)
      .trim()
      .toLowerCase();
    levelName = s === 'warning' ? 'warn' : s || 'info';
  }

  const parsedLine = Number(rawLine);
  return {
    level: levelName,
    message: String(rawMessage === undefined || rawMessage === null ? '' : rawMessage),
    line: Number.isFinite(parsedLine) && parsedLine >= 0 ? Math.trunc(parsedLine) : 0,
    sourceId: String(rawSourceId === undefined || rawSourceId === null ? '' : rawSourceId),
  };
}

const BROWSER_DEBUG_LOG_MAX_BYTES = 1024 * 1024;
const BROWSER_DEBUG_LOG_KEEP_BYTES = 256 * 1024;
const BROWSER_DEBUG_LOG_TRUNCATED_HEADER = Buffer.from('[log truncated]\n', 'utf8');

function truncateDebugLogBuffer(
  buf,
  maxBytes = BROWSER_DEBUG_LOG_MAX_BYTES,
  keepBytes = BROWSER_DEBUG_LOG_KEEP_BYTES
) {
  const input = Buffer.isBuffer(buf) ? buf : Buffer.from(String(buf || ''), 'utf8');
  if (input.length <= maxBytes) {
    return null;
  }
  const safeKeep = Math.max(0, Math.min(keepBytes, maxBytes - BROWSER_DEBUG_LOG_TRUNCATED_HEADER.length));
  let tail = safeKeep > 0 ? input.subarray(Math.max(0, input.length - safeKeep)) : Buffer.alloc(0);
  const firstNl = tail.indexOf(0x0a);
  if (firstNl >= 0 && firstNl + 1 < tail.length) {
    tail = tail.subarray(firstNl + 1);
  }
  return Buffer.concat([BROWSER_DEBUG_LOG_TRUNCATED_HEADER, tail]);
}

function buildBrowserVisibilityOverrideScript() {
  return `(() => {
    try {
      const before = typeof document !== 'undefined' ? String(document.visibilityState) : 'unknown';
      const defineVisible = (target) => {
        if (!target) return;
        try {
          Object.defineProperty(target, 'visibilityState', {
            configurable: true,
            get: () => 'visible',
          });
        } catch {}
        try {
          Object.defineProperty(target, 'hidden', {
            configurable: true,
            get: () => false,
          });
        } catch {}
        try {
          Object.defineProperty(target, 'webkitVisibilityState', {
            configurable: true,
            get: () => 'visible',
          });
        } catch {}
        try {
          Object.defineProperty(target, 'webkitHidden', {
            configurable: true,
            get: () => false,
          });
        } catch {}
        try {
          Object.defineProperty(target, 'hasFocus', {
            configurable: true,
            value: () => true,
          });
        } catch {}
      };
      defineVisible(typeof Document !== 'undefined' ? Document.prototype : null);
      defineVisible(typeof document !== 'undefined' ? document : null);
      if (typeof document !== 'undefined' && typeof Event === 'function') {
        try {
          document.dispatchEvent(new Event('visibilitychange'));
        } catch {}
      }
      return {
        before,
        after: typeof document !== 'undefined' ? String(document.visibilityState) : 'unknown',
        hidden: typeof document !== 'undefined' ? Boolean(document.hidden) : null,
        hasFocus:
          typeof document !== 'undefined' && typeof document.hasFocus === 'function'
            ? Boolean(document.hasFocus())
            : null,
      };
    } catch (e) {
      return { before: 'error', after: 'error', hidden: null, hasFocus: null, error: String(e) };
    }
  })();`;
}

const ST_SURFACE_RETRY_COOLDOWN_MS = 60 * 1000;

// Skips repeated headless STService texture-creation stalls for the same (previewId, size)
// after a recent timeout so adding/editing Browser Sources never blocks for seconds.
function shouldSkipStSurfaceRetry(
  failedKey,
  failedAt,
  targetKey,
  nowMs = Date.now(),
  cooldownMs = ST_SURFACE_RETRY_COOLDOWN_MS
) {
  if (!failedKey || !targetKey || failedKey !== targetKey) {
    return false;
  }
  const at = Number(failedAt) || 0;
  if (at <= 0) return false;
  const elapsed = Number(nowMs) - at;
  return elapsed >= 0 && elapsed < Math.max(0, Number(cooldownMs) || 0);
}

// OBS / studio-app stores scene layers bottom-to-top (`layers[len-1]` is the top row in Sources
// and renders on top). MediaSDK `ls_layout.ResetOrder` expects front-to-back (`visualIds[0]`
// renders on top), so we reverse before sending.

// MS_API_Initialize accepts only one startup dispatch per server. Keep the same promise
// until preview setup finishes, including the interval after the native reply arrives.
function createMediaSdkInitializer(start) {
  let pending;
  return (params) => {
    if (!pending) {
      pending = start(params).finally(() => { pending = undefined; });
    }
    return pending;
  };
}

module.exports = {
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
  BROWSER_DEBUG_LOG_MAX_BYTES,
  BROWSER_DEBUG_LOG_KEEP_BYTES,
  truncateDebugLogBuffer,
  buildBrowserVisibilityOverrideScript,
  ST_SURFACE_RETRY_COOLDOWN_MS,
  shouldSkipStSurfaceRetry,
};
