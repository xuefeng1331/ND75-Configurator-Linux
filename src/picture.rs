//! Turning a PNG, JPEG or GIF into the screen's 135×240 frames.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use image::codecs::gif::GifDecoder;
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, ImageFormat, ImageReader, RgbaImage};

use crate::proto::screen::{H, W};

pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_FRAMES: usize = 60;

pub struct Picture {
    pub frames: Vec<RgbaImage>,
    pub delays_ms: Vec<u32>,
}

const UNREADABLE: &str = "The app can't read this file. Choose a PNG, JPEG or GIF.";

pub fn load(path: &Path) -> Result<Picture, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err("The picture is larger than 5 MB. Choose a smaller one.".into());
    }
    let reader = ImageReader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    if reader.format() != Some(ImageFormat::Gif) {
        let img = reader.decode().map_err(|_| UNREADABLE.to_string())?;
        return Ok(Picture { frames: vec![img.to_rgba8()], delays_ms: vec![0] });
    }
    let file = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let decoder = GifDecoder::new(file).map_err(|_| UNREADABLE.to_string())?;
    let (mut frames, mut delays_ms, mut count) = (vec![], vec![], 0);
    // Count every frame for the message, but keep only what the screen can take.
    for frame in decoder.into_frames() {
        let frame = frame.map_err(|_| UNREADABLE.to_string())?;
        count += 1;
        if count <= MAX_FRAMES {
            let (n, d) = frame.delay().numer_denom_ms();
            delays_ms.push(n / d.max(1));
            frames.push(frame.into_buffer());
        }
    }
    if count > MAX_FRAMES {
        return Err(format!("This GIF has {count} frames; the screen takes at most {MAX_FRAMES}."));
    }
    if frames.is_empty() {
        return Err(UNREADABLE.into());
    }
    if frames.len() == 1 {
        delays_ms = vec![0];
    }
    Ok(Picture { frames, delays_ms })
}

/// Scale each frame to cover the screen, then crop; `offset` pans the crop from -1 (left/top) to 1 (right/bottom).
pub fn render(p: &Picture, offset: (f32, f32)) -> (Vec<Vec<u8>>, Vec<u8>) {
    let frames = p
        .frames
        .iter()
        .map(|f| {
            let s = scaled(f);
            let (x, y) = crop_origin(s.dimensions(), offset);
            imageops::crop_imm(&s, x, y, W as u32, H as u32).to_image().into_raw()
        })
        .collect();
    (frames, delays(p))
}

/// Each frame's delay in the screen's 2 ms units.
pub fn delays(p: &Picture) -> Vec<u8> {
    p.delays_ms
        .iter()
        .map(|&ms| match (p.frames.len(), ms) {
            // A 0 delay (what the website writes for stills) left the keyboard's screen menus unresponsive;
            // the original GIF's 210 ms frames leave them working.
            (1, _) => 105,
            // Browsers show 0 and 10 ms GIF delays as 100 ms; so does the app.
            (_, ms) if ms <= 10 => 50,
            (_, ms) => (ms / 2).clamp(1, 255) as u8,
        })
        .collect()
}

/// A frame scaled to just cover the screen, not cropped yet.
pub fn scaled(img: &RgbaImage) -> RgbaImage {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let scale = (W as f32 / w).max(H as f32 / h);
    let (sw, sh) = (((w * scale).round() as u32).max(W as u32), ((h * scale).round() as u32).max(H as u32));
    imageops::resize(img, sw, sh, FilterType::CatmullRom)
}

/// Where the crop starts in a scaled frame of `size`.
pub fn crop_origin((sw, sh): (u32, u32), (px, py): (f32, f32)) -> (u32, u32) {
    let pan = |spare: u32, p: f32| (((spare as f32 / 2.0) * (1.0 + p.clamp(-1.0, 1.0))).round() as u32).min(spare);
    (pan(sw - W as u32, px), pan(sh - H as u32, py))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Frame, Rgba, RgbaImage};
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("nd75-pic-{}-{name}", std::process::id()))
    }

    fn pixel(frame: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * W + x) * 4;
        frame[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn small_png_fills_screen() {
        let path = temp("small.png");
        RgbaImage::from_pixel(10, 10, Rgba([0, 255, 0, 255])).save(&path).unwrap();
        let (frames, delays) = render(&load(&path).unwrap(), (0.0, 0.0));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].len(), W * H * 4);
        // A still picture keeps the original GIF's 210 ms frame time, never 0.
        assert_eq!(delays, [105]);
        assert_eq!(pixel(&frames[0], 0, 0), [0, 255, 0, 255]);
        assert_eq!(pixel(&frames[0], W - 1, H - 1), [0, 255, 0, 255]);
    }

    #[test]
    fn wide_banner_is_cropped() {
        let path = temp("banner.png");
        let img = RgbaImage::from_fn(2000, 300, |x, _| if x < 1000 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) });
        img.save(&path).unwrap();
        let p = load(&path).unwrap();
        let (right, _) = render(&p, (1.0, 0.0));
        let (left, _) = render(&p, (-1.0, 0.0));
        assert_eq!(pixel(&right[0], W / 2, H / 2), [0, 0, 255, 255]);
        assert_eq!(pixel(&left[0], W / 2, H / 2), [255, 0, 0, 255]);
    }

    fn write_gif(path: &Path, delays_ms: &[u32]) {
        let mut enc = GifEncoder::new(std::fs::File::create(path).unwrap());
        for (i, &ms) in delays_ms.iter().enumerate() {
            let img = RgbaImage::from_pixel(20, 20, Rgba([(i * 40 % 256) as u8, 0, 0, 255]));
            enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(ms, 1))).unwrap();
        }
    }

    #[test]
    fn gif_delays() {
        let path = temp("delays.gif");
        write_gif(&path, &[0, 40, 2000]);
        let (frames, delays) = render(&load(&path).unwrap(), (0.0, 0.0));
        assert_eq!(frames.len(), 3);
        assert_eq!(delays, [50, 20, 255]);
    }

    #[test]
    fn too_many_frames_refused() {
        let path = temp("long.gif");
        write_gif(&path, &[40; 61]);
        assert_eq!(load(&path).err().unwrap(), "This GIF has 61 frames; the screen takes at most 60.");
    }

    #[test]
    fn big_file_refused() {
        let path = temp("big.png");
        std::fs::File::create(&path).unwrap().set_len(6 * 1024 * 1024).unwrap();
        assert_eq!(load(&path).err().unwrap(), "The picture is larger than 5 MB. Choose a smaller one.");
    }

    #[test]
    fn non_picture_refused() {
        let path = temp("notes.png");
        std::fs::write(&path, "hello").unwrap();
        assert!(load(&path).is_err());
    }
}
