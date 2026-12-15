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

