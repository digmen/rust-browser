// Пробник видео: декод AV1 (dav1d) и VP9 (libvpx) первых кадров с PSNR против эталонов ffmpeg,
// звук AAC (symphonia), Opus из WebM (libopus), показ кадров в окне (--window, только на машине владельца).
mod audio;
mod av1;
mod frame;
mod ivf;
mod opus;
mod vp9;
mod window;

use frame::Frame;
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

fn read_at(f: &mut File, off: u64, len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    f.seek(SeekFrom::Start(off)).expect("seek в эталоне");
    f.read_exact(&mut buf).expect("эталон короче 100 кадров");
    buf
}

fn decode_codec<F>(codec: &str, packets: Vec<Vec<u8>>, keep: u64, cb: F) -> Result<av1::Run, String>
where
    F: FnMut(u64, &Frame),
{
    match codec {
        "av1" => av1::decode(packets, keep, cb),
        "vp9" => vp9::decode(packets, keep, cb),
        _ => Err(format!("неизвестный кодек {codec}")),
    }
}

/// Команда av1|vp9: a = [ivf, эталон YUV, исходник YUV, ширина, высота, папка для PGM].
fn run_video(codec: &str, a: &[String]) -> Result<bool, String> {
    let (ivf_path, ref_path, src_path, out_dir) = (&a[0], &a[1], &a[2], &a[5]);
    let (w_want, h_want): (u32, u32) = (
        a[3].parse().map_err(|_| "ширина")?,
        a[4].parse().map_err(|_| "высота")?,
    );
    let data = std::fs::read(ivf_path).map_err(|e| format!("чтение IVF: {e}"))?;
    let packets = ivf::read_packets(&data)?;
    drop(data);
    println!("input packets={} (IVF, {codec})", packets.len());

    // Проход 1: только декод, без сравнения (для скорости и памяти).
    let t = decode_codec(codec, packets.clone(), 0, |_, _| {})?;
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

    // Проход 2: первые KEEP кадров целиком (Y, U, V) против эталонов (декод ffmpeg и исходная синтетика).
    let fb = Frame::yuv_len(w_want as usize, h_want as usize) as u64;
    let npx = (w_want * h_want) as usize;
    let mut rf = File::open(ref_path).map_err(|e| format!("эталон декода: {e}"))?;
    let mut sf = File::open(src_path).map_err(|e| format!("эталон исходника: {e}"))?;
    let mut rows: Vec<(u64, f64, f64)> = Vec::new();
    let mut pgm_written = false;
    decode_codec(codec, packets, KEEP, |n, f| {
        let mut packed = Vec::with_capacity(fb as usize);
        for p in f.planes.iter() {
            packed.extend_from_slice(p);
        }
        let rp = read_at(&mut rf, n * fb, fb as usize);
        let sp = read_at(&mut sf, n * fb, fb as usize);
        rows.push((n, psnr(&packed, &rp), psnr(&packed, &sp)));
        if n == 0 && !pgm_written {
            let mut f0 = File::create(format!("{out_dir}/frame0_{codec}.pgm")).expect("pgm");
            write!(f0, "P5\n{} {}\n255\n", f.w, f.h).expect("pgm");
            f0.write_all(&f.planes[0]).expect("pgm");
            pgm_written = true;
        }
    })?;
    let n = rows.len() as f64;
    let min_ref = rows.iter().map(|r| r.1).fold(f64::INFINITY, f64::min);
    let min_src = rows.iter().map(|r| r.2).fold(f64::INFINITY, f64::min);
    let mean_src = rows.iter().map(|r| r.2.min(99.0)).sum::<f64>() / n;
    let exact = rows.iter().filter(|r| r.1.is_infinite()).count();
    println!(
        "compared_frames={} bit_exact_vs_ref_decoder={} min_psnr_vs_ref_db={:.2} (целый кадр Y+U+V, эталон ffmpeg)",
        rows.len(),
        exact,
        min_ref
    );
    println!(
        "psnr_vs_source_db min={:.2} mean(cap 99)={:.2}",
        min_src, mean_src
    );
    println!("pgm={out_dir}/frame0_{codec}.pgm");
    // Ворота: декод совпадает с эталонным декодером. PSNR к исходнику — только информация (зависит от кодирования).
    let ok = rows.len() as u64 == KEEP && min_ref >= GATE_PSNR_DB;
    println!("GATE_100_FRAMES_PSNR_35={}", if ok { "OK" } else { "FAIL" });
    Ok(ok)
}

/// --window <av1|vp9> <ivf> <ширина> <высота> <mp4 со звуком AAC | ->: показ первых 100 кадров в окне.
fn run_window(a: &[String]) -> Result<bool, String> {
    let (w, h): (u32, u32) = (
        a[2].parse().map_err(|_| "ширина")?,
        a[3].parse().map_err(|_| "высота")?,
    );
    let data = std::fs::read(&a[1]).map_err(|e| format!("чтение IVF: {e}"))?;
    let packets = ivf::read_packets(&data)?;
    drop(data);
    let mut frames: Vec<Frame> = Vec::new();
    decode_codec(&a[0], packets, KEEP, |_, f| frames.push(f.clone()))?;
    if frames.is_empty() {
        return Err("нет декодированных кадров".into());
    }
    if frames[0].w as u32 != w || frames[0].h as u32 != h {
        return Err(format!("размер кадра {}x{}, ожидалось {w}x{h}", frames[0].w, frames[0].h));
    }
    println!("window: декодировано {} кадров для показа", frames.len());
    let pcm = if a[4] == "-" {
        None
    } else {
        let (p, errs) = audio::decode_aac(&a[4]).map_err(|e| e.to_string())?;
        println!("window audio decode_errors={errs} samples={}", p.samples.len());
        Some(p)
    };
    window::run(frames, pcm).map(|_| true)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let usage = "usage: video-probe av1|vp9 <in.ivf> <ref.yuv> <src.yuv> <w> <h> <out_dir> | video-probe audio <in.mp4> | video-probe opus <in.webm> | video-probe --window av1|vp9 <in.ivf> <w> <h> <in.mp4|->";
    let res: Result<bool, String> = match args.get(1).map(String::as_str) {
        Some(c @ ("av1" | "vp9")) if args.len() == 8 => run_video(c, &args[2..]),
        Some("audio") if args.len() == 3 => audio::run(&args[2]).map(|_| true).map_err(|e| e.to_string()),
        Some("opus") if args.len() == 3 => match opus::run(&args[2]) {
            Ok(s) => {
                let after = s.samples_per_ch.saturating_sub(s.pre_skip);
                println!(
                    "opus channels={} packets_ok={} decode_errors={} samples_per_ch={} pre_skip={} samples_after_preskip={} seconds_after_preskip={:.3}",
                    s.channels,
                    s.packets_ok,
                    s.decode_errors,
                    s.samples_per_ch,
                    s.pre_skip,
                    after,
                    after as f64 / 48000.0
                );
                Ok(s.decode_errors == 0)
            }
            Err(e) => Err(e.to_string()),
        },
        Some("--window") if args.len() == 7 => run_window(&args[2..]),
        _ => Err(usage.into()),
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
