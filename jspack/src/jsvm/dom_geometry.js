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
  // прокручиваемая область: не меньше видимой; по содержимому — только по прямым потомкам (до 64), текст и
  // вложенные потомки не учитываются (приближение, см. отчёт)
  function scrollSize(el, vertical) {
    const cw = vertical ? el.clientHeight : el.clientWidth;
    if (el === document.documentElement) return cw;
    const r = box(el); if (!r) return cw;
    const start = vertical ? r[4] + r[8] : r[5] + r[11];
    let far = 0, n = 0;
    for (const c of el.children) {
      if (++n > 64) break;
      const cr = box(c); if (!cr || (cr[2] === 0 && cr[3] === 0)) continue;
      far = Math.max(far, (vertical ? cr[7] : cr[6]) - start);
    }
    if (far > 0) far += vertical ? r[12] : r[13];
    return Math.max(cw, rnd(far));
  }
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
