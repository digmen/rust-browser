// ---------- HTML: в строку ----------
const rawTextEls = new Set(['style', 'script', 'xmp', 'iframe', 'noembed', 'noframes', 'plaintext', 'noscript']);
const escText = (s) => s.replace(/&/g, '&amp;').replace(/ /g, '&nbsp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const escAttr = (s) => s.replace(/&/g, '&amp;').replace(/ /g, '&nbsp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
function serialize(n) {
  const t = n[S.type];
  if (t === 3) { const p = n[S.parent]; return p && p[S.type] === 1 && rawTextEls.has(p[S.name]) ? n[S.data] : escText(n[S.data]); }
  if (t === 8) return '<!--' + n[S.data] + '-->';
  if (t === 10) return '<!DOCTYPE ' + n[S.name] + '>';
  if (t === 9 || t === 11) return serializeKids(n);
  let s = '<' + n[S.name];
  const live = n[S.name] === 'input' || n[S.name] === 'textarea';
  for (const a of n[S.attrs]) if (!(live && a.n === 'value')) s += ' ' + a.n + '="' + escAttr(a.v) + '"';
  if (live && n.value) s += ' value="' + escAttr(String(n.value)) + '"';
  if (n === focused()) s += ' data-focus=""';
  if (hoverSet.has(n)) s += ' data-hover=""';
  s += '>';
  if (n[S.ns] === HTML_NS && voidEls.has(n[S.name])) return s;
  s += serializeKids(n[S.name] === 'template' ? n.content : n);
  return s + '</' + n[S.name] + '>';
}
function serializeKids(n) { let s = ''; for (const c of kidsOf(n)) s += serialize(c); return s; }

// ---------- HTML: в дерево ----------
const headEls = new Set(['base', 'basefont', 'bgsound', 'link', 'meta', 'noframes', 'script', 'style', 'template', 'title', 'noscript']);
const closesP = new Set('address article aside blockquote center details dialog dir div dl fieldset figcaption figure footer form h1 h2 h3 h4 h5 h6 header hgroup hr main menu nav ol p pre section summary table ul listing plaintext xmp'.split(' '));
const scopeStop = new Set(['applet', 'caption', 'html', 'table', 'td', 'th', 'marquee', 'object', 'template']);
const parsing = { active: false };
// строитель дерева: стек открытых элементов, неявные html/head/body, самозакрывающиеся p/li/option, template, svg
function TreeBuilder(doc, ctx) {
  this.doc = doc; this.stack = []; this.frag = null; this.ctx = ctx;
  if (ctx) { this.frag = doc.createDocumentFragment(); this.root = this.frag; this.stack.push(this.frag); this.body = this.frag; this.head = this.frag; this.html = this.frag; }
}
TreeBuilder.prototype = {
  cur() { const t = this.stack[this.stack.length - 1]; return t[S.name] === 'template' ? t.content : t; },
  ensureHtml() { if (!this.html) { this.html = createElement(this.doc, 'html', HTML_NS, null, null); insertNodes(this.doc, [this.html], null, true); this.stack = [this.html]; } },
  ensureHead() { this.ensureHtml(); if (!this.head) { this.head = createElement(this.doc, 'head', HTML_NS); this.append(this.head, this.html); } },
  ensureBody() { this.ensureHead(); if (!this.body) { this.body = createElement(this.doc, 'body', HTML_NS); this.append(this.body, this.html); this.stack = [this.html, this.body]; } },
  append(n, parent) { const p = parent || this.cur(); const k = p[S.kids]; k.push(n); n[S.parent] = p; n[S.doc] = this.doc; if (n[S.kids] === undefined && n[S.type] === 1) n[S.kids] = []; bump(); if (!this.ctx && parsing.active && connected(p)) { queueMutation(p, 'childList', { addedNodes: [n], previousSibling: k[k.length - 2] || null, nextSibling: null }); if (n[S.type] === 1) connectedTree(n); } },
  inScope(name) { for (let i = this.stack.length - 1; i >= 0; i--) { const n = this.stack[i]; if (n[S.name] === name) return i; if (scopeStop.has(n[S.name]) || n === this.root) return -1; } return -1; },
  // область пункта списка: как обычная, но список (ul/ol) не даёт закрыть пункт снаружи (иначе вложенный li выталкивает внешний li вместе с соседним меню)
  inListItemScope(name) { for (let i = this.stack.length - 1; i >= 0; i--) { const n = this.stack[i]; if (n[S.name] === name) return i; if (scopeStop.has(n[S.name]) || n[S.name] === 'ul' || n[S.name] === 'ol' || n === this.root) return -1; } return -1; },
  popTo(i) { const out = this.stack.splice(i); return out; },
  text(t) {
    const top = this.stack[this.stack.length - 1];
    if (!this.ctx && !this.body && top && top !== this.head && this.head && this.stack.indexOf(this.head) >= 0) { this.appendText(t); return; }
    if (!this.ctx && !this.body) { if (/^[\t\n\f\r ]*$/.test(t)) { if (this.head && this.stack.indexOf(this.head) >= 0) this.appendText(t); return; } this.ensureBody(); }
    this.appendText(t);
  },
  appendText(t) { const p = this.cur(); const k = p[S.kids]; const last = k[k.length - 1]; if (last && last[S.type] === 3) { last[S.data] += t; bump(); return; } const n = Object.create(Text.prototype); n[S.type] = 3; n[S.parent] = null; n[S.doc] = this.doc; n[S.data] = t; this.append(n); },
  comment(t) { const n = Object.create(Comment.prototype); n[S.type] = 8; n[S.parent] = null; n[S.doc] = this.doc; n[S.data] = t; if (!this.ctx && !this.html) { insertNodes(this.doc, [n], null, true); return; } this.append(n); },
  start(name, attrs, selfClose) {
    const top = this.stack[this.stack.length - 1];
    const inForeign = top && top[S.ns] && top[S.ns] !== HTML_NS && !(top[S.ns] === SVG_NS && (top[S.name] === 'foreignObject' || top[S.name] === 'desc' || top[S.name] === 'title'));
    const al = []; for (let i = 0; i < attrs.length; i += 2) al.push({ n: attrs[i], v: attrs[i + 1], ns: null });
    if (!this.ctx) {
      if (name === 'html') { bump(); if (!this.html) { this.ensureHtml(); for (const a of al) this.html[S.attrs].push(a); } else for (const a of al) if (attrIdx(this.html, a.n) < 0) this.html[S.attrs].push(a); return null; }
      if (name === 'head') { if (!this.head) { this.ensureHtml(); this.head = createElement(this.doc, 'head', HTML_NS, null, al); this.append(this.head, this.html); this.stack = [this.html, this.head]; } return null; }
      if (name === 'body') { bump(); if (!this.body) { this.ensureHead(); this.body = createElement(this.doc, 'body', HTML_NS, null, al); this.append(this.body, this.html); this.stack = [this.html, this.body]; } else for (const a of al) if (attrIdx(this.body, a.n) < 0) this.body[S.attrs].push(a); return null; }
      if (!this.body) { if (headEls.has(name)) { this.ensureHead(); if (this.stack.indexOf(this.head) < 0) this.stack.push(this.head); } else this.ensureBody(); }
    }
    let ns = HTML_NS;
    if (inForeign) ns = top[S.ns];
    if (name === 'svg') ns = SVG_NS; else if (name === 'math') ns = MATH_NS;
    if (ns === SVG_NS) { name = svgTagFix.get(name) || name; for (const a of al) a.n = svgAttrFix.get(a.n) || a.n; }
    if (ns === HTML_NS) {
      if (closesP.has(name)) { const i = this.inScope('p'); if (i >= 0) this.popTo(i); }
      if (name === 'li') { const i = this.inListItemScope('li'); if (i >= 0) this.popTo(i); }
      if (name === 'dd' || name === 'dt') { let i = this.inScope('dd'); if (i < 0) i = this.inScope('dt'); if (i >= 0) this.popTo(i); }
      if (name === 'option' || name === 'optgroup') { const t2 = this.stack[this.stack.length - 1]; if (t2[S.name] === 'option') this.stack.pop(); }
      if (name === 'tr') { const i = this.inScope('tr'); if (i >= 0) this.popTo(i); }
      if (name === 'td' || name === 'th') { let i = this.inScope('td'); if (i < 0) i = this.inScope('th'); if (i >= 0) this.popTo(i); }
      if (name === 'a') { const i = this.inScope('a'); if (i >= 0) this.popTo(i); }
      if (/^h[1-6]$/.test(name)) { const t2 = this.stack[this.stack.length - 1]; if (/^h[1-6]$/.test(t2[S.name])) this.stack.pop(); }
    }
    const el = createElement(this.doc, name, ns, null, al, !this.ctx);
    if (this.ctx && el[S.name] === 'script') el[S.started] = true;
    if (!this.ctx && el[S.name] === 'script') el[S.parser] = true;
    this.append(el);
    if ((ns === HTML_NS && voidEls.has(name)) || (ns !== HTML_NS && selfClose)) return el;
    this.stack.push(el);
    return el;
  },
  end(name) {
    if (!this.ctx && (name === 'body' || name === 'html')) return null;
    if (!this.ctx && name === 'head') { const i = this.stack.indexOf(this.head); if (i >= 0) this.popTo(i); return null; }
    if (name === 'p' && this.inScope('p') < 0) { this.start('p', [], false); }
    for (let i = this.stack.length - 1; i >= 0; i--) {
      const n = this.stack[i]; if (n === this.root || n === this.html || n === this.body) return null;
      if (n[S.name] === name || (n[S.ns] !== HTML_NS && n[S.name].toLowerCase() === name)) { this.popTo(i); return n; }
      if (n[S.name] === 'template' && name !== 'template') return null;
    }
    return null;
  },
};
// разбор куска HTML для innerHTML: скрипты в нём не выполняются
function parseFragment(html, ctx) {
  const b = new TreeBuilder(ctx[S.doc] || document, ctx);
  if (ctx && ctx[S.ns] && ctx[S.ns] !== HTML_NS) { const holder = createElement(b.doc, ctx[S.name], ctx[S.ns]); insertNodes(b.frag, [holder], null, true); b.stack.push(holder); }
  const raw = ctx && rawTextEls.has(ctx[S.name]);
  if (raw) return [b.doc.createTextNode(html)];
  for (const t of host.parse(html)) {
    if (t[0] === 1) b.start(t[1], t[2], t[3]); else if (t[0] === 2) b.end(t[1]); else if (t[0] === 3) b.text(t[1]); else if (t[0] === 4) b.comment(t[1]);
  }
  let out = b.frag[S.kids].slice();
  if (ctx && ctx[S.ns] && ctx[S.ns] !== HTML_NS) out = kidsOf(out[0]).slice();
  for (const x of out) { if (x[S.parent]) x[S.parent][S.kids].splice(x[S.parent][S.kids].indexOf(x), 1); x[S.parent] = null; }
  bump();
  return out;
}

// ---------- документ ----------
const Document = iface('Document', Node, function Document() { const d = newDocument(); return d; });
const HTMLDocument = iface('HTMLDocument', Document);
const XMLDocument = iface('XMLDocument', Document);
function newDocument(isMain) {
  const d = mkNode(HTMLDocument.prototype, 9, null); d[S.doc] = d;
  hide(d, '_ready', 'complete'); hide(d, '_active', null); hide(d, '_cur', null); hide(d, '_title', null);
  return d;
}
let tmplDoc = null;
function templateDoc() { if (!tmplDoc) tmplDoc = newDocument(); return tmplDoc; }
def(Document.prototype, parentMixin);
onProps(Document.prototype, commonEvents.concat(['readystatechange', 'visibilitychange', 'pointerlockchange', 'freeze', 'resume']));
def(Document.prototype, {
  get documentElement() { for (const c of this[S.kids]) if (c[S.type] === 1) return c; return null; },
  get head() { const h = this.documentElement; if (!h) return null; for (const c of h[S.kids]) if (c[S.name] === 'head') return c; return null; },
  get body() { const h = this.documentElement; if (!h) return null; for (const c of h[S.kids]) if (c[S.name] === 'body' || c[S.name] === 'frameset') return c; return null; },
  set body(b) { const h = this.documentElement; const old = this.body; if (old) h.replaceChild(b, old); else h.appendChild(b); },
  get doctype() { for (const c of this[S.kids]) if (c[S.type] === 10) return c; return null; },
  get title() { const t = this.querySelector('title'); return t ? textOf(t).replace(/[\t\n\f\r ]+/g, ' ').trim() : ''; },
  set title(v) { let t = this.querySelector('title'); if (!t) { const h = this.head; if (!h) return; t = this.createElement('title'); h.appendChild(t); } t.textContent = v; },
  get readyState() { return this._ready; },
  get currentScript() { return this._cur; },
  get defaultView() { return this === document ? G : null; },
  get location() { return this === document ? location : null; }, set location(v) { if (this === document) location.href = v; },
  get URL() { return this === document ? PAGE.url : 'about:blank'; }, get documentURI() { return this.URL; },
  get domain() { return this === document ? location.hostname : ''; }, set domain(v) {},
  get referrer() { return ''; }, get cookie() { return this === document ? cookieGet() : ''; }, set cookie(v) { if (this === document) cookieSet(String(v)); },
  get lastModified() { const d = new Date(); return d.toISOString(); },
  get characterSet() { return 'UTF-8'; }, get charset() { return 'UTF-8'; }, get inputEncoding() { return 'UTF-8'; }, get contentType() { return 'text/html'; },
  get compatMode() { return this.doctype ? 'CSS1Compat' : 'BackCompat'; }, get designMode() { return 'off'; }, set designMode(v) {},
  get dir() { const h = this.documentElement; return h ? h.dir : ''; }, set dir(v) { const h = this.documentElement; if (h) h.dir = v; },
  get hidden() { return false; }, get visibilityState() { return 'visible'; }, get webkitHidden() { return false; }, get webkitVisibilityState() { return 'visible'; }, get prerendering() { return false; }, get wasDiscarded() { return false; },
  get activeElement() { return this._active || this.body; },
  get fullscreenElement() { return null; }, get fullscreenEnabled() { return true; }, get webkitFullscreenElement() { return null; }, get webkitIsFullScreen() { return false; }, get pictureInPictureElement() { return null; }, get pictureInPictureEnabled() { return true; }, get pointerLockElement() { return null; },
  exitFullscreen() { return Promise.resolve(); }, webkitExitFullscreen() {}, exitPictureInPicture() { return Promise.resolve(); }, exitPointerLock() {},
  get scrollingElement() { return this.documentElement; },
  get all() { if (!this._all) { const d = this; const c = Object.create(HTMLAllCollection.prototype); Object.defineProperty(c, 'length', { get() { return d.getElementsByTagName('*').length; } }); c.item = i => d.getElementsByTagName('*')[i] || null; c.namedItem = n => d.getElementById(n) || d.querySelector('[name="' + String(n).replace(/"/g, '') + '"]'); Object.defineProperty(this, '_all', { value: c, enumerable: false }); } return this._all; },
  get forms() { return this.getElementsByTagName('form'); }, get images() { return this.getElementsByTagName('img'); }, get links() { return mkList(HTMLCollection, Array.from(this.querySelectorAll('a[href],area[href]'))); },
  get scripts() { return this.getElementsByTagName('script'); }, get embeds() { return this.getElementsByTagName('embed'); }, get plugins() { return this.getElementsByTagName('embed'); }, get anchors() { return mkList(HTMLCollection, Array.from(this.querySelectorAll('a[name]'))); },
  get styleSheets() { return Object.assign([], { item(i) { return this[i] || null; } }); }, get adoptedStyleSheets() { return this._sheets || []; }, set adoptedStyleSheets(v) { this._sheets = Array.from(v); },
  get fonts() { return fontSet; }, get timeline() { return { currentTime: performance.now() }; },
  get implementation() { return domImpl; },
  get featurePolicy() { return { allowsFeature() { return true; }, features() { return []; }, allowedFeatures() { return []; } }; },
  get permissionsPolicy() { return this.featurePolicy; },
  getElementById(id) { id = String(id); let r = null; walk(this, n => { if (n[S.type] === 1 && attrGet(n, 'id') === id) { r = n; return false; } }); return r; },
  getElementsByName(nm) { return mkList(NodeList, Array.from(this.querySelectorAll('[name="' + String(nm).replace(/"/g, '\\"') + '"]'))); },
  createElement(name, opts) {
    name = String(name); if (!validName(name)) throw domErr("Failed to execute 'createElement' on 'Document': The tag name provided ('" + name + "') is not a valid name.", 'InvalidCharacterError');
    const is = opts && typeof opts === 'object' ? opts.is : null;
    return createElement(this, name.toLowerCase(), HTML_NS, is);
  },
  createElementNS(ns, qn) { qn = String(qn); const i = qn.indexOf(':'); const local = i >= 0 ? qn.slice(i + 1) : qn; ns = ns == null ? null : String(ns); return createElement(this, ns === HTML_NS ? local.toLowerCase() : local, ns); },
  createTextNode(t) { const n = mkNode(Text.prototype, 3, this); n[S.data] = String(t); return n; },
  createComment(t) { const n = mkNode(Comment.prototype, 8, this); n[S.data] = String(t); return n; },
  createCDATASection(t) { const n = mkNode(G.CDATASection.prototype, 4, this); n[S.data] = String(t); return n; },
  createProcessingInstruction(t, d) { const n = mkNode(ProcessingInstruction.prototype, 7, this); n[S.data] = String(d); n[S.name] = String(t); return n; },
  createDocumentFragment() { return mkNode(DocumentFragment.prototype, 11, this); },
  createAttribute(n) { const el = this.createElement('div'); el.setAttribute(n, ''); return el.getAttributeNode(n); },
  createEvent(t) {
    const m = { event: Event, events: Event, htmlevents: Event, customevent: CustomEvent, uievent: UIEvent, uievents: UIEvent, mouseevent: MouseEvent, mouseevents: MouseEvent, keyboardevent: G.KeyboardEvent, messageevent: MessageEvent, focusevent: G.FocusEvent, touchevent: G.TouchEvent, errorevent: G.ErrorEvent, popstateevent: G.PopStateEvent, hashchangeevent: G.HashChangeEvent };
    const C = m[String(t).toLowerCase()]; if (!C) throw domErr("Failed to execute 'createEvent' on 'Document': The provided event type ('" + t + "') is invalid.", 'NotSupportedError');
    const e = Object.create(C.prototype); initEvent(e, '', {}); return e;
  },
  createRange() { return new Range(); },
  createTreeWalker(root, what, filter) { return new TreeWalker(root, what, filter); },
  createNodeIterator(root, what, filter) { return new NodeIterator(root, what, filter); },
  importNode(n, deep) { return cloneNode(n, !!deep, this); },
  adoptNode(n) { if (n[S.parent]) removeNode(n); adopt(n, this); return n; },
  hasFocus() { return true; },
  elementFromPoint() { return null; }, elementsFromPoint() { return []; }, caretRangeFromPoint() { return null; },
  getSelection() { return G.getSelection(); },
  execCommand() { return false; }, queryCommandSupported() { return false; }, queryCommandEnabled() { return false; },
  open() { return this; }, close() {}, write(...a) { docWrite(this, a.join('')); }, writeln(...a) { docWrite(this, a.join('') + '\n'); },
  hasStorageAccess() { return Promise.resolve(true); }, requestStorageAccess() { return Promise.resolve(); },
  startViewTransition(cb) { const p = Promise.resolve().then(() => cb && cb()); return { finished: p, ready: p, updateCallbackDone: p, skipTransition() {} }; },
});
const fontSet = Object.assign(Object.create(EventTarget.prototype), { ready: Promise.resolve(), status: 'loaded', check() { return true; }, load() { return Promise.resolve([]); }, add() {}, delete() {}, clear() {}, forEach() {}, size: 0 });
fontSet.ready = Promise.resolve(fontSet);
G.FontFace = setName(function FontFace(family, src, d) { this.family = family; this.status = 'unloaded'; this.loaded = Promise.resolve(this); this.load = () => Promise.resolve(this); }, 'FontFace');
const DOMImplementation = iface('DOMImplementation', null);
const domImpl = Object.create(DOMImplementation.prototype);
def(DOMImplementation.prototype, {
  createHTMLDocument(title) { const d = newDocument(); const b = new TreeBuilder(d, null); b.ensureBody(); if (title !== undefined) { const t = createElement(d, 'title', HTML_NS); t.textContent = title; b.head.appendChild(t); } return d; },
  createDocument() { const d = newDocument(); return d; }, createDocumentType(n, p, s) { const t = mkNode(DocumentType.prototype, 10, document); t[S.name] = n; t._pub = p; t._sys = s; return t; }, hasFeature() { return true; },
});
function docWrite(doc, html) { if (doc !== document) return; const tgt = document._cur && document._cur[S.parent] || document.body || document.documentElement; for (const n of parseFragment(html, tgt[S.type] === 1 ? tgt : document.body)) insertNodes(tgt, [n], document._cur ? document._cur.nextSibling : null); }

// ---------- обход дерева ----------
const NodeFilter = { FILTER_ACCEPT: 1, FILTER_REJECT: 2, FILTER_SKIP: 3, SHOW_ALL: 0xFFFFFFFF, SHOW_ELEMENT: 1, SHOW_ATTRIBUTE: 2, SHOW_TEXT: 4, SHOW_CDATA_SECTION: 8, SHOW_PROCESSING_INSTRUCTION: 64, SHOW_COMMENT: 128, SHOW_DOCUMENT: 256, SHOW_DOCUMENT_TYPE: 512, SHOW_DOCUMENT_FRAGMENT: 1024 };
hide(G, 'NodeFilter', NodeFilter);
function accept(w, n) { if (!((w.whatToShow >>> 0) & (1 << (n[S.type] - 1)))) return 3; const f = w.filter; if (!f) return 1; return typeof f === 'function' ? f(n) : f.acceptNode(n); }
const TreeWalker = iface('TreeWalker', null, function TreeWalker(root, what, filter) { this.root = root; this.whatToShow = what === undefined ? 0xFFFFFFFF : what; this.filter = filter || null; this.currentNode = root; });
def(TreeWalker.prototype, {
  _next(n) { if (n[S.kids] && n[S.kids].length) return n[S.kids][0]; for (; n && n !== this.root; n = n[S.parent]) { const s = n.nextSibling; if (s) return s; } return null; },
  _prev(n) { if (n === this.root) return null; const s = n.previousSibling; if (!s) return n[S.parent]; let x = s; while (x[S.kids] && x[S.kids].length) x = x[S.kids][x[S.kids].length - 1]; return x; },
  nextNode() { let n = this.currentNode; while ((n = this._next(n))) { if (!isAncestor(this.root, n)) return null; const a = accept(this, n); if (a === 1) { this.currentNode = n; return n; } } return null; },
  previousNode() { let n = this.currentNode; while ((n = this._prev(n))) { if (accept(this, n) === 1) { this.currentNode = n; return n; } if (n === this.root) return null; } return null; },
  parentNode() { for (let n = this.currentNode; n && n !== this.root;) { n = n[S.parent]; if (n && accept(this, n) === 1) { this.currentNode = n; return n; } } return null; },
  firstChild() { for (const c of kidsOf(this.currentNode)) if (accept(this, c) === 1) { this.currentNode = c; return c; } return null; },
  lastChild() { const k = kidsOf(this.currentNode); for (let i = k.length - 1; i >= 0; i--) if (accept(this, k[i]) === 1) { this.currentNode = k[i]; return k[i]; } return null; },
  nextSibling() { for (let n = this.currentNode.nextSibling; n; n = n.nextSibling) if (accept(this, n) === 1) { this.currentNode = n; return n; } return null; },
  previousSibling() { for (let n = this.currentNode.previousSibling; n; n = n.previousSibling) if (accept(this, n) === 1) { this.currentNode = n; return n; } return null; },
});
const NodeIterator = iface('NodeIterator', null, function NodeIterator(root, what, filter) { this.root = root; this.whatToShow = what === undefined ? 0xFFFFFFFF : what; this.filter = filter || null; this._w = new TreeWalker(root, what, filter); this._first = true; this.referenceNode = root; });
def(NodeIterator.prototype, {
  nextNode() { if (this._first) { this._first = false; if (accept(this, this.root) === 1) return this.root; } const n = this._w.nextNode(); if (n) this.referenceNode = n; return n; },
  previousNode() { return this._w.previousNode(); }, detach() {},
});
const Range = iface('Range', null, function Range() { this.startContainer = document; this.startOffset = 0; this.endContainer = document; this.endOffset = 0; this.collapsed = true; this.commonAncestorContainer = document; });
def(Range.prototype, {
  setStart(n, o) { this.startContainer = n; this.startOffset = o; }, setEnd(n, o) { this.endContainer = n; this.endOffset = o; this.collapsed = false; },
  setStartBefore(n) {}, setStartAfter(n) {}, setEndBefore(n) {}, setEndAfter(n) {}, collapse() { this.collapsed = true; },
  selectNode(n) { this.startContainer = this.endContainer = n[S.parent]; }, selectNodeContents(n) { this.startContainer = this.endContainer = n; this.startOffset = 0; this.endOffset = kidsOf(n).length; },
  createContextualFragment(h) { const f = document.createDocumentFragment(); const ctx = this.startContainer && this.startContainer[S.type] === 1 ? this.startContainer : document.body; insertNodes(f, parseFragment(String(h), ctx), null, true); walk(f, n => { if (n[S.name] === 'script') n[S.started] = false; }); return f; },
  deleteContents() {}, extractContents() { return document.createDocumentFragment(); }, cloneContents() { return document.createDocumentFragment(); }, insertNode(n) { const c = this.startContainer; if (c && c[S.kids]) insertNodes(c, [n], c[S.kids][this.startOffset] || null); },
  surroundContents() {}, cloneRange() { const r = new Range(); Object.assign(r, this); return r; }, detach() {}, getBoundingClientRect() { return mkRect(0, 0, 0, 0); }, getClientRects() { return []; }, toString() { return ''; },
  compareBoundaryPoints() { return 0; }, comparePoint() { return 0; }, isPointInRange() { return false; }, intersectsNode() { return false; },
});
Range.START_TO_START = 0; Range.START_TO_END = 1; Range.END_TO_END = 2; Range.END_TO_START = 3;
iface('StaticRange', null, function StaticRange(o) { Object.assign(this, o); });
const Selection = iface('Selection', null);
const selection = Object.assign(Object.create(Selection.prototype), { anchorNode: null, anchorOffset: 0, focusNode: null, focusOffset: 0, isCollapsed: true, rangeCount: 0, type: 'None',
  getRangeAt() { throw domErr("Failed to execute 'getRangeAt' on 'Selection': 0 is not a valid index.", 'IndexSizeError'); }, addRange() {}, removeAllRanges() {}, removeRange() {}, empty() {}, collapse() {}, collapseToStart() {}, collapseToEnd() {},
  extend() {}, selectAllChildren() {}, setBaseAndExtent() {}, deleteFromDocument() {}, containsNode() { return false; }, toString() { return ''; }, modify() {} });
G.getSelection = () => selection;

// ---------- наблюдатель изменений ----------
const MutationObserver = iface('MutationObserver', null, function MutationObserver(cb) {
  if (typeof cb !== 'function') throw new TypeError("Failed to construct 'MutationObserver': parameter 1 is not of type 'Function'.");
  hide(this, '_cb', cb); hide(this, '_q', []); hide(this, '_nodes', []);
});
const MutationRecord = iface('MutationRecord', null);
let moPending = false; const moActive = new Set();
def(MutationObserver.prototype, {
  observe(target, o) {
    o = Object.assign({}, o || {});
    if (o.attributeOldValue || o.attributeFilter) o.attributes = o.attributes !== false;
    if (o.characterDataOldValue) o.characterData = o.characterData !== false;
    if (!o.childList && !o.attributes && !o.characterData) throw new TypeError("Failed to execute 'observe' on 'MutationObserver': The options object must set at least one of 'attributes', 'characterData', or 'childList' to true.");
    let regs = target[S.mo]; if (!regs) { regs = []; hide(target, S.mo, regs); }
    const old = regs.find(r => r.obs === this); if (old) old.o = o; else { regs.push({ obs: this, o }); this._nodes.push(target); }
  },
  disconnect() { for (const n of this._nodes) { const r = n[S.mo]; if (r) { const i = r.findIndex(x => x.obs === this); if (i >= 0) r.splice(i, 1); } } this._nodes = []; this._q = []; },
  takeRecords() { const q = this._q; this._q = []; return q; },
});
function queueMutation(target, type, info) {
  if (!target) return;
  for (let n = target; n; n = n[S.parent] || (n[S.type] === 11 && n[S.host] ? null : null)) {
    const regs = n[S.mo];
    if (regs) for (const r of regs) {
      const o = r.o;
      if (n !== target && !o.subtree) continue;
      if (type === 'childList' && !o.childList) continue;
      if (type === 'attributes' && (!o.attributes || (o.attributeFilter && o.attributeFilter.indexOf(info.attributeName) < 0))) continue;
      if (type === 'characterData' && !o.characterData) continue;
      const rec = Object.create(MutationRecord.prototype);
      Object.assign(rec, { type, target, addedNodes: mkList(NodeList, info.addedNodes || []), removedNodes: mkList(NodeList, info.removedNodes || []), previousSibling: info.previousSibling || null, nextSibling: info.nextSibling || null,
        attributeName: info.attributeName || null, attributeNamespace: null, oldValue: (type === 'attributes' && o.attributeOldValue) || (type === 'characterData' && o.characterDataOldValue) ? info.oldValue : null });
      r.obs._q.push(rec); moActive.add(r.obs);
      if (!moPending) { moPending = true; queueMicrotask(deliverMutations); }
    }
  }
}
function deliverMutations() {
  moPending = false;
  const list = Array.from(moActive); moActive.clear();
  for (const o of list) { const q = o.takeRecords(); if (q.length) try { o._cb.call(o, q, o); } catch (e) { report(e); } }
}

// ---------- наблюдатели размеров и видимости ----------
// Порядок как у браузера на каждом кадре: обратные вызовы requestAnimationFrame -> ResizeObserver -> IntersectionObserver,
// всё это одной задачей «конец кадра» (после всех rAF этого кадра). Раскладки в движке нет: размеры и видимость оценочные.
const afterFrame = G.__afterFrame; delete G.__afterFrame;
const postTask = G.setImmediate; // задачи без зажима по времени (MessageChannel); у страницы setImmediate убирается в host.load, как в браузере
let feT = 0;
function feKick() { if (!feT) feT = afterFrame(frameEnd); }
function frameEnd() { feT = 0; roRun(); ioRun(); }
const roLive = new Set();
const ResizeObserver = iface('ResizeObserver', null, function ResizeObserver(cb) {
  if (arguments.length < 1) throw new TypeError("Failed to construct 'ResizeObserver': 1 argument required, but only 0 present.");
  if (typeof cb !== 'function') throw new TypeError("Failed to construct 'ResizeObserver': The callback provided as parameter 1 is not a function.");
  hide(this, '_cb', cb); hide(this, '_t', []); hide(this, '_last', new Map());
});
function roEntry(t, w) {
  const e = Object.create(G.ResizeObserverEntry.prototype); const sz = Object.freeze([Object.freeze({ inlineSize: w, blockSize: 0 })]);
  hide(e, '_c', { target: t, contentRect: mkRect(0, 0, w, 0), borderBoxSize: sz, contentBoxSize: sz, devicePixelContentBoxSize: sz }); return e;
}
function roRun() {
  for (const o of Array.from(roLive)) {
    const ch = [];
    for (const t of o._t) { const w = estW(t); if (o._last.get(t) !== w) { o._last.set(t, w); ch.push(roEntry(t, w)); } }
    if (ch.length) try { o._cb.call(o, ch, o); } catch (e) { report(e); }
  }
}
def(ResizeObserver.prototype, {
  observe(t, o) {
    if (arguments.length < 1) throw new TypeError("Failed to execute 'observe' on 'ResizeObserver': 1 argument required, but only 0 present.");
    if (!(t instanceof Element)) throw new TypeError("Failed to execute 'observe' on 'ResizeObserver': parameter 1 is not of type 'Element'.");
    if (this._t.indexOf(t) >= 0) return; this._t.push(t); roLive.add(this); feKick();
  },
  unobserve(t) { const i = this._t.indexOf(t); if (i >= 0) { this._t.splice(i, 1); this._last.delete(t); } if (!this._t.length) roLive.delete(this); },
  disconnect() { this._t = []; this._last.clear(); roLive.delete(this); },
});
const IntersectionObserver = iface('IntersectionObserver', null, function IntersectionObserver(cb, o) {
  if (typeof cb !== 'function') throw new TypeError("Failed to construct 'IntersectionObserver': The callback provided as parameter 1 is not a function.");
  hide(this, '_cb', cb); hide(this, '_t', []); hide(this, '_q', []); this.root = (o && o.root) || null; this.rootMargin = (o && o.rootMargin) || '0px 0px 0px 0px'; this.thresholds = [].concat((o && o.threshold) || 0);
});
// раскладки в движке нет: картинку на видимом месте считаем попавшей в окно (ленивые превью), остальное — нет
// (бесконечная подгрузка не запускается сама). Состояние пересматривается, пока за целью следят, как в браузере.
const ioLive = new Set(); let ioPoll = 0;
function ioVis(t) { return t.localName === 'img' ? estW(t) : 0; }
function ioEntry(t, w) { const r = mkRect(0, 0, w, w ? 1 : 0); const e = Object.create(G.IntersectionObserverEntry.prototype); hide(e, '_i', w > 0); return Object.assign(e, { target: t, time: performance.now(), rootBounds: mkRect(0, 0, G.innerWidth, G.innerHeight), boundingClientRect: r, intersectionRect: r, isVisible: w > 0 }); }
function ioRun() {
  for (const o of Array.from(ioLive)) {
    for (const t of o._t) { const w = ioVis(t); const was = o._s.get(t); if (was === undefined || (was > 0) !== (w > 0)) { o._s.set(t, w); o._q.push(ioEntry(t, w)); } }
    const ch = o._q; o._q = [];
    if (ch.length) try { o._cb.call(o, ch, o); } catch (e) { report(e); }
    if (!o._t.length) ioLive.delete(o);
  }
  if (!ioPoll && ioLive.size && [...ioLive].some(o => o._t.some(t => t.localName === 'img'))) ioPoll = setTimeout(() => { ioPoll = 0; feKick(); }, 100);
}
def(IntersectionObserver.prototype, {
  observe(t) { if (!(t instanceof Element)) throw new TypeError("Failed to execute 'observe' on 'IntersectionObserver': parameter 1 is not of type 'Element'."); if (!this._s) hide(this, '_s', new Map()); if (this._t.indexOf(t) >= 0) return; this._t.push(t); this._s.delete(t); ioLive.add(this); feKick(); },
  unobserve(t) { const i = this._t.indexOf(t); if (i >= 0) this._t.splice(i, 1); if (this._s) this._s.delete(t); }, disconnect() { this._t = []; this._q = []; if (this._s) this._s.clear(); ioLive.delete(this); }, takeRecords() { const q = this._q; this._q = []; return q; },
});
iface('IntersectionObserverEntry', null); iface('ResizeObserverEntry', null);
for (const k of ['target', 'contentRect', 'borderBoxSize', 'contentBoxSize', 'devicePixelContentBoxSize']) Object.defineProperty(G.ResizeObserverEntry.prototype, k, { get() { return this._c[k]; }, enumerable: true, configurable: true });
// по этим полям в прототипе страницы узнают «настоящий» IntersectionObserver и не ставят свою замену
Object.defineProperty(G.IntersectionObserverEntry.prototype, 'isIntersecting', { get() { return this._i; }, configurable: true });
Object.defineProperty(G.IntersectionObserverEntry.prototype, 'intersectionRatio', { get() { return this._i ? 1 : 0; }, configurable: true });
iface('ReportingObserver', null, function ReportingObserver() {}); G.ReportingObserver.prototype.observe = function () {}; G.ReportingObserver.prototype.disconnect = function () {};

// ---------- стили страницы ----------
const CSSStyleSheet = iface('CSSStyleSheet', null, function CSSStyleSheet(o) { this.cssRules = []; this.rules = this.cssRules; this.disabled = false; this.media = { mediaText: (o && o.media) || '', length: 0 }; this.ownerNode = null; this.href = null; this.type = 'text/css'; });
def(CSSStyleSheet.prototype, {
  insertRule(r, i) { i = i || 0; this.cssRules.splice(i, 0, { cssText: String(r), type: 1, selectorText: String(r).split('{')[0].trim(), style: mkStyle(null) }); return i; },
  deleteRule(i) { this.cssRules.splice(i, 1); }, addRule(s, b, i) { return this.insertRule(s + '{' + b + '}', i); }, removeRule(i) { this.deleteRule(i || 0); },
  replace(t) { this.replaceSync(t); return Promise.resolve(this); }, replaceSync(t) { this.cssRules.length = 0; this._text = String(t); },
});
iface('CSSRule', null); iface('CSSStyleRule', G.CSSRule); iface('CSSMediaRule', G.CSSRule); iface('CSSKeyframesRule', G.CSSRule); iface('StyleSheet', null); iface('MediaList', null);
G.getComputedStyle = function getComputedStyle(el, pseudo) {
  if (!(el instanceof Element)) throw new TypeError("Failed to execute 'getComputedStyle' on 'Window': parameter 1 is not of type 'Element'.");
  const s = mkStyle(null); const inl = el[S.style] || mkStyle(el); inl._m.forEach((v, k) => s._m.set(k, v));
  if (!s._m.has('display')) s._m.set('display', { v: el[S.name] === 'none' || attrIdx(el, 'hidden') >= 0 ? 'none' : /^(div|p|section|article|header|footer|main|nav|ul|ol|li|form|h[1-6]|body|html)$/.test(el[S.name]) ? 'block' : 'inline', pr: '' });
  s.setProperty = s.removeProperty = function () { throw domErr("Failed to execute 'setProperty' on 'CSSStyleDeclaration': These styles are computed, and therefore the 'x' property is read-only.", 'NoModificationAllowedError'); };
  return s;
};
const CSS = { supports(a, b) { return true; }, escape(s) { s = String(s); return s.replace(/^-?\d|[^\w\-\u0080-￿]/g, (c, i) => /\d/.test(c) && i <= 1 ? '\\3' + c.slice(-1) + ' ' : '\\' + c); }, registerProperty() {}, highlights: new Map(),
  px: (v) => ({ value: v, unit: 'px', toString() { return v + 'px'; } }), number: (v) => ({ value: v, unit: 'number' }), percent: (v) => ({ value: v, unit: 'percent' }) };
hide(G, 'CSS', CSS);
G.matchMedia = function matchMedia(q) {
  q = String(q); const W = G.innerWidth, H = G.innerHeight;
  const one = (p) => {
    p = p.trim().toLowerCase().replace(/^only\s+/, ''); if (!p || p === 'all' || p === 'screen') return true; if (p === 'print') return false;
    let m = /^not\s+(.*)$/.exec(p); if (m) return !one(m[1]);
    const parts = p.split(/\s+and\s+/); if (parts.length > 1) return parts.every(one);
    m = /^\(\s*([a-z\-]+)\s*(?::\s*([^)]+))?\)$/.exec(p); if (!m) return false;
    const f = m[1], v = (m[2] || '').trim(); const px = parseFloat(v);
    switch (f) {
      case 'min-width': return W >= px; case 'max-width': return W <= px; case 'min-height': return H >= px; case 'max-height': return H <= px;
      case 'prefers-color-scheme': return v === 'light'; case 'prefers-reduced-motion': return v === 'no-preference'; case 'prefers-contrast': return v === 'no-preference'; case 'forced-colors': return v === 'none';
      case 'hover': case 'any-hover': return !v || v === 'hover'; case 'pointer': case 'any-pointer': return !v || v === 'fine';
      case 'orientation': return v === (W >= H ? 'landscape' : 'portrait'); case 'display-mode': return v === 'browser';
      case 'min-resolution': case '-webkit-min-device-pixel-ratio': return parseFloat(v) <= 1; case 'max-resolution': case '-webkit-max-device-pixel-ratio': return parseFloat(v) >= 1;
      case 'color': return true; case 'dynamic-range': case 'video-dynamic-range': return v === 'standard';
      default: return false;
    }
  };
  const mq = Object.create(MediaQueryList.prototype); mq.media = q; mq.matches = q.split(',').some(one); mq.onchange = null; return mq;
};
const MediaQueryList = iface('MediaQueryList', EventTarget);
def(MediaQueryList.prototype, { addListener(f) { this.addEventListener('change', f); }, removeListener(f) { this.removeEventListener('change', f); } });

// ---------- адреса ----------
const special = { 'http:': 80, 'https:': 443, 'ws:': 80, 'wss:': 443, 'ftp:': 21, 'file:': null };
function pctEnc(s, set) { let r = ''; for (const ch of s) { const c = ch.codePointAt(0); if (c > 0x7e || c < 0x21 || set.indexOf(ch) >= 0) r += encodeURIComponent(ch).replace(/%25/g, (m) => m); else r += ch; } return r; }
function removeDots(path) { const out = []; const segs = path.split('/'); for (let i = 0; i < segs.length; i++) { const s = segs[i]; if (s === '..' || s.toLowerCase() === '%2e%2e') { if (out.length > 1) out.pop(); if (i === segs.length - 1) out.push(''); } else if (s === '.' || s.toLowerCase() === '%2e') { if (i === segs.length - 1) out.push(''); } else out.push(s); } let r = out.join('/'); if (!r.startsWith('/')) r = '/' + r; return r; }
function parseURL(input, base) {
  let s = String(input).replace(/^[\x00-\x20]+|[\x00-\x20]+$/g, '').replace(/[\t\n\r]/g, '');
  let m = /^([a-zA-Z][a-zA-Z0-9+\-.]*):(.*)$/.exec(s);
  let u;
  if (m) {
    const scheme = m[1].toLowerCase() + ':'; let rest = m[2];
    if (scheme in special) {
      if (base && base.protocol === scheme && !rest.startsWith('/') && !rest.startsWith('\\')) return parseURL(rest, base);
      rest = rest.replace(/\\/g, '/');
      // file:///путь — хоста нет: снимаем ровно два слеша, а не все (иначе «private» стал бы хостом)
      if (scheme === 'file:') rest = rest.startsWith('//') ? rest.slice(2) : rest; else rest = rest.replace(/^\/*/, '');
      u = { protocol: scheme, username: '', password: '', hostname: '', port: '', pathname: '/', search: '', hash: '' };
      let hi = rest.search(/[\/?#]/); if (hi < 0) hi = rest.length;
      let auth = rest.slice(0, hi); rest = rest.slice(hi);
      const at = auth.lastIndexOf('@'); if (at >= 0) { const cred = auth.slice(0, at); auth = auth.slice(at + 1); const ci = cred.indexOf(':'); u.username = pctEnc(ci >= 0 ? cred.slice(0, ci) : cred, ' "#<>?`{}/:;=@[\\]^|'); u.password = ci >= 0 ? pctEnc(cred.slice(ci + 1), ' "#<>?`{}/:;=@[\\]^|') : ''; }
      const pm = /^(\[[^\]]*\]|[^:]*)(?::(\d*))?$/.exec(auth); if (!pm) throw new TypeError("Failed to construct 'URL': Invalid URL");
      u.hostname = pm[1].toLowerCase(); u.port = pm[2] && +pm[2] !== special[scheme] ? String(+pm[2]) : '';
      if (!u.hostname && scheme !== 'file:') throw new TypeError("Failed to construct 'URL': Invalid URL");
      if (/[\s<>^|%]/.test(u.hostname) && !/%[0-9a-f]{2}/i.test(u.hostname)) throw new TypeError("Failed to construct 'URL': Invalid URL");
      splitTail(u, rest, true);
      return u;
    }
    u = { protocol: scheme, username: '', password: '', hostname: '', port: '', pathname: '', search: '', hash: '', opaque: true };
    if (rest.startsWith('//')) { rest = rest.slice(2); let hi = rest.search(/[\/?#]/); if (hi < 0) hi = rest.length; u.hostname = rest.slice(0, hi); rest = rest.slice(hi); u.opaque = false; u.hasHost = true; }
    splitTail(u, rest, false);
    return u;
  }
  if (!base) throw new TypeError("Failed to construct 'URL': Invalid URL");
  if (base.opaque && !s.startsWith('#')) throw new TypeError("Failed to construct 'URL': Invalid URL");
  u = Object.assign({}, base); u.hash = '';
  const isSp = base.protocol in special;
  if (isSp) s = s.replace(/\\/g, '/');
  if (s.startsWith('//')) return parseURL(base.protocol + s, null);
  if (s.startsWith('/')) { splitTail(u, s, isSp); return u; }
  if (s.startsWith('?')) { u.search = ''; splitTail(u, base.pathname + s, isSp, true); return u; }
  if (s.startsWith('#')) { u.search = base.search; u.hash = s.length > 1 ? '#' + pctEnc(s.slice(1), ' "<>`') : ''; return u; }
  if (s === '') { u.search = base.search; return u; }
  const dir = base.pathname.slice(0, base.pathname.lastIndexOf('/') + 1);
  splitTail(u, dir + s, isSp);
  return u;
}
function splitTail(u, rest, sp, keepPath) {
  let h = rest.indexOf('#'); let hash = ''; if (h >= 0) { hash = rest.slice(h); rest = rest.slice(0, h); }
  let q = rest.indexOf('?'); let search = ''; if (q >= 0) { search = rest.slice(q); rest = rest.slice(0, q); }
  u.pathname = sp ? removeDots(pctEnc(rest || '/', ' "<>`#?{}')) : pctEnc(rest, ' "<>`#?{}');
  u.search = search.length > 1 ? '?' + pctEnc(search.slice(1), sp ? ' "#<>\'' : ' "#<>') : '';
  u.hash = hash.length > 1 ? '#' + pctEnc(hash.slice(1), ' "<>`') : '';
}
function urlHref(u) {
  const host = u.hostname + (u.port ? ':' + u.port : '');
  if (u.opaque) return u.protocol + u.pathname + u.search + u.hash;
  const cred = u.username ? u.username + (u.password ? ':' + u.password : '') + '@' : '';
  return u.protocol + ((u.protocol in special) || u.hasHost ? '//' : '') + cred + host + u.pathname + u.search + u.hash;
}
const URLp = iface('URL', null, function URL(url, base) {
  if (arguments.length === 0) throw new TypeError("Failed to construct 'URL': 1 argument required, but only 0 present.");
  let b = null; if (base !== undefined) b = parseURL(base instanceof URLp ? base.href : base, null);
  hide(this, '_u', parseURL(url instanceof URLp ? url.href : url, b)); hide(this, '_sp', null);
});
const urlField = (k, set) => ({ get() { return this._u[k]; }, set(v) { set(this._u, String(v)); if (this._sp) this._sp._load(this._u.search); }, enumerable: true, configurable: true });
{ const d = {};
  Object.defineProperty(d, 'href', { get() { return urlHref(this._u); }, set(v) { this._u = parseURL(v, null); if (this._sp) this._sp._load(this._u.search); }, enumerable: true, configurable: true });
  Object.defineProperty(d, 'origin', { get() { const u = this._u; return u.protocol in special && u.protocol !== 'file:' ? u.protocol + '//' + u.hostname + (u.port ? ':' + u.port : '') : u.protocol === 'blob:' ? (() => { try { return new URLp(u.pathname).origin; } catch (e) { return 'null'; } })() : 'null'; }, enumerable: true, configurable: true });
  Object.defineProperty(d, 'protocol', urlField('protocol', (u, v) => { const m = /^([a-zA-Z][a-zA-Z0-9+\-.]*)/.exec(v); if (m && ((m[1].toLowerCase() + ':') in special) === (u.protocol in special)) u.protocol = m[1].toLowerCase() + ':'; }));
  Object.defineProperty(d, 'host', { get() { return this._u.hostname + (this._u.port ? ':' + this._u.port : ''); }, set(v) { const m = /^([^:\/?#]*)(?::(\d*))?/.exec(String(v)); if (m && m[1]) { this._u.hostname = m[1].toLowerCase(); if (m[2] !== undefined) this._u.port = m[2]; } }, enumerable: true, configurable: true });
  Object.defineProperty(d, 'hostname', urlField('hostname', (u, v) => { if (v) u.hostname = v.toLowerCase(); }));
  Object.defineProperty(d, 'port', urlField('port', (u, v) => { const p = parseInt(v, 10); u.port = isNaN(p) || p === special[u.protocol] ? '' : String(p); }));
  Object.defineProperty(d, 'pathname', urlField('pathname', (u, v) => { if (u.opaque) return; u.pathname = removeDots(pctEnc(v.startsWith('/') ? v : '/' + v, ' "<>`#?{}')); }));
  Object.defineProperty(d, 'search', urlField('search', (u, v) => { v = v.replace(/^\?/, ''); u.search = v ? '?' + pctEnc(v, ' "#<>\'') : ''; }));
  Object.defineProperty(d, 'hash', urlField('hash', (u, v) => { v = v.replace(/^#/, ''); u.hash = v ? '#' + pctEnc(v, ' "<>`') : ''; }));
  Object.defineProperty(d, 'username', urlField('username', (u, v) => { u.username = pctEnc(v, ' "#<>?`{}/:;=@[\\]^|'); }));
  Object.defineProperty(d, 'password', urlField('password', (u, v) => { u.password = pctEnc(v, ' "#<>?`{}/:;=@[\\]^|'); }));
  Object.defineProperty(d, 'searchParams', { get() { if (!this._sp) { this._sp = new URLSearchParams(this._u.search); this._sp._url = this; } return this._sp; }, enumerable: true, configurable: true });
  d.toString = function () { return this.href; }; d.toJSON = function () { return this.href; };
  def(URLp.prototype, d); }
URLp.canParse = (u, b) => { try { new URLp(u, b); return true; } catch (e) { return false; } };
URLp.parse = (u, b) => { try { return new URLp(u, b); } catch (e) { return null; } };
let blobN = 0; const blobStore = new Map();
URLp.createObjectURL = (b) => { const id = 'blob:' + PAGE.origin + '/' + uuid(); blobStore.set(id, b); return id; };
URLp.revokeObjectURL = (u) => { blobStore.delete(String(u)); };
G.webkitURL = URLp;
const formDec = (s) => { try { return decodeURIComponent(s.replace(/\+/g, ' ')); } catch (e) { return s; } };
const formEnc = (s) => encodeURIComponent(s).replace(/%20/g, '+').replace(/[!'()~]/g, c => '%' + c.charCodeAt(0).toString(16).toUpperCase());
const URLSearchParams = iface('URLSearchParams', null, function URLSearchParams(init) {
  hide(this, '_l', []); hide(this, '_url', null);
  if (init == null) return;
  if (typeof init === 'object') { if (init instanceof URLSearchParams) this._l = init._l.map(x => x.slice()); else if (typeof init[Symbol.iterator] === 'function') { for (const p of init) this._l.push([String(p[0]), String(p[1])]); } else for (const k of Object.keys(init)) this._l.push([k, String(init[k])]); return; }
  this._load(String(init));
});
def(URLSearchParams.prototype, {
  _load(s) { this._l = []; s = s.replace(/^\?/, ''); if (!s) return; for (const part of s.split('&')) { if (!part) continue; const i = part.indexOf('='); this._l.push(i >= 0 ? [formDec(part.slice(0, i)), formDec(part.slice(i + 1))] : [formDec(part), '']); } },
  _upd() { if (this._url) { const s = this.toString(); this._url._u.search = s ? '?' + s : ''; } },
  get size() { return this._l.length; },
  append(k, v) { this._l.push([String(k), String(v)]); this._upd(); },
  delete(k, v) { k = String(k); this._l = this._l.filter(x => !(x[0] === k && (v === undefined || x[1] === String(v)))); this._upd(); },
  get(k) { k = String(k); const x = this._l.find(y => y[0] === k); return x ? x[1] : null; },
  getAll(k) { k = String(k); return this._l.filter(y => y[0] === k).map(y => y[1]); },
  has(k, v) { k = String(k); return this._l.some(y => y[0] === k && (v === undefined || y[1] === String(v))); },
  set(k, v) { k = String(k); v = String(v); const i = this._l.findIndex(y => y[0] === k); if (i < 0) this._l.push([k, v]); else { this._l[i][1] = v; this._l = this._l.filter((y, j) => j <= i || y[0] !== k); } this._upd(); },
  sort() { this._l.sort((a, b) => a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0); this._upd(); },
  forEach(f, th) { for (const [k, v] of this._l) f.call(th, v, k, this); },
  keys() { return this._l.map(x => x[0])[Symbol.iterator](); }, values() { return this._l.map(x => x[1])[Symbol.iterator](); }, entries() { return this._l.map(x => x.slice())[Symbol.iterator](); },
  toString() { return this._l.map(x => formEnc(x[0]) + '=' + formEnc(x[1])).join('&'); },
});
URLSearchParams.prototype[Symbol.iterator] = URLSearchParams.prototype.entries;

// ---------- адрес страницы, история ----------
const Location = iface('Location', null);
const location = Object.create(Location.prototype);
const locU = () => parseURL(PAGE.url, null);
{ const d = {};
  for (const k of ['protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash', 'origin']) Object.defineProperty(d, k, { get() { return new URLp(PAGE.url)[k]; }, set(v) { const u = new URLp(PAGE.url); u[k] = v; navigate(u.href, k === 'hash'); }, enumerable: true, configurable: true });
  Object.defineProperty(d, 'href', { get() { return PAGE.url; }, set(v) { navigate(new URLp(v, PAGE.url).href, false); }, enumerable: true, configurable: true });
  def(location, d);
  def(location, { assign(u) { navigate(new URLp(u, PAGE.url).href, false); }, replace(u) { navigate(new URLp(u, PAGE.url).href, false, true); }, reload() { navLog.push('reload'); }, toString() { return PAGE.url; }, ancestorOrigins: mkList(G.DOMStringList || NodeList, []) });
}
const navLog = [];
// переход просит окно: в navLog адрес; префикс «=» — замена записи истории (location.replace)
function navigate(url, hashOnly, replace) {
  const old = PAGE.url;
  // почта, телефон, javascript: и прочее окно не открывает — молча пропускаем
  if (!/^(https?|file):/i.test(url)) { console.warn('[переход пропущен: ' + url + ']'); return; }
  if (url.split('#')[0] === old.split('#')[0] && url !== old) { PAGE.url = url; setTimeout(() => fire(G, 'hashchange', { oldURL: old, newURL: url }, G.HashChangeEvent), 0); return; }
  navLog.push((replace ? '=' : '') + url); console.warn('[переход не выполнен: ' + url + ']');
}
// отправка формы методом POST: движок получает адрес, тип тела и тело (см. Frame.nav в окне)
function navigatePost(url, ctype, body) { navLog.push('POST\n' + url + '\n' + ctype + '\n' + body); console.warn('[переход POST не выполнен: ' + url + ']'); }
const History = iface('History', null);
const hist = { stack: [{ state: null, url: '' }], i: 0 };
const history = Object.create(History.prototype);
def(history, {
  get length() { return hist.stack.length; }, get state() { return hist.stack[hist.i].state; }, get scrollRestoration() { return hist.sr || 'auto'; }, set scrollRestoration(v) { hist.sr = v; },
  pushState(st, t, url) { const s = structuredClone(st); hist.stack.splice(hist.i + 1); if (url != null) PAGE.url = new URLp(url, PAGE.url).href; hist.stack.push({ state: s, url: PAGE.url }); hist.i++; },
  replaceState(st, t, url) { if (url != null) PAGE.url = new URLp(url, PAGE.url).href; hist.stack[hist.i] = { state: structuredClone(st), url: PAGE.url }; },
  back() { this.go(-1); }, forward() { this.go(1); },
  go(n) { n = n | 0; const j = hist.i + n; if (!n || j < 0 || j >= hist.stack.length) return; setTimeout(() => { hist.i = j; PAGE.url = hist.stack[j].url; fire(G, 'popstate', { state: hist.stack[j].state }, G.PopStateEvent); }, 0); },
});

