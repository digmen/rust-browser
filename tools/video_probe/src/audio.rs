// Звук: демукс MP4 и декод AAC через symphonia. Opus (WebM) в symphonia 0.5 нет — такой файл честно выдаёт ошибку.
use std::error::Error;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_AAC};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub fn run(path: &str) -> Result<(), Box<dyn Error>> {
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
    let rate = track.codec_params.sample_rate.unwrap_or(0);
    let channels = track.codec_params.channels.map(|c| c.count()).unwrap_or(0);
    let mut dec: Box<dyn Decoder> =
        symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;
    let (mut samples, mut errors) = (0u64, 0u64);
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
            Ok(buf) => samples += buf.frames() as u64,
            Err(_) => errors += 1,
        }
    }
    let secs = if rate > 0 {
        samples as f64 / rate as f64
    } else {
        0.0
    };
    println!("audio codec=AAC sample_rate={rate} channels={channels} decoded_frames={samples} seconds={secs:.3} decode_errors={errors}");
    Ok(())
}
