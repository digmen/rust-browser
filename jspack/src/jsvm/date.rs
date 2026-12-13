// Даты: части даты, установка, строки, Date.UTC и Date.parse. Местный часовой пояс считаем равным UTC.
use super::*;

pub(super) fn days_to_civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468; let era = if z >= 0 { z } else { z - 146096 } / 146097; let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
pub(super) const WD: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub(super) const MN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub(super) fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y }; let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as i64; let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1; let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
// год, месяц с нуля, день, часы, минуты, секунды, мс → время; как MakeDate + TimeClip
pub(super) fn date_make(f: [f64; 7]) -> f64 {
    if f.iter().any(|x| !x.is_finite()) { return f64::NAN; }
    let f: Vec<f64> = f.iter().map(|x| x.trunc()).collect();
    let y = f[0] + (f[1] / 12.0).floor(); let m = f[1].rem_euclid(12.0);
    if y.abs() > 400000.0 { return f64::NAN; }
    let days = days_from_civil(y as i64, m as u32 + 1, 1) as f64 + f[2] - 1.0;
    let t = days * 86_400_000.0 + f[3] * 3_600_000.0 + f[4] * 60_000.0 + f[5] * 1000.0 + f[6];
    if !t.is_finite() || t.abs() > 8.64e15 { f64::NAN } else { t + 0.0 }
}
// год, месяц с нуля, день, часы, минуты, секунды, мс, день недели
pub(super) fn date_parts(t: f64) -> [i64; 8] {
    let ms = t as i64; let days = ms.div_euclid(86_400_000); let rem = ms.rem_euclid(86_400_000);
    let (y, m, d) = days_to_civil(days);
    [y, m as i64 - 1, d as i64, rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000, (days + 4).rem_euclid(7)]
}
pub(super) fn year_str(y: i64) -> String { if y < 0 { format!("-{:04}", -y) } else { format!("{:04}", y) } }
pub(super) fn date_parse(s: &str) -> f64 {
    let s = s.trim();
    // ISO: 2026-12-11, 2026-12-11T10:00, 2026-12-11T10:00:00.000Z, +002026-...
    let b = s.as_bytes();
    // расширенный год: +YYYYYY / -YYYYYY
    let ext = b.len() >= 7 && (b[0] == b'+' || b[0] == b'-') && b[1..7].iter().all(|c| c.is_ascii_digit());
    if ext {
        let yv: f64 = s[1..7].parse().unwrap_or(f64::NAN); if b[0] == b'-' && yv == 0.0 { return f64::NAN; }
        let yv = if b[0] == b'-' { -yv } else { yv };
        let t = date_parse(&format!("0000{}", &s[7..]));
        if t.is_nan() { return t; }
        let p = date_parts(t); let off = t - date_make([p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64, p[4] as f64, p[5] as f64, p[6] as f64]);
        return date_make([yv, p[1] as f64, p[2] as f64, p[3] as f64, p[4] as f64, p[5] as f64, p[6] as f64]) + off;
    }
    let iso = b.len() >= 4 && (b[0].is_ascii_digit() && b.len() >= 4 && b[..4].iter().all(|c| c.is_ascii_digit()) && (b.len() == 4 || b[4] == b'-'));
    if iso {
        let (date, time) = match s.find(|c| c == 'T' || c == 't' || c == ' ') { Some(i) => (&s[..i], Some(&s[i + 1..])), None => (s, None) };
        let dp: Vec<&str> = date.split('-').collect();
        let num = |x: &str| x.parse::<f64>().ok();
        let y = match num(dp[0]) { Some(v) => v, None => return f64::NAN };
        let mo = if dp.len() > 1 { match num(dp[1]) { Some(v) => v, None => return f64::NAN } } else { 1.0 };
        let d = if dp.len() > 2 { match num(dp[2]) { Some(v) => v, None => return f64::NAN } } else { 1.0 };
        if dp.len() > 3 || !(1.0..=12.0).contains(&mo) || !(1.0..=31.0).contains(&d) { return f64::NAN; }
        let (mut h, mut mi, mut se, mut ms, mut off) = (0.0, 0.0, 0.0, 0.0, 0.0);
        if let Some(t) = time {
            let (clock, zone) = match t.find(|c| c == 'Z' || c == 'z' || c == '+' || c == '-') { Some(i) => (&t[..i], &t[i..]), None => (t, "") };
            let cp: Vec<&str> = clock.split(':').collect();
            if cp.len() < 2 { return f64::NAN; }
            h = match num(cp[0]) { Some(v) => v, None => return f64::NAN }; mi = match num(cp[1]) { Some(v) => v, None => return f64::NAN };
            if cp.len() > 2 { let sp: Vec<&str> = cp[2].split('.').collect(); se = match num(sp[0]) { Some(v) => v, None => return f64::NAN };
                if sp.len() > 1 { let fr = &sp[1][..sp[1].len().min(3)]; ms = num(fr).unwrap_or(0.0) * 10f64.powi(3 - fr.len() as i32); } }
            if zone.len() > 1 { let sign = if zone.starts_with('-') { -1.0 } else { 1.0 }; let z = zone[1..].replace(':', "");
                let zh = num(&z[..z.len().min(2)]).unwrap_or(0.0); let zm = if z.len() >= 4 { num(&z[2..4]).unwrap_or(0.0) } else { 0.0 }; off = sign * (zh * 60.0 + zm); }
        }
        let t = date_make([y, mo - 1.0, d, h, mi, se, ms]);
        return t - off * 60_000.0;
    }
    // свободная форма: "Thu, 11 Dec 2026 10:00:00 GMT", "Dec 11 2026 10:00:00 GMT+0300", "12/11/2026"
    let (mut y, mut mo, mut d) = (None, None, None); let (mut h, mut mi, mut se) = (0.0, 0.0, 0.0); let mut off = 0.0;
    let mut nums = Vec::new();
    let low = s.to_ascii_lowercase();
    for tok in low.split(|c: char| c == ' ' || c == ',' || c == '(' || c == ')') {
        if tok.is_empty() { continue; }
        if tok.contains(':') {
            let p: Vec<f64> = tok.split(':').map(|x| x.parse().unwrap_or(f64::NAN)).collect();
            h = p[0]; mi = *p.get(1).unwrap_or(&0.0); se = *p.get(2).unwrap_or(&0.0); continue;
        }
        if tok.contains('/') { let p: Vec<f64> = tok.split('/').map(|x| x.parse().unwrap_or(f64::NAN)).collect(); if p.len() == 3 { mo = Some(p[0] - 1.0); d = Some(p[1]); y = Some(p[2]); } continue; }
        let zone = tok.strip_prefix("gmt").or_else(|| tok.strip_prefix("utc")).unwrap_or(tok);
        if (zone.starts_with('+') || zone.starts_with('-')) && zone.len() >= 3 {
            let sign = if zone.starts_with('-') { -1.0 } else { 1.0 }; let z = zone[1..].replace(':', "");
            let v: f64 = z.parse().unwrap_or(0.0); off = sign * if z.len() <= 2 { v * 60.0 } else { (v / 100.0).trunc() * 60.0 + v % 100.0 }; continue;
        }
        if let Some(i) = MN.iter().position(|m| tok.starts_with(&m.to_ascii_lowercase())) { mo = Some(i as f64); continue; }
        if let Ok(v) = tok.parse::<f64>() { nums.push(v); continue; }
        if tok == "pm" && h < 12.0 { h += 12.0; }
        if tok == "am" && h == 12.0 { h = 0.0; }
    }
    for v in nums { if y.is_none() && (v > 31.0 || d.is_some()) { y = Some(if v < 50.0 { v + 2000.0 } else if v < 100.0 { v + 1900.0 } else { v }) } else if d.is_none() { d = Some(v) } }
    match (y, mo, d) { (Some(y), Some(mo), Some(d)) => date_make([y, mo, d, h, mi, se, 0.0]) - off * 60_000.0, _ => f64::NAN }
}

impl VM {
    pub(super) fn date_of(&self, this: &V) -> Option<f64> { match this { V::O(o) => match o.borrow().kind { Kind::Date(t) => Some(t), _ => None }, _ => None } }
    // ToNumber с вызовом valueOf/toString и проверкой Symbol; при ошибке исключение уже поставлено
    pub(super) fn num_t(&mut self, v: &V) -> f64 {
        if matches!(v, V::Sym(_)) { self.throw_err(1, "Cannot convert a Symbol value to a number"); return f64::NAN; }
        if let V::O(_) | V::A(_) | V::Re(_) = v { let p = self.to_prim(v, false); if self.exc.is_some() { return f64::NAN; } return self.num_t(&p); }
        self.num(v)
    }
    pub(super) fn date_args(&mut self, args: &[V]) -> f64 {
        let mut f = [f64::NAN, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        for (i, v) in args.iter().take(7).enumerate() { f[i] = self.num_t(v); if self.exc.is_some() { return f64::NAN; } }
        if f[0].is_finite() { let y = f[0].trunc(); if (0.0..=99.0).contains(&y) { f[0] = 1900.0 + y; } }
        date_make(f)
    }
    pub(super) fn date_ctor_t(&mut self, args: &[V]) -> f64 {
        if args.len() >= 2 { return self.date_args(args); }
        let tv = |f: f64| if f.is_finite() && f.abs() <= 8.64e15 { f.trunc() + 0.0 } else { f64::NAN };
        match &args[0] {
            V::O(o) if matches!(o.borrow().kind, Kind::Date(_)) => { if let Kind::Date(t) = o.borrow().kind { t } else { f64::NAN } }
            v @ (V::O(_) | V::A(_) | V::Re(_) | V::C(_)) => {
                DEFAULT_HINT.with(|h| h.set(true));
                let p = self.to_prim(v, false); DEFAULT_HINT.with(|h| h.set(false));
                if self.exc.is_some() { return f64::NAN; }
                match &p { V::S(s) => date_parse(s), p => { let n = self.num_t(p); tv(n) } }
            }
            V::S(s) => date_parse(s),
            v => { let n = self.num_t(v); if self.exc.is_some() { return f64::NAN; } tv(n) }
        }
    }
    pub(super) fn date_native(&mut self, code: u8, this: V, args: &[V]) -> V {
        if code == 30 { return V::F(self.date_args(args)); }
        if code == 31 { let s = self.to_str(&args.get(0).cloned().unwrap_or(V::U)); return V::F(date_parse(&s)); }
        if code == 33 { return self.date_to_primitive(this, args); }
        if code == 27 { return self.date_to_json(this); }
        let code = code & 0x3f;
        let t = match self.date_of(&this) { Some(t) => t, None => return self.throw_err(1, "this is not a Date object.") };
        if code == 28 || code == 29 { return V::F(t); }
        if code == 32 {
            if !t.is_finite() { return self.throw_err(2, "Invalid time value"); }
            let p = date_parts(t);
            let ys = if (0..=9999).contains(&p[0]) { format!("{:04}", p[0]) } else { format!("{}{:06}", if p[0] < 0 { '-' } else { '+' }, p[0].abs()) };
            return V::S(format!("{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", ys, p[1] + 1, p[2], p[3], p[4], p[5], p[6]).into());
        }
        if code < 10 {
            if t.is_nan() { return V::F(f64::NAN); }
            let p = date_parts(t);
            return V::F(match code { 8 => 0.0, 9 => (p[0] - 1900) as f64, 3 => p[7] as f64, i => p[match i { 0 => 0, 1 => 1, 2 => 2, 4 => 3, 5 => 4, 6 => 5, _ => 6 }] as f64 });
        }
        if code < 20 {
            let a0 = args.get(0).cloned().unwrap_or(V::U);
            let nt = if code == 10 { let v = self.num_t(&a0); if self.exc.is_some() { return V::U; } if v.is_finite() && v.abs() <= 8.64e15 { v.trunc() + 0.0 } else { f64::NAN } }
            else if code == 18 {
                let y = self.num_t(&a0); if self.exc.is_some() { return V::U; }
                if y.is_nan() { f64::NAN } else {
                    let yi = y.trunc(); let yy = if (0.0..=99.0).contains(&yi) { 1900.0 + yi } else { y };
                    let p = date_parts(if t.is_nan() { 0.0 } else { t });
                    date_make([yy, p[1] as f64, p[2] as f64, p[3] as f64, p[4] as f64, p[5] as f64, p[6] as f64])
                }
            } else {
                let (start, max) = match code { 11 => (0, 3), 12 => (1, 2), 13 => (2, 1), 14 => (3, 4), 15 => (4, 3), 16 => (5, 2), _ => (6, 1) };
                let n = args.len().min(max).max(1);
                let mut vals = [0f64; 4];
                for i in 0..n { vals[i] = self.num_t(&args.get(i).cloned().unwrap_or(V::U)); if self.exc.is_some() { return V::U; } }
                let base = if t.is_nan() { if code == 11 { 0.0 } else { return V::F(f64::NAN) } } else { t };
                let p = date_parts(base); let mut f = [p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64, p[4] as f64, p[5] as f64, p[6] as f64];
                for i in 0..n { f[start + i] = vals[i]; }
                date_make(f)
            };
            if let V::O(o) = &this { o.borrow_mut().kind = Kind::Date(nt); }
            return V::F(nt);
        }
        if t.is_nan() { return V::S("Invalid Date".into()); }
        let p = date_parts(t);
        let date = format!("{} {} {:02} {}", WD[p[7] as usize], MN[p[1] as usize], p[2], year_str(p[0]));
        let time = format!("{:02}:{:02}:{:02}", p[3], p[4], p[5]);
        V::S(match code {
            20 => format!("{} {} GMT+0000 (Coordinated Universal Time)", date, time),
            21 => date,
            22 => format!("{} GMT+0000 (Coordinated Universal Time)", time),
            23 => format!("{}, {:02} {} {} {} GMT", WD[p[7] as usize], p[2], MN[p[1] as usize], year_str(p[0]), time),
            24 => format!("{:02}.{:02}.{}, {}", p[2], p[1] + 1, p[0], time),
            25 => format!("{:02}.{:02}.{}", p[2], p[1] + 1, p[0]),
            _ => time,
        }.into())
    }
    // OrdinaryToPrimitive: порядок valueOf/toString по подсказке
    pub(super) fn ordinary_to_prim(&mut self, v: &V, string: bool) -> V {
        let order = if string { [self.kk.tostring, self.kk.valueof] } else { [self.kk.valueof, self.kk.tostring] };
        for k in order {
            let f = self.get_prop(v, k);
            if self.exc.is_some() { return V::U; }
            if callable(&f) { match self.call_fn(&f, v.clone(), vec![]) { None => return V::U, Some(r) if !matches!(r, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) => return r, _ => {} } }
        }
        self.throw_err(1, "Cannot convert object to primitive value")
    }
    fn date_to_primitive(&mut self, this: V, args: &[V]) -> V {
        if !matches!(this, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { return self.throw_err(1, "Date.prototype[Symbol.toPrimitive] called on non-object"); }
        let h = match args.get(0) { Some(V::S(s)) => s.clone(), _ => "".into() };
        match &*h { "string" | "default" => self.ordinary_to_prim(&this, true), "number" => self.ordinary_to_prim(&this, false), _ => self.throw_err(1, "Invalid hint") }
    }
    fn date_to_json(&mut self, this: V) -> V {
        if matches!(this, V::U | V::N) { return self.throw_err(1, "Date.prototype.toJSON called on null or undefined"); }
        let tv = self.to_prim(&this, false); if self.exc.is_some() { return V::U; }
        if let V::F(f) = tv { if !f.is_finite() { return V::N; } }
        let k = self.ks("toISOString"); let f = self.get_prop(&this, k); if self.exc.is_some() { return V::U; }
        if !callable(&f) { return self.throw_err(1, "toISOString is not a function"); }
        self.call_fn(&f, this, vec![]).unwrap_or(V::U)
    }
}
