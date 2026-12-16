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
// события форм, буфера обмена и перетаскивания: без них скрипты падают на `instanceof` и `new SubmitEvent(...)`
evClass('SubmitEvent', Event, { submitter: null });
evClass('ClipboardEvent', Event, { clipboardData: null });
evClass('DragEvent', MouseEvent, { dataTransfer: null });
// консоль: методы, которых нет в движке (вызов такого метода бросает TypeError и обрывает скрипт сайта)
{
  const counts = new Map(), timers = new Map(), out = (fn, a) => console[fn](...a);
  const consoleExtra = {
    group(...a) { if (a.length) out('log', a); }, groupCollapsed(...a) { if (a.length) out('log', a); }, groupEnd() {},
    table(d) { out('log', [d]); }, dir(d) { out('log', [d]); }, dirxml(...a) { out('log', a); }, clear() {},
    assert(c, ...a) { if (!c) out('error', ['Assertion failed' + (a.length ? ':' : ''), ...a]); },
    count(l = 'default') { l = String(l); const n = (counts.get(l) || 0) + 1; counts.set(l, n); out('log', [l + ': ' + n]); },
    countReset(l = 'default') { counts.delete(String(l)); },
    time(l = 'default') { timers.set(String(l), performance.now()); },
    timeLog(l = 'default', ...a) { const t = timers.get(String(l)); if (t !== undefined) out('log', [l + ': ' + (performance.now() - t).toFixed(3) + 'ms', ...a]); },
    timeEnd(l = 'default') { const t = timers.get(String(l)); if (t !== undefined) { timers.delete(String(l)); out('log', [l + ': ' + (performance.now() - t).toFixed(3) + 'ms']); } },
    trace(...a) { out('log', ['Trace' + (a.length ? ': ' : ''), ...a]); },
  };
  for (const k of Object.keys(consoleExtra)) if (typeof console[k] !== 'function') console[k] = consoleExtra[k];
}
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

