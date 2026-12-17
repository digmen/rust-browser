// Геометрия элемента для JS (этап 8B) поверх моста layoutRect (geometry_bridge.js), синхронно (решение 8A0).
// Всё берётся из раскладки окна: прямоугольник, рамки, отступы и признаки из каскада (строчный, positioned,
// fixed, display:none, visibility) — см. layout::paint::scene::GeoNode. getComputedStyle пока знает только
// инлайн-стили (каскад — этап 8C), поэтому он здесь только запасной путь.
// Без окна (нет __layoutRect) файл ничего не меняет: остаётся прежнее поведение dom.js.
(function () {
  if (typeof __rbGeo !== 'function' || typeof __layoutRect !== 'function') return;
  const INLINE = 1, POSITIONED = 2, FIXED = 8, NONE = 16, HIDDEN = 32, CONTENTS = 64;
  // [x, y, w, h, top, left, right, bottom, рамки t r b l, отступы снизу и справа, признаки] или null
  // (элемента нет в документе, раскладки нет)
  function box(el) {
    if (!el || el.nodeType !== 1) return null;
    const g = __rbGeo(el);
    if (g[0] < 0) return null;
    return __layoutRect(g[0], g[1], g[2]);
  }
  function css(el, name) {
    const v = getComputedStyle(el).getPropertyValue(name);
    return v === undefined || v === null ? '' : String(v);
  }
  function positioned(el) {
    const r = box(el);
    return r ? (r[14] & POSITIONED) !== 0 : /^(relative|absolute|fixed|sticky)$/.test(css(el, 'position'));
  }
  // offsetParent по CSSOM View: ближайший предок с position, td/th/table, иначе body; у display:none и fixed — null
  function offsetParentOf(el) {
    if (el === document.documentElement || el === document.body) return null;
    const r = box(el);
    if (r ? r[14] & (NONE | CONTENTS | FIXED) : css(el, 'display') === 'none' || css(el, 'position') === 'fixed') return null;
    const own = positioned(el);
    for (let p = el.parentElement; p; p = p.parentElement) {
      if (positioned(p)) return p;
      if (!own && (p.tagName === 'TD' || p.tagName === 'TH' || p.tagName === 'TABLE')) return p;
      if (p === document.body) return p;
    }
    return null;
  }
  const rnd = Math.round;
  function defGet(proto, name, get, set) {
    if (!proto || !Object.prototype.hasOwnProperty.call(proto, name)) return;
    const d = { configurable: true, get };
    if (set) d.set = set;
    Object.defineProperty(proto, name, d);
  }
  const E = Element.prototype;
  const H = typeof HTMLElement === 'function' ? HTMLElement.prototype : null;
  const protos = H ? [E, H] : [E];
  const defAll = (name, get, set) => { for (const p of protos) defGet(p, name, get, set); };

  defAll('offsetParent', function () { return offsetParentOf(this); });
  // смещение от padding-края offsetParent; у непозиционированного body — от начала страницы
  function offset(el, at, edge) {
    const r = box(el); if (!r) return 0;
    const op = offsetParentOf(el);
    let from = 0;
    if (op && !(op === document.body && !positioned(op))) { const o = box(op); if (o) from = o[at] + o[edge]; }
    return rnd(r[at] - from);
  }
  defAll('offsetTop', function () { return offset(this, 4, 8); });
  defAll('offsetLeft', function () { return offset(this, 5, 11); });
  defAll('offsetWidth', function () { const r = box(this); return r ? rnd(r[2]) : 0; });
  defAll('offsetHeight', function () { const r = box(this); return r ? rnd(r[3]) : 0; });
  defAll('clientTop', function () { if (this === document.documentElement) return 0; const r = box(this); return r && !(r[14] & INLINE) ? rnd(r[8]) : 0; });
  defAll('clientLeft', function () { if (this === document.documentElement) return 0; const r = box(this); return r && !(r[14] & INLINE) ? rnd(r[11]) : 0; });
  defAll('clientWidth', function () {
    if (this === document.documentElement) return globalThis.innerWidth;
    const r = box(this); return !r || r[14] & INLINE ? 0 : Math.max(0, rnd(r[2] - r[11] - r[9]));
  });
  defAll('clientHeight', function () {
    if (this === document.documentElement) return globalThis.innerHeight;
    const r = box(this); return !r || r[14] & INLINE ? 0 : Math.max(0, rnd(r[3] - r[8] - r[10]));
  });
  // Прокручиваемая область (CSSOM View, CSS Overflow). Учитываются коробки потомков, выступающие за padding-край
  // (пустые, ширина или высота 0, не учитываются; их потомки — да). Не учитываются: display:none, position:fixed
  // (и всё под ним), position:absolute, чей блок содержания вне прокручиваемого элемента, и потомки внутри
  // промежуточного элемента с overflow hidden/clip/auto/scroll (по каждой оси отдельно). Приближения: текст
  // сверх коробки и margin не учитываются; overflow и absolute читаются из инлайн-стиля (getComputedStyle пока
  // его не знает, см. отчёт). Результат кэшируется на версию раскладки: serial геометрии и размер окна.
  const CLIP = /^(hidden|clip|auto|scroll)$/;
  const scrollMemo = typeof WeakMap === 'function' ? new WeakMap() : null;
  // [обрезка по x, обрезка по y] у самого элемента
  function clipsOf(el) {
    const sh = css(el, 'overflow').trim().split(/\s+/);
    const x = css(el, 'overflow-x') || sh[0] || '';
    const y = css(el, 'overflow-y') || sh[1] || sh[0] || '';
    return [CLIP.test(x), CLIP.test(y)];
  }
  // [выступ по y, выступ по x] от начала padding-края элемента r (у документа r = null: от начала страницы)
  function overflowOf(el, isDoc, r) {
    const oy = isDoc ? 0 : r[4] + r[8], ox = isDoc ? 0 : r[5] + r[11];
    let ey = 0, ex = 0;
    // элементы стека: [узел, блок содержания внутри прокручиваемого, обрезка по x у предков, обрезка по y у предков]
    const stack = [];
    if (isDoc) stack.push([el, true, false, false]);
    else { const cb = (r[14] & POSITIONED) !== 0; for (const c of el.children) stack.push([c, cb, false, false]); }
    while (stack.length) {
      const [n, cb, cx, cy] = stack.pop();
      const b = box(n);
      const fl = b ? b[14] : 0;
      if (fl & (NONE | FIXED)) continue;
      const pos = (fl & POSITIONED) !== 0;
      if (pos && !cb && css(n, 'position') === 'absolute') continue;
      if (b && !(fl & CONTENTS) && b[2] > 0 && b[3] > 0) {
        if (!cy && b[7] - oy > ey) ey = b[7] - oy;
        if (!cx && b[6] - ox > ex) ex = b[6] - ox;
      }
      if (cx && cy || !n.children.length) continue;
      const [px, py] = clipsOf(n);
      const kx = cx || px, ky = cy || py;
      for (const c of n.children) stack.push([c, cb || pos, kx, ky]);
    }
    return [ey, ex];
  }
  // размеры прокручиваемой области [h, w], кэш по версии: serial геометрии меняется с DOM, фокусом и наведением
  function scrollBox(el) {
    const key = __rbGeo(el)[2] + ' ' + globalThis.innerWidth + ' ' + globalThis.innerHeight;
    const hit = scrollMemo && scrollMemo.get(el);
    if (hit && hit.k === key) return hit;
    const isDoc = el === document.documentElement;
    const r = isDoc ? null : box(el);
    let ey = 0, ex = 0;
    if (isDoc || r) [ey, ex] = overflowOf(el, isDoc, r);
    if (r && ey > 0) ey += r[12];
    if (r && ex > 0) ex += r[13];
    const v = { k: key, h: Math.max(el.clientHeight, rnd(ey)), w: Math.max(el.clientWidth, rnd(ex)) };
    if (scrollMemo) scrollMemo.set(el, v);
    return v;
  }
  function scrollSize(el, vertical) { const v = scrollBox(el); return vertical ? v.h : v.w; }
  defAll('scrollHeight', function () { return scrollSize(this, true); });
  defAll('scrollWidth', function () { return scrollSize(this, false); });
  // scrollTop/scrollLeft: хранимое значение, запись ограничена диапазоном [0, прокрутка - видимая область]
  defAll('scrollTop', function () { return this._st || 0; }, function (v) {
    const max = Math.max(0, this.scrollHeight - this.clientHeight);
    this._st = Math.min(max, Math.max(0, +v || 0));
  });
  defAll('scrollLeft', function () { return this._sl || 0; }, function (v) {
    const max = Math.max(0, this.scrollWidth - this.clientWidth);
    this._sl = Math.min(max, Math.max(0, +v || 0));
  });
  // одна коробка на элемент; display:none, display:contents и элемент не в документе — пусто
  E.getClientRects = function getClientRects() {
    if (!this.isConnected) return [];
    const r = box(this);
    if (r && r[14] & (NONE | CONTENTS)) return [];
    return [this.getBoundingClientRect()];
  };
  // checkVisibility: не в документе, display:none у себя или предка, display:contents; по опциям — visibility и
  // opacity (opacity пока только из инлайн-стиля). Пустой элемент нулевого размера виден, как в Chrome.
  E.checkVisibility = function checkVisibility(o) {
    if (!this.isConnected) return false;
    const r = box(this);
    if (r) {
      if (r[14] & (NONE | CONTENTS)) return false;
    } else {
      for (let n = this; n && n.nodeType === 1; n = n.parentElement) if (css(n, 'display') === 'none') return false;
    }
    if (o && (o.visibilityProperty || o.checkVisibilityCSS) && r && r[14] & HIDDEN) return false;
    if (o && (o.opacityProperty || o.checkOpacity)) {
      for (let n = this; n && n.nodeType === 1; n = n.parentElement) if (parseFloat(css(n, 'opacity')) === 0) return false;
    }
    return true;
  };
  // Range по элементу: rect общего предка (если текст, то его родителя). Приближение: Chrome даёт rect текста
  const R = typeof Range === 'function' ? Range.prototype : null;
  if (R) {
    const rangeEl = (r) => { const n = r.commonAncestorContainer || r.startContainer; return n && n.nodeType === 1 ? n : n && n.parentElement; };
    R.getBoundingClientRect = function getBoundingClientRect() {
      const el = rangeEl(this);
      return el ? el.getBoundingClientRect() : new DOMRect(0, 0, 0, 0);
    };
    R.getClientRects = function getClientRects() { const el = rangeEl(this); return el ? el.getClientRects() : []; };
  }
})();
