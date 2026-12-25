//! The keyboard drawing: case, two-tone caps, legends, selection ring, unsaved-change dots.

use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{Color, Event, Point, Rectangle, Renderer, Size, Theme, keyboard, mouse};

use super::Message;
use super::style::*;
use crate::proto::codes::label;
use crate::proto::lighting::{EFFECTS, Lighting, OFF};
use crate::proto::{Action, KEYS, Layer, LayerId, PhysKey};

/// Plate size in key units, and the case border around it.
const PLATE: Size = Size::new(16.0, 6.25);
const RIM: f32 = 0.32;

/// The drawing's size for a key unit of `u` pixels.
pub fn size_for(u: f32) -> Size {
    Size::new((PLATE.width + 2.0 * RIM) * u, (PLATE.height + 2.0 * RIM) * u)
}

/// The biggest key unit that fits `space`.
pub fn unit_for(space: Size) -> f32 {
    (space.width / (PLATE.width + 2.0 * RIM)).min(space.height / (PLATE.height + 2.0 * RIM))
}

pub struct Board<'a> {
    pub layer: &'a Layer,
    pub id: LayerId,
    /// What the keyboard holds; keys that differ get an amber dot.
    pub baseline: &'a Layer,
    pub selected: &'a [usize],
    pub macro_names: Vec<String>,
}

/// Black caps on the Jet Black ND75: everything but letters, numbers, punctuation, space, F1–F4 and F9–F12.
fn dark(k: &PhysKey) -> bool {
    !matches!(k.default, Action::Key { mods: 0, usage: 0x04..=0x27 | 0x2C..=0x38 | 0x3A..=0x3D | 0x42..=0x45 })
}

/// The Fn key switches layers in the firmware and can't be changed.
pub fn changeable(k: &PhysKey) -> bool {
    !k.iso && k.id != "fn"
}

fn cap_rect(k: &PhysKey, u: f32) -> Rectangle {
    Rectangle::new(Point::new((RIM + k.x) * u + 2.0, (RIM + k.y) * u + 2.0), Size::new(k.w * u - 4.0, u - 4.0))
}

/// The black case, its lit edge and the little screen.
fn draw_case(f: &mut Frame, u: f32) {
    let case = size_for(u);
    let shell = Path::rounded_rectangle(Point::new(0.5, 0.5), Size::new(case.width - 1.0, case.height - 1.0), (RIM * u).into());
    f.fill(&shell, CASE);
    // The anodised edge catches a little light, so the black case still reads on the dark window.
    f.stroke(&shell, Stroke::default().with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.10)).with_width(1.0));
    let screen = Path::rounded_rectangle(Point::new((RIM + 15.08) * u, (RIM + 3.5) * u), Size::new(0.84 * u, 1.5 * u), (0.08 * u).into());
    f.fill(&screen, BEZEL);
    f.stroke(&screen, Stroke::default().with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.06)).with_width(1.0));
}

/// One keycap: skirt, face, and the light its dished top catches.
fn draw_cap(f: &mut Frame, r: Rectangle, u: f32, base: Color) {
    let shade = Color::from_rgb(base.r * 0.8, base.g * 0.8, base.b * 0.8);
    let radius = 0.12 * u;
    f.fill(&Path::rounded_rectangle(r.position(), r.size(), radius.into()), shade);
    f.fill(&Path::rounded_rectangle(r.position(), Size::new(r.width, r.height - 0.08 * u), radius.into()), base);
    let top = Rectangle::new(Point::new(r.x + 0.09 * u, r.y + 0.07 * u), Size::new(r.width - 0.18 * u, r.height - 0.23 * u));
    f.fill(&Path::rounded_rectangle(top.position(), top.size(), (0.09 * u).into()), Color::from_rgba(1.0, 1.0, 1.0, 0.09));
}

impl Board<'_> {
    fn key_at(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let p = cursor.position_in(bounds)?;
        let u = unit_for(bounds.size());
        KEYS.iter().position(|k| changeable(k) && cap_rect(k, u).contains(p))
    }

    /// What a key's legend says now, and whether that differs from what's printed on it.
    pub fn legend(&self, k: &PhysKey) -> (String, bool) {
        let a = self.layer.0[k.index()];
        if a == Action::Default || a == k.default {
            let printed = if self.id == LayerId::Fn { k.fn_legend } else { k.legend };
            (printed.to_string(), false)
        } else if let Action::Macro { index, .. } = a
            && let Some(name) = self.macro_names.get(index as usize)
        {
            // A cap has no room for the "Macro: " prefix.
            (name.clone(), true)
        } else {
            (label(a, &self.macro_names), true)
        }
    }
}

impl canvas::Program<Message> for Board<'_> {
    type State = keyboard::Modifiers;

    fn update(&self, mods: &mut keyboard::Modifiers, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                *mods = *m;
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let key = self.key_at(bounds, cursor)?;
                Some(canvas::Action::publish(Message::KeyClicked { key, add: mods.shift() }).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &keyboard::Modifiers, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let u = unit_for(bounds.size());
        let mut f = Frame::new(renderer, bounds.size());
        draw_case(&mut f, u);
        for (i, k) in KEYS.iter().enumerate().filter(|(_, k)| !k.iso) {
            let r = cap_rect(k, u);
            if self.selected.contains(&i) {
                let grow = 3.0;
                let ring = Path::rounded_rectangle(Point::new(r.x - grow, r.y - grow), Size::new(r.width + 2.0 * grow, r.height + 2.0 * grow), (0.12 * u + grow).into());
                f.stroke(&ring, Stroke::default().with_color(SIGNAL).with_width(2.0));
            }
            draw_cap(&mut f, r, u, if dark(k) { MOD } else { CAP });

            let (content, new) = self.legend(k);
            let color = match (new, dark(k)) {
                (true, true) => NEW_ON_MOD,
                (true, false) => NEW_ON_CAP,
                (false, true) => MOD_INK,
                (false, false) => INK,
            };
            f.fill_text(canvas::Text {
                content,
                position: Point::new(r.x + 0.17 * u, r.y + 0.13 * u),
                max_width: r.width - 0.3 * u,
                color,
                size: (0.24 * u).into(),
                line_height: iced::widget::text::LineHeight::Relative(1.05),
                font: CAP_FONT,
                ..Default::default()
            });
            if self.layer.0[k.index()] != self.baseline.0[k.index()] {
                let dot = Path::circle(Point::new(r.x + r.width - 0.185 * u, r.y + 0.185 * u), 0.065 * u);
                f.fill(&dot, AMBER);
                f.stroke(&dot, Stroke::default().with_color(INK).with_width(1.5));
            }
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, _: &keyboard::Modifiers, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.key_at(bounds, cursor).is_some() { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

/// A rough animated preview of a lighting effect: not the firmware's exact pattern.
pub struct Glow {
    pub light: Lighting,
    /// Seconds since the page opened.
    pub t: f32,
}

fn hue(h: f32) -> Color {
    let h = h.rem_euclid(1.0) * 6.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    Color::from_rgb(r, g, b)
}

/// The colour and strength (0..1) of the light under key `i` at time `t`.
fn light_at(l: &Lighting, i: usize, k: &PhysKey, t: f32) -> (Color, f32) {
    let level = l.brightness as f32 / 5.0;
    if l.effect == OFF || level == 0.0 {
        return (Color::BLACK, 0.0);
    }
    let speed = 0.35 + l.speed as f32 * 0.35;
    let (cx, cy) = (k.x + k.w / 2.0, k.y + 0.5);
    let own = Color::from_rgb8(l.rgb[0], l.rgb[1], l.rgb[2]);
    let rainbow = l.multicolor || !EFFECTS[l.effect as usize].color;
    let tint = |h: f32| if rainbow { hue(h) } else { own };
    // Left and up run backwards along their axis.
    let sign = if matches!(l.direction, 1 | 3) { 1.0 } else { -1.0 };
    let along = if l.direction >= 2 { cy / 6.25 } else { cx / 16.0 };
    let (color, strength) = match l.effect {
        0 => (tint(cx / 16.0), 1.0),
        6 => (tint(cx / 16.0), 0.5 + 0.5 * (t * speed * 2.0).sin()),
        7 => (hue(t * speed * 0.08), 1.0),
        8 | 9 | 10 | 11 | 15 | 17 => {
            let phase = along - sign * t * speed * 0.12;
            if rainbow { (hue(phase), 1.0) } else { (own, 0.3 + 0.7 * (0.5 + 0.5 * (phase * std::f32::consts::TAU * 2.0).sin())) }
        }
        // Press-driven and sparkle effects: keys light up here and there.
        _ => {
            let tick = (t * speed * 2.0) as u32;
            let n = (i as u32).wrapping_mul(2_654_435_761) ^ tick.wrapping_mul(40_503);
            (tint((n % 97) as f32 / 97.0), if n.is_multiple_of(5) { 1.0 } else { 0.2 })
        }
    };
    (color, strength * level)
}

impl canvas::Program<Message> for Glow {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let u = unit_for(bounds.size());
        let mut f = Frame::new(renderer, bounds.size());
        draw_case(&mut f, u);
        for (i, k) in KEYS.iter().enumerate().filter(|(_, k)| !k.iso) {
            let r = cap_rect(k, u);
            let (light, s) = light_at(&self.light, i, k, self.t);
            if s > 0.0 {
                let halo = Path::rounded_rectangle(Point::new(r.x - 2.5, r.y - 2.5), Size::new(r.width + 5.0, r.height + 5.0), (0.12 * u + 2.5).into());
                f.fill(&halo, Color { a: 0.55 * s, ..light });
            }
            let base = if dark(k) { MOD } else { CAP };
            let m = 0.6 * s;
            let mix = |a: f32, b: f32| a + (b - a) * m;
            draw_cap(&mut f, r, u, Color::from_rgb(mix(base.r, light.r), mix(base.g, light.g), mix(base.b, light.b)));
        }
        vec![f.into_geometry()]
    }
}
