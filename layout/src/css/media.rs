//! Условия @media.

use super::*;

fn px_of(v: &str) -> Option<f32> {
    let v = v.trim();
    if let Some(x) = v.strip_suffix("px") {
        return x.trim().parse().ok();
    }
    if let Some(x) = v.strip_suffix("em") {
        return x.trim().parse::<f32>().ok().map(|x| x * 16.0);
    }
    v.parse().ok()
}

pub fn media_ok(cond: &str, env: &Env) -> bool {
    let c = cond.to_ascii_lowercase();
    split_top(&c, b',').iter().any(|q| {
        let mut q = q.trim();
        let mut neg = false;
        if let Some(r) = q.strip_prefix("not ") {
            neg = true;
            q = r.trim();
        }
        if let Some(r) = q.strip_prefix("only ") {
            q = r.trim();
        }
        let mut ok = true;
        for part in q.split(" and ") {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            let r = if let Some(f) = p.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
                feature(f.trim(), env)
            } else {
                matches!(p, "screen" | "all")
            };
            ok &= r;
        }
        ok != neg
    })
}

fn feature(f: &str, env: &Env) -> bool {
    for (op, k) in [(">=", 0), ("<=", 1), (">", 2), ("<", 3)] {
        if let Some(p) = f.find(op) {
            let (l, r) = (f[..p].trim(), f[p + op.len()..].trim());
            let (name, val, flip) =
                if l.chars().next().map_or(false, |c| c.is_alphabetic()) { (l, r, false) } else { (r, l, true) };
            let base = match name {
                "width" => env.vw,
                "height" => env.vh,
                _ => return false,
            };
            let Some(x) = px_of(val) else { return false };
            let k = if flip { [1, 0, 3, 2][k] } else { k };
            return match k {
                0 => base >= x,
                1 => base <= x,
                2 => base > x,
                _ => base < x,
            };
        }
    }
    let (name, val) = match f.find(':') {
        Some(p) => (f[..p].trim(), f[p + 1..].trim()),
        None => (f, ""),
    };
    let num = || px_of(val);
    match name {
        "min-width" => num().map_or(false, |x| env.vw >= x),
        "max-width" => num().map_or(false, |x| env.vw <= x),
        "min-height" => num().map_or(false, |x| env.vh >= x),
        "max-height" => num().map_or(false, |x| env.vh <= x),
        "orientation" => (val == "landscape") == (env.vw >= env.vh),
        "prefers-color-scheme" => val == "light",
        "prefers-reduced-motion" => val == "no-preference",
        "prefers-contrast" => val == "no-preference",
        "hover" | "any-hover" => val == "hover" || val.is_empty(),
        "pointer" | "any-pointer" => val == "fine" || val.is_empty(),
        "-webkit-min-device-pixel-ratio" | "min-device-pixel-ratio" => {
            val.parse::<f32>().map_or(false, |x| env.dpr >= x)
        }
        "-webkit-max-device-pixel-ratio" | "max-device-pixel-ratio" => {
            val.parse::<f32>().map_or(false, |x| env.dpr <= x)
        }
        "min-resolution" => val
            .trim_end_matches("dppx")
            .trim_end_matches('x')
            .parse::<f32>()
            .map(|x| env.dpr >= x)
            .or_else(|_| val.trim_end_matches("dpi").parse::<f32>().map(|x| env.dpr * 96.0 >= x))
            .unwrap_or(false),
        "max-resolution" => val
            .trim_end_matches("dppx")
            .trim_end_matches('x')
            .parse::<f32>()
            .map(|x| env.dpr <= x)
            .or_else(|_| val.trim_end_matches("dpi").parse::<f32>().map(|x| env.dpr * 96.0 <= x))
            .unwrap_or(false),
        "color" => true,
        "forced-colors" => val == "none",
        "display-mode" => val == "browser",
        "scripting" => val == "enabled",
        _ => false,
    }
}
