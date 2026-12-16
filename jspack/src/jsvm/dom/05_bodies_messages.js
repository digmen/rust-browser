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
// new FormData(form): поля формы как их отправил бы браузер (без отключённых, без кнопок, без невыбранных галочек/переключателей)
function fdFromForm(fd, form) {
  if (!form || form.localName !== 'form') throw new TypeError("Failed to construct 'FormData': parameter 1 is not of type 'HTMLFormElement'.");
  for (const el of form.querySelectorAll('input,select,textarea')) {
    const name = el.getAttribute('name'); if (!name || el.disabled) continue;
    if (el.localName === 'select') { for (const o of el.querySelectorAll('option')) if (o.selected) fd._l.push([name, String(o.value)]); continue; }
    if (el.localName === 'textarea') { fd._l.push([name, String(el.value)]); continue; }
    const t = el.type;
    if (t === 'submit' || t === 'button' || t === 'reset' || t === 'image' || t === 'file') continue;
    if ((t === 'checkbox' || t === 'radio') && !el.checked) continue;
    fd._l.push([name, t === 'checkbox' || t === 'radio' ? (el.getAttribute('value') === null ? 'on' : String(el.value)) : String(el.value)]);
  }
}
const FormData = iface('FormData', null, function FormData(form) { hide(this, '_l', []); if (form !== undefined) fdFromForm(this, form); });
def(FormData.prototype, { append(k, v, fn) { this._l.push([String(k), fdVal(v, fn)]); }, set(k, v, fn) { k = String(k); const i = this._l.findIndex(y => y[0] === k); if (i < 0) { this.append(k, v, fn); return; } this._l[i] = [k, fdVal(v, fn)]; this._l = this._l.filter((y, j) => y[0] !== k || j === i); }, get(k) { const x = this._l.find(y => y[0] === String(k)); return x ? x[1] : null; }, getAll(k) { return this._l.filter(y => y[0] === String(k)).map(y => y[1]); }, has(k) { return this._l.some(y => y[0] === String(k)); }, delete(k) { this._l = this._l.filter(y => y[0] !== String(k)); }, forEach(f, th) { for (const [k, v] of this._l) f.call(th, v, k, this); }, entries() { return this._l.map(x => x.slice())[Symbol.iterator](); }, keys() { return this._l.map(x => x[0])[Symbol.iterator](); }, values() { return this._l.map(x => x[1])[Symbol.iterator](); } });
FormData.prototype[Symbol.iterator] = FormData.prototype.entries;
iface('FileList', null); // тип для проверок instanceof; список файлов пока всегда пуст (input.files)
iface('Permissions', null); iface('Clipboard', null); // типы для instanceof; сами объекты navigator.permissions и navigator.clipboard уже есть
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
