// ---------- элементы ----------
const Element = iface('Element', Node);
const voidEls = new Set('area base br col embed hr img input link meta source track wbr param keygen basefont bgsound frame'.split(' '));
def(Element.prototype, parentMixin);
def(Element.prototype, {
  get tagName() { const n = this[S.name]; return this[S.ns] === HTML_NS ? n.toUpperCase() : n; },
  get localName() { return this[S.name]; }, get namespaceURI() { return this[S.ns]; }, get prefix() { return null; },
  get id() { return attrGet(this, 'id') || ''; }, set id(v) { attrSet(this, 'id', v); },
  get className() { return attrGet(this, 'class') || ''; }, set className(v) { attrSet(this, 'class', v); },
  get classList() { let c = this[S.cl]; if (!c) { c = mkTokens(this, 'class'); hide(this, S.cl, c); } return c; },
  set classList(v) { attrSet(this, 'class', v); },
  get part() { return mkTokens(this, 'part'); },
  get slot() { return attrGet(this, 'slot') || ''; }, set slot(v) { attrSet(this, 'slot', v); },
  get attributes() { const m = Object.create(NamedNodeMap.prototype); const a = this[S.attrs]; for (let i = 0; i < a.length; i++) { const x = mkAttr(this, a[i]); m[i] = x; hide(m, a[i].n, x); } hide(m, '_n', a.length); hide(m, '_el', this); return m; },
  getAttribute(n) { n = String(n); return attrGet(this, this[S.ns] === HTML_NS ? n.toLowerCase() : n); },
  getAttributeNS(ns, n) { return attrGet(this, String(n)); },
  setAttribute(n, v) { n = String(n); if (!/^[^\s"'>\/=\x00-\x1f]+$/.test(n)) throw domErr("Failed to execute 'setAttribute' on 'Element': '" + n + "' is not a valid attribute name.", 'InvalidCharacterError'); attrSet(this, this[S.ns] === HTML_NS ? n.toLowerCase() : n, v); },
  setAttributeNS(ns, n, v) { n = String(n); const i = n.indexOf(':'); attrSet(this, i >= 0 && ns !== 'http://www.w3.org/1999/xlink' ? n.slice(i + 1) : n, v, ns); },
  removeAttribute(n) { n = String(n); attrDel(this, this[S.ns] === HTML_NS ? n.toLowerCase() : n); },
  removeAttributeNS(ns, n) { attrDel(this, String(n)); },
  hasAttribute(n) { n = String(n); return attrIdx(this, this[S.ns] === HTML_NS ? n.toLowerCase() : n) >= 0; },
  hasAttributeNS(ns, n) { return attrIdx(this, String(n)) >= 0; },
  hasAttributes() { return this[S.attrs].length > 0; },
  getAttributeNames() { return this[S.attrs].map(a => a.n); },
  toggleAttribute(n, force) { n = String(n).toLowerCase(); const has = attrIdx(this, n) >= 0; if (has && force !== true) { attrDel(this, n); return false; } if (!has && force !== false) { attrSet(this, n, ''); return true; } return has; },
  getAttributeNode(n) { const i = attrIdx(this, String(n).toLowerCase()); return i < 0 ? null : mkAttr(this, this[S.attrs][i]); },
  setAttributeNode(a) { this.setAttribute(a.name, a.value); return null; },
  get previousElementSibling() { return sibEl(this, -1); }, get nextElementSibling() { return sibEl(this, 1); },
  remove() { removeNode(this); },
  before(...a) { const p = this[S.parent]; if (p) insertNodes(p, toNodes(a, this[S.doc]), this); },
  after(...a) { const p = this[S.parent]; if (p) insertNodes(p, toNodes(a, this[S.doc]), this.nextSibling); },
  replaceWith(...a) { const p = this[S.parent]; if (!p) return; const nx = this.nextSibling; const ns = toNodes(a, this[S.doc]); removeNode(this); insertNodes(p, ns, nx && nx[S.parent] === p ? nx : null); },
  matches(s) { return compileSel(s)(this, this); },
  webkitMatchesSelector(s) { return this.matches(s); },
  closest(s) { const m = compileSel(s); for (let n = this; n && n[S.type] === 1; n = n[S.parent]) if (m(n, this)) return n; return null; },
  get innerHTML() { return serializeKids(this[S.name] === 'template' ? this.content : this); },
  set innerHTML(h) { const t = this[S.name] === 'template' ? this.content : this; for (const c of kidsOf(t).slice()) removeNode(c); const f = parseFragment(String(h == null ? '' : h), this); insertNodes(t, f, null); },
  get outerHTML() { return serialize(this); },
  set outerHTML(h) { const p = this[S.parent]; if (!p) return; const f = parseFragment(String(h), p[S.type] === 1 ? p : document.body); const nx = this.nextSibling; removeNode(this); insertNodes(p, f, nx); },
  insertAdjacentHTML(pos, h) { const f = parseFragment(String(h), this); adjacent(this, pos, f); },
  insertAdjacentElement(pos, el) { adjacent(this, pos, [el]); return el; },
  insertAdjacentText(pos, t) { adjacent(this, pos, [this[S.doc].createTextNode(String(t))]); },
  attachShadow(o) {
    if (this[S.shadow]) throw domErr("Failed to execute 'attachShadow' on 'Element': Shadow root cannot be created on a host which already hosts a shadow tree.", 'NotSupportedError');
    const r = mkNode(ShadowRoot.prototype, 11, this[S.doc]); r[S.host] = this; r._mode = o && o.mode === 'closed' ? 'closed' : 'open'; r._delegates = !!(o && o.delegatesFocus); r._slotAssign = (o && o.slotAssignment) || 'named';
    hide(this, S.shadow, r); return r;
  },
  get shadowRoot() { const r = this[S.shadow]; return r && r._mode === 'open' ? r : null; },
  get assignedSlot() { return assignedSlotOf(this); },
  getBoundingClientRect() { return mkRect(0, 0, estW(this), 0); },
  getClientRects() { return []; },
  scrollIntoView() {}, scrollIntoViewIfNeeded() {}, scroll() {}, scrollTo() {}, scrollBy() {},
  get scrollTop() { return this._st || 0; }, set scrollTop(v) { this._st = +v || 0; }, get scrollLeft() { return this._sl || 0; }, set scrollLeft(v) { this._sl = +v || 0; },
  get scrollWidth() { return 0; }, get scrollHeight() { return 0; }, get clientWidth() { return estW(this); }, get clientHeight() { return this === document.documentElement ? G.innerHeight : 0; },
  get clientTop() { return 0; }, get clientLeft() { return 0; },
  requestFullscreen() { return Promise.reject(new TypeError('Permissions check failed')); },
  setPointerCapture() {}, releasePointerCapture() {}, hasPointerCapture() { return false; },
  animate() { return mkAnimation(); }, getAnimations() { return []; },
  checkVisibility() { return connected(this); },
  computedStyleMap() { return new Map(); },
});
function adjacent(el, pos, nodes) {
  pos = String(pos).toLowerCase();
  if (pos === 'beforebegin') { const p = el[S.parent]; if (p) insertNodes(p, nodes, el); }
  else if (pos === 'afterbegin') insertNodes(el, nodes, kidsOf(el)[0] || null);
  else if (pos === 'beforeend') insertNodes(el, nodes, null);
  else if (pos === 'afterend') { const p = el[S.parent]; if (p) insertNodes(p, nodes, el.nextSibling); }
  else throw domErr("Failed to execute 'insertAdjacentHTML' on 'Element': The value provided ('" + pos + "') is not one of 'beforeBegin', 'afterBegin', 'beforeEnd', or 'afterEnd'.", 'SyntaxError');
}
const DOMRectReadOnly = iface('DOMRectReadOnly', null, function DOMRectReadOnly(x, y, w, h) { Object.assign(this, rectFields(x || 0, y || 0, w || 0, h || 0)); });
const DOMRect = iface('DOMRect', DOMRectReadOnly, function DOMRect(x, y, w, h) { Object.assign(this, rectFields(x || 0, y || 0, w || 0, h || 0)); });
function rectFields(x, y, w, h) { return { x, y, width: w, height: h, top: y, left: x, right: x + w, bottom: y + h }; }
// Раскладки внутри движка пока нет. Видимый элемент считаем шириной окна, скрытый — нулём.
// Так страницы, которые раскладывают сетку по ширине колонки (лента YouTube), хотя бы начинают рисовать.
const noBox = new Set(['SCRIPT', 'STYLE', 'TEMPLATE', 'HEAD', 'META', 'LINK', 'TITLE', 'NOSCRIPT', 'BR', 'svg:defs']);
function estW(el) {
  if (!el || !el.isConnected) return 0;
  for (let n = el; n; ) {
    if (n.nodeType === 1) {
      if (noBox.has(n.tagName) || n.hasAttribute('hidden')) return 0;
      const st = n.style; if (st && st.display === 'none') return 0;
    }
    const p = n.parentNode; n = p && p.nodeType === 11 && p.host ? p.host : p;
    if (n && n.nodeType === 9) break;
  }
  return G.innerWidth;
}
function mkRect(x, y, w, h) { const r = Object.create(DOMRect.prototype); Object.assign(r, rectFields(x, y, w, h)); return r; }
DOMRectReadOnly.prototype.toJSON = function () { return rectFields(this.x, this.y, this.width, this.height); };
function mkAnimation() {
  const a = Object.create(EventTarget.prototype);
  Object.assign(a, { playState: 'finished', currentTime: 0, startTime: 0, playbackRate: 1, effect: null, id: '', pending: false, cancel() {}, finish() {}, play() {}, pause() {}, reverse() {}, persist() {}, commitStyles() {}, updatePlaybackRate() {}, onfinish: null, oncancel: null });
  a.finished = Promise.resolve(a); a.ready = Promise.resolve(a);
  setTimeout(() => { if (typeof a.onfinish === 'function') a.onfinish(new Event('finish')); }, 0);
  return a;
}

// ---------- HTML-элементы ----------
const HTMLElement = iface('HTMLElement', Element, function HTMLElement() {
  if (this == null || typeof this !== 'object') illegal();
  if (this[S.type] !== undefined) return;
  const def = ceByCtor.get(this.constructor);
  if (!def) illegal();
  const top = ceConstructing.length ? ceConstructing[ceConstructing.length - 1] : null;
  if (top && top.d === def && top.el) { const el = top.el; top.el = null; host.setProto(el, Object.getPrototypeOf(this)); return el; }
  initElement(this, def.name, HTML_NS, document); this[S.ce] = 'custom';
});
const ceConstructing = [];
onProps(HTMLElement.prototype, commonEvents);
function reflect(proto, list, kind) {
  const d = {};
  for (const item of list) {
    const [prop, attr] = Array.isArray(item) ? item : [item, item.toLowerCase()];
    let g;
    if (kind === 'bool') g = { get() { return attrIdx(this, attr) >= 0; }, set(v) { if (v) attrSet(this, attr, ''); else attrDel(this, attr); } };
    else if (kind === 'url') g = { get() { const v = attrGet(this, attr); if (v === null) return ''; try { return new URL(v, PAGE.url).href; } catch (e) { return v; } }, set(v) { attrSet(this, attr, v); } };
    else if (kind === 'int') g = { get() { const v = parseInt(attrGet(this, attr), 10); return isNaN(v) ? (attr === 'tabindex' ? (/^(a|button|input|select|textarea)$/.test(this[S.name]) ? 0 : -1) : 0) : v; }, set(v) { attrSet(this, attr, String(v | 0)); } };
    else g = { get() { const v = attrGet(this, attr); return v === null ? '' : v; }, set(v) { attrSet(this, attr, v); } };
    g.enumerable = true; g.configurable = true; Object.defineProperty(d, prop, g);
  }
  def(proto, d);
}
reflect(HTMLElement.prototype, ['title', 'lang', 'dir', 'accessKey', 'autocapitalize', 'nonce', 'enterKeyHint', 'inputMode', 'popover']);
reflect(HTMLElement.prototype, ['hidden', 'inert', 'autofocus', ['draggableAttr', 'draggable']], 'bool');
reflect(HTMLElement.prototype, [['tabIndex', 'tabindex']], 'int');
// ARIA-свойства и role: отражают атрибуты aria-* (скрипты читают el.ariaLabel, el.role)
reflect(HTMLElement.prototype, [['role', 'role'], ['ariaLabel', 'aria-label'], ['ariaHidden', 'aria-hidden'], ['ariaExpanded', 'aria-expanded'], ['ariaPressed', 'aria-pressed'], ['ariaSelected', 'aria-selected'], ['ariaChecked', 'aria-checked'], ['ariaDisabled', 'aria-disabled'], ['ariaDescribedBy', 'aria-describedby'], ['ariaLabelledBy', 'aria-labelledby'], ['ariaControls', 'aria-controls'], ['ariaCurrent', 'aria-current'], ['ariaLevel', 'aria-level'], ['ariaValueNow', 'aria-valuenow'], ['ariaValueText', 'aria-valuetext'], ['ariaPlaceholder', 'aria-placeholder']]);
const clicking = new WeakSet();
def(HTMLElement.prototype, {
  get style() { let s = this[S.style]; if (!s) { s = mkStyle(this); hide(this, S.style, s); } return s; },
  set style(v) { this.style.cssText = v; },
  get dataset() { return mkDataset(this); },
  get innerText() { return textOf(this); }, set innerText(v) { this.textContent = v; },
  get outerText() { return textOf(this); },
  get draggable() { return attrGet(this, 'draggable') === 'true'; }, set draggable(v) { attrSet(this, 'draggable', v ? 'true' : 'false'); },
  get contentEditable() { return attrGet(this, 'contenteditable') || 'inherit'; }, set contentEditable(v) { attrSet(this, 'contenteditable', v); },
  get isContentEditable() { for (let n = this; n && n[S.type] === 1; n = n[S.parent]) { const v = attrGet(n, 'contenteditable'); if (v === '' || v === 'true') return true; if (v === 'false') return false; } return false; },
  get spellcheck() { return attrGet(this, 'spellcheck') !== 'false'; }, set spellcheck(v) { attrSet(this, 'spellcheck', v ? 'true' : 'false'); },
  get translate() { return attrGet(this, 'translate') !== 'no'; },
  get offsetParent() { return null; }, get offsetTop() { return 0; }, get offsetLeft() { return 0; }, get offsetWidth() { return estW(this); }, get offsetHeight() { return 0; },
  focus() { if (document._active !== this) { const old = document._active; document._active = this; if (old) { fire(old, 'blur', {}, G.FocusEvent); fire(old, 'focusout', { bubbles: true, composed: true, relatedTarget: this }, G.FocusEvent); } fire(this, 'focus', {}, G.FocusEvent); fire(this, 'focusin', { bubbles: true, composed: true, relatedTarget: old || null }, G.FocusEvent); } },
  blur() { if (document._active === this) { document._active = null; fire(this, 'blur', {}, G.FocusEvent); } },
  // флаг «щелчок уже идёт»: повторный click() на том же элементе из обработчика ничего не делает (как в Chrome)
  click() { if (this.disabled || clicking.has(this)) return; clicking.add(this); try { fire(this, 'click', { bubbles: true, cancelable: true, composed: true }, MouseEvent); } finally { clicking.delete(this); } },
  attachInternals() { return { setFormValue() {}, setValidity() {}, states: new Set(), form: null, labels: [], role: null, ariaLabel: null }; },
  showPopover() {}, hidePopover() {}, togglePopover() { return false; },
});
// dataset: любое имя читает и пишет атрибут data-*, в том числе новое (раньше новое свойство жило только в объекте)
const dsAttr = k => 'data-' + k.replace(/[A-Z]/g, c => '-' + c.toLowerCase());
const dsKey = n => n.slice(5).replace(/-([a-z])/g, (m, c) => c.toUpperCase());
function mkDataset(el) {
  return new Proxy(Object.create(DOMStringMap.prototype), {
    get(t, k, r) { if (typeof k !== 'string') return Reflect.get(t, k, r); const v = attrGet(el, dsAttr(k)); return v === null ? undefined : v; },
    set(t, k, v) { if (typeof k !== 'string') return Reflect.set(t, k, v); attrSet(el, dsAttr(k), String(v)); return true; },
    has(t, k) { return typeof k === 'string' ? attrGet(el, dsAttr(k)) !== null : Reflect.has(t, k); },
    deleteProperty(t, k) { if (typeof k === 'string') attrDel(el, dsAttr(k)); return true; },
    ownKeys() { return el[S.attrs].filter(a => a.n.startsWith('data-')).map(a => dsKey(a.n)); },
    getOwnPropertyDescriptor(t, k) { if (typeof k !== 'string') return undefined; const v = attrGet(el, dsAttr(k)); return v === null ? undefined : { value: v, writable: true, enumerable: true, configurable: true }; },
  });
}
const DOMStringMap = iface('DOMStringMap', null);
// классы конкретных тегов
const tagClass = {};
function htmlClass(name, tags, props) { const C = iface(name, HTMLElement); for (const t of tags) tagClass[t] = C; if (props) def(C.prototype, props); return C; }
htmlClass('HTMLHtmlElement', ['html']); htmlClass('HTMLHeadElement', ['head']); htmlClass('HTMLBodyElement', ['body']); htmlClass('HTMLDivElement', ['div']); htmlClass('HTMLSpanElement', ['span']);
htmlClass('HTMLParagraphElement', ['p']); htmlClass('HTMLHeadingElement', ['h1', 'h2', 'h3', 'h4', 'h5', 'h6']); htmlClass('HTMLBRElement', ['br']); htmlClass('HTMLHRElement', ['hr']);
htmlClass('HTMLUListElement', ['ul']); htmlClass('HTMLOListElement', ['ol']); htmlClass('HTMLLIElement', ['li']); htmlClass('HTMLDListElement', ['dl']); htmlClass('HTMLPreElement', ['pre', 'listing', 'xmp']);
htmlClass('HTMLTitleElement', ['title'], { get text() { return textOf(this); }, set text(v) { this.textContent = v; } });
htmlClass('HTMLMetaElement', ['meta']); reflect(G.HTMLMetaElement.prototype, ['name', 'content', ['httpEquiv', 'http-equiv'], 'charset', 'media']);
htmlClass('HTMLBaseElement', ['base']); reflect(G.HTMLBaseElement.prototype, ['href', 'target']);
htmlClass('HTMLLinkElement', ['link'], { get relList() { return mkTokens(this, 'rel'); }, get sheet() { return null; } });
reflect(G.HTMLLinkElement.prototype, ['rel', 'media', 'type', 'as', 'sizes', 'hreflang', ['crossOrigin', 'crossorigin'], 'integrity', ['referrerPolicy', 'referrerpolicy'], ['fetchPriority', 'fetchpriority'], 'blocking']);
reflect(G.HTMLLinkElement.prototype, ['href'], 'url'); reflect(G.HTMLLinkElement.prototype, ['disabled'], 'bool');
htmlClass('HTMLStyleElement', ['style'], { get sheet() { if (!this._sheet) this._sheet = new CSSStyleSheet(); return this._sheet; } });
reflect(G.HTMLStyleElement.prototype, ['media', 'type', 'blocking']);
const HTMLScriptElement = htmlClass('HTMLScriptElement', ['script'], {
  get text() { return textOf(this); }, set text(v) { this.textContent = v; },
  get async() { return this._async !== undefined ? this._async : attrIdx(this, 'async') >= 0 || !this[S.parser]; }, set async(v) { this._async = !!v; if (v) attrSet(this, 'async', ''); else attrDel(this, 'async'); },
});
HTMLScriptElement.supports = (t) => t === 'classic' || t === 'module' || t === 'importmap' || t === 'speculationrules';
reflect(HTMLScriptElement.prototype, ['type', 'charset', ['crossOrigin', 'crossorigin'], 'integrity', ['referrerPolicy', 'referrerpolicy'], 'event', ['htmlFor', 'for'], ['fetchPriority', 'fetchpriority'], 'blocking']);
reflect(HTMLScriptElement.prototype, ['src'], 'url'); reflect(HTMLScriptElement.prototype, ['defer', ['noModule', 'nomodule']], 'bool');
const HTMLTemplateElement = htmlClass('HTMLTemplateElement', ['template'], { get content() { let c = this[S.content]; if (!c) { c = mkNode(DocumentFragment.prototype, 11, templateDoc()); hide(this, S.content, c); } return c; } });
htmlClass('HTMLAnchorElement', ['a'], urlParts('href'));
reflect(G.HTMLAnchorElement.prototype, ['target', 'download', 'rel', 'hreflang', 'type', 'ping', ['referrerPolicy', 'referrerpolicy']]);
def(G.HTMLAnchorElement.prototype, { get text() { return textOf(this); }, set text(v) { this.textContent = v; }, get relList() { return mkTokens(this, 'rel'); }, toString() { return this.href; } });
htmlClass('HTMLAreaElement', ['area'], urlParts('href'));
const HTMLImageElement = htmlClass('HTMLImageElement', ['img'], {
  get complete() { return !attrGet(this, 'src') || !!this._done; }, get naturalWidth() { return this._done ? 320 : 0; }, get naturalHeight() { return this._done ? 180 : 0; }, get currentSrc() { return this.src; },
  get width() { return parseInt(attrGet(this, 'width'), 10) || 0; }, set width(v) { attrSet(this, 'width', String(v | 0)); },
  get height() { return parseInt(attrGet(this, 'height'), 10) || 0; }, set height(v) { attrSet(this, 'height', String(v | 0)); },
  decode() { return Promise.reject(domErr('The source image cannot be decoded.', 'EncodingError')); },
});
reflect(HTMLImageElement.prototype, ['alt', 'srcset', 'sizes', ['crossOrigin', 'crossorigin'], ['useMap', 'usemap'], ['referrerPolicy', 'referrerpolicy'], 'decoding', 'loading', ['fetchPriority', 'fetchpriority']]);
reflect(HTMLImageElement.prototype, ['src'], 'url'); reflect(HTMLImageElement.prototype, [['isMap', 'ismap']], 'bool');
// картинки пока не грузятся: как в Chrome без сети, приходит error
function imgLoad(img) { img._done = false; const src = attrGet(img, 'src'); if (!src) return; setTimeout(() => { if (attrGet(img, 'src') !== src) return; img._done = true; fire(img, /^(https?:|data:image|blob:)/.test(img.src) ? 'load' : 'error'); }, 0); }
// картинки скачивает и рисует окно; движку размер неизвестен — считаем превью 16:9
G.Image = setName(function Image(w, h) { const i = document.createElement('img'); if (w !== undefined) i.width = w; if (h !== undefined) i.height = h; return i; }, 'Image');
G.Image.prototype = HTMLImageElement.prototype;
// проверка формы: единственный учитываемый признак — required у пустого поля (или снятой галочки)
const vMissing = el => !!el.required && !el.disabled && (el.type === 'checkbox' || el.type === 'radio' ? !el.checked : el.value === '');
const formish = { get form() { return this.closest('form'); }, get labels() { return mkList(NodeList, []); },
  get validity() { const m = vMissing(this); return { valid: !m, valueMissing: m, typeMismatch: false, patternMismatch: false, tooLong: false, tooShort: false, rangeUnderflow: false, rangeOverflow: false, stepMismatch: false, badInput: false, customError: false }; },
  get validationMessage() { return vMissing(this) ? 'Заполните это поле.' : ''; }, get willValidate() { return !this.disabled; },
  checkValidity() { const ok = this.validity.valid; if (!ok) fire(this, 'invalid', { cancelable: true }); return ok; }, reportValidity() { return this.checkValidity(); }, setCustomValidity() {} };
const HTMLInputElement = htmlClass('HTMLInputElement', ['input'], mix(formish, {
  get value() { return this[S.val] !== undefined ? this[S.val] : (attrGet(this, 'value') || ''); }, set value(v) { this[S.val] = v == null ? '' : String(v); this._ca = this._cf = undefined; bump(); },
  get checked() { return this._ck !== undefined ? this._ck : attrIdx(this, 'checked') >= 0; }, set checked(v) { this._ck = !!v; bump(); },
  get type() { const t = (attrGet(this, 'type') || '').toLowerCase(); return /^(hidden|text|search|tel|url|email|password|date|month|week|time|datetime-local|number|range|color|checkbox|radio|file|submit|image|reset|button)$/.test(t) ? t : 'text'; }, set type(v) { attrSet(this, 'type', v); },
  get defaultValue() { return attrGet(this, 'value') || ''; }, set defaultValue(v) { attrSet(this, 'value', v); },
  get valueAsNumber() { return parseFloat(this.value); }, select() { setCaret(this, 0, this.value.length); }, setSelectionRange(s, e) { setCaret(this, s, e); }, get selectionStart() { return caretOf(this).s; }, get selectionEnd() { return caretOf(this).e; }, get selectionDirection() { const c = caretOf(this); return c.f < c.a ? 'backward' : c.f > c.a ? 'forward' : 'none'; }, get files() { return null; },
}));
reflect(HTMLInputElement.prototype, ['name', 'placeholder', 'autocomplete', 'accept', 'alt', 'max', 'min', 'step', 'pattern', 'dirName', 'formAction', ['defaultValueAttr', 'value']]);
reflect(HTMLInputElement.prototype, ['disabled', 'required', 'readOnly', 'multiple', ['defaultChecked', 'checked'], 'indeterminateAttr'], 'bool');
reflect(HTMLInputElement.prototype, [['maxLength', 'maxlength'], ['minLength', 'minlength'], 'size'], 'int');
htmlClass('HTMLTextAreaElement', ['textarea'], mix(formish, { get value() { return this[S.val] !== undefined ? this[S.val] : textOf(this); }, set value(v) { this[S.val] = String(v); bump(); }, get type() { return 'textarea'; }, select() {}, setSelectionRange() {} }));
reflect(G.HTMLTextAreaElement.prototype, ['name', 'placeholder', 'wrap', 'autocomplete']); reflect(G.HTMLTextAreaElement.prototype, ['disabled', 'required', 'readOnly'], 'bool');
htmlClass('HTMLButtonElement', ['button'], mix(formish, { get type() { const t = (attrGet(this, 'type') || '').toLowerCase(); return t === 'button' || t === 'reset' ? t : 'submit'; }, set type(v) { attrSet(this, 'type', v); } }));
reflect(G.HTMLButtonElement.prototype, ['name', 'value', 'formAction']); reflect(G.HTMLButtonElement.prototype, ['disabled'], 'bool');
htmlClass('HTMLSelectElement', ['select'], mix(formish, {
  get options() { return mkList(HTMLCollection, Array.from(this.querySelectorAll('option'))); }, get length() { return this.querySelectorAll('option').length; },
  get selectedIndex() { const o = Array.from(this.querySelectorAll('option')); const i = o.findIndex(x => x.selected); return i < 0 && o.length ? 0 : i; }, set selectedIndex(i) { Array.from(this.querySelectorAll('option')).forEach((o, j) => o.selected = j === i); },
  get value() { const o = this.querySelectorAll('option')[this.selectedIndex]; return o ? o.value : ''; }, set value(v) { Array.from(this.querySelectorAll('option')).forEach(o => o.selected = o.value === String(v)); },
  get type() { return this.multiple ? 'select-multiple' : 'select-one'; }, add(o) { this.appendChild(o); },
}));
reflect(G.HTMLSelectElement.prototype, ['name']); reflect(G.HTMLSelectElement.prototype, ['disabled', 'multiple', 'required'], 'bool');
htmlClass('HTMLOptionElement', ['option'], { get value() { const v = attrGet(this, 'value'); return v === null ? textOf(this).trim() : v; }, set value(v) { attrSet(this, 'value', v); }, get text() { return textOf(this); }, set text(v) { this.textContent = v; },
  get selected() { return this._sel !== undefined ? this._sel : attrIdx(this, 'selected') >= 0; }, set selected(v) { this._sel = !!v; bump(); }, get index() { const s = this.closest('select'); return s ? Array.from(s.querySelectorAll('option')).indexOf(this) : 0; } });
reflect(G.HTMLOptionElement.prototype, ['label']); reflect(G.HTMLOptionElement.prototype, ['disabled', ['defaultSelected', 'selected']], 'bool');
G.Option = setName(function Option(text, value, ds, sel) { const o = document.createElement('option'); if (text !== undefined) o.text = text; if (value !== undefined) o.value = value; if (ds) o.defaultSelected = true; if (sel) o.selected = true; return o; }, 'Option');
G.Option.prototype = G.HTMLOptionElement.prototype;
htmlClass('HTMLOptGroupElement', ['optgroup']); htmlClass('HTMLLabelElement', ['label'], {
  // label.control: элемент по for=, иначе первый подходящий потомок
  get control() { const id = attrGet(this, 'for'); if (id !== null) { const e = document.getElementById(id); return e && /^(input|select|textarea|button|meter|output|progress)$/.test(e.localName) ? e : null; } return this.querySelector('input,select,textarea,button') || null; },
}); reflect(G.HTMLLabelElement.prototype, [['htmlFor', 'for']]);
htmlClass('HTMLFormElement', ['form'], { submit() {}, requestSubmit() {}, reset() {}, checkValidity() { return Array.from(this.querySelectorAll('input,select,textarea')).every(e => e.checkValidity()); }, reportValidity() { return this.checkValidity(); }, get elements() { return mkList(HTMLCollection, Array.from(this.querySelectorAll('input,select,textarea,button'))); }, get length() { return this.elements.length; } });
reflect(G.HTMLFormElement.prototype, ['name', 'method', 'target', 'enctype', 'acceptCharset', 'autocomplete']); reflect(G.HTMLFormElement.prototype, ['action'], 'url'); reflect(G.HTMLFormElement.prototype, [['noValidate', 'novalidate']], 'bool');
htmlClass('HTMLFieldSetElement', ['fieldset']); htmlClass('HTMLLegendElement', ['legend']); htmlClass('HTMLTableElement', ['table']); htmlClass('HTMLTableSectionElement', ['thead', 'tbody', 'tfoot']);
htmlClass('HTMLTableRowElement', ['tr']); htmlClass('HTMLTableCellElement', ['td', 'th']); htmlClass('HTMLTableColElement', ['col', 'colgroup']); htmlClass('HTMLTableCaptionElement', ['caption']);
// iframe: как у пустого about:blank — своё окно и свой документ (раньше null, и скрипты рекламы падали на .document / .createElement)
function frameOf(el) {
  let f = el._frame;
  if (!f) {
    const doc = domImpl.createHTMLDocument();
    const win = { document: doc, location: { href: 'about:blank' }, parent: null, top: null, self: null, closed: false,
      addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; }, postMessage() {}, focus() {}, blur() {}, close() {} };
    win.window = win; win.self = win; win.top = win; win.parent = win;
    f = { doc, win };
    hide(el, '_frame', f);
  }
  return f;
}
htmlClass('HTMLIFrameElement', ['iframe'], { get contentWindow() { return frameOf(this).win; }, get contentDocument() { return frameOf(this).doc; } });
reflect(G.HTMLIFrameElement.prototype, ['name', 'allow', 'width', 'height', 'srcdoc', 'loading', ['referrerPolicy', 'referrerpolicy']]); reflect(G.HTMLIFrameElement.prototype, ['src'], 'url'); reflect(G.HTMLIFrameElement.prototype, [['allowFullscreen', 'allowfullscreen']], 'bool');
def(G.HTMLIFrameElement.prototype, { get sandbox() { return mkTokens(this, 'sandbox'); }, set sandbox(v) { attrSet(this, 'sandbox', v); } }); // [PutForwards=value]
htmlClass('HTMLCanvasElement', ['canvas'], { getContext(t) { if (t !== '2d') return null; if (!this.__ctx2d) this.__ctx2d = new G.CanvasRenderingContext2D(this); return this.__ctx2d; }, toDataURL() { return 'data:,'; }, toBlob(cb) { setTimeout(() => cb(null), 0); }, get width() { return parseInt(attrGet(this, 'width'), 10) || 300; }, set width(v) { attrSet(this, 'width', String(v)); }, get height() { return parseInt(attrGet(this, 'height'), 10) || 150; }, set height(v) { attrSet(this, 'height', String(v)); }, captureStream() { return null; }, transferControlToOffscreen() { throw domErr('', 'InvalidStateError'); } });
const TimeRanges = iface('TimeRanges', null);
function mkRanges(r) { const o = Object.create(TimeRanges.prototype); hide(o, '_r', r); return o; }
function rangeErr(n, i, len) { return domErr("Failed to execute '" + n + "' on 'TimeRanges': The index provided (" + i + ") is greater than or equal to the maximum bound (" + len + ").", 'IndexSizeError'); }
def(TimeRanges.prototype, { get length() { return this._r.length; }, start(i) { i = i >>> 0; if (i >= this._r.length) throw rangeErr('start', i, this._r.length); return this._r[i][0]; }, end(i) { i = i >>> 0; if (i >= this._r.length) throw rangeErr('end', i, this._r.length); return this._r[i][1]; } });
const HTMLMediaElement = htmlClass('HTMLMediaElement', [], {
  play() { return Promise.reject(domErr("play() failed because the user didn't interact with the document first.", 'NotAllowedError')); }, pause() { this._paused = true; }, load() {},
  canPlayType(t) { t = String(t); if (/codecs="?(avc1|mp4a|vp09|vp9|opus|vorbis)/.test(t)) return 'probably'; if (/^(video|audio)\/(mp4|webm)/.test(t)) return 'maybe'; return ''; },
  get paused() { return this._paused !== false; }, get ended() { return false; }, get seeking() { return false; }, get readyState() { return 0; }, get networkState() { return attrGet(this, 'src') ? 2 : 0; },
  get currentTime() { return this._ct || 0; }, set currentTime(v) { this._ct = +v; }, get duration() { return this._ms ? this._ms.duration : NaN; }, get volume() { return this._vol === undefined ? 1 : this._vol; }, set volume(v) { this._vol = +v; },
  get muted() { return !!this._mu; }, set muted(v) { this._mu = !!v; }, get playbackRate() { return this._pr || 1; }, set playbackRate(v) { this._pr = +v; }, get defaultPlaybackRate() { return 1; },
  get buffered() { return mkRanges(this._ms ? msBuffered(this._ms) : []); }, get played() { return mkRanges([]); }, get seekable() { const d = this._ms ? this._ms.duration : NaN; return mkRanges(d === d && d > 0 ? [[0, d]] : []); },
  get error() { return null; }, get currentSrc() { return this.src; }, get srcObject() { return this._so || null; }, set srcObject(v) { this._so = v; },
  get textTracks() { return Object.assign([], { addEventListener() {}, removeEventListener() {}, getTrackById() { return null; } }); }, addTextTrack() { return { mode: 'disabled', cues: [], addCue() {}, removeCue() {} }; },
  setMediaKeys() { return Promise.resolve(); }, get mediaKeys() { return null; }, setSinkId() { return Promise.resolve(); }, get sinkId() { return ''; },
});
reflect(HTMLMediaElement.prototype, ['preload', ['crossOrigin', 'crossorigin']]); reflect(HTMLMediaElement.prototype, ['src'], 'url'); reflect(HTMLMediaElement.prototype, ['autoplay', 'loop', 'controls', ['defaultMuted', 'muted'], ['playsInline', 'playsinline']], 'bool');
for (const [k, v] of [['NETWORK_EMPTY', 0], ['NETWORK_IDLE', 1], ['NETWORK_LOADING', 2], ['NETWORK_NO_SOURCE', 3], ['HAVE_NOTHING', 0], ['HAVE_METADATA', 1], ['HAVE_CURRENT_DATA', 2], ['HAVE_FUTURE_DATA', 3], ['HAVE_ENOUGH_DATA', 4]]) { HTMLMediaElement[k] = v; HTMLMediaElement.prototype[k] = v; }
const HTMLVideoElement = iface('HTMLVideoElement', HTMLMediaElement); tagClass.video = HTMLVideoElement;
def(HTMLVideoElement.prototype, { get videoWidth() { return 0; }, get videoHeight() { return 0; }, getVideoPlaybackQuality() { return { droppedVideoFrames: 0, totalVideoFrames: 0, corruptedVideoFrames: 0, creationTime: performance.now() }; }, requestPictureInPicture() { return Promise.reject(domErr('', 'NotAllowedError')); }, requestVideoFrameCallback() { return 0; }, cancelVideoFrameCallback() {} });
reflect(HTMLVideoElement.prototype, ['width', 'height']); reflect(HTMLVideoElement.prototype, ['poster'], 'url');
const HTMLAudioElement = iface('HTMLAudioElement', HTMLMediaElement); tagClass.audio = HTMLAudioElement;
G.Audio = setName(function Audio(src) { const a = document.createElement('audio'); if (src !== undefined) a.src = src; return a; }, 'Audio'); G.Audio.prototype = HTMLAudioElement.prototype;
htmlClass('HTMLSourceElement', ['source']); reflect(G.HTMLSourceElement.prototype, ['type', 'media', 'srcset', 'sizes']); reflect(G.HTMLSourceElement.prototype, ['src'], 'url');
htmlClass('HTMLTrackElement', ['track']); htmlClass('HTMLObjectElement', ['object']); htmlClass('HTMLEmbedElement', ['embed']); htmlClass('HTMLParamElement', ['param']);
htmlClass('HTMLPictureElement', ['picture']); htmlClass('HTMLMapElement', ['map']); htmlClass('HTMLDataElement', ['data']); htmlClass('HTMLTimeElement', ['time']); htmlClass('HTMLProgressElement', ['progress']); htmlClass('HTMLMeterElement', ['meter']);
htmlClass('HTMLOutputElement', ['output']); htmlClass('HTMLDataListElement', ['datalist']); htmlClass('HTMLQuoteElement', ['q', 'blockquote']); htmlClass('HTMLModElement', ['ins', 'del']);
htmlClass('HTMLMenuElement', ['menu']); htmlClass('HTMLDirectoryElement', ['dir']); htmlClass('HTMLFontElement', ['font']); htmlClass('HTMLFrameSetElement', ['frameset']); htmlClass('HTMLMarqueeElement', ['marquee']);
htmlClass('HTMLDialogElement', ['dialog'], { show() { attrSet(this, 'open', ''); }, showModal() { attrSet(this, 'open', ''); }, close(v) { attrDel(this, 'open'); this.returnValue = v || ''; fire(this, 'close'); } });
reflect(G.HTMLDialogElement.prototype, ['open'], 'bool');
htmlClass('HTMLDetailsElement', ['details']); reflect(G.HTMLDetailsElement.prototype, ['open'], 'bool');
htmlClass('HTMLSlotElement', ['slot'], {
  assignedNodes(o) { return slotAssigned(this, o && o.flatten, false); }, assignedElements(o) { return slotAssigned(this, o && o.flatten, true); }, assign() {},
});
reflect(G.HTMLSlotElement.prototype, ['name']);
const HTMLUnknownElement = iface('HTMLUnknownElement', HTMLElement);
const knownTags = new Set(('abbr address article aside b bdi bdo cite code dd dfn dt em figcaption figure footer header hgroup i kbd main mark nav noscript rp rt ruby s samp search section small strong sub summary sup u var wbr acronym big center nobr noembed noframes plaintext rb rtc strike tt').split(' '));
function urlParts(attr) {
  const d = {};
  const get = (el) => { const v = attrGet(el, attr); if (v === null) return null; try { return new URL(v, PAGE.url); } catch (e) { return null; } };
  Object.defineProperty(d, attr, { get() { const v = attrGet(this, attr); if (v === null) return ''; const u = get(this); return u ? u.href : v; }, set(v) { attrSet(this, attr, v); }, enumerable: true, configurable: true });
  for (const k of ['protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash', 'origin', 'username', 'password']) Object.defineProperty(d, k, { get() { const u = get(this); return u ? u[k] : ''; }, set(v) { const u = get(this); if (u) { u[k] = v; attrSet(this, attr, u.href); } }, enumerable: true, configurable: true });
  return d;
}

// SVG
const SVGElement = iface('SVGElement', Element);
onProps(SVGElement.prototype, commonEvents);
def(SVGElement.prototype, {
  get style() { let s = this[S.style]; if (!s) { s = mkStyle(this); hide(this, S.style, s); } return s; }, get dataset() { return mkDataset(this); },
  get ownerSVGElement() { for (let p = this[S.parent]; p; p = p[S.parent]) if (p[S.name] === 'svg') return p; return null; },
  get className() { const el = this; return { get baseVal() { return attrGet(el, 'class') || ''; }, set baseVal(v) { attrSet(el, 'class', v); }, get animVal() { return attrGet(el, 'class') || ''; } }; },
  focus() {}, blur() {}, getBBox() { return mkRect(0, 0, 0, 0); }, getCTM() { return null; }, getScreenCTM() { return null; },
});
const SVGGraphicsElement = iface('SVGGraphicsElement', SVGElement);
const svgClass = {};
for (const [n, tags] of [['SVGSVGElement', ['svg']], ['SVGGElement', ['g']], ['SVGPathElement', ['path']], ['SVGCircleElement', ['circle']], ['SVGRectElement', ['rect']], ['SVGLineElement', ['line']], ['SVGPolygonElement', ['polygon']],
  ['SVGPolylineElement', ['polyline']], ['SVGEllipseElement', ['ellipse']], ['SVGTextElement', ['text']], ['SVGUseElement', ['use']], ['SVGDefsElement', ['defs']], ['SVGSymbolElement', ['symbol']], ['SVGImageElement', ['image']], ['SVGForeignObjectElement', ['foreignObject']]]) {
  const C = iface(n, SVGGraphicsElement); for (const t of tags) svgClass[t] = C;
}
for (const [n, tags] of [['SVGClipPathElement', ['clipPath']], ['SVGMaskElement', ['mask']], ['SVGLinearGradientElement', ['linearGradient']], ['SVGRadialGradientElement', ['radialGradient']], ['SVGStopElement', ['stop']], ['SVGTitleElement', ['title']], ['SVGFilterElement', ['filter']], ['SVGPatternElement', ['pattern']], ['SVGAnimateElement', ['animate']]]) {
  const C = iface(n, SVGElement); for (const t of tags) svgClass[t] = C;
}
def(G.SVGSVGElement.prototype, { createSVGPoint() { return { x: 0, y: 0, matrixTransform() { return this; } }; }, createSVGMatrix() { return { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 }; }, pauseAnimations() {}, unpauseAnimations() {}, suspendRedraw() { return 0; }, unsuspendRedraw() {} });
const MathMLElement = iface('MathMLElement', Element);

const svgTagFix = new Map(["altGlyph", "altGlyphDef", "altGlyphItem", "animateColor", "animateMotion", "animateTransform", "clipPath", "feBlend", "feColorMatrix", "feComponentTransfer", "feComposite", "feConvolveMatrix", "feDiffuseLighting", "feDisplacementMap", "feDistantLight", "feDropShadow", "feFlood", "feFuncA", "feFuncB", "feFuncG", "feFuncR", "feGaussianBlur", "feImage", "feMerge", "feMergeNode", "feMorphology", "feOffset", "fePointLight", "feSpecularLighting", "feSpotLight", "feTile", "feTurbulence", "foreignObject", "glyphRef", "linearGradient", "radialGradient", "textPath"].map(t => [t.toLowerCase(), t])), svgAttrFix = new Map(["attributeName", "attributeType", "baseFrequency", "baseProfile", "calcMode", "clipPathUnits", "diffuseConstant", "edgeMode", "filterUnits", "glyphRef", "gradientTransform", "gradientUnits", "kernelMatrix", "kernelUnitLength", "keyPoints", "keySplines", "keyTimes", "lengthAdjust", "limitingConeAngle", "markerHeight", "markerUnits", "markerWidth", "maskContentUnits", "maskUnits", "numOctaves", "pathLength", "patternContentUnits", "patternTransform", "patternUnits", "pointsAtX", "pointsAtY", "pointsAtZ", "preserveAlpha", "preserveAspectRatio", "primitiveUnits", "refX", "refY", "repeatCount", "repeatDur", "requiredExtensions", "requiredFeatures", "specularConstant", "specularExponent", "spreadMethod", "startOffset", "stdDeviation", "stitchTiles", "surfaceScale", "systemLanguage", "tableValues", "targetX", "targetY", "textLength", "viewBox", "viewTarget", "xChannelSelector", "yChannelSelector", "zoomAndPan"].map(t => [t.toLowerCase(), t]));
function protoFor(name, ns, doc) {
  if (ns === SVG_NS) return (svgClass[name] || SVGElement).prototype;
  if (ns === MATH_NS) return MathMLElement.prototype;
  if (ns !== HTML_NS) return Element.prototype;
  const C = tagClass[name]; if (C) return C.prototype;
  if (name.indexOf('-') > 0 || knownTags.has(name)) return HTMLElement.prototype;
  return HTMLUnknownElement.prototype;
}
function initElement(el, name, ns, doc) {
  el[S.type] = 1; el[S.parent] = null; el[S.doc] = doc; el[S.kids] = []; el[S.name] = name; el[S.ns] = ns; el[S.attrs] = [];
}
const validName = (n) => /^[A-Za-z_:][^\s"'>\/=\x00-\x1f]*$/.test(n);
// создать элемент; пользовательский элемент с известным определением конструируется сразу
function createElement(doc, name, ns, is, attrs, sync) {
  ns = ns === undefined ? HTML_NS : ns;
  const el = Object.create(protoFor(name, ns, doc)); initElement(el, name, ns, doc);
  if (attrs) for (const a of attrs) { el[S.attrs].push(a); if (a.n.length > 2 && a.n[0] === 'o' && a.n[1] === 'n') inlineHandler(el, a.n, a.v); }
  if (ns === HTML_NS && name.indexOf('-') > 0) {
    el[S.ce] = 'undefined';
    const d = ceDefs.get(name);
    if (d && sync !== false) upgrade(el, d);
    else if (d) ceQueueUpgrade(el);
  }
  return el;
}

// ---------- пользовательские элементы ----------
const ceDefs = new Map(), ceByCtor = new Map(), ceWaiters = new Map();
const CustomElementRegistry = iface('CustomElementRegistry', null);
function ceCall(el, name, args) { const f = el[name]; if (typeof f !== 'function') return; try { f.apply(el, args); } catch (e) { try { if (e && typeof e.stack === 'string') e.stack += '\n    in <' + el.localName + '>.' + name; } catch (_) {} report(e); } }
function upgrade(el, d) {
  if (el[S.ce] === 'custom' || el[S.ce] === 'failed') return;
  host.setProto(el, d.proto);
  el[S.ce] = 'precustomized';
  ceConstructing.push({ el, d });
  try { host.construct(d.ctor, el, []); el[S.ce] = 'custom'; }
  catch (e) { el[S.ce] = 'failed'; report(e); return; }
  finally { ceConstructing.pop(); }
  if (d.proto.attributeChangedCallback) for (const a of el[S.attrs].slice()) if (d.observed.indexOf(a.n) >= 0) ceCall(el, 'attributeChangedCallback', [a.n, null, a.v, null]);
  if (connected(el) && d.proto.connectedCallback) ceCall(el, 'connectedCallback', []);
}
const ceUpgradeQ = [];
function ceQueueUpgrade(el) { ceUpgradeQ.push(el); }
function connectedTree(n) {
  const visit = (x) => {
    if (x[S.type] !== 1) return;
    if (x[S.name] === 'script' && !x[S.started] && !parsing.active) scriptInserted(x);
    if (x[S.name] === 'link' && !x[S.started] && !parsing.active) linkInserted(x);
    if (x[S.ce] === 'undefined') { const d = ceDefs.get(x[S.name]); if (d) { upgrade(x, d); return; } }
    if (x[S.ce] === 'custom') ceCall(x, 'connectedCallback', []);
  };
  visit(n); walkShadow(n, visit);
}
function disconnectedTree(n) {
  const visit = (x) => { if (x[S.type] === 1 && x[S.ce] === 'custom') ceCall(x, 'disconnectedCallback', []); };
  visit(n); walkShadow(n, visit);
}
def(CustomElementRegistry.prototype, {
  define(name, ctor, opts) {
    name = String(name);
    if (typeof ctor !== 'function') throw new TypeError("Failed to execute 'define' on 'CustomElementRegistry': The provided value cannot be converted to a 'Function'.");
    if (!/^[a-z][a-z0-9._\-·À-￿]*-[a-z0-9._\-·À-￿]*$/.test(name)) throw domErr("Failed to execute 'define' on 'CustomElementRegistry': \"" + name + "\" is not a valid custom element name", 'SyntaxError');
    if (ceDefs.has(name)) throw domErr("Failed to execute 'define' on 'CustomElementRegistry': the name \"" + name + "\" has already been used with this registry", 'NotSupportedError');
    if (ceByCtor.has(ctor)) throw domErr("Failed to execute 'define' on 'CustomElementRegistry': this constructor has already been used with this registry", 'NotSupportedError');
    const proto = ctor.prototype;
    const obs = ctor.observedAttributes; const observed = obs ? Array.from(obs).map(String) : [];
    const d = { name, ctor, proto, observed, ext: opts && opts.extends };
    ceDefs.set(name, d); ceByCtor.set(ctor, d);
    const ups = []; walkShadow(document, x => { if (x[S.type] === 1 && x[S.name] === name && x[S.ce] === 'undefined') ups.push(x); });
    for (const x of ceUpgradeQ.splice(0)) if (x[S.name] === name && ups.indexOf(x) < 0) ups.push(x);
    for (const x of ups) upgrade(x, d);
    const w = ceWaiters.get(name); if (w) { ceWaiters.delete(name); w.resolve(ctor); }
  },
  get(name) { const d = ceDefs.get(String(name)); return d ? d.ctor : undefined; },
  getName(ctor) { const d = ceByCtor.get(ctor); return d ? d.name : null; },
  whenDefined(name) {
    name = String(name); const d = ceDefs.get(name); if (d) return Promise.resolve(d.ctor);
    let w = ceWaiters.get(name); if (!w) { let res; const p = new Promise(r => res = r); w = { p, resolve: res }; ceWaiters.set(name, w); } return w.p;
  },
  upgrade(root) { walkShadow(root, x => { if (x[S.type] === 1 && x[S.ce] === 'undefined') { const d = ceDefs.get(x[S.name]); if (d) upgrade(x, d); } }); },
});
const customElements = Object.create(CustomElementRegistry.prototype);

// ---------- теневое дерево и слоты ----------
const DocumentFragment = iface('DocumentFragment', Node, function DocumentFragment() { this[S.type] = 11; this[S.parent] = null; this[S.doc] = document; this[S.kids] = []; });
def(DocumentFragment.prototype, parentMixin);
def(DocumentFragment.prototype, { getElementById(id) { id = String(id); let r = null; walk(this, n => { if (n[S.type] === 1 && attrGet(n, 'id') === id) { r = n; return false; } }); return r; } });
const ShadowRoot = iface('ShadowRoot', DocumentFragment);
def(ShadowRoot.prototype, {
  get host() { return this[S.host]; }, get mode() { return this._mode; }, get delegatesFocus() { return this._delegates; }, get slotAssignment() { return this._slotAssign; },
  get innerHTML() { return serializeKids(this); }, set innerHTML(h) { for (const c of kidsOf(this).slice()) removeNode(c); insertNodes(this, parseFragment(String(h), this[S.host]), null); },
  get activeElement() { return null; }, get adoptedStyleSheets() { return this._sheets || []; }, set adoptedStyleSheets(v) { this._sheets = Array.from(v); },
  get styleSheets() { return []; }, elementFromPoint() { return null; }, getSelection() { return G.getSelection(); },
});
onProps(ShadowRoot.prototype, ['slotchange']);
function slotName(n) { return n[S.type] === 1 ? (attrGet(n, 'slot') || '') : ''; }
function slotAssigned(slot, flatten, elsOnly) {
  const root = rootOf(slot); const hostEl = root[S.host];
  let r = [];
  if (hostEl) { const nm = attrGet(slot, 'name') || ''; let first = null; walk(root, x => { if (x[S.name] === 'slot' && (attrGet(x, 'name') || '') === nm) { first = x; return false; } }); if (first === slot) r = kidsOf(hostEl).filter(c => (c[S.type] === 1 || c[S.type] === 3) && slotName(c) === nm); }
  if (flatten) { if (!r.length) r = kidsOf(slot).slice(); r = [].concat(...r.map(x => x[S.name] === 'slot' ? slotAssigned(x, true, false) : [x])); }
  return elsOnly ? r.filter(x => x[S.type] === 1) : r;
}
function assignedSlotOf(n) {
  const p = n[S.parent]; if (!p || !p[S.shadow]) return null;
  const nm = slotName(n); let r = null;
  walk(p[S.shadow], x => { if (x[S.name] === 'slot' && (attrGet(x, 'name') || '') === nm) { r = x; return false; } });
  return r && r[S.parent] !== undefined && (p[S.shadow]._mode === 'open') ? r : null;
}

// ---------- селекторы ----------
const selCache = new Map();
function compileSel(s) {
  s = String(s); let f = selCache.get(s); if (f) return f;
  const groups = parseSelectorList(s);
  f = (el, scope) => { for (const g of groups) if (matchComplex(el, g, g.length - 1, scope)) return true; return false; };
  if (selCache.size > 2000) selCache.clear();
  selCache.set(s, f); return f;
}
function selErr(s) { return domErr("Failed to execute 'querySelectorAll' on 'Document': '" + s + "' is not a valid selector.", 'SyntaxError'); }
function parseSelectorList(src) {
  let i = 0; const s = src;
  const ws = () => { while (i < s.length && /\s/.test(s[i])) i++; };
  const ident = () => { let r = ''; while (i < s.length) { const c = s[i]; if (c === '\\') { const m = /^[0-9a-fA-F]{1,6} ?/.exec(s.slice(i + 1)); if (m) { r += String.fromCodePoint(parseInt(m[0], 16)); i += 1 + m[0].length; } else { r += s[i + 1]; i += 2; } continue; } if (/[\w\- -￿]/.test(c)) { r += c; i++; } else break; } return r; };
  const str = () => { const q = s[i++]; let r = ''; while (i < s.length && s[i] !== q) { if (s[i] === '\\') { r += s[i + 1]; i += 2; continue; } r += s[i++]; } i++; return r; };
  function compound() {
    const c = { tag: null, ids: [], classes: [], attrs: [], pseudos: [] };
    let any = false;
    for (;;) {
      const ch = s[i];
      if (ch === '*') { i++; any = true; continue; }
      if (ch === '#') { i++; c.ids.push(ident()); any = true; continue; }
      if (ch === '.') { i++; c.classes.push(ident()); any = true; continue; }
      if (ch === '[') {
        i++; ws(); const name = ident().toLowerCase(); ws(); let op = null, val = null, ci = false;
        if (s[i] !== ']') { op = s[i] === '=' ? '=' : s.substr(i, 2); i += op.length; ws(); val = (s[i] === '"' || s[i] === "'") ? str() : ident(); ws(); if (/[iI]/.test(s[i] || '')) { ci = true; i++; ws(); } }
        if (s[i] !== ']') throw selErr(src); i++; c.attrs.push({ name, op, val, ci }); any = true; continue;
      }
      if (ch === ':') {
        i++; if (s[i] === ':') { i++; const pe = ident(); c.pseudos.push({ name: '::' + pe }); any = true; continue; }
        const name = ident().toLowerCase(); let arg = null;
        if (s[i] === '(') { i++; let depth = 1, st = i; while (i < s.length && depth) { if (s[i] === '(') depth++; else if (s[i] === ')') depth--; i++; } arg = s.slice(st, i - 1).trim(); }
        c.pseudos.push({ name, arg, sub: (name === 'not' || name === 'is' || name === 'where' || name === 'has' || name === 'matches') && arg !== null ? parseSelectorList(arg) : null, nth: /^nth-/.test(name) ? parseNth(arg) : null, of: /^nth-(last-)?child$/.test(name) && arg !== null && /\sof\s/i.test(arg) ? parseSelectorList(arg.slice(arg.search(/\sof\s/i) + 4)) : null });
        any = true; continue;
      }
      if (ch && /[\w\-\\ -￿]/.test(ch) && !any) { c.tag = ident().toLowerCase(); any = true; continue; }
      break;
    }
    if (!any) throw selErr(src);
    return c;
  }
  const groups = []; let cur = [];
  ws();
  for (;;) {
    if (s[i] === '>' || s[i] === '+' || s[i] === '~') { if (!cur.length) cur.push({ scope: true }); cur.push({ comb: s[i++] }); ws(); }
    cur.push(compound());
    const before = i; ws();
    if (i >= s.length) break;
    if (s[i] === ',') { i++; ws(); groups.push(cur); cur = []; continue; }
    if (s[i] === '>' || s[i] === '+' || s[i] === '~') { cur.push({ comb: s[i++] }); ws(); continue; }
    if (i > before) { cur.push({ comb: ' ' }); continue; }
    throw selErr(src);
  }
  groups.push(cur);
  return groups.map(g => { const out = []; for (let k = 0; k < g.length; k++) { if (g[k].comb) continue; out.push({ c: g[k], comb: k > 0 && g[k - 1].comb ? g[k - 1].comb : null }); } return out; });
}
function parseNth(a) {
  if (a === null) return null; let t = a.split(/\s+of\s+/)[0].trim().toLowerCase();
  if (t === 'odd') return [2, 1]; if (t === 'even') return [2, 0];
  const m = /^([+-]?\d*)n\s*(?:([+-])\s*(\d+))?$/.exec(t);
  if (m) { const A = m[1] === '' || m[1] === '+' ? 1 : m[1] === '-' ? -1 : parseInt(m[1], 10); return [A, m[2] ? (m[2] === '-' ? -1 : 1) * parseInt(m[3], 10) : 0]; }
  if (/^[+-]?\d+$/.test(t)) return [0, parseInt(t, 10)];
  throw selErr(a);
}
function nthOk(nth, idx) { const [A, B] = nth; if (A === 0) return idx === B; const n = (idx - B) / A; return n >= 0 && n === Math.floor(n); }
function elSiblings(el) { const p = el[S.parent]; return p ? p[S.kids].filter(x => x[S.type] === 1) : [el]; }
const FORM_TAGS = ['button', 'input', 'select', 'textarea', 'optgroup', 'option', 'fieldset'];
const CI_ATTRS = ['type', 'lang', 'dir', 'method', 'rel', 'target', 'align', 'valign', 'scope', 'shape', 'media', 'enctype', 'rules', 'frame', 'checked', 'disabled', 'readonly', 'selected', 'multiple', 'nowrap', 'defer'];
function matchCompound(el, c, scope) {
  if (c.scope) return el === scope;
  if (c.tag && c.tag !== '*' && el[S.name] !== c.tag && el[S.name].toLowerCase() !== c.tag) return false;
  for (const id of c.ids) if (attrGet(el, 'id') !== id) return false;
  for (const k of c.classes) if (!hasClass(el, k)) return false;
  for (const a of c.attrs) {
    let v = attrGet(el, a.name); if (v === null) return false; if (!a.op) continue;
    let w = a.val; if (a.ci || CI_ATTRS.indexOf(a.name) >= 0) { v = v.toLowerCase(); w = w.toLowerCase(); }
    switch (a.op) {
      case '=': if (v !== w) return false; break; case '~=': if (!w || v.split(/\s+/).indexOf(w) < 0) return false; break; case '|=': if (v !== w && !v.startsWith(w + '-')) return false; break;
      case '^=': if (!w || !v.startsWith(w)) return false; break; case '$=': if (!w || !v.endsWith(w)) return false; break; case '*=': if (!w || v.indexOf(w) < 0) return false; break;
      default: return false;
    }
  }
  for (const p of c.pseudos) if (!matchPseudo(el, p, scope)) return false;
  return true;
}
function matchPseudo(el, p, scope) {
  switch (p.name) {
    case 'not': return !p.sub.some(g => matchComplex(el, g, g.length - 1, scope));
    case 'is': case 'where': case 'matches': return p.sub.some(g => matchComplex(el, g, g.length - 1, scope));
    case 'has': return p.sub.some(g => { const gg = g[0].c.scope ? g : [{ c: { scope: true }, comb: null }, { c: g[0].c, comb: ' ' }].concat(g.slice(1)); return hasAny(el, gg[1].comb, n => matchComplex(n, gg, gg.length - 1, el)); });
    case 'scope': return el === scope || (scope && scope[S.type] !== 1 && el === document.documentElement);
    case 'root': return el === el[S.doc].documentElement;
    case 'first-child': return elSiblings(el)[0] === el;
    case 'last-child': { const s = elSiblings(el); return s[s.length - 1] === el; }
    case 'only-child': return elSiblings(el).length === 1;
    case 'first-of-type': return elSiblings(el).filter(x => x[S.name] === el[S.name])[0] === el;
    case 'last-of-type': { const s = elSiblings(el).filter(x => x[S.name] === el[S.name]); return s[s.length - 1] === el; }
    case 'only-of-type': return elSiblings(el).filter(x => x[S.name] === el[S.name]).length === 1;
    case 'nth-child': case 'nth-last-child': { let s = elSiblings(el); if (p.of) { if (!p.of.some(g => matchComplex(el, g, g.length - 1, scope))) return false; s = s.filter(x => p.of.some(g => matchComplex(x, g, g.length - 1, scope))); } const i = s.indexOf(el); return nthOk(p.nth, p.name === 'nth-child' ? i + 1 : s.length - i); }
    case 'nth-of-type': return nthOk(p.nth, elSiblings(el).filter(x => x[S.name] === el[S.name]).indexOf(el) + 1);
    case 'nth-last-of-type': { const s = elSiblings(el).filter(x => x[S.name] === el[S.name]); return nthOk(p.nth, s.length - s.indexOf(el)); }
    case 'empty': return !kidsOf(el).some(x => x[S.type] === 1 || (x[S.type] === 3 && x[S.data]));
    case 'defined': return el[S.ce] !== 'undefined' && el[S.ce] !== 'failed';
    case 'checked': return (el[S.name] === 'input' && /^(checkbox|radio)$/i.test(attrGet(el, 'type') || '') && !!el.checked) || (el[S.name] === 'option' && !!el.selected);
    case 'disabled': return FORM_TAGS.indexOf(el[S.name]) >= 0 && attrIdx(el, 'disabled') >= 0; case 'enabled': return FORM_TAGS.indexOf(el[S.name]) >= 0 && attrIdx(el, 'disabled') < 0;
    case 'link': case 'any-link': return (el[S.name] === 'a' || el[S.name] === 'area') && attrIdx(el, 'href') >= 0;
    case 'focus': case 'focus-visible': return document._active === el;
    case 'focus-within': return !!document._active && isAncestor(el, document._active);
    case 'host': return false;
    case 'hover': case 'active': case 'visited': case 'target': case 'fullscreen': case 'popover-open': case 'modal': case 'autofill': case 'placeholder-shown': case 'indeterminate': case 'invalid': case 'user-invalid': return false;
    case 'valid': case 'optional': return true; case 'required': return attrIdx(el, 'required') >= 0; case 'read-only': return attrIdx(el, 'readonly') >= 0; case 'read-write': return attrIdx(el, 'readonly') < 0;
    case 'lang': { const L = el.closest('[lang]'); const v = L ? L.getAttribute('lang').toLowerCase() : ''; const w = String(p.arg).trim().replace(/^["']|["']$/g, '').toLowerCase(); return v !== '' && (v === w || v.startsWith(w + '-')); }
    default:
      if (p.name.startsWith('::') || p.name.startsWith('-webkit-') || p.name.startsWith('-moz-')) return false;
      throw selErr(':' + p.name);
  }
}
// обход с выходом на первом подходящем: список всех потомков не собирается
function hasAny(el, rel, test) {
  const down = n => { for (const k of n[S.kids]) if (k[S.type] === 1 && (test(k) || down(k))) return true; return false; };
  if (rel !== '+' && rel !== '~') return down(el);
  const p = el[S.parent]; let after = false;
  if (p) for (const k of p[S.kids]) { if (k === el) { after = true; continue; } if (after && k[S.type] === 1 && (test(k) || down(k))) return true; }
  return false;
}
function matchComplex(el, g, k, scope) {
  if (!matchCompound(el, g[k].c, scope)) return false;
  if (k === 0) return true;
  const comb = g[k].comb;
  if (comb === '>') { const p = el[S.parent]; return !!p && (p[S.type] === 1 || g[k - 1].c.scope) && matchComplex(p, g, k - 1, scope); }
  if (comb === ' ') { for (let p = el[S.parent]; p && (p[S.type] === 1 || (g[k - 1].c.scope && p === scope)); p = p[S.parent]) if (matchComplex(p, g, k - 1, scope)) return true; return false; }
  if (comb === '+') { const p = sibEl(el, -1); return !!p && matchComplex(p, g, k - 1, scope); }
  if (comb === '~') { for (let p = sibEl(el, -1); p; p = sibEl(p, -1)) if (matchComplex(p, g, k - 1, scope)) return true; return false; }
  return false;
}

