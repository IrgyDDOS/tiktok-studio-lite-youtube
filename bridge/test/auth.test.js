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

test('dispatchRpcLine routes valid JSON-RPC calls and returns structured error on malformed JSON or unknown method', async () => {
  const handlers = {
    'bridge.ping': async () => ({ pong: true, aid: 8311 }),
  };

  const okResp = JSON.parse(
    await dispatchRpcLine('{"id":7,"method":"bridge.ping","params":{}}', handlers)
  );
  assert.deepEqual(okResp, {
    id: 7,
    ok: true,
    result: { pong: true, aid: 8311 },
    error: null,
  });

  const unknownResp = JSON.parse(
    await dispatchRpcLine('{"id":8,"method":"unknown.op","params":{}}', handlers)
  );
  assert.equal(unknownResp.id, 8);
  assert.equal(unknownResp.ok, false);
  assert.match(unknownResp.error, /Unknown RPC method/);

  const badJsonResp = JSON.parse(await dispatchRpcLine('{broken-json', handlers));
  assert.equal(badJsonResp.ok, false);
  assert.match(badJsonResp.error, /Invalid JSON/);
});

test('named pipe IPC rejects wrong secret, enforces 1 verified client per pipe, and never overwrites resSocket', async () => {
  const secret = crypto.randomBytes(32).toString('hex');
  assert.equal(verifyPipeHelloLine(JSON.stringify({ hello: secret }), secret), true);
  assert.equal(verifyPipeHelloLine(JSON.stringify({ hello: 'wrong' }), secret), false);
  assert.equal(
    verifyPipeHelloLine(JSON.stringify({ hello: '0'.repeat(secret.length) }), secret),
    false
  );
  assert.equal(verifyPipeHelloLine('not-json', secret), false);
  assert.equal(verifyPipeHelloLine(JSON.stringify({ hello: secret }), ''), false);

  const token = crypto.randomBytes(16).toString('hex');
  const reqPipe = `\\\\.\\pipe\\ttl_test_req_${token}`;
  const resPipe = `\\\\.\\pipe\\ttl_test_res_${token}`;

  let readyCount = 0;
  let activeResSocket = null;
  const receivedRpcs = [];

  const servers = createAuthenticatedPipeServers({
    reqPipe,
    resPipe,
    secret,
    handshakeTimeoutMs: 250,
    onBothReady: (resSock) => {
      readyCount += 1;
      activeResSocket = resSock;
      resSock.write(JSON.stringify({ event: 'bridge.ready', data: { ok: true } }) + '\n');
    },
    onRpcLine: (line) => {
      receivedRpcs.push(line);
      if (activeResSocket && !activeResSocket.destroyed) {
        activeResSocket.write(JSON.stringify({ id: 1, ok: true, result: { line } }) + '\n');
      }
    },
  });

  await Promise.all([
    new Promise((resolve) => servers.resServer.once('listening', resolve)),
    new Promise((resolve) => servers.reqServer.once('listening', resolve)),
  ]);

  try {
    // 1. Wrong secret on both pipes must be rejected without triggering ready or RPCs
    const badResClosed = new Promise((resolve) => {
      const s = net.connect(resPipe, () => {
        s.write(JSON.stringify({ hello: 'bad_secret' }) + '\n');
      });
      s.on('close', () => resolve(true));
      s.on('error', () => {});
    });
    const badReqClosed = new Promise((resolve) => {
      const s = net.connect(reqPipe, () => {
        s.write(JSON.stringify({ hello: 'bad_secret' }) + '\n');
        s.write(JSON.stringify({ id: 99, method: 'auth.logout' }) + '\n');
      });
      s.on('close', () => resolve(true));
      s.on('error', () => {});
    });
    assert.equal(await badResClosed, true);
    assert.equal(await badReqClosed, true);
    assert.equal(readyCount, 0);
    assert.equal(activeResSocket, null);
    assert.equal(receivedRpcs.length, 0);

    // 2. Valid handshake on resPipe alone must NOT fire bridge.ready yet
    const resLines = [];
    const goodRes = net.connect(resPipe, () => {
      goodRes.write(JSON.stringify({ hello: secret }) + '\n');
    });
    goodRes.setEncoding('utf8');
    let resBuf = '';
    goodRes.on('data', (chunk) => {
      resBuf += chunk;
      let nl;
      while ((nl = resBuf.indexOf('\n')) >= 0) {
        resLines.push(JSON.parse(resBuf.slice(0, nl)));
        resBuf = resBuf.slice(nl + 1);
      }
    });
    await new Promise((r) => setTimeout(r, 60));
    assert.equal(readyCount, 0);

    // 3. Valid handshake on reqPipe triggers bridge.ready once and processes RPC
    const goodReq = net.connect(reqPipe, () => {
      goodReq.write(JSON.stringify({ hello: secret }) + '\n');
      goodReq.write(JSON.stringify({ id: 1, method: 'bridge.ping' }) + '\n');
    });

    await new Promise((resolve, reject) => {
      const deadline = Date.now() + 2000;
      const poll = () => {
        if (resLines.length >= 2) return resolve();
        if (Date.now() > deadline) return reject(new Error('Timed out waiting for ready + rpc'));
        setTimeout(poll, 20);
      };
      poll();
    });

    assert.equal(readyCount, 1);
    assert.equal(resLines[0].event, 'bridge.ready');
    assert.equal(resLines[1].ok, true);
    assert.equal(receivedRpcs.length, 1);
    const originalResSocket = servers.getResSocket();
    assert.ok(originalResSocket);

    // 4. Both servers must have stopped listening; any 2nd connection attempt must fail and NOT overwrite resSocket
    assert.equal(servers.resServer.listening, false);
    assert.equal(servers.reqServer.listening, false);
    const attemptSecond = (pipePath) =>
      new Promise((resolve) => {
        let settled = false;
        const done = (val) => {
          if (settled) return;
          settled = true;
          clearTimeout(t);
          resolve(val);
        };
        const s = net.connect(pipePath, () => {
          s.write(JSON.stringify({ hello: secret }) + '\n');
        });
        const t = setTimeout(() => {
          s.destroy();
          done(true);
        }, 300);
        s.on('error', () => done(true));
        s.on('close', () => done(true));
      });
    assert.equal(await attemptSecond(resPipe), true);
    assert.equal(await attemptSecond(reqPipe), true);
    assert.equal(servers.getResSocket(), originalResSocket);
    assert.equal(readyCount, 1);

    goodReq.destroy();
    goodRes.destroy();
  } finally {
    servers.closeAll();
  }
});

test('auth.logout stops liveIm, clears defaultSession cookies/storage/caches, and leaves browser-source partition untouched', async () => {
  const createAuthRpcHandlers = require('../app/rpc/auth.js');
  const calls = [];
  let browserPartitionTouched = false;
  const removed = [];
  const state = {
    recentPassportSetCookies: ['sessionid=abc'],
    userRegion: 'ID',
  };
  const handlers = createAuthRpcHandlers({
    BrowserWindow: function MockWin() {},
    QR_ASSURANCE_DOMAINS: [],
    buildAuthStatus: async () => ({ loggedIn: false }),
    generateClientSecret: () => '',
    http: null,
    https: null,
    injectClientSecretIntoQrUrl: (u) => u,
    liveIm: {
      stop: () => calls.push('liveIm.stop'),
    },
    path: require('path'),
    qrStatusPriority: () => 0,
    session: {
      fromPartition: () => {
        browserPartitionTouched = true;
        return {};
      },
      defaultSession: {
        cookies: {
          get: async () => [
            { domain: '.tiktok.com', path: '/', name: 'sessionid' },
            { domain: '.tiktokv.com', path: '/', name: 'sid_tt' },
          ],
          remove: async (url, name) => {
            removed.push({ url, name });
          },
          flushStore: async () => {
            calls.push('flushStore');
          },
        },
        clearStorageData: async (opts) => {
          calls.push(`clearStorageData:${opts.storages.join(',')}`);
        },
        clearAuthCache: async () => {
          calls.push('clearAuthCache');
        },
        clearCache: async () => {
          calls.push('clearCache');
        },
      },
    },
    state,
    syncSessionCookiesAcrossDomains: async () => {},
    ttFetchJson: async () => ({}),
    ttFetchWithMeta: async () => ({}),
  });

  const res = await handlers['auth.logout']();
  assert.deepEqual(res, { loggedIn: false });
  assert.equal(browserPartitionTouched, false);
  assert.deepEqual(removed, [
    { url: 'https://tiktok.com/', name: 'sessionid' },
    { url: 'https://tiktokv.com/', name: 'sid_tt' },
  ]);
  assert.equal(calls[0], 'liveIm.stop');
  assert.ok(calls.some((c) => c.startsWith('clearStorageData:') && c.includes('cookies') && c.includes('localstorage')));
  assert.ok(calls.includes('clearAuthCache'));
  assert.ok(calls.includes('clearCache'));
  assert.ok(calls.includes('flushStore'));
  assert.deepEqual(state.recentPassportSetCookies, []);
  assert.equal(state.userRegion, '');
});
