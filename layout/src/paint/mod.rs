//! Рисование: сцена (что рисовать) и холст (как рисовать).
//!
//! `scene` собирает из раскладки список коробок и текстов по слоям, `raster` и `text` рисуют его в буфер
//! пикселей, `image` грузит картинки.

mod bgimg;
mod controls;
mod cover;
mod decor;
pub mod emoji;
mod formtext;
mod gradient;
mod group;
mod outline;
mod image;
mod raster;
mod scene;
mod shadow;
mod text;

pub use image::{keep_loaded_bytes, load_img, natural_size, probe_sizes, resolve, unsized_img_urls, Images, Img};
pub use raster::{Canvas, Glyphs};
pub use scene::{build, build_cached, build_cached_view, build_geo, build_geo_cached, build_view, build_view_page, build_with, inter, rgb, Item, Scene, Scroller, Txt, View};
