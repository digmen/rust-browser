// Кадр 4:2:0 8 бит, плоскости упакованы без отступов (шаг = ширина плоскости).
#[derive(Clone)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub planes: [Vec<u8>; 3],
}

impl Frame {
    /// Упаковывает плоскости из декодера (у каждой свой шаг строки в байтах).
    /// src: (данные, шаг) для Y, U, V. Размер U и V — (w+1)/2 на (h+1)/2.
    pub fn pack(w: usize, h: usize, src: [(&[u8], usize); 3]) -> Frame {
        let (cw, ch) = ((w + 1) / 2, (h + 1) / 2);
        let dims = [(w, h), (cw, ch), (cw, ch)];
        let mut planes: [Vec<u8>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for (i, (pw, ph)) in dims.iter().enumerate() {
            let (data, stride) = src[i];
            let mut out = vec![0u8; pw * ph];
            for r in 0..*ph {
                out[r * pw..(r + 1) * pw].copy_from_slice(&data[r * stride..r * stride + pw]);
            }
            planes[i] = out;
        }
        Frame { w, h, planes }
    }

    /// Размер одного кадра в байтах (Y + U + V) — для сравнения с эталонным YUV-файлом.
    pub fn yuv_len(w: usize, h: usize) -> usize {
        w * h + 2 * ((w + 1) / 2) * ((h + 1) / 2)
    }
}
