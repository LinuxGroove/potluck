//! Pixel-art wood for signs and notice boards, painted from code the way the
//! blocks' own tiles are: a few flat shades, boards with grain and a seam,
//! crisp when drawn a whole number of dots to a texel.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Boards of oak, each `board_h` texels tall.
const PLANK: [[u8; 3]; 5] = [[150, 108, 62], [166, 122, 72], [182, 137, 83], [196, 151, 94], [120, 84, 46]];
/// Dark wood, for the frame and the buttons.
const DARK: [[u8; 3]; 5] = [[58, 36, 18], [70, 44, 22], [84, 54, 28], [98, 64, 34], [38, 22, 10]];

fn hash(x: u32, y: u32, s: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ s.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// A tile of boards: grain runs along each board in streaks of a few texels,
/// a dark seam between boards, a nail at each end.
fn boards(pal: &[[u8; 3]; 5], seed: u32, w: u32, h: u32, board_h: u32) -> Image {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let (row, ry) = (y / board_h, y % board_h);
        // each board's ends sit in different places
        let shift = (hash(row, 0, seed) * w as f32) as u32;
        for x in 0..w {
            let xs = (x + shift) % w;
            let mut c = if ry == board_h - 1 {
                pal[4]
            } else {
                // a streak is a run of texels that share a shade
                let run = xs / 7;
                let base = 1.0 + (hash(run, y, seed + 1) - 0.5) * 1.6 + (hash(row, 3, seed) - 0.5) * 0.8;
                pal[(base.round() as i32).clamp(0, 3) as usize]
            };
            if ry == 0 {
                c = pal[3];
            }
            // board ends and nails
            if xs == 0 || xs == w - 1 {
                c = pal[4];
            }
            if (xs == 3 || xs == w - 4) && ry == board_h / 2 {
                c = pal[4];
            }
            data.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let mut image = Image::new(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::nearest();
    image
}

/// Dark wood, for the face of a held sign or board.
pub fn dark_wide() -> Image {
    boards(&DARK, 13, 224, 128, 16)
}

/// The face of a sign: about 3.5 dots to a texel at the sign's size.
pub fn planks() -> Image {
    boards(&PLANK, 11, 160, 96, 16)
}

/// The face of a notice board, which is wider.
pub fn planks_wide() -> Image {
    boards(&PLANK, 17, 224, 128, 16)
}

/// The frame.
pub fn dark() -> Image {
    boards(&DARK, 23, 160, 96, 8)
}

/// Buttons.
pub fn dark_small() -> Image {
    boards(&DARK, 29, 40, 14, 7)
}
