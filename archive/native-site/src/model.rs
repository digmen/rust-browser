// Готовые узлы страницы. Их генерирует build.rs при сборке.
#[derive(Clone, Copy)]
pub struct S {
    pub display: u8, pub has_bg: bool, pub bg: u32, pub color: u32, pub fs: f32, pub bold: bool, pub lh: f32,
    pub pad: [f32; 4], pub mar: [f32; 4], pub mar_auto: bool, pub width: f32, pub max_w: f32, pub radius: f32,
    pub gap: f32, pub justify: u8, pub align: u8, pub flex1: bool, pub center: bool, pub bw: f32, pub bc: u32,
    pub shrink: bool,
}

pub struct N {
    pub tag: &'static str,
    pub id: &'static str,
    pub action: &'static str,
    pub text: &'static str,
    pub kids: &'static [usize],
    pub s: S,
}
