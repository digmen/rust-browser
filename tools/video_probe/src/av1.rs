// Декод AV1 через крейт dav1d (та же схема вызовов, что в примере dav1d-rs: send_data / get_picture).
use dav1d::PlanarImageComponent;
use std::time::Instant;

pub struct Run {
    pub frames: u64,
    pub secs: f64,
    pub width: u32,
    pub height: u32,
}

/// Декодирует все пакеты. Для первых `keep` кадров отдаёт Y-плоскость: (номер, ширина, высота, шаг строки, данные).
pub fn decode<F>(packets: Vec<Vec<u8>>, keep: u64, mut on_y: F) -> Result<Run, String>
where
    F: FnMut(u64, u32, u32, usize, &[u8]),
{
    let mut dec = dav1d::Decoder::new().map_err(|e| format!("dav1d: не создался декодер: {e}"))?;
    let mut it = packets.into_iter();
    let mut pending = false;
    let mut eof = false;
    let mut n: u64 = 0;
    let (mut w, mut h) = (0u32, 0u32);
    let start = Instant::now();
    loop {
        if pending {
            match dec.send_pending_data() {
                Ok(()) => pending = false,
                Err(dav1d::Error::Again) => {}
                Err(e) => return Err(format!("send_pending_data: {e}")),
            }
        } else if !eof {
            match it.next() {
                Some(data) => match dec.send_data(data, None, None, None) {
                    Ok(()) => {}
                    Err(dav1d::Error::Again) => pending = true,
                    Err(e) => return Err(format!("send_data: {e}")),
                },
                None => eof = true,
            }
        }
        match dec.get_picture() {
            Ok(pic) => {
                if pic.bit_depth() != 8 {
                    return Err(format!(
                        "глубина {} бит, проба делает только 8 бит",
                        pic.bit_depth()
                    ));
                }
                w = pic.width();
                h = pic.height();
                if n < keep {
                    let stride = pic.stride(PlanarImageComponent::Y) as usize;
                    let plane = pic.plane(PlanarImageComponent::Y);
                    on_y(n, w, h, stride, &plane[..]);
                }
                n += 1;
            }
            Err(dav1d::Error::Again) => {
                if eof && !pending {
                    break;
                }
            }
            Err(e) => return Err(format!("get_picture: {e}")),
        }
    }
    Ok(Run {
        frames: n,
        secs: start.elapsed().as_secs_f64(),
        width: w,
        height: h,
    })
}
