// Разбор контейнера IVF (заголовок 32 байта, у каждого кадра 12 байт заголовка: размер u32 LE и pts u64 LE).
// IVF выбран потому, что его легко разобрать без внешних библиотек; сам файл делает ffmpeg (-c:v copy).

pub fn read_packets(data: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    if data.len() < 32 || &data[0..4] != b"DKIF" {
        return Err("не IVF (нет сигнатуры DKIF)".into());
    }
    let hdr_len = u16::from_le_bytes([data[6], data[7]]) as usize;
    let fourcc = &data[8..12];
    if fourcc != b"AV01" && fourcc != b"VP90" {
        return Err(format!(
            "ожидался AV01 или VP90, в файле {:?}",
            String::from_utf8_lossy(fourcc)
        ));
    }
    let mut pos = hdr_len;
    let mut out = Vec::new();
    while pos + 12 <= data.len() {
        let size =
            u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 12;
        if pos + size > data.len() {
            return Err(format!("кадр {} обрезан", out.len()));
        }
        out.push(data[pos..pos + size].to_vec());
        pos += size;
    }
    Ok(out)
}
