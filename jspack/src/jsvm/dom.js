// Объекты браузера для jsvm: окно, документ, дерево узлов, события, разбор HTML в дерево, загрузка скриптов страницы,
// пользовательские элементы, теневое дерево, наблюдатели, хранилища, адреса, сеть (пока без сети: только сохранённые файлы).
// Выполняется нашим движком первым скриптом страницы. Без генераторов и async: движок их пока не умеет.
(function (host) {
'use strict';
const VW = host.vw || 1100, VH = host.vh || 713, DPR = host.dpr || 1;
const G = globalThis;
// Array.fromAsync: асинхронный итератор, обычный итератор (значения ждутся) или массивоподобный объект
if (!Array.fromAsync) Object.defineProperty(Array, 'fromAsync', { value: async function fromAsync(items, mapFn = undefined, thisArg = undefined) {
  if (mapFn !== undefined && typeof mapFn !== 'function') throw new TypeError(String(mapFn) + ' is not a function');
  const out = []; let i = 0;
  const add = async (v) => { out.push(mapFn ? await mapFn.call(thisArg, v, i++) : v); };
  if (items != null && items[Symbol.asyncIterator]) { for await (const v of items) await add(v); }
  else if (items != null && items[Symbol.iterator]) { for (const v of items) await add(await v); }
  else { const o = Object(items); const n = Math.min(Math.max(Math.trunc(Number(o.length)) || 0, 0), 4294967295); for (let k = 0; k < n; k++) await add(await o[k]); }
  return out;
}, writable: true, configurable: true, enumerable: false });
const PAGE = { url: 'about:blank', origin: 'null' };
const nativeFns = [];
function def(proto, o) { for (const k of Object.getOwnPropertyNames(o)) { const d = Object.getOwnPropertyDescriptor(o, k); Object.defineProperty(proto, k, d); } }
function mix(...xs) { const o = {}; for (const x of xs) def(o, x); return o; }
function hide(o, k, v) { Object.defineProperty(o, k, { value: v, writable: true, configurable: true, enumerable: false }); }
function setName(f, n) { Object.defineProperty(f, 'name', { value: n, configurable: true }); return f; }
function illegal() { throw new TypeError('Illegal constructor'); }
// интерфейс: конструктор, прототип с родителем, имя в окне
function iface(name, parent, ctor) {
  const f = ctor || setName(function () { illegal(); }, name);
  if (ctor) setName(f, name);
  f.prototype = Object.create(parent ? parent.prototype : Object.prototype);
  hide(f.prototype, 'constructor', f);
  Object.defineProperty(f.prototype, Symbol.toStringTag, { value: name, configurable: true });
  if (parent) Object.setPrototypeOf(f, parent);
  hide(G, name, f);
  return f;
}
const S = {
  type: Symbol('nodeType'), name: Symbol('name'), parent: Symbol('parent'), kids: Symbol('kids'), attrs: Symbol('attrs'), doc: Symbol('doc'), data: Symbol('data'),
  ls: Symbol('listeners'), shadow: Symbol('shadow'), host: Symbol('host'), ns: Symbol('ns'), ce: Symbol('ceState'), style: Symbol('style'), started: Symbol('started'),
  parser: Symbol('parserInserted'), content: Symbol('content'), cl: Symbol('classList'), nl: Symbol('nodeList'), ver: Symbol('ver'), mo: Symbol('observers'), val: Symbol('value'),
};
const HTML_NS = 'http://www.w3.org/1999/xhtml', SVG_NS = 'http://www.w3.org/2000/svg', MATH_NS = 'http://www.w3.org/1998/Math/MathML';
let docVersion = 0;
const report = (e) => { pageErrors.push(String(e && e.stack || e)); console.error('Uncaught', e && e.message !== undefined ? (e.name || 'Error') + ': ' + e.message : e); };
const pageErrors = [];
G.reportError = report;

// ---------- DOMException ----------
const DOMException = iface('DOMException', Error, function DOMException(message, name) {
  const e = this instanceof DOMException ? this : Object.create(DOMException.prototype);
  hide(e, 'message', message === undefined ? '' : String(message)); hide(e, 'name', name === undefined ? 'Error' : String(name));
  const codes = { IndexSizeError: 1, HierarchyRequestError: 3, WrongDocumentError: 4, InvalidCharacterError: 5, NotFoundError: 8, NotSupportedError: 9, InvalidStateError: 11, SyntaxError: 12, NetworkError: 19, AbortError: 20, TimeoutError: 23, DataCloneError: 25 };
  hide(e, 'code', codes[e.name] || 0);
  return e;
});
const domErr = (msg, name) => new DOMException(msg, name);

// ---------- события ----------
const Event = iface('Event', null, function Event(type, init) {
  if (arguments.length === 0) throw new TypeError("Failed to construct 'Event': 1 argument required, but only 0 present.");
  initEvent(this, type, init);
});
function initEvent(e, type, init) {
  init = init || {};
  e.isTrusted = false;
  hide(e, '_t', { type: String(type), bubbles: !!init.bubbles, cancelable: !!init.cancelable, composed: !!init.composed, target: null, current: null, phase: 0, stop: false, stopNow: false, canceled: false, passive: false, time: performance.now(), path: [] });
}
const ev = (e) => e._t;
def(Event.prototype, {
  get type() { return ev(this).type; }, get bubbles() { return ev(this).bubbles; }, get cancelable() { return ev(this).cancelable; }, get composed() { return ev(this).composed; },
  get target() { return ev(this).target; }, get srcElement() { return ev(this).target; }, get currentTarget() { return ev(this).current; }, get eventPhase() { return ev(this).phase; },
  get defaultPrevented() { return ev(this).canceled; }, get timeStamp() { return ev(this).time; }, get returnValue() { return !ev(this).canceled; }, set returnValue(v) { if (!v) this.preventDefault(); },
  get cancelBubble() { return ev(this).stop; }, set cancelBubble(v) { if (v) ev(this).stop = true; },
  stopPropagation() { ev(this).stop = true; }, stopImmediatePropagation() { ev(this).stop = ev(this).stopNow = true; },
  preventDefault() { const t = ev(this); if (t.cancelable && !t.passive) t.canceled = true; },
  composedPath() { return ev(this).path.slice(); },
  initEvent(type, bubbles, cancelable) { const t = ev(this); t.type = String(type); t.bubbles = !!bubbles; t.cancelable = !!cancelable; },
});
for (const [k, v] of [['NONE', 0], ['CAPTURING_PHASE', 1], ['AT_TARGET', 2], ['BUBBLING_PHASE', 3]]) { Event[k] = v; Event.prototype[k] = v; }
function evClass(name, parent, fields) {
  const C = iface(name, parent, function (type, init) {
    if (arguments.length === 0) throw new TypeError("Failed to construct '" + name + "': 1 argument required, but only 0 present.");
    initEvent(this, type, init); init = init || {};
    for (const k in fields) this['_' + k] = init[k] !== undefined ? init[k] : fields[k];
  });
  const d = {};
  for (const k in fields) Object.defineProperty(d, k, { get() { return this['_' + k]; }, enumerable: true, configurable: true });
  def(C.prototype, d);
  return C;
}
const UIEvent = evClass('UIEvent', Event, { view: null, detail: 0, which: 0 });
const CustomEvent = evClass('CustomEvent', Event, { detail: null });
CustomEvent.prototype.initCustomEvent = function (type, b, c, detail) { this.initEvent(type, b, c); this._detail = detail; };
const mouseF = { screenX: 0, screenY: 0, clientX: 0, clientY: 0, pageX: 0, pageY: 0, offsetX: 0, offsetY: 0, x: 0, y: 0, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, button: 0, buttons: 0, relatedTarget: null, movementX: 0, movementY: 0, view: null, detail: 0, which: 1 };
const MouseEvent = evClass('MouseEvent', UIEvent, mouseF);
evClass('PointerEvent', MouseEvent, Object.assign({ pointerId: 0, width: 1, height: 1, pressure: 0, pointerType: '', isPrimary: false }, mouseF));
evClass('WheelEvent', MouseEvent, Object.assign({ deltaX: 0, deltaY: 0, deltaZ: 0, deltaMode: 0 }, mouseF));
evClass('KeyboardEvent', UIEvent, { key: '', code: '', keyCode: 0, charCode: 0, which: 0, location: 0, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, repeat: false, isComposing: false, view: null, detail: 0 });
evClass('FocusEvent', UIEvent, { relatedTarget: null, view: null, detail: 0 });
evClass('InputEvent', UIEvent, { data: null, inputType: '', isComposing: false, view: null, detail: 0 });
evClass('TouchEvent', UIEvent, { touches: [], targetTouches: [], changedTouches: [], view: null, detail: 0 });
const MessageEvent = evClass('MessageEvent', Event, { data: null, origin: '', lastEventId: '', source: null, ports: [] });
evClass('ErrorEvent', Event, { message: '', filename: '', lineno: 0, colno: 0, error: null });
evClass('ProgressEvent', Event, { lengthComputable: false, loaded: 0, total: 0 });
evClass('PopStateEvent', Event, { state: null });
evClass('HashChangeEvent', Event, { oldURL: '', newURL: '' });
evClass('PageTransitionEvent', Event, { persisted: false });
evClass('StorageEvent', Event, { key: null, oldValue: null, newValue: null, url: '', storageArea: null });
evClass('AnimationEvent', Event, { animationName: '', elapsedTime: 0, pseudoElement: '' });
evClass('TransitionEvent', Event, { propertyName: '', elapsedTime: 0, pseudoElement: '' });
evClass('PromiseRejectionEvent', Event, { promise: null, reason: undefined });
evClass('SecurityPolicyViolationEvent', Event, { blockedURI: '', violatedDirective: '' });

// ---------- EventTarget ----------
const EventTarget = iface('EventTarget', null, function EventTarget() {});
function lsOf(t, type, make) {
  let m = t[S.ls]; if (!m) { if (!make) return null; m = new Map(); hide(t, S.ls, m); }
  let l = m.get(type); if (!l && make) { l = []; m.set(type, l); } return l;
}
function optCapture(o) { return typeof o === 'boolean' ? o : !!(o && o.capture); }
def(EventTarget.prototype, {
  addEventListener(type, cb, opts) {
    if (cb == null) return;
    const t = this == null ? G : this;
    const capture = optCapture(opts), once = !!(opts && opts.once), passive = !!(opts && opts.passive), signal = opts && opts.signal;
    if (signal && signal.aborted) return;
    const l = lsOf(t, String(type), true);
    if (l.some(x => x.cb === cb && x.capture === capture)) return;
    const ent = { cb, capture, once, passive, removed: false };
    l.push(ent);
    if (signal) signal.addEventListener('abort', () => t.removeEventListener(type, cb, opts));
  },
  removeEventListener(type, cb, opts) {
    const t = this == null ? G : this;
    const l = lsOf(t, String(type), false); if (!l) return;
    const capture = optCapture(opts);
    const i = l.findIndex(x => x.cb === cb && x.capture === capture);
    if (i >= 0) { l[i].removed = true; l.splice(i, 1); }
  },
  dispatchEvent(e) {
    if (!(e instanceof Event)) throw new TypeError("Failed to execute 'dispatchEvent' on 'EventTarget': parameter 1 is not of type 'Event'.");
    return dispatch(this == null ? G : this, e);
  },
});
function parentForEvent(n, e) {
  if (n === G) return null;
  const t = n[S.type];
  if (t === 9) return e.type === 'load' ? null : G;
  if (t === 11 && n[S.host]) return ev(e).composed ? n[S.host] : null;
  if (t === undefined) return null;
  return n[S.parent] || null;
}
function invoke(t, e, phase) {
  const l = lsOf(t, ev(e).type, false); if (!l || !l.length) return;
  const st = ev(e); st.current = t;
  for (const x of l.slice()) {
    if (x.removed) continue;
    if (phase === 1 && !x.capture) continue;
    if (phase === 3 && x.capture) continue;
    if (x.once) t.removeEventListener(st.type, x.cb, x);
    st.passive = x.passive;
    try {
      if (typeof x.cb === 'function') { const r = x.cb.call(t, e); if (x.attr && r === false) e.preventDefault(); }
      else if (x.cb && typeof x.cb.handleEvent === 'function') x.cb.handleEvent(e);
    } catch (err) { report(err); }
    st.passive = false;
    if (st.stopNow) break;
  }
}
function dispatch(target, e) {
  const st = ev(e);
  const path = []; for (let n = target; n; n = parentForEvent(n, e)) path.push(n);
  st.path = path; st.target = target; st.stop = st.stopNow = false;
  for (let i = path.length - 1; i > 0 && !st.stop; i--) { st.phase = 1; invoke(path[i], e, 1); }
  if (!st.stop) { st.phase = 2; invoke(target, e, 2); }
  if (st.bubbles) for (let i = 1; i < path.length && !st.stop; i++) { st.phase = 3; invoke(path[i], e, 3); }
  st.phase = 0; st.current = null;
  return !st.canceled;
}
function fire(target, type, init, C) { const e = new (C || Event)(type, init); e.isTrusted = true; return dispatch(target, e); }
// свойства onclick и т.п.: обработчик стоит в общем списке на месте первой установки
function onProps(proto, names) {
  const d = {};
  for (const n of names) {
    Object.defineProperty(d, 'on' + n, {
      get() { const l = lsOf(this == null ? G : this, n, false); const x = l && l.find(y => y.attr); return x ? x.cb : null; },
      set(f) {
        const t = this == null ? G : this; const l = lsOf(t, n, true); const i = l.findIndex(y => y.attr);
        if (typeof f !== 'function') { if (i >= 0) { l[i].removed = true; l.splice(i, 1); } return; }
        if (i >= 0) l[i].cb = f; else l.push({ cb: f, capture: false, once: false, passive: false, removed: false, attr: true });
      }, enumerable: true, configurable: true });
  }
  def(proto, d);
}
const commonEvents = ['abort', 'blur', 'cancel', 'canplay', 'canplaythrough', 'change', 'click', 'close', 'contextmenu', 'dblclick', 'drag', 'dragend', 'dragenter', 'dragleave', 'dragover', 'dragstart', 'drop',
  'durationchange', 'emptied', 'ended', 'error', 'focus', 'focusin', 'focusout', 'input', 'invalid', 'keydown', 'keypress', 'keyup', 'load', 'loadeddata', 'loadedmetadata', 'loadstart', 'mousedown', 'mouseenter', 'mouseleave',
  'mousemove', 'mouseout', 'mouseover', 'mouseup', 'mousewheel', 'pause', 'play', 'playing', 'progress', 'ratechange', 'reset', 'resize', 'scroll', 'seeked', 'seeking', 'select', 'stalled', 'submit', 'suspend',
  'timeupdate', 'toggle', 'volumechange', 'waiting', 'wheel', 'animationend', 'animationiteration', 'animationstart', 'transitionend', 'transitionrun', 'transitionstart', 'transitioncancel',
  'pointerdown', 'pointerup', 'pointermove', 'pointerover', 'pointerout', 'pointerenter', 'pointerleave', 'pointercancel', 'gotpointercapture', 'lostpointercapture', 'touchstart', 'touchend', 'touchmove', 'touchcancel',
  'copy', 'cut', 'paste', 'beforeinput', 'selectionchange', 'selectstart', 'securitypolicyviolation', 'fullscreenchange', 'fullscreenerror'];

// ---------- AbortController ----------
const AbortSignal = iface('AbortSignal', EventTarget);
const mkSignal = () => { const s = Object.create(AbortSignal.prototype); s._aborted = false; s._reason = undefined; return s; };
def(AbortSignal.prototype, {
  get aborted() { return this._aborted; }, get reason() { return this._reason; },
  throwIfAborted() { if (this._aborted) throw this._reason; },
});
onProps(AbortSignal.prototype, ['abort']);
AbortSignal.abort = (r) => { const s = mkSignal(); s._aborted = true; s._reason = r === undefined ? domErr('signal is aborted without reason', 'AbortError') : r; return s; };
AbortSignal.timeout = (ms) => { const s = mkSignal(); setTimeout(() => abortSig(s, domErr('signal timed out', 'TimeoutError')), ms); return s; };
AbortSignal.any = (xs) => { const s = mkSignal(); for (const x of xs) { if (x.aborted) { abortSig(s, x.reason); break; } x.addEventListener('abort', () => abortSig(s, x.reason)); } return s; };
function abortSig(s, r) { if (s._aborted) return; s._aborted = true; s._reason = r === undefined ? domErr('signal is aborted without reason', 'AbortError') : r; fire(s, 'abort'); }
const AbortController = iface('AbortController', null, function AbortController() { hide(this, '_s', mkSignal()); });
def(AbortController.prototype, { get signal() { return this._s; }, abort(r) { abortSig(this._s, r); } });

// ---------- планировщик задач: scheduler.postTask, TaskController ----------
const TaskPriorityChangeEvent = evClass('TaskPriorityChangeEvent', Event, { previousPriority: 'user-visible' });
const TaskSignal = iface('TaskSignal', AbortSignal);
onProps(TaskSignal.prototype, ['prioritychange']);
Object.defineProperty(TaskSignal.prototype, 'priority', { get() { return this._p; }, enumerable: true, configurable: true });
const PRIOS = ['user-blocking', 'user-visible', 'background'];
function prioOf(p, fn, what) { if (p === undefined) return 'user-visible'; p = String(p); if (PRIOS.indexOf(p) < 0) throw new TypeError("Failed to construct '" + fn + "': The provided value '" + p + "' is not a valid enum value of type TaskPriority."); return p; }
function mkTaskSignal(p) { const s = Object.create(TaskSignal.prototype); s._aborted = false; s._reason = undefined; hide(s, '_p', p); return s; }
TaskSignal.any = (xs, o) => {
  const src = Array.from(xs); let p = o && o.priority !== undefined ? prioOf(o.priority, 'TaskSignal') : null;
  if (p === null) { const f = src.find(x => x instanceof TaskSignal); p = f ? f._p : 'user-visible'; }
  const s = mkTaskSignal(p);
  for (const x of src) { if (x.aborted) { abortSig(s, x.reason); break; } x.addEventListener('abort', () => abortSig(s, x.reason)); }
  return s;
};
const TaskController = iface('TaskController', AbortController, function TaskController(o) { hide(this, '_s', mkTaskSignal(prioOf(o && o.priority, 'TaskController'))); });
def(TaskController.prototype, {
  setPriority(p) {
    p = String(p); if (PRIOS.indexOf(p) < 0) throw new TypeError("Failed to execute 'setPriority' on 'TaskController': The provided value '" + p + "' is not a valid enum value of type TaskPriority.");
    const old = this._s._p; if (old === p) return; this._s._p = p; fire(this._s, 'prioritychange', { previousPriority: old }, TaskPriorityChangeEvent);
  },
});
// три очереди по важности; одна задача планировщика на один ход цикла событий
const schQ = { 'user-blocking': [], 'user-visible': [], 'background': [] }; let schBusy = false;
function schPump() { if (schBusy) return; schBusy = true; postTask(schRun); }
function schRun() {
  schBusy = false;
  for (const p of PRIOS) { const q = schQ[p]; while (q.length) { const t = q.shift(); if (t.done) continue; t.run(); if (q.length || PRIOS.some(x => schQ[x].length)) schPump(); return; } }
}
function schEnqueue(t, p) { t.prio = p; schQ[p].push(t); schPump(); }
function schPost(cb, o, n) {
    if (n < 1) throw new TypeError("Failed to execute 'postTask' on 'Scheduler': 1 argument required, but only 0 present.");
    if (typeof cb !== 'function') throw new TypeError("Failed to execute 'postTask' on 'Scheduler': The callback provided as parameter 1 is not a function.");
    o = o || {}; const sig = o.signal; const dyn = sig instanceof TaskSignal && o.priority === undefined;
    const p = o.priority !== undefined ? prioOf(o.priority, 'postTask') : sig instanceof TaskSignal ? sig._p : 'user-visible';
    return new Promise((res, rej) => {
      if (sig && sig.aborted) return rej(sig.reason);
      const t = { done: false, prio: p, run() { t.done = true; try { res(cb()); } catch (e) { rej(e); } } };
      if (sig) sig.addEventListener('abort', () => { if (t.done) return; t.done = true; const q = schQ[t.prio], i = q.indexOf(t); if (i >= 0) q.splice(i, 1); if (t.timer) clearTimeout(t.timer); rej(sig.reason); });
      if (dyn) sig.addEventListener('prioritychange', () => { if (t.done || t.timer) return; const q = schQ[t.prio], i = q.indexOf(t); if (i >= 0) { q.splice(i, 1); schEnqueue(t, sig._p); } });
      const d = Number(o.delay) || 0;
      if (d > 0) t.timer = setTimeout(() => { t.timer = 0; schEnqueue(t, dyn ? sig._p : p); }, d); else schEnqueue(t, p);
    });
  
}
const Scheduler = iface('Scheduler', null);
def(Scheduler.prototype, {
  postTask(cb, o) { try { return schPost(cb, o, arguments.length); } catch (e) { return Promise.reject(e); } },
  yield() { return new Promise(res => schEnqueue({ done: false, run() { res(); } }, 'user-visible')); },
});
const theScheduler = Object.create(Scheduler.prototype);

// ---------- узлы ----------
const Node = iface('Node', EventTarget);
const consts = { ELEMENT_NODE: 1, ATTRIBUTE_NODE: 2, TEXT_NODE: 3, CDATA_SECTION_NODE: 4, PROCESSING_INSTRUCTION_NODE: 7, COMMENT_NODE: 8, DOCUMENT_NODE: 9, DOCUMENT_TYPE_NODE: 10, DOCUMENT_FRAGMENT_NODE: 11,
  DOCUMENT_POSITION_DISCONNECTED: 1, DOCUMENT_POSITION_PRECEDING: 2, DOCUMENT_POSITION_FOLLOWING: 4, DOCUMENT_POSITION_CONTAINS: 8, DOCUMENT_POSITION_CONTAINED_BY: 16, DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC: 32 };
for (const k in consts) { Node[k] = consts[k]; Node.prototype[k] = consts[k]; }
function mkNode(proto, type, doc) { const n = Object.create(proto); n[S.type] = type; n[S.parent] = null; n[S.doc] = doc; if (type === 1 || type === 9 || type === 11) n[S.kids] = []; return n; }
const kidsOf = (n) => n[S.kids] || [];
function connected(n) { for (;;) { const p = n[S.parent]; if (p) { n = p; continue; } if (n[S.type] === 9) return true; if (n[S.type] === 11 && n[S.host]) { n = n[S.host]; continue; } return false; } }
function rootOf(n, composed) { for (;;) { const p = n[S.parent]; if (p) { n = p; continue; } if (composed && n[S.type] === 11 && n[S.host]) { n = n[S.host]; continue; } return n; } }
function isAncestor(a, n) { for (let p = n; p; p = p[S.parent]) if (p === a) return true; return false; }
// обход по порядку документа
function walk(n, f) { const k = n[S.kids]; if (!k) return; for (let i = 0; i < k.length; i++) { const c = k[i]; if (f(c) === false) return false; if (c[S.kids] && walk(c, f) === false) return false; } }
function walkShadow(n, f) { const k = n[S.kids]; if (!k) return; for (let i = 0; i < k.length; i++) { const c = k[i]; f(c); if (c[S.shadow]) { f(c[S.shadow]); walkShadow(c[S.shadow], f); } if (c[S.kids]) walkShadow(c, f); } }
function bump(n) { docVersion++; }

function checkInsert(parent, node, ref) {
  const pt = parent[S.type];
  if (pt !== 1 && pt !== 9 && pt !== 11) throw domErr("Failed to execute 'insertBefore' on 'Node': This node type does not support this method.", 'HierarchyRequestError');
  if (!(node instanceof Node)) throw new TypeError("Failed to execute 'appendChild' on 'Node': parameter 1 is not of type 'Node'.");
  if (isAncestor(node, parent) || rootOf(parent, true) === node && node[S.type] !== 11) { if (isAncestor(node, parent)) throw domErr("Failed to execute 'appendChild' on 'Node': The new child element contains the parent.", 'HierarchyRequestError'); }
  if (ref && ref[S.parent] !== parent) throw domErr("Failed to execute 'insertBefore' on 'Node': The node before which the new node is to be inserted is not a child of this node.", 'NotFoundError');
  if (node[S.type] === 9) throw domErr('Nodes of type \'#document\' may not be inserted inside nodes of type \'' + parent.nodeName + "'.", 'HierarchyRequestError');
}
function removeNode(n, quiet) {
  const p = n[S.parent]; if (!p) return;
  const k = p[S.kids]; const i = k.indexOf(n);
  const wasConn = connected(p);
  if (!quiet) queueMutation(p, 'childList', { removedNodes: [n], previousSibling: k[i - 1] || null, nextSibling: k[i + 1] || null });
  k.splice(i, 1); n[S.parent] = null; bump();
  if (wasConn) { disconnectedTree(n); }
}
function insertNodes(parent, nodes, ref, quiet) {
  const k = parent[S.kids];
  for (const n of nodes) if (n[S.parent]) removeNode(n);
  let i = ref ? k.indexOf(ref) : k.length;
  const prev = k[i - 1] || null;
  for (const n of nodes) { k.splice(i++, 0, n); n[S.parent] = parent; adopt(n, parent[S.type] === 9 ? parent : parent[S.doc]); }
  bump();
  if (!quiet && nodes.length) queueMutation(parent, 'childList', { addedNodes: nodes.slice(), previousSibling: prev, nextSibling: ref || null });
  if (connected(parent)) for (const n of nodes) connectedTree(n);
}
function adopt(n, doc) { if (n[S.doc] === doc) return; n[S.doc] = doc; if (n[S.kids]) for (const c of n[S.kids]) adopt(c, doc); }
function fragNodes(n) { if (n[S.type] === 11 && !n[S.host]) { const xs = n[S.kids].slice(); for (const x of xs) removeNode(x); return xs; } return [n]; }
function toNodes(args, doc) { const out = []; for (const a of args) { if (a instanceof Node) out.push(...fragNodes(a)); else out.push(doc.createTextNode(String(a))); } return out; }
function textOf(n) { if (n[S.type] === 3 || n[S.type] === 8) return n[S.data]; let s = ''; walk(n, c => { if (c[S.type] === 3) s += c[S.data]; }); return s; }

def(Node.prototype, {
  get nodeType() { return this[S.type]; },
  get nodeName() { const t = this[S.type]; return t === 1 ? this.tagName : t === 3 ? '#text' : t === 8 ? '#comment' : t === 9 ? '#document' : t === 11 ? '#document-fragment' : t === 10 ? this[S.name] : t === 4 ? '#cdata-section' : ''; },
  get nodeValue() { const t = this[S.type]; return t === 3 || t === 8 ? this[S.data] : null; }, set nodeValue(v) { if (this[S.type] === 3 || this[S.type] === 8) this.data = v; },
  get ownerDocument() { return this[S.type] === 9 ? null : this[S.doc]; },
  get parentNode() { return this[S.parent]; },
  get parentElement() { const p = this[S.parent]; return p && p[S.type] === 1 ? p : null; },
  get childNodes() { let c = this[S.nl]; if (!c) { c = { ver: -1, list: null }; hide(this, S.nl, c); } if (c.ver !== docVersion) { c.list = mkList(NodeList, kidsOf(this)); c.ver = docVersion; } return c.list; },
  get firstChild() { return kidsOf(this)[0] || null; },
  get lastChild() { const k = kidsOf(this); return k[k.length - 1] || null; },
  get previousSibling() { const p = this[S.parent]; if (!p) return null; const k = p[S.kids]; return k[k.indexOf(this) - 1] || null; },
  get nextSibling() { const p = this[S.parent]; if (!p) return null; const k = p[S.kids]; return k[k.indexOf(this) + 1] || null; },
  get isConnected() { return connected(this); },
  get baseURI() { return PAGE.url; },
  get textContent() { const t = this[S.type]; return t === 9 || t === 10 ? null : textOf(this); },
  set textContent(v) {
    const t = this[S.type];
    if (t === 3 || t === 8) { this.data = v; return; }
    if (t !== 1 && t !== 11) return;
    for (const c of kidsOf(this).slice()) removeNode(c);
    v = v == null ? '' : String(v);
    if (v) insertNodes(this, [(this[S.doc] || document).createTextNode(v)], null);
  },
  hasChildNodes() { return kidsOf(this).length > 0; },
  getRootNode(o) { return rootOf(this, !!(o && o.composed)); },
  contains(o) { return o != null && isAncestor(this, o); },
  appendChild(n) { checkInsert(this, n, null); insertNodes(this, fragNodes(n), null); return n; },
  insertBefore(n, ref) { checkInsert(this, n, ref || null); if (ref === n) ref = n.nextSibling; insertNodes(this, fragNodes(n), ref || null); return n; },
  removeChild(n) { if (!n || n[S.parent] !== this) throw domErr("Failed to execute 'removeChild' on 'Node': The node to be removed is not a child of this node.", 'NotFoundError'); removeNode(n); return n; },
  replaceChild(n, old) {
    if (!old || old[S.parent] !== this) throw domErr("Failed to execute 'replaceChild' on 'Node': The node to be replaced is not a child of this node.", 'NotFoundError');
    checkInsert(this, n, null); if (n === old) return old; let ref = old.nextSibling; if (ref === n) ref = n.nextSibling; removeNode(old); insertNodes(this, fragNodes(n), ref); return old;
  },
  cloneNode(deep) { return cloneNode(this, !!deep, this[S.doc] || this); },
  isSameNode(o) { return o === this; },
  isEqualNode(o) {
    if (!o || o[S.type] !== this[S.type]) return false;
    const t = this[S.type];
    if (t === 1 && (this[S.name] !== o[S.name] || this[S.attrs].length !== o[S.attrs].length || this[S.attrs].some(a => o.getAttribute(a.n) !== a.v))) return false;
    if ((t === 3 || t === 8) && this[S.data] !== o[S.data]) return false;
    const a = kidsOf(this), b = kidsOf(o); if (a.length !== b.length) return false;
    return a.every((x, i) => x.isEqualNode(b[i]));
  },
  compareDocumentPosition(o) {
    if (o === this) return 0;
    if (rootOf(this) !== rootOf(o)) return 1 | 32 | 2;
    if (isAncestor(o, this)) return 8 | 2;
    if (isAncestor(this, o)) return 16 | 4;
    let seen = 0; walk(rootOf(this), n => { if (n === this) { seen = 4; return false; } if (n === o) { seen = 2; return false; } });
    return seen;
  },
  normalize() {
    for (const c of kidsOf(this).slice()) {
      if (c[S.type] === 3) { if (!c[S.data]) { removeNode(c); continue; } let nx; while ((nx = c.nextSibling) && nx[S.type] === 3) { c[S.data] += nx[S.data]; removeNode(nx); } }
      else if (c[S.type] === 1) c.normalize();
    }
  },
  lookupNamespaceURI() { return null; }, lookupPrefix() { return null; }, isDefaultNamespace(ns) { return ns === HTML_NS; },
});

function cloneNode(n, deep, doc) {
  const t = n[S.type]; let c;
  if (t === 1) {
    c = createElement(doc, n[S.name], n[S.ns], n.getAttribute('is'), n[S.attrs].map(a => ({ n: a.n, v: a.v, ns: a.ns })));
    if (n[S.name] === 'template' && n[S.content]) for (const k of n[S.content][S.kids]) insertNodes(c.content, [cloneNode(k, true, doc)], null, true);
    if (n[S.name] === 'script') c[S.started] = n[S.started];
  }
  else if (t === 3) c = doc.createTextNode(n[S.data]);
  else if (t === 8) c = doc.createComment(n[S.data]);
  else if (t === 11) c = doc.createDocumentFragment();
  else if (t === 10) { c = mkNode(DocumentType.prototype, 10, doc); c[S.name] = n[S.name]; c._pub = n._pub; c._sys = n._sys; }
  else if (t === 9) { c = newDocument(); }
  if (deep && n[S.kids]) for (const k of n[S.kids]) insertNodes(c, [cloneNode(k, true, t === 9 ? c : doc)], null, true);
  return c;
}

const NodeList = iface('NodeList', null);
const HTMLCollection = iface('HTMLCollection', null);
const HTMLAllCollection = iface('HTMLAllCollection', null);
function mkList(C, xs) { const l = Object.create(C.prototype); for (let i = 0; i < xs.length; i++) l[i] = xs[i]; hide(l, '_n', xs.length); return l; }
def(NodeList.prototype, {
  get length() { return this._n; }, item(i) { return this[i] || null; },
  forEach(f, th) { for (let i = 0; i < this._n; i++) f.call(th, this[i], i, this); },
  entries() { return Array.prototype.slice.call(this).entries(); }, keys() { return Array.prototype.slice.call(this).keys(); }, values() { return Array.prototype.slice.call(this).values(); },
});
NodeList.prototype[Symbol.iterator] = function () { return Array.prototype.slice.call(this)[Symbol.iterator](); };
def(HTMLCollection.prototype, {
  get length() { return this._n; }, item(i) { return this[i] || null; },
  namedItem(n) { for (let i = 0; i < this._n; i++) if (this[i].id === n || this[i].getAttribute('name') === n) return this[i]; return null; },
});
HTMLCollection.prototype[Symbol.iterator] = NodeList.prototype[Symbol.iterator];

// ---------- текст и комментарии ----------
const CharacterData = iface('CharacterData', Node);
def(CharacterData.prototype, {
  get data() { return this[S.data]; },
  set data(v) { const old = this[S.data]; this[S.data] = v == null ? '' : String(v); bump(); queueMutation(this, 'characterData', { oldValue: old }); },
  get length() { return this[S.data].length; },
  appendData(s) { this.data = this[S.data] + s; }, substringData(o, c) { return this[S.data].substr(o, c); },
  insertData(o, s) { const d = this[S.data]; this.data = d.slice(0, o) + s + d.slice(o); },
  deleteData(o, c) { const d = this[S.data]; this.data = d.slice(0, o) + d.slice(o + c); },
  replaceData(o, c, s) { const d = this[S.data]; this.data = d.slice(0, o) + s + d.slice(o + c); },
  get previousElementSibling() { return sibEl(this, -1); }, get nextElementSibling() { return sibEl(this, 1); },
  remove() { removeNode(this); },
  before(...a) { const p = this[S.parent]; if (p) insertNodes(p, toNodes(a, this[S.doc]), this); },
  after(...a) { const p = this[S.parent]; if (p) insertNodes(p, toNodes(a, this[S.doc]), this.nextSibling); },
  replaceWith(...a) { const p = this[S.parent]; if (!p) return; const nx = this.nextSibling; const ns = toNodes(a, this[S.doc]); removeNode(this); insertNodes(p, ns, nx && nx[S.parent] === p ? nx : null); },
});
const Text = iface('Text', CharacterData, function Text(d) { this[S.type] = 3; this[S.parent] = null; this[S.doc] = document; this[S.data] = d === undefined ? '' : String(d); });
def(Text.prototype, {
  get wholeText() { return this[S.data]; },
  splitText(o) { const d = this[S.data]; const t = this[S.doc].createTextNode(d.slice(o)); this.data = d.slice(0, o); const p = this[S.parent]; if (p) insertNodes(p, [t], this.nextSibling); return t; },
  get assignedSlot() { return assignedSlotOf(this); },
});
const Comment = iface('Comment', CharacterData, function Comment(d) { this[S.type] = 8; this[S.parent] = null; this[S.doc] = document; this[S.data] = d === undefined ? '' : String(d); });
iface('CDATASection', Text);
const ProcessingInstruction = iface('ProcessingInstruction', CharacterData);
def(ProcessingInstruction.prototype, { get target() { return this[S.name] || ''; } });
const DocumentType = iface('DocumentType', Node);
def(DocumentType.prototype, { get name() { return this[S.name]; }, get publicId() { return this._pub || ''; }, get systemId() { return this._sys || ''; }, remove() { removeNode(this); } });
function sibEl(n, d) { const p = n[S.parent]; if (!p) return null; const k = p[S.kids]; for (let i = k.indexOf(n) + d; i >= 0 && i < k.length; i += d) if (k[i][S.type] === 1) return k[i]; return null; }

// ---------- общие методы родителей (Element, Document, DocumentFragment) ----------
const parentMixin = {
  get children() { return mkList(HTMLCollection, kidsOf(this).filter(c => c[S.type] === 1)); },
  get childElementCount() { let n = 0; for (const c of kidsOf(this)) if (c[S.type] === 1) n++; return n; },
  get firstElementChild() { for (const c of kidsOf(this)) if (c[S.type] === 1) return c; return null; },
  get lastElementChild() { const k = kidsOf(this); for (let i = k.length - 1; i >= 0; i--) if (k[i][S.type] === 1) return k[i]; return null; },
  append(...a) { insertNodes(this, toNodes(a, this[S.doc] || this), null); },
  prepend(...a) { insertNodes(this, toNodes(a, this[S.doc] || this), kidsOf(this)[0] || null); },
  replaceChildren(...a) { const ns = toNodes(a, this[S.doc] || this); for (const c of kidsOf(this).slice()) removeNode(c); insertNodes(this, ns, null); },
  querySelector(s) { const m = compileSel(s); let r = null; walk(this, n => { if (n[S.type] === 1 && m(n, this)) { r = n; return false; } }); return r; },
  querySelectorAll(s) { const m = compileSel(s); const r = []; walk(this, n => { if (n[S.type] === 1 && m(n, this)) r.push(n); }); return mkList(NodeList, r); },
  getElementsByTagName(t) { t = String(t); const lt = t.toLowerCase(); const r = []; walk(this, n => { if (n[S.type] === 1 && (t === '*' || n[S.name] === lt || n[S.name] === t)) r.push(n); }); return mkList(HTMLCollection, r); },
  getElementsByTagNameNS(ns, t) { return this.getElementsByTagName(t); },
  getElementsByClassName(c) { const cs = String(c).split(/\s+/).filter(Boolean); const r = []; walk(this, n => { if (n[S.type] === 1 && cs.length && cs.every(x => hasClass(n, x))) r.push(n); }); return mkList(HTMLCollection, r); },
};
function hasClass(n, c) { const v = attrGet(n, 'class'); if (v === null) return false; return (' ' + v.replace(/[\t\n\f\r]/g, ' ') + ' ').indexOf(' ' + c + ' ') >= 0; }

// ---------- атрибуты ----------
function attrIdx(n, name) { const a = n[S.attrs]; for (let i = 0; i < a.length; i++) if (a[i].n === name) return i; return -1; }
function attrGet(n, name) { const a = n[S.attrs]; for (let i = 0; i < a.length; i++) if (a[i].n === name) return a[i].v; return null; }
// обработчик из атрибута onclick="…": собирается при первом вызове, как в Chrome
function inlineHandler(el, an, code) {
  const type = an.slice(2); if (commonEvents.indexOf(type) < 0) return;
  let f = null;
  el['on' + type] = function (event) { if (!f) { try { f = Function('event', code); } catch (e) { report(e); f = () => {}; } } return f.call(this, event); };
}
function attrSet(n, name, v, ns) {
  v = String(v); const a = n[S.attrs]; const i = attrIdx(n, name); const old = i >= 0 ? a[i].v : null;
  if (i >= 0) a[i].v = v; else a.push({ n: name, v, ns: ns || null });
  if (name.length > 2 && name[0] === 'o' && name[1] === 'n' && n[S.type] === 1) inlineHandler(n, name, v);
  attrChanged(n, name, old, v);
}
function attrDel(n, name) { const i = attrIdx(n, name); if (i < 0) return; const old = n[S.attrs][i].v; n[S.attrs].splice(i, 1); attrChanged(n, name, old, null); }
function attrChanged(n, name, old, v) {
  bump();
  if (name === 'style' && n[S.style]) n[S.style]._parse(v || '');
  if (name === 'class' && n[S.cl]) n[S.cl]._sync();
  queueMutation(n, 'attributes', { attributeName: name, oldValue: old });
  if (n[S.ce] === 'custom') { const d = ceDefs.get(n[S.name]); if (d && d.observed.indexOf(name) >= 0 && d.proto.attributeChangedCallback) ceCall(n, 'attributeChangedCallback', [name, old, v, null]); }
  if (name === 'src' && n[S.name] === 'script' && old === null && v !== null) scriptSrcSet(n);
  if (name === 'src' && n[S.name] === 'img') imgLoad(n);
}
const Attr = iface('Attr', Node);
def(Attr.prototype, { get name() { return this._a.n; }, get localName() { return this._a.n; }, get value() { return this._a.v; }, set value(v) { attrSet(this._el, this._a.n, v); }, get namespaceURI() { return this._a.ns; }, get prefix() { return null; }, get ownerElement() { return this._el; }, get specified() { return true; } });
function mkAttr(el, a) { const x = Object.create(Attr.prototype); x[S.type] = 2; x[S.parent] = null; x[S.doc] = el[S.doc]; hide(x, '_a', a); hide(x, '_el', el); return x; }
const NamedNodeMap = iface('NamedNodeMap', null);
def(NamedNodeMap.prototype, {
  get length() { return this._n; }, item(i) { return this[i] || null; },
  getNamedItem(n) { const a = this._el[S.attrs].find(x => x.n === String(n).toLowerCase()); return a ? mkAttr(this._el, a) : null; },
  removeNamedItem(n) { const x = this.getNamedItem(n); this._el.removeAttribute(n); return x; },
  setNamedItem(at) { this._el.setAttribute(at.name, at.value); return null; },
});
NamedNodeMap.prototype[Symbol.iterator] = NodeList.prototype[Symbol.iterator];

// ---------- список классов ----------
const DOMTokenList = iface('DOMTokenList', null);
function mkTokens(el, attr) { const t = Object.create(DOMTokenList.prototype); hide(t, '_el', el); hide(t, '_at', attr); hide(t, '_n', 0); t._sync(); return t; }
def(DOMTokenList.prototype, {
  _sync() { const xs = this._list(); for (let i = 0; i < Math.max(xs.length, this._n); i++) { if (i < xs.length) hide(this, i, xs[i]); else delete this[i]; } this._n = xs.length; },
  _list() { const v = attrGet(this._el, this._at); if (!v) return []; const r = []; for (const x of v.split(/[ \t\n\f\r]+/)) if (x && r.indexOf(x) < 0) r.push(x); return r; },
  _set(xs) { attrSet(this._el, this._at, xs.join(' ')); },
  get length() { return this._list().length; }, get value() { return attrGet(this._el, this._at) || ''; }, set value(v) { attrSet(this._el, this._at, v); },
  item(i) { return this._list()[i] || null; },
  contains(t) { return this._list().indexOf(String(t)) >= 0; },
  add(...ts) { const xs = this._list(); for (let t of ts) { t = String(t); if (!t) throw domErr("Failed to execute 'add' on 'DOMTokenList': The token provided must not be empty.", 'SyntaxError'); if (/\s/.test(t)) throw domErr("Failed to execute 'add' on 'DOMTokenList': The token provided ('" + t + "') contains HTML space characters, which are not valid in tokens.", 'InvalidCharacterError'); if (xs.indexOf(t) < 0) xs.push(t); } this._set(xs); },
  remove(...ts) { const xs = this._list().filter(x => ts.map(String).indexOf(x) < 0); if (attrGet(this._el, this._at) !== null) this._set(xs); },
  toggle(t, force) { t = String(t); const has = this.contains(t); if (has && force !== true) { this.remove(t); return false; } if (!has && force !== false) { this.add(t); return true; } return has; },
  replace(a, b) { const xs = this._list(); const i = xs.indexOf(String(a)); if (i < 0) return false; xs[i] = String(b); this._set(xs.filter((x, j) => xs.indexOf(x) === j)); return true; },
  supports() { return true; },
  forEach(f, th) { this._list().forEach((x, i) => f.call(th, x, i, this)); },
  toString() { return this.value; },
  entries() { return this._list().entries(); }, keys() { return this._list().keys(); }, values() { return this._list().values(); },
});
DOMTokenList.prototype[Symbol.iterator] = function () { return this._list()[Symbol.iterator](); };

// ---------- стили в атрибуте style ----------
const CSSStyleDeclaration = iface('CSSStyleDeclaration', null);
const cssProps = ('align-content align-items align-self all animation animation-delay animation-direction animation-duration animation-fill-mode animation-iteration-count animation-name animation-play-state animation-timing-function ' +
  'aspect-ratio backdrop-filter backface-visibility background background-attachment background-blend-mode background-clip background-color background-image background-origin background-position background-repeat background-size ' +
  'block-size border border-bottom border-bottom-color border-bottom-left-radius border-bottom-right-radius border-bottom-style border-bottom-width border-collapse border-color border-image border-left border-left-color ' +
  'border-left-style border-left-width border-radius border-right border-right-color border-right-style border-right-width border-spacing border-style border-top border-top-color border-top-left-radius border-top-right-radius ' +
  'border-top-style border-top-width border-width bottom box-shadow box-sizing break-after break-before break-inside caption-side caret-color clear clip clip-path color column-count column-gap column-width columns contain content ' +
  'contain-intrinsic-size content-visibility counter-increment counter-reset cursor direction display empty-cells fill filter flex flex-basis flex-direction flex-flow flex-grow flex-shrink flex-wrap float font font-family ' +
  'font-feature-settings font-kerning font-size font-stretch font-style font-variant font-variation-settings font-weight gap grid grid-area grid-auto-columns grid-auto-flow grid-auto-rows grid-column grid-column-end grid-column-start ' +
  'grid-row grid-row-end grid-row-start grid-template grid-template-areas grid-template-columns grid-template-rows height hyphens image-rendering inline-size inset isolation justify-content justify-items justify-self left letter-spacing ' +
  'line-height list-style list-style-image list-style-position list-style-type margin margin-block margin-block-end margin-block-start margin-bottom margin-inline margin-inline-end margin-inline-start margin-left margin-right margin-top ' +
  'mask mask-image max-block-size max-height max-inline-size max-width min-block-size min-height min-inline-size min-width mix-blend-mode object-fit object-position opacity order outline outline-color outline-offset ' +
  'outline-style outline-width overflow overflow-anchor overflow-wrap overflow-x overflow-y overscroll-behavior padding padding-block padding-block-end padding-block-start padding-bottom padding-inline padding-inline-end ' +
  'padding-inline-start padding-left padding-right padding-top perspective perspective-origin place-content place-items place-self pointer-events position quotes resize right rotate row-gap scale scroll-behavior ' +
  'scroll-margin scroll-padding scroll-snap-align scroll-snap-type scrollbar-color scrollbar-gutter scrollbar-width stroke stroke-width tab-size table-layout text-align text-align-last text-decoration text-decoration-color ' +
  'text-decoration-line text-decoration-style text-indent text-overflow text-rendering text-shadow text-transform text-underline-offset top touch-action transform transform-origin transform-style transition transition-delay ' +
  'transition-duration transition-property transition-timing-function translate unicode-bidi user-select vertical-align visibility white-space widows width will-change word-break word-spacing word-wrap writing-mode z-index zoom ' +
  '-webkit-appearance -webkit-box-orient -webkit-line-clamp -webkit-mask -webkit-mask-image -webkit-text-fill-color -webkit-tap-highlight-color -webkit-user-select -webkit-font-smoothing -webkit-transform -webkit-transition').split(' ');
const camel = (p) => p.replace(/^-webkit-/, 'webkit-').replace(/-([a-z])/g, (m, c) => c.toUpperCase());
function mkStyle(el) {
  const s = Object.create(CSSStyleDeclaration.prototype); hide(s, '_el', el); hide(s, '_m', new Map()); hide(s, '_busy', false);
  if (el) s._parse(attrGet(el, 'style') || '');
  return s;
}
def(CSSStyleDeclaration.prototype, {
  _parse(t) { if (this._busy) return; this._m.clear(); for (const part of splitDecls(t)) { const i = part.indexOf(':'); if (i < 0) continue; const k = part.slice(0, i).trim(); let v = part.slice(i + 1).trim(); let pr = ''; if (/!\s*important$/i.test(v)) { pr = 'important'; v = v.replace(/\s*!\s*important$/i, ''); } if (k && v) this._m.set(k.startsWith('--') ? k : k.toLowerCase(), { v, pr }); } },
  _flush() { if (!this._el) return; this._busy = true; const t = this.cssText; if (t || attrGet(this._el, 'style') !== null) attrSet(this._el, 'style', t); this._busy = false; },
  get cssText() { const r = []; this._m.forEach((x, k) => r.push(k + ': ' + x.v + (x.pr ? ' !important' : '') + ';')); return r.join(' '); },
  set cssText(t) { this._parse(String(t)); this._flush(); },
  get length() { return this._m.size; }, item(i) { return Array.from(this._m.keys())[i] || ''; },
  getPropertyValue(k) { k = String(k); const x = this._m.get(k.startsWith('--') ? k : k.toLowerCase()); return x ? x.v : ''; },
  getPropertyPriority(k) { const x = this._m.get(String(k)); return x ? x.pr : ''; },
  setProperty(k, v, pr) { k = String(k); if (!k.startsWith('--')) k = k.toLowerCase(); if (v == null || v === '') { this._m.delete(k); } else this._m.set(k, { v: String(v).trim(), pr: pr === 'important' ? 'important' : '' }); this._flush(); },
  removeProperty(k) { k = String(k); const old = this.getPropertyValue(k); this._m.delete(k.startsWith('--') ? k : k.toLowerCase()); this._flush(); return old; },
  get cssFloat() { return this.getPropertyValue('float'); }, set cssFloat(v) { this.setProperty('float', v); },
  get parentRule() { return null; },
});
{ const d = {}; for (const p of cssProps) { const g = { get() { return this.getPropertyValue(p); }, set(v) { this.setProperty(p, v); }, enumerable: true, configurable: true };
  Object.defineProperty(d, camel(p), g); if (p.indexOf('-') >= 0) Object.defineProperty(d, p, g); if (p.startsWith('-webkit-')) Object.defineProperty(d, 'W' + camel(p).slice(1), g); } def(CSSStyleDeclaration.prototype, d); }
function splitDecls(t) { const r = []; let cur = '', q = '', depth = 0; for (const ch of t) { if (q) { if (ch === q) q = ''; cur += ch; continue; } if (ch === '"' || ch === "'") { q = ch; cur += ch; continue; } if (ch === '(') depth++; if (ch === ')') depth--; if (ch === ';' && depth === 0) { r.push(cur); cur = ''; continue; } cur += ch; } if (cur.trim()) r.push(cur); return r; }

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
function mkDataset(el) {
  const o = Object.create(DOMStringMap.prototype);
  for (const a of el[S.attrs]) if (a.n.startsWith('data-')) {
    const k = a.n.slice(5).replace(/-([a-z])/g, (m, c) => c.toUpperCase()); const n = a.n;
    Object.defineProperty(o, k, { get() { return attrGet(el, n); }, set(v) { attrSet(el, n, v); }, enumerable: true, configurable: true });
  }
  return o;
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
const formish = { get form() { return this.closest('form'); }, get labels() { return mkList(NodeList, []); }, get validity() { return { valid: true, valueMissing: false, typeMismatch: false, patternMismatch: false, tooLong: false, tooShort: false, rangeUnderflow: false, rangeOverflow: false, stepMismatch: false, badInput: false, customError: false }; },
  get validationMessage() { return ''; }, get willValidate() { return true; }, checkValidity() { return true; }, reportValidity() { return true; }, setCustomValidity() {} };
const HTMLInputElement = htmlClass('HTMLInputElement', ['input'], mix(formish, {
  get value() { return this[S.val] !== undefined ? this[S.val] : (attrGet(this, 'value') || ''); }, set value(v) { this[S.val] = v == null ? '' : String(v); this._ca = this._cf = undefined; },
  get checked() { return this._ck !== undefined ? this._ck : attrIdx(this, 'checked') >= 0; }, set checked(v) { this._ck = !!v; },
  get type() { const t = (attrGet(this, 'type') || '').toLowerCase(); return /^(hidden|text|search|tel|url|email|password|date|month|week|time|datetime-local|number|range|color|checkbox|radio|file|submit|image|reset|button)$/.test(t) ? t : 'text'; }, set type(v) { attrSet(this, 'type', v); },
  get defaultValue() { return attrGet(this, 'value') || ''; }, set defaultValue(v) { attrSet(this, 'value', v); },
  get valueAsNumber() { return parseFloat(this.value); }, select() { setCaret(this, 0, this.value.length); }, setSelectionRange(s, e) { setCaret(this, s, e); }, get selectionStart() { return caretOf(this).s; }, get selectionEnd() { return caretOf(this).e; }, get selectionDirection() { const c = caretOf(this); return c.f < c.a ? 'backward' : c.f > c.a ? 'forward' : 'none'; }, get files() { return null; },
}));
reflect(HTMLInputElement.prototype, ['name', 'placeholder', 'autocomplete', 'accept', 'alt', 'max', 'min', 'step', 'pattern', 'dirName', 'formAction', ['defaultValueAttr', 'value']]);
reflect(HTMLInputElement.prototype, ['disabled', 'required', 'readOnly', 'multiple', ['defaultChecked', 'checked'], 'indeterminateAttr'], 'bool');
reflect(HTMLInputElement.prototype, [['maxLength', 'maxlength'], ['minLength', 'minlength'], 'size'], 'int');
htmlClass('HTMLTextAreaElement', ['textarea'], mix(formish, { get value() { return this[S.val] !== undefined ? this[S.val] : textOf(this); }, set value(v) { this[S.val] = String(v); }, get type() { return 'textarea'; }, select() {}, setSelectionRange() {} }));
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
  get selected() { return this._sel !== undefined ? this._sel : attrIdx(this, 'selected') >= 0; }, set selected(v) { this._sel = !!v; }, get index() { const s = this.closest('select'); return s ? Array.from(s.querySelectorAll('option')).indexOf(this) : 0; } });
reflect(G.HTMLOptionElement.prototype, ['label']); reflect(G.HTMLOptionElement.prototype, ['disabled', ['defaultSelected', 'selected']], 'bool');
G.Option = setName(function Option(text, value, ds, sel) { const o = document.createElement('option'); if (text !== undefined) o.text = text; if (value !== undefined) o.value = value; if (ds) o.defaultSelected = true; if (sel) o.selected = true; return o; }, 'Option');
G.Option.prototype = G.HTMLOptionElement.prototype;
htmlClass('HTMLOptGroupElement', ['optgroup']); htmlClass('HTMLLabelElement', ['label']); reflect(G.HTMLLabelElement.prototype, [['htmlFor', 'for']]);
htmlClass('HTMLFormElement', ['form'], { submit() {}, requestSubmit() {}, reset() {}, checkValidity() { return true; }, reportValidity() { return true; }, get elements() { return mkList(HTMLCollection, Array.from(this.querySelectorAll('input,select,textarea,button'))); }, get length() { return this.elements.length; } });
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
        if (s[i] !== ']') { op = s[i] === '=' ? '=' : s.substr(i, 2); i += op.length; ws(); val = (s[i] === '"' || s[i] === "'") ? str() : ident(); ws(); if (/[iIsS]/.test(s[i] || '')) { ci = /[iI]/.test(s[i]); i++; ws(); } }
        if (s[i] !== ']') throw selErr(src); i++; c.attrs.push({ name, op, val, ci }); any = true; continue;
      }
      if (ch === ':') {
        i++; if (s[i] === ':') { i++; const pe = ident(); c.pseudos.push({ name: '::' + pe }); any = true; continue; }
        const name = ident().toLowerCase(); let arg = null;
        if (s[i] === '(') { i++; let depth = 1, st = i; while (i < s.length && depth) { if (s[i] === '(') depth++; else if (s[i] === ')') depth--; i++; } arg = s.slice(st, i - 1).trim(); }
        c.pseudos.push({ name, arg, sub: (name === 'not' || name === 'is' || name === 'where' || name === 'has' || name === 'matches') && arg !== null ? parseSelectorList(arg) : null, nth: /^nth-/.test(name) ? parseNth(arg) : null });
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
  return [0, parseInt(t, 10)];
}
function nthOk(nth, idx) { const [A, B] = nth; if (A === 0) return idx === B; const n = (idx - B) / A; return n >= 0 && n === Math.floor(n); }
function elSiblings(el) { const p = el[S.parent]; return p ? p[S.kids].filter(x => x[S.type] === 1) : [el]; }
function matchCompound(el, c, scope) {
  if (c.scope) return el === scope;
  if (c.tag && c.tag !== '*' && el[S.name] !== c.tag && el[S.name].toLowerCase() !== c.tag) return false;
  for (const id of c.ids) if (attrGet(el, 'id') !== id) return false;
  for (const k of c.classes) if (!hasClass(el, k)) return false;
  for (const a of c.attrs) {
    let v = attrGet(el, a.name); if (v === null) return false; if (!a.op) continue;
    let w = a.val; if (a.ci) { v = v.toLowerCase(); w = w.toLowerCase(); }
    switch (a.op) {
      case '=': if (v !== w) return false; break; case '~=': if (v.split(/\s+/).indexOf(w) < 0) return false; break; case '|=': if (v !== w && !v.startsWith(w + '-')) return false; break;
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
    case 'has': { let r = false; walk(el, n => { if (n[S.type] === 1 && p.sub.some(g => matchComplex(n, g, g.length - 1, el))) { r = true; return false; } }); return r; }
    case 'scope': return el === scope || (scope && scope[S.type] !== 1 && el === document.documentElement);
    case 'root': return el === el[S.doc].documentElement;
    case 'first-child': return elSiblings(el)[0] === el;
    case 'last-child': { const s = elSiblings(el); return s[s.length - 1] === el; }
    case 'only-child': return elSiblings(el).length === 1;
    case 'first-of-type': return elSiblings(el).filter(x => x[S.name] === el[S.name])[0] === el;
    case 'last-of-type': { const s = elSiblings(el).filter(x => x[S.name] === el[S.name]); return s[s.length - 1] === el; }
    case 'only-of-type': return elSiblings(el).filter(x => x[S.name] === el[S.name]).length === 1;
    case 'nth-child': return nthOk(p.nth, elSiblings(el).indexOf(el) + 1);
    case 'nth-last-child': { const s = elSiblings(el); return nthOk(p.nth, s.length - s.indexOf(el)); }
    case 'nth-of-type': return nthOk(p.nth, elSiblings(el).filter(x => x[S.name] === el[S.name]).indexOf(el) + 1);
    case 'nth-last-of-type': { const s = elSiblings(el).filter(x => x[S.name] === el[S.name]); return nthOk(p.nth, s.length - s.indexOf(el)); }
    case 'empty': return !kidsOf(el).some(x => x[S.type] === 1 || (x[S.type] === 3 && x[S.data]));
    case 'defined': return el[S.ce] !== 'undefined' && el[S.ce] !== 'failed';
    case 'checked': return !!el.checked || !!el.selected;
    case 'disabled': return attrIdx(el, 'disabled') >= 0; case 'enabled': return attrIdx(el, 'disabled') < 0;
    case 'link': case 'any-link': return (el[S.name] === 'a' || el[S.name] === 'area') && attrIdx(el, 'href') >= 0;
    case 'focus': case 'focus-visible': return document._active === el;
    case 'focus-within': return !!document._active && isAncestor(el, document._active);
    case 'host': return false;
    case 'hover': case 'active': case 'visited': case 'target': case 'fullscreen': case 'popover-open': case 'modal': case 'autofill': case 'placeholder-shown': case 'indeterminate': case 'invalid': case 'user-invalid': return false;
    case 'valid': case 'optional': return true; case 'required': return attrIdx(el, 'required') >= 0; case 'read-only': return attrIdx(el, 'readonly') >= 0; case 'read-write': return attrIdx(el, 'readonly') < 0;
    case 'lang': return (el.closest('[lang]') || el).getAttribute('lang') === p.arg;
    default:
      if (p.name.startsWith('::') || p.name.startsWith('-webkit-') || p.name.startsWith('-moz-')) return false;
      throw selErr(':' + p.name);
  }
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
  appendText(t) { const p = this.cur(); const k = p[S.kids]; const last = k[k.length - 1]; if (last && last[S.type] === 3) { last[S.data] += t; return; } const n = Object.create(Text.prototype); n[S.type] = 3; n[S.parent] = null; n[S.doc] = this.doc; n[S.data] = t; this.append(n); },
  comment(t) { const n = Object.create(Comment.prototype); n[S.type] = 8; n[S.parent] = null; n[S.doc] = this.doc; n[S.data] = t; if (!this.ctx && !this.html) { insertNodes(this.doc, [n], null, true); return; } this.append(n); },
  start(name, attrs, selfClose) {
    const top = this.stack[this.stack.length - 1];
    const inForeign = top && top[S.ns] && top[S.ns] !== HTML_NS && !(top[S.ns] === SVG_NS && (top[S.name] === 'foreignObject' || top[S.name] === 'desc' || top[S.name] === 'title'));
    const al = []; for (let i = 0; i < attrs.length; i += 2) al.push({ n: attrs[i], v: attrs[i + 1], ns: null });
    if (!this.ctx) {
      if (name === 'html') { if (!this.html) { this.ensureHtml(); for (const a of al) this.html[S.attrs].push(a); } else for (const a of al) if (attrIdx(this.html, a.n) < 0) this.html[S.attrs].push(a); return null; }
      if (name === 'head') { if (!this.head) { this.ensureHtml(); this.head = createElement(this.doc, 'head', HTML_NS, null, al); this.append(this.head, this.html); this.stack = [this.html, this.head]; } return null; }
      if (name === 'body') { if (!this.body) { this.ensureHead(); this.body = createElement(this.doc, 'body', HTML_NS, null, al); this.append(this.body, this.html); this.stack = [this.html, this.body]; } else for (const a of al) if (attrIdx(this.body, a.n) < 0) this.body[S.attrs].push(a); return null; }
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

// ---------- хранилища и куки ----------
const Storage = iface('Storage', null);
function mkStorage() { const s = Object.create(Storage.prototype); hide(s, '_m', new Map()); return s; }
def(Storage.prototype, {
  get length() { return this._m.size; }, key(i) { return Array.from(this._m.keys())[i] ?? null; },
  getItem(k) { k = String(k); return this._m.has(k) ? this._m.get(k) : null; },
  setItem(k, v) { this._m.set(String(k), String(v)); }, removeItem(k) { this._m.delete(String(k)); }, clear() { this._m.clear(); },
});
const localStorage = mkStorage(), sessionStorage = mkStorage();
const cookies = new Map();
function cookieGet() { const now = Date.now(); const r = []; cookies.forEach((c, k) => { if (c.exp && c.exp < now) cookies.delete(k); else r.push(c.name ? c.name + '=' + c.value : c.value); }); return r.join('; '); }
function cookieSet(s) {
  const parts = s.split(';'); const nv = parts[0]; const i = nv.indexOf('=');
  const name = (i >= 0 ? nv.slice(0, i) : '').trim(), value = (i >= 0 ? nv.slice(i + 1) : nv).trim();
  let exp = 0;
  for (const p of parts.slice(1)) { const j = p.indexOf('='); const k = (j >= 0 ? p.slice(0, j) : p).trim().toLowerCase(); const v = j >= 0 ? p.slice(j + 1).trim() : '';
    if (k === 'max-age') exp = Date.now() + (+v) * 1000 || 1; else if (k === 'expires' && !exp) { const t = Date.parse(v); if (!isNaN(t)) exp = t || 1; } }
  if (exp && exp <= Date.now()) { cookies.delete(name); return; }
  cookies.set(name, { name, value, exp });
}

// ---------- сеть (пока без сети) ----------
const Headers = iface('Headers', null, function Headers(init) {
  hide(this, '_l', []);
  if (init) { if (init instanceof Headers) init.forEach((v, k) => this.append(k, v)); else if (typeof init[Symbol.iterator] === 'function') { for (const [k, v] of init) this.append(k, v); } else for (const k of Object.keys(init)) this.append(k, init[k]); }
});
def(Headers.prototype, {
  append(k, v) { k = String(k).toLowerCase(); v = String(v).trim(); const x = this._l.find(y => y[0] === k); if (x) x[1] += ', ' + v; else this._l.push([k, v]); },
  set(k, v) { k = String(k).toLowerCase(); const x = this._l.find(y => y[0] === k); if (x) x[1] = String(v).trim(); else this._l.push([k, String(v).trim()]); },
  get(k) { const x = this._l.find(y => y[0] === String(k).toLowerCase()); return x ? x[1] : null; }, has(k) { return this._l.some(y => y[0] === String(k).toLowerCase()); },
  delete(k) { this._l = this._l.filter(y => y[0] !== String(k).toLowerCase()); }, getSetCookie() { return []; },
  forEach(f, th) { for (const [k, v] of this._l.slice().sort((a, b) => a[0] < b[0] ? -1 : 1)) f.call(th, v, k, this); },
  keys() { return this._l.map(x => x[0]).sort()[Symbol.iterator](); }, values() { return this._l.slice().sort((a, b) => a[0] < b[0] ? -1 : 1).map(x => x[1])[Symbol.iterator](); }, entries() { return this._l.slice().sort((a, b) => a[0] < b[0] ? -1 : 1).map(x => x.slice())[Symbol.iterator](); },
});
Headers.prototype[Symbol.iterator] = Headers.prototype.entries;
// ---------- Потоки (Streams): ReadableStream, WritableStream, TransformStream, TextEncoder/DecoderStream ----------
function capP() { let res, rej; const p = new Promise((a, b) => { res = a; rej = b; }); return { p, res, rej }; }
const noopF = () => {};
function sizeOf(st, c) { return st.size ? st.size(c) : 1; }
function hwmOf(v, d) { if (v === undefined) return d; v = Number(v); if (v !== v || v < 0) throw new RangeError('Invalid highWaterMark'); return v; }
function rsDesired(st) { return st.state === 'errored' ? null : st.state === 'closed' ? 0 : st.hwm - st.qs; }
function rsShouldPull(st) { if (st.state !== 'readable' || st.closeReq || !st.started) return false; if (st.reader && st.reqs.length > 0) return true; return rsDesired(st) > 0; }
function rsPull(st) {
  if (!rsShouldPull(st)) return;
  if (st.pulling) { st.again = true; return; }
  st.pulling = true;
  let r; try { r = st.src.pull ? st.src.pull.call(st.src, st.ctl) : undefined; } catch (e) { st.pulling = false; rsError(st, e); return; }
  Promise.resolve(r).then(() => { st.pulling = false; if (st.again) { st.again = false; rsPull(st); } }, e => rsError(st, e));
}
function rsClose(st) {
  if (st.state !== 'readable') return;
  st.state = 'closed';
  if (st.reader) { st.reader._c.res(); for (const q of st.reqs) q.res({ value: undefined, done: true }); st.reqs = []; }
}
function rsError(st, e) {
  if (st.state !== 'readable') return;
  st.state = 'errored'; st.err = e; st.q = []; st.qs = 0;
  if (st.reader) { st.reader._c.rej(e); st.reader._c.p.catch(noopF); for (const q of st.reqs) q.rej(e); st.reqs = []; }
}
function rsEnqueue(st, chunk) {
  if (st.closeReq || st.state !== 'readable') throw new TypeError('Invalid state: Controller is already closed');
  if (st.bytes && !ArrayBuffer.isView(chunk)) throw new TypeError('chunk must be an ArrayBufferView');
  if (st.reader && st.reqs.length) st.reqs.shift().res({ value: chunk, done: false });
  else {
    let sz; try { sz = Number(sizeOf(st, chunk)); if (sz !== sz || sz < 0 || sz === Infinity) throw new RangeError('The return value of a queuing strategy\'s size function must be a finite, non-NaN, non-negative number'); } catch (e) { rsError(st, e); throw e; }
    st.q.push({ chunk, sz }); st.qs += sz;
  }
  rsPull(st);
}
function rsRead(st) {
  st.disturbed = true;
  if (st.state === 'closed') return Promise.resolve({ value: undefined, done: true });
  if (st.state === 'errored') return Promise.reject(st.err);
  if (st.q.length) {
    const e = st.q.shift(); st.qs -= e.sz;
    if (st.closeReq && !st.q.length) rsClose(st); else rsPull(st);
    return Promise.resolve({ value: e.chunk, done: false });
  }
  const c = capP(); st.reqs.push(c); rsPull(st); return c.p;
}
function rsCancel(st, reason) {
  st.disturbed = true;
  if (st.state === 'closed') return Promise.resolve();
  if (st.state === 'errored') return Promise.reject(st.err);
  rsClose(st); st.q = []; st.qs = 0;
  let r; try { r = st.src.cancel ? st.src.cancel.call(st.src, reason) : undefined; } catch (e) { return Promise.reject(e); }
  return Promise.resolve(r).then(() => undefined);
}
const ReadableStreamDefaultController = iface('ReadableStreamDefaultController', null);
const ReadableByteStreamController = iface('ReadableByteStreamController', null);
for (const C of [ReadableStreamDefaultController, ReadableByteStreamController]) def(C.prototype, {
  get desiredSize() { return rsDesired(this._st); },
  enqueue(c) { rsEnqueue(this._st, c); },
  close() { const st = this._st; if (st.closeReq || st.state !== 'readable') throw new TypeError('Invalid state: Controller is already closed'); st.closeReq = true; if (!st.q.length) rsClose(st); },
  error(e) { rsError(this._st, e); },
});
def(ReadableByteStreamController.prototype, { get byobRequest() { return null; } });
const ReadableStream = iface('ReadableStream', null, function ReadableStream(src, strat) {
  src = src === undefined ? {} : src; strat = strat || {};
  const type = src.type; if (type !== undefined && String(type) !== 'bytes') throw new RangeError("Failed to construct 'ReadableStream': The underlying source's type must be 'bytes'");
  const bytes = type !== undefined;
  const st = { state: 'readable', q: [], qs: 0, hwm: 1, size: null, reader: null, reqs: [], started: false, pulling: false, again: false, closeReq: false, err: undefined, src, ctl: null, bytes, disturbed: false };
  st.hwm = hwmOf(strat.highWaterMark, bytes ? 0 : 1); st.size = bytes ? c => c.byteLength : strat.size || null;
  hide(this, '_s', st);
  const ctl = Object.create((bytes ? ReadableByteStreamController : ReadableStreamDefaultController).prototype); hide(ctl, '_st', st); st.ctl = ctl;
  let r; try { r = src.start ? src.start.call(src, ctl) : undefined; } catch (e) { rsError(st, e); return; }
  Promise.resolve(r).then(() => { st.started = true; rsPull(st); }, e => rsError(st, e));
});
const ReadableStreamDefaultReader = iface('ReadableStreamDefaultReader', null, function ReadableStreamDefaultReader(stream) {
  if (!(stream instanceof ReadableStream)) throw new TypeError("Failed to construct 'ReadableStreamDefaultReader': parameter 1 is not of type 'ReadableStream'.");
  const st = stream._s; if (st.reader) throw new TypeError('ReadableStreamDefaultReader constructor can only accept readable streams that are not yet locked to a reader');
  st.reader = this; hide(this, '_st', st); const c = capP(); c.p.catch(noopF); hide(this, '_c', c);
  if (st.state === 'closed') c.res(); else if (st.state === 'errored') c.rej(st.err);
});
def(ReadableStreamDefaultReader.prototype, {
  get closed() { return this._c.p; },
  read() { const st = this._st; if (st.reader !== this) return Promise.reject(new TypeError('This readable stream reader has been released and cannot be used to read from its previous owner stream')); return rsRead(st); },
  cancel(r) { const st = this._st; if (st.reader !== this) return Promise.reject(new TypeError('This readable stream reader has been released and cannot be used to cancel its previous owner stream')); return rsCancel(st, r); },
  releaseLock() {
    const st = this._st; if (st.reader !== this) return;
    const e = new TypeError('Reader was released');
    for (const q of st.reqs) q.rej(e); st.reqs = [];
    if (st.state === 'readable') { const c = capP(); c.rej(e); c.p.catch(noopF); this._c = c; } else this._c.p.catch(noopF);
    st.reader = null;
  },
});
def(ReadableStream.prototype, {
  get locked() { return !!this._s.reader; },
  getReader(o) { if (o && o.mode === 'byob') throw new TypeError("Failed to execute 'getReader' on 'ReadableStream': BYOB readers are not supported"); return new ReadableStreamDefaultReader(this); },
  cancel(r) { if (this._s.reader) return Promise.reject(new TypeError('Cannot cancel a stream that already has a reader')); return rsCancel(this._s, r); },
  tee() {
    const r = this.getReader(); let reading = false, again = false, c1 = false, c2 = false, k1, k2, rs1, rs2; const done = capP();
    const pull = () => {
      if (reading) { again = true; return Promise.resolve(); }
      reading = true;
      r.read().then(x => {
        reading = false;
        if (x.done) { if (!c1) k1.close(); if (!c2) k2.close(); done.res(); return; }
        if (!c1) k1.enqueue(x.value); if (!c2) k2.enqueue(x.value);
        if (again) { again = false; pull(); }
      }, noopF);
      return Promise.resolve();
    };
    const cancel = (n) => (reason) => {
      if (n === 1) { c1 = true; rs1 = reason; } else { c2 = true; rs2 = reason; }
      if (c1 && c2) r.cancel([rs1, rs2]).then(done.res, done.rej);
      return done.p;
    };
    const b1 = new ReadableStream({ start(c) { k1 = c; }, pull, cancel: cancel(1) }), b2 = new ReadableStream({ start(c) { k2 = c; }, pull, cancel: cancel(2) });
    r.closed.catch(e => { k1.error(e); k2.error(e); if (!c1 || !c2) done.res(); });
    return [b1, b2];
  },
  pipeTo(dest, o) {
    o = o || {};
    if (!(dest instanceof WritableStream)) return Promise.reject(new TypeError("Failed to execute 'pipeTo' on 'ReadableStream': parameter 1 is not of type 'WritableStream'."));
    if (this._s.reader) return Promise.reject(new TypeError('ReadableStream is locked'));
    if (dest._s.writer) return Promise.reject(new TypeError('WritableStream is locked'));
    const reader = this.getReader(), writer = dest.getWriter(), rs = this._s, ws = dest._s, sig = o.signal;
    return new Promise((res, rej) => {
      let over = false, last = Promise.resolve(), rd = Promise.resolve();
      const fin = (err, isErr) => { if (over) return; over = true; if (sig) sig.removeEventListener('abort', onAbort); writer.releaseLock(); reader.releaseLock(); isErr ? rej(err) : res(); };
      const shutdownWith = (action, err, isErr) => { if (over) return; over = true; if (sig) sig.removeEventListener('abort', onAbort); rd.then(noopF, noopF).then(() => last).then(noopF, noopF).then(() => action ? action() : undefined).then(() => { writer.releaseLock(); reader.releaseLock(); isErr ? rej(err) : res(); }, e => { writer.releaseLock(); reader.releaseLock(); rej(e); }); };
      const onAbort = () => {
        const e = sig.reason !== undefined ? sig.reason : new DOMException('This operation was aborted', 'AbortError');
        const acts = []; if (!o.preventAbort) acts.push(() => ws.state === 'writable' ? writer.abort(e) : undefined); if (!o.preventCancel) acts.push(() => rs.state === 'readable' ? reader.cancel(e) : undefined);
        shutdownWith(() => Promise.all(acts.map(f => f())), e, true);
      };
      if (sig) { if (sig.aborted) { onAbort(); return; } sig.addEventListener('abort', onAbort); }
      reader.closed.then(() => { if (!o.preventClose) shutdownWith(() => ws.state === 'errored' ? Promise.reject(ws.err) : ws.state === 'writable' || ws.closeReq ? writer.close() : undefined); else shutdownWith(null); }, e => { if (!o.preventAbort) shutdownWith(() => writer.abort(e), e, true); else shutdownWith(null, e, true); });
      writer.closed.then(() => { if (over) return; const e = new TypeError('the destination writable stream closed before all data could be piped to it'); if (!o.preventCancel) shutdownWith(() => reader.cancel(e), e, true); else shutdownWith(null, e, true); }, e => { if (!o.preventCancel) shutdownWith(() => reader.cancel(e), e, true); else shutdownWith(null, e, true); });
      const loop = () => {
        if (over) return;
        writer.ready.then(() => { if (over) return; rd = reader.read().then(x => { if (x.done) return; last = writer.write(x.value); last.catch(noopF); loop(); }); return rd; }).catch(noopF);
      };
      loop();
    });
  },
  pipeThrough(pair, o) {
    if (!pair || !pair.readable || !pair.writable) throw new TypeError("Failed to execute 'pipeThrough' on 'ReadableStream': parameter 1 is not of type 'ReadableWritablePair'.");
    if (this._s.reader) throw new TypeError('Failed to execute \'pipeThrough\' on \'ReadableStream\': Cannot pipe a locked stream');
    this.pipeTo(pair.writable, o).catch(noopF); return pair.readable;
  },
  values(o) {
    const reader = this.getReader(), keep = o && o.preventCancel;
    const it = { next() { return reader.read().then(x => { if (x.done) reader.releaseLock(); return x; }, e => { reader.releaseLock(); throw e; }); },
      return(v) { if (!keep) { const p = reader.cancel(v); reader.releaseLock(); return p.then(() => ({ value: v, done: true })); } reader.releaseLock(); return Promise.resolve({ value: v, done: true }); } };
    it[Symbol.asyncIterator] = function () { return this; }; return it;
  },
});
ReadableStream.prototype[Symbol.asyncIterator] = ReadableStream.prototype.values;
ReadableStream.from = function (src) {
  let it; const sync = src != null && typeof src[Symbol.iterator] === 'function' && typeof src[Symbol.asyncIterator] !== 'function';
  if (src != null && typeof src[Symbol.asyncIterator] === 'function') it = src[Symbol.asyncIterator](); else if (src != null && typeof src[Symbol.iterator] === 'function') it = src[Symbol.iterator](); else throw new TypeError('ReadableStream.from requires an iterable');
  return new ReadableStream({
    pull(c) { return Promise.resolve(it.next()).then(x => { if (x.done) c.close(); else return Promise.resolve(sync ? x.value : x.value).then(v => c.enqueue(v)); }); },
    cancel(r) { return it.return ? Promise.resolve(it.return(r)).then(() => undefined) : undefined; },
  }, { highWaterMark: 0 });
};
// ---- WritableStream ----
function wsBp(st) { return st.hwm - st.qs <= 0; }
function wsUpdateBp(st) {
  const bp = wsBp(st) || st.closeReq; // закрываемый поток считается заполненным
  if (st.writer && bp !== st.bp) { if (bp) st.writer._r = capP(); else st.writer._r.res(); }
  st.bp = bp;
}
function wsError(st, e) {
  if (st.state === 'errored' || st.state === 'closed') return;
  st.state = 'errored'; st.err = e;
  for (const w of st.q) w.d.rej(e); st.q = []; st.qs = 0;
  if (st.closeReq) { st.closeReq.rej(e); st.closeReq = null; }
  if (st.writer) { st.writer._c.rej(e); st.writer._c.p.catch(noopF); st.writer._r.rej(e); st.writer._r.p.catch(noopF); }
}
function wsProcess(st) {
  if (st.writing || !st.started || st.state !== 'writable' && st.state !== 'closing') return;
  if (st.q.length) {
    const w = st.q[0]; st.writing = true;
    let r; try { r = st.sink.write ? st.sink.write.call(st.sink, w.chunk, st.ctl) : undefined; } catch (e) { st.writing = false; wsError(st, e); return; }
    Promise.resolve(r).then(() => { st.writing = false; if (st.state === 'errored') return; st.q.shift(); st.qs -= w.sz; w.d.res(); wsUpdateBp(st); wsProcess(st); }, e => { st.writing = false; wsError(st, e); });
    return;
  }
  if (st.closeReq && st.state === 'closing' && !st.closing) {
    st.closing = true; const d = st.closeReq;
    let r; try { r = st.sink.close ? st.sink.close.call(st.sink) : undefined; } catch (e) { wsError(st, e); return; }
    Promise.resolve(r).then(() => { if (st.state === 'errored') return; st.state = 'closed'; st.closeReq = null; d.res(); if (st.writer) st.writer._c.res(); }, e => wsError(st, e));
  }
}
const WritableStreamDefaultController = iface('WritableStreamDefaultController', null);
def(WritableStreamDefaultController.prototype, { error(e) { if (this._st.state === 'writable' || this._st.state === 'closing') wsError(this._st, e); }, get signal() { return this._st.abortCtl.signal; } });
const WritableStream = iface('WritableStream', null, function WritableStream(sink, strat) {
  sink = sink === undefined ? {} : sink; strat = strat || {};
  if (sink.type !== undefined) throw new RangeError('Invalid type is specified');
  const st = { state: 'writable', err: undefined, sink, hwm: hwmOf(strat.highWaterMark, 1), size: strat.size || null, q: [], qs: 0, writing: false, closeReq: null, closing: false, writer: null, started: false, bp: false, ctl: null, abortCtl: new AbortController() };
  hide(this, '_s', st);
  const ctl = Object.create(WritableStreamDefaultController.prototype); hide(ctl, '_st', st); st.ctl = ctl;
  st.bp = wsBp(st);
  let r; try { r = sink.start ? sink.start.call(sink, ctl) : undefined; } catch (e) { wsError(st, e); return; }
  Promise.resolve(r).then(() => { st.started = true; wsProcess(st); }, e => wsError(st, e));
});
const WritableStreamDefaultWriter = iface('WritableStreamDefaultWriter', null, function WritableStreamDefaultWriter(stream) {
  if (!(stream instanceof WritableStream)) throw new TypeError("Failed to construct 'WritableStreamDefaultWriter': parameter 1 is not of type 'WritableStream'.");
  const st = stream._s; if (st.writer) throw new TypeError('Failed to construct \'WritableStreamDefaultWriter\': Cannot create a writer for a locked stream');
  st.writer = this; hide(this, '_st', st);
  const c = capP(), r = capP(); c.p.catch(noopF); r.p.catch(noopF); hide(this, '_c', c); hide(this, '_r', r);
  if (st.state === 'errored') { c.rej(st.err); r.rej(st.err); } else if (st.state === 'closed') { c.res(); r.res(); } else if (!st.bp && !st.closeReq) r.res();
});
def(WritableStreamDefaultWriter.prototype, {
  get closed() { return this._c.p; }, get ready() { return this._r.p; },
  get desiredSize() { const st = this._st; return st.state === 'errored' ? null : st.state === 'closed' ? 0 : st.hwm - st.qs; },
  write(chunk) {
    const st = this._st; if (st.writer !== this) return Promise.reject(new TypeError('This writable stream writer has been released and cannot be used to monitor the stream\'s state'));
    if (st.state === 'errored') return Promise.reject(st.err);
    if (st.state !== 'writable') return Promise.reject(new TypeError('Cannot write to a closing or closed writable stream'));
    let sz = 1; try { if (st.size) sz = Number(st.size(chunk)); } catch (e) { wsError(st, e); return Promise.reject(e); }
    const d = capP(); st.q.push({ chunk, sz, d }); st.qs += sz; wsUpdateBp(st); wsProcess(st); return d.p;
  },
  close() {
    const st = this._st; if (st.writer !== this) return Promise.reject(new TypeError('Writer released'));
    if (st.state === 'errored') return Promise.reject(st.err);
    if (st.state !== 'writable') return Promise.reject(new TypeError('Cannot close a closing or closed writable stream'));
    st.state = 'closing'; st.closeReq = capP(); wsUpdateBp(st); wsProcess(st); return st.closeReq.p;
  },
  abort(reason) {
    const st = this._st; if (st.writer !== this) return Promise.reject(new TypeError('Writer released'));
    return wsAbort(st, reason);
  },
  releaseLock() {
    const st = this._st; if (st.writer !== this) return;
    const e = new TypeError('Writer was released and can no longer be used to monitor the stream\'s closedness');
    const c = capP(), r = capP(); c.rej(e); r.rej(e); c.p.catch(noopF); r.p.catch(noopF); this._c = c; this._r = r; st.writer = null;
  },
});
function wsAbort(st, reason) {
  if (st.state === 'closed' || st.state === 'errored') return Promise.resolve();
  try { st.abortCtl.abort(reason); } catch (e) {}
  const was = st.state; wsError(st, reason);
  let r; try { r = st.sink.abort ? st.sink.abort.call(st.sink, reason) : undefined; } catch (e) { return Promise.reject(e); }
  return Promise.resolve(r).then(() => undefined);
}
def(WritableStream.prototype, {
  get locked() { return !!this._s.writer; },
  getWriter() { return new WritableStreamDefaultWriter(this); },
  abort(r) { if (this._s.writer) return Promise.reject(new TypeError('Cannot abort a stream that already has a writer')); return wsAbort(this._s, r); },
  close() { if (this._s.writer) return Promise.reject(new TypeError('Cannot close a stream that already has a writer')); const w = new WritableStreamDefaultWriter(this); const p = w.close(); w.releaseLock(); return p; },
});
// ---- TransformStream ----
const TransformStreamDefaultController = iface('TransformStreamDefaultController', null);
def(TransformStreamDefaultController.prototype, {
  get desiredSize() { return rsDesired(this._t.rs); },
  enqueue(c) { tsEnqueue(this._t, c); },
  error(e) { tsError(this._t, e); },
  terminate() { const t = this._t; rsClose(t.rs); t.rs.q = []; t.rs.qs = 0; const e = new TypeError('TransformStream terminated'); wsError(t.ws, e); tsBp(t, false); },
});
function tsBp(t, b) { if (t.bp === b) return; if (t.bpP) t.bpP.res(); t.bp = b; t.bpP = b ? capP() : null; if (!b) { /* снято */ } }
function tsEnqueue(t, c) {
  const rs = t.rs; if (rs.closeReq || rs.state !== 'readable') throw new TypeError('Invalid state: Controller is already closed');
  try { rsEnqueue(rs, c); } catch (e) { tsError(t, e); throw rs.err; }
  const bp = rsDesired(rs) <= 0; if (bp !== t.bp) tsBp(t, bp);
}
function tsError(t, e) { rsError(t.rs, e); wsError(t.ws, e); tsBp(t, false); }
const TransformStream = iface('TransformStream', null, function TransformStream(tr, ws, rs) {
  tr = tr === undefined ? {} : tr; ws = ws || {}; rs = rs || {};
  if (tr.readableType !== undefined || tr.writableType !== undefined) throw new RangeError('Invalid type is specified');
  const t = { rs: null, ws: null, bp: true, bpP: capP(), ctl: null };
  const ctl = Object.create(TransformStreamDefaultController.prototype); hide(ctl, '_t', t); t.ctl = ctl;
  const started = capP();
  const readable = new ReadableStream({
    start() { return started.p; },
    pull() { tsBp(t, false); return Promise.resolve(); },
    cancel(r) { tsError(t, r); return Promise.resolve(); },
  }, { highWaterMark: hwmOf(rs.highWaterMark, 0), size: rs.size });
  const writable = new WritableStream({
    start() { return started.p; },
    write(chunk) {
      if (t.ws.state === 'errored') throw t.ws.err;
      const run = () => { if (!tr.transform) { tsEnqueue(t, chunk); return; } return tr.transform.call(tr, chunk, ctl); };
      return t.bp ? t.bpP.p.then(run) : Promise.resolve().then(run);
    },
    close() { let r; try { r = tr.flush ? tr.flush.call(tr, ctl) : undefined; } catch (e) { tsError(t, e); throw e; } return Promise.resolve(r).then(() => { if (t.rs.state === 'readable') { t.rs.closeReq = true; if (!t.rs.q.length) rsClose(t.rs); } }, e => { tsError(t, e); throw e; }); },
    abort(r) { tsError(t, r); },
  }, { highWaterMark: hwmOf(ws.highWaterMark, 1), size: ws.size });
  t.rs = readable._s; t.ws = writable._s;
  hide(this, '_t', t); hide(this, '_r', readable); hide(this, '_w', writable);
  let sr; try { sr = tr.start ? tr.start.call(tr, ctl) : undefined; } catch (e) { tsError(t, e); started.res(); return; }
  Promise.resolve(sr).then(started.res, e => { tsError(t, e); started.res(); });
});
def(TransformStream.prototype, { get readable() { return this._r; }, get writable() { return this._w; } });
// ---- TextEncoder/Decoder (обёртки над встроенными) ----
const nativeTE = G.TextEncoder, nativeTD = G.TextDecoder;
const TEncoder = iface('TextEncoder', null, function TextEncoder() { if (!new.target) throw new TypeError("Class constructor TextEncoder cannot be invoked without 'new'"); });
def(TEncoder.prototype, {
  get encoding() { return 'utf-8'; },
  encode(s) { return teNative.encode(s === undefined ? '' : String(s)); },
  encodeInto(s, dst) {
    s = String(s); let read = 0, written = 0;
    for (const ch of s) { const b = teNative.encode(ch); if (written + b.length > dst.length) break; dst.set(b, written); written += b.length; read += ch.length; }
    return { read, written };
  },
});
const teNative = new nativeTE();
const TD_LABELS = { 'utf-8': 'utf-8', utf8: 'utf-8', 'unicode-1-1-utf-8': 'utf-8', 'utf-16le': 'utf-16le', 'utf-16': 'utf-16le', 'ucs-2': 'utf-16le', 'utf-16be': 'utf-16be', latin1: 'windows-1252', 'iso-8859-1': 'windows-1252', 'windows-1252': 'windows-1252', ascii: 'windows-1252', 'us-ascii': 'windows-1252', l1: 'windows-1252' };
const W1252 = [0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178];
const tdNative = new nativeTD();
function u8of(x) { return x instanceof ArrayBuffer ? new Uint8Array(x) : ArrayBuffer.isView(x) ? new Uint8Array(x.buffer, x.byteOffset, x.byteLength) : null; }
// сколько байт в хвосте — начало незавершённого знака UTF-8
function utf8Tail(b) {
  const n = b.length; for (let k = 1; k <= 3 && k <= n; k++) { const c = b[n - k]; if ((c & 0xC0) === 0x80) continue; const need = c >= 0xF0 ? 4 : c >= 0xE0 ? 3 : c >= 0xC0 ? 2 : 1; return need > k ? k : 0; } return 0;
}
function utf8Valid(b) {
  for (let i = 0; i < b.length;) {
    const c = b[i]; let n = 0, min = 0;
    if (c < 0x80) { i++; continue; } else if (c >= 0xC2 && c <= 0xDF) { n = 1; min = 0x80; } else if (c >= 0xE0 && c <= 0xEF) { n = 2; min = 0x800; } else if (c >= 0xF0 && c <= 0xF4) { n = 3; min = 0x10000; } else return false;
    if (i + n >= b.length) return false;
    let cp = c & (0x3F >> n);
    for (let k = 1; k <= n; k++) { const d = b[i + k]; if ((d & 0xC0) !== 0x80) return false; cp = (cp << 6) | (d & 0x3F); }
    if (cp < min || cp > 0x10FFFF || (cp >= 0xD800 && cp <= 0xDFFF)) return false; i += n + 1;
  } return true;
}
const TDecoder = iface('TextDecoder', null, function TextDecoder(label, o) {
  if (!new.target) throw new TypeError("Class constructor TextDecoder cannot be invoked without 'new'");
  label = label === undefined ? 'utf-8' : String(label).trim().toLowerCase(); const enc = TD_LABELS[label];
  if (!enc) throw new RangeError("Failed to construct 'TextDecoder': The encoding label provided ('" + label + "') is invalid.");
  o = o || {}; hide(this, '_e', enc); hide(this, '_f', !!o.fatal); hide(this, '_ib', !!o.ignoreBOM); hide(this, '_p', null); hide(this, '_bom', false);
});
def(TDecoder.prototype, {
  get encoding() { return this._e; }, get fatal() { return this._f; }, get ignoreBOM() { return this._ib; },
  decode(input, o) {
    let b = input === undefined ? new Uint8Array(0) : u8of(input);
    if (!b) throw new TypeError("Failed to execute 'decode' on 'TextDecoder': The provided value is not of type '(ArrayBuffer or ArrayBufferView)'.");
    const stream = !!(o && o.stream);
    if (this._p) { const c = new Uint8Array(this._p.length + b.length); c.set(this._p); c.set(b, this._p.length); b = c; this._p = null; }
    const enc = this._e; let s;
    if (enc === 'utf-8') {
      if (stream) { const k = utf8Tail(b); if (k) { this._p = b.slice(b.length - k); b = b.subarray(0, b.length - k); } }
      if (this._f && !utf8Valid(b)) { this._p = null; this._bom = false; throw new TypeError("Failed to execute 'decode' on 'TextDecoder': The encoded data was not valid for encoding utf-8"); }
      let skip = 0; if (!this._bom && !this._ib && b.length >= 3 && b[0] === 0xEF && b[1] === 0xBB && b[2] === 0xBF) skip = 3;
      s = tdNative.decode(skip ? b.subarray(skip) : b);
      if (this._ib && b.length >= 3 && b[0] === 0xEF && b[1] === 0xBB && b[2] === 0xBF && !this._bom) s = '﻿' + tdNative.decode(b.subarray(3));
    } else if (enc === 'utf-16le' || enc === 'utf-16be') {
      if (stream && b.length % 2) { this._p = b.slice(b.length - 1); b = b.subarray(0, b.length - 1); }
      const parts = []; let i = 0; const le = enc === 'utf-16le';
      if (!this._bom && !this._ib && b.length >= 2 && (le ? b[0] === 0xFF && b[1] === 0xFE : b[0] === 0xFE && b[1] === 0xFF)) i = 2;
      for (; i + 1 < b.length; i += 2) parts.push(le ? b[i] | (b[i + 1] << 8) : (b[i] << 8) | b[i + 1]);
      if (b.length % 2 && !stream) parts.push(0xFFFD);
      s = ''; for (let j = 0; j < parts.length; j += 8192) s += String.fromCharCode.apply(null, parts.slice(j, j + 8192));
    } else {
      s = ''; const parts = []; for (let i = 0; i < b.length; i++) { const c = b[i]; parts.push(c >= 0x80 && c < 0xA0 ? W1252[c - 0x80] : c); }
      for (let j = 0; j < parts.length; j += 8192) s += String.fromCharCode.apply(null, parts.slice(j, j + 8192));
    }
    if (b.length || !stream) this._bom = stream;
    if (!stream) { this._bom = false; if (this._p) this._p = null; }
    return s;
  },
});
G.TextEncoder = TEncoder; G.TextDecoder = TDecoder;
const TextEncoderStream = iface('TextEncoderStream', null, function TextEncoderStream() {
  let pend = ''; const te = new TEncoder();
  const ts = new TransformStream({
    transform(s, c) { s = pend + String(s); pend = ''; const last = s.charCodeAt(s.length - 1); if (last >= 0xD800 && last <= 0xDBFF) { pend = s.slice(-1); s = s.slice(0, -1); } if (s) c.enqueue(te.encode(s)); },
    flush(c) { if (pend) c.enqueue(te.encode('�')); },
  });
  hide(this, '_ts', ts);
});
def(TextEncoderStream.prototype, { get readable() { return this._ts.readable; }, get writable() { return this._ts.writable; }, get encoding() { return 'utf-8'; } });
const TextDecoderStream = iface('TextDecoderStream', null, function TextDecoderStream(label, o) {
  const td = new TDecoder(label, o);
  const ts = new TransformStream({ transform(ch, c) { const s = td.decode(ch, { stream: true }); if (s) c.enqueue(s); }, flush(c) { const s = td.decode(); if (s) c.enqueue(s); } });
  hide(this, '_ts', ts); hide(this, '_td', td);
});
def(TextDecoderStream.prototype, { get readable() { return this._ts.readable; }, get writable() { return this._ts.writable; }, get encoding() { return this._td.encoding; }, get fatal() { return this._td.fatal; }, get ignoreBOM() { return this._td.ignoreBOM; } });
const CountQueuingStrategy = iface('CountQueuingStrategy', null, function CountQueuingStrategy(o) { hide(this, '_h', hwmOf(o && o.highWaterMark, 1)); });
def(CountQueuingStrategy.prototype, { get highWaterMark() { return this._h; }, get size() { return () => 1; } });
const ByteLengthQueuingStrategy = iface('ByteLengthQueuingStrategy', null, function ByteLengthQueuingStrategy(o) { hide(this, '_h', hwmOf(o && o.highWaterMark, 1)); });
def(ByteLengthQueuingStrategy.prototype, { get highWaterMark() { return this._h; }, get size() { return (c) => c.byteLength; } });
// ---------- тела запросов и ответов: настоящие байты ----------
function toU8(x) { return x instanceof Uint8Array ? x : u8of(x); }
function strU8(s) { return teNative.encode(String(s)); }
function catU8(list) { let n = 0; for (const a of list) n += a.length; const o = new Uint8Array(n); let p = 0; for (const a of list) { o.set(a, p); p += a.length; } return o; }
function u8Text(u) { return tdNative.decode(u); }
function u8Ab(u) { return u.buffer.slice(u.byteOffset, u.byteOffset + u.byteLength); }
function bytesStr(u) { let s = ''; for (let i = 0; i < u.length; i += 8192) s += String.fromCharCode.apply(null, u.subarray(i, i + 8192)); return s; }
function b64(u) { return btoa(bytesStr(u)); }
function unb64(s) { const b = atob(s); const u = new Uint8Array(b.length); for (let i = 0; i < b.length; i++) u[i] = b.charCodeAt(i); return u; }
function pctBytes(s) {
  const out = [];
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c === 37 && /^[0-9a-fA-F]{2}$/.test(s.substr(i + 1, 2))) { out.push(parseInt(s.substr(i + 1, 2), 16)); i += 2; }
    else if (c < 128) out.push(c);
    else { const cp = s.codePointAt(i); if (cp > 0xFFFF) i++; for (const b of teNative.encode(String.fromCodePoint(cp))) out.push(b); }
  }
  return new Uint8Array(out);
}
// data:[тип][;base64],данные → { type, bytes } или null
function dataUrl(u) {
  const i = u.indexOf(','); if (i < 0) return null;
  let meta = u.slice(5, i); const body = u.slice(i + 1); const is64 = /;\s*base64\s*$/i.test(meta);
  if (is64) meta = meta.replace(/;\s*base64\s*$/i, '');
  let bytes; try { bytes = is64 ? unb64(decodeURIComponent(body)) : pctBytes(body); } catch (e) { return null; }
  return { type: meta.trim() || 'text/plain;charset=US-ASCII', bytes };
}
function bytesStream(u) {
  let i = 0; const CH = 65536;
  return new ReadableStream({ type: 'bytes', pull(c) { if (i >= u.length) { c.close(); return; } c.enqueue(u.slice(i, i + CH)); i += CH; if (i >= u.length) c.close(); } });
}
function formBytes(fd) {
  const boundary = '----WebKitFormBoundary' + uuid().replace(/-/g, '').slice(0, 16), esc = s => String(s).replace(/\n/g, '%0A').replace(/\r/g, '%0D').replace(/"/g, '%22'), parts = [];
  for (const [k, v] of fd._l) {
    if (typeof v === 'string') parts.push(strU8('--' + boundary + '\r\nContent-Disposition: form-data; name="' + esc(k) + '"\r\n\r\n' + v.replace(/\r\n|\r|\n/g, '\r\n') + '\r\n'));
    else parts.push(strU8('--' + boundary + '\r\nContent-Disposition: form-data; name="' + esc(k) + '"; filename="' + esc(v.name) + '"\r\nContent-Type: ' + (v.type || 'application/octet-stream') + '\r\n\r\n'), v._b, strU8('\r\n'));
  }
  parts.push(strU8('--' + boundary + '--\r\n'));
  return { bytes: catU8(parts), boundary };
}
function parseMultipart(u, ctype) {
  const m = /boundary=(?:"([^"]+)"|([^;]+))/i.exec(ctype); if (!m) throw new TypeError('Failed to fetch');
  const sep = '--' + (m[1] || m[2]).trim(), s = bytesStr(u), fd = new FormData(); const chunks = s.split(sep);
  for (let i = 1; i < chunks.length - 1; i++) {
    let c = chunks[i]; if (c.slice(0, 2) === '\r\n') c = c.slice(2); const h = c.indexOf('\r\n\r\n'); if (h < 0) continue;
    const head = c.slice(0, h), val = c.slice(h + 4, c.length - 2);
    const nm = /name="([^"]*)"/i.exec(head), fn = /filename="([^"]*)"/i.exec(head), ty = /content-type:\s*([^\r\n]+)/i.exec(head);
    const raw = new Uint8Array(val.length); for (let j = 0; j < val.length; j++) raw[j] = val.charCodeAt(j);
    if (fn) fd.append(nm ? nm[1] : '', new File([raw], fn[1], { type: ty ? ty[1] : '' })); else fd.append(nm ? nm[1] : '', u8Text(raw));
  }
  return fd;
}
// тело из любого допустимого значения: { bytes | stream, type }
function extractBody(b) {
  if (b == null) return { bytes: null, stream: null, type: null };
  if (typeof b === 'string') return { bytes: strU8(b), stream: null, type: 'text/plain;charset=UTF-8' };
  if (b instanceof URLSearchParams) return { bytes: strU8(b.toString()), stream: null, type: 'application/x-www-form-urlencoded;charset=UTF-8' };
  if (b instanceof Blob) return { bytes: b._b, stream: null, type: b.type || null };
  if (b instanceof FormData) { const f = formBytes(b); return { bytes: f.bytes, stream: null, type: 'multipart/form-data; boundary=' + f.boundary }; }
  if (b instanceof ReadableStream) { if (b.locked || b._s.disturbed) throw new TypeError('Response body object should not be disturbed or locked'); return { bytes: null, stream: b, type: null }; }
  const u = toU8(b); if (u) return { bytes: u.slice(), stream: null, type: null };
  return { bytes: strU8(String(b)), stream: null, type: 'text/plain;charset=UTF-8' };
}
function bodyText(b) { if (b == null) return ''; if (typeof b === 'string') return b; if (b instanceof URLSearchParams) return b.toString(); if (b instanceof Blob) return u8Text(b._b); const u = toU8(b); if (u) return u8Text(u); return String(b); }
function readAll(stream) {
  const r = stream.getReader(), ch = [];
  const step = () => r.read().then(x => { if (x.done) return catU8(ch); const u = toU8(x.value); if (!u) throw new TypeError('Failed to read the body: received a chunk that is not a Uint8Array'); ch.push(u); return step(); });
  return step();
}
function bodyBytes(o, name) {
  const cls = o instanceof Request ? 'Request' : 'Response';
  if (o.bodyUsed) return Promise.reject(new TypeError("Failed to execute '" + name + "' on '" + cls + "': body stream already read"));
  if (o._stream) { if (o._stream.locked) return Promise.reject(new TypeError("Failed to execute '" + name + "' on '" + cls + "': body stream is locked")); return readAll(o._stream); }
  if (o._bytes == null) return Promise.resolve(new Uint8Array(0));
  o._used = true; return Promise.resolve(o._bytes);
}
const bodyMixin = {
  text() { return bodyBytes(this, 'text').then(u8Text); },
  json() { return bodyBytes(this, 'json').then(u => JSON.parse(u8Text(u))); },
  arrayBuffer() { return bodyBytes(this, 'arrayBuffer').then(u8Ab); },
  bytes() { return bodyBytes(this, 'bytes').then(u => u.slice()); },
  blob() { const t = this.headers.get('content-type') || ''; return bodyBytes(this, 'blob').then(u => mkBlob(u, t)); },
  formData() {
    const t = this.headers.get('content-type') || '';
    return bodyBytes(this, 'formData').then(u => {
      if (/multipart\/form-data/i.test(t)) return parseMultipart(u, t);
      if (/application\/x-www-form-urlencoded/i.test(t) || !t) { const f = new FormData(); new URLSearchParams(u8Text(u)).forEach((v, k) => f.append(k, v)); return f; }
      throw new TypeError("Failed to fetch");
    });
  },
  get bodyUsed() { return !!this._used || !!(this._stream && this._stream._s.disturbed); },
  get body() { if (this._stream) return this._stream; if (this._bytes == null) return null; return this._stream = bytesStream(this._bytes); },
};
function initBody(o, ex) { hide(o, '_bytes', ex.bytes); hide(o, '_stream', ex.stream); hide(o, '_used', false); }
const Request = iface('Request', null, function Request(input, init) {
  init = init || {};
  const src = input instanceof Request ? input : null;
  this.url = src ? src.url : new URLp(String(input), PAGE.url).href;
  this.method = String(init.method || (src && src.method) || 'GET').toUpperCase();
  this.headers = new Headers(init.headers || (src && src.headers) || {});
  let ex = { bytes: null, stream: null, type: null };
  if (init.body !== undefined) ex = extractBody(init.body);
  else if (src && (src._bytes || src._stream)) {
    if (src.bodyUsed) throw new TypeError("Failed to construct 'Request': Cannot construct a Request with a Request object that has already been used.");
    ex = { bytes: src._bytes, stream: src._stream, type: null }; src._used = true;
  }
  if ((ex.bytes || ex.stream) && (this.method === 'GET' || this.method === 'HEAD')) throw new TypeError("Failed to construct 'Request': Request with GET/HEAD method cannot have body.");
  initBody(this, ex);
  if (ex.type && !this.headers.has('content-type')) this.headers.set('content-type', ex.type);
  for (const k of ['mode', 'credentials', 'cache', 'redirect', 'referrer', 'referrerPolicy', 'integrity', 'keepalive', 'priority']) this[k] = init[k] !== undefined ? init[k] : src ? src[k] : { mode: 'cors', credentials: 'same-origin', cache: 'default', redirect: 'follow', referrer: 'about:client', referrerPolicy: '', integrity: '', keepalive: false, priority: 'auto' }[k];
  this.signal = init.signal || (src && src.signal) || mkSignal(); this.destination = '';
});
def(Request.prototype, bodyMixin);
Request.prototype.clone = function () {
  if (this.bodyUsed) throw new TypeError("Failed to execute 'clone' on 'Request': Request body is already used");
  const r = new Request(this.url, { method: this.method === 'GET' || this.method === 'HEAD' ? this.method : 'GET', headers: this.headers, mode: this.mode, credentials: this.credentials, cache: this.cache, redirect: this.redirect, referrer: this.referrer, referrerPolicy: this.referrerPolicy, integrity: this.integrity, keepalive: this.keepalive, priority: this.priority, signal: this.signal });
  r.method = this.method; r._bytes = this._bytes; if (this._stream) { const t = this._stream.tee(); this._stream = t[0]; r._stream = t[1]; }
  return r;
};
const Response = iface('Response', null, function Response(body, init) {
  init = init || {};
  const status = init.status === undefined ? 200 : Number(init.status);
  if (!(status >= 200 && status <= 599)) throw new RangeError("Failed to construct 'Response': The status provided (" + init.status + ") is outside the range [200, 599].");
  this.status = status; this.statusText = init.statusText === undefined ? '' : String(init.statusText); this.headers = new Headers(init.headers || {});
  let ex = { bytes: null, stream: null, type: null };
  if (body != null) {
    if (status === 101 || status === 204 || status === 205 || status === 304) throw new TypeError("Failed to construct 'Response': Response with null body status cannot have body");
    ex = extractBody(body); if (ex.type && !this.headers.has('content-type')) this.headers.set('content-type', ex.type);
  }
  initBody(this, ex);
  this.ok = status >= 200 && status < 300; this.type = 'default'; this.url = ''; this.redirected = false;
});
def(Response.prototype, bodyMixin);
// ответ без проверок конструктора: сетевая ошибка (код 0), ответ на запрос и копия
function mkResp(bytes, status, statusText, headers, url) {
  const r = new Response(null, {}); r.status = status; r.statusText = statusText; r.headers = headers; r.ok = status >= 200 && status < 300; r.url = url || ''; r._bytes = bytes; return r;
}
Response.prototype.clone = function () {
  if (this.bodyUsed) throw new TypeError("Failed to execute 'clone' on 'Response': Response body is already used");
  const r = mkResp(this._bytes, this.status, this.statusText, new Headers(this.headers), this.url); r.type = this.type; r.redirected = this.redirected;
  if (this._stream) { const t = this._stream.tee(); this._stream = t[0]; r._stream = t[1]; }
  return r;
};
Response.error = () => { const r = mkResp(null, 0, '', new Headers(), ''); r.type = 'error'; return r; };
Response.json = (d, i) => { const s = JSON.stringify(d); if (s === undefined) throw new TypeError("Failed to execute 'json' on 'Response': The data is not JSON serializable"); const h = new Headers((i && i.headers) || {}); if (!h.has('content-type')) h.set('content-type', 'application/json'); return new Response(s, Object.assign({}, i, { headers: h })); };
Response.redirect = (u, s) => { s = s === undefined ? 302 : Number(s); if (![301, 302, 303, 307, 308].includes(s)) throw new RangeError("Failed to execute 'redirect' on 'Response': Invalid status code"); return new Response(null, { status: s, headers: { location: new URLp(u, PAGE.url).href } }); };
const netLog = [];
// host.fetch → [код, текст, [имя, значение…], адрес, ArrayBuffer с телом] или null (сетевая ошибка)
// двоичное тело уходит строкой «один знак = один байт» с пометкой, иначе байты испортятся
function netBody(b) { if (b == null) return [null, false]; if (typeof b === 'string') return [b, false]; const u = b instanceof Blob ? b._b : toU8(b); if (u) return [bytesStr(u), true]; return [bodyText(b), false]; }
function netGet(url, method, headers, body) { const nb = netBody(body); return host.fetch(url, method || 'GET', headers || [], nb[0], nb[1]); }
// то же, но без ожидания: ответ придёт в cb из цикла событий
function netAsync(url, method, headers, body, cb) { const nb = netBody(body); return host.fetchAsync(url, method || 'GET', headers || [], nb[0], nb[1], cb); }
function offline(url) { const r = netGet(url); return r && r[0] >= 200 && r[0] < 300 ? r[1] : null; }
function respHeaders(flat) { const h = new Headers(); for (let i = 0; i + 1 < flat.length; i += 2) { const k = flat[i].toLowerCase(); if (k !== 'set-cookie') h.append(k, flat[i + 1]); } return h; }
const statusText = { 200: 'OK', 204: 'No Content', 301: 'Moved Permanently', 302: 'Found', 304: 'Not Modified', 400: 'Bad Request', 401: 'Unauthorized', 403: 'Forbidden', 404: 'Not Found', 500: 'Internal Server Error' };
// ответ на data: и blob: без сети → [код, '', [заголовки], адрес, ArrayBuffer] или null
function localResp(url) {
  if (url.startsWith('data:')) { const d = dataUrl(url); return d ? [200, '', ['content-type', d.type], url, u8Ab(d.bytes)] : null; }
  if (url.startsWith('blob:')) { const b = blobStore.get(url); if (!(b instanceof Blob)) return null; const h = []; if (b.type) h.push('content-type', b.type); h.push('content-length', String(b.size)); return [200, '', h, url, u8Ab(b._b)]; }
  return undefined;
}
G.fetch = function fetch(input, init) {
  let req; try { req = new Request(input, init); } catch (e) { return Promise.reject(e); }
  netLog.push(req.method + ' ' + req.url);
  const sig = req.signal;
  if (sig && sig.aborted) return Promise.reject(sig.reason);
  return new Promise((res, rej) => {
    let done = false; const fail = e => { if (!done) { done = true; rej(e); } };
    if (sig) sig.addEventListener('abort', () => fail(sig.reason));
    const send = bytes => setTimeout(() => {
      if (done) return;
      const finish = x => {
        if (done) return;
        if (x === null) { fail(new TypeError('Failed to fetch')); return; }
        done = true;
        const nobody = x[0] === 204 || x[0] === 205 || x[0] === 304 || req.method === 'HEAD';
        const r = mkResp(nobody ? null : new Uint8Array(x[4]), x[0], statusText[x[0]] || '', respHeaders(x[2]), x[3] || req.url);
        r.type = new URLp(r.url, PAGE.url).origin === PAGE.origin ? 'basic' : 'cors'; res(r);
      };
      const lr = localResp(req.url); if (lr !== undefined) { finish(lr); return; }
      const flat = []; req.headers.forEach((v, k) => flat.push(k, v));
      netAsync(req.url, req.method, flat, req.method === 'GET' || req.method === 'HEAD' ? null : bytes, finish);
    }, 0);
    if (req._stream) { req._used = true; readAll(req._stream).then(send, fail); } else send(req._bytes);
  });
};
const XMLHttpRequestEventTarget = iface('XMLHttpRequestEventTarget', EventTarget);
onProps(XMLHttpRequestEventTarget.prototype, ['loadstart', 'progress', 'abort', 'error', 'load', 'timeout', 'loadend']);
const XMLHttpRequest = iface('XMLHttpRequest', XMLHttpRequestEventTarget, function XMLHttpRequest() {
  Object.assign(this, { readyState: 0, status: 0, statusText: '', responseURL: '', responseType: '', responseXML: null, timeout: 0, withCredentials: false });
  hide(this, '_h', {}); hide(this, '_rh', {}); hide(this, '_rb', null); hide(this, '_rv', undefined); hide(this, '_async', true); this.upload = Object.create(XMLHttpRequestEventTarget.prototype);
});
onProps(XMLHttpRequest.prototype, ['readystatechange']);
def(XMLHttpRequest.prototype, {
  get responseText() {
    const t = this.responseType; if (t !== '' && t !== 'text') throw domErr("Failed to read the 'responseText' property from 'XMLHttpRequest': The value is only accessible if the object's 'responseType' is '' or 'text' (was '" + t + "').", 'InvalidStateError');
    return this._rb && this.readyState >= 3 ? u8Text(this._rb) : '';
  },
  get response() {
    const t = this.responseType; if (t === '' || t === 'text') return this._rb && this.readyState >= 3 ? u8Text(this._rb) : '';
    if (this.readyState !== 4 || !this._rb) return null; if (this._rv !== undefined) return this._rv;
    let v = null; if (t === 'arraybuffer') v = u8Ab(this._rb); else if (t === 'blob') v = mkBlob(this._rb, this._rh['content-type'] || ''); else if (t === 'json') { try { v = JSON.parse(u8Text(this._rb)); } catch (e) { v = null; } }
    this._rv = v; return v;
  },
  open(m, u, async) { this._m = String(m).toUpperCase(); this._u = new URLp(String(u), PAGE.url).href; this._async = async !== false; this._rb = null; this._rv = undefined; this._rh = {}; this.status = 0; this.statusText = ''; this.readyState = 1; this._abort = false; fire(this, 'readystatechange'); },
  setRequestHeader(k, v) { if (this.readyState !== 1) throw domErr("Failed to execute 'setRequestHeader' on 'XMLHttpRequest': The object's state must be OPENED.", 'InvalidStateError'); this._h[String(k).toLowerCase()] = String(v); },
  getResponseHeader(k) { return this.readyState < 2 ? null : this._rh[String(k).toLowerCase()] ?? null; }, getAllResponseHeaders() { return this.readyState < 2 ? '' : Object.keys(this._rh).sort().map(k => k + ': ' + this._rh[k] + '\r\n').join(''); },
  overrideMimeType() {},
  send(body) {
    if (this.readyState !== 1) throw domErr("Failed to execute 'send' on 'XMLHttpRequest': The object's state must be OPENED.", 'InvalidStateError');
    if (this._m === 'GET' || this._m === 'HEAD') body = null;
    let bytes = null; if (body != null) { const ex = extractBody(body); bytes = ex.bytes || (ex.stream ? strU8(String(body)) : null); if (ex.type && !('content-type' in this._h)) this._h['content-type'] = ex.type; }
    netLog.push(this._m + ' ' + this._u);
    fire(this, 'loadstart', {}, G.ProgressEvent);
    if (bytes && this._async) fire(this.upload, 'loadstart', { lengthComputable: true, loaded: 0, total: bytes.length }, G.ProgressEvent);
    const deliver = x => {
      if (this._abort) return;
      if (x === null) { this.readyState = 4; this.status = 0; fire(this, 'readystatechange'); fire(this, 'error', {}, G.ProgressEvent); fire(this, 'loadend', {}, G.ProgressEvent); return; }
      if (bytes) for (const t of ['progress', 'load', 'loadend']) fire(this.upload, t, { lengthComputable: true, loaded: bytes.length, total: bytes.length }, G.ProgressEvent);
      for (let i = 0; i + 1 < x[2].length; i += 2) { const k = x[2][i].toLowerCase(); if (k !== 'set-cookie') this._rh[k] = k in this._rh ? this._rh[k] + ', ' + x[2][i + 1] : x[2][i + 1]; }
      this.status = x[0]; this.statusText = statusText[x[0]] || ''; this.responseURL = x[3] || this._u;
      this._rb = this._m === 'HEAD' || x[0] === 204 || x[0] === 304 ? new Uint8Array(0) : new Uint8Array(x[4]);
      this.readyState = 2; fire(this, 'readystatechange'); this.readyState = 3; fire(this, 'readystatechange');
      const n = this._rb.length, cl = this._rh['content-length']; if (n) fire(this, 'progress', { lengthComputable: cl !== undefined, loaded: n, total: cl !== undefined ? n : 0 }, G.ProgressEvent);
      this.readyState = 4; fire(this, 'readystatechange'); fire(this, 'load', { lengthComputable: cl !== undefined, loaded: n, total: cl !== undefined ? n : 0 }, G.ProgressEvent); fire(this, 'loadend', { lengthComputable: cl !== undefined, loaded: n, total: cl !== undefined ? n : 0 }, G.ProgressEvent);
    };
    const flat = []; for (const k of Object.keys(this._h)) flat.push(k, this._h[k]);
    const run = () => {
      if (this._abort) return;
      const lr = localResp(this._u); if (lr !== undefined) { deliver(lr); return; }
      if (this._async) netAsync(this._u, this._m, flat, bytes, deliver); else deliver(netGet(this._u, this._m, flat, bytes));
    };
    if (this._async) setTimeout(run, 0); else run();
  },
  abort() { this._abort = true; if (this.readyState > 0 && this.readyState < 4) { this.readyState = 4; fire(this, 'readystatechange'); fire(this, 'abort', {}, G.ProgressEvent); fire(this, 'loadend', {}, G.ProgressEvent); } this.readyState = 0; this._rb = null; },
});
for (const [k, v] of [['UNSENT', 0], ['OPENED', 1], ['HEADERS_RECEIVED', 2], ['LOADING', 3], ['DONE', 4]]) { XMLHttpRequest[k] = v; XMLHttpRequest.prototype[k] = v; }
function blobType(t) { if (t === undefined) return ''; t = String(t); return /[^\x20-\x7e]/.test(t) ? '' : t.toLowerCase(); }
const Blob = iface('Blob', null, function Blob(parts, o) {
  const list = [];
  if (parts != null) {
    if (typeof parts !== 'object' || typeof parts[Symbol.iterator] !== 'function') throw new TypeError("Failed to construct 'Blob': The provided value cannot be converted to a sequence.");
    for (const p of parts) list.push(p instanceof Blob ? p._b : toU8(p) || strU8(p));
  }
  hide(this, '_b', catU8(list)); hide(this, '_t', blobType(o && o.type));
});
function mkBlob(u, t) { const b = Object.create(Blob.prototype); hide(b, '_b', u); hide(b, '_t', blobType(t)); return b; }
function clampIdx(v, n, d) { if (v === undefined) return d; v = Math.trunc(Number(v)) || 0; return v < 0 ? Math.max(n + v, 0) : Math.min(v, n); }
def(Blob.prototype, {
  get size() { return this._b.length; }, get type() { return this._t; },
  slice(a, b, t) { const n = this._b.length, s = clampIdx(a, n, 0), e = clampIdx(b, n, n); return mkBlob(this._b.slice(s, Math.max(s, e)), t); },
  text() { return Promise.resolve(u8Text(this._b)); }, arrayBuffer() { return Promise.resolve(u8Ab(this._b)); },
  bytes() { return Promise.resolve(this._b.slice()); }, stream() { return bytesStream(this._b); },
});
iface('File', Blob, function File(parts, name, o) { Blob.call(this, parts, o); this.name = String(name); this.lastModified = o && o.lastModified !== undefined ? Number(o.lastModified) : Date.now(); this.webkitRelativePath = ''; });
function fdVal(v, fn) { if (v instanceof Blob) { if (v instanceof G.File && fn === undefined) return v; return new G.File([v], fn !== undefined ? String(fn) : v instanceof G.File ? v.name : 'blob', { type: v.type }); } return String(v); }
const FormData = iface('FormData', null, function FormData() { hide(this, '_l', []); });
def(FormData.prototype, { append(k, v, fn) { this._l.push([String(k), fdVal(v, fn)]); }, set(k, v, fn) { k = String(k); const i = this._l.findIndex(y => y[0] === k); if (i < 0) { this.append(k, v, fn); return; } this._l[i] = [k, fdVal(v, fn)]; this._l = this._l.filter((y, j) => y[0] !== k || j === i); }, get(k) { const x = this._l.find(y => y[0] === String(k)); return x ? x[1] : null; }, getAll(k) { return this._l.filter(y => y[0] === String(k)).map(y => y[1]); }, has(k) { return this._l.some(y => y[0] === String(k)); }, delete(k) { this._l = this._l.filter(y => y[0] !== String(k)); }, forEach(f, th) { for (const [k, v] of this._l) f.call(th, v, k, this); }, entries() { return this._l.map(x => x.slice())[Symbol.iterator](); }, keys() { return this._l.map(x => x[0])[Symbol.iterator](); }, values() { return this._l.map(x => x[1])[Symbol.iterator](); } });
FormData.prototype[Symbol.iterator] = FormData.prototype.entries;
const FileReader = iface('FileReader', EventTarget, function FileReader() { this.readyState = 0; this.result = null; this.error = null; });
onProps(FileReader.prototype, ['load', 'error', 'loadend', 'loadstart', 'progress', 'abort']);
for (const [k, v] of [['EMPTY', 0], ['LOADING', 1], ['DONE', 2]]) { FileReader[k] = v; FileReader.prototype[k] = v; }
def(FileReader.prototype, {
  _read(b, name, f) {
    if (!(b instanceof Blob)) throw new TypeError("Failed to execute '" + name + "' on 'FileReader': parameter 1 is not of type 'Blob'.");
    if (this.readyState === 1) throw domErr("Failed to execute '" + name + "' on 'FileReader': The object is already busy reading Blobs.", 'InvalidStateError');
    this.readyState = 1; this.result = null; const n = b.size;
    fire(this, 'loadstart', { lengthComputable: true, loaded: 0, total: n }, G.ProgressEvent);
    hide(this, '_tm', setTimeout(() => {
      this.result = f(b); this.readyState = 2;
      if (n) fire(this, 'progress', { lengthComputable: true, loaded: n, total: n }, G.ProgressEvent);
      fire(this, 'load', { lengthComputable: true, loaded: n, total: n }, G.ProgressEvent); fire(this, 'loadend', { lengthComputable: true, loaded: n, total: n }, G.ProgressEvent);
    }, 0));
  },
  readAsText(b, enc) { this._read(b, 'readAsText', x => new TDecoder(enc === undefined ? 'utf-8' : enc).decode(x._b)); },
  readAsDataURL(b) { this._read(b, 'readAsDataURL', x => 'data:' + (x.type || 'application/octet-stream') + ';base64,' + b64(x._b)); },
  readAsArrayBuffer(b) { this._read(b, 'readAsArrayBuffer', x => u8Ab(x._b)); }, readAsBinaryString(b) { this._read(b, 'readAsBinaryString', x => bytesStr(x._b)); },
  abort() { if (this.readyState !== 1) return; clearTimeout(this._tm); this.readyState = 2; this.result = null; fire(this, 'abort', {}, G.ProgressEvent); fire(this, 'loadend', {}, G.ProgressEvent); },
});
G.WebSocket = iface('WebSocket', EventTarget, function WebSocket(url) { this.url = String(url); this.readyState = 0; this.protocol = ''; this.extensions = ''; this.bufferedAmount = 0; this.binaryType = 'blob'; setTimeout(() => { this.readyState = 3; fire(this, 'error'); fire(this, 'close', { code: 1006 }); }, 0); });
onProps(G.WebSocket.prototype, ['open', 'message', 'error', 'close']); G.WebSocket.prototype.send = function () {}; G.WebSocket.prototype.close = function () { this.readyState = 3; };
G.EventSource = iface('EventSource', EventTarget, function EventSource(url) { this.url = String(url); this.readyState = 0; setTimeout(() => { this.readyState = 2; fire(this, 'error'); }, 0); });
onProps(G.EventSource.prototype, ['open', 'message', 'error']); G.EventSource.prototype.close = function () { this.readyState = 2; };

// ---------- сообщения между окнами и каналы ----------
function structuredClone(v, seen) {
  seen = seen || new Map();
  if (v === null || typeof v !== 'object') { if (typeof v === 'function' || typeof v === 'symbol') throw domErr("Failed to execute 'structuredClone' on 'Window': " + String(v) + ' could not be cloned.', 'DataCloneError'); return v; }
  if (seen.has(v)) return seen.get(v);
  let r;
  if (Array.isArray(v)) { r = []; seen.set(v, r); for (let i = 0; i < v.length; i++) r[i] = structuredClone(v[i], seen); return r; }
  if (v instanceof Date) return new Date(v.getTime());
  if (v instanceof RegExp) return new RegExp(v.source, v.flags);
  if (v instanceof Map) { r = new Map(); seen.set(v, r); v.forEach((x, k) => r.set(structuredClone(k, seen), structuredClone(x, seen))); return r; }
  if (v instanceof Set) { r = new Set(); seen.set(v, r); v.forEach(x => r.add(structuredClone(x, seen))); return r; }
  if (v instanceof ArrayBuffer) return v.slice(0);
  if (ArrayBuffer.isView(v)) return new v.constructor(v);
  if (v instanceof Blob) return v;
  if (v instanceof Node || v instanceof Error && false) throw domErr("Failed to execute 'structuredClone' on 'Window': " + Object.prototype.toString.call(v) + ' object could not be cloned.', 'DataCloneError');
  if (v instanceof Error) { r = new (G[v.name] || Error)(v.message); return r; }
  r = {}; seen.set(v, r);
  for (const k of Object.keys(v)) r[k] = structuredClone(v[k], seen);
  return r;
}
G.structuredClone = function (v) { return structuredClone(v); };
const MessagePort = iface('MessagePort', EventTarget);
onProps(MessagePort.prototype, ['message', 'messageerror']);
def(MessagePort.prototype, {
  postMessage(m) { const other = this._other; if (!other) return; const d = structuredClone(m); postTask(() => fire(other, 'message', { data: d }, MessageEvent)); },
  start() {}, close() { this._other = null; },
});
const MessageChannel = iface('MessageChannel', null, function MessageChannel() { const a = Object.create(MessagePort.prototype), b = Object.create(MessagePort.prototype); hide(a, '_other', b); hide(b, '_other', a); this.port1 = a; this.port2 = b; });
const bcs = [];
G.BroadcastChannel = iface('BroadcastChannel', EventTarget, function BroadcastChannel(n) { this.name = String(n); bcs.push(this); });
onProps(G.BroadcastChannel.prototype, ['message', 'messageerror']);
def(G.BroadcastChannel.prototype, { postMessage(m) { const d = structuredClone(m); for (const c of bcs) if (c !== this && c.name === this.name) setTimeout(() => fire(c, 'message', { data: d }, MessageEvent), 0); }, close() { const i = bcs.indexOf(this); if (i >= 0) bcs.splice(i, 1); } });
G.Worker = iface('Worker', EventTarget, function Worker(url) { this._url = String(url); netLog.push('WORKER ' + this._url); });
onProps(G.Worker.prototype, ['message', 'error', 'messageerror']); def(G.Worker.prototype, { postMessage() {}, terminate() {} });
G.SharedWorker = iface('SharedWorker', EventTarget, function SharedWorker() { this.port = Object.create(MessagePort.prototype); });

// ---------- окно ----------
const Window = iface('Window', EventTarget);
onProps(Window.prototype, commonEvents.concat(['afterprint', 'beforeprint', 'beforeunload', 'hashchange', 'languagechange', 'message', 'messageerror', 'offline', 'online', 'pagehide', 'pageshow', 'popstate', 'rejectionhandled', 'storage', 'unhandledrejection', 'unload', 'devicemotion', 'deviceorientation', 'appinstalled', 'beforeinstallprompt', 'pageswap', 'pagereveal']));
const Navigator = iface('Navigator', null);
const UA = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36';
const brands = [{ brand: 'Chromium', version: '158' }, { brand: 'Google Chrome', version: '158' }, { brand: 'Not.A/Brand', version: '99' }];
const never = () => new Promise(() => {});
const navigator = Object.create(Navigator.prototype);
def(navigator, {
  userAgent: UA, appVersion: UA.slice(8), appName: 'Netscape', appCodeName: 'Mozilla', product: 'Gecko', productSub: '20030107', vendor: 'Google Inc.', vendorSub: '', platform: 'MacIntel',
  language: 'ru-RU', languages: Object.freeze(['ru-RU', 'ru', 'en-US', 'en']), cookieEnabled: true, onLine: true, hardwareConcurrency: 8, deviceMemory: 8, maxTouchPoints: 0, webdriver: false, doNotTrack: null, pdfViewerEnabled: true,
  userAgentData: { brands, mobile: false, platform: 'macOS', getHighEntropyValues(h) { return Promise.resolve({ brands, mobile: false, platform: 'macOS', platformVersion: '15.6.0', architecture: 'arm', bitness: '64', model: '', uaFullVersion: '158.0.0.0', fullVersionList: brands.map(b => ({ brand: b.brand, version: b.version + '.0.0.0' })), wow64: false, formFactors: ['Desktop'] }); }, toJSON() { return { brands, mobile: false, platform: 'macOS' }; } },
  connection: Object.assign(Object.create(EventTarget.prototype), { effectiveType: '4g', downlink: 10, rtt: 50, saveData: false, type: 'wifi', onchange: null }),
  sendBeacon(u) { netLog.push('BEACON ' + u); return true; },
  javaEnabled() { return false; }, vibrate() { return true; }, registerProtocolHandler() {}, unregisterProtocolHandler() {}, getGamepads() { return [null, null, null, null]; },
  mediaCapabilities: { decodingInfo(c) { const ok = !!(c && (c.video || c.audio)); return Promise.resolve({ supported: ok, smooth: ok, powerEfficient: ok, keySystemAccess: null }); }, encodingInfo() { return Promise.resolve({ supported: false, smooth: false, powerEfficient: false }); } },
  permissions: { query(d) { return Promise.resolve(Object.assign(Object.create(EventTarget.prototype), { name: d && d.name, state: 'prompt', onchange: null })); } },
  serviceWorker: Object.assign(Object.create(EventTarget.prototype), { controller: null, ready: never(), register(u) { netLog.push('SW ' + u); return never(); }, getRegistration() { return Promise.resolve(undefined); }, getRegistrations() { return Promise.resolve([]); }, startMessages() {}, oncontrollerchange: null, onmessage: null }),
  storage: { estimate() { return Promise.resolve({ quota: 300000000000, usage: 0, usageDetails: {} }); }, persist() { return Promise.resolve(false); }, persisted() { return Promise.resolve(false); }, getDirectory() { return Promise.reject(domErr('', 'SecurityError')); } },
  clipboard: Object.assign(Object.create(EventTarget.prototype), { writeText() { return Promise.reject(domErr('Document is not focused.', 'NotAllowedError')); }, readText() { return Promise.reject(domErr('', 'NotAllowedError')); }, write() { return Promise.reject(domErr('', 'NotAllowedError')); }, read() { return Promise.reject(domErr('', 'NotAllowedError')); } }),
  geolocation: { getCurrentPosition(s, e) { if (e) setTimeout(() => e({ code: 1, message: 'User denied Geolocation' }), 0); }, watchPosition() { return 0; }, clearWatch() {} },
  mediaDevices: Object.assign(Object.create(EventTarget.prototype), { enumerateDevices() { return Promise.resolve([]); }, getUserMedia() { return Promise.reject(domErr('Permission denied', 'NotAllowedError')); }, getDisplayMedia() { return Promise.reject(domErr('', 'NotAllowedError')); }, getSupportedConstraints() { return {}; }, ondevicechange: null }),
  requestMediaKeySystemAccess() { return Promise.reject(domErr('Unsupported keySystem or supportedConfigurations.', 'NotSupportedError')); },
  locks: { request(n, o, cb) { const f = typeof o === 'function' ? o : cb; return Promise.resolve().then(() => f({ name: n, mode: 'exclusive' })); }, query() { return Promise.resolve({ held: [], pending: [] }); } },
  plugins: Object.assign([], { item() { return null; }, namedItem() { return null; }, refresh() {} }), mimeTypes: Object.assign([], { item() { return null; }, namedItem() { return null; } }),
  share() { return Promise.reject(domErr('', 'NotAllowedError')); }, canShare() { return false; }, scheduling: { isInputPending() { return false; } },
  wakeLock: { request() { return Promise.reject(domErr('', 'NotAllowedError')); } }, credentials: { get() { return Promise.resolve(null); }, store() { return Promise.resolve(); }, create() { return Promise.resolve(null); }, preventSilentAccess() { return Promise.resolve(); } },
  presentation: { defaultRequest: null, receiver: null }, keyboard: { getLayoutMap() { return Promise.resolve(new Map()); }, lock() { return Promise.resolve(); }, unlock() {} }, setAppBadge() { return Promise.resolve(); }, clearAppBadge() { return Promise.resolve(); },
});
// Presentation API без устройств: показ на внешнем экране недоступен, поэтому доступность — false,
// а запуск и переподключение отказывают с NotFoundError (так же ведёт себя Chrome без найденных экранов).
const PresentationRequest = iface('PresentationRequest', EventTarget, function PresentationRequest(urls) {
  if (arguments.length < 1) throw new TypeError("Failed to construct 'PresentationRequest': 1 argument required, but only 0 present.");
  hide(this, 'urls', Object.freeze([].concat(urls).map(String)));
});
def(PresentationRequest.prototype, {
  getAvailability() {
    if (!this._availability) hide(this, '_availability', Object.assign(Object.create(EventTarget.prototype), { value: false, onchange: null }));
    return Promise.resolve(this._availability);
  },
  start() { return Promise.reject(domErr('No presentation displays are available.', 'NotFoundError')); },
  reconnect() { return Promise.reject(domErr('No presentation connection can be reconnected.', 'NotFoundError')); },
});
const Screen = iface('Screen', EventTarget);
const screen = Object.create(Screen.prototype);
def(screen, { width: 1920, height: 1080, availWidth: 1920, availHeight: 1055, availLeft: 0, availTop: 25, colorDepth: 24, pixelDepth: 24, isExtended: false,
  orientation: Object.assign(Object.create(EventTarget.prototype), { type: 'landscape-primary', angle: 0, onchange: null, lock() { return Promise.reject(domErr('', 'NotSupportedError')); }, unlock() {} }) });
const crypto = { getRandomValues(a) { if (a.byteLength > 65536) throw domErr("Failed to execute 'getRandomValues' on 'Crypto': The ArrayBufferView's byte length (" + a.byteLength + ') exceeds the number of bytes of entropy available via this API (65536).', 'QuotaExceededError'); const b = new Uint8Array(a.buffer, a.byteOffset, a.byteLength); for (let i = 0; i < b.length; i++) b[i] = Math.random() * 256 | 0; return a; },
  randomUUID: () => uuid(), subtle: { digest() { return Promise.reject(domErr('', 'NotSupportedError')); }, importKey() { return Promise.reject(domErr('', 'NotSupportedError')); }, generateKey() { return Promise.reject(domErr('', 'NotSupportedError')); }, encrypt() { return Promise.reject(domErr('', 'NotSupportedError')); }, decrypt() { return Promise.reject(domErr('', 'NotSupportedError')); }, sign() { return Promise.reject(domErr('', 'NotSupportedError')); }, verify() { return Promise.reject(domErr('', 'NotSupportedError')); }, exportKey() { return Promise.reject(domErr('', 'NotSupportedError')); } } };
function uuid() { const h = '0123456789abcdef'; let s = ''; for (let i = 0; i < 36; i++) s += i === 8 || i === 13 || i === 18 || i === 23 ? '-' : i === 14 ? '4' : i === 19 ? h[(Math.random() * 4 | 0) + 8] : h[Math.random() * 16 | 0]; return s; }
// безопасные типы (YouTube пропускает через них innerHTML и адреса скриптов)
const TrustedHTML = iface('TrustedHTML', null), TrustedScript = iface('TrustedScript', null), TrustedScriptURL = iface('TrustedScriptURL', null);
const mkTrusted = (C, v) => { const o = Object.create(C.prototype); hide(o, '_v', String(v)); return o; };
for (const C of [TrustedHTML, TrustedScript, TrustedScriptURL]) { C.prototype.toString = function () { return this._v; }; C.prototype.toJSON = function () { return this._v; }; }
const TrustedTypePolicy = iface('TrustedTypePolicy', null);
const ttPolicies = new Map();
const trustedTypes = Object.assign(Object.create(iface('TrustedTypePolicyFactory', null).prototype), {
  createPolicy(name, rules) {
    rules = rules || {}; const p = Object.create(TrustedTypePolicy.prototype); p.name = String(name);
    const mk = (C, f, what) => function (s, ...a) { if (typeof f !== 'function') throw new TypeError("Failed to execute '" + what + "' on 'TrustedTypePolicy': Policy " + name + "'s TrustedTypePolicyOptions did not specify a '" + what + "' member."); const v = f(s, ...a); return mkTrusted(C, v == null ? '' : v); };
    p.createHTML = mk(TrustedHTML, rules.createHTML, 'createHTML'); p.createScript = mk(TrustedScript, rules.createScript, 'createScript'); p.createScriptURL = mk(TrustedScriptURL, rules.createScriptURL, 'createScriptURL');
    ttPolicies.set(String(name), p); if (name === 'default') trustedTypes.defaultPolicy = p; return p;
  },
  isHTML(v) { return v instanceof TrustedHTML; }, isScript(v) { return v instanceof TrustedScript; }, isScriptURL(v) { return v instanceof TrustedScriptURL; },
  emptyHTML: mkTrusted(TrustedHTML, ''), emptyScript: mkTrusted(TrustedScript, ''), defaultPolicy: null,
  getAttributeType() { return null; }, getPropertyType() { return null; },
});
// IndexedDB пока недоступна: открытие кончается ошибкой, как в окне без хранилища
const IDBRequest = iface('IDBRequest', EventTarget); iface('IDBOpenDBRequest', IDBRequest);
onProps(IDBRequest.prototype, ['success', 'error', 'blocked', 'upgradeneeded']);
const indexedDB = Object.assign(Object.create(iface('IDBFactory', null).prototype), {
  open(name) { const r = Object.create(G.IDBOpenDBRequest.prototype); r.readyState = 'pending'; r.result = undefined; r.error = null; setTimeout(() => { r.readyState = 'done'; r.error = domErr('The user denied permission to access the database.', 'UnknownError'); fire(r, 'error', { bubbles: true, cancelable: true }); }, 0); return r; },
  deleteDatabase(name) { const r = Object.create(G.IDBOpenDBRequest.prototype); setTimeout(() => { r.readyState = 'done'; fire(r, 'success'); }, 0); return r; },
  databases() { return Promise.resolve([]); }, cmp(a, b) { return a < b ? -1 : a > b ? 1 : 0; },
});
for (const n of ['IDBDatabase', 'IDBTransaction', 'IDBObjectStore', 'IDBIndex', 'IDBCursor', 'IDBCursorWithValue', 'IDBKeyRange', 'IDBVersionChangeEvent']) iface(n, null);
G.IDBKeyRange.only = (v) => ({ lower: v, upper: v }); G.IDBKeyRange.bound = (a, b) => ({ lower: a, upper: b }); G.IDBKeyRange.lowerBound = (a) => ({ lower: a }); G.IDBKeyRange.upperBound = (b) => ({ upper: b });
// хранилище кэша страницы в памяти (на время жизни вкладки), как CacheStorage в Chrome
const cacheKey = r => new URLp(typeof r === 'string' ? r : r.url, PAGE.url).href;
const Cache = iface('Cache', null, function Cache() { this._m = new Map(); });
def(Cache.prototype, {
  match(r) { const x = this._m.get(cacheKey(r)); return Promise.resolve(x ? x.clone() : undefined); },
  matchAll(r) { return Promise.resolve(r === undefined ? [...this._m.values()].map(x => x.clone()) : (this._m.has(cacheKey(r)) ? [this._m.get(cacheKey(r)).clone()] : [])); },
  put(r, resp) { this._m.set(cacheKey(r), resp.clone()); return Promise.resolve(); },
  add(r) { return fetch(r).then(resp => { if (!resp.ok) throw new TypeError('Failed to execute \'add\' on \'Cache\': Request failed'); this._m.set(cacheKey(r), resp); }); },
  addAll(rs) { return Promise.all([...rs].map(r => this.add(r))).then(() => {}); },
  delete(r) { return Promise.resolve(this._m.delete(cacheKey(r))); },
  keys() { return Promise.resolve([...this._m.keys()].map(u => new Request(u))); },
});
const cacheNames = new Map();
const CacheStorage = iface('CacheStorage', null, function CacheStorage() {});
const caches = Object.create(CacheStorage.prototype);
def(CacheStorage.prototype, {
  open(n) { n = String(n); if (!cacheNames.has(n)) cacheNames.set(n, new Cache()); return Promise.resolve(cacheNames.get(n)); },
  has(n) { return Promise.resolve(cacheNames.has(String(n))); },
  keys() { return Promise.resolve([...cacheNames.keys()]); },
  delete(n) { return Promise.resolve(cacheNames.delete(String(n))); },
  match(r) { for (const c of cacheNames.values()) { const x = c._m.get(cacheKey(r)); if (x) return Promise.resolve(x.clone()); } return Promise.resolve(undefined); },
});
// ---------- MediaSource и SourceBuffer: события, состояния и учёт буфера по настоящему стандарту; кадры не декодируются ----------
// данные из appendBuffer не хранятся (только счёт байтов и, для фрагментированного MP4, временные диапазоны)
function rgAdd(r, s, e) {
  const o = []; let placed = false;
  for (const x of r) {
    if (x[1] < s - 1e-3) o.push(x);
    else if (x[0] > e + 1e-3) { if (!placed) { o.push([s, e]); placed = true; } o.push(x); }
    else { s = Math.min(s, x[0]); e = Math.max(e, x[1]); }
  }
  if (!placed) o.push([s, e]); return o;
}
function rgSub(r, s, e) { const o = []; for (const x of r) { if (x[1] <= s || x[0] >= e) { o.push(x); continue; } if (x[0] < s) o.push([x[0], s]); if (x[1] > e) o.push([e, x[1]]); } return o; }
function rgAnd(a, b) { const o = []; for (const x of a) for (const y of b) { const s = Math.max(x[0], y[0]), e = Math.min(x[1], y[1]); if (s < e) o.push([s, e]); } return o; }
function msBuffered(ms) { const l = ms._sbs._a; if (!l.length) return []; let r = l[0]._rg; for (let i = 1; i < l.length; i++) r = rgAnd(r, l[i]._rg); return r; }
// разбор фрагментированного MP4: масштаб времени из moov/trak/mdia/mdhd, отрезки из moof/traf (tfdt + длительности из trun)
function mp4Scan(sb, u) {
  const rd = i => u[i] * 16777216 + ((u[i + 1] << 16) | (u[i + 2] << 8) | u[i + 3]);
  const box = (a, b, h) => {
    let p = a;
    while (p + 8 <= b) {
      let n = rd(p), hs = 8; const t = String.fromCharCode(u[p + 4], u[p + 5], u[p + 6], u[p + 7]);
      if (n === 1) { if (p + 16 > b) break; n = rd(p + 8) * 4294967296 + rd(p + 12); hs = 16; } else if (n === 0) n = b - p;
      if (n < hs || p + n > b) break; h(t, p + hs, p + n); p += n;
    }
  };
  const out = [];
  box(0, u.length, (t, a, b) => {
    if (t === 'moov') box(a, b, (t, a, b) => { if (t === 'trak') box(a, b, (t, a, b) => { if (t === 'mdia') box(a, b, (t, a, b) => { if (t === 'mdhd' && !sb._ts) sb._ts = rd(a + (u[a] === 1 ? 20 : 12)); }); }); });
    else if (t === 'moof') box(a, b, (t, a, b) => {
      if (t !== 'traf') return;
      let dflt = 0, base = null, dur = 0;
      box(a, b, (t, a, b) => {
        if (t === 'tfhd') { const fl = rd(a) & 0xffffff; let q = a + 8; if (fl & 1) q += 8; if (fl & 2) q += 4; if (fl & 8) dflt = rd(q); }
        else if (t === 'tfdt') base = u[a] === 1 ? rd(a + 4) * 4294967296 + rd(a + 8) : rd(a + 4);
        else if (t === 'trun') { const fl = rd(a) & 0xffffff, n = rd(a + 4); let q = a + 8; if (fl & 1) q += 4; if (fl & 4) q += 4; for (let i = 0; i < n; i++) { let d = dflt; if (fl & 0x100) { d = rd(q); q += 4; } if (fl & 0x200) q += 4; if (fl & 0x400) q += 4; if (fl & 0x800) q += 4; dur += d; } }
      });
      if (base !== null && sb._ts) out.push([base / sb._ts, (base + dur) / sb._ts]);
    });
  });
  return out;
}
const MSE_QUOTA = 150 * 1024 * 1024;
function mseTypeOk(t) {
  t = String(t).trim().toLowerCase(); const m = /^(video|audio)\/(mp4|webm)\s*(?:;\s*codecs\s*=\s*"?([^"]*)"?)?\s*$/.exec(t); if (!m) return false;
  if (m[3] === undefined) return true;
  return m[3].split(',').every(c => /^(avc1|avc3|mp4a|hev1|hvc1|av01|vp8|vp9|vp09|opus|vorbis|flac|ac-3|ec-3)(\.|$)/.test(c.trim()));
}
function mseErr(m, n) { return domErr(m, n); }
const SourceBufferList = iface('SourceBufferList', EventTarget);
onProps(SourceBufferList.prototype, ['addsourcebuffer', 'removesourcebuffer']);
def(SourceBufferList.prototype, { get length() { return this._a.length; } });
SourceBufferList.prototype[Symbol.iterator] = function () { return this._a[Symbol.iterator](); };
function mkSbList() { const l = Object.create(SourceBufferList.prototype); hide(l, '_a', []); hide(l, '_n', 0); return l; }
function sbListSync(l) { for (let i = 0; i < l._n; i++) delete l[i]; for (let i = 0; i < l._a.length; i++) l[i] = l._a[i]; l._n = l._a.length; }
const MediaSource = iface('MediaSource', EventTarget, function MediaSource() {
  hide(this, '_rs', 'closed'); hide(this, '_d', NaN); hide(this, '_sbs', mkSbList()); hide(this, '_act', mkSbList()); hide(this, '_el', null);
});
onProps(MediaSource.prototype, ['sourceopen', 'sourceended', 'sourceclose']);
MediaSource.isTypeSupported = t => mseTypeOk(t);
MediaSource.canConstructInDedicatedWorker = true;
function msOpen(ms) { ms._rs = 'open'; fire(ms, 'sourceopen'); }
function msUpdating(ms) { return ms._sbs._a.some(b => b.updating); }
def(MediaSource.prototype, {
  get readyState() { return this._rs; }, get sourceBuffers() { return this._sbs; }, get activeSourceBuffers() { return this._act; },
  get duration() { return this._rs === 'closed' ? NaN : this._d; },
  set duration(v) {
    v = Number(v); if (v !== v || v < 0) throw new TypeError("Failed to set the 'duration' property on 'MediaSource': The value provided (" + v + ") is outside the range [0, Infinity].");
    if (this._rs !== 'open') throw mseErr("Failed to set the 'duration' property on 'MediaSource': The MediaSource's readyState is not 'open'.", 'InvalidStateError');
    if (msUpdating(this)) throw mseErr("Failed to set the 'duration' property on 'MediaSource': There are one or more SourceBuffers whose 'updating' attribute is true.", 'InvalidStateError');
    if (v !== this._d) { this._d = v; if (this._el) setTimeout(() => fire(this._el, 'durationchange'), 0); }
  },
  addSourceBuffer(type) {
    if (arguments.length < 1 || type === undefined || String(type) === '') throw new TypeError("Failed to execute 'addSourceBuffer' on 'MediaSource': The type provided ('" + (type === undefined ? 'undefined' : '') + "') is empty.");
    if (!mseTypeOk(type)) throw mseErr("Failed to execute 'addSourceBuffer' on 'MediaSource': The type provided ('" + type + "') is unsupported.", 'NotSupportedError');
    if (this._rs !== 'open') throw mseErr("Failed to execute 'addSourceBuffer' on 'MediaSource': The MediaSource's readyState is not 'open'.", 'InvalidStateError');
    if (this._sbs._a.length >= 6) throw mseErr("Failed to execute 'addSourceBuffer' on 'MediaSource': This MediaSource has reached the limit of SourceBuffer objects it can handle. No additional SourceBuffer objects may be added.", 'QuotaExceededError');
    const sb = Object.create(SourceBuffer.prototype);
    hide(sb, '_ms', this); hide(sb, '_type', String(type)); hide(sb, '_up', false); hide(sb, '_bytes', 0); hide(sb, '_rg', []); hide(sb, '_ts', 0); hide(sb, '_mode', /webm/i.test(type) ? 'segments' : 'segments'); hide(sb, '_off', 0); hide(sb, '_aws', 0); hide(sb, '_awe', Infinity);
    this._sbs._a.push(sb); this._act._a.push(sb); sbListSync(this._sbs); sbListSync(this._act);
    setTimeout(() => fire(this._sbs, 'addsourcebuffer'), 0); return sb;
  },
  removeSourceBuffer(sb) {
    if (!(sb instanceof SourceBuffer)) throw new TypeError("Failed to execute 'removeSourceBuffer' on 'MediaSource': parameter 1 is not of type 'SourceBuffer'.");
    const i = this._sbs._a.indexOf(sb); if (i < 0) throw mseErr("Failed to execute 'removeSourceBuffer' on 'MediaSource': The SourceBuffer provided is not contained in this MediaSource.", 'NotFoundError');
    if (sb._up) { sb._up = false; fire(sb, 'abort'); fire(sb, 'updateend'); }
    this._sbs._a.splice(i, 1); const j = this._act._a.indexOf(sb); if (j >= 0) this._act._a.splice(j, 1);
    sb._ms = null; sb._rg = []; sbListSync(this._sbs); sbListSync(this._act);
    setTimeout(() => fire(this._sbs, 'removesourcebuffer'), 0);
  },
  endOfStream(err) {
    if (this._rs !== 'open') throw mseErr("Failed to execute 'endOfStream' on 'MediaSource': The MediaSource's readyState is not 'open'.", 'InvalidStateError');
    if (msUpdating(this)) throw mseErr("Failed to execute 'endOfStream' on 'MediaSource': The MediaSource's updating attribute is true.", 'InvalidStateError');
    if (err !== undefined && err !== 'network' && err !== 'decode') throw new TypeError("Failed to execute 'endOfStream' on 'MediaSource': The provided value '" + err + "' is not a valid enum value of type EndOfStreamError.");
    this._rs = 'ended';
    if (err === undefined) { const e = msBuffered(this).reduce((m, x) => Math.max(m, x[1]), 0); if (e > 0 || this._d !== this._d) this._d = e || this._d; }
    setTimeout(() => fire(this, 'sourceended'), 0);
  },
  setLiveSeekableRange(s, e) { if (this._rs !== 'open') throw mseErr("Failed to execute 'setLiveSeekableRange' on 'MediaSource': The MediaSource's readyState is not 'open'.", 'InvalidStateError'); },
  clearLiveSeekableRange() { if (this._rs !== 'open') throw mseErr("Failed to execute 'clearLiveSeekableRange' on 'MediaSource': The MediaSource's readyState is not 'open'.", 'InvalidStateError'); },
});
const SourceBuffer = iface('SourceBuffer', EventTarget);
onProps(SourceBuffer.prototype, ['updatestart', 'update', 'updateend', 'error', 'abort']);
function sbCheck(sb, name) {
  if (!sb._ms) throw mseErr("Failed to execute '" + name + "' on 'SourceBuffer': This SourceBuffer has been removed from the parent media source.", 'InvalidStateError');
  if (sb._up) throw mseErr("Failed to execute '" + name + "' on 'SourceBuffer': This SourceBuffer is still processing an 'appendBuffer' or 'remove' operation.", 'InvalidStateError');
}
function sbReopen(sb) { const ms = sb._ms; if (ms._rs === 'ended') { ms._rs = 'open'; setTimeout(() => fire(ms, 'sourceopen'), 0); } }
// операция асинхронна: updatestart, затем (после «разбора») update и updateend
function sbRun(sb, work) {
  sb._up = true;
  setTimeout(() => { if (sb._up) fire(sb, 'updatestart'); }, 0);
  setTimeout(() => { if (!sb._up) return; try { work(); } catch (e) { sb._up = false; fire(sb, 'error'); fire(sb, 'updateend'); return; } sb._up = false; fire(sb, 'update'); fire(sb, 'updateend'); }, 0);
}
def(SourceBuffer.prototype, {
  get updating() { return this._up; }, get buffered() { if (!this._ms) throw mseErr("Failed to read the 'buffered' property from 'SourceBuffer': This SourceBuffer has been removed from the parent media source.", 'InvalidStateError'); return mkRanges(this._rg.map(x => x.slice())); },
  get mode() { return this._mode; }, set mode(v) { v = String(v); if (v !== 'segments' && v !== 'sequence') return; if (!this._ms) throw mseErr("Failed to set the 'mode' property on 'SourceBuffer': This SourceBuffer has been removed from the parent media source.", 'InvalidStateError'); if (this._up) throw mseErr("Failed to set the 'mode' property on 'SourceBuffer': This SourceBuffer is still processing an 'appendBuffer' or 'remove' operation.", 'InvalidStateError'); this._mode = v; },
  get timestampOffset() { return this._off; }, set timestampOffset(v) { v = Number(v); if (v !== v) throw new TypeError("Failed to set the 'timestampOffset' property on 'SourceBuffer': The provided double value is non-finite."); sbCheck(this, 'timestampOffset'); this._off = v; },
  get appendWindowStart() { return this._aws; }, set appendWindowStart(v) { v = Number(v); sbCheck(this, 'appendWindowStart'); if (v < 0 || v >= this._awe) throw new TypeError("Failed to set the 'appendWindowStart' property on 'SourceBuffer': The provided value (" + v + ") is outside the range [0, " + this._awe + ")."); this._aws = v; },
  get appendWindowEnd() { return this._awe; }, set appendWindowEnd(v) { v = Number(v); sbCheck(this, 'appendWindowEnd'); if (v !== v) throw new TypeError("Failed to set the 'appendWindowEnd' property on 'SourceBuffer': The provided value is non-finite."); if (v <= this._aws) throw new TypeError("Failed to set the 'appendWindowEnd' property on 'SourceBuffer': The provided value (" + v + ") is less than or equal to the append window start."); this._awe = v; },
  appendBuffer(data) {
    const u = toU8(data);
    if (!u) throw new TypeError("Failed to execute 'appendBuffer' on 'SourceBuffer': The provided value is not of type '(ArrayBuffer or ArrayBufferView)'.");
    sbCheck(this, 'appendBuffer');
    if (this._ms._rs === 'closed') throw mseErr("Failed to execute 'appendBuffer' on 'SourceBuffer': The MediaSource's readyState is not 'open' or 'ended'.", 'InvalidStateError');
    if (this._bytes + u.length > MSE_QUOTA) throw mseErr("Failed to execute 'appendBuffer' on 'SourceBuffer': The SourceBuffer is full, and cannot free space to append additional buffers.", 'QuotaExceededError');
    sbReopen(this);
    const copy = u.slice(0, Math.min(u.length, 1 << 22)); this._bytes += u.length; const sb = this;
    sbRun(this, () => { for (const r of mp4Scan(sb, copy)) sb._rg = rgAdd(sb._rg, r[0] + sb._off, r[1] + sb._off); });
  },
  remove(start, end) {
    start = Number(start); end = Number(end);
    sbCheck(this, 'remove');
    if (this._ms._rs !== 'open' && this._ms._rs !== 'ended') throw mseErr("Failed to execute 'remove' on 'SourceBuffer': The MediaSource's readyState is not 'open' or 'ended'.", 'InvalidStateError');
    const d = this._ms._d;
    if (start !== start || start < 0 || start === Infinity || (d === d && start > d)) throw new TypeError("Failed to execute 'remove' on 'SourceBuffer': The start provided (" + start + ") is outside the range [0, " + d + "].");
    if (end !== end || end <= start) throw new TypeError("Failed to execute 'remove' on 'SourceBuffer': The end provided (" + end + ") is less than or equal to start (" + start + ").");
    sbReopen(this); const sb = this;
    sbRun(this, () => { const was = sb._rg; sb._rg = rgSub(was, start, end); if (!sb._rg.length) sb._bytes = 0; });
  },
  abort() {
    if (!this._ms || this._ms._rs !== 'open') throw mseErr("Failed to execute 'abort' on 'SourceBuffer': " + (this._ms ? "The parent media source's readyState is not 'open'." : 'This SourceBuffer has been removed from the parent media source.'), 'InvalidStateError');
    if (this._up) { this._up = false; fire(this, 'abort'); fire(this, 'updateend'); }
    this._aws = 0; this._awe = Infinity;
  },
  changeType(t) {
    if (t === undefined || String(t) === '') throw new TypeError("Failed to execute 'changeType' on 'SourceBuffer': The type provided ('') is empty.");
    if (!mseTypeOk(t)) throw mseErr("Failed to execute 'changeType' on 'SourceBuffer': The type provided ('" + t + "') is not supported.", 'NotSupportedError');
    sbCheck(this, 'changeType'); this._type = String(t);
  },
});
// привязка к элементу: адрес из URL.createObjectURL(mediaSource) в src запускает «sourceopen»
function mediaAttach(el) {
  const u = el.getAttribute('src'); const ms = u ? blobStore.get(new URLp(u, PAGE.url).href) : null;
  const old = el._ms;
  if (old && old !== ms) { old._rs = 'closed'; old._el = null; setTimeout(() => fire(old, 'sourceclose'), 0); for (const b of old._sbs._a) { b._ms = null; b._up = false; b._rg = []; } old._sbs._a.length = 0; old._act._a.length = 0; sbListSync(old._sbs); sbListSync(old._act); el._ms = null; }
  if (ms instanceof MediaSource && ms !== old) {
    if (ms._rs !== 'closed') { el.dispatchEvent && fire(el, 'error'); return; }
    el._ms = ms; ms._el = el; setTimeout(() => { fire(el, 'loadstart'); if (ms._el === el && ms._rs === 'closed') msOpen(ms); }, 0);
  }
}
{
  const d = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, 'src');
  Object.defineProperty(HTMLMediaElement.prototype, 'src', { get: d.get, set(v) { d.set.call(this, v); mediaAttach(this); }, configurable: true, enumerable: true });
  const ld = HTMLMediaElement.prototype.load; HTMLMediaElement.prototype.load = function () { mediaAttach(this); return ld.call(this); };
}
G.ManagedMediaSource = undefined;
iface('MediaKeys', null); iface('MediaKeySession', EventTarget); iface('MediaKeySystemAccess', null); iface('TextTrack', EventTarget); iface('VTTCue', null, function VTTCue(s, e, t) { this.startTime = s; this.endTime = e; this.text = t; });
G.AudioContext = iface('AudioContext', EventTarget, function AudioContext() { this.state = 'suspended'; this.sampleRate = 48000; this.currentTime = 0; this.destination = {}; });
def(G.AudioContext.prototype, { resume() { return Promise.resolve(); }, suspend() { return Promise.resolve(); }, close() { return Promise.resolve(); }, createGain() { return { gain: { value: 1 }, connect() {}, disconnect() {} }; }, createMediaElementSource() { return { connect() {}, disconnect() {} }; }, createAnalyser() { return { connect() {}, disconnect() {}, getByteFrequencyData() {} }; }, createDynamicsCompressor() { return { connect() {}, disconnect() {} }; }, createOscillator() { return { connect() {}, start() {}, stop() {}, frequency: { value: 0 } }; }, createBuffer() { return {}; }, createBufferSource() { return { connect() {}, start() {} }; }, decodeAudioData() { return Promise.reject(domErr('', 'EncodingError')); } });
G.webkitAudioContext = G.AudioContext; iface('OfflineAudioContext', G.AudioContext);
G.Notification = iface('Notification', EventTarget, function Notification() {}); G.Notification.permission = 'default'; G.Notification.requestPermission = () => Promise.resolve('default');
G.PaymentRequest = undefined;
G.speechSynthesis = { speak() {}, cancel() {}, pause() {}, resume() {}, getVoices() { return []; }, speaking: false, pending: false, paused: false, addEventListener() {}, removeEventListener() {} };
G.DOMParser = iface('DOMParser', null, function DOMParser() {});
G.DOMParser.prototype.parseFromString = function (s, type) { const d = newDocument(); const b = new TreeBuilder(d, null); for (const t of host.parse(String(s))) { if (t[0] === 1) { const el = b.start(t[1], t[2], t[3]); if (el && el[S.name] === 'script') el[S.started] = true; } else if (t[0] === 2) b.end(t[1]); else if (t[0] === 3) b.text(t[1]); else if (t[0] === 4) b.comment(t[1]); } b.ensureBody(); return d; };
G.XMLSerializer = iface('XMLSerializer', null, function XMLSerializer() {}); G.XMLSerializer.prototype.serializeToString = function (n) { return serialize(n); };
G.DOMMatrix = iface('DOMMatrix', null, function DOMMatrix() { Object.assign(this, { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0, m11: 1, m12: 0, m21: 0, m22: 1, m41: 0, m42: 0, is2D: true, isIdentity: true }); }); G.WebKitCSSMatrix = G.DOMMatrix; iface('DOMMatrixReadOnly', null);
G.DOMPoint = iface('DOMPoint', null, function DOMPoint(x, y, z, w) { this.x = x || 0; this.y = y || 0; this.z = z || 0; this.w = w === undefined ? 1 : w; });
G.DOMStringList = iface('DOMStringList', null);
G.Path2D = iface('Path2D', null, function Path2D() {}); G.ImageData = iface('ImageData', null, function ImageData(w, h) { this.width = w; this.height = h; this.data = new Uint8ClampedArray(w * h * 4); });
// 2D-контекст без рисования: состояние хранится, вызовы ничего не рисуют (пикселей у движка пока нет)
G.CanvasRenderingContext2D = iface('CanvasRenderingContext2D', null, function CanvasRenderingContext2D(c) { this.canvas = c || null; this.__st = []; });
(function () {
  const P = G.CanvasRenderingContext2D.prototype;
  const st = { fillStyle: '#000000', strokeStyle: '#000000', lineWidth: 1, lineCap: 'butt', lineJoin: 'miter', miterLimit: 10, globalAlpha: 1, globalCompositeOperation: 'source-over', font: '10px sans-serif', textAlign: 'start', textBaseline: 'alphabetic', direction: 'inherit', shadowBlur: 0, shadowColor: 'rgba(0, 0, 0, 0)', shadowOffsetX: 0, shadowOffsetY: 0, lineDashOffset: 0, imageSmoothingEnabled: true, filter: 'none' };
  for (const k in st) P[k] = st[k];
  const noop = () => {};
  for (const m of ['fillRect', 'strokeRect', 'clearRect', 'beginPath', 'closePath', 'moveTo', 'lineTo', 'bezierCurveTo', 'quadraticCurveTo', 'arc', 'arcTo', 'ellipse', 'rect', 'roundRect', 'fill', 'stroke', 'clip', 'fillText', 'strokeText', 'drawImage', 'putImageData', 'translate', 'rotate', 'scale', 'transform', 'setTransform', 'resetTransform', 'setLineDash', 'drawFocusIfNeeded', 'reset']) P[m] = noop;
  P.save = function () { const o = {}; for (const k in st) o[k] = this[k]; this.__st.push(o); };
  P.restore = function () { const o = this.__st.pop(); if (o) for (const k in o) this[k] = o[k]; };
  P.getLineDash = () => [];
  P.isPointInPath = P.isPointInStroke = () => false;
  P.measureText = function (t) { const w = String(t).length * (parseFloat(this.font) || 10) * 0.55; return { width: w, actualBoundingBoxLeft: 0, actualBoundingBoxRight: w, actualBoundingBoxAscent: 8, actualBoundingBoxDescent: 2, fontBoundingBoxAscent: 9, fontBoundingBoxDescent: 3 }; };
  const img = (w, h) => ({ width: w | 0, height: h | 0, data: new Uint8ClampedArray(Math.max(0, (w | 0) * (h | 0) * 4)) });
  P.createImageData = function (w, h) { return typeof w === 'object' ? img(w.width, w.height) : img(w, h); };
  P.getImageData = function (x, y, w, h) { return img(w, h); };
  const grad = () => ({ addColorStop: noop });
  P.createLinearGradient = P.createRadialGradient = P.createConicGradient = grad;
  P.createPattern = () => ({ setTransform: noop });
  P.getTransform = () => ({ a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 });
  P.getContextAttributes = () => ({ alpha: true, desynchronized: false, colorSpace: 'srgb', willReadFrequently: false });
})();
G.Path2D = G.Path2D || function Path2D() {}; for (const m of ['moveTo', 'lineTo', 'bezierCurveTo', 'quadraticCurveTo', 'arc', 'arcTo', 'ellipse', 'rect', 'closePath', 'addPath']) G.Path2D.prototype[m] = function () {};
G.OffscreenCanvas = iface('OffscreenCanvas', EventTarget, function OffscreenCanvas(w, h) { this.width = w; this.height = h; }); G.OffscreenCanvas.prototype.getContext = function () { return null; };
G.ImageBitmap = iface('ImageBitmap', null); G.createImageBitmap = () => Promise.reject(domErr('', 'InvalidStateError'));
G.WeakRef = G.WeakRef || setName(function WeakRef(t) { if (Object(t) !== t) throw new TypeError('WeakRef: target must be an object'); hide(this, '_t', t); }, 'WeakRef'); if (!G.WeakRef.prototype.deref) G.WeakRef.prototype.deref = function () { return this._t; };
G.FinalizationRegistry = G.FinalizationRegistry || setName(function FinalizationRegistry(cb) {}, 'FinalizationRegistry'); G.FinalizationRegistry.prototype.register = G.FinalizationRegistry.prototype.register || function () {}; G.FinalizationRegistry.prototype.unregister = G.FinalizationRegistry.prototype.unregister || function () { return false; };
G.Intl = G.Intl || {};
(function () {
  const loc = (l) => { l = Array.isArray(l) ? l[0] : l; return String(l || 'en-US'); };
  const seps = (l) => /^(ru|uk|be|pl|cs|sk|bg|fr|nb|no|sv|fi|kk|ky)/.test(l) ? [/^(fr)/.test(l) ? ' ' : ' ', ','] : /^(de|es|it|pt|tr|nl|id|da|el|ro|hr|sl|sr)/.test(l) ? ['.', ','] : [',', '.'];
  const compactWords = (l) => /^ru/.test(l) ? [[1e12, ' трлн'], [1e9, ' млрд'], [1e6, ' млн'], [1e3, ' тыс.']] : [[1e12, 'T'], [1e9, 'B'], [1e6, 'M'], [1e3, 'K']];
  function canon(l) { return [].concat(l || []).map((t) => String(t).split(/[-_]/).map((p, i) => i === 0 ? p.toLowerCase() : p.length === 2 ? p.toUpperCase() : p.length === 4 ? p[0].toUpperCase() + p.slice(1).toLowerCase() : p.toLowerCase()).join('-')); }
  function fmt(x, l, o) {
    o = o || {};
    if (typeof x === 'bigint') { let b = x < 0n ? -x : x, t = b.toString(); if (o.useGrouping !== false) t = t.replace(/\B(?=(\d{3})+(?!\d))/g, seps(l)[0]); return (x < 0n ? '-' : '') + t; }
    x = Number(x);
    if (x !== x) return 'NaN'; if (x === Infinity) return '∞'; if (x === -Infinity) return '-∞';
    const [g, d] = seps(l); let suffix = '', neg = x < 0; x = Math.abs(x);
    let minF = o.minimumFractionDigits, maxF = o.maximumFractionDigits;
    if (o.style === 'percent') { x *= 100; suffix = '%'; if (maxF === undefined) maxF = Math.max(minF || 0, 0); }
    if (o.notation === 'compact') {
      for (const [v, w] of compactWords(l)) if (x >= v) { x /= v; suffix = w + suffix; break; }
      if (maxF === undefined) maxF = x < 100 && suffix ? 1 : 0;
    }
    if (minF === undefined) minF = o.style === 'currency' ? 2 : 0;
    if (maxF === undefined) maxF = Math.max(minF, o.style === 'currency' ? 2 : 3);
    if (maxF < minF) maxF = minF;
    let str = x >= 1e21 ? BigInt(x).toString() : x.toFixed(Math.min(maxF, 100));
    if (str.indexOf('.') >= 0) { let [i, f] = str.split('.'); while (f.length > minF && f.endsWith('0')) f = f.slice(0, -1); str = f ? i + '.' + f : i; }
    let [ip, fp] = str.split('.');
    if (o.minimumIntegerDigits) ip = ip.padStart(o.minimumIntegerDigits, '0');
    if (o.useGrouping !== false && !(o.notation === 'compact' && ip.length < 5)) ip = ip.replace(/\B(?=(\d{3})+(?!\d))/g, g);
    let r = fp ? ip + d + fp : ip;
    if (o.style === 'currency') { const sym = { USD: '$', EUR: '€', RUB: '₽', GBP: '£', KGS: 'с' }[o.currency] || o.currency; r = /^ru/.test(l) ? r + ' ' + sym : sym + r; }
    return (neg ? '-' : '') + r + suffix;
  }
  function NumberFormat(l, o) { if (!(this instanceof NumberFormat)) return new NumberFormat(l, o); this._l = loc(l); this._o = o || {}; }
  NumberFormat.prototype.format = function (x) { return fmt(x, this._l, this._o); };
  NumberFormat.prototype.formatToParts = function (x) { return [{ type: 'literal', value: this.format(x) }]; };
  NumberFormat.prototype.resolvedOptions = function () { return Object.assign({ locale: this._l, numberingSystem: 'latn' }, this._o); };
  NumberFormat.supportedLocalesOf = (l) => canon(l);
  const MON = ['January','February','March','April','May','June','July','August','September','October','November','December'];
  const MONR = ['января','февраля','марта','апреля','мая','июня','июля','августа','сентября','октября','ноября','декабря'];
  const p2 = (n) => String(n).padStart(2, '0');
  const WD = ['Sunday','Monday','Tuesday','Wednesday','Thursday','Friday','Saturday'];
  function dfmt(d, l, o, kind) {
    d = d === undefined ? new Date() : new Date(d); if (isNaN(d)) return 'Invalid Date';
    o = o || {}; const ru = /^ru/.test(l); const utc = o.timeZone === 'UTC';
    const Y = utc ? d.getUTCFullYear() : d.getFullYear(), M = utc ? d.getUTCMonth() : d.getMonth(), D = utc ? d.getUTCDate() : d.getDate();
    const h = utc ? d.getUTCHours() : d.getHours(), mi = utc ? d.getUTCMinutes() : d.getMinutes(), se = utc ? d.getUTCSeconds() : d.getSeconds();
    const hasDate = o.year || o.month || o.day || o.dateStyle || o.weekday, hasTime = o.hour || o.minute || o.second || o.timeStyle;
    const wantDate = hasDate || o.weekday || (!hasTime && kind !== 'time'), wantTime = hasTime || (!hasDate && kind !== 'date' && kind === 'time') || kind === 'both' && !hasDate && !hasTime;
    let parts = [];
    if (wantDate) {
      if (o.month === 'long' || o.month === 'short' || o.dateStyle === 'long' || o.dateStyle === 'medium') { const mn = ru ? MONR[M] : MON[M]; const mm = o.month === 'short' || o.dateStyle === 'medium' ? mn.slice(0, 3) : mn; parts.push(ru ? D + ' ' + mm + (o.year || o.dateStyle ? ' ' + Y + ' г.' : '') : mm + ' ' + D + (o.year || o.dateStyle ? ', ' + Y : '')); }
      else if (o.weekday && !o.year && !o.month && !o.day) { const w = WD[utc ? d.getUTCDay() : d.getDay()]; parts.push(o.weekday === 'long' ? w : o.weekday === 'narrow' ? w[0] : w.slice(0, 3)); }
      else parts.push(ru || /^(tr|pl|uk|be|kk|ky|fi|nb|no|da|cs|sk)/.test(l) ? p2(D) + '.' + p2(M + 1) + '.' + Y : /^de/.test(l) ? D + '.' + (M + 1) + '.' + Y : /^(en-(GB|AU|NZ|IN|IE)|fr|es|it|pt)/.test(l) ? p2(D) + '/' + p2(M + 1) + '/' + Y : (M + 1) + '/' + D + '/' + Y);
    }
    if (wantTime) { const h12 = o.hour12 !== undefined ? o.hour12 : !ru; const hh = h12 ? (h % 12 || 12) : p2(h); parts.push(hh + ':' + p2(mi) + (o.second || kind === 'both' || kind === 'time' && !o.hour ? ':' + p2(se) : '') + (h12 ? (h < 12 ? ' AM' : ' PM') : '')); }
    return parts.join(ru ? ', ' : ', ');
  }
  function DateTimeFormat(l, o) { if (!(this instanceof DateTimeFormat)) return new DateTimeFormat(l, o); this._l = loc(l); this._o = o || {}; }
  DateTimeFormat.prototype.format = function (d) { return dfmt(d, this._l, this._o, 'date'); };
  DateTimeFormat.prototype.formatToParts = function (d) { return [{ type: 'literal', value: this.format(d) }]; };
  DateTimeFormat.prototype.resolvedOptions = function () { return { locale: this._l, calendar: 'gregory', numberingSystem: 'latn', timeZone: this._o.timeZone || 'UTC' }; };
  DateTimeFormat.supportedLocalesOf = (l) => canon(l);
  function PluralRules(l, o) { if (!(this instanceof PluralRules)) return new PluralRules(l, o); this._l = loc(l); this._o = o || {}; }
  PluralRules.prototype.select = function (n) { n = +n; if (this._o && this._o.type === 'ordinal') { var a = n % 10, b = n % 100; return a === 1 && b !== 11 ? 'one' : a === 2 && b !== 12 ? 'two' : a === 3 && b !== 13 ? 'few' : 'other'; } return n === 1 ? 'one' : 'other'; };
  PluralRules.prototype.resolvedOptions = function () { return { locale: this._l, type: (this._o && this._o.type) || 'cardinal' }; };
  function ListFormat(l, o) { this._o = o || {}; }
  ListFormat.prototype.format = function (a) { a = Array.from(a); const w = this._o.type === 'disjunction' ? 'or' : 'and'; return a.length < 3 ? a.join(' ' + w + ' ') : a.slice(0, -1).join(', ') + ', ' + w + ' ' + a[a.length - 1]; };
  function RelativeTimeFormat(l, o) { this._o = o || {}; }
  RelativeTimeFormat.prototype.format = function (v, u) { u = String(u).replace(/s$/, ''); if (this._o.numeric === 'auto') { var w = { day: ['yesterday', 'today', 'tomorrow'], year: ['last year', 'this year', 'next year'], month: ['last month', 'this month', 'next month'], week: ['last week', 'this week', 'next week'], hour: [, 'this hour'], minute: [, 'this minute'], second: [, 'now'] }[u]; if (w && (v === -1 || v === 0 || v === 1) && w[v + 1]) return w[v + 1]; } const a = Math.abs(v); const t = a + ' ' + u + (a === 1 ? '' : 's'); return v < 0 ? t + ' ago' : 'in ' + t; };
  function Collator(l, o) { if (!(this instanceof Collator)) return new Collator(l, o); this._o = o || {}; this._l = loc(l); var self = this; Object.defineProperty(this, 'compare', { configurable: true, get: function () { var f = function (a, b) { return Collator.prototype.compare.call(self, a, b); }; Object.defineProperty(this, 'compare', { value: f, configurable: true }); return f; } }); }
  var nativeLC = String.prototype.localeCompare;
  var noAcc = function (s) { return s.normalize('NFD').replace(/[\u0300-\u036f]/g, ''); };
  Collator.prototype.compare = function (a, b) {
    a = String(a); b = String(b); var sv = this._o.sensitivity;
    if (sv === 'base' || sv === 'accent') { a = a.toLowerCase(); b = b.toLowerCase(); }
    if (sv === 'base' || sv === 'case') { a = noAcc(a); b = noAcc(b); }
    if (this._o.numeric) {
      var ra = a.match(/\d+|\D+/g) || [], rb = b.match(/\d+|\D+/g) || [];
      for (var i = 0; i < ra.length && i < rb.length; i++) {
        var x = ra[i], y = rb[i], dx = x.charCodeAt(0) >= 48 && x.charCodeAt(0) <= 57, dy = y.charCodeAt(0) >= 48 && y.charCodeAt(0) <= 57, r;
        if (dx && dy) { r = +x < +y ? -1 : +x > +y ? 1 : 0; } else { r = nativeLC.call(x, y); }
        if (r) return r;
      }
      return ra.length < rb.length ? -1 : ra.length > rb.length ? 1 : 0;
    }
    return nativeLC.call(a, b);
  };
  function Segmenter(l, o) { this._o = o || {}; } Segmenter.prototype.segment = function (s) { return Array.from(String(s)).map((c, i) => ({ segment: c, index: i, input: s })); };
  Object.assign(G.Intl, { NumberFormat, DateTimeFormat, PluralRules, ListFormat, RelativeTimeFormat, Collator, Segmenter, getCanonicalLocales: canon, supportedValuesOf: () => [], DisplayNames: function DisplayNames(l, o) { this._o = o || {}; } });
  G.Intl.DisplayNames.prototype.of = function (c) { return String(c); };
  for (const C of [NumberFormat, DateTimeFormat, PluralRules, ListFormat, RelativeTimeFormat, Collator, Segmenter, G.Intl.DisplayNames]) { if (!C.supportedLocalesOf) C.supportedLocalesOf = canon; Object.defineProperty(C.prototype, Symbol.toStringTag, { value: 'Intl.' + C.name, configurable: true }); }
  Object.defineProperty(G.Intl, Symbol.toStringTag, { value: 'Intl', configurable: true });
  const def = (o, n, f, len) => { const m = ({ [n](a, b, c) { return f.call(this, a, b, c); } })[n]; Object.defineProperty(m, 'length', { value: len || 0, configurable: true }); return Object.defineProperty(o, n, { value: m, writable: true, configurable: true, enumerable: false }); };
  def(Number.prototype, 'toLocaleString', function (l, o) { return fmt(this, loc(l), o); });
  def(BigInt.prototype, 'toLocaleString', function (l, o) { return fmt(this.valueOf(), loc(l), o); });
  def(Date.prototype, 'toLocaleDateString', function (l, o) { return dfmt(this, loc(l), o, 'date'); });
  def(Date.prototype, 'toLocaleTimeString', function (l, o) { return dfmt(this, loc(l), o, 'time'); });
  def(Date.prototype, 'toLocaleString', function (l, o) { return dfmt(this, loc(l), o, 'both'); });
  def(Array.prototype, 'toLocaleString', function (l, o) { return this.map((x) => x == null ? '' : x.toLocaleString(l, o)).join(','); });
  def(String.prototype, 'localeCompare', function (b, l, o) { if (this == null) throw new TypeError('String.prototype.localeCompare called on null or undefined'); return Collator.prototype.compare.call({ _o: o || {} }, String(this), b); }, 1);
  Object.defineProperty(G.Intl, Symbol.toStringTag, { value: 'Intl', configurable: true });
})();

const B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
if (!G.btoa) G.btoa = function btoa(s) { s = String(s); let r = ''; for (let i = 0; i < s.length; i += 3) { const a = s.charCodeAt(i), b = s.charCodeAt(i + 1), c = s.charCodeAt(i + 2); if (a > 255 || b > 255 || c > 255) throw new DOMException("Failed to execute 'btoa' on 'Window': The string to be encoded contains characters outside of the Latin1 range.", 'InvalidCharacterError'); const n = (a << 16) | ((b || 0) << 8) | (c || 0); r += B64[n >> 18 & 63] + B64[n >> 12 & 63] + (i + 1 < s.length ? B64[n >> 6 & 63] : '=') + (i + 2 < s.length ? B64[n & 63] : '='); } return r; };
if (!G.atob) G.atob = function atob(s) { s = String(s).replace(/[\t\n\f\r ]/g, ''); if (s.length % 4 === 0) s = s.replace(/==?$/, ''); if (s.length % 4 === 1 || /[^A-Za-z0-9+\/]/.test(s)) throw new DOMException("Failed to execute 'atob' on 'Window': The string to be decoded is not correctly encoded.", 'InvalidCharacterError'); let r = '', bits = 0, n = 0; for (const ch of s) { n = (n << 6) | B64.indexOf(ch); bits += 6; if (bits >= 8) { bits -= 8; r += String.fromCharCode(n >> bits & 255); } } return r; };
// свойства окна
{
  const ownVals = {
    document: null, location, navigator, history, screen, localStorage, sessionStorage, customElements, crypto, trustedTypes, indexedDB, caches, CSS,
    clientInformation: navigator, styleMedia: { type: 'screen', matchMedium() { return false; } },
    name: '', status: '', closed: false, opener: null, frameElement: null, length: 0, origin: '', isSecureContext: true, crossOriginIsolated: false, originAgentCluster: false,
    innerWidth: VW, innerHeight: VH, outerWidth: VW, outerHeight: VH + 87, devicePixelRatio: DPR, screenX: 0, screenY: 0, screenLeft: 0, screenTop: 0, scrollX: 0, scrollY: 0, pageXOffset: 0, pageYOffset: 0,
    visualViewport: Object.assign(Object.create(EventTarget.prototype), { width: VW, height: VH, scale: 1, offsetLeft: 0, offsetTop: 0, pageLeft: 0, pageTop: 0, onresize: null, onscroll: null }),
    locationbar: { visible: true }, menubar: { visible: true }, personalbar: { visible: true }, scrollbars: { visible: true }, statusbar: { visible: true }, toolbar: { visible: true },
    external: { AddSearchProvider() {}, IsSearchProviderInstalled() {} }, chrome: { app: { isInstalled: false, getDetails() { return null; }, getIsInstalled() { return false; }, InstallState: {}, RunningState: {} }, runtime: undefined, loadTimes() { return {}; }, csi() { return {}; } },
    scheduler: theScheduler,
    navigation: undefined, launchQueue: undefined, cookieStore: undefined, sharedStorage: undefined,
  };
  for (const k in ownVals) G[k] = ownVals[k];
  def(G, {
    scrollTo() {}, scrollBy() {}, scroll() {}, moveTo() {}, moveBy() {}, resizeTo() {}, resizeBy() {}, focus() {}, blur() {}, stop() {}, print() {}, close() {},
    alert(m) { console.log('[alert] ' + m); }, confirm(m) { console.log('[confirm] ' + m); return false; }, prompt(m) { console.log('[prompt] ' + m); return null; },
    open(u) { netLog.push('OPEN ' + u); return null; }, find() { return false; }, captureEvents() {}, releaseEvents() {},
    postMessage(m, o) { const d = structuredClone(m); postTask(() => fire(G, 'message', { data: d, origin: PAGE.origin, source: G }, MessageEvent)); },
    atob: G.atob, btoa: G.btoa, getScreenDetails() { return Promise.reject(domErr('', 'NotAllowedError')); }, queryLocalFonts() { return Promise.resolve([]); },
    showOpenFilePicker() { return Promise.reject(domErr('', 'AbortError')); }, showSaveFilePicker() { return Promise.reject(domErr('', 'AbortError')); }, showDirectoryPicker() { return Promise.reject(domErr('', 'AbortError')); },
    webkitRequestAnimationFrame: G.requestAnimationFrame, webkitCancelAnimationFrame: G.cancelAnimationFrame,
  });
  G.top = G; G.parent = G; G.frames = G; G.self = G; G.window = G;
  Object.defineProperty(G, '__rej', { configurable: true, writable: true, value: function (type, promise, reason) { return fire(G, type, { promise, reason, cancelable: type === 'unhandledrejection' }, G.PromiseRejectionEvent); } });
  delete G.global;
}
// ---------- Performance Timeline: записи, mark/measure, PerformanceObserver ----------
const PerformanceEntry = iface('PerformanceEntry', null);
for (const k of ['name', 'entryType', 'startTime', 'duration']) Object.defineProperty(PerformanceEntry.prototype, k, { get() { return this._d[k]; }, enumerable: true, configurable: true });
def(PerformanceEntry.prototype, { toJSON() { const o = {}; for (const k of ['name', 'entryType', 'startTime', 'duration']) o[k] = this._d[k]; if ('detail' in this._d) o.detail = this._d.detail; return o; } });
const PerformanceMark = iface('PerformanceMark', PerformanceEntry, function PerformanceMark(name, o) {
  if (arguments.length < 1) throw new TypeError("Failed to construct 'PerformanceMark': 1 argument required, but only 0 present.");
  const m = perfMake(PerformanceMark.prototype, String(name), 'mark', o && o.startTime !== undefined ? Number(o.startTime) : performance.now(), 0, o && o.detail !== undefined ? structuredClone(o.detail) : null);
  if (m.startTime < 0 || m.startTime !== m.startTime) throw new TypeError("Failed to construct 'PerformanceMark': '" + (o && o.startTime) + "' is an invalid startTime.");
  return m;
});
Object.defineProperty(PerformanceMark.prototype, 'detail', { get() { return this._d.detail; }, enumerable: true, configurable: true });
const PerformanceMeasure = iface('PerformanceMeasure', PerformanceEntry);
Object.defineProperty(PerformanceMeasure.prototype, 'detail', { get() { return this._d.detail; }, enumerable: true, configurable: true });
const PerformanceNavigationTiming = iface('PerformanceNavigationTiming', PerformanceEntry);
for (const k of ['type', 'redirectCount', 'transferSize', 'encodedBodySize', 'decodedBodySize', 'initiatorType', 'nextHopProtocol', 'responseStatus']) Object.defineProperty(PerformanceNavigationTiming.prototype, k, { get() { return this._d[k]; }, enumerable: true, configurable: true });
const PerformancePaintTiming = iface('PerformancePaintTiming', PerformanceEntry);
function perfMake(proto, name, type, start, dur, detail) {
  const e = Object.create(proto); hide(e, '_d', { name, entryType: type, startTime: start, duration: dur });
  if (detail !== undefined) e._d.detail = detail; return e;
}
const perfBuf = [], perfObs = new Set(); let perfTaskT = false;
function perfList(type, name) {
  const nav = perfNav(); const all = nav ? [nav].concat(perfBuf) : perfBuf.slice();
  return all.filter(e => (type === null || e._d.entryType === type) && (name === null || e._d.name === name)).sort((a, b) => a._d.startTime - b._d.startTime);
}
let perfNavEntry = null; function perfNav() { return perfNavEntry; }
function perfPush(e) {
  perfBuf.push(e);
  for (const o of perfObs) if (o._types.has(e._d.entryType)) { o._q.push(e); if (!perfTaskT) { perfTaskT = true; postTask(perfDeliver); } }
}
function perfDeliver() {
  perfTaskT = false;
  for (const o of Array.from(perfObs)) { const q = o._q; if (!q.length) continue; o._q = []; const l = Object.create(PerformanceObserverEntryList.prototype); hide(l, '_l', q.sort((a, b) => a._d.startTime - b._d.startTime)); try { o._cb.call(o, l, o); } catch (e) { report(e); } }
}
const NAVTIMES = ['navigationStart', 'unloadEventStart', 'unloadEventEnd', 'redirectStart', 'redirectEnd', 'fetchStart', 'domainLookupStart', 'domainLookupEnd', 'connectStart', 'connectEnd', 'secureConnectionStart', 'requestStart', 'responseStart', 'responseEnd', 'domLoading', 'domInteractive', 'domContentLoadedEventStart', 'domContentLoadedEventEnd', 'domComplete', 'loadEventStart', 'loadEventEnd'];
function perfMarkTime(x, fn) {
  if (typeof x === 'number') { if (x < 0 || x !== x) throw new TypeError("Failed to execute '" + fn + "' on 'Performance': The provided timestamp is invalid."); return x; }
  x = String(x);
  for (let i = perfBuf.length - 1; i >= 0; i--) if (perfBuf[i]._d.entryType === 'mark' && perfBuf[i]._d.name === x) return perfBuf[i]._d.startTime;
  if (NAVTIMES.indexOf(x) >= 0) { const v = performance.timing[x]; return v ? v - performance.timeOrigin : 0; }
  throw domErr("Failed to execute '" + fn + "' on 'Performance': The mark '" + x + "' does not exist.", 'SyntaxError');
}
function perfMark(name, o) {
  if (arguments.length < 1) throw new TypeError("Failed to execute 'mark' on 'Performance': 1 argument required, but only 0 present.");
  if (NAVTIMES.indexOf(String(name)) >= 0) throw domErr("Failed to execute 'mark' on 'Performance': '" + name + "' is part of the PerformanceTiming interface, and cannot be used as a mark name.", 'SyntaxError');
  const m = new PerformanceMark(name, o); perfPush(m); return m;
}
function perfMeasure(name, a, b) {
  if (arguments.length < 1) throw new TypeError("Failed to execute 'measure' on 'Performance': 1 argument required, but only 0 present.");
  let s, e, detail = null; const now = performance.now();
  if (a !== null && typeof a === 'object') {
    if (b !== undefined) throw new TypeError("Failed to execute 'measure' on 'Performance': The measure options cannot be used together with an end mark.");
    if (a.duration !== undefined && a.start !== undefined && a.end !== undefined) throw new TypeError("Failed to execute 'measure' on 'Performance': The measure options cannot have all of start, end and duration.");
    if (a.detail !== undefined) detail = structuredClone(a.detail);
    if (a.start !== undefined) s = perfMarkTime(a.start, 'measure');
    if (a.end !== undefined) e = perfMarkTime(a.end, 'measure');
    if (a.duration !== undefined) { const d = Number(a.duration); if (s !== undefined && e === undefined) e = s + d; else if (e !== undefined && s === undefined) s = e - d; else if (s === undefined) { s = 0; e = d; } }
    if (s === undefined) s = 0; if (e === undefined) e = now;
  } else { s = a !== undefined ? perfMarkTime(a, 'measure') : 0; e = b !== undefined ? perfMarkTime(b, 'measure') : now; }
  const m = perfMake(PerformanceMeasure.prototype, String(name), 'measure', s, e - s, detail); perfPush(m); return m;
}
function perfClear(type, n) { for (let i = perfBuf.length - 1; i >= 0; i--) if (perfBuf[i]._d.entryType === type && (n === undefined || perfBuf[i]._d.name === String(n))) perfBuf.splice(i, 1); }
const PerformanceObserverEntryList = iface('PerformanceObserverEntryList', null);
def(PerformanceObserverEntryList.prototype, {
  getEntries() { return this._l.slice(); },
  getEntriesByType(t) { return this._l.filter(e => e._d.entryType === String(t)); },
  getEntriesByName(n, t) { return this._l.filter(e => e._d.name === String(n) && (t === undefined || e._d.entryType === String(t))); },
});
const PerformanceObserver = iface('PerformanceObserver', null, function PerformanceObserver(cb) {
  if (arguments.length < 1) throw new TypeError("Failed to construct 'PerformanceObserver': 1 argument required, but only 0 present.");
  if (typeof cb !== 'function') throw new TypeError("Failed to construct 'PerformanceObserver': The callback provided as parameter 1 is not a function.");
  hide(this, '_cb', cb); hide(this, '_types', new Set()); hide(this, '_q', []); hide(this, '_mode', '');
});
PerformanceObserver.supportedEntryTypes = Object.freeze(['element', 'event', 'first-input', 'largest-contentful-paint', 'layout-shift', 'long-animation-frame', 'longtask', 'mark', 'measure', 'navigation', 'paint', 'resource', 'visibility-state']);
def(PerformanceObserver.prototype, {
  observe(o) {
    if (o === null || typeof o !== 'object') throw new TypeError("Failed to execute 'observe' on 'PerformanceObserver': The options object must not be empty.");
    const hasT = o.type !== undefined, hasE = o.entryTypes !== undefined;
    if (!hasT && !hasE) throw new TypeError("Failed to execute 'observe' on 'PerformanceObserver': An observe() call must include either entryTypes or type.");
    if (hasT && hasE) throw new TypeError("Failed to execute 'observe' on 'PerformanceObserver': An observe() call must not include both entryTypes and type.");
    const sup = PerformanceObserver.supportedEntryTypes;
    if (hasE) {
      if (this._mode === 'type') throw domErr("Failed to execute 'observe' on 'PerformanceObserver': This PerformanceObserver has performed observe({type:...}, therefore it cannot perform observe({entryTypes:...})", 'InvalidModificationError');
      this._mode = 'types'; this._types = new Set(Array.from(o.entryTypes, String).filter(t => sup.indexOf(t) >= 0));
    } else {
      if (this._mode === 'types') throw domErr("Failed to execute 'observe' on 'PerformanceObserver': This PerformanceObserver has performed observe({entryTypes:...}, therefore it cannot perform observe({type:...})", 'InvalidModificationError');
      this._mode = 'type'; const t = String(o.type); if (sup.indexOf(t) < 0) return; this._types.add(t);
      if (o.buffered) for (const e of perfList(t, null)) { this._q.push(e); if (!perfTaskT) { perfTaskT = true; postTask(perfDeliver); } }
    }
    perfObs.add(this);
  },
  disconnect() { perfObs.delete(this); this._types = new Set(); this._q = []; this._mode = ''; },
  takeRecords() { const q = this._q; this._q = []; return q; },
});
// performance: добавляем то, чего нет в движке
{
  const t0 = Date.now() - performance.now();
  perfNavEntry = perfMake(PerformanceNavigationTiming.prototype, 'document', 'navigation', 0, 0); Object.assign(perfNavEntry._d, { type: 'navigate', redirectCount: 0, transferSize: 0, encodedBodySize: 0, decodedBodySize: 0, initiatorType: 'navigation', nextHopProtocol: 'h2', responseStatus: 200 });
  def(performance, {
    timeOrigin: t0,
    timing: { navigationStart: t0, fetchStart: t0, domainLookupStart: t0, domainLookupEnd: t0, connectStart: t0, connectEnd: t0, secureConnectionStart: t0, requestStart: t0, responseStart: t0, responseEnd: t0, domLoading: t0, domInteractive: 0, domContentLoadedEventStart: 0, domContentLoadedEventEnd: 0, domComplete: 0, loadEventStart: 0, loadEventEnd: 0, unloadEventStart: 0, unloadEventEnd: 0, redirectStart: 0, redirectEnd: 0, toJSON() { return this; } },
    navigation: { type: 0, redirectCount: 0, TYPE_NAVIGATE: 0, TYPE_RELOAD: 1, TYPE_BACK_FORWARD: 2 },
    memory: { jsHeapSizeLimit: 4294705152, totalJSHeapSize: 30000000, usedJSHeapSize: 20000000 },
    mark(name, o) { return perfMark(name, o); },
    measure(name, a, b) { return perfMeasure(name, a, b); },
    clearMarks(n) { perfClear('mark', n); }, clearMeasures(n) { perfClear('measure', n); },
    clearResourceTimings() {}, setResourceTimingBufferSize() {},
    getEntries() { return perfList(null, null); }, getEntriesByType(t) { if (arguments.length < 1) throw new TypeError("Failed to execute 'getEntriesByType' on 'Performance': 1 argument required, but only 0 present."); return perfList(String(t), null); }, getEntriesByName(n, t) { if (arguments.length < 1) throw new TypeError("Failed to execute 'getEntriesByName' on 'Performance': 1 argument required, but only 0 present."); return perfList(t === undefined ? null : String(t), String(n)); },
    toJSON() { return { timeOrigin: t0, timing: this.timing, navigation: this.navigation }; },
    addEventListener() {}, removeEventListener() {}, eventCounts: new Map(), measureUserAgentSpecificMemory() { return Promise.reject(domErr('', 'SecurityError')); },
  });
}
Object.setPrototypeOf(G, Window.prototype);

// ---------- скрипты страницы ----------
function scriptType(el) {
  const t = (attrGet(el, 'type') || '').trim().toLowerCase(); const lang = attrGet(el, 'language');
  if (!t && (lang === null || lang === '' || /^javascript/i.test(lang))) return 'classic';
  if (/^(text|application)\/(x-)?(javascript|ecmascript|jscript|livescript)\d?(\.\d)?$/.test(t) || t === 'text/javascript1.5') return 'classic';
  if (t === 'module') return 'module';
  if (t === 'importmap') return 'importmap';
  return null;
}
const scriptStats = { run: 0, failed: 0, missing: [], module: 0 };
function execScript(el, src, name) {
  const prev = document._cur; document._cur = el;
  const ok = host.exec(src, name);
  document._cur = prev;
  scriptStats.run++; if (!ok) { scriptStats.failed++; fire(G, 'error', { message: 'Uncaught error in ' + name }, G.ErrorEvent); }
  return ok;
}
// скрипт type=module: внешний по адресу или встроенный («адрес страницы#inline-N»); document.currentScript у модулей null
function execModule(el, url) {
  const key = url === null ? PAGE.url.split('#')[0] + '#inline-' + (++inlineN) : url;
  const ok = host.execModule(key, url === null ? textOf(el) : null);
  scriptStats.run++;
  if (!ok) { scriptStats.failed++; fire(G, 'error', { message: 'Uncaught error in ' + key }, G.ErrorEvent); if (url !== null) fire(el, 'error'); }
  else if (url !== null) fire(el, 'load');
  return ok;
}
function scriptURL(el) { const v = attrGet(el, 'src'); if (v === null) return null; try { return new URLp(v, PAGE.url).href; } catch (e) { return ''; } }
// внешний скрипт: из сохранённых файлов; нет файла — событие error, как при сетевой ошибке
function runExternal(el, url) {
  const t = url ? offline(url) : null;
  if (t === null) { scriptStats.missing.push(url); netLog.push('SCRIPT ' + url + ' (нет файла)'); setTimeout(() => fire(el, 'error'), 0); return false; }
  execScript(el, t, url);
  fire(el, 'load');
  return true;
}
let pendingAsync = 0; const deferred = [];
function prepareScript(el, parserInserted) {
  if (el[S.started]) return; const type = scriptType(el); if (type === null) return;
  el[S.started] = true;
  if (type === 'importmap') { if (!host.importMap(textOf(el), PAGE.url)) netLog.push('IMPORTMAP (неверный JSON)'); return; }
  if (type === 'module') {
    scriptStats.module++; const murl = scriptURL(el); netLog.push('MODULE ' + (murl || '(inline)'));
    if (murl === '') { setTimeout(() => fire(el, 'error'), 0); return; }
    // модульные скрипты от разбора откладываются, как defer; остальные и async — по приходу
    if (parserInserted && attrIdx(el, 'async') < 0) { deferred.push(el); return; }
    pendingAsync++; setTimeout(() => { execModule(el, murl); pendingAsync--; maybeLoad(); }, 0); return;
  }
  if (attrIdx(el, 'nomodule') >= 0) return;
  const url = scriptURL(el);
  if (url === null) { const t = textOf(el); if (t.trim()) execScript(el, t, parserInserted ? 'inline#' + (++inlineN) : 'dynamic-inline#' + (++inlineN)); return; }
  if (parserInserted && attrIdx(el, 'async') < 0) { if (attrIdx(el, 'defer') >= 0) { deferred.push(el); return; } runExternal(el, url); return; }
  // async и вставленные скриптом: качаются фоном, выполняются по приходу (как в Chrome)
  pendingAsync++;
  const done = t => { if (t === null) { scriptStats.missing.push(url); fire(el, 'error'); } else { execScript(el, t, url); fire(el, 'load'); } pendingAsync--; maybeLoad(); };
  if (!url) { setTimeout(() => done(null), 0); return; }
  netAsync(url, 'GET', [], null, r => done(r && r[0] >= 200 && r[0] < 300 ? r[1] : null));
}
let inlineN = 0;
// <link rel=stylesheet|preload> из скрипта: файл стилей «загружен» на следующем шаге (страницы ждут это событие)
function linkInserted(el) {
  const rel = (attrGet(el, 'rel') || '').toLowerCase(); const href = attrGet(el, 'href');
  if (!href || !/(^|\s)(stylesheet|preload|modulepreload|prefetch)(\s|$)/.test(rel)) return;
  el[S.started] = true; netLog.push('LINK ' + rel + ' ' + href);
  setTimeout(() => fire(el, 'load'), 0);
}
function scriptInserted(el) { if (!el[S.parser]) prepareScript(el, false); }
function scriptSrcSet(el) { if (!el[S.started] && !el[S.parser] && connected(el)) prepareScript(el, false); }
let loadFired = false, domDone = false;
function maybeLoad() {
  if (loadFired || !domDone || pendingAsync > 0) return;
  loadFired = true;
  setTimeout(() => {
    document._ready = 'complete'; fire(document, 'readystatechange');
    const t = performance.now(); performance.timing.domComplete = performance.timeOrigin + t; performance.timing.loadEventStart = performance.timeOrigin + t;
    { const pt = performance.now(); for (const n of ['first-paint', 'first-contentful-paint']) perfPush(perfMake(PerformancePaintTiming.prototype, n, 'paint', pt, 0)); }
    fire(G, 'load'); fire(G, 'pageshow', { persisted: false }, G.PageTransitionEvent);
    performance.timing.loadEventEnd = performance.timeOrigin + performance.now();
  }, 0);
}

// ---------- загрузка страницы ----------
const document = newDocument(true);
G.document = document;
host.load = function (html, url) {
  delete G.setImmediate; delete G.clearImmediate;
  PAGE.url = url; PAGE.origin = new URLp(url).origin; G.origin = PAGE.origin; hist.stack[0].url = url;
  document._ready = 'loading';
  const b = new TreeBuilder(document, null);
  parsing.active = true;
  const toks = host.parse(html);
  for (let i = 0; i < toks.length; i++) {
    const t = toks[i];
    if (t[0] === 1) {
      const el = b.start(t[1], t[2], t[3]);
      if (el && el[S.name] === 'script' && el[S.ns] === HTML_NS && !t[3]) {
        // собрать текст скрипта до закрывающего тега, затем выполнить, пока разбор стоит
        let j = i + 1; while (j < toks.length && toks[j][0] === 3) { b.text(toks[j][1]); j++; }
        if (j < toks.length && toks[j][0] === 2 && toks[j][1] === 'script') b.end('script');
        i = j;
        prepareScript(el, true);
      }
    }
    else if (t[0] === 2) b.end(t[1]);
    else if (t[0] === 3) b.text(t[1]);
    else if (t[0] === 4) b.comment(t[1]);
    else if (t[0] === 5) { const d = mkNode(DocumentType.prototype, 10, document); d[S.name] = (t[1].split(/\s+/)[0] || 'html').toLowerCase(); insertNodes(document, [d], null, true); }
  }
  b.ensureBody();
  parsing.active = false;
  document._ready = 'interactive';
  performance.timing.domInteractive = performance.timeOrigin + performance.now();
  fire(document, 'readystatechange');
  for (const el of deferred.splice(0)) { if (scriptType(el) === 'module') execModule(el, scriptURL(el)); else runExternal(el, scriptURL(el)); }
  performance.timing.domContentLoadedEventStart = performance.timeOrigin + performance.now();
  fire(document, 'DOMContentLoaded', { bubbles: true });
  performance.timing.domContentLoadedEventEnd = performance.timeOrigin + performance.now();
  domDone = true; maybeLoad();
};
host.report = function () {
  let els = 0, custom = 0, undef = 0; const undefNames = new Map();
  walkShadow(document, n => { if (n[S.type] === 1) { els++; if (n[S.ce] === 'custom') custom++; else if (n[S.ce] === 'undefined') { undef++; undefNames.set(n[S.name], (undefNames.get(n[S.name]) || 0) + 1); } } });
  return { elements: els, custom, undefinedCustom: undef, undefinedNames: Array.from(undefNames).sort((a, b) => b[1] - a[1]).slice(0, 15), defined: ceDefs.size,
    scripts: scriptStats, ready: document.readyState, title: document.title, url: PAGE.url, net: netLog.slice(0, 60), netCount: netLog.length, nav: navLog, listenerErrors: pageErrors.length, firstErrors: pageErrors.slice(0, 10), html: serialize(document.documentElement) };
};
// окно браузера: кадр страницы с номерами элементов и щелчки, пришедшие из окна
const jidEls = [];
let hoverSet = new Set();
function serializeJ(n) {
  const t = n[S.type];
  if (t !== 1) return serialize(n);
  const k = jidEls.length; jidEls.push(n);
  let s = '<' + n[S.name] + ' data-jid="' + k + '"';
  const live = n[S.name] === 'input' || n[S.name] === 'textarea';
  // выбор в списке хранится в свойстве selected (после смены пункта скриптом или окном): отдаём его как атрибут
  const optSet = n[S.name] === 'option' && n._sel !== undefined;
  for (const a of n[S.attrs]) if (!(live && (a.n === 'value' || a.n === 'checked')) && !(optSet && a.n === 'selected')) s += ' ' + a.n + '="' + escAttr(a.v) + '"';
  if (optSet && n._sel) s += ' selected=""';
  if (live && n.value) s += ' value="' + escAttr(String(n.value)) + '"';
  if (n[S.name] === 'input' && n.checked) s += ' checked=""';
  if (n === focused()) { s += ' data-focus=""'; if (editable(n)) { const c = caretOf(n); s += ' data-caret="' + c.a + ' ' + c.f + '"'; } }
  if (hoverSet.has(n)) s += ' data-hover=""';
  s += '>';
  if (n[S.ns] === HTML_NS && voidEls.has(n[S.name])) return s;
  if (n[S.name] === 'template') s += serializeKids(n.content); else for (const c of kidsOf(n)) s += serializeJ(c);
  return s + '</' + n[S.name] + '>';
}
// мост геометрии (8A1): html документа и номер элемента в нём; serializeJ назначает номера data-jid
Object.defineProperty(G, '__rbGeo', { configurable: true, value: function (el) { jidEls.length = 0; const html = serializeJ(document.documentElement); return [jidEls.indexOf(el), html]; } });
host.frame = function () { jidEls.length = 0; return JSON.stringify({ url: PAGE.url, title: document.title, nav: navLog.splice(0), html: serializeJ(document.documentElement) }); };
// отладка: выполнить выражение на живой странице (команда eval)
host.eval = function (src) { try { return String(Function(src)()); } catch (e) { return 'ошибка: ' + e; } };
// действия по умолчанию после щелчка: ссылка, подпись, флажок, переключатель, кнопка отправки
function submitForm(form, submitter) {
  if (!form) return;
  if (!fire(form, 'submit', { bubbles: true, cancelable: true, submitter }, G.SubmitEvent || Event)) return;
  const u = new URLp(attrGet(form, 'action') || PAGE.url, PAGE.url);
  // поля формы: имя и значение (без кнопок, файлов в urlencoded, неотмеченных флажков, отключённых полей)
  const pairs = [];
  for (const f of form.querySelectorAll('input[name],textarea[name],select[name]')) {
    const type = (attrGet(f, 'type') || '').toLowerCase(), name = attrGet(f, 'name');
    if (attrGet(f, 'disabled') != null || /^(submit|button|image|reset)$/.test(type)) continue;
    if (/^(checkbox|radio)$/.test(type) && !f.checked) continue;
    if (f[S.name] === 'select') { for (const o of f.querySelectorAll('option')) if (o.selected) pairs.push([name, o.value]); continue; }
    pairs.push([name, type === 'file' ? '' : f.value]);
  }
  if (submitter && attrGet(submitter, 'name')) pairs.push([attrGet(submitter, 'name'), submitter.value]);
  const method = (attrGet(form, 'method') || 'get').toLowerCase();
  if (method !== 'post') {
    const q = new URLSearchParams();
    for (const [k, v] of pairs) q.append(k, v);
    u.search = q.toString(); navigate(u.href, false); return;
  }
  const enctype = (attrGet(form, 'enctype') || '').toLowerCase();
  if (enctype === 'multipart/form-data') {
    // multipart без файлов: каждое поле отдельной частью, файл — пустая часть с пустым именем
    const b = '----rbForm' + Math.random().toString(16).slice(2);
    let body = '';
    for (const [k, v] of pairs) body += '--' + b + '\r\nContent-Disposition: form-data; name="' + String(k).replace(/"/g, '%22') + '"\r\n\r\n' + v + '\r\n';
    navigatePost(u.href, 'multipart/form-data; boundary=' + b, body + '--' + b + '--\r\n');
    return;
  }
  const q = new URLSearchParams();
  for (const [k, v] of pairs) q.append(k, v);
  navigatePost(u.href, 'application/x-www-form-urlencoded', q.toString());
}
function activate(el, x, y) {
  for (let a = el; a; a = a[S.parent]) {
    if (a[S.type] !== 1) continue;
    const name = a[S.name], type = (attrGet(a, 'type') || '').toLowerCase();
    if (attrGet(a, 'disabled') != null) return;
    // ссылка для скачивания (download) не открывает страницу; почта и телефон — тоже пропускаются в navigate
    if (name === 'a' && attrGet(a, 'href') != null) { if (attrGet(a, 'download') == null) navigate(new URLp(attrGet(a, 'href'), PAGE.url).href, false); return; }
    if (name === 'label') {
      const id = attrGet(a, 'for');
      const c = id ? document.getElementById(id) : a.querySelector('input,select,textarea,button');
      if (c && c !== el && fire(c, 'click', { bubbles: true, cancelable: true, composed: true, view: G, clientX: x, clientY: y, button: 0, detail: 1 }, MouseEvent)) activate(c, x, y);
      return;
    }
    if (name === 'input' && type === 'checkbox') { a.checked = !a.checked; fire(a, 'input', { bubbles: true, composed: true }); fire(a, 'change', { bubbles: true }); return; }
    if (name === 'input' && type === 'radio') {
      if (!a.checked) {
        const nm = attrGet(a, 'name');
        if (nm) for (const r of (a.closest('form') || document).querySelectorAll('input')) if (r !== a && (attrGet(r, 'type') || '').toLowerCase() === 'radio' && attrGet(r, 'name') === nm) r.checked = false;
        a.checked = true; fire(a, 'input', { bubbles: true, composed: true }); fire(a, 'change', { bubbles: true });
      }
      return;
    }
    if ((name === 'input' && (type === 'submit' || type === 'image')) || (name === 'button' && type !== 'button' && type !== 'reset')) { submitForm(a.closest('form'), a); return; }
    if (name === 'input' || name === 'button' || name === 'select' || name === 'textarea') return;
  }
}
host.click = function (jid, x, y) {
  const el = jidEls[jid]; if (!el || !el[S.parent] && el !== document.documentElement) return 'нет элемента';
  const base = { bubbles: true, cancelable: true, composed: true, view: G, clientX: x, clientY: y, screenX: x, screenY: y, pageX: x, pageY: y, button: 0, detail: 1 };
  const P = G.PointerEvent || MouseEvent;
  fire(el, 'pointerdown', Object.assign({ pointerId: 1, pointerType: 'mouse', isPrimary: true, buttons: 1 }, base), P);
  fire(el, 'mousedown', Object.assign({ buttons: 1 }, base), MouseEvent);
  try { if (typeof el.focus === 'function') el.focus(); } catch (e) { report(e); }
  fire(el, 'pointerup', Object.assign({ pointerId: 1, pointerType: 'mouse', isPrimary: true }, base), P);
  fire(el, 'mouseup', base, MouseEvent);
  const ok = fire(el, 'click', base, MouseEvent);
  if (ok) activate(el, x, y);
  return ok ? 'ok' : 'отменён';
};
// ввод с клавиатуры в элемент с фокусом: как в Chrome, на каждый знак keydown → keypress → beforeinput → (значение) → input → keyup
const keyCodes = { Enter: 13, Backspace: 8, Tab: 9, Escape: 27, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, Delete: 46 };
function focused() { let a = document._active; while (a && a.shadowRoot && a.shadowRoot._active) a = a.shadowRoot._active; return a && a.isConnected ? a : document.body; }
function editable(el) { return el && (el[S.name] === 'textarea' || (el[S.name] === 'input' && !/^(button|submit|checkbox|radio|reset|file|image|hidden)$/i.test(attrGet(el, 'type') || ''))); }
function keyEv(el, type, key, extra) {
  const code = key.length === 1 ? (/[a-z]/i.test(key) ? 'Key' + key.toUpperCase() : /[0-9]/.test(key) ? 'Digit' + key : key === ' ' ? 'Space' : '') : key;
  const kc = key.length === 1 ? key.toUpperCase().charCodeAt(0) : keyCodes[key] || 0;
  return fire(el, type, Object.assign({ bubbles: true, cancelable: true, composed: true, view: G, key, code, keyCode: type === 'keypress' ? key.charCodeAt(0) : kc, which: type === 'keypress' ? key.charCodeAt(0) : kc, charCode: type === 'keypress' ? key.charCodeAt(0) : 0 }, extra || {}), G.KeyboardEvent);
}
// каретка и выделение поля: якорь (_ca) и место каретки (_cf); без них — конец значения
function caretOf(el) {
  const v = String(el.value || ''), n = v.length;
  const clamp = (x) => (typeof x === 'number' ? Math.min(Math.max(x, 0), n) : n);
  const f = clamp(el._cf), a = el._ca === undefined ? f : clamp(el._ca);
  return { v, a, f, s: Math.min(a, f), e: Math.max(a, f) };
}
function setCaret(el, a, f) { el._ca = a; el._cf = f; }
function edit(el, inputType, data) {
  if (!fire(el, 'beforeinput', { bubbles: true, cancelable: true, composed: true, inputType, data }, G.InputEvent)) return;
  if (editable(el)) {
    // правка идёт в месте каретки или вместо выделения
    const c = caretOf(el);
    let s = c.s, e = c.e;
    if (s === e && inputType === 'deleteContentBackward') s = Math.max(0, s - 1);
    if (s === e && inputType === 'deleteContentForward') e = Math.min(c.v.length, e + 1);
    const ins = inputType === 'insertText' || inputType === 'insertLineBreak' ? data : '';
    el.value = c.v.slice(0, s) + ins + c.v.slice(e);
    setCaret(el, s + ins.length, s + ins.length);
  }
  else if (el.isContentEditable) { if (inputType === 'deleteContentBackward') el.textContent = el.textContent.slice(0, -1); else el.append(data); }
  else return;
  fire(el, 'input', { bubbles: true, composed: true, inputType, data }, G.InputEvent);
}
host.type = function (text) {
  for (const ch of String(text)) {
    const el = focused();
    // перенос строки (вставка из буфера): в textarea — перенос, в однострочном поле — ничего
    if (ch === '\n') { if (el[S.name] === 'textarea') edit(el, 'insertLineBreak', '\n'); continue; }
    if (keyEv(el, 'keydown', ch) && keyEv(el, 'keypress', ch)) edit(el, 'insertText', ch);
    keyEv(el, 'keyup', ch);
  }
  return 'ok';
};
// Tab: фокус на следующий элемент в порядке документа (поля, кнопки, ссылки)
function moveFocus(back) {
  const list = Array.from(document.querySelectorAll('input,select,textarea,button,a')).filter(x => attrGet(x, 'disabled') == null && (attrGet(x, 'type') || '').toLowerCase() !== 'hidden' && (x[S.name] !== 'a' || attrGet(x, 'href') != null));
  if (!list.length) return;
  const i = list.indexOf(focused());
  const next = list[back ? (i <= 0 ? list.length - 1 : i - 1) : (i + 1) % list.length];
  if (typeof next.focus === 'function') next.focus();
}
// стрелки, Home/End (с Shift — выделение): каретка в поле ввода
function moveCaret(el, name, shift) {
  const c = caretOf(el);
  let f = c.f;
  if (name === 'ArrowLeft') f = !shift && c.s !== c.e ? c.s : Math.max(0, f - 1);
  else if (name === 'ArrowRight') f = !shift && c.s !== c.e ? c.e : Math.min(c.v.length, f + 1);
  else if (name === 'Home') f = 0;
  else f = c.v.length;
  setCaret(el, shift ? c.a : f, f);
}
// щелчок по полю ставит каретку туда, куда указал щелчок (позицию измеряет окно, единицы UTF-16)
Object.defineProperty(G, '__rbCaret', { configurable: true, value: function (jid, pos) { const el = jidEls[jid]; if (el && editable(el)) setCaret(el, pos, pos); } });
// выбор пункта списка из окна (щелчком по меню): idx — номер пункта среди option; toggle — множественный выбор (пункт переключается)
Object.defineProperty(G, '__rbSelect', { configurable: true, value: function (jid, idx, toggle) {
  const el = jidEls[jid]; if (!el || el[S.name] !== 'select' || attrGet(el, 'disabled') != null) return 'нет списка';
  const opts = Array.from(el.querySelectorAll('option'));
  const o = opts[idx]; if (!o || attrGet(o, 'disabled') != null) return 'нет пункта';
  if (toggle) o.selected = !o.selected; else opts.forEach((x, j) => { x.selected = j === idx; });
  fire(el, 'input', { bubbles: true, composed: true }); fire(el, 'change', { bubbles: true });
  return 'ok';
} });
host.key = function (key) {
  const el = focused();
  // Shift+ перед именем клавиши — выделение; SelectAll — Cmd+A по полю
  const shift = key.startsWith('Shift+'), name = shift ? key.slice(6) : key;
  if (name === 'SelectAll') { if (editable(el)) setCaret(el, 0, caretOf(el).v.length); return 'ok'; }
  if (name === 'Space') {
    // пробел: щелчок по флажку, переключателю или кнопке, которая в фокусе
    keyEv(el, 'keydown', ' ');
    const tag = el[S.name], type = (attrGet(el, 'type') || '').toLowerCase();
    const btn = tag === 'button' || (tag === 'input' && /^(checkbox|radio|submit|button|reset|image)$/.test(type));
    if (btn && attrGet(el, 'disabled') == null && fire(el, 'click', { bubbles: true, cancelable: true, composed: true, view: G, detail: 1 }, MouseEvent)) activate(el, 0, 0);
    keyEv(el, 'keyup', ' ');
    return 'ok';
  }
  const ok = keyEv(el, 'keydown', name);
  if (ok && name === 'Backspace') edit(el, 'deleteContentBackward', null);
  if (ok && name === 'Delete') edit(el, 'deleteContentForward', null);
  if (ok && editable(el) && ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(name)) moveCaret(el, name, shift);
  if (ok && name === 'Tab') moveFocus(shift);
  if (ok && (name === 'ArrowDown' || name === 'ArrowUp') && el[S.name] === 'select') {
    const i = el.selectedIndex + (name === 'ArrowDown' ? 1 : -1);
    if (i >= 0 && i < el.querySelectorAll('option').length) { el.selectedIndex = i; fire(el, 'input', { bubbles: true, composed: true }); fire(el, 'change', { bubbles: true }); }
  }
  if (ok && name === 'Enter') {
    keyEv(el, 'keypress', '\r');
    const tag = el[S.name], type = (attrGet(el, 'type') || '').toLowerCase();
    if (tag === 'textarea') edit(el, 'insertLineBreak', '\n');
    else if (tag === 'button' || (tag === 'input' && /^(submit|button|reset|image)$/.test(type))) {
      // Enter на кнопке — то же, что щелчок по ней
      if (fire(el, 'click', { bubbles: true, cancelable: true, composed: true, view: G, detail: 1 }, MouseEvent)) activate(el, 0, 0);
    } else if (editable(el) && tag === 'input') {
      // неявная отправка: Enter в поле формы отправляет форму
      const form = el.closest && el.closest('form');
      if (form) { fire(el, 'change', { bubbles: true }); submitForm(form, null); }
    }
  }
  keyEv(el, 'keyup', name);
  return ok ? 'ok' : 'отменён';
};
// наведение мыши: окно сообщает элемент под курсором; элемент и его предки получают data-hover (для :hover в css)
host.hover = function (jid, x, y) {
  const el = jidEls[jid]; if (!el) return 'нет элемента';
  const chain = []; for (let a = el; a; a = a[S.parent]) if (a[S.type] === 1) chain.push(a);
  const prev = hoverSet, now = new Set(chain); hoverSet = now;
  const base = { bubbles: true, cancelable: true, composed: true, view: G, clientX: x, clientY: y, screenX: x, screenY: y, pageX: x, pageY: y, buttons: 0 };
  const P = G.PointerEvent || MouseEvent;
  const oldTop = [...prev][0], newTop = chain[0];
  if (oldTop && oldTop !== newTop) { fire(oldTop, 'pointerout', base, P); fire(oldTop, 'mouseout', base, MouseEvent); }
  for (const a of prev) if (!now.has(a)) fire(a, 'mouseleave', Object.assign({}, base, { bubbles: false }), MouseEvent);
  if (newTop !== oldTop) { fire(newTop, 'pointerover', base, P); fire(newTop, 'mouseover', base, MouseEvent); }
  for (const a of chain.slice().reverse()) if (!prev.has(a)) fire(a, 'mouseenter', Object.assign({}, base, { bubbles: false }), MouseEvent);
  fire(newTop, 'mousemove', base, MouseEvent);
  return 'ok';
};
host.scrollTo = function (y) { G.scrollY = G.pageYOffset = y; fire(G, 'scroll'); fire(document, 'scroll', { bubbles: true }); };
})(__host);
delete globalThis.__host;
