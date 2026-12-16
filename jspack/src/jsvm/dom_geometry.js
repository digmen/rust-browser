// Геометрия элемента для JS (этап 8B) поверх моста layoutRect (geometry_bridge.js), синхронно (решение 8A0).
// Прямоугольник берётся из раскладки окна (один запрос на элемент); рамки, отступы, display и position
// читаются через getComputedStyle, который пока знает только инлайн-стили (каскад — этап 8C).
// Без окна (нет __layoutRect) файл ничего не меняет: остаётся прежнее поведение dom.js.
(function () {
  if (typeof __rbGeo !== 'function' || typeof __layoutRect !== 'function') return;
  // прямоугольник [x, y, w, h, top, left, right, bottom] или null (элемента нет в документе, раскладки нет)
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
  function px(el, name) { return parseFloat(css(el, name)) || 0; }
  function borders(el) {
    return { l: px(el, 'border-left-width'), r: px(el, 'border-right-width'), t: px(el, 'border-top-width'), b: px(el, 'border-bottom-width') };
  }
  const isInline = (el) => { const d = css(el, 'display'); return d === 'inline' || d === ''; };
  // offsetParent по CSSOM View: ближайший предок с position, td/th/table, иначе body; у display:none и fixed — null
  function offsetParentOf(el) {
    if (el === document.documentElement || el === document.body) return null;
    if (css(el, 'display') === 'none' || css(el, 'position') === 'fixed') return null;
    const own = css(el, 'position');
    for (let p = el.parentElement; p; p = p.parentElement) {
      const pos = css(p, 'position');
      if (pos && pos !== 'static') return p;
      if ((!own || own === 'static') && (p.tagName === 'TD' || p.tagName === 'TH' || p.tagName === 'TABLE')) return p;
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
  defAll('offsetTop', function () {
    const r = box(this); if (!r) return 0;
    const op = offsetParentOf(this); let by = 0;
    if (op && !(op === document.body && css(op, 'position') === 'static')) { const o = box(op); if (o) by = o[4] + borders(op).t; }
    return rnd(r[4] - by);
  });
  defAll('offsetLeft', function () {
    const r = box(this); if (!r) return 0;
    const op = offsetParentOf(this); let bx = 0;
    if (op && !(op === document.body && css(op, 'position') === 'static')) { const o = box(op); if (o) bx = o[5] + borders(op).l; }
    return rnd(r[5] - bx);
  });
  defAll('offsetWidth', function () { const r = box(this); return r ? rnd(r[2]) : 0; });
  defAll('offsetHeight', function () { const r = box(this); return r ? rnd(r[3]) : 0; });
  defAll('clientTop', function () { return this === document.documentElement ? 0 : (box(this) ? rnd(borders(this).t) : 0); });
  defAll('clientLeft', function () { return this === document.documentElement ? 0 : (box(this) ? rnd(borders(this).l) : 0); });
  defAll('clientWidth', function () {
    if (this === document.documentElement) return globalThis.innerWidth;
    const r = box(this); if (!r || isInline(this)) return 0;
    const b = borders(this); return rnd(r[2] - b.l - b.r);
  });
  defAll('clientHeight', function () {
    if (this === document.documentElement) return globalThis.innerHeight;
    const r = box(this); if (!r || isInline(this)) return 0;
    const b = borders(this); return rnd(r[3] - b.t - b.b);
  });
  // прокручиваемая область: не меньше видимой; по содержимому — только по прямым потомкам (до 64), текст и
  // вложенные потомки не учитываются (приближение, см. отчёт)
  function scrollSize(el, vertical) {
    const cw = vertical ? el.clientHeight : el.clientWidth;
    if (el === document.documentElement) return cw;
    const r = box(el); if (!r) return cw;
    const b = borders(el);
    let far = 0, n = 0;
    for (const c of el.children) {
      if (++n > 64) break;
      const cr = box(c); if (!cr) continue;
      far = Math.max(far, vertical ? cr[7] - (r[4] + b.t) : cr[6] - (r[5] + b.l));
    }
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
  // одна коробка на элемент; display:contents и отсутствующий элемент — пусто
  E.getClientRects = function getClientRects() {
    if (css(this, 'display') === 'contents' || !this.isConnected) return [];
    return [this.getBoundingClientRect()];
  };
  // checkVisibility: не в документе, display:none у себя или предка, пустой блочный элемент; опции visibilityProperty и opacityProperty
  E.checkVisibility = function checkVisibility(o) {
    if (!this.isConnected) return false;
    for (let n = this; n && n.nodeType === 1; n = n.parentElement) {
      const r = box(n);
      if (r && r[2] === 0 && r[3] === 0 && !isInline(n) && css(n, 'display') !== 'contents') return false;
    }
    if (o && o.visibilityProperty && /^(hidden|collapse)$/.test(css(this, 'visibility'))) return false;
    if (o && o.opacityProperty && parseFloat(css(this, 'opacity')) === 0) return false;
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
