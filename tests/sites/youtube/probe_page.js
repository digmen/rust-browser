// Общий зонд страницы: одна и та же функция выполняется в Chrome (через CDP) и в нашем движке (jsvm --after).
// Возвращает ТОЛЬКО числа и имена (никакого содержимого страницы). Результат: Promise<объект>.
(function () {
  return new Promise(resolve => {
    const R = {};
    const safe = (k, f) => { try { R[k] = f(); } catch (e) { R[k] = 'ОШИБКА ' + String(e && e.message || e).slice(0, 80); } };
    safe('ytInitialData', () => {
      const d = window.ytInitialData; if (!d) return { has: false };
      const s = JSON.stringify(d); const cnt = k => (s.match(new RegExp('"' + k + '"', 'g')) || []).length;
      return { has: true, len: s.length, keys: Object.keys(d), richItem: cnt('richItemRenderer'), videoRenderer: cnt('videoRenderer'), videoId: cnt('videoId'),
        lockup: cnt('lockupViewModel'), feedNudge: cnt('feedNudgeRenderer'), richSection: cnt('richSectionRenderer'), continuation: cnt('continuationItemRenderer'),
        shelf: cnt('shelfRenderer'), reelShelf: cnt('reelShelfRenderer'), alert: cnt('alertRenderer') };
    });
    safe('ytcfg', () => {
      const c = (window.ytcfg && ytcfg.data_) || {}; const cl = c.INNERTUBE_CONTEXT && c.INNERTUBE_CONTEXT.client || {};
      return { LOGGED_IN: c.LOGGED_IN, GL: c.GL, HL: c.HL, client: c.INNERTUBE_CONTEXT_CLIENT_NAME, version: c.INNERTUBE_CONTEXT_CLIENT_VERSION,
        visitorData: !!cl.visitorData, clientHl: cl.hl, clientGl: cl.gl, expFlags: c.EXPERIMENT_FLAGS ? Object.keys(c.EXPERIMENT_FLAGS).length : null };
    });
    safe('env', () => ({ ua: navigator.userAgent, lang: navigator.language, langs: (navigator.languages || []).join(','), w: innerWidth, h: innerHeight, dpr: devicePixelRatio,
      cookies: document.cookie.split('; ').map(s => s.split('=')[0]).filter(Boolean).join(','), title: document.title, readyState: document.readyState }));
    safe('dom', () => {
      const all = document.getElementsByTagName('*'); const tags = {};
      for (const e of all) { const t = e.tagName.toLowerCase(); tags[t] = (tags[t] || 0) + 1; }
      const q = s => document.querySelectorAll(s).length;
      return { elements: all.length, richItem: q('ytd-rich-item-renderer'), richGrid: q('ytd-rich-grid-renderer'), videoRenderer: q('ytd-video-renderer'), richMedia: q('ytd-rich-grid-media'),
        nudge: q('ytd-feed-nudge-renderer'), thumb: q('ytd-thumbnail'), lockup: q('yt-lockup-view-model'), img: q('img'), imgSrc: q('img[src]'), canvas: q('canvas'), svg: q('svg'),
        shadowRoots: Array.from(all).filter(e => e.shadowRoot).length, tags };
    });
    safe('geom', () => {
      const sels = ['html', 'body', 'ytd-app', 'ytd-masthead', '#masthead-container', 'ytd-page-manager', 'ytd-browse', 'ytd-two-column-browse-results-renderer', 'ytd-rich-grid-renderer',
        'ytd-rich-grid-renderer #contents', 'ytd-feed-nudge-renderer', 'ytd-mini-guide-renderer', 'ytd-search', 'ytd-video-renderer', 'ytd-rich-item-renderer', 'ytd-thumbnail', 'ytd-player', '#player'];
      const g = {};
      for (const s of sels) {
        const el = document.querySelector(s); if (!el) { g[s] = null; continue; }
        const r = el.getBoundingClientRect(); const cs = getComputedStyle(el);
        g[s] = { rect: [r.x, r.y, r.width, r.height].map(Math.round), offsetW: el.offsetWidth, offsetH: el.offsetHeight, clientW: el.clientWidth, clientH: el.clientHeight, scrollH: el.scrollHeight, display: cs.display, visibility: cs.visibility, position: cs.position };
      }
      return g;
    });
    safe('zeroRects', () => {
      // видимые (display != none) элементы с нулевым прямоугольником: «JS получает нули»
      let total = 0, zero = 0; const byTag = {}; const skip = new Set(['script', 'style', 'link', 'meta', 'head', 'title', 'noscript', 'template', 'base', 'defs', 'path', 'g', 'use', 'clippath', 'lineargradient', 'stop']);
      for (const e of document.getElementsByTagName('*')) {
        const t = e.tagName.toLowerCase(); if (skip.has(t)) continue;
        let cs; try { cs = getComputedStyle(e); } catch { continue; } if (cs.display === 'none' || cs.display === 'contents') continue;
        total++; const r = e.getBoundingClientRect();
        if (r.width === 0 && r.height === 0) { zero++; byTag[t] = (byTag[t] || 0) + 1; }
      }
      const top = Object.entries(byTag).sort((a, b) => b[1] - a[1]).slice(0, 8);
      return { visibleElements: total, zeroRect: zero, topZeroTags: top };
    });
    safe('apis', () => ({ IntersectionObserver: typeof IntersectionObserver, ResizeObserver: typeof ResizeObserver, MutationObserver: typeof MutationObserver, customElements: typeof customElements,
      attachShadow: typeof Element.prototype.attachShadow, adoptedStyleSheets: 'adoptedStyleSheets' in document, matchMedia: typeof matchMedia, requestIdleCallback: typeof requestIdleCallback,
      fetch: typeof fetch, ReadableStream: typeof ReadableStream, WebAssembly: typeof WebAssembly, indexedDB: typeof indexedDB, serviceWorker: typeof navigator.serviceWorker, CSS_supports: typeof (window.CSS && CSS.supports),
      supportsNonsense: (window.CSS && CSS.supports) ? CSS.supports('display', 'nonsense-grid') : null, mq1280: matchMedia('(min-width: 1280px)').matches, mq1000: matchMedia('(min-width: 1000px)').matches, mq2000: matchMedia('(min-width: 2000px)').matches }));
    // наблюдатели: приходят ли вызовы и с какими размерами
    const io = [], ro = [];
    try {
      const t = document.querySelector('ytd-app') || document.body;
      new IntersectionObserver(es => es.forEach(e => io.push({ isIntersecting: e.isIntersecting, ratio: e.intersectionRatio, bw: Math.round(e.boundingClientRect.width), bh: Math.round(e.boundingClientRect.height), rw: Math.round(e.rootBounds ? e.rootBounds.width : -1) }))).observe(t);
      new ResizeObserver(es => es.forEach(e => ro.push({ cw: Math.round(e.contentRect.width), ch: Math.round(e.contentRect.height) }))).observe(t);
    } catch (e) { R.observersErr = String(e && e.message || e).slice(0, 80); }
    setTimeout(() => { R.io = io.slice(0, 3); R.ro = ro.slice(0, 3); resolve(R); }, 1500);
  });
})()
