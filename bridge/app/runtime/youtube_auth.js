'use strict';

const ytProto = require('../protocol/youtube.js');

module.exports = function createYoutubeAuthRuntime(ctx) {
  const { crypto, debugBridgeCatch, electron, fs, http, https, path, state, userDataDir } = ctx;
  const {
    YOUTUBE_API_BASE,
    YOUTUBE_UPLOAD_BASE,
    YOUTUBE_OAUTH_REVOKE_URL,
    YOUTUBE_OAUTH_TOKEN_URL,
    buildGoogleAuthUrl,
    buildYoutubeBroadcastInsertBody,
    buildYoutubeVideoCategoryUpdateBody,
    buildYoutubeStreamInsertBody,
    detectThumbnailMime,
    normalizeUpcomingBroadcasts,
    extractYoutubeChannelInfo,
    extractYoutubeIngestFromStream,
    generatePkcePair,
    maskClientIdPreview,
    parseGoogleOAuthClientCredentials,
    parseOAuthCallbackQuery,
    pickReusableYoutubeStream,
  } = ytProto;
  const shell = electron && electron.shell;
  const authFilePath = path.join(userDataDir, 'youtube_auth.json');

  let activeOAuthServer = null;

  function loadStore() {
    try {
      if (!fs.existsSync(authFilePath)) return {};
      const raw = fs.readFileSync(authFilePath, 'utf8');
      const parsed = JSON.parse(raw);
      return parsed && typeof parsed === 'object' ? parsed : {};
    } catch {
      return {};
    }
  }

  function saveStore(data) {
    fs.mkdirSync(path.dirname(authFilePath), { recursive: true });
    const tmp = `${authFilePath}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(data, null, 2), { encoding: 'utf8', mode: 0o600 });
    fs.renameSync(tmp, authFilePath);
  }

  function resolveClientCredentials(store, overrideParams = {}) {
    const fromOverride = parseGoogleOAuthClientCredentials(
      overrideParams.clientJson || {
        clientId: overrideParams.clientId,
        clientSecret: overrideParams.clientSecret,
      }
    );
    const clientId =
      fromOverride.clientId ||
      String(store.clientId || '').trim() ||
      String(process.env.YT_OAUTH_CLIENT_ID || '').trim();
    const clientSecret =
      fromOverride.clientSecret ||
      String(store.clientSecret || '').trim() ||
      String(process.env.YT_OAUTH_CLIENT_SECRET || '').trim();
    return { clientId, clientSecret };
  }

  function httpsJsonRequest(urlStr, { method = 'GET', headers = {}, body = null, timeoutMs = 15000 } = {}) {
    return new Promise((resolve, reject) => {
      const target = new URL(urlStr);
      const reqHeaders = { ...headers };
      let payloadBuf = null;
      if (body !== null && body !== undefined) {
        payloadBuf = Buffer.isBuffer(body) ? body : Buffer.from(String(body), 'utf8');
        reqHeaders['Content-Length'] = String(payloadBuf.length);
      }
      const req = https.request(
        {
          protocol: target.protocol,
          hostname: target.hostname,
          port: target.port || 443,
          path: target.pathname + target.search,
          method,
          headers: reqHeaders,
          timeout: timeoutMs,
        },
        (res) => {
          const chunks = [];
          res.on('data', (c) => chunks.push(c));
          res.on('end', () => {
            const raw = Buffer.concat(chunks).toString('utf8');
            let json = null;
            try {
              json = raw ? JSON.parse(raw) : {};
            } catch {
              json = { raw };
            }
            const status = res.statusCode || 0;
            if (status >= 200 && status < 300) {
              resolve(json);
            } else {
              const apiMsg =
                (json && json.error && (json.error.message || json.error_description || json.error)) ||
                `HTTP ${status}`;
              const err = new Error(typeof apiMsg === 'string' ? apiMsg : JSON.stringify(apiMsg));
              err.statusCode = status;
              err.response = json;
              reject(err);
            }
          });
        }
      );
      req.on('timeout', () => {
        req.destroy(new Error(`Request timed out after ${timeoutMs}ms`));
      });
      req.on('error', reject);
      if (payloadBuf) req.write(payloadBuf);
      req.end();
    });
  }

  async function exchangeToken(formEntries) {
    const form = new URLSearchParams();
    for (const [k, v] of Object.entries(formEntries)) {
      if (v !== undefined && v !== null && String(v) !== '') {
        form.set(k, String(v));
      }
    }
    return httpsJsonRequest(YOUTUBE_OAUTH_TOKEN_URL, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: form.toString(),
    });
  }

  async function ensureAccessToken() {
    const store = loadStore();
    const { clientId, clientSecret } = resolveClientCredentials(store);
    const now = Date.now();
    if (store.accessToken && Number(store.expiresAtMs || 0) > now + 120_000) {
      return { accessToken: store.accessToken, store };
    }
    if (!store.refreshToken) {
      throw new Error('Google account is not signed in. Connect YouTube in Account settings.');
    }
    if (!clientId) {
      throw new Error('Google OAuth Client ID is missing.');
    }

    const tokenResp = await exchangeToken({
      client_id: clientId,
      client_secret: clientSecret,
      refresh_token: store.refreshToken,
      grant_type: 'refresh_token',
    });
    const accessToken = String(tokenResp.access_token || '').trim();
    if (!accessToken) {
      throw new Error('Google OAuth refresh returned no access token');
    }
    const expiresInSec = Math.max(60, Number(tokenResp.expires_in) || 3600);
    const updated = {
      ...store,
      accessToken,
      expiresAtMs: Date.now() + expiresInSec * 1000,
    };
    if (tokenResp.refresh_token) {
      updated.refreshToken = String(tokenResp.refresh_token).trim();
    }
    saveStore(updated);
    return { accessToken, store: updated };
  }

  async function ytApiRequest(endpointPath, { method = 'GET', query = {}, body = null } = {}) {
    const { accessToken } = await ensureAccessToken();
    const url = new URL(`${YOUTUBE_API_BASE}${endpointPath}`);
    for (const [k, v] of Object.entries(query)) {
      if (v !== undefined && v !== null && String(v) !== '') {
        url.searchParams.set(k, String(v));
      }
    }
    const headers = {
      Authorization: `Bearer ${accessToken}`,
      Accept: 'application/json',
    };
    let payload = null;
    if (body !== null && body !== undefined) {
      headers['Content-Type'] = 'application/json; charset=UTF-8';
      payload = JSON.stringify(body);
    }
    return httpsJsonRequest(url.toString(), { method, headers, body: payload });
  }

  async function fetchChannelAndIngest() {
    const [chResp, streamsResp] = await Promise.all([
      ytApiRequest('/channels', { query: { part: 'snippet', mine: 'true' } }),
      ytApiRequest('/liveStreams', {
        query: { part: 'snippet,cdn,status', mine: 'true', maxResults: '10' },
      }).catch(() => ({ items: [] })),
    ]);

    const channel = extractYoutubeChannelInfo(chResp);
    let ingest = pickReusableYoutubeStream(streamsResp);
    if (!ingest) {
      try {
        const created = await ytApiRequest('/liveStreams', {
          method: 'POST',
          query: { part: 'snippet,cdn,contentDetails,status' },
          body: buildYoutubeStreamInsertBody(),
        });
        ingest = extractYoutubeIngestFromStream(created);
      } catch (err) {
        debugBridgeCatch('youtube.createDefaultLiveStream', err);
      }
    }

    const store = loadStore();
    const updated = {
      ...store,
      channel: channel || store.channel || null,
      cachedIngest: ingest || store.cachedIngest || null,
    };
    saveStore(updated);
    return { channel: updated.channel, ingest: updated.cachedIngest };
  }

  function buildYoutubeAuthStatus() {
    const store = loadStore();
    const { clientId } = resolveClientCredentials(store);
    const loggedIn = Boolean(store.refreshToken || (store.accessToken && Number(store.expiresAtMs || 0) > Date.now()));
    const channel = loggedIn && store.channel ? store.channel : null;
    const cachedIngest = loggedIn && store.cachedIngest ? store.cachedIngest : null;
    return {
      loggedIn,
      hasClientConfig: Boolean(clientId),
      clientIdPreview: maskClientIdPreview(clientId),
      channel: channel || { channelId: '', title: '', handle: '', avatarUrl: '' },
      hasIngest: Boolean(cachedIngest && cachedIngest.rtmpUrl && cachedIngest.streamKey),
      rtmpUrl: cachedIngest ? cachedIngest.rtmpUrl : '',
      isStreaming: Boolean(state.youtubeStreaming),
      streamId: state.youtubeStreamId || '',
      broadcastId: state.youtubeBroadcastId || '',
      watchUrl: state.youtubeWatchUrl || '',
      lastStreamError: state.lastYoutubeStreamError || null,
    };
  }

  function saveOAuthClient(params = {}) {
    const store = loadStore();
    const parsed = parseGoogleOAuthClientCredentials(
      params.clientJson || {
        clientId: params.clientId,
        clientSecret: params.clientSecret,
      }
    );
    if (!parsed.clientId) {
      throw new Error('Valid Google OAuth Client ID is required');
    }
    const updated = {
      ...store,
      clientId: parsed.clientId,
      clientSecret: parsed.clientSecret,
    };
    saveStore(updated);
    return buildYoutubeAuthStatus();
  }

  function closeActiveOAuthServer() {
    if (activeOAuthServer) {
      try {
        activeOAuthServer.close();
      } catch {}
      activeOAuthServer = null;
    }
  }

  async function startGoogleLogin(params = {}) {
    const store = loadStore();
    const { clientId, clientSecret } = resolveClientCredentials(store, params);
    if (!clientId) {
      throw new Error(
        'Google OAuth Client ID not configured. Paste your Desktop OAuth Client ID first.'
      );
    }
    if (params.clientId || params.clientJson) {
      saveStore({ ...store, clientId, clientSecret });
    }

    closeActiveOAuthServer();

    const oauthState = crypto.randomBytes(16).toString('hex');
    const { codeVerifier, codeChallenge } = generatePkcePair();
    const timeoutMs = Math.max(30_000, Number(params.timeoutMs) || 180_000);

    const authCode = await new Promise((resolve, reject) => {
      let settled = false;
      const done = (err, val) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        closeActiveOAuthServer();
        if (err) reject(err);
        else resolve(val);
      };

      const server = http.createServer((req, res) => {
        const parsed = parseOAuthCallbackQuery(req.url);
        if (parsed.pathname !== '/oauth2callback' && parsed.pathname !== '/') {
          res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
          res.end('Not found');
          return;
        }
        if (parsed.error) {
          res.writeHead(400, { 'Content-Type': 'text/html; charset=utf-8' });
          res.end(
            '<!doctype html><html><body style="font-family:sans-serif;background:#111;color:#eee;padding:32px"><h2>Google Sign-In Cancelled</h2><p>You can close this tab and return to TikTok Studio Lite.</p></body></html>'
          );
          done(new Error(parsed.errorDescription || `Google sign-in error: ${parsed.error}`));
          return;
        }
        if (!parsed.code || parsed.state !== oauthState) {
          res.writeHead(400, { 'Content-Type': 'text/plain; charset=utf-8' });
          res.end('Invalid OAuth callback state');
          done(new Error('OAuth callback state mismatch'));
          return;
        }
        res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
        res.end(
          '<!doctype html><html><body style="font-family:sans-serif;background:#0f1218;color:#f1f5f9;padding:32px"><h2>YouTube Connected</h2><p>You can close this browser tab and return to TikTok LIVE Studio Lite.</p></body></html>'
        );
        done(null, { code: parsed.code, redirectUri });
      });

      let redirectUri = '';
      const timer = setTimeout(() => {
        done(new Error('Google sign-in timed out. Please try again.'));
      }, timeoutMs);

      server.on('error', (err) => done(err));
      server.listen(0, '127.0.0.1', () => {
        activeOAuthServer = server;
        const addr = server.address();
        const port = addr && typeof addr === 'object' ? addr.port : 0;
        redirectUri = `http://127.0.0.1:${port}/oauth2callback`;
        const authUrl = buildGoogleAuthUrl({
          clientId,
          redirectUri,
          state: oauthState,
          codeChallenge,
        });
        if (shell && typeof shell.openExternal === 'function') {
          Promise.resolve(shell.openExternal(authUrl)).catch((err) => {
            done(new Error(`Could not open system browser for Google sign-in: ${err.message || err}`));
          });
        } else {
          done(new Error('System browser launcher unavailable'));
        }
      });
    });

    const tokenResp = await exchangeToken({
      code: authCode.code,
      client_id: clientId,
      client_secret: clientSecret,
      redirect_uri: authCode.redirectUri,
      grant_type: 'authorization_code',
      code_verifier: codeVerifier,
    });
    const accessToken = String(tokenResp.access_token || '').trim();
    if (!accessToken) {
      throw new Error('Google OAuth token exchange returned no access token');
    }
    const expiresInSec = Math.max(60, Number(tokenResp.expires_in) || 3600);
    const nextStore = {
      ...loadStore(),
      clientId,
      clientSecret,
      accessToken,
      refreshToken: String(tokenResp.refresh_token || store.refreshToken || '').trim(),
      expiresAtMs: Date.now() + expiresInSec * 1000,
    };
    saveStore(nextStore);

    await fetchChannelAndIngest();
    return buildYoutubeAuthStatus();
  }

  async function logoutYoutube() {
    closeActiveOAuthServer();
    const store = loadStore();
    const tokenToRevoke = store.refreshToken || store.accessToken;
    if (tokenToRevoke) {
      await httpsJsonRequest(
        `${YOUTUBE_OAUTH_REVOKE_URL}?token=${encodeURIComponent(tokenToRevoke)}`,
        { method: 'POST', timeoutMs: 6000 }
      ).catch(() => {});
    }
    const keptClient = {
      clientId: store.clientId || '',
      clientSecret: store.clientSecret || '',
    };
    saveStore(keptClient);
    return buildYoutubeAuthStatus();
  }

  async function prepareYoutubeBroadcast(params = {}) {
    await ensureAccessToken();
    const store = loadStore();
    let ingest = store.cachedIngest;

    // Refresh reusable stream list to make sure key is valid and up to date
    try {
      const streamsResp = await ytApiRequest('/liveStreams', {
        query: { part: 'snippet,cdn,status', mine: 'true', maxResults: '10' },
      });
      const picked = pickReusableYoutubeStream(streamsResp);
      if (picked) {
        ingest = picked;
      }
    } catch (err) {
      debugBridgeCatch('youtube.listLiveStreams', err);
    }

    if (!ingest || !ingest.streamId || !ingest.rtmpUrl || !ingest.streamKey) {
      const createdStream = await ytApiRequest('/liveStreams', {
        method: 'POST',
        query: { part: 'snippet,cdn,contentDetails,status' },
        body: buildYoutubeStreamInsertBody(),
      });
      ingest = extractYoutubeIngestFromStream(createdStream);
      if (!ingest) {
        throw new Error(
          'Could not obtain YouTube RTMP stream key. Make sure live streaming is enabled on your YouTube channel.'
        );
      }
    }

    saveStore({ ...loadStore(), cachedIngest: ingest });

    const existingId = String(params.existingBroadcastId || '').trim();
    let broadcastId = existingId;

    if (!broadcastId) {
      const broadcastBody = buildYoutubeBroadcastInsertBody({
        title: params.title || 'Live Stream',
        description: params.description || '',
        privacyStatus: params.privacy || 'public',
        latencyPreference: params.latency || 'low',
        madeForKids: Boolean(params.madeForKids),
        enableDvr: params.enableDvr !== false,
        enableAutoStart: params.enableAutoStart !== false,
        enableAutoStop: params.enableAutoStop !== false,
      });

      const createdBroadcast = await ytApiRequest('/liveBroadcasts', {
        method: 'POST',
        query: { part: 'snippet,status,contentDetails' },
        body: broadcastBody,
      });
      broadcastId = String((createdBroadcast && createdBroadcast.id) || '').trim();
      if (!broadcastId) {
        throw new Error('YouTube API did not return a broadcast ID');
      }

      if (params.categoryId) {
        await updateYoutubeVideoCategory({
          broadcastId,
          title: params.title || 'Live Stream',
          description: params.description || '',
          categoryId: params.categoryId,
        }).catch((err) => debugBridgeCatch('youtube.updateVideoCategory', err));
      }
    }

    await ytApiRequest('/liveBroadcasts/bind', {
      method: 'POST',
      query: {
        id: broadcastId,
        part: 'id,contentDetails',
        streamId: ingest.streamId,
      },
    });

    const thumbPath = String(params.thumbnailPath || '').trim();
    if (thumbPath) {
      await uploadYoutubeThumbnail(broadcastId, thumbPath).catch((err) =>
        debugBridgeCatch('youtube.uploadThumbnail', err)
      );
    }

    const watchUrl = `https://www.youtube.com/watch?v=${broadcastId}`;
    return {
      broadcastId,
      watchUrl,
      ytStreamId: ingest.streamId,
      rtmpUrl: ingest.rtmpUrl,
      streamKey: ingest.streamKey,
    };
  }

  async function updateYoutubeVideoCategory({ broadcastId, title, description, categoryId }) {
    const body = buildYoutubeVideoCategoryUpdateBody({
      broadcastId,
      title,
      description,
      categoryId,
    });
    return ytApiRequest('/videos', {
      method: 'PUT',
      query: { part: 'snippet' },
      body,
    });
  }

  async function uploadYoutubeThumbnail(broadcastId, thumbnailPath) {
    const cleanPath = String(thumbnailPath || '').trim();
    if (!cleanPath || !fs.existsSync(cleanPath)) return { uploaded: false };
    const buf = fs.readFileSync(cleanPath);
    const mime = detectThumbnailMime(cleanPath, buf);
    const { accessToken } = await ensureAccessToken();
    const url = `${YOUTUBE_UPLOAD_BASE}/thumbnails/set?videoId=${encodeURIComponent(
      String(broadcastId)
    )}&uploadType=media`;
    await httpsJsonRequest(url, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${accessToken}`,
        'Content-Type': mime,
        Accept: 'application/json',
      },
      body: buf,
      timeoutMs: 25000,
    });
    return { uploaded: true };
  }

  async function listUpcomingBroadcasts() {
    const resp = await ytApiRequest('/liveBroadcasts', {
      query: {
        part: 'snippet,status,contentDetails',
        broadcastStatus: 'upcoming',
        broadcastType: 'all',
        maxResults: '15',
      },
    });
    return { broadcasts: normalizeUpcomingBroadcasts(resp) };
  }

  async function finishYoutubeBroadcast(broadcastId) {
    const cleanId = String(broadcastId || '').trim();
    if (!cleanId) return { finished: false };
    try {
      await ytApiRequest('/liveBroadcasts/transition', {
        method: 'POST',
        query: {
          broadcastStatus: 'complete',
          id: cleanId,
          part: 'id,status',
        },
      });
      return { finished: true };
    } catch (err) {
      // Broadcast may already be auto-stopped by enableAutoStop=true; treat gracefully.
      debugBridgeCatch('youtube.finishBroadcast', err);
      return { finished: false };
    }
  }

  return {
    buildYoutubeAuthStatus,
    saveOAuthClient,
    startGoogleLogin,
    logoutYoutube,
    prepareYoutubeBroadcast,
    finishYoutubeBroadcast,
    listUpcomingBroadcasts,
    uploadYoutubeThumbnail,
    closeActiveOAuthServer,
  };
};
