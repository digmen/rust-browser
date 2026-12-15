// Декод VP9 через системный libvpx (BSD-3-Clause, пакет brew libvpx на CI).
// FFI вручную: нужны только 6 функций и поля vpx_image_t (layout проверен по vpx_image.h, ABI декодера = 12:
// VPX_DECODER_ABI_VERSION = 3 + (4 + VPX_IMAGE_ABI_VERSION=5)). Несовпадение ABI видно по ошибке init.
use crate::av1::Run;
use crate::frame::Frame;
use std::ffi::{c_char, c_int, c_long, c_uint, c_void, CStr};
use std::ptr::{null, null_mut};
use std::time::Instant;

const DECODER_ABI_VERSION: c_int = 12;

#[repr(C)]
struct VpxImage {
    fmt: c_int,
    cs: c_int,
    range: c_int,
    w: c_uint,
    h: c_uint,
    bit_depth: c_uint,
    d_w: c_uint,
    d_h: c_uint,
    r_w: c_uint,
    r_h: c_uint,
    x_chroma_shift: c_uint,
    y_chroma_shift: c_uint,
    planes: [*mut u8; 4],
    stride: [c_int; 4],
    bps: c_int,
    user_priv: *mut c_void,
    img_data: *mut u8,
    img_data_owner: c_int,
    self_allocd: c_int,
    fb_priv: *mut c_void,
}

// Непрозрачный vpx_codec_ctx_t (около 64 байт); берём с запасом.
#[repr(C, align(16))]
struct Ctx([u8; 256]);

extern "C" {
    fn vpx_codec_vp9_dx() -> *const c_void;
    fn vpx_codec_dec_init_ver(
        ctx: *mut c_void,
        iface: *const c_void,
        cfg: *const c_void,
        flags: c_long,
        ver: c_int,
    ) -> c_int;
    fn vpx_codec_decode(
        ctx: *mut c_void,
        data: *const u8,
        data_sz: c_uint,
        user_priv: *mut c_void,
        deadline: c_long,
    ) -> c_int;
    fn vpx_codec_get_frame(ctx: *mut c_void, iter: *mut *const c_void) -> *const VpxImage;
    fn vpx_codec_destroy(ctx: *mut c_void) -> c_int;
    fn vpx_codec_err_to_string(err: c_int) -> *const c_char;
}

fn err_str(code: c_int) -> String {
    unsafe {
        let p = vpx_codec_err_to_string(code);
        if p.is_null() {
            format!("код {code}")
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

/// Декодирует все пакеты IVF (VP9). Первые `keep` кадров отдаёт упакованными (номер, кадр).
pub fn decode<F>(packets: Vec<Vec<u8>>, keep: u64, mut on_frame: F) -> Result<Run, String>
where
    F: FnMut(u64, &Frame),
{
    let mut ctx = Ctx([0u8; 256]);
    let cp = &mut ctx as *mut Ctx as *mut c_void;
    let cfg = [0u32; 3];
    let rc = unsafe {
        vpx_codec_dec_init_ver(
            cp,
            vpx_codec_vp9_dx(),
            cfg.as_ptr() as *const c_void,
            0,
            DECODER_ABI_VERSION,
        )
    };
    if rc != 0 {
        return Err(format!("libvpx: не создался декодер VP9: {}", err_str(rc)));
    }
    let start = Instant::now();
    let (mut n, mut w, mut h) = (0u64, 0u32, 0u32);
    for pkt in packets.iter() {
        let rc = unsafe { vpx_codec_decode(cp, pkt.as_ptr(), pkt.len() as c_uint, null_mut(), 0) };
        if rc != 0 {
            unsafe { vpx_codec_destroy(cp) };
            return Err(format!("libvpx: ошибка декода кадра {n}: {}", err_str(rc)));
        }
        let mut iter: *const c_void = null();
        loop {
            let img = unsafe { vpx_codec_get_frame(cp, &mut iter) };
            if img.is_null() {
                break;
            }
            let im = unsafe { &*img };
            if im.bit_depth != 8 {
                unsafe { vpx_codec_destroy(cp) };
                return Err(format!("глубина {} бит, проба делает только 8 бит", im.bit_depth));
            }
            let (ww, hh) = (im.d_w as usize, im.d_h as usize);
            w = im.d_w;
            h = im.d_h;
            if n < keep {
                let (sy, su, sv) = (im.stride[0] as usize, im.stride[1] as usize, im.stride[2] as usize);
                let (cw, ch) = ((ww + 1) / 2, (hh + 1) / 2);
                let (y, u, v) = unsafe {
                    (
                        std::slice::from_raw_parts(im.planes[0], sy * hh),
                        std::slice::from_raw_parts(im.planes[1], su * ch),
                        std::slice::from_raw_parts(im.planes[2], sv * ch),
                    )
                };
                let f = Frame::pack(ww, hh, [(y, sy), (u, su), (v, sv)]);
                on_frame(n, &f);
            }
            n += 1;
        }
    }
    unsafe { vpx_codec_destroy(cp) };
    Ok(Run {
        frames: n,
        secs: start.elapsed().as_secs_f64(),
        width: w,
        height: h,
    })
}
