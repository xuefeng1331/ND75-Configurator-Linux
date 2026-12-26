//! Turning a picture or an animation into the screen's 135×240 frames.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, ImageResult, Limits, RgbaImage};

use crate::proto::screen::{H, W};

pub const MAX_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_FRAMES: usize = 60;

pub struct Picture {
    pub frames: Vec<RgbaImage>,
    pub delays_ms: Vec<u32>,
    /// The file's own size, and how many frames it has.
    pub size: (u32, u32),
    pub total: usize,
}

impl Picture {
    pub fn still(img: RgbaImage) -> Picture {
        Picture { size: img.dimensions(), frames: vec![img], delays_ms: vec![0], total: 1 }
    }
}

const UNREADABLE: &str = "The app can't read this file. Choose a PNG, JPEG, GIF, WebP, BMP or TIFF.";

/// The file endings `load` can read.
pub const ENDINGS: [&str; 9] = ["png", "jpg", "jpeg", "jfif", "gif", "webp", "bmp", "tif", "tiff"];

pub fn load(path: &Path) -> Result<Picture, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(format!("The picture is larger than {} MB. Choose a smaller one.", MAX_BYTES / 1024 / 1024));
    }
    let reader = ImageReader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    let Some(playing) = frames_of(path, reader.format()).map_err(|_| UNREADABLE.to_string())? else {
        let img = decode_upright(reader).map_err(|_| UNREADABLE.to_string())?;
        return Ok(Picture::still(on_black(img.into_rgba8())));
    };
    let (mut frames, mut delays_ms, mut size) = (vec![], vec![], (0, 0));
    for frame in playing {
        let (n, d) = frame.delay().numer_denom_ms();
        // Browsers show 0 and 10 ms delays as 100 ms; so does the app.
        delays_ms.push(match n / d.max(1) {
            ..=10 => 100,
            ms => ms,
        });
        if frames.len() < MAX_FRAMES {
            size = frame.buffer().dimensions();
            frames.push(kept(frame));
        }
    }
    let total = delays_ms.len();
    if total == 0 {
        return Err(UNREADABLE.into());
    }
    if total > MAX_FRAMES {
        // Go through it again for frames spread evenly over all of it, each shown for as long as the ones it stands for.
        let at = |i: usize| i * total / MAX_FRAMES;
        let wanted: Vec<usize> = (0..MAX_FRAMES).map(at).collect();
        frames.clear();
        let again = frames_of(path, reader.format()).map_err(|_| UNREADABLE.to_string())?.into_iter().flatten();
        frames.extend(again.enumerate().filter(|(i, _)| wanted.contains(i)).map(|(_, f)| kept(f)));
        delays_ms = (0..frames.len()).map(|i| delays_ms[at(i)..at(i + 1)].iter().sum()).collect();
    }
    Ok(Picture { frames, delays_ms, size, total })
}

/// The frames of an animation, up to the first broken one; None for a still.
fn frames_of(path: &Path, format: Option<ImageFormat>) -> ImageResult<Option<impl Iterator<Item = Frame>>> {
    let file = BufReader::new(File::open(path)?);
    let frames = match format {
        Some(ImageFormat::Gif) => GifDecoder::new(file)?.into_frames(),
        Some(ImageFormat::WebP) => match WebPDecoder::new(file)? {
            moving if moving.has_animation() => moving.into_frames(),
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    Ok(Some(frames.map_while(Result::ok)))
}

/// A frame as the app keeps it: no bigger than the closest zoom can show, or 60 of them would fill the memory.
fn kept(frame: Frame) -> RgbaImage {
    let img = on_black(frame.into_buffer());
    if scale(img.dimensions(), Crop::default()) * MAX_ZOOM < 1.0 { preview(&img, MAX_ZOOM) } else { img }
}

/// Decodes a still, turned the way its EXIF tag says: phones store portrait photos on their side.
fn decode_upright(reader: ImageReader<BufReader<File>>) -> ImageResult<DynamicImage> {
    let mut decoder = reader.into_decoder()?;
    // `ImageReader::decode` makes this check itself; `into_decoder` leaves it to the caller.
    Limits::default().reserve(decoder.total_bytes())?;
    // A broken tag is no reason to refuse a readable picture.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// The screen has no transparency: blend onto black, so the preview shows what is sent.
fn on_black(mut img: RgbaImage) -> RgbaImage {
    for p in img.pixels_mut() {
        let [r, g, b, a] = p.0;
        let blend = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
        p.0 = [blend(r), blend(g), blend(b), 255];
    }
    img
}

/// The closest zoom: the screen shows a quarter of the picture's covering size each way.
pub const MAX_ZOOM: f32 = 4.0;

/// Which part of the picture goes on the screen.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Crop {
    /// 1 just covers the screen.
    pub zoom: f32,
    /// From -1 (left/top) to 1 (right/bottom).
    pub pan: (f32, f32),
}

impl Default for Crop {
    fn default() -> Self {
        Crop { zoom: 1.0, pan: (0.0, 0.0) }
    }
}

/// Screen pixels per picture pixel.
fn scale((w, h): (u32, u32), c: Crop) -> f32 {
    (W as f32 / w as f32).max(H as f32 / h as f32) * c.zoom.clamp(1.0, MAX_ZOOM)
}

/// The part of a `size` picture the screen shows, in picture pixels: x, y, width, height.
pub fn window(size: (u32, u32), c: Crop) -> (f32, f32, f32, f32) {
    let (s, (sx, sy)) = (scale(size, c), spare(size, c));
    let at = |spare: f32, pan: f32| spare / 2.0 * (1.0 + pan.clamp(-1.0, 1.0)) / s;
    (at(sx, c.pan.0), at(sy, c.pan.1), W as f32 / s, H as f32 / s)
}

/// How far the crop can move each way, in screen pixels.
pub fn spare(size: (u32, u32), c: Crop) -> (f32, f32) {
    let s = scale(size, c);
    ((size.0 as f32 * s - W as f32).max(0.0), (size.1 as f32 * s - H as f32).max(0.0))
}

pub fn render(p: &Picture, c: Crop) -> (Vec<Vec<u8>>, Vec<u8>) {
    (p.frames.iter().map(|f| cut(f, c).into_raw()).collect(), delays(p))
}

/// Resizes only the part that shows (plus the partly covered edge pixels), so zooming a big GIF stays cheap.
fn cut(img: &RgbaImage, c: Crop) -> RgbaImage {
    let (s, (x, y, w, h)) = (scale(img.dimensions(), c), window(img.dimensions(), c));
    let (x0, y0) = (x.floor(), y.floor());
    let (x1, y1) = ((x + w).ceil().min(img.width() as f32), (y + h).ceil().min(img.height() as f32));
    let part = imageops::crop_imm(img, x0 as u32, y0 as u32, ((x1 - x0) as u32).max(1), ((y1 - y0) as u32).max(1));
    let size = |from: f32, to: f32, least: usize| (((to - from) * s).round() as u32).max(least as u32);
    let (sw, sh) = (size(x0, x1, W), size(y0, y1, H));
    let big = imageops::resize(&*part, sw, sh, FilterType::CatmullRom);
    let at = |from: f32, to: f32, spare: u32| (((to - from) * s).round() as u32).min(spare);
    imageops::crop_imm(&big, at(x0, x, sw - W as u32), at(y0, y, sh - H as u32), W as u32, H as u32).to_image()
}

/// Each frame's delay in the screen's 2 ms units.
pub fn delays(p: &Picture) -> Vec<u8> {
    p.delays_ms
        .iter()
        .map(|&ms| match (p.frames.len(), ms) {
            (1, _) => 0,
            (_, ms) => (ms / 2).clamp(1, 255) as u8,
        })
        .collect()
}

/// A frame for the preview: up to `detail` times the size that just covers the screen, never above its own.
pub fn preview(img: &RgbaImage, detail: f32) -> RgbaImage {
    let cover = scale(img.dimensions(), Crop::default());
    let k = cover * (1.0 / cover).clamp(1.0, detail);
    let to = |n: u32| ((n as f32 * k).round() as u32).max(1);
    imageops::resize(img, to(img.width()), to(img.height()), FilterType::CatmullRom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Rgba};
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
        let (frames, delays) = render(&load(&path).unwrap(), Crop::default());
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].len(), W * H * 4);
        assert_eq!(delays, [0]);
        assert_eq!(pixel(&frames[0], 0, 0), [0, 255, 0, 255]);
        assert_eq!(pixel(&frames[0], W - 1, H - 1), [0, 255, 0, 255]);
    }

    /// A phone stores portrait photos lying on their side, with an EXIF tag saying how to turn them.
    #[test]
    fn phone_photos_are_turned_upright() {
        let path = temp("phone.jpg");
        let img = image::RgbImage::from_fn(240, 135, |x, _| if x < 120 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
        img.save(&path).unwrap();
        let mut jpeg = std::fs::read(&path).unwrap();
        let mut exif = b"\xFF\xE1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0".to_vec();
        exif.extend(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0"); // tag 0x0112 (orientation) = 6: turn right
        jpeg.splice(2..2, exif);
        std::fs::write(&path, jpeg).unwrap();
        let (frames, _) = render(&load(&path).unwrap(), Crop::default());
        std::fs::remove_file(&path).unwrap();
        // Turned right, the stored left half is on top.
        let (top, bottom) = (pixel(&frames[0], W / 2, 20), pixel(&frames[0], W / 2, H - 20));
        assert!(top[0] > 200 && top[2] < 60, "top is {top:?}, expected red");
        assert!(bottom[2] > 200 && bottom[0] < 60, "bottom is {bottom:?}, expected blue");
    }

    #[test]
    fn transparent_parts_are_black() {
        let path = temp("clear.png");
        RgbaImage::from_fn(W as u32, H as u32, |x, _| Rgba([255, 255, 255, if x < 67 { 0 } else { 128 }])).save(&path).unwrap();
        let (frames, _) = render(&load(&path).unwrap(), Crop::default());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(pixel(&frames[0], 10, 10), [0, 0, 0, 255]);
        assert_eq!(pixel(&frames[0], 120, 10), [128, 128, 128, 255]);
    }

    #[test]
    fn transparent_gif_frames_are_black() {
        let path = temp("clear.gif");
        let mut enc = GifEncoder::new(std::fs::File::create(&path).unwrap());
        for _ in 0..2 {
            let img = RgbaImage::from_pixel(20, 20, Rgba([255, 255, 255, 0]));
            enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(100, 1))).unwrap();
        }
        drop(enc);
        let (frames, _) = render(&load(&path).unwrap(), Crop::default());
        std::fs::remove_file(&path).unwrap();
        assert!(frames.iter().all(|f| pixel(f, 60, 100) == [0, 0, 0, 255]));
    }

    #[test]
    fn wide_banner_is_cropped() {
        let path = temp("banner.png");
        let img = RgbaImage::from_fn(2000, 300, |x, _| if x < 1000 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) });
        img.save(&path).unwrap();
        let p = load(&path).unwrap();
        let (right, _) = render(&p, Crop { pan: (1.0, 0.0), ..Default::default() });
        let (left, _) = render(&p, Crop { pan: (-1.0, 0.0), ..Default::default() });
        assert_eq!(pixel(&right[0], W / 2, H / 2), [0, 0, 255, 255]);
        assert_eq!(pixel(&left[0], W / 2, H / 2), [255, 0, 0, 255]);
    }

    #[test]
    fn zoom_shows_a_smaller_part_from_the_middle() {
        // A 270×480 picture covers the screen exactly at zoom 1; at zoom 2 a quarter of it does.
        assert_eq!(window((270, 480), Crop::default()), (0.0, 0.0, 270.0, 480.0));
        assert_eq!(window((270, 480), Crop { zoom: 2.0, pan: (0.0, 0.0) }), (67.5, 120.0, 135.0, 240.0));
        assert_eq!(window((270, 480), Crop { zoom: 2.0, pan: (1.0, -1.0) }), (135.0, 0.0, 135.0, 240.0));
    }

    #[test]
    fn zoom_is_kept_between_whole_picture_and_four_times() {
        assert_eq!(window((270, 480), Crop { zoom: 0.2, pan: (0.0, 0.0) }).2, 270.0);
        assert_eq!(window((270, 480), Crop { zoom: 50.0, pan: (0.0, 0.0) }).2, 67.5);
    }

    /// Moving the crop by one screen pixel moves the sent picture by exactly one pixel.
    #[test]
    fn crop_moves_in_whole_screen_pixels() {
        // Twice as wide as the screen, one colour step per column: column x has red = x.
        let img = RgbaImage::from_fn(270, 240, |x, _| Rgba([(x % 256) as u8, 0, 0, 255]));
        let p = Picture::still(img);
        assert_eq!(spare((270, 240), Crop::default()), (135.0, 0.0));
        let first = |px: f32| {
            let c = Crop { pan: (px / 135.0 * 2.0 - 1.0, 0.0), ..Default::default() };
            pixel(&render(&p, c).0[0], 0, 100)[0]
        };
        assert_eq!([first(0.0), first(1.0), first(40.0), first(135.0)], [0, 1, 40, 135]);
    }

    #[test]
    fn a_zoomed_crop_sends_the_middle() {
        // Blue all round, red in the middle half.
        let img = RgbaImage::from_fn(270, 480, |x, y| if (68..202).contains(&x) && (120..360).contains(&y) { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) });
        let p = Picture::still(img);
        let whole = render(&p, Crop::default()).0;
        assert_eq!(pixel(&whole[0], 5, 5), [0, 0, 255, 255]);
        let close = render(&p, Crop { zoom: 2.2, pan: (0.0, 0.0) }).0;
        assert_eq!(close[0].len(), W * H * 4);
        assert_eq!(pixel(&close[0], 5, 5), [255, 0, 0, 255]);
        assert_eq!(pixel(&close[0], W - 5, H - 5), [255, 0, 0, 255]);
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
        let (frames, delays) = render(&load(&path).unwrap(), Crop::default());
        assert_eq!(frames.len(), 3);
        assert_eq!(delays, [50, 20, 255]);
    }

    /// The screen takes 60 frames: a longer GIF keeps its whole story and its length, with fewer steps.
    #[test]
    fn a_long_gif_is_thinned_out_evenly() {
        let path = temp("long.gif");
        write_gif(&path, &[40; 150]);
        let p = load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((p.frames.len(), p.total), (60, 150));
        assert_eq!(p.delays_ms.iter().sum::<u32>(), 150 * 40);
        assert!(p.delays_ms.iter().all(|&ms| ms == 80 || ms == 120), "{:?}", p.delays_ms);
        // Frame i of the file has red = 40·i; the last one kept is number 147 of 0 to 149.
        let red = |f: usize| p.frames[f].get_pixel(0, 0)[0] as usize;
        assert_eq!([red(0), red(1), red(59)], [0, 2 * 40, 147 * 40 % 256]);
    }

    #[test]
    fn frames_with_no_delay_count_as_100_ms_when_thinned() {
        let path = temp("fast.gif");
        write_gif(&path, &[0; 120]);
        let p = load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(p.delays_ms, [200; 60]);
    }

    #[test]
    fn a_gif_cut_short_plays_what_is_there() {
        let path = temp("cut.gif");
        write_gif(&path, &[40; 5]);
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() - 12]).unwrap();
        let p = load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!((3..=5).contains(&p.frames.len()), "{} frames", p.frames.len());
    }

    /// Nothing bigger than the closest zoom can show is kept, or 60 big frames would fill the memory.
    #[test]
    fn huge_animation_frames_are_scaled_down() {
        let path = temp("huge.gif");
        let mut enc = GifEncoder::new_with_speed(std::fs::File::create(&path).unwrap(), 30);
        for _ in 0..2 {
            enc.encode_frame(Frame::from_parts(RgbaImage::from_pixel(1080, 1920, Rgba([9, 9, 9, 255])), 0, 0, Delay::from_numer_denom_ms(40, 1))).unwrap();
        }
        drop(enc);
        let p = load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((p.size, p.frames[0].dimensions()), ((1080, 1920), (540, 960)));
    }

    #[test]
    fn every_kind_of_still_opens() {
        for ending in ["png", "jpg", "jpeg", "webp", "bmp", "tiff", "gif"] {
            let path = temp(&format!("still.{ending}"));
            let img = image::RgbImage::from_pixel(40, 40, image::Rgb([200, 30, 60]));
            img.save(&path).unwrap();
            let p = load(&path);
            std::fs::remove_file(&path).unwrap();
            let p = p.unwrap_or_else(|e| panic!("{ending}: {e}"));
            let [r, g, b, _] = pixel(&render(&p, Crop::default()).0[0], 60, 100);
            assert!(r.abs_diff(200) < 12 && g.abs_diff(30) < 12 && b.abs_diff(60) < 12, "{ending}: {r} {g} {b}");
        }
    }

    /// Many "GIFs" on the web are really animated WebP. The library only writes stills, so wrap two of them.
    #[test]
    fn animated_webp_plays() {
        let chunk = |name: &[u8], data: &[u8]| [name, &(data.len() as u32).to_le_bytes(), data, &[0][..data.len() % 2]].concat();
        let mut body = b"WEBP".to_vec();
        body.extend(chunk(b"VP8X", &[2, 0, 0, 0, 19, 0, 0, 19, 0, 0]));
        body.extend(chunk(b"ANIM", &[0; 6]));
        for red in [10, 200] {
            let mut still = std::io::Cursor::new(vec![]);
            image::RgbImage::from_pixel(20, 20, image::Rgb([red, 0, 0])).write_to(&mut still, ImageFormat::WebP).unwrap();
            // Place, size less one, 80 ms, then the still without its file header.
            let frame = [&[0, 0, 0, 0, 0, 0, 19, 0, 0, 19, 0, 0, 80, 0, 0, 0], &still.into_inner()[12..]].concat();
            body.extend(chunk(b"ANMF", &frame));
        }
        let path = temp("moving.webp");
        std::fs::write(&path, chunk(b"RIFF", &body)).unwrap();
        let p = load(&path);
        std::fs::remove_file(&path).unwrap();
        let p = p.unwrap();
        assert_eq!(p.delays_ms, [80, 80]);
        assert_eq!([p.frames[0].get_pixel(5, 5)[0], p.frames[1].get_pixel(5, 5)[0]], [10, 200]);
    }

    #[test]
    fn big_file_refused() {
        let path = temp("big.png");
        std::fs::File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
        let said = load(&path).err().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(said, "The picture is larger than 50 MB. Choose a smaller one.");
    }

    #[test]
    fn non_picture_refused() {
        let path = temp("notes.png");
        std::fs::write(&path, "hello").unwrap();
        assert!(load(&path).is_err());
    }
}
