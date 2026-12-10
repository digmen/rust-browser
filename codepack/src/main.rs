//! Прототип: код сайта лежит в памяти сжатыми кусками.
//! Кусок разворачивается, только когда до него дошло выполнение.
//! Вход: папка с *.js и *.used (карта байтов: 1 = код выполнялся в Chrome).
use std::{fs, time::Instant};

struct Block { packed: Vec<u8>, len: usize }

struct Store { blocks: Vec<Block>, hot: Vec<Option<Vec<u8>>>, unpack_ns: u128 }

impl Store {
    fn new(src: &[u8], size: usize, level: i32) -> Self {
        let blocks: Vec<Block> = src.chunks(size)
            .map(|c| Block { packed: zstd::bulk::compress(c, level).unwrap(), len: c.len() })
            .collect();
        let n = blocks.len();
        Store { blocks, hot: (0..n).map(|_| None).collect(), unpack_ns: 0 }
    }
    /// Вызов кода по смещению: развернуть кусок, если он ещё сжат.
    fn touch(&mut self, i: usize) -> &[u8] {
        if self.hot[i].is_none() {
            let t = Instant::now();
            let b = &self.blocks[i];
            self.hot[i] = Some(zstd::bulk::decompress(&b.packed, b.len).unwrap());
            self.unpack_ns += t.elapsed().as_nanos();
        }
        self.hot[i].as_deref().unwrap()
    }
    fn packed_bytes(&self) -> usize { self.blocks.iter().map(|b| b.packed.len()).sum() }
    fn hot_bytes(&self) -> usize { self.hot.iter().flatten().map(|v| v.len()).sum() }
}

/// Режим 2: режем по границам выполнения. Горячие участки лежат как есть,
/// холодные склеиваются в группы и сжимаются. Вызов холодной функции
/// разворачивает только её группу.
struct Split { hot: usize, groups: Vec<(Vec<u8>, usize)>, cold_map: Vec<(usize, usize, usize, usize)> }

fn split(src: &[u8], mark: &[u8], group: usize, min_cold: usize) -> Split {
    // участки одинаковой метки
    let mut runs = vec![]; let mut s = 0;
    for i in 1..=src.len() { if i == src.len() || mark[i] != mark[s] { runs.push((s, i, mark[s])); s = i; } }
    let mut hot = 0; let mut buf = vec![]; let mut groups = vec![]; let mut cold_map = vec![];
    for (a, b, m) in runs {
        if m == 1 || b - a < min_cold { hot += b - a; continue; }
        cold_map.push((a, b, groups.len(), buf.len()));
        buf.extend_from_slice(&src[a..b]);
        if buf.len() >= group { groups.push((zstd::bulk::compress(&buf, 19).unwrap(), buf.len())); buf.clear(); }
    }
    if !buf.is_empty() { groups.push((zstd::bulk::compress(&buf, 19).unwrap(), buf.len())); }
    Split { hot, groups, cold_map }
}

fn main() {
    let dir = std::env::args().nth(1).expect("папка с кодом");
    let mut files: Vec<_> = fs::read_dir(&dir).unwrap().filter_map(|e| e.ok())
        .map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "js")).collect();
    files.sort();
    let code: Vec<(Vec<u8>, Vec<u8>)> = files.iter()
        .map(|p| {
            // Chrome даёт метки по символам UTF-16, переводим в байты UTF-8
            let text = fs::read_to_string(p).unwrap();
            let m16 = fs::read(p.with_extension("used")).unwrap();
            let (mut mark, mut k) = (Vec::with_capacity(text.len()), 0);
            for ch in text.chars() { mark.extend(std::iter::repeat(m16[k]).take(ch.len_utf8())); k += ch.len_utf16(); }
            assert_eq!(k, m16.len());
            (text.into_bytes(), mark)
        }).collect();
    let total: usize = code.iter().map(|c| c.0.len()).sum();
    let used: usize = code.iter().map(|c| c.1.iter().filter(|&&b| b == 1).count()).sum();
    let mb = |b: usize| b as f64 / 1048576.0;
    println!("Код сайта: {:.1} MB, из них выполнялось {:.1} MB ({:.0}%)", mb(total), mb(used), 100.0 * used as f64 / total as f64);
    println!("Как сейчас в браузере: весь код развёрнут = {:.1} MB\n", mb(total));
    println!("{:>8} | {:>9} | {:>10} | {:>8} | {:>10}", "кусок", "сжато", "развёрнуто", "ИТОГО", "распаковка");
    for size in [1024usize, 4096, 16384, 65536] {
        let mut packed = 0; let mut hot = 0; let mut ns = 0; let mut ok = true;
        for (src, mark) in &code {
            let mut st = Store::new(src, size, 19);
            // «выполнение»: проходим код по порядку, трогаем каждый выполнявшийся байт
            for (i, _) in mark.chunks(size).enumerate().filter(|(_, m)| m.contains(&1)) {
                let start = i * size;
                ok &= st.touch(i) == &src[start..(start + size).min(src.len())];
            }
            packed += st.packed_bytes(); hot += st.hot_bytes(); ns += st.unpack_ns;
        }
        assert!(ok, "развёрнутый кусок не совпал с исходником");
        println!("{:>6} K | {:>6.1} MB | {:>7.1} MB | {:>5.1} MB | {:>7.1} мс",
            size / 1024, mb(packed), mb(hot), mb(packed + hot), ns as f64 / 1e6);
    }
    println!("\nРежем по функциям: выполнявшееся открыто, невызванное сжато группами");
    println!("{:>8} | {:>9} | {:>9} | {:>8} | {:>12}", "группа", "открыто", "сжато", "ИТОГО", "вызвать новое");
    for group in [16384usize, 65536, 262144] {
        let (mut hot, mut packed, mut worst) = (0, 0, 0u128); let mut ok = true;
        for (src, mark) in &code {
            let sp = split(src, mark, group, 64);
            hot += sp.hot; packed += sp.groups.iter().map(|g| g.0.len()).sum::<usize>();
            // проверка: каждая невызванная функция восстанавливается байт в байт
            for &(a, b, g, off) in &sp.cold_map {
                let t = Instant::now();
                let raw = zstd::bulk::decompress(&sp.groups[g].0, sp.groups[g].1).unwrap();
                worst = worst.max(t.elapsed().as_nanos());
                ok &= raw[off..off + (b - a)] == src[a..b];
            }
        }
        assert!(ok, "невызванная функция восстановилась с ошибкой");
        println!("{:>6} K | {:>6.1} MB | {:>6.1} MB | {:>5.1} MB | {:>9.2} мс", group / 1024, mb(hot), mb(packed), mb(hot + packed), worst as f64 / 1e6);
    }
}
