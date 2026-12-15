// Звук: демукс MP4 и декод AAC через symphonia (MPL-2.0). Opus — см. opus.rs (symphonia его не декодирует).
use std::error::Error;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_AAC};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Декодированный звук: чередуемые f32-сэмплы.
pub struct Pcm {
    pub samples: Vec<f32>,
    pub rate: u32,
    pub channels: usize,
}

/// Декодирует первую дорожку AAC из MP4. Возвращает PCM и число ошибок декода пакетов.
pub fn decode_aac(path: &str) -> Result<(Pcm, u64), Box<dyn Error>> {
    let file = std::fs::File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp4");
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
        .find(|t| t.codec_params.codec == CODEC_TYPE_AAC)
        .ok_or("в файле нет дорожки AAC")?
        .clone();
    let mut dec: Box<dyn Decoder> =
        symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;
    let mut out = Pcm {
        samples: Vec::new(),
        rate: 0,
        channels: 0,
    };
    let mut sb: Option<SampleBuffer<f32>> = None;
    let mut errors = 0u64;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track.id {
            continue;
        }
        match dec.decode(&packet) {
            Ok(buf) => {
                if sb.is_none() {
                    let spec = buf.spec().clone();
                    out.rate = spec.rate;
                    out.channels = spec.channels.count();
                    sb = Some(SampleBuffer::<f32>::new(buf.capacity() as u64, spec));
                }
                if let Some(s) = sb.as_mut() {
                    s.copy_interleaved_ref(buf);
                    out.samples.extend_from_slice(s.samples());
                }
            }
            Err(_) => errors += 1,
        }
    }
    Ok((out, errors))
}

/// Команда `audio`: печатает число сэмплов и длительность.
pub fn run(path: &str) -> Result<(), Box<dyn Error>> {
    let (pcm, errors) = decode_aac(path)?;
    let ch = pcm.channels.max(1);
    let frames = pcm.samples.len() / ch;
    let secs = if pcm.rate > 0 {
        frames as f64 / pcm.rate as f64
    } else {
        0.0
    };
    println!(
        "audio codec=AAC sample_rate={} channels={} decoded_frames={} seconds={secs:.3} decode_errors={errors}",
        pcm.rate, pcm.channels, frames
    );
    Ok(())
}
