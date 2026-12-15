// Пробник видео: декод AV1 (dav1d) первых кадров с проверкой PSNR, замер скорости, звук (symphonia).
// Окно не открывается (CI без экрана): кадры проверяются по PSNR, один кадр пишется в PGM.
mod audio;
mod av1;
mod ivf;

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::process::ExitCode;

const GATE_PSNR_DB: f64 = 35.0;
const KEEP: u64 = 100;

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let se: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| {
            let d = *x as i64 - *y as i64;
            (d * d) as u64
        })
        .sum();
    let mse = se as f64 / a.len() as f64;
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    }
}

fn read_y(f: &mut File, off: u64, len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    f.seek(SeekFrom::Start(off)).expect("seek в эталоне");
    f.read_exact(&mut buf).expect("эталон короче 100 кадров");
    buf
}

fn run_av1(a: &[String]) -> Result<bool, String> {
    let (ivf_path, ref_path, src_path, out_dir) = (&a[0], &a[1], &a[2], &a[5]);
    let (w_want, h_want): (u32, u32) = (
        a[3].parse().map_err(|_| "ширина")?,
        a[4].parse().map_err(|_| "высота")?,
    );
    let data = std::fs::read(ivf_path).map_err(|e| format!("чтение IVF: {e}"))?;
    let packets = ivf::read_packets(&data)?;
    drop(data);
    println!("input packets={} (IVF, AV1)", packets.len());

    // Проход 1: только декод, без сравнения (для скорости и памяти).
    let t = av1::decode(packets.clone(), 0, |_, _, _, _, _| {})?;
    println!(
        "decode_pass frames={} width={} height={} seconds={:.3} fps={:.1}",
        t.frames,
        t.width,
        t.height,
        t.secs,
        t.frames as f64 / t.secs
    );
    if t.width != w_want || t.height != h_want {
        return Err(format!(
            "размер {}x{}, ожидалось {}x{}",
            t.width, t.height, w_want, h_want
        ));
    }

    // Проход 2: первые KEEP кадров против эталонов (декод ffmpeg и исходная синтетика).
    let fb = (w_want as u64) * (h_want as u64) * 3 / 2;
    let npx = (w_want * h_want) as usize;
    let mut rf = File::open(ref_path).map_err(|e| format!("эталон декода: {e}"))?;
    let mut sf = File::open(src_path).map_err(|e| format!("эталон исходника: {e}"))?;
    let mut rows: Vec<(u64, f64, f64)> = Vec::new();
    let mut pgm_written = false;
    av1::decode(packets, KEEP, |n, w, h, stride, y| {
        let mut packed = vec![0u8; npx];
        for r in 0..h as usize {
            let s = r * stride;
            packed[r * w as usize..(r + 1) * w as usize].copy_from_slice(&y[s..s + w as usize]);
        }
        let rp = read_y(&mut rf, n * fb, npx);
        let sp = read_y(&mut sf, n * fb, npx);
        rows.push((n, psnr(&packed, &rp), psnr(&packed, &sp)));
        if n == 0 && !pgm_written {
            let mut f = File::create(format!("{out_dir}/frame0.pgm")).expect("pgm");
            write!(f, "P5\n{w} {h}\n255\n").expect("pgm");
            f.write_all(&packed).expect("pgm");
            pgm_written = true;
        }
    })?;
    let n = rows.len() as f64;
    let min_ref = rows.iter().map(|r| r.1).fold(f64::INFINITY, f64::min);
    let min_src = rows.iter().map(|r| r.2).fold(f64::INFINITY, f64::min);
    let mean_src = rows.iter().map(|r| r.2.min(99.0)).sum::<f64>() / n;
    let exact = rows.iter().filter(|r| r.1.is_infinite()).count();
    println!(
        "compared_frames={} bit_exact_vs_ref_decoder={} min_psnr_vs_ref_db={:.2}",
        rows.len(),
        exact,
        min_ref
    );
    println!(
        "psnr_vs_source_db min={:.2} mean(cap 99)={:.2}",
        min_src, mean_src
    );
    println!("pgm={out_dir}/frame0.pgm");
    // Ворота: декод совпадает с эталонным декодером. PSNR к исходнику — только информация (зависит от кодирования).
    let ok = rows.len() as u64 == KEEP && min_ref >= GATE_PSNR_DB;
    println!("GATE_100_FRAMES_PSNR_35={}", if ok { "OK" } else { "FAIL" });
    Ok(ok)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let res: Result<bool, String> = match args.get(1).map(String::as_str) {
        Some("av1") if args.len() == 8 => run_av1(&args[2..]),
        Some("audio") if args.len() == 3 => audio::run(&args[2]).map(|_| true).map_err(|e| e.to_string()),
        _ => Err("usage: video-probe av1 <in.ivf> <ref.yuv> <src.yuv> <w> <h> <out_dir> | video-probe audio <in.mp4>".into()),
    };
    match res {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("ОШИБКА: {e}");
            ExitCode::FAILURE
        }
    }
}
