// Двоичные данные: ArrayBuffer, типизированные массивы, DataView, TextEncoder/TextDecoder, atob/btoa.
use super::*;

// вид элемента: 0 Int8, 1 Uint8, 2 Uint8Clamped, 3 Int16, 4 Uint16, 5 Int32, 6 Uint32, 7 Float32, 8 Float64, 9 BigInt64, 10 BigUint64
pub(super) const TA_NAMES: [&str; 11] = ["Int8Array", "Uint8Array", "Uint8ClampedArray", "Int16Array", "Uint16Array", "Int32Array", "Uint32Array", "Float32Array", "Float64Array", "BigInt64Array", "BigUint64Array"];
pub(super) const TA_SIZE: [usize; 11] = [1, 1, 1, 2, 2, 4, 4, 4, 8, 8, 8];
// индексы в pr.typed после одиннадцати массивов
pub(super) const P_ABUF: usize = 11; pub(super) const P_DVIEW: usize = 12; pub(super) const P_TENC: usize = 13; pub(super) const P_TDEC: usize = 14;

// буфер байтов: данные, максимальная длина (для изменяемого буфера) и признак отсоединения
#[derive(Debug)]
pub(super) struct BufD { v: RefCell<Vec<u8>>, pub(super) max: Option<usize>, pub(super) det: std::cell::Cell<bool> }
pub(super) type Bytes = Rc<BufD>;
impl BufD {
    pub(super) fn new(v: Vec<u8>) -> Bytes { Rc::new(BufD { v: RefCell::new(v), max: None, det: std::cell::Cell::new(false) }) }
    pub(super) fn with_max(v: Vec<u8>, max: Option<usize>) -> Bytes { Rc::new(BufD { v: RefCell::new(v), max, det: std::cell::Cell::new(false) }) }
    pub(super) fn borrow(&self) -> std::cell::Ref<'_, Vec<u8>> { self.v.borrow() }
    pub(super) fn borrow_mut(&self) -> std::cell::RefMut<'_, Vec<u8>> { self.v.borrow_mut() }
}
// окно в буфер: off в байтах, len в элементах (у DataView — в байтах); track — длина следует за буфером
#[derive(Clone)]
pub(super) struct TA { pub(super) buf: Bytes, pub(super) off: usize, pub(super) len: usize, pub(super) t: u8, pub(super) track: bool }

pub(super) fn to_i32w(f: f64) -> i32 { if !f.is_finite() { 0 } else { (f.trunc().rem_euclid(4294967296.0)) as u64 as u32 as i32 } }
pub(super) fn ta_read(b: &[u8], t: u8, p: usize) -> f64 {
    match t {
        0 => b[p] as i8 as f64, 1 | 2 => b[p] as f64,
        3 => i16::from_le_bytes([b[p], b[p + 1]]) as f64, 4 => u16::from_le_bytes([b[p], b[p + 1]]) as f64,
        5 => i32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as f64, 6 => u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as f64,
        7 => f32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as f64, _ => f64::from_le_bytes(b[p..p + 8].try_into().unwrap()),
    }
}
pub(super) fn ta_write(b: &mut [u8], t: u8, p: usize, x: f64) {
    match t {
        0 | 1 => b[p] = to_i32w(x) as u8,
        2 => b[p] = if x.is_nan() { 0 } else if x <= 0.0 { 0 } else if x >= 255.0 { 255 } else { let r = x.round(); (if (x - x.trunc()) == 0.5 && r as u32 % 2 == 1 { r - 1.0 } else { r }) as u8 },
        3 | 4 => b[p..p + 2].copy_from_slice(&(to_i32w(x) as u16).to_le_bytes()),
        5 | 6 => b[p..p + 4].copy_from_slice(&(to_i32w(x) as u32).to_le_bytes()),
        7 => b[p..p + 4].copy_from_slice(&(x as f32).to_le_bytes()),
        _ => b[p..p + 8].copy_from_slice(&x.to_le_bytes()),
    }
}
impl TA {
    // размер элемента (у DataView — один байт)
    pub(super) fn esz(&self) -> usize { if self.t == 255 { 1 } else { TA_SIZE[self.t as usize] } }
    // текущее число элементов; None — буфер отсоединён или окно вышло за его границы
    pub(super) fn span(&self) -> Option<usize> {
        if self.buf.det.get() { return None; }
        let bl = self.buf.borrow().len(); let sz = self.esz();
        if self.off > bl { return None; }
        if self.track { return Some((bl - self.off) / sz); }
        if self.off + self.len * sz > bl { None } else { Some(self.len) }
    }
    pub(super) fn cur(&self) -> usize { self.span().unwrap_or(0) }
    pub(super) fn is_oob(&self) -> bool { self.span().is_none() }
    pub(super) fn get(&self, i: usize) -> V { if i >= self.cur() { return V::U; } let b = self.buf.borrow(); let s = self.esz(); let x = ta_read(&b, self.t, self.off + i * s); if self.t >= 9 { big_from_bits(x.to_bits(), self.t) } else { V::F(x) } }
    pub(super) fn set(&self, i: usize, x: f64) { if i >= self.cur() { return; } let s = self.esz(); let mut b = self.buf.borrow_mut(); ta_write(&mut b, self.t, self.off + i * s, x) }
    pub(super) fn vals_v(&self) -> Vec<V> { let n = self.cur(); let b = self.buf.borrow(); let s = self.esz(); (0..n).map(|i| { let x = ta_read(&b, self.t, self.off + i * s); if self.t >= 9 { big_from_bits(x.to_bits(), self.t) } else { V::F(x) } }).collect() }
    pub(super) fn values(&self) -> Vec<f64> { let n = self.cur(); let b = self.buf.borrow(); let s = self.esz(); (0..n).map(|i| ta_read(&b, self.t, self.off + i * s)).collect() }
}
pub(super) fn ta_of(v: &V) -> Option<TA> { if let V::O(o) = v { if let Kind::Typed(t) = &o.borrow().kind { return Some((**t).clone()); } } None }
pub(super) fn buf_of(v: &V) -> Option<Bytes> { if let V::O(o) = v { if let Kind::Buf(b) = &o.borrow().kind { return Some(b.clone()); } } None }
pub(super) fn dv_of(v: &V) -> Option<TA> { if let V::O(o) = v { if let Kind::DView(t) = &o.borrow().kind { return Some((**t).clone()); } } None }

pub(super) const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

impl VM {
    // ошибка браузерного вида (DOMException): обычная Error с другим именем
    pub(super) fn throw_named(&mut self, name: &str, msg: &str) -> V {
        self.throw_err(0, msg);
        if let Some(e) = self.exc.clone() { let kn = self.kk.name; self.define_own(&e, kn, V::S(name.into()), true); }
        V::U
    }
    pub(super) fn new_buf(&self, bytes: Vec<u8>) -> V { self.new_buf_max(bytes, None) }
    pub(super) fn new_buf_max(&self, bytes: Vec<u8>, max: Option<usize>) -> V { new_o(&self.pr.typed[P_ABUF], Kind::Buf(BufD::with_max(bytes, max))) }
    pub(super) fn new_ta(&self, t: u8, buf: Bytes, off: usize, len: usize) -> V { new_o(&self.pr.typed[t as usize], Kind::Typed(Box::new(TA { buf, off, len, t, track: false }))) }
    pub(super) fn ta_from_vals(&self, t: u8, xs: &[f64]) -> V {
        let s = TA_SIZE[t as usize]; let mut b = vec![0u8; xs.len() * s];
        for (i, x) in xs.iter().enumerate() { ta_write(&mut b, t, i * s, *x); }
        self.new_ta(t, BufD::new(b), 0, xs.len())
    }
    pub(super) fn typed_native(&mut self, n: Nat, this: V, args: &[V], nt: bool) -> V {
        use Nat::*;
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        let idx = |vm: &mut VM, v: &V| -> f64 { let f = vm.num(v); if f.is_nan() { 0.0 } else { f.trunc() } };
        match n {
            ABufCtor => {
                if !nt { return self.throw_err(1, "Constructor ArrayBuffer requires 'new'"); }
                let l = idx(self, &a(0)); if l < 0.0 || l > 2.0e9 { return self.throw_err(2, "Invalid array buffer length"); }
                let mut max: Option<usize> = None;
                let opts = a(1);
                if let V::O(_) = opts {
                    let k = self.ks("maxByteLength"); let mv = self.get_prop(&opts, k);
                    if self.exc.is_some() { return V::U; }
                    if !matches!(mv, V::U) {
                        let mx = idx(self, &mv); if self.exc.is_some() { return V::U; }
                        if mx < 0.0 || mx > 2.0e9 || l > mx { return self.throw_err(2, "Invalid array buffer max length"); }
                        max = Some(mx as usize);
                    }
                }
                self.new_buf_max(vec![0u8; l as usize], max)
            }
            ABufLen => match buf_of(&this) { Some(b) => V::F(b.borrow().len() as f64), None => self.throw_err(1, "ArrayBuffer.prototype.byteLength called on incompatible receiver") },
            ABufResizable => match buf_of(&this) { Some(b) => V::B(b.max.is_some()), None => self.throw_err(1, "ArrayBuffer.prototype.resizable called on incompatible receiver") },
            ABufDetached => match buf_of(&this) { Some(b) => V::B(b.det.get()), None => self.throw_err(1, "ArrayBuffer.prototype.detached called on incompatible receiver") },
            ABufMaxLen => match buf_of(&this) {
                Some(b) => V::F(if b.det.get() { 0.0 } else { b.max.unwrap_or_else(|| b.borrow().len()) as f64 }),
                None => self.throw_err(1, "ArrayBuffer.prototype.maxByteLength called on incompatible receiver"),
            },
            ABufResize => {
                let Some(b) = buf_of(&this) else { return self.throw_err(1, "ArrayBuffer.prototype.resize called on incompatible receiver") };
                let nl = idx(self, &a(0)); if self.exc.is_some() { return V::U; }
                let Some(mx) = b.max else { return self.throw_err(1, "ArrayBuffer.prototype.resize called on a non-resizable ArrayBuffer") };
                if b.det.get() { return self.throw_err(1, "ArrayBuffer.prototype.resize called on a detached ArrayBuffer"); }
                if nl < 0.0 || nl > mx as f64 { return self.throw_err(2, "ArrayBuffer.prototype.resize: invalid length"); }
                b.borrow_mut().resize(nl as usize, 0); V::U
            }
            ABufTransfer(fixed) => {
                let Some(b) = buf_of(&this) else { return self.throw_err(1, "ArrayBuffer.prototype.transfer called on incompatible receiver") };
                let nl = if matches!(a(0), V::U) { b.borrow().len() as f64 } else { idx(self, &a(0)) };
                if self.exc.is_some() { return V::U; }
                if b.det.get() { return self.throw_err(1, "ArrayBuffer.prototype.transfer called on a detached ArrayBuffer"); }
                let max = if fixed { None } else { b.max };
                if nl < 0.0 || nl > 2.0e9 || max.map_or(false, |m| nl > m as f64) { return self.throw_err(2, "ArrayBuffer.prototype.transfer: invalid length"); }
                let mut data = std::mem::take(&mut *b.borrow_mut());
                data.resize(nl as usize, 0);
                b.det.set(true);
                self.new_buf_max(data, max)
            }
            ABufSlice => {
                let Some(b) = buf_of(&this) else { return self.throw_err(1, "ArrayBuffer.prototype.slice called on incompatible receiver") };
                if b.det.get() { return self.throw_err(1, "ArrayBuffer.prototype.slice called on a detached ArrayBuffer"); }
                let len = b.borrow().len(); let (s, e) = (rel(args.first(), len, 0), rel(args.get(1), len, len));
                let v = if s < e { b.borrow()[s..e].to_vec() } else { vec![] }; self.new_buf(v)
            }
            ABufIsView => V::B(ta_of(&a(0)).is_some() || dv_of(&a(0)).is_some()),
            TACtor(t) => {
                if !nt { return self.throw_err(1, &format!("Constructor {} requires 'new'", TA_NAMES[t as usize])); }
                let sz = TA_SIZE[t as usize];
                let x = a(0);
                if let Some(b) = buf_of(&x) {
                    if b.det.get() { return self.throw_err(1, "Cannot perform Construct on a detached ArrayBuffer"); }
                    let bl = b.borrow().len(); let off = idx(self, &a(1)) as usize;
                    if off % sz != 0 { return self.throw_err(2, &format!("start offset of {} should be a multiple of {}", TA_NAMES[t as usize], sz)); }
                    if matches!(a(2), V::U) && b.max.is_some() {
                        // изменяемый буфер без длины: массив следует за размером буфера
                        if off > bl { return self.throw_err(2, &format!("Start offset {} is outside the bounds of the buffer", off)); }
                        return new_o(&self.pr.typed[t as usize], Kind::Typed(Box::new(TA { buf: b, off, len: 0, t, track: true })));
                    }
                    let len = if matches!(a(2), V::U) { if (bl - off.min(bl)) % sz != 0 { return self.throw_err(2, &format!("byte length of {} should be a multiple of {}", TA_NAMES[t as usize], sz)); } (bl - off.min(bl)) / sz } else { idx(self, &a(2)) as usize };
                    if off + len * sz > bl { return self.throw_err(2, &format!("Invalid typed array length: {}", len)); }
                    return self.new_ta(t, b, off, len);
                }
                if let Some(src) = ta_of(&x) { if (src.t >= 9) != (t >= 9) { return self.throw_err(1, "Cannot mix BigInt and other types, use explicit conversions"); } return self.ta_from_vals(t, &src.values()); }
                match x {
                    V::U | V::N | V::F(_) | V::B(_) | V::S(_) => {
                        let l = idx(self, &x); if l < 0.0 || l > 2.0e9 { return self.throw_err(2, &format!("Invalid typed array length: {}", l)); }
                        self.new_ta(t, BufD::new(vec![0u8; l as usize * sz]), 0, l as usize)
                    }
                    _ => {
                        let has_it = { let f = self.get_prop(&x, self.kk.iter); callable(&f) };
                        let Some(xs) = (if has_it { self.iterate(&x) } else { self.arr_like(&x) }) else { return V::U };
                        let mut fs = Vec::with_capacity(xs.len()); for v in &xs { let f = self.ta_conv(t, v); if self.exc.is_some() { return V::U; } fs.push(f); }
                        self.ta_from_vals(t, &fs)
                    }
                }
            }
            TAFrom(t) | TAOf(t) => {
                let xs = if let TAOf(_) = n { args.to_vec() } else {
                    let x = a(0); let has_it = { let f = if matches!(x, V::U | V::N) { V::U } else { self.get_prop(&x, self.kk.iter) }; callable(&f) };
                    let Some(xs) = (if has_it { self.iterate(&x) } else { self.arr_like(&x) }) else { return V::U }; xs
                };
                let f = a(1); let mut fs = Vec::with_capacity(xs.len());
                for (i, v) in xs.into_iter().enumerate() {
                    let v = if callable(&f) && matches!(n, TAFrom(_)) { match self.call_fn(&f, a(2), vec![v, V::F(i as f64)]) { Some(r) => r, None => return V::U } } else { v };
                    let x = self.ta_conv(t, &v); if self.exc.is_some() { return V::U; } fs.push(x);
                }
                self.ta_from_vals(t, &fs)
            }
            TALen | TAByteLen | TAByteOff | TABuf => {
                let (ta, dv) = match (ta_of(&this), dv_of(&this)) { (Some(t), _) => (t, false), (None, Some(d)) => (d, true), _ => return self.throw_err(1, "Receiver is not a typed array or DataView") };
                match n {
                    TALen => V::F(ta.cur() as f64),
                    TAByteLen => { if dv && ta.is_oob() { return self.throw_err(1, "DataView is out of bounds"); } V::F((ta.cur() * ta.esz()) as f64) }
                    TAByteOff => { if ta.is_oob() { if dv { return self.throw_err(1, "DataView is out of bounds"); } return V::F(0.0); } V::F(ta.off as f64) }
                    _ => new_o(&self.pr.typed[P_ABUF], Kind::Buf(ta.buf.clone())),
                }
            }
            TAToSorted | TAToReversed | TAWith => {
                if n == TAToSorted && !matches!(a(0), V::U) && !callable(&a(0)) { return self.throw_err(1, "The comparison function must be either a function or undefined"); }
                let Some(ta) = ta_of(&this) else { return self.throw_err(1, "This method is called on incompatible receiver") };
                let an = match n { TAToSorted => ToSorted, TAToReversed => ToReversed, _ => ArrWith };
                self.ta_arr_method(an, &this, ta, args).unwrap_or(V::U)
            }
            TASet => {
                let Some(ta) = ta_of(&this) else { return self.throw_err(1, "set called on incompatible receiver") };
                if ta.is_oob() { return self.throw_err(1, "Cannot perform %TypedArray%.prototype.set on a detached or out-of-bounds TypedArray"); }
                let off = idx(self, &a(1)) as usize;
                let src: Vec<f64> = match ta_of(&a(0)) { Some(s) => { if (s.t >= 9) != (ta.t >= 9) { return self.throw_err(1, "Cannot mix BigInt and other types, use explicit conversions"); } s.values() } None => { let Some(xs) = self.arr_like(&a(0)) else { return V::U }; let mut fs = Vec::with_capacity(xs.len()); for v in &xs { let f = self.ta_conv(ta.t, v); if self.exc.is_some() { return V::U; } fs.push(f); } fs } };
                if off + src.len() > ta.cur() { return self.throw_err(2, "offset is out of bounds"); }
                for (i, x) in src.iter().enumerate() { ta.set(off + i, *x); }
                V::U
            }
            TASub => {
                let Some(ta) = ta_of(&this) else { return self.throw_err(1, "subarray called on incompatible receiver") };
                let cn = ta.cur();
                let (s, e) = (rel(args.first(), cn, 0), rel(args.get(1), cn, cn)); let e = e.max(s);
                self.new_ta(ta.t, ta.buf.clone(), ta.off + s * ta.esz(), e - s)
            }
            DVCtor => {
                if !nt { return self.throw_err(1, "Constructor DataView requires 'new'"); }
                let Some(b) = buf_of(&a(0)) else { return self.throw_err(1, "First argument to DataView constructor must be an ArrayBuffer") };
                if b.det.get() { return self.throw_err(1, "Cannot perform Construct on a detached ArrayBuffer"); }
                let bl = b.borrow().len(); let offf = idx(self, &a(1));
                if offf < 0.0 || offf > bl as f64 { return self.throw_err(2, "Start offset is outside the bounds of the buffer"); }
                let off = offf as usize;
                if matches!(a(2), V::U) && b.max.is_some() {
                    return new_o(&self.pr.typed[P_DVIEW], Kind::DView(Box::new(TA { buf: b, off, len: 0, t: 255, track: true })));
                }
                let len = if matches!(a(2), V::U) { bl - off } else {
                    let lf = idx(self, &a(2));
                    if lf < 0.0 || lf > (bl - off) as f64 { return self.throw_err(2, "Invalid DataView length"); }
                    lf as usize
                };
                new_o(&self.pr.typed[P_DVIEW], Kind::DView(Box::new(TA { buf: b, off, len, t: 255, track: false })))
            }
            DVGet(t) | DVSet(t) => {
                let Some(dv) = dv_of(&this) else { return self.throw_err(1, "DataView method called on incompatible receiver") };
                let p = idx(self, &a(0)); let sz = TA_SIZE[t as usize];
                if p < 0.0 || p > 9007199254740991.0 { return self.throw_err(2, "Offset is outside the bounds of the DataView"); }
                // для DVSet значение приводим до проверки границ (порядок из спецификации)
                let setv = if let DVSet(_) = n { let x = self.ta_conv(t, &a(1)); if self.exc.is_some() { return V::U; } Some(x) } else { None };
                let le = truthy(&a(if matches!(n, DVGet(_)) { 1 } else { 2 }));
                if dv.is_oob() { return self.throw_err(1, "DataView is out of bounds"); }
                let pu = p as usize;
                let end = pu.checked_add(sz);
                let pos = dv.off.checked_add(pu);
                let bl = dv.buf.borrow().len();
                if end.map_or(true, |e| e > dv.cur()) || pos.and_then(|q| q.checked_add(sz)).map_or(true, |e| e > bl) { return self.throw_err(2, "Offset is outside the bounds of the DataView"); }
                let pos = pos.unwrap();
                if let DVSet(_) = n {
                    let x = setv.unwrap(); let mut tmp = [0u8; 8]; ta_write(&mut tmp, t, 0, x);
                    if !le { tmp[..sz].reverse(); }
                    dv.buf.borrow_mut()[pos..pos + sz].copy_from_slice(&tmp[..sz]); V::U
                } else {
                    let mut tmp = [0u8; 8]; tmp[..sz].copy_from_slice(&dv.buf.borrow()[pos..pos + sz]);
                    if !le { tmp[..sz].reverse(); }
                    let x = ta_read(&tmp, t, 0); if t >= 9 { big_from_bits(x.to_bits(), t) } else { V::F(x) }
                }
            }
            TEncCtor | TDecCtor => {
                if !nt { return self.throw_err(1, "Constructor requires 'new'"); }
                let p = &self.pr.typed[if n == TEncCtor { P_TENC } else { P_TDEC }];
                let o = new_o(p, Kind::Plain);
                let k = self.ks("encoding"); self.define_own(&o, k, V::S("utf-8".into()), true); o
            }
            TEncode => { let s = match a(0) { V::U => "".into(), v => self.to_str(&v) }; let b = s.as_bytes().to_vec(); let l = b.len(); self.new_ta(1, BufD::new(b), 0, l) }
            TDecode => {
                let x = a(0);
                let bytes: Vec<u8> = if let Some(t) = ta_of(&x) { if t.is_oob() { vec![] } else { let b = t.buf.borrow(); let s = t.esz(); b[t.off..t.off + t.cur() * s].to_vec() } }
                    else if let Some(d) = dv_of(&x) { if d.is_oob() { vec![] } else { d.buf.borrow()[d.off..d.off + d.cur()].to_vec() } }
                    else if let Some(b) = buf_of(&x) { b.borrow().clone() } else { vec![] };
                let b = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { &bytes[3..] } else { &bytes[..] };
                V::S(String::from_utf8_lossy(b).into_owned().into())
            }
            Btoa => {
                let s = self.to_str(&a(0)); let mut bytes = Vec::with_capacity(s.len());
                for u in s.encode_utf16() { if u > 255 { return self.throw_named("InvalidCharacterError", "Failed to execute 'btoa' on 'Window': The string to be encoded contains characters outside of the Latin1 range."); } bytes.push(u as u8); }
                let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
                for ch in bytes.chunks(3) {
                    let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
                    out.push(B64[(n >> 18) as usize & 63] as char); out.push(B64[(n >> 12) as usize & 63] as char);
                    out.push(if ch.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' }); out.push(if ch.len() > 2 { B64[n as usize & 63] as char } else { '=' });
                }
                V::S(out.into())
            }
            Atob => {
                let s = self.to_str(&a(0));
                let mut v: Vec<u8> = Vec::with_capacity(s.len());
                for c in s.bytes() { if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' || c == 12 { continue; } v.push(c); }
                if v.len() % 4 == 0 { while v.last() == Some(&b'=') { v.pop(); } }
                let bad = |vm: &mut VM| vm.throw_named("InvalidCharacterError", "Failed to execute 'atob' on 'Window': The string to be decoded is not correctly encoded.");
                if v.len() % 4 == 1 { return bad(self); }
                let mut out: Vec<u16> = Vec::with_capacity(v.len() * 3 / 4);
                let mut acc = 0u32; let mut nb = 0;
                for c in v { let d = match B64.iter().position(|&x| x == c) { Some(d) => d as u32, None => return bad(self) }; acc = acc << 6 | d; nb += 6; if nb >= 8 { nb -= 8; out.push(((acc >> nb) & 255) as u16); } }
                mkstr(&out)
            }
            _ => self.throw_err(1, &format!("{:?} called on incompatible receiver", n)),
        }
    }
    // методы массивов на типизированном массиве: через временный обычный массив
    pub(super) fn ta_arr_method(&mut self, n: Nat, this: &V, ta: TA, args: &[V]) -> Option<V> {
        use Nat::*;
        if !matches!(n, Slice | Join | IndexOf | LastIndexOf | Includes | ForEach | Map | Filter | ASome | Every | Reduce | ReduceRight | Find | FindIndex | FindLast | FindLastIndex
            | At | Keys | Values | Entries | Fill | Reverse | Sort | ArrToString | CopyWithin | ToReversed | ToSorted | ArrWith) { return None; }
        // ValidateTypedArray: отсоединённый или вышедший за границы массив не принимает методы
        if ta.is_oob() { return Some(self.throw_err(1, "Cannot perform this method on a detached or out-of-bounds TypedArray")); }
        let no_cmp = !args.first().map_or(false, callable);
        if n == Sort && ta.t >= 9 && no_cmp { self.ta_big_sort(&ta); return Some(this.clone()); }
        if n == Sort && no_cmp {
            let mut xs = ta.values(); xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(if a.is_nan() { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Less }));
            for (i, x) in xs.iter().enumerate() { ta.set(i, *x); } return Some(this.clone());
        }
        if n == ToReversed { let mut xs = ta.values(); xs.reverse(); return Some(self.ta_from_vals(ta.t, &xs)); }
        if n == ToSorted && no_cmp {
            let c = self.ta_from_vals(ta.t, &ta.values());
            if let Some(cv) = ta_of(&c) {
                if ta.t >= 9 { self.ta_big_sort(&cv); } else {
                    let mut xs = cv.values(); xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(if a.is_nan() { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Less }));
                    for (i, x) in xs.iter().enumerate() { cv.set(i, *x); }
                }
            }
            return Some(c);
        }
        let tmp = arr(ta.vals_v());
        let r = if n == CopyWithin {
            let len = ta.cur(); let t = rel(args.first(), len, 0); let s = rel(args.get(1), len, 0); let e = rel(args.get(2), len, len);
            let xs = ta.values(); let cnt = e.saturating_sub(s).min(len - t.min(len));
            for i in 0..cnt { ta.set(t + i, xs[s + i]); } return Some(this.clone());
        } else { self.arr_native(n, &tmp, args)? };
        if self.exc.is_some() { return Some(V::U); }
        match n {
            Fill | Reverse | Sort => { let xs = tmp.clone(); if let V::A(a) = &xs { let a = a.borrow().clone(); for (i, v) in a.iter().enumerate() { let f = self.ta_conv(ta.t, v); ta.set(i, f); } } Some(this.clone()) }
            Map | Filter | Slice | ToSorted | ArrWith => {
                let V::A(a) = &r else { return Some(r) }; let a = a.borrow().clone();
                let mut fs = Vec::with_capacity(a.len()); for v in &a { fs.push(self.ta_conv(ta.t, v)); }
                Some(self.ta_from_vals(ta.t, &fs))
            }
            _ => Some(r),
        }
    }
    pub(super) fn setup_typed(&mut self, g: &mut Vec<(String, V)>) {
        use Nat::*;
        let op = self.pr.object.clone(); let fp = self.pr.function.clone();
        let tt = self.ks("\u{1}Symbol.toStringTag"); let it = self.kk.iter;
        let mut protos: Vec<V> = Vec::new();
        let base = new_o(&op, Kind::Plain);
        let base_ctor = new_o(&fp, Kind::Fn(Noop));
        { let (kp, kc) = (self.kk.prototype, self.kk.constructor); self.define_own(&base_ctor, kp, base.clone(), true); self.define_own(&base, kc, base_ctor.clone(), true); }
        let m = |vm: &mut VM, o: &V, xs: &[(&str, Nat)]| for (k, n) in xs { let k = vm.ks(k); vm.define_own(o, k, V::Nat(*n), true); };
        let gt = |vm: &mut VM, o: &V, k: &str, n: Nat| { let k = vm.ks(k); vm.define_own(o, k, V::Acc(Rc::new((V::Nat(n), V::U))), true); };
        m(self, &base, &[("set", TASet), ("subarray", TASub), ("slice", Slice), ("join", Join), ("indexOf", IndexOf), ("lastIndexOf", LastIndexOf), ("includes", Includes),
            ("forEach", ForEach), ("map", Map), ("filter", Filter), ("some", ASome), ("every", Every), ("reduce", Reduce), ("reduceRight", ReduceRight), ("find", Find), ("findIndex", FindIndex),
            ("findLast", FindLast), ("findLastIndex", FindLastIndex), ("at", At), ("keys", Keys), ("values", Values), ("entries", Entries), ("fill", Fill), ("reverse", Reverse), ("sort", Sort),
            ("toString", ArrToString), ("toLocaleString", ArrToString), ("copyWithin", CopyWithin), ("toReversed", TAToReversed), ("toSorted", TAToSorted), ("with", TAWith)]);
        self.define_own(&base, it, V::Nat(Values), true);
        gt(self, &base, "length", TALen); gt(self, &base, "byteLength", TAByteLen); gt(self, &base, "byteOffset", TAByteOff); gt(self, &base, "buffer", TABuf);
        for t in 0..11u8 {
            let p = new_o(&base, Kind::Plain);
            let c = new_o(&base_ctor, Kind::Fn(TACtor(t)));
            let (kp, kc) = (self.kk.prototype, self.kk.constructor); self.define_own(&c, kp, p.clone(), true); self.define_own(&p, kc, c.clone(), true);
            let bpe = self.ks("BYTES_PER_ELEMENT");
            self.define_own(&c, bpe, V::F(TA_SIZE[t as usize] as f64), true); self.define_own(&p, bpe, V::F(TA_SIZE[t as usize] as f64), true);
            if let V::O(po) = &p { let mut pb = po.borrow_mut(); pb.set_flag(bpe, RO_BIT, true); pb.set_flag(bpe, NC_BIT, true); }
            if let V::O(co) = &c { let mut cb = co.borrow_mut(); cb.set_flag(bpe, RO_BIT, true); cb.set_flag(bpe, NC_BIT, true); }
            m(self, &c, &[("from", TAFrom(t)), ("of", TAOf(t))]);
            self.define_own(&p, tt, V::S(TA_NAMES[t as usize].into()), true);
            protos.push(p); g.push((TA_NAMES[t as usize].into(), c));
        }
        let mk_ctor = |vm: &mut VM, n: Nat, name: &str, g: &mut Vec<(String, V)>| -> V {
            let p = new_o(&op, Kind::Plain); let c = new_o(&fp, Kind::Fn(n));
            let (kp, kc) = (vm.kk.prototype, vm.kk.constructor); vm.define_own(&c, kp, p.clone(), true); vm.define_own(&p, kc, c.clone(), true);
            vm.define_own(&p, tt, V::S(name.into()), true); g.push((name.into(), c.clone())); p
        };
        let ab = mk_ctor(self, ABufCtor, "ArrayBuffer", g);
        m(self, &ab, &[("slice", ABufSlice), ("resize", ABufResize), ("transfer", ABufTransfer(false)), ("transferToFixedLength", ABufTransfer(true))]);
        gt(self, &ab, "byteLength", ABufLen); gt(self, &ab, "resizable", ABufResizable); gt(self, &ab, "maxByteLength", ABufMaxLen); gt(self, &ab, "detached", ABufDetached);
        if let Some((_, c)) = g.last() { let c = c.clone(); m(self, &c, &[("isView", ABufIsView)]); }
        let dv = mk_ctor(self, DVCtor, "DataView", g);
        let dn = ["Int8", "Uint8", "", "Int16", "Uint16", "Int32", "Uint32", "Float32", "Float64", "BigInt64", "BigUint64"];
        for (t, nm) in dn.iter().enumerate() { if nm.is_empty() { continue; } m(self, &dv, &[(&format!("get{}", nm), DVGet(t as u8)), (&format!("set{}", nm), DVSet(t as u8))]); }
        gt(self, &dv, "byteLength", TAByteLen); gt(self, &dv, "byteOffset", TAByteOff); gt(self, &dv, "buffer", TABuf);
        let te = mk_ctor(self, TEncCtor, "TextEncoder", g); m(self, &te, &[("encode", TEncode)]);
        let td = mk_ctor(self, TDecCtor, "TextDecoder", g); m(self, &td, &[("decode", TDecode)]);
        protos.push(ab); protos.push(dv); protos.push(te); protos.push(td);
        self.pr.typed = protos;
        g.push(("atob".into(), V::Nat(Atob))); g.push(("btoa".into(), V::Nat(Btoa)));
    }
}
