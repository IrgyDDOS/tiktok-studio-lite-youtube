'use strict';

const zlib = require('node:zlib');

// Standard IEEE 802.3 CRC32 fallback for Electron/Node builds without zlib.crc32
const PNG_SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
const PNG_IEND = Buffer.from([0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130]);
let crcTable = null;
function computeCrc32(buf, initial = 0) {
  if (typeof zlib.crc32 === 'function') {
    return zlib.crc32(buf, initial) >>> 0;
  }
  if (!crcTable) {
    crcTable = new Uint32Array(256);
    for (let i = 0; i < 256; i += 1) {
      let c = i;
      for (let k = 0; k < 8; k += 1) {
        c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      }
      crcTable[i] = c >>> 0;
    }
  }
  let c = (initial ^ 0xffffffff) >>> 0;
  for (let i = 0; i < buf.length; i += 1) {
    c = crcTable[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function makePngChunk(typeStr, data) {
  const chunk = Buffer.allocUnsafe(12 + data.length);
  chunk.writeUInt32BE(data.length, 0);
  chunk.write(typeStr, 4, 4, 'ascii');
  if (data.length > 0) {
    data.copy(chunk, 8);
  }
  const crc = computeCrc32(chunk.subarray(4, 8 + data.length));
  chunk.writeUInt32BE(crc, 8 + data.length);
  return chunk;
}

// Fast async BGRA -> RGBA level-1 PNG encoder (~5-8ms off-thread vs ~65ms sync Electron toPNG)
function encodeBgraToFastPngAsync(bgra, width, height, scratchScanlines) {
  return new Promise((resolve, reject) => {
    const rowBytes = width * 4;
    const stride = rowBytes + 1;
    const rawLen = stride * height;
    const raw =
      scratchScanlines && scratchScanlines.length === rawLen
        ? scratchScanlines
        : Buffer.allocUnsafe(rawLen);
    const src32 = new Uint32Array(bgra.buffer, bgra.byteOffset, width * height);
    for (let y = 0; y < height; y += 1) {
      const dstOff = y * stride;
      raw[dstOff] = 0;
      const sBase = y * width;
      for (let x = 0; x < width; x += 1) {
        const v = src32[sBase + x];
        const d = dstOff + 1 + (x << 2);
        if (v === 0) {
          raw[d] = 0;
          raw[d + 1] = 0;
          raw[d + 2] = 0;
          raw[d + 3] = 0;
        } else {
          raw[d] = (v >>> 16) & 0xff;
          raw[d + 1] = (v >>> 8) & 0xff;
          raw[d + 2] = v & 0xff;
          raw[d + 3] = (v >>> 24) & 0xff;
        }
      }
    }
    zlib.deflate(raw, { level: 1 }, (err, compressed) => {
      if (err) {
        reject(err);
        return;
      }
      const ihdrData = Buffer.allocUnsafe(13);
      ihdrData.writeUInt32BE(width, 0);
      ihdrData.writeUInt32BE(height, 4);
      ihdrData[8] = 8; // bit depth
      ihdrData[9] = 6; // RGBA
      ihdrData[10] = 0;
      ihdrData[11] = 0;
      ihdrData[12] = 0;
      const ihdr = makePngChunk('IHDR', ihdrData);
      const idat = makePngChunk('IDAT', compressed);
      resolve({ png: Buffer.concat([PNG_SIG, ihdr, idat, PNG_IEND]), scratch: raw });
    });
  });
}

module.exports = function createBrowserSourceRuntime(ctx) {
  const {
    BROWSER_DEBUG_LOG_KEEP_BYTES,
    BROWSER_DEBUG_LOG_MAX_BYTES,
    BROWSER_PREVIEW_MIN_INTERVAL_MS,
    BROWSER_SOURCE_PARTITION,
    BrowserWindow,
    app,
    appDir,
    buildBrowserVisibilityOverrideScript,
    buildVisualUniAttrFromLayer,
    callMediaSdk,
    clampBrowserSourceDimensions,
    deleteBrowserFrameFiles,
    fs,
    isAllowedBrowserNavigationUrl,
    isShuttingDown,
    isSolidOpaqueWhiteBgra,
    normalizeConsoleMessageArgs,
    path,
    redactInlineUrls,
    redactUrl,
    sanitizeBrowserLayerId,
    sanitizeBrowserUserAgent,
    sendEvent,
    session,
    state,
    truncateDebugLogBuffer,
    userDataDir,
    validateBrowserSourceUrl,
    webFrameMain,
  } = ctx;
  const checkShuttingDown =
    typeof isShuttingDown === 'function' ? isShuttingDown : () => false;

// 1x1 fully transparent PNG RGBA(0,0,0,0) so ls_image.Create succeeds immediately before first browser paint
const TRANSPARENT_1X1_PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR4nGNgAAIAAAUAAXpeqz8AAAAASUVORK5CYII=',
  'base64'
);

function buildTransparentPngSync(width, height) {
  try {
    const w = Math.max(1, Math.min(1920, Math.round(Number(width) || 1)));
    const h = Math.max(1, Math.min(1920, Math.round(Number(height) || 1)));
    if (w <= 1 && h <= 1) return TRANSPARENT_1X1_PNG;
    const raw = Buffer.alloc((w * 4 + 1) * h, 0);
    const compressed = zlib.deflateSync(raw, { level: 1 });
    const ihdrData = Buffer.allocUnsafe(13);
    ihdrData.writeUInt32BE(w, 0);
    ihdrData.writeUInt32BE(h, 4);
    ihdrData[8] = 8;
    ihdrData[9] = 6;
    ihdrData[10] = 0;
    ihdrData[11] = 0;
    ihdrData[12] = 0;
    return Buffer.concat([PNG_SIG, makePngChunk('IHDR', ihdrData), makePngChunk('IDAT', compressed), PNG_IEND]);
  } catch {
    return TRANSPARENT_1X1_PNG;
  }
}

// Electron Windows OSR capturePage() often composites transparent pages onto solid white #FFFFFF
// even when HTML/CSS is transparent. Detect frames with zero transparency and dominant white backdrop.
function isOpaqueWhiteBackdropCaptureBgra(bgra, width, height) {
  if (!bgra || width < 32 || height < 32 || bgra.length < width * height * 4) return false;
  let total = 0;
  let whiteOpaque = 0;
  let hasTransparent = false;
  const stepX = Math.max(1, Math.floor(width / 48));
  const stepY = Math.max(1, Math.floor(height / 48));
  for (let y = 0; y < height; y += stepY) {
    const row = y * width;
    for (let x = 0; x < width; x += stepX) {
      const idx = (row + x) * 4;
      const b = bgra[idx];
      const g = bgra[idx + 1];
      const r = bgra[idx + 2];
      const a = bgra[idx + 3];
      total += 1;
      if (a < 250) {
        hasTransparent = true;
        return false;
      }
      if (r >= 250 && g >= 250 && b >= 250) {
        whiteOpaque += 1;
      }
    }
  }
  return !hasTransparent && total > 0 && whiteOpaque * 100 >= total * 50;
}

function destroyBrowserSource(clientId, options = {}) {
  const deleteFiles = Boolean(options && options.deleteFiles);
  const rec = state.browserWindows.get(clientId);
  if (rec) {
    state.browserWindows.delete(clientId);
    if (rec.captureTimer) {
      clearInterval(rec.captureTimer);
      rec.captureTimer = null;
    }
    if (rec.flushTimer) {
      clearTimeout(rec.flushTimer);
      rec.flushTimer = null;
    }
    if (rec.previewTimer) {
      clearTimeout(rec.previewTimer);
      rec.previewTimer = null;
    }
    if (rec.readyTimer) {
      clearTimeout(rec.readyTimer);
      rec.readyTimer = null;
    }
    if (rec.retiredSourceId) {
      const staleId = rec.retiredSourceId;
      rec.retiredSourceId = null;
      callMediaSdk('ls_source.DestorySource', { sourceIds: [staleId] }).catch(() => {});
    }
    rec.pendingPng = null;
    rec.pendingImage = null;
    rec.pendingTag = '';
    rec.lastPng = null;
    rec.lastBitmap = null;
    rec.scanlineScratch = null;
    try {
      if (rec.win && !rec.win.isDestroyed()) {
        rec.win.destroy();
      }
    } catch {
      // Best-effort cleanup: window may already be tearing down.
    }
  }
  if (deleteFiles) {
    sendEvent('browser.status', { layerId: clientId, state: 'closed' });
    const frameDir = path.join(userDataDir, 'browser_frames');
    deleteBrowserFrameFiles(frameDir, clientId, (name, err) => {
      sendEvent('bridge.warn', {
        stage: 'browserSourceCleanup',
        layerId: clientId,
        message: `Failed deleting ${name}: ${String(err)}`,
      });
    });
  }
}

function destroyAllBrowserSources() {
  for (const cid of Array.from(state.browserWindows.keys())) {
    destroyBrowserSource(cid);
  }
}


async function createBrowserVisualLayer(layer, payload, canvasW, canvasH, fps) {
    const rawUrl = (payload && payload.url) || layer.sourceKey || '';
    const validUrl = validateBrowserSourceUrl(rawUrl);
    if (!validUrl) {
      throw new Error(`Invalid browser source URL (must be http:// or https://): ${rawUrl}`);
    }
    const clientId = String(layer.id || 'browser');
    destroyBrowserSource(clientId);

    const { width: bw, height: bh } = clampBrowserSourceDimensions(
      layer.sourceWidth,
      layer.sourceHeight
    );
    const bfps = Math.max(5, Math.min(60, Math.round(Number(layer.cameraFps) || 30)));
    const muted = Boolean(payload && payload.muted);
    const customCss = String((payload && payload.customCss) || '').trim();

    const frameDir = path.join(userDataDir, 'browser_frames');
    fs.mkdirSync(frameDir, { recursive: true });
    const safeId = sanitizeBrowserLayerId(clientId);
    const slot0 = path.join(frameDir, `browser_${safeId}_0.png`);
    const slot1 = path.join(frameDir, `browser_${safeId}_1.png`);
    const latestPath = path.join(frameDir, `browser_${safeId}_latest.png`);
    const initialTransparent = buildTransparentPngSync(bw, bh);
    fs.writeFileSync(slot0, initialTransparent);
    fs.writeFileSync(latestPath, initialTransparent);

    const uniAttr = buildVisualUniAttrFromLayer(layer, canvasW, canvasH, fps, 5);
    const res = await callMediaSdk('ls_image.Create', {
      visualUniAttr: uniAttr,
      createParam: {
        materialParam: {
          path: slot0,
          size: { x: bw, y: bh },
          loop: true,
        },
      },
    });
    const visualId = (res && res.visualId) || null;
    const initialSourceId = (res && res.sourceId) ? String(res.sourceId) : null;
    if (visualId) {
      const debugLogPath = path.join(frameDir, `browser_${safeId}_debug.log`);
      const logDebug = (msg) => {
        try {
          fs.appendFileSync(debugLogPath, `[${new Date().toISOString()}] ${msg}\n`);
          const st = fs.statSync(debugLogPath);
          if (st.size > BROWSER_DEBUG_LOG_MAX_BYTES) {
            const raw = fs.readFileSync(debugLogPath);
            const trimmed = truncateDebugLogBuffer(
              raw,
              BROWSER_DEBUG_LOG_MAX_BYTES,
              BROWSER_DEBUG_LOG_KEEP_BYTES
            );
            if (trimmed) {
              fs.writeFileSync(debugLogPath, trimmed);
            }
          }
        } catch {
          // Best-effort diagnostic logging; ignore I/O errors to avoid cascading failures.
        }
      };
      try {
        fs.writeFileSync(
          debugLogPath,
          `[${new Date().toISOString()}] init url=${redactUrl(validUrl)} size=${bw}x${bh}@${bfps} partition=${BROWSER_SOURCE_PARTITION}\n`
        );
      } catch {
        // Best-effort debug log initialization.
      }

      const win = new BrowserWindow({
        width: bw,
        height: bh,
        show: false,
        frame: false,
        transparent: true,
        backgroundColor: '#00000000',
        webPreferences: {
          partition: BROWSER_SOURCE_PARTITION,
          offscreen: true,
          contextIsolation: true,
          nodeIntegration: false,
          // Preload only imports `webFrame`, which is supported in Electron sandboxed preloads.
          sandbox: true,
          backgroundThrottling: false,
          preload: path.join(appDir, 'browser_source_preload.js'),
        },
      });
      try {
        win.webContents.setBackgroundThrottling(false);
      } catch (e) {
        logDebug(`setBackgroundThrottling err=${String(e)}`);
      }
      win.webContents.on('console-message', (...args) => {
        const c = normalizeConsoleMessageArgs(...args);
        const safeSource = c.sourceId ? redactUrl(c.sourceId) : '';
        const loc = safeSource ? ` (${safeSource}:${c.line})` : c.line ? ` (line ${c.line})` : '';
        const safeMsg = redactInlineUrls(c.message).slice(0, 1024);
        logDebug(`console[${c.level}] ${safeMsg}${loc}`);
      });
      win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
      win.webContents.on('will-navigate', (event, targetUrl) => {
        if (!isAllowedBrowserNavigationUrl(targetUrl)) {
          event.preventDefault();
          logDebug(`will-navigate blocked url=${redactUrl(targetUrl)}`);
        }
      });
      win.webContents.on('will-redirect', (event, targetUrl) => {
        if (!isAllowedBrowserNavigationUrl(targetUrl)) {
          event.preventDefault();
          logDebug(`will-redirect blocked url=${redactUrl(targetUrl)}`);
        }
      });
      win.webContents.on('render-process-gone', (_e, details) => {
        logDebug(`render-process-gone reason=${details && details.reason} exitCode=${details && details.exitCode}`);
      });
      win.webContents.on('did-fail-provisional-load', (_e, code, desc, failedUrl, isMainFrame) => {
        if (code === -3 && isMainFrame !== false) return;
        logDebug(
          `did-fail-provisional-load code=${code} desc=${desc} main=${isMainFrame !== false} url=${redactUrl(failedUrl)}`
        );
      });
      const rawSessionUa =
        (win.webContents.session && win.webContents.session.getUserAgent()) ||
        win.webContents.getUserAgent() ||
        '';
      const cleanUa = sanitizeBrowserUserAgent(rawSessionUa, app.getName());
      if (cleanUa) {
        win.webContents.setUserAgent(cleanUa);
      }
      win.webContents.setFrameRate(bfps);
      win.webContents.setAudioMuted(muted);
      const rec = {
        win,
        visualId,
        currentSourceId: initialSourceId,
        retiredSourceId: null,
        defaultUniAttr: uniAttr,
        slot: 1,
        lastPaintAt: 0,
        lastPreviewWriteAt: 0,
        paintInflight: false,
        paintCount: 0,
        readyToPaint: false,
        finishedLoadAt: 0,
        hadNonWhiteFrame: false,
        pendingPng: null,
        pendingImage: null,
        pendingTag: '',
        lastPng: null,
        lastBitmap: null,
        scanlineScratch: null,
        flushTimer: null,
        previewTimer: null,
        captureTimer: null,
        readyTimer: null,
        url: validUrl,
        logDebug,
      };
      state.browserWindows.set(clientId, rec);

      const writePreviewLatest = (pngBuf) => {
        if (
          !pngBuf ||
          pngBuf.length === 0 ||
          checkShuttingDown() ||
          state.browserWindows.get(clientId) !== rec
        ) {
          return;
        }
        const tmpLatest = `${latestPath}.tmp`;
        rec.lastPreviewWriteAt = Date.now();
        if (fs.promises && typeof fs.promises.writeFile === 'function' && pngBuf.length > 4096) {
          fs.promises
            .writeFile(tmpLatest, pngBuf)
            .then(() => {
              if (checkShuttingDown() || state.browserWindows.get(clientId) !== rec) return;
              return fs.promises.rename(tmpLatest, latestPath);
            })
            .catch((err) => {
              logDebug(`preview write err=${String(err)}`);
            });
          return;
        }
        try {
          fs.writeFileSync(tmpLatest, pngBuf);
          fs.renameSync(tmpLatest, latestPath);
        } catch (err) {
          logDebug(`preview write err=${String(err)}`);
        }
      };

      const schedulePreviewWrite = (pngBuf) => {
        const now = Date.now();
        const elapsed = now - rec.lastPreviewWriteAt;
        if (elapsed >= BROWSER_PREVIEW_MIN_INTERVAL_MS) {
          if (rec.previewTimer) {
            clearTimeout(rec.previewTimer);
            rec.previewTimer = null;
          }
          writePreviewLatest(pngBuf);
          return;
        }
        if (!rec.previewTimer) {
          rec.previewTimer = setTimeout(() => {
            rec.previewTimer = null;
            if (rec.lastPng && state.browserWindows.get(clientId) === rec) {
              writePreviewLatest(rec.lastPng);
            }
          }, BROWSER_PREVIEW_MIN_INTERVAL_MS - elapsed);
        }
      };

      const minIntervalMs = Math.max(16, Math.floor(1000 / bfps));
      const finishFlush = () => {
        rec.paintInflight = false;
        if ((rec.pendingImage || rec.pendingPng) && state.browserWindows.get(clientId) === rec) {
          flushPng();
        }
      };

      const dispatchPngBuffer = (png) => {
        if (
          !png ||
          png.length === 0 ||
          checkShuttingDown() ||
          state.browserWindows.get(clientId) !== rec
        ) {
          finishFlush();
          return;
        }
        if (rec.lastPng && rec.lastPng.length === png.length && Buffer.compare(rec.lastPng, png) === 0) {
          finishFlush();
          return;
        }
        rec.lastPng = png;
        rec.lastPaintAt = Date.now();
        try {
          const targetPath = rec.slot === 0 ? slot0 : slot1;
          rec.slot = rec.slot === 0 ? 1 : 0;
          const doSetFile = async () => {
            if (checkShuttingDown() || state.browserWindows.get(clientId) !== rec) {
              finishFlush();
              return;
            }
            schedulePreviewWrite(png);
            try {
              // MediaSDK 1.41.2 ls_image.SetFile fails with MediaSourceResetFile ("url" vs "file_path").
              // Use ls_source.CreateSource(IMAGE) + ls_layer.UpdateLayerSource (CanvasItemChangeVisual)
              // with double-buffered source retirement and re-apply layer transform/crop cleanly!
              const createdSrc = await callMediaSdk('ls_source.CreateSource', {
                sourceType: 5, // SOURCE_TYPE_IMAGE
                sourceInfo: {
                  imageInfo: {
                    materialParam: {
                      path: targetPath,
                      size: { x: bw, y: bh },
                      loop: false,
                    },
                  },
                },
              }).catch(() => null);
              if (createdSrc && createdSrc.sourceId) {
                const nextSourceId = String(createdSrc.sourceId);
                if (checkShuttingDown() || state.browserWindows.get(clientId) !== rec) {
                  callMediaSdk('ls_source.DestorySource', { sourceIds: [nextSourceId] }).catch(() => {});
                  finishFlush();
                  return;
                }
                await callMediaSdk('ls_layer.UpdateLayerSource', {
                  layerId: rec.visualId,
                  targetSourceId: nextSourceId,
                });
                const mapEntry = state.visualLayerMap && state.visualLayerMap.get(clientId);
                const activeAttr = (mapEntry && mapEntry.lastAppliedUniAttr) || rec.defaultUniAttr;
                if (activeAttr) {
                  await callMediaSdk('ls_visual.SetVisualUniAttr', {
                    visualId: rec.visualId,
                    visualUniAttr: activeAttr,
                  }).catch(() => {});
                }
                const toDestroy = rec.retiredSourceId;
                rec.retiredSourceId =
                  rec.currentSourceId && rec.currentSourceId !== nextSourceId
                    ? rec.currentSourceId
                    : null;
                rec.currentSourceId = nextSourceId;
                if (toDestroy && toDestroy !== nextSourceId) {
                  callMediaSdk('ls_source.DestorySource', { sourceIds: [toDestroy] }).catch(() => {});
                }
              } else {
                await callMediaSdk('ls_image.SetFile', {
                  visualId: rec.visualId,
                  path: targetPath,
                });
              }
            } catch (err) {
              logDebug(`SetFile err=${String(err)}`);
            } finally {
              finishFlush();
            }
          };
          if (fs.promises && typeof fs.promises.writeFile === 'function' && png.length > 4096) {
            fs.promises
              .writeFile(targetPath, png)
              .then(doSetFile)
              .catch((err) => {
                logDebug(`flushPng write err=${String(err)}`);
                finishFlush();
              });
            return;
          }
          fs.writeFileSync(targetPath, png);
          doSetFile();
          return;
        } catch (err) {
          logDebug(`flushPng err=${String(err)}`);
        }
        finishFlush();
      };

      const flushPng = () => {
        if (checkShuttingDown() || rec.paintInflight || state.browserWindows.get(clientId) !== rec) {
          return;
        }
        if (!rec.pendingImage && !rec.pendingPng) return;
        const elapsed = Date.now() - rec.lastPaintAt;
        if (elapsed < minIntervalMs) {
          if (!rec.flushTimer) {
            rec.flushTimer = setTimeout(() => {
              rec.flushTimer = null;
              flushPng();
            }, minIntervalMs - elapsed);
          }
          return;
        }
        if (rec.pendingPng) {
          const png = rec.pendingPng;
          if (rec.retiredSourceId) {
      const staleId = rec.retiredSourceId;
      rec.retiredSourceId = null;
      callMediaSdk('ls_source.DestorySource', { sourceIds: [staleId] }).catch(() => {});
    }
    rec.pendingPng = null;
          rec.paintInflight = true;
          dispatchPngBuffer(png);
          return;
        }
        const image = rec.pendingImage;
        const tag = rec.pendingTag || 'paint';
        rec.pendingImage = null;
        rec.pendingTag = '';
        if (!image || image.isEmpty()) return;
        try {
          const sz = image.getSize();
          const pixelCount = sz.width * sz.height;
          if (tag === 'capturePage' && rec.paintCount > 0) {
            return;
          }
          if (
            !rec.hadNonWhiteFrame &&
            (rec.finishedLoadAt === 0 || Date.now() - rec.finishedLoadAt < 1200)
          ) {
            const bmpCheck = image.toBitmap();
            if (isSolidOpaqueWhiteBgra(bmpCheck, sz.width, sz.height)) {
              logDebug(`${tag} skipped initial solid-white flash ${sz.width}x${sz.height}`);
              return;
            }
          }
          if (tag === 'capturePage' && typeof image.toBitmap === 'function') {
            const bmpCap = image.toBitmap();
            if (isOpaqueWhiteBackdropCaptureBgra(bmpCap, sz.width, sz.height)) {
              logDebug(`capturePage skipped opaque-white OSR composite ${sz.width}x${sz.height}`);
              return;
            }
          }
          rec.hadNonWhiteFrame = true;
          // Use fast off-thread level-1 PNG encoder for real overlay resolutions (>= 256x256)
          // to sustain 60 FPS without blocking Electron's main/OSR paint thread.
          if (pixelCount >= 65536 && typeof image.toBitmap === 'function') {
            const bmp = image.toBitmap();
            if (bmp && bmp.length === pixelCount * 4) {
              if (rec.lastBitmap && rec.lastBitmap.length === bmp.length && Buffer.compare(rec.lastBitmap, bmp) === 0) {
                return;
              }
              rec.lastBitmap = bmp;
              rec.paintInflight = true;
              encodeBgraToFastPngAsync(bmp, sz.width, sz.height, rec.scanlineScratch)
                .then(({ png, scratch }) => {
                  rec.scanlineScratch = scratch;
                  rec.paintCount += 1;
                  if (rec.paintCount <= 5 || rec.paintCount % 100 === 0) {
                    logDebug(`${tag} #${rec.paintCount} ${sz.width}x${sz.height} bytes=${png.length}`);
                  }
                  dispatchPngBuffer(png);
                })
                .catch((err) => {
                  logDebug(`fastPng err=${String(err)}`);
                  finishFlush();
                });
              return;
            }
          }
          const png = image.toPNG();
          if (png && png.length > 0) {
            rec.paintCount += 1;
            if (rec.paintCount <= 5 || rec.paintCount % 100 === 0) {
              logDebug(`${tag} #${rec.paintCount} ${sz.width}x${sz.height} bytes=${png.length}`);
            }
            rec.paintInflight = true;
            dispatchPngBuffer(png);
          }
        } catch (err) {
          logDebug(`enqueueImageFrame err=${String(err)}`);
          finishFlush();
        }
      };

      const enqueueImageFrame = (image, tag) => {
        if (
          checkShuttingDown() ||
          !rec.readyToPaint ||
          state.browserWindows.get(clientId) !== rec ||
          !image ||
          image.isEmpty()
        ) {
          return;
        }
        rec.pendingImage = image;
        rec.pendingTag = tag;
        flushPng();
      };

      const enablePaintingOnceReady = () => {
        if (
          rec.readyToPaint ||
          checkShuttingDown() ||
          win.isDestroyed() ||
          state.browserWindows.get(clientId) !== rec
        ) {
          return;
        }
        rec.readyToPaint = true;
        try {
          win.webContents.startPainting();
        } catch (err) {
          logDebug(`startPainting err=${String(err)}`);
        }
      };

      win.webContents.on('dom-ready', () => {
        logDebug('dom-ready');
        if (!win.isDestroyed()) {
          win.webContents
            .executeJavaScript(buildBrowserVisibilityOverrideScript())
            .then((vis) => {
              if (vis && vis.error) {
                logDebug(`visibility override err=${vis.error}`);
              } else {
                logDebug(
                  `visibility before=${vis && vis.before} after=${vis && vis.after} hasFocus=${vis && vis.hasFocus}`
                );
              }
            })
            .catch((err) => {
              logDebug(`visibility override err=${String(err)}`);
            });
          const baseCssPromise = win.webContents
            .insertCSS(
              ':root, html, body { background: transparent !important; background-color: transparent !important; overflow: hidden !important; }'
            )
            .catch((err) => {
              logDebug(`insertCSS err=${String(err)}`);
            });
          const customCssPromise = customCss
            ? win.webContents.insertCSS(customCss).catch((err) => {
                logDebug(`customCss err=${String(err)}`);
              })
            : Promise.resolve();
          Promise.all([baseCssPromise, customCssPromise]).finally(() => {
            enablePaintingOnceReady();
          });
        }
      });
      win.webContents.on('did-frame-finish-load', (_e, isMainFrame, frameProcessId, frameRoutingId) => {
        if (
          isMainFrame ||
          checkShuttingDown() ||
          win.isDestroyed() ||
          state.browserWindows.get(clientId) !== rec
        ) {
          return;
        }
        try {
          const frame =
            webFrameMain && typeof webFrameMain.fromId === 'function'
              ? webFrameMain.fromId(frameProcessId, frameRoutingId)
              : null;
          if (!frame || frame.isDestroyed()) return;
          const frameUrl = String(frame.url || '');
          if (!frameUrl.startsWith('http://') && !frameUrl.startsWith('https://')) return;
          const safeFrameUrl = redactUrl(frameUrl);
          logDebug(`subframe-finish-load url=${safeFrameUrl}`);
          frame
            .executeJavaScript(buildBrowserVisibilityOverrideScript())
            .then((vis) => {
              if (vis && vis.error) {
                logDebug(`subframe visibility err=${vis.error} url=${safeFrameUrl}`);
              } else {
                logDebug(
                  `subframe visibility before=${vis && vis.before} after=${vis && vis.after} hasFocus=${vis && vis.hasFocus} url=${safeFrameUrl}`
                );
              }
            })
            .catch((err) => {
              logDebug(`subframe visibility err=${String(err)} url=${safeFrameUrl}`);
            });
        } catch (err) {
          logDebug(`did-frame-finish-load err=${String(err)}`);
        }
      });
      win.webContents.on('did-finish-load', () => {
        logDebug(`did-finish-load url=${redactUrl(win.webContents.getURL())}`);
        rec.finishedLoadAt = Date.now();
        enablePaintingOnceReady();
        if (checkShuttingDown() || win.isDestroyed() || state.browserWindows.get(clientId) !== rec) {
          return;
        }
        if (rec.readyTimer) {
          clearTimeout(rec.readyTimer);
        }
        // Brief settle after did-finish-load so overlay SPA scripts / WebSockets can connect
        // before the UI marks the Browser Source as ready.
        rec.readyTimer = setTimeout(() => {
          rec.readyTimer = null;
          if (!checkShuttingDown() && !win.isDestroyed() && state.browserWindows.get(clientId) === rec) {
            sendEvent('browser.status', { layerId: clientId, state: 'ready' });
          }
        }, 450);
        win.webContents
          .capturePage()
          .then((img) => enqueueImageFrame(img, 'capturePage'))
          .catch((e) => logDebug(`capturePage err=${String(e)}`));
      });
      win.webContents.on('did-fail-load', (_e, code, desc, failedUrl, isMainFrame) => {
        if (code === -3 && isMainFrame !== false) return;
        const safeFailed = redactUrl(failedUrl || validUrl);
        logDebug(`did-fail-load code=${code} desc=${desc} main=${isMainFrame !== false} url=${safeFailed}`);
        if (isMainFrame !== false) {
          if (rec.readyTimer) {
            clearTimeout(rec.readyTimer);
            rec.readyTimer = null;
          }
          sendEvent('browser.status', { layerId: clientId, state: 'error' });
          sendEvent('bridge.warn', {
            stage: 'browserSource',
            layerId: clientId,
            message: `Browser source load failed (${code}: ${desc}) for ${safeFailed}`,
          });
        }
      });
      win.webContents.on('paint', (_evt, _dirty, image) => {
        enqueueImageFrame(image, 'paint');
      });
      sendEvent('browser.status', { layerId: clientId, state: 'loading' });
      win.loadURL(validUrl).catch((e) => logDebug(`loadURL err=${redactInlineUrls(String(e))}`));
    }

    return {
      visualId,
      effectiveType: 5,
      backend: 'ls_image',
      method: 'browser',
      windowParam: null,
      matchedLive: true,
      sourceWidth: bw,
      sourceHeight: bh,
      uniAttr,
    };
}

  return {
    destroyBrowserSource,
    destroyAllBrowserSources,
    createBrowserVisualLayer,
  };
};
