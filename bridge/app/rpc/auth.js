'use strict';

module.exports = function createAuthRpcHandlers(ctx) {
  const {
    BrowserWindow,
    QR_ASSURANCE_DOMAINS,
    buildAuthStatus,
    generateClientSecret,
    http,
    https,
    injectClientSecretIntoQrUrl,
    liveIm,
    path,
    qrStatusPriority,
    session,
    state,
    syncSessionCookiesAcrossDomains,
    ttFetchJson,
    ttFetchWithMeta,
  } = ctx;

  return {
  'auth.getStatus': async () => buildAuthStatus(),

  'auth.logout': async () => {
    if (liveIm && typeof liveIm.stop === 'function') {
      try {
        liveIm.stop();
      } catch {
        // Best-effort IM teardown during logout.
      }
    }
    const def = session.defaultSession;
    const cookies = await def.cookies.get({});
    for (const c of cookies) {
      const host = (c.domain || 'www.tiktok.com').replace(/^\./, '');
      await def.cookies
        .remove(`https://${host}${c.path || '/'}`, c.name)
        .catch(() => {
          // Ignore already-removed or non-HTTPS cookie variants; clearStorageData wipes the rest.
        });
    }
    // Wipe all TikTok auth storage in defaultSession ONLY (never touch persist:browser-sources).
    if (typeof def.clearStorageData === 'function') {
      await def
        .clearStorageData({
          storages: [
            'cookies',
            'filesystem',
            'indexdb',
            'localstorage',
            'shadercache',
            'websql',
            'serviceworkers',
            'cachestorage',
          ],
        })
        .catch(() => {
          // Best-effort full session storage wipe on logout.
        });
    }
    if (typeof def.clearAuthCache === 'function') {
      await def.clearAuthCache().catch(() => {
        // Best-effort HTTP auth cache wipe.
      });
    }
    if (typeof def.clearCache === 'function') {
      await def.clearCache().catch(() => {
        // Best-effort HTTP cache wipe.
      });
    }
    state.recentPassportSetCookies = [];
    state.userRegion = '';
    await def.cookies.flushStore().catch(() => {
      // Best-effort flush to SQLite cookie store.
    });
    return { loggedIn: false };
  },

  'auth.importCookies': async (params) => {
    const list = Array.isArray(params.cookies) ? params.cookies : [];
    let imported = 0;
    for (const c of list) {
      if (!c || !c.name || !c.value) continue;
      const domain = c.domain || '.tiktok.com';
      const cleanHost = domain.startsWith('.') ? domain.slice(1) : domain;
      const url = `https://${cleanHost}${c.path || '/'}`;
      await session.defaultSession.cookies
        .set({
          url,
          name: String(c.name),
          value: String(c.value),
          domain,
          path: c.path || '/',
          secure: c.secure !== false,
          sameSite: 'no_restriction',
          httpOnly: Boolean(c.httpOnly),
        })
        .catch(() => {});
      imported++;
    }
    await syncSessionCookiesAcrossDomains();
    return { imported };
  },

  'auth.getQrCode': async () => {
    state.recentPassportSetCookies = [];
    const clientSecret = generateClientSecret(8);
    const nextParam = encodeURIComponent('https://www.tiktok.com');

    const endpoints = [
      `https://api16-normal-c-alisg.tiktokv.com/passport/web/get_qrcode/?next=${nextParam}&service=${nextParam}`,
      `https://api.tiktokv.com/passport/web/get_qrcode/?next=${nextParam}&service=${nextParam}`,
      `https://www.tiktok.com/passport/web/get_qrcode/?next=${nextParam}`,
    ];

    let lastRes = null;
    for (const ep of endpoints) {
      try {
        const res = await ttFetchJson(ep, { skipDispatch: true });
        lastRes = res;
        const data = res && res.data;
        if (data && data.token && (data.qrcode_index_url || data.qrcode)) {
          const qrUrl = data.qrcode_index_url
            ? injectClientSecretIntoQrUrl(data.qrcode_index_url, clientSecret)
            : '';
          const rawQrcode = String(data.qrcode || '');
          const qrPngBase64 =
            rawQrcode && !rawQrcode.startsWith('http') ? rawQrcode : '';
          return {
            message: res.message || 'success',
            data: {
              ...data,
              token: String(data.token),
              clientSecret,
              qrcode_index_url: qrUrl,
              qrPngBase64,
            },
          };
        }
      } catch {}
    }
    return lastRes || { message: 'error', data: {} };
  },

  'auth.checkQrConnect': async (params) => {
    const token = encodeURIComponent(String(params.token || ''));
    const clientSecret = String(params.clientSecret || '');
    const nextParam = encodeURIComponent('https://www.tiktok.com');

    // Poll all 3 global regional Passport clusters concurrently (matching checkQRCodeStateAcrossDomains in main.041f3e00.js)
    const domainChecks = await Promise.all(
      QR_ASSURANCE_DOMAINS.map(async (domain) => {
        const paths = [
          `/passport/web/check_qrconnect/?token=${token}&next=${nextParam}&service=${nextParam}&multi_login=1`,
          `/passport/mobile/check_qrconnect/?token=${token}&service=${nextParam}&multi_login=1`,
        ];
        let bestForDomain = { domain, status: '', data: {}, setCookies: [] };
        for (const p of paths) {
          try {
            const { json, setCookies } = await ttFetchWithMeta(`https://${domain}${p}`, {
              skipDispatch: true,
            });
            const data = (json && json.data) || {};
            const st = String(data.status || '');
            if (qrStatusPriority(st) > qrStatusPriority(bestForDomain.status)) {
              bestForDomain = { domain, status: st, data, setCookies };
            }
            if (st === 'confirmed' || st === 'scanned') break;
          } catch {}
        }
        return bestForDomain;
      })
    );

    const exactSecretMatch = clientSecret
      ? domainChecks.find(
          (item) =>
            item.data &&
            item.data.client_secret === clientSecret &&
            qrStatusPriority(item.status) >= 4
        )
      : null;

    const winner =
      exactSecretMatch ||
      domainChecks.reduce((acc, cur) =>
        qrStatusPriority(cur.status) > qrStatusPriority(acc.status) ? cur : acc
      );

    if (winner.status === 'confirmed') {
      const extraCookies = [...(winner.setCookies || [])];

      // Follow redirect_url if provided by Passport to collect any additional web session cookies
      if (winner.data && typeof winner.data.redirect_url === 'string' && winner.data.redirect_url.startsWith('http')) {
        try {
          const redir = await ttFetchWithMeta(winner.data.redirect_url, { skipDispatch: true });
          if (Array.isArray(redir.setCookies)) {
            extraCookies.push(...redir.setCookies);
          }
        } catch {}
      }

      await syncSessionCookiesAcrossDomains(extraCookies);
      const auth = await buildAuthStatus();
      return {
        message: 'success',
        data: {
          ...winner.data,
          status: 'confirmed',
          domain: winner.domain,
        },
        auth,
      };
    }

    return {
      message: 'success',
      data: {
        ...(winner.data || {}),
        status: winner.status || 'new',
        domain: winner.domain,
      },
    };
  },

  'auth.openBrowserLogin': async () => {
    return new Promise((resolve) => {
      const win = new BrowserWindow({
        width: 480,
        height: 680,
        title: 'TikTok Account Login - TikTok Studio Lite',
        autoHideMenuBar: true,
        webPreferences: {
          nodeIntegration: false,
          contextIsolation: true,
        },
      });
      let finished = false;
      const checkInterval = setInterval(async () => {
        try {
          const cookies = await session.defaultSession.cookies.get({});
          const ok = cookies.some(
            (c) => c.name === 'sessionid' || c.name === 'sessionid_ss' || c.name === 'sid_tt'
          );
          if (ok && !finished) {
            finished = true;
            clearInterval(checkInterval);
            await syncSessionCookiesAcrossDomains();
            if (!win.isDestroyed()) win.destroy();
            resolve({ loggedIn: true });
          }
        } catch {}
      }, 1000);

      win.on('closed', () => {
        clearInterval(checkInterval);
        if (!finished) {
          finished = true;
          resolve({ loggedIn: false });
        }
      });
      win.loadURL('https://www.tiktok.com/login');
    });
  },

  };
};
