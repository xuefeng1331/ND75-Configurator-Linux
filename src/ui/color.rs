//! The colour board (a saturation/brightness square over a hue strip) and hex codes.

use iced::widget::canvas::{self, Frame, Path, Stroke, gradient};
use iced::{Color, Event, Point, Rectangle, Renderer, Size, Theme, mouse};

use super::Message;
use crate::proto::lighting::Lighting;

const STRIP: f32 = 12.0;
const GAP: f32 = 8.0;

pub struct ColorBoard {
    pub light: Lighting,
}

#[derive(Default)]
pub struct BoardState {
    /// Kept for greys and black, whose colour carries no hue.
    hue: f32,
    drag: Option<Part>,
}

#[derive(Clone, Copy)]
enum Part {
    Square,
    Hue,
}

fn rgb_color(rgb: [u8; 3]) -> Color {
    Color::from_rgb8(rgb[0], rgb[1], rgb[2])
}

impl ColorBoard {
    fn hue(&self, state: &BoardState) -> f32 {
        let (h, s, v) = to_hsv(self.light.rgb);
        if s > 0.0 && v > 0.0 { h } else { state.hue }
    }

    fn pick(&self, state: &mut BoardState, part: Part, p: Point, b: Rectangle) -> Message {
        let (_, s, v) = to_hsv(self.light.rgb);
        let x = (p.x / b.width).clamp(0.0, 1.0);
        let rgb = match part {
            Part::Square => {
                state.hue = self.hue(state);
                from_hsv(state.hue, x, 1.0 - (p.y / (b.height - STRIP - GAP)).clamp(0.0, 1.0))
            }
            Part::Hue => {
                state.hue = x;
                from_hsv(x, s, v)
            }
        };
        Message::SetLighting(Lighting { rgb, ..self.light })
    }
}

impl canvas::Program<Message> for ColorBoard {
    type State = BoardState;

    fn update(&self, state: &mut BoardState, event: &Event, b: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(b)?;
                let part = if p.y <= b.height - STRIP - GAP {
                    Part::Square
                } else if p.y >= b.height - STRIP {
                    Part::Hue
                } else {
                    return None;
                };
                state.drag = Some(part);
                Some(canvas::Action::publish(self.pick(state, part, p, b)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let part = state.drag?;
                let p = cursor.position_from(b.position())?;
                Some(canvas::Action::publish(self.pick(state, part, p, b)))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.drag = None;
                None
            }
            _ => None,
        }
    }

    fn draw(&self, state: &BoardState, renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = Frame::new(renderer, b.size());
        let h = self.hue(state);
        let sq = Size::new(b.width, b.height - STRIP - GAP);
        let square = Path::rounded_rectangle(Point::ORIGIN, sq, 6.0.into());
        f.fill(&square, rgb_color(from_hsv(h, 1.0, 1.0)));
        f.fill(&square, gradient::Linear::new(Point::ORIGIN, Point::new(sq.width, 0.0)).add_stop(0.0, Color::WHITE).add_stop(1.0, Color::TRANSPARENT));
        f.fill(&square, gradient::Linear::new(Point::ORIGIN, Point::new(0.0, sq.height)).add_stop(0.0, Color::TRANSPARENT).add_stop(1.0, Color::BLACK));
        let (_, s, v) = to_hsv(self.light.rgb);
        // Kept whole at the edges, where half of it would be cut off.
        let at = Point::new((s * sq.width).clamp(8.0, sq.width - 8.0), ((1.0 - v) * sq.height).clamp(8.0, sq.height - 8.0));
        f.stroke(&Path::circle(at, 7.5), Stroke::default().with_color(Color::from_rgba(0.0, 0.0, 0.0, 0.45)).with_width(1.0));
        f.stroke(&Path::circle(at, 6.0), Stroke::default().with_color(Color::WHITE).with_width(2.0));

        let top = b.height - STRIP;
        let mut rainbow = gradient::Linear::new(Point::new(0.0, top), Point::new(b.width, top));
        for i in 0..=6 {
            rainbow = rainbow.add_stop(i as f32 / 6.0, rgb_color(from_hsv(i as f32 / 6.0, 1.0, 1.0)));
        }
        f.fill(&Path::rounded_rectangle(Point::new(0.0, top), Size::new(b.width, STRIP), (STRIP / 2.0).into()), rainbow);
        let knob = Point::new((h * b.width).clamp(STRIP / 2.0, b.width - STRIP / 2.0), top + STRIP / 2.0);
        f.stroke(&Path::circle(knob, STRIP / 2.0 - 1.0), Stroke::default().with_color(Color::WHITE).with_width(2.0));
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, state: &BoardState, b: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.drag.is_some() || cursor.is_over(b) { mouse::Interaction::Crosshair } else { mouse::Interaction::default() }
    }
}

/// A colour as OKLab: lightness, then the green–red and blue–yellow axes. Equal steps look equal.
fn oklab(c: Color) -> [f32; 3] {
    let [r, g, b, _] = c.into_linear();
    let l = (0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab([l, a, b]: [f32; 3]) -> Color {
    let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let on = |v: f32| v.clamp(0.0, 1.0);
    Color::from_linear_rgba(
        on(4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z),
        on(-1.268_438 * x + 2.609_757_4 * y - 0.341_319_38 * z),
        on(-0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z),
        1.0,
    )
}

/// `t` of the way from one colour to another, evenly to the eye.
pub fn mix(from: Color, to: Color, t: f32) -> Color {
    // Exact at both ends, so a colour at rest is the one that was asked for.
    if t <= 0.0 || t >= 1.0 {
        return if t <= 0.0 { from } else { to };
    }
    let (a, b) = (oklab(from), oklab(to));
    from_oklab([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t))
}

/// The same colour, lighter or (below zero) darker.
pub fn shade(c: Color, by: f32) -> Color {
    let [l, a, b] = oklab(c);
    from_oklab([(l + by).clamp(0.0, 1.0), a, b])
}

/// The same colour at `k` times its lightness: dark and light colours lose the same share of it.
pub fn dim(c: Color, k: f32) -> Color {
    let [l, a, b] = oklab(c);
    from_oklab([l * k, a, b])
}

pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

pub fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// Hue, saturation and value, each 0..1.
pub fn to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = rgb.map(|c| c as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

pub fn from_hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - (h6 % 2.0 - 1.0).abs());
    let (r, g, b) = match h6 as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r, g, b].map(|t| ((t + v - c) * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing_is_even_and_keeps_its_ends() {
        let near = |a: Color, b: Color| (a.r - b.r).abs() < 0.004 && (a.g - b.g).abs() < 0.004 && (a.b - b.b).abs() < 0.004;
        let (pink, teal) = (Color::from_rgb8(255, 0, 255), Color::from_rgb8(0x7F, 0xD1, 0xC7));
        assert!(near(mix(pink, teal, 0.0), pink));
        assert!(near(mix(pink, teal, 1.0), teal));
        // Half way from black to white looks half as light, which is 0x63 on screen, not 0x80.
        assert!(near(mix(Color::BLACK, Color::WHITE, 0.5), Color::from_rgb8(0x63, 0x63, 0x63)));
    }

    #[test]
    fn shading_changes_lightness_only() {
        let teal = Color::from_rgb8(0x7F, 0xD1, 0xC7);
        let ([l, a, b], [dl, da, db]) = (oklab(teal), oklab(shade(teal, -0.1)));
        assert!((l - dl - 0.1).abs() < 0.005 && (a - da).abs() < 0.005 && (b - db).abs() < 0.005);
    }

    #[test]
    fn parse_hex_reads_six_digits_with_or_without_hash() {
        assert_eq!(parse_hex("#FF0080"), Some([255, 0, 128]));
        assert_eq!(parse_hex("ff0080"), Some([255, 0, 128]));
        assert_eq!(parse_hex(" #0a0B0c "), Some([10, 11, 12]));
        assert_eq!(parse_hex("#ff008"), None);
        assert_eq!(parse_hex("#ff00800"), None);
        assert_eq!(parse_hex("#gg0080"), None);
    }

    #[test]
    fn hsv_round_trips() {
        for rgb in [[255, 0, 128], [12, 200, 99], [255, 255, 255], [0, 0, 0], [128, 128, 128], [1, 2, 3]] {
            let (h, s, v) = to_hsv(rgb);
            assert_eq!(from_hsv(h, s, v), rgb, "{rgb:?}");
        }
        assert_eq!(from_hsv(0.0, 1.0, 1.0), [255, 0, 0]);
        assert_eq!(from_hsv(1.0 / 3.0, 1.0, 1.0), [0, 255, 0]);
    }
}
