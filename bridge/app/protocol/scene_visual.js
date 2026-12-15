'use strict';

const {
  clampFinite,
  isSelfStudioWindow,
  normalizeExeBasename,
  normalizeHwndKey,
  parsePositivePid,
} = require('./stream_audio.js');

const DESKTOP_WGC_EXE_SET = new Set([
  'msedgewebview2.exe',
  'msedge.exe',
  'chrome.exe',
  'firefox.exe',
  'brave.exe',
  'opera.exe',
  'vivaldi.exe',
  'arc.exe',
  'iexplore.exe',
  'antigravity.exe',
  'code.exe',
  'code - insiders.exe',
  'cursor.exe',
  'windsurf.exe',
  'zed.exe',
  'devenv.exe',
  'electron.exe',
  'discord.exe',
  'discordptb.exe',
  'discordcanary.exe',
  'slack.exe',
  'teams.exe',
  'ms-teams.exe',
  'whatsapp.exe',
  'telegram.exe',
  'zoom.exe',
  'skype.exe',
  'spotify.exe',
  'obs64.exe',
  'obs32.exe',
  'tiktok live studio.exe',
  'tiktok-studio-lite.exe',
  'applicationframehost.exe',
  'explorer.exe',
  'notepad.exe',
  'windowsterminal.exe',
  'powershell.exe',
  'pwsh.exe',
  'cmd.exe',
  'taskmgr.exe',
  'systemsettings.exe',
]);

const DESKTOP_WGC_CLASS_SET = new Set([
  'Chrome_WidgetWin_0',
  'Chrome_WidgetWin_1',
  'Chrome_RenderWidgetHostHWND',
  'CabinetWClass',
  'CASCADIA_HOSTING_WINDOW_CLASS',
  'MozillaWindowClass',
]);

// UWP window classes: only force WGC when hosted by ApplicationFrameHost.exe (or desktop shell/unknown exe),
// NOT when executeName identifies a real UWP game such as Minecraft.Windows.exe (game_visual_source.dll
// explicitly unwraps ApplicationFrameWindow to hook UWP DX11/DX12 swapchains, with 3s fallback to WGC).
const UWP_HOST_CLASS_SET = new Set(['ApplicationFrameWindow', 'Windows.UI.Core.CoreWindow']);

function shouldCaptureGameViaWindowWgc(layer) {
  if (!layer || typeof layer !== 'object') return false;
  if (Boolean(layer.forbidGameInject)) return true;

  const payload = layer.payload && typeof layer.payload === 'object' ? layer.payload : {};
  const exeBase = normalizeExeBasename(layer.executeName || payload.executeName);
  if (exeBase && DESKTOP_WGC_EXE_SET.has(exeBase)) {
    return true;
  }

  const cls = String(layer.className || payload.className || '').trim();
  if (cls && (DESKTOP_WGC_CLASS_SET.has(cls) || /^Chrome_WidgetWin_\d+$/i.test(cls))) {
    return true;
  }

  if (cls && UWP_HOST_CLASS_SET.has(cls) && (!exeBase || exeBase === 'applicationframehost.exe')) {
    return true;
  }

  return false;
}

// Provenance: MediaSDK_Server.exe 1.41.2 0x140253e50 / 0x140253f70 (SourceMgr::ApplyGameWindowClientClip)
// Computes pixel insets from DWMWA_EXTENDED_FRAME_BOUNDS (or GetWindowRect) to the client area.
function computeWindowClientCrop(frameRect, clientScreenRect, isRtl = false) {
  const invalid = {
    valid: false,
    frameWidth: 0,
    frameHeight: 0,
    clientWidth: 0,
    clientHeight: 0,
    insetLeft: 0,
    insetTop: 0,
    insetRight: 0,
    insetBottom: 0,
  };
  if (!frameRect || !clientScreenRect) return invalid;

  const fL = Number(frameRect.left);
  const fT = Number(frameRect.top);
  const fR = Number(frameRect.right);
  const fB = Number(frameRect.bottom);
  const cL = Number(clientScreenRect.left);
  const cT = Number(clientScreenRect.top);
  const cR = Number(clientScreenRect.right);
  const cB = Number(clientScreenRect.bottom);
  if (![fL, fT, fR, fB, cL, cT, cR, cB].every(Number.isFinite)) {
    return invalid;
  }

  const frameWidth = Math.round(fR - fL);
  const frameHeight = Math.round(fB - fT);
  if (frameWidth <= 0 || frameHeight <= 0) return invalid;

  const rawLeft = Math.max(0, Math.round(cL - fL));
  const rawTop = Math.max(0, Math.round(cT - fT));
  const rawRight = Math.max(0, Math.round(fR - cR));
  const rawBottom = Math.max(0, Math.round(fB - cB));

  const insetLeft = isRtl ? rawRight : rawLeft;
  const insetRight = isRtl ? rawLeft : rawRight;
  const insetTop = rawTop;
  const insetBottom = rawBottom;

  if (insetLeft + insetRight >= frameWidth || insetTop + insetBottom >= frameHeight) {
    return invalid;
  }

  return {
    valid: true,
    frameWidth,
    frameHeight,
    clientWidth: frameWidth - insetLeft - insetRight,
    clientHeight: frameHeight - insetTop - insetBottom,
    insetLeft,
    insetTop,
    insetRight,
    insetBottom,
  };
}

function selectWindowClientCropForCapturedSize(dwmCrop, winCrop, capturedW = 0, capturedH = 0) {
  const validDwm = dwmCrop && dwmCrop.valid ? dwmCrop : null;
  const validWin = winCrop && winCrop.valid ? winCrop : null;
  const base = validDwm || validWin;
  if (!base) return null;

  const capW = Math.round(Number(capturedW) || 0);
  const capH = Math.round(Number(capturedH) || 0);
  if (capW <= 0 || capH <= 0) {
    return base;
  }

  // If the capture backend already delivered a client-only texture (no titlebar/borders),
  // avoid double-cropping real content.
  const hasVisibleFrame =
    base.insetLeft > 4 || base.insetTop > 4 || base.insetRight > 4 || base.insetBottom > 4;
  if (
    hasVisibleFrame &&
    Math.abs(capW - base.clientWidth) <= 2 &&
    Math.abs(capH - base.clientHeight) <= 2
  ) {
    return {
      valid: true,
      frameWidth: capW,
      frameHeight: capH,
      clientWidth: capW,
      clientHeight: capH,
      insetLeft: 0,
      insetTop: 0,
      insetRight: 0,
      insetBottom: 0,
    };
  }

  if (validDwm && validWin) {
    const dwmDist = Math.abs(validDwm.frameWidth - capW) + Math.abs(validDwm.frameHeight - capH);
    const winDist = Math.abs(validWin.frameWidth - capW) + Math.abs(validWin.frameHeight - capH);
    return winDist < dwmDist ? validWin : validDwm;
  }
  return base;
}

function normalizeClientCropFromVisualAttr(visualUniAttr, fallbackSize = null) {
  const invalid = {
    valid: false,
    frameWidth: 0,
    frameHeight: 0,
    clientWidth: 0,
    clientHeight: 0,
    insetLeft: 0,
    insetTop: 0,
    insetRight: 0,
    insetBottom: 0,
  };
  const attr = visualUniAttr && typeof visualUniAttr === 'object' ? visualUniAttr : null;
  const sizeObj =
    (attr && attr.size && Number(attr.size.x) > 0 && Number(attr.size.y) > 0 && attr.size) ||
    (attr &&
      attr.transform &&
      attr.transform.size &&
      Number(attr.transform.size.x) > 0 &&
      Number(attr.transform.size.y) > 0 &&
      attr.transform.size) ||
    fallbackSize;
  const frameWidth = Math.round(Number(sizeObj && sizeObj.x) || 0);
  const frameHeight = Math.round(Number(sizeObj && sizeObj.y) || 0);
  if (frameWidth <= 0 || frameHeight <= 0) return invalid;

  const prep = (attr && attr.prepareClip) || {};
  const clip = (attr && attr.transform && attr.transform.clip) || {};

  const insetLeft = Math.max(
    0,
    Math.round((Number(prep.x) || 0) * frameWidth + (Number(clip.x) || 0))
  );
  const insetTop = Math.max(
    0,
    Math.round((Number(prep.y) || 0) * frameHeight + (Number(clip.y) || 0))
  );
  const insetRight = Math.max(
    0,
    Math.round((Number(prep.z) || 0) * frameWidth + (Number(clip.z) || 0))
  );
  const insetBottom = Math.max(
    0,
    Math.round((Number(prep.w) || 0) * frameHeight + (Number(clip.w) || 0))
  );

  if (insetLeft + insetRight >= frameWidth || insetTop + insetBottom >= frameHeight) {
    return invalid;
  }

  return {
    valid: true,
    frameWidth,
    frameHeight,
    clientWidth: frameWidth - insetLeft - insetRight,
    clientHeight: frameHeight - insetTop - insetBottom,
    insetLeft,
    insetTop,
    insetRight,
    insetBottom,
  };
}

// Provenance: MediaSDK_Server.exe 1.41.2 VISUAL_CAPTURE_TYPE enum (mediasdk_proto.json)
const WINDOW_CAPTURE_TYPES = new Set([2, 3]); // CAPTURE_TYPE_WGC, CAPTURE_TYPE_BITBLT
const GAME_INJECT_CAPTURE_TYPES = new Set([4, 5]); // CAPTURE_TYPE_GAME_INJECT_TEXTURE, CAPTURE_TYPE_GAME_INJECT_MEMORY

function isValidDimensionPair(sizeObj) {
  return Boolean(
    sizeObj &&
      Number.isFinite(Number(sizeObj.x)) &&
      Number.isFinite(Number(sizeObj.y)) &&
      Number(sizeObj.x) >= 16 &&
      Number(sizeObj.y) >= 16
  );
}

function buildClientCropFrameKey(hwnd, capturedSize, windowSize) {
  const hwndStr = String(hwnd || '');
  const capW = isValidDimensionPair(capturedSize) ? Math.round(Number(capturedSize.x)) : 0;
  const capH = isValidDimensionPair(capturedSize) ? Math.round(Number(capturedSize.y)) : 0;
  const winW = isValidDimensionPair(windowSize) ? Math.round(Number(windowSize.x)) : 0;
  const winH = isValidDimensionPair(windowSize) ? Math.round(Number(windowSize.y)) : 0;
  return `${hwndStr}:${capW}x${capH}:${winW}x${winH}`;
}

// Resolves clean raw window client insets and source dimensions without ever feeding our own
// post-SetVisualUniAttr composed transform.clip (insets + user Fill/custom crop) back into clientCrop.
function resolveVisualClientCropState({
  backend = '',
  customUniAttrApplied = false,
  isVisualReady = false,
  visualAttr = null,
  eventReadySize = null,
  eventTransformSize = null,
  windowSize = null,
  previousClientCrop = null,
  previousFrameKey = '',
  hwnd = '',
  win32Crop = null,
  win32Queried = false,
  captureType = null,
  fallbackSourceWidth = 0,
  fallbackSourceHeight = 0,
} = {}) {
  const isClientWindowBackend = backend === 'ls_game_client_wgc' || backend === 'ls_window';
  const isGameHook = backend === 'ls_game';
  if (!isClientWindowBackend && !isGameHook) {
    return {
      clientCrop: previousClientCrop || null,
      frameKey: previousFrameKey || '',
      sourceWidth: Math.round(Number(fallbackSourceWidth) || 0),
      sourceHeight: Math.round(Number(fallbackSourceHeight) || 0),
      needsWin32Query: false,
      capturedWidth: 0,
      capturedHeight: 0,
    };
  }

  // GetVisualUniAttr and OnVisualTransformChangedEvent echo our own SetVisualUniAttr size before
  // any real frame arrives, so only trust them once the visual is actually ready.
  // Once ready, prefer the live GetVisualUniAttr / OnVisualTransformChangedEvent dimensions over
  // the initial OnVisualReadyEvent size so dynamic game/window resizes (e.g. 854x480 -> 1920x1009)
  // immediately supersede stale startup dimensions.
  const realCapturedSize =
    (isVisualReady && visualAttr && isValidDimensionPair(visualAttr.size) && visualAttr.size) ||
    (isVisualReady && isValidDimensionPair(eventTransformSize) && eventTransformSize) ||
    (isValidDimensionPair(eventReadySize) && eventReadySize) ||
    null;

  const capW = realCapturedSize ? Math.round(Number(realCapturedSize.x)) : 0;
  const capH = realCapturedSize ? Math.round(Number(realCapturedSize.y)) : 0;
  const frameKey = buildClientCropFrameKey(hwnd, realCapturedSize, windowSize);
  const validPrevCrop = previousClientCrop && previousClientCrop.valid ? previousClientCrop : null;
  const validWin32Crop = win32Crop && win32Crop.valid ? win32Crop : null;

  // Once SetVisualUniAttr has been applied, visualAttr.transform.clip holds OUR composed clip
  // (window insets + user Fill/custom crop) and must never be re-parsed as raw window insets.
  let attrCrop = null;
  let attrHasInsets = false;
  if (!customUniAttrApplied) {
    const fallbackSize = realCapturedSize || windowSize || null;
    const parsed = normalizeClientCropFromVisualAttr(visualAttr, fallbackSize);
    if (parsed.valid) {
      attrCrop = parsed;
      attrHasInsets =
        parsed.insetLeft > 0 ||
        parsed.insetTop > 0 ||
        parsed.insetRight > 0 ||
        parsed.insetBottom > 0;
    }
  }

  const capTypeNum =
    captureType === null || captureType === undefined ? null : Number(captureType);
  const gameHookFellBackToWindow = isGameHook && WINDOW_CAPTURE_TYPES.has(capTypeNum);
  const gameHookConfirmedInject = isGameHook && GAME_INJECT_CAPTURE_TYPES.has(capTypeNum);

  if (isClientWindowBackend || gameHookFellBackToWindow) {
    let chosenCrop = null;
    if (!customUniAttrApplied && attrHasInsets) {
      chosenCrop = attrCrop;
    } else if (validWin32Crop) {
      chosenCrop = validWin32Crop;
    } else if (validPrevCrop && previousFrameKey && previousFrameKey === frameKey) {
      chosenCrop = validPrevCrop;
    } else if (hwnd && !win32Queried) {
      return {
        clientCrop: validPrevCrop,
        frameKey,
        sourceWidth: validPrevCrop
          ? validPrevCrop.clientWidth
          : Math.round(Number(fallbackSourceWidth) || 0),
        sourceHeight: validPrevCrop
          ? validPrevCrop.clientHeight
          : Math.round(Number(fallbackSourceHeight) || 0),
        needsWin32Query: true,
        capturedWidth: capW,
        capturedHeight: capH,
      };
    } else if (validPrevCrop) {
      chosenCrop = validPrevCrop;
    } else if (!customUniAttrApplied && attrCrop) {
      chosenCrop = attrCrop;
    }

    if (chosenCrop && chosenCrop.valid) {
      return {
        clientCrop: chosenCrop,
        frameKey,
        sourceWidth: chosenCrop.clientWidth,
        sourceHeight: chosenCrop.clientHeight,
        needsWin32Query: false,
        capturedWidth: capW,
        capturedHeight: capH,
      };
    }

    const fallbackW =
      capW ||
      (isValidDimensionPair(windowSize) ? Math.round(Number(windowSize.x)) : 0) ||
      Math.round(Number(fallbackSourceWidth) || 0);
    const fallbackH =
      capH ||
      (isValidDimensionPair(windowSize) ? Math.round(Number(windowSize.y)) : 0) ||
      Math.round(Number(fallbackSourceHeight) || 0);
    return {
      clientCrop: null,
      frameKey,
      sourceWidth: fallbackW,
      sourceHeight: fallbackH,
      needsWin32Query: false,
      capturedWidth: capW,
      capturedHeight: capH,
    };
  }

  // ls_game hook path
  if (!customUniAttrApplied && attrHasInsets && !gameHookConfirmedInject) {
    return {
      clientCrop: attrCrop,
      frameKey,
      sourceWidth: attrCrop.clientWidth,
      sourceHeight: attrCrop.clientHeight,
      needsWin32Query: false,
      capturedWidth: capW,
      capturedHeight: capH,
    };
  }

  if (validPrevCrop && !gameHookConfirmedInject) {
    if (previousFrameKey && previousFrameKey === frameKey) {
      return {
        clientCrop: validPrevCrop,
        frameKey,
        sourceWidth: validPrevCrop.clientWidth,
        sourceHeight: validPrevCrop.clientHeight,
        needsWin32Query: false,
        capturedWidth: capW,
        capturedHeight: capH,
      };
    }
    if (validWin32Crop) {
      return {
        clientCrop: validWin32Crop,
        frameKey,
        sourceWidth: validWin32Crop.clientWidth,
        sourceHeight: validWin32Crop.clientHeight,
        needsWin32Query: false,
        capturedWidth: capW,
        capturedHeight: capH,
      };
    }
    if (hwnd && !win32Queried) {
      return {
        clientCrop: validPrevCrop,
        frameKey,
        sourceWidth: validPrevCrop.clientWidth,
        sourceHeight: validPrevCrop.clientHeight,
        needsWin32Query: true,
        capturedWidth: capW,
        capturedHeight: capH,
      };
    }
    return {
      clientCrop: validPrevCrop,
      frameKey,
      sourceWidth: validPrevCrop.clientWidth,
      sourceHeight: validPrevCrop.clientHeight,
      needsWin32Query: false,
      capturedWidth: capW,
      capturedHeight: capH,
    };
  }

  // Hooked swapchain backbuffer is already client-area only (never treat our Fill/user crop as insets)
  const hookW =
    capW ||
    (isValidDimensionPair(windowSize) ? Math.round(Number(windowSize.x)) : 0) ||
    Math.round(Number(fallbackSourceWidth) || 0);
  const hookH =
    capH ||
    (isValidDimensionPair(windowSize) ? Math.round(Number(windowSize.y)) : 0) ||
    Math.round(Number(fallbackSourceHeight) || 0);
  return {
    clientCrop: null,
    frameKey,
    sourceWidth: hookW,
    sourceHeight: hookH,
    needsWin32Query: false,
    capturedWidth: capW,
    capturedHeight: capH,
  };
}

// Provenance: MediaSDK_Server.exe 1.41.2 SourceMgr::CreateGameSource (forbidGameInject=true) +
// SourceMgr::ApplyGameWindowClientClip. Passing forbidGameInject=true creates a WGC window source
// (implVersion=2) wrapped as a game source so MediaSDK_Server natively clips window borders/titlebar.
function buildClientAreaWindowCreateParams(rawWindowParam, options = {}) {
  const forceWinrt = options.forceWinrt !== false;
  const sanitized = sanitizeWindowParam(rawWindowParam);
  sanitized.showCursor = options.showCursor !== false;
  sanitized.compatiable = !forceWinrt;
  const fps = Math.max(1, Number(options.fps) || 60);

  return {
    forceWinrt,
    windowParam: sanitized,
    gameClientWindowParam: {
      gameParam: sanitized,
      limitFps: fps,
      implVersion: 2,
      enableCpu: false,
      enableLimit: true,
      errorReportTime: 5,
      forbidGameInject: true,
    },
    windowFallbackParam: {
      windowParam: sanitized,
      forceWinrt,
      implVersion: forceWinrt ? 2 : 1,
    },
  };
}

function resolveMonitorParamForLayer(payload, monitors) {
  const did = String(payload?.did || '').trim().toLowerCase();
  const selected = did
    ? monitors.find(m => String(m?.did || '').trim().toLowerCase() === did)
    : monitors.find(m => m && payload?.index != null && Number(m.index) === Number(payload.index));
  if (!selected) throw new Error('Selected display unavailable. Refresh devices and select the display again.');
  return selected;
}

function resolveLayerWithLiveSourceSize(layer, entry = null) {
  const safeLayer = layer && typeof layer === 'object' ? { ...layer } : {};
  if (!entry || typeof entry !== 'object') {
    return safeLayer;
  }
  const backend = String(entry.backend || '');
  const isLiveCaptureBackend =
    backend === 'ls_game' ||
    backend === 'ls_game_client_wgc' ||
    backend === 'ls_window' ||
    backend === 'ls_monitor' ||
    backend === 'ls_camera';
  if (!isLiveCaptureBackend) {
    return safeLayer;
  }
  const liveW = Number(entry.sourceWidth) || 0;
  const liveH = Number(entry.sourceHeight) || 0;
  if (Number.isFinite(liveW) && liveW >= 16 && Number.isFinite(liveH) && liveH >= 16) {
    safeLayer.sourceWidth = liveW;
    safeLayer.sourceHeight = liveH;
  }
  return safeLayer;
}

function shouldResyncDynamicVisual({
  liveWidth = 0,
  liveHeight = 0,
  appliedRawWidth = 0,
  appliedRawHeight = 0,
  captureType = null,
  appliedCaptureType = null,
} = {}) {
  const capChanged =
    captureType !== null &&
    captureType !== undefined &&
    Number.isFinite(Number(captureType)) &&
    (appliedCaptureType === null ||
      appliedCaptureType === undefined ||
      Number(captureType) !== Number(appliedCaptureType));
  if (capChanged) {
    return true;
  }
  const lw = Number(liveWidth) || 0;
  const lh = Number(liveHeight) || 0;
  if (!Number.isFinite(lw) || !Number.isFinite(lh) || lw < 16 || lh < 16) {
    return false;
  }
  const aw = Number(appliedRawWidth) || 0;
  const ah = Number(appliedRawHeight) || 0;
  if (!Number.isFinite(aw) || !Number.isFinite(ah) || aw < 16 || ah < 16) {
    return true;
  }
  return Math.abs(lw - aw) >= 2 || Math.abs(lh - ah) >= 2;
}

function composeLayerTransformWithClientCrop(
  layer,
  canvasW,
  canvasH,
  fps,
  visualType,
  clientCrop = null
) {
  const safeLayer = layer && typeof layer === 'object' ? layer : {};
  const hasClientCrop = Boolean(
    clientCrop &&
      clientCrop.valid &&
      Number(clientCrop.frameWidth) > 0 &&
      Number(clientCrop.frameHeight) > 0 &&
      Number(clientCrop.clientWidth) > 0 &&
      Number(clientCrop.clientHeight) > 0
  );

  const rawW = hasClientCrop
    ? Number(clientCrop.frameWidth)
    : Math.max(1, Number(safeLayer.sourceWidth) || canvasW);
  const rawH = hasClientCrop
    ? Number(clientCrop.frameHeight)
    : Math.max(1, Number(safeLayer.sourceHeight) || canvasH);

  const insetL = hasClientCrop ? Math.max(0, Number(clientCrop.insetLeft) || 0) : 0;
  const insetT = hasClientCrop ? Math.max(0, Number(clientCrop.insetTop) || 0) : 0;
  const insetR = hasClientCrop ? Math.max(0, Number(clientCrop.insetRight) || 0) : 0;
  const insetB = hasClientCrop ? Math.max(0, Number(clientCrop.insetBottom) || 0) : 0;

  const clientW = Math.max(1, rawW - insetL - insetR);
  const clientH = Math.max(1, rawH - insetT - insetB);

  const userCropL = Math.max(0, Number(safeLayer.cropLeft) || 0);
  const userCropT = Math.max(0, Number(safeLayer.cropTop) || 0);
  const userCropR = Math.max(0, Number(safeLayer.cropRight) || 0);
  const userCropB = Math.max(0, Number(safeLayer.cropBottom) || 0);

  const maxUserH = Math.max(0, clientW - 1);
  const maxUserV = Math.max(0, clientH - 1);
  const clampedL = Math.min(userCropL, maxUserH);
  const clampedR = Math.min(userCropR, Math.max(0, maxUserH - clampedL));
  const clampedT = Math.min(userCropT, maxUserV);
  const clampedB = Math.min(userCropB, Math.max(0, maxUserV - clampedT));

  const totalClipL = insetL + clampedL;
  const totalClipT = insetT + clampedT;
  const totalClipR = insetR + clampedR;
  const totalClipB = insetB + clampedB;

  const clippedW = Math.max(1, rawW - totalClipL - totalClipR);
  const clippedH = Math.max(1, rawH - totalClipT - totalClipB);

  const dispW = Math.max(4, Number(safeLayer.width) || canvasW);
  const dispH = Math.max(4, Number(safeLayer.height) || canvasH);
  const scaleX = dispW / clippedW;
  const scaleY = dispH / clippedH;
  const x = Number.isFinite(Number(safeLayer.x)) ? Number(safeLayer.x) : 0;
  const y = Number.isFinite(Number(safeLayer.y)) ? Number(safeLayer.y) : 0;

  return {
    type: Number(visualType) || 3,
    layout: 0, // LAYOUT_NONE
    canvasSize: { x: canvasW, y: canvasH },
    size: { x: rawW, y: rawH },
    // Explicitly zero proto3_optional prepareClip because totalClip already incorporates any
    // MediaSDK ApplyGameWindowClientClip insets; omitting prepareClip leaves MediaSDK's own
    // normalized top clip active and double-crops the top edge of Game/Window captures.
    prepareClip: { x: 0, y: 0, z: 0, w: 0 },
    fps,
    visible: safeLayer.visible !== false,
    locked: Boolean(safeLayer.locked),
    unlimitedMove: true,
    transform: {
      size: { x: rawW, y: rawH },
      scale: { x: scaleX, y: scaleY },
      translate: { x, y },
      clip: { x: totalClipL, y: totalClipT, z: totalClipR, w: totalClipB },
      flipH: Boolean(safeLayer.flipH),
      flipV: Boolean(safeLayer.flipV),
      angle: Number(safeLayer.angle) || 0,
    },
  };
}

// Provenance: TikTok LIVE Studio 1.41.2 static/js/async/30186.09d686bd.js module 763030 (nv):
// GET /webcast/room/hashtag/list/ -> data.game_tag_list (each item has id, show_name, full_name, short_name).

function sanitizeWindowParam(rawParam) {
  const src = rawParam && typeof rawParam === 'object' ? rawParam : {};
  const hwndStr = normalizeHwndKey(src.hwnd);
  const pidStr = normalizeHwndKey(src.pid);
  const out = {
    hwnd: hwndStr ? hwndStr : 0,
    pid: pidStr ? pidStr : 0,
    className: String(src.className || ''),
    executeName: String(src.executeName || ''),
    titleName: String(src.titleName || ''),
    iconBase64: '',
    windowSize: {
      x: Math.max(0, Number(src.windowSize && src.windowSize.x) || 0),
      y: Math.max(0, Number(src.windowSize && src.windowSize.y) || 0),
    },
  };
  if (typeof src.compatiable === 'boolean') out.compatiable = src.compatiable;
  if (typeof src.showCursor === 'boolean') out.showCursor = src.showCursor;
  if (typeof src.minimized === 'boolean') out.minimized = src.minimized;
  return out;
}

function resolveLiveWindowParam(savedPayload, enumeratedWindows) {
  const base = sanitizeWindowParam(savedPayload);
  const list = Array.isArray(enumeratedWindows) ? enumeratedWindows.filter(Boolean) : [];
  if (list.length === 0) {
    return { windowParam: base, matchedLive: false, reResolved: false };
  }

  const savedHwnd = normalizeHwndKey(base.hwnd);
  if (savedHwnd) {
    const exactHwnd = list.find((w) => normalizeHwndKey(w.hwnd) === savedHwnd);
    if (exactHwnd) {
      const merged = sanitizeWindowParam({
        ...base,
        ...exactHwnd,
        showCursor: base.showCursor !== undefined ? base.showCursor : exactHwnd.showCursor,
      });
      return { windowParam: merged, matchedLive: true, reResolved: false };
    }
  }

  const savedExe = normalizeExeBasename(base.executeName);
  const savedTitle = String(base.titleName || '').trim().toLowerCase();
  const savedClass = String(base.className || '').trim().toLowerCase();

  let candidates = savedExe
    ? list.filter((w) => normalizeExeBasename(w.executeName) === savedExe)
    : [];

  if (candidates.length === 0 && savedTitle.length >= 3 && savedClass) {
    candidates = list.filter(
      (w) =>
        String(w.className || '').trim().toLowerCase() === savedClass &&
        String(w.titleName || '').trim().toLowerCase() === savedTitle
    );
  }

  if (candidates.length === 0) {
    return { windowParam: base, matchedLive: false, reResolved: false };
  }

  let winner = null;
  if (savedTitle) {
    winner =
      candidates.find(
        (w) =>
          String(w.titleName || '').trim().toLowerCase() === savedTitle &&
          (!savedClass || String(w.className || '').trim().toLowerCase() === savedClass)
      ) ||
      candidates.find((w) => String(w.titleName || '').trim().toLowerCase() === savedTitle) ||
      candidates.find((w) => {
        const t = String(w.titleName || '').trim().toLowerCase();
        return t.length >= 3 && (t.includes(savedTitle) || savedTitle.includes(t));
      });
  }
  if (!winner && savedClass) {
    winner = candidates.find(
      (w) => String(w.className || '').trim().toLowerCase() === savedClass
    );
  }
  if (!winner) {
    winner = candidates[0];
  }

  const resolved = sanitizeWindowParam({
    ...base,
    ...winner,
    showCursor: base.showCursor !== undefined ? base.showCursor : winner.showCursor,
  });
  return {
    windowParam: resolved,
    matchedLive: true,
    reResolved: normalizeHwndKey(resolved.hwnd) !== savedHwnd,
  };
}

function analyzeBitmapPixels(bgraBuffer, width, height) {
  const w = Math.floor(Number(width) || 0);
  const h = Math.floor(Number(height) || 0);
  const totalPixels = w * h;
  if (
    w <= 0 ||
    h <= 0 ||
    !bgraBuffer ||
    !(Buffer.isBuffer(bgraBuffer) || bgraBuffer instanceof Uint8Array) ||
    bgraBuffer.length < totalPixels * 4
  ) {
    return {
      ok: false,
      width: Math.max(0, w),
      height: Math.max(0, h),
      nonBlackRatio: 0,
      meanLuma: 0,
    };
  }

  let nonBlackCount = 0;
  let lumaSum = 0;
  const byteLen = totalPixels * 4;

  for (let i = 0; i < byteLen; i += 4) {
    const b = bgraBuffer[i];
    const g = bgraBuffer[i + 1];
    const r = bgraBuffer[i + 2];
    const a = bgraBuffer[i + 3];
    if (a === 0) continue;

    const alphaScale = a === 255 ? 1 : a / 255;
    const luma = (0.2126 * r + 0.7152 * g + 0.0722 * b) * alphaScale;
    lumaSum += luma;
    if (luma > 6.0 || r > 12 || g > 12 || b > 12) {
      nonBlackCount += 1;
    }
  }

  const nonBlackRatio = Number((nonBlackCount / totalPixels).toFixed(6));
  const meanLuma = Number((lumaSum / totalPixels).toFixed(3));
  const ok = Boolean(w >= 640 && nonBlackRatio > 0.05 && meanLuma > 3.0);

  return {
    ok,
    width: w,
    height: h,
    nonBlackRatio,
    meanLuma,
  };
}

// Verified against TikTok LIVE Studio 1.41.2 (mediasdk_proto.json & 31530.7cbf40ea.js module 872069)
const VISUAL_FILTER_TYPE = Object.freeze({
  VISUAL_FILTER_NONE: 0,
  VISUAL_FILTER_CORNER: 1,
  VISUAL_FILTER_EDGE: 2,
  VISUAL_FILTER_OVERLAY: 3,
  VISUAL_FILTER_COLOR_ADJUST: 4,
  VISUAL_FILTER_CHROMA_KEY: 5,
  VISUAL_FILTER_HINT: 6,
  VISUAL_FILTER_COLOR_LUT: 7,
  VISUAL_FILTER_SHARPNESS: 8,
  VISUAL_FILTER_SCALE: 9,
  VISUAL_FILTER_SHAPE: 10,
  VISUAL_FILTER_SOURCE_SHAPE: 11,
});

function buildVisualFilterPayload(spec) {
  if (!spec || typeof spec !== 'object') return null;
  const kind = String(spec.kind || '').trim().toLowerCase();
  const enable = spec.enabled !== false;

  if (kind === 'chroma_key') {
    const color = Math.max(0, Math.min(0xffffff, Math.round(Number(spec.color ?? 0x00ff00) || 0x00ff00)));
    return {
      filterType: VISUAL_FILTER_TYPE.VISUAL_FILTER_CHROMA_KEY,
      visualFilter: {
        enable,
        chromaKeyFilter: {
          color,
          similarity: clampFinite(spec.similarity, 0, 100, 35),
          smoothness: clampFinite(spec.smoothness, 0, 100, 8),
          spill: clampFinite(spec.spill, 0, 100, 10),
          opacity: clampFinite(spec.opacity, 0, 100, 100),
          gamma: clampFinite(spec.gamma, -100, 100, 0),
          contrast: clampFinite(spec.contrast, -100, 100, 0),
          brightness: clampFinite(spec.brightness, -100, 100, 0),
        },
      },
    };
  }

  if (kind === 'color_correction') {
    return {
      filterType: VISUAL_FILTER_TYPE.VISUAL_FILTER_COLOR_ADJUST,
      visualFilter: {
        enable,
        colorAdjustFilter: {
          gamma: clampFinite(spec.gamma, -100, 100, 0),
          brightness: clampFinite(spec.brightness, -100, 100, 0),
          contrast: clampFinite(spec.contrast, -100, 100, 0),
          saturation: clampFinite(spec.saturation, -100, 100, 0),
          hueShift: clampFinite(spec.hueShift, -180, 180, 0),
          opacity: clampFinite(spec.opacity, 0, 100, 100),
          addColor: 0,
          mulColor: 0xffffff,
        },
      },
    };
  }

  if (kind === 'sharpen') {
    return {
      filterType: VISUAL_FILTER_TYPE.VISUAL_FILTER_SHARPNESS,
      visualFilter: {
        enable,
        sharpnessFilter: {
          sharpness: clampFinite(spec.sharpness, 0, 1, 0.08),
        },
      },
    };
  }

  if (kind === 'rounded_corners') {
    const r = clampFinite(spec.radius, 0, 500, 24);
    return {
      filterType: VISUAL_FILTER_TYPE.VISUAL_FILTER_CORNER,
      visualFilter: {
        enable,
        cornerFilter: {
          cornerInfo: { left: r, top: r, right: r, bottom: r },
          fixedRadius: true,
          referenceBorderWidth: false,
        },
      },
    };
  }

  if (kind === 'border') {
    const rgb = Math.max(0, Math.min(0xffffff, Math.round(Number(spec.color ?? 0xffffff) || 0xffffff)));
    const r = ((rgb >> 16) & 0xff) / 255;
    const g = ((rgb >> 8) & 0xff) / 255;
    const b = (rgb & 0xff) / 255;
    const a = clampFinite(spec.opacity, 0, 100, 100) / 100;
    return {
      filterType: VISUAL_FILTER_TYPE.VISUAL_FILTER_EDGE,
      visualFilter: {
        enable,
        edgeFilter: {
          edgeColor: { left: r, top: g, right: b, bottom: a },
          edgeWidth: clampFinite(spec.width, 0, 64, 4),
        },
      },
    };
  }

  if (kind === 'apply_lut') {
    const filePath = String(spec.filePath || '').trim();
    if (!filePath) return null;
    return {
      filterType: VISUAL_FILTER_TYPE.VISUAL_FILTER_COLOR_LUT,
      visualFilter: {
        enable,
        colorLutFilter: {
          filePath,
          amount: clampFinite(spec.amount, 0, 1, 1),
          passThroughAlpha: Boolean(spec.passThroughAlpha),
        },
      },
    };
  }

  return null;
}


// MediaSDK 1.41.2 ls_camera.CreateParam requires DShow + VideoCaptureFormat.
// Keep the driver's pixel format and fractional rates; arbitrary dimensions are not capture modes.
function buildCameraCreateParam(layer, formats) {
  const width = Number(layer.sourceWidth) || 1280;
  const height = Number(layer.sourceHeight) || 720;
  const fps = Number(layer.cameraFps) || 30;
  let best = null;
  let bestCost = Infinity;
  for (const mode of formats || []) {
    const w = mode.size?.x;
    const h = mode.size?.y;
    const maxRate = mode.maxRate || mode.rate || mode.minRate;
    const minRate = mode.minRate || (mode.maxRate ? 0 : maxRate);
    if (!(w > 0 && h > 0 && maxRate > 0 && minRate <= maxRate)) continue;
    const rate = Math.min(maxRate, Math.max(minRate, fps));
    // Favor smooth capture over a nominal HD mode limited to a few frames per second.
    const cost = Math.abs(w / width - 1) + Math.abs(h / height - 1)
      + 2 * Math.abs(w * height / (h * width) - 1)
      + 2 * Math.max(0, 1 - rate / Math.min(fps, 30)) + Math.abs(rate / fps - 1) * 0.25;
    if (cost < bestCost) {
      bestCost = cost;
      best = { ...mode, rate };
    }
  }
  if (!best) throw new Error('No usable video format reported by the camera');
  return { videoDevice: layer.payload, videoCapFormat: best, limitFps: Math.min(fps, best.rate), enableCaptureAudio: false };
}

function buildFavCreateParam(layer = {}) {
  const filePath = String(layer.imagePath || layer.mediaPath || (layer.payload && layer.payload.path) || '').trim();
  const loop = layer.mediaLoop !== false;
  const hardDecode = layer.mediaHardDecode !== false;
  const restart = Boolean(layer.mediaRestartOnActive);
  const volume = clampFinite(layer.mediaVolume !== undefined ? layer.mediaVolume : 1, 0, 2, 1);
  const mute = Boolean(layer.mediaMuted);
  return {
    materialParam: {
      path: filePath,
      loop,
    },
    enableHardDecode: hardDecode,
    restartWhenBecomeActive: restart,
    audioTrack: 1, // AUDIO_TRACK_0
    audioSetting: {
      volume,
      mute,
      syncOffset: 0,
      monitorType: 1, // AUDIO_MONITOR_STREAM
    },
  };
}

// Verified against 71972.3e6d1e71.js (STREAM_RECORD_FFMPEG = 2, START_RECORD = 1)

function buildCanvasTransitionFilterPayload({
  kind = 'cut',
  durationMs = 300,
  direction = 0,
  color = 0,
  filePath = '',
  middleProgress = 0.5,
  invert = false,
  softness = 0.1,
  moveType = 1,
  easing = 3,
} = {}) {
  const norm = String(kind || 'cut').trim().toLowerCase();
  const dur = Math.max(50, Math.min(10000, Math.round(Number(durationMs) || 300)));
  const dir = [0, 1, 2, 3].includes(Number(direction)) ? Number(direction) : 0;
  const fnRaw = Number(easing);
  const easingFn = Number.isFinite(fnRaw) && fnRaw >= 0 && fnRaw <= 30 ? Math.round(fnRaw) : 3;
  const midRaw = Number(middleProgress);
  const mid = Number.isFinite(midRaw) ? Math.max(0.05, Math.min(0.95, midRaw)) : 0.5;
  const cleanFile = String(filePath || '').trim();

  if (norm === 'cut' || norm === 'none') {
    return null;
  }
  if (norm === 'fade') {
    return {
      filterType: 1, // CANVAS_FILTER_TRANSITION
      canvasFilter: {
        enable: true,
        transitionFilter: {
          transitionType: 4, // TRANSITION_TYPE_FADE
          durationMs: dur,
          fadeTransition: { function: easingFn },
        },
      },
    };
  }
  if (norm === 'slide') {
    return {
      filterType: 1,
      canvasFilter: {
        enable: true,
        transitionFilter: {
          transitionType: 1, // TRANSITION_TYPE_SLIDE
          durationMs: dur,
          slideTransition: { direction: dir, function: easingFn },
        },
      },
    };
  }
  if (norm === 'swipe') {
    return {
      filterType: 1,
      canvasFilter: {
        enable: true,
        transitionFilter: {
          transitionType: 2, // TRANSITION_TYPE_SWIPE
          durationMs: dur,
          swipeTransition: { direction: dir, swipeType: 0, function: easingFn },
        },
      },
    };
  }
  if (norm === 'fade_to_color' || norm === 'fade2color') {
    return {
      filterType: 1,
      canvasFilter: {
        enable: true,
        transitionFilter: {
          transitionType: 5, // TRANSITION_TYPE_FADE2COLOR
          durationMs: dur,
          fade2colorTransition: {
            color: Math.max(0, Math.min(0xffffff, Math.round(Number(color) || 0))),
            middleProgress: 0.5,
            function: easingFn,
          },
        },
      },
    };
  }
  if (norm === 'stinger' || norm === 'cartoon') {
    if (!cleanFile) return null;
    return {
      filterType: 1,
      canvasFilter: {
        enable: true,
        transitionFilter: {
          transitionType: 3, // TRANSITION_TYPE_CARTOON (video/animated stinger overlay)
          durationMs: dur,
          cartoonTransition: {
            filePath: cleanFile,
            middleProgress: mid,
          },
        },
      },
    };
  }
  if (norm === 'luma_wipe' || norm === 'luminance_wide' || norm === 'luma') {
    if (!cleanFile) return null;
    const softRaw = Number(softness);
    const soft = Number.isFinite(softRaw) ? Math.max(0.0, Math.min(1.0, softRaw)) : 0.1;
    return {
      filterType: 1,
      canvasFilter: {
        enable: true,
        transitionFilter: {
          transitionType: 6, // TRANSITION_TYPE_LUMINANCE_WIDE (Luma Wipe matte)
          durationMs: dur,
          luminanceWideTransition: {
            filePath: cleanFile,
            invert: Boolean(invert),
            softness: soft,
            function: easingFn,
          },
        },
      },
    };
  }
  if (norm === 'move') {
    const mt = [1, 2, 3].includes(Number(moveType)) ? Number(moveType) : 1; // 1=SLIDE, 2=SCALE, 3=FADE
    return {
      filterType: 1,
      canvasFilter: {
        enable: true,
        transitionFilter: {
          transitionType: 7, // TRANSITION_TYPE_MOVE
          durationMs: dur,
          moveTransition: {
            middleProgress: 0.5,
            matchedLayerIds: [],
            moveTransitionInfo: {
              moveType: mt,
              moveInFromDirection: dir,
              moveOutToDirection: dir,
              moveInFunction: easingFn,
              moveOutFunction: easingFn,
              moveToFunction: easingFn,
            },
          },
        },
      },
    };
  }
  return null;
}

function shouldUseMediaSdkSceneTransition({
  fromClientSceneId = '',
  toClientSceneId = '',
  fromLayoutMode = 0,
  toLayoutMode = 0,
  usingLayoutScene = false,
  hasActiveCanvas = false,
  transition = null,
} = {}) {
  if (!usingLayoutScene || !hasActiveCanvas) {
    return false;
  }
  const fromId = String(fromClientSceneId || '').trim();
  const toId = String(toClientSceneId || '').trim();
  if (!fromId || !toId || fromId === toId) {
    return false;
  }
  if (Number(fromLayoutMode) !== Number(toLayoutMode)) {
    return false;
  }
  const kind = String((transition && transition.kind) || '').trim().toLowerCase();
  // Stinger runs as a real top-most full-canvas ls_fav video overlay so alpha transparency,
  // audio, exact cut-point timing, AND live Preview frames all work reliably.
  if (kind === 'stinger' || kind === 'cartoon') {
    return false;
  }
  return buildCanvasTransitionFilterPayload(transition || {}) !== null;
}


function orderVisualIdsTopToBottom(bottomToTopIds) {
  if (!Array.isArray(bottomToTopIds)) return [];
  return [...bottomToTopIds].reverse();
}


module.exports = {
  shouldCaptureGameViaWindowWgc,
  computeWindowClientCrop,
  selectWindowClientCropForCapturedSize,
  normalizeClientCropFromVisualAttr,
  resolveVisualClientCropState,
  buildClientAreaWindowCreateParams,
  resolveMonitorParamForLayer,
  resolveLayerWithLiveSourceSize,
  shouldResyncDynamicVisual,
  composeLayerTransformWithClientCrop,
  resolveLiveWindowParam,
  analyzeBitmapPixels,
  VISUAL_FILTER_TYPE,
  buildVisualFilterPayload,
  buildCameraCreateParam,
  buildFavCreateParam,
  buildCanvasTransitionFilterPayload,
  shouldUseMediaSdkSceneTransition,
  orderVisualIdsTopToBottom,
};
