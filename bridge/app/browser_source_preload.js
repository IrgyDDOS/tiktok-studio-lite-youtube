'use strict';

// Preload for offscreen Browser Source windows (contextIsolation: true, nodeIntegration: false).
// 1. Forces document.visibilityState='visible', document.hidden=false, and document.hasFocus()=true
//    in the page's MAIN WORLD before overlay scripts (e.g. SociaBuzz) inspect page visibility.
// 2. Injects transparent html/body background CSS at document-start so initial navigation never
//    flashes an opaque white rectangle before dom-ready completes.

const { webFrame } = require('electron');

const INIT_OVERRIDE_JS = `(() => {
  try {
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
    if (typeof document !== 'undefined') {
      const injectTransparentStyle = () => {
        try {
          if (document.getElementById('__ttl_transparent_bg')) return;
          const style = document.createElement('style');
          style.id = '__ttl_transparent_bg';
          style.textContent =
            'html, body { background: transparent !important; background-color: transparent !important; overflow: hidden !important; }';
          (document.head || document.documentElement)?.appendChild(style);
        } catch {}
      };
      injectTransparentStyle();
      document.addEventListener('DOMContentLoaded', injectTransparentStyle, { once: true });
      if (typeof Event === 'function') {
        try {
          document.dispatchEvent(new Event('visibilitychange'));
        } catch {}
      }
    }
  } catch {}
})();`;

try {
  const res = webFrame.executeJavaScript(INIT_OVERRIDE_JS);
  if (res && typeof res.catch === 'function') {
    res.catch(() => {});
  }
} catch {}
