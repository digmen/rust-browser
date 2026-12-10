// Проверка своего движка регулярных выражений на выражениях из YouTube против эталонного вывода
#[path = "../jsre.rs"] mod jsre;
use std::time::Instant;
fn main() { std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap().join().unwrap(); }
fn run() {
    let a: Vec<String> = std::env::args().collect();
    let mut seen = std::collections::HashSet::new();
    let rs: Vec<String> = std::fs::read_to_string(&a[1]).unwrap().split('\n').filter(|x| !x.is_empty() && seen.insert(x.to_string())).map(String::from).collect();
    let corpus: Vec<String> = serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap();
    let cs: Vec<Vec<u16>> = corpus.iter().map(|s| jsre::utf16(s)).collect();
    let mut out = String::new(); let mut errs = Vec::new();
    let (mut src_b, mut comp_b) = (0usize, 0usize);
    let t0 = Instant::now(); let mut tc = 0.0;
    for (ri, raw) in rs.iter().enumerate() {
        let li = raw.rfind('/').unwrap(); let (pat, fl) = (&raw[1..li], &raw[li + 1..]);
        let tt = Instant::now();
        let re = match jsre::Regex::new(pat, &fl.replace('g', "")) { Ok(r) => r, Err(e) => { errs.push(format!("{}  {}", raw, e)); out += &format!("{}\tERR\n", ri); continue; } };
        tc += tt.elapsed().as_secs_f64();
        src_b += raw.len(); comp_b += re.size();
        let mut parts = Vec::new();
        for (si, s) in cs.iter().enumerate() {
            let mut li = 0usize; let mut ms = Vec::new();
            for _ in 0..20 {
                let Some(m) = re.exec(s, li) else { break };
                ms.push(m.iter().map(|x| x.map_or("_".to_string(), |(a, b)| format!("{}-{}", a, b))).collect::<Vec<_>>().join(","));
                let (st, e) = m[0].unwrap();
                li = if st == e { e + if re.unicode && e + 1 < s.len() && (0xd800..0xdc00).contains(&s[e]) { 2 } else { 1 } } else { e };
                if li > s.len() { break; }
            }
            if !ms.is_empty() { parts.push(format!("{}:{}", si, ms.join("|"))); }
        }
        out += &format!("{}\t{}\n", ri, parts.join(" "));
    }
    std::fs::write(&a[3], out).unwrap();
    for e in &errs { eprintln!("ошибка разбора: {}", e); }
    eprintln!("выражений {}, не разобрано {}, разбор {:.1} мс, всё {:.0} мс; исходник {} байт, разобранное дерево {} байт",
        rs.len(), errs.len(), tc * 1000.0, t0.elapsed().as_secs_f64() * 1000.0, src_b, comp_b);
}
