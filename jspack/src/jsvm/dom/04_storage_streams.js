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
