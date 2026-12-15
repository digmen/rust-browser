// Opus из WebM: демукс symphonia (контейнер mkv), декод системной libopus (BSD-3-Clause).
// symphonia 0.5.5 Opus-декодера не содержит: в таблице кодеков README версии 0.5.5 у Opus статус «-».
use std::error::Error;
use std::os::raw::c_int;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[repr(C)]
pub struct OpusDec {
    _private: [u8; 0],
}

extern "C" {
    fn opus_decoder_create(fs: i32, channels: c_int, error: *mut c_int) -> *mut OpusDec;
    fn opus_decode(
        st: *mut OpusDec,
        data: *const u8,
        len: i32,
        pcm: *mut i16,
        frame_size: c_int,
        decode_fec: c_int,
    ) -> c_int;
    fn opus_decoder_destroy(st: *mut OpusDec);
}

pub struct Stats {
    pub channels: usize,
    pub packets_ok: u64,
    pub decode_errors: u64,
    /// Декодированные сэмплы на канал, включая pre-skip (как отдаёт libopus).
    pub samples_per_ch: u64,
    /// Pre-skip из заголовка OpusHead (сэмплы на канал, которые плеер отбрасывает).
    pub pre_skip: u64,
}

pub fn run(path: &str) -> Result<Stats, Box<dyn Error>> {
    let file = std::fs::File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("webm");
    let probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;
    let mut format: Box<dyn FormatReader> = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| {
            t.codec_params
                .extra_data
                .as_deref()
                .map_or(false, |e| e.starts_with(b"OpusHead"))
        })
        .ok_or("в файле нет дорожки Opus (нет заголовка OpusHead)")?
        .clone();
    let head = track
        .codec_params
        .extra_data
        .clone()
        .ok_or("нет OpusHead")?;
    if head.len() < 12 {
        return Err("OpusHead короче 12 байт".into());
    }
    let channels = head[9] as usize;
    let pre_skip = u16::from_le_bytes([head[10], head[11]]) as u64;

    let mut err: c_int = 0;
    let dec = unsafe { opus_decoder_create(48000, channels as c_int, &mut err) };
    if dec.is_null() || err != 0 {
        return Err(format!("libopus: не создался декодер, код {err}").into());
    }
    // 120 мс на канал = максимум для одного пакета Opus (5760 сэмплов при 48 кГц).
    let max_frame = 5760usize;
    let mut pcm = vec![0i16; max_frame * channels];
    let (mut ok, mut errors, mut samples) = (0u64, 0u64, 0u64);
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(e) => {
                unsafe { opus_decoder_destroy(dec) };
                return Err(e.into());
            }
        };
        if packet.track_id() != track.id {
            continue;
        }
        let buf = packet.buf();
        let n = unsafe {
            opus_decode(
                dec,
                buf.as_ptr(),
                buf.len() as i32,
                pcm.as_mut_ptr(),
                max_frame as c_int,
                0,
            )
        };
        if n < 0 {
            errors += 1;
        } else {
            ok += 1;
            samples += n as u64;
        }
    }
    unsafe { opus_decoder_destroy(dec) };
    Ok(Stats {
        channels,
        packets_ok: ok,
        decode_errors: errors,
        samples_per_ch: samples,
        pre_skip,
    })
}
