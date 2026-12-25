//! The keyboard drawing: case, two-tone caps, legends, selection ring, unsaved-change dots.

use std::rc::Rc;
use std::time::Instant;

use iced::widget::canvas::{self, Frame, Path, Stroke, gradient::Linear};
use iced::{Animation, Color, Event, Point, Rectangle, Renderer, Size, Theme, keyboard, mouse, window};

use super::Message;
use super::motion::{quick, settling};
use super::color::{dim, mix, shade};
use super::style::*;
use crate::proto::codes::label;
use crate::proto::lighting::{EFFECTS, Lighting, OFF};
use crate::proto::{Action, KEYS, Layer, LayerId, PhysKey};

/// Plate size in key units, and the case border around it.
const PLATE: Size = Size::new(16.0, 6.25);
const RIM: f32 = 0.32;

/// The case border in whole pixels, so every cap's edge falls on one.
fn rim(u: f32) -> f32 {
    (RIM * u).round()
}

/// The drawing's size for a key unit of `u` pixels.
pub fn size_for(u: f32) -> Size {
    Size::new((PLATE.width * u).round() + 2.0 * rim(u), (PLATE.height * u).round() + 2.0 * rim(u))
}

/// The biggest key unit that fits `space`, in steps that keep caps of one kind the same size.
pub fn unit_for(space: Size) -> f32 {
    let mut u = ((space.width / PLATE.width).min(space.height / PLATE.height) / 2.0).floor() * 2.0;
    while u > 2.0 && (size_for(u).width > space.width || size_for(u).height > space.height) {
        u -= 2.0;
    }
    u.max(2.0)
}

/// One layer as the board shows it.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    pub layer: &'a Layer,
    pub id: LayerId,
    /// What the keyboard holds; keys that differ get an amber dot.
    pub baseline: &'a Layer,
}

pub struct Board<'a> {
    pub side: Side<'a>,
    /// The layer it is fading from, and how much of that still shows.
    pub leaving: Option<(Side<'a>, f32)>,
    pub selected: &'a [usize],
    pub macro_names: Rc<[String]>,
    /// How far the caps have come up out of the blank board.
    pub wake: f32,
    /// The key unit, in pixels.
    pub u: f32,
}

/// How far along one key's states are.
struct KeyFeel {
    hover: Animation<bool>,
    down: Animation<bool>,
    picked: Animation<bool>,
    changed: Animation<bool>,
}

pub struct Feel {
    mods: keyboard::Modifiers,
    keys: Vec<KeyFeel>,
    over: Option<usize>,
    down: Option<usize>,
    now: Instant,
}

impl Default for Feel {
    fn default() -> Self {
        let key = || KeyFeel { hover: quick(false), down: quick(false), picked: settling(false), changed: settling(false) };
        Feel { mods: Default::default(), keys: KEYS.iter().map(|_| key()).collect(), over: None, down: None, now: Instant::now() }
    }
}

/// Black caps on the Jet Black ND75: everything but letters, numbers, punctuation, space, F1–F4 and F9–F12.
fn dark(k: &PhysKey) -> bool {
    !matches!(k.default, Action::Key { mods: 0, usage: 0x04..=0x27 | 0x2C..=0x38 | 0x3A..=0x3D | 0x42..=0x45 })
}

fn cap_rect(k: &PhysKey, u: f32) -> Rectangle {
    Rectangle::new(Point::new(rim(u) + (k.x * u).round() + 2.0, rim(u) + (k.y * u).round() + 2.0), Size::new((k.w * u).round() - 4.0, u - 4.0))
}

/// The black case, its lit edge and the little screen.
fn draw_case(f: &mut Frame, u: f32) {
    let case = size_for(u);
    let shell = Path::rounded_rectangle(Point::new(0.5, 0.5), Size::new(case.width - 1.0, case.height - 1.0), (RIM * u).into());
    f.fill(&shell, Linear::new(Point::ORIGIN, Point::new(0.0, case.height)).add_stop(0.0, shade(CASE, 0.025)).add_stop(1.0, shade(CASE, -0.01)));
    // The well the switches sit in.
    let edge = rim(u) - (0.11 * u).round();
    let plate = Path::rounded_rectangle(Point::new(edge, edge), Size::new(case.width - 2.0 * edge, case.height - 2.0 * edge), (0.14 * u).into());
    f.fill(&plate, shade(CASE, -0.06));
    // The anodised edge catches a little light, so the black case still reads on the dark window.
    f.stroke(&shell, Stroke::default().with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.10)).with_width(1.0));
    let screen = Path::rounded_rectangle(Point::new(rim(u) + (15.0 * u).round() + 2.5, rim(u) + (3.5 * u).round() + 0.5), Size::new(u - 5.0, (1.5 * u).round() - 1.0), (0.08 * u).into());
    f.fill(&screen, BEZEL);
    f.stroke(&screen, Stroke::default().with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.06)).with_width(1.0));
}

/// The light a switch throws on the plate around its cap: it fades with distance, and neighbours add up.
fn draw_glow(f: &mut Frame, r: Rectangle, u: f32, light: Color, strength: f32) {
    for (reach, alpha) in [(0.28, 0.07), (0.20, 0.10), (0.13, 0.16), (0.07, 0.30), (0.03, 0.45)] {
        let g = reach * u;
        let halo = Path::rounded_rectangle(Point::new(r.x - g, r.y - g), Size::new(r.width + 2.0 * g, r.height + 2.0 * g), (CORNER * u + g).into());
        f.fill(&halo, Color { a: alpha * strength, ..light });
    }
}

/// Corner radius of a cap, in key units.
const CORNER: f32 = 0.09;

/// One keycap from above: sides falling away to the bottom edge, and a shallow dished top.
/// `side` and `top` are the colours of those two parts, so light can catch them differently.
fn draw_cap(f: &mut Frame, r: Rectangle, u: f32, side: Color, top: Color) {
    let corner = (CORNER * u).into();
    f.fill(&Path::rounded_rectangle(Point::new(r.x, r.y + 1.0), r.size(), corner), Color::from_rgba(0.0, 0.0, 0.0, 0.35));
    let down = |from: f32, to: f32| Linear::new(Point::new(0.0, from), Point::new(0.0, to));
    f.fill(&Path::rounded_rectangle(r.position(), r.size(), corner), down(r.y, r.y + r.height).add_stop(0.0, dim(side, 0.93)).add_stop(1.0, dim(side, 0.78)));
    let (side, top_edge, foot) = ((0.085 * u).round(), (0.045 * u).round(), (0.145 * u).round());
    let face = Rectangle::new(Point::new(r.x + side, r.y + top_edge), Size::new(r.width - 2.0 * side, r.height - top_edge - foot));
    f.fill(&Path::rounded_rectangle(face.position(), face.size(), (0.075 * u).into()), down(face.y, face.y + face.height).add_stop(0.0, shade(top, -0.02)).add_stop(1.0, shade(top, 0.012)));
    // Along the inside of the edge, so the line fills one row of pixels.
    let edge = Path::rounded_rectangle(Point::new(face.x + 0.5, face.y + 0.5), Size::new(face.width - 1.0, face.height - 1.0), (0.075 * u - 0.5).into());
    f.stroke(&edge, Stroke::default().with_color(Color { a: 0.55, ..shade(top, 0.06) }).with_width(1.0));
}

/// A legend in the cap's top left corner.
fn draw_legend(f: &mut Frame, r: Rectangle, u: f32, content: String, color: Color) {
    f.fill_text(canvas::Text {
        content,
        position: Point::new(r.x + (0.17 * u).round(), r.y + (0.12 * u).round()),
        max_width: r.width - 0.2 * u,
        color,
        size: (0.25 * u).round().into(),
        line_height: iced::widget::text::LineHeight::Relative(1.1),
        font: CAP_FONT,
        ..Default::default()
    });
}

impl Board<'_> {
    fn key_at(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let p = cursor.position_in(bounds)?;
        KEYS.iter().position(|k| k.changeable() && cap_rect(k, self.u).contains(p))
    }

    /// What a key's legend says now, and whether that differs from what's printed on it.
    pub fn legend(&self, k: &PhysKey) -> (String, bool) {
        self.legend_on(self.side, k)
    }

    fn legend_on(&self, side: Side, k: &PhysKey) -> (String, bool) {
        let a = side.layer.0[k.index()];
        if a == Action::Default || a == k.default {
            let printed = if side.id == LayerId::Fn { k.fn_legend } else { k.legend };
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

    fn changed(&self, k: &PhysKey) -> bool {
        self.side.layer.0[k.index()] != self.side.baseline.0[k.index()]
    }
}

impl canvas::Program<Message> for Board<'_> {
    type State = Feel;

    fn update(&self, feel: &mut Feel, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let over = self.key_at(bounds, cursor);
        let moved = std::mem::replace(&mut feel.over, over) != over;
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => feel.mods = *m,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                feel.down = over;
                return Some(canvas::Action::publish(Message::KeyClicked { key: over?, add: feel.mods.shift() }).and_capture());
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if feel.down.take().is_some() => return Some(canvas::Action::request_redraw()),
            Event::Window(window::Event::RedrawRequested(now)) => {
                feel.now = *now;
                let mut moving = false;
                for (i, (key, k)) in feel.keys.iter_mut().zip(KEYS.iter()).enumerate() {
                    for (a, to) in [(&mut key.hover, over == Some(i)), (&mut key.down, feel.down == Some(i)), (&mut key.picked, self.selected.contains(&i)), (&mut key.changed, self.changed(k))] {
                        a.go_mut(to, *now);
                        moving |= a.is_animating(*now);
                    }
                }
                return moving.then(canvas::Action::request_redraw);
            }
            _ => {}
        }
        moved.then(canvas::Action::request_redraw)
    }

    fn draw(&self, feel: &Feel, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let u = self.u;
        let mut f = Frame::new(renderer, bounds.size());
        draw_case(&mut f, u);
        let at = |a: &Animation<bool>| a.interpolate(0.0, 1.0, feel.now);
        let wake = self.wake;
        for (k, key) in KEYS.iter().zip(&feel.keys).filter(|(k, _)| !k.iso) {
            let (hover, down, picked) = (at(&key.hover), at(&key.down), at(&key.picked));
            let still = cap_rect(k, u);
            if picked > 0.0 {
                // The ring opens out from under the cap.
                let grow = 3.0 * picked;
                let ring = Path::rounded_rectangle(Point::new(still.x - grow, still.y - grow), Size::new(still.width + 2.0 * grow, still.height + 2.0 * grow), (CORNER * u + grow).into());
                f.stroke(&ring, Stroke::default().with_color(Color { a: picked, ..SIGNAL }).with_width(2.0));
            }
            // A cap comes up a little to meet the pointer, and goes down under a click.
            let r = Rectangle { y: still.y - hover * (1.0 - down) + down, ..still };
            let plastic = if dark(k) { shade(MOD, 0.045 * hover) } else { shade(CAP, 0.025 * hover) };
            let cap = mix(PANEL, plastic, wake);
            draw_cap(&mut f, r, u, cap, cap);

            let ink = |new: bool| match (new, dark(k)) {
                (true, true) => NEW_ON_MOD,
                (true, false) => NEW_ON_CAP,
                (false, true) => MOD_INK,
                (false, false) => INK,
            };
            let (now, new) = self.legend(k);
            // Only the legends that differ between the layers fade over; the rest hold still.
            match self.leaving.map(|(side, left)| (self.legend_on(side, k), left)).filter(|(was, _)| *was != (now.clone(), new)) {
                Some(((was, was_new), left)) => {
                    draw_legend(&mut f, r, u, was, Color { a: left * wake, ..ink(was_new) });
                    draw_legend(&mut f, r, u, now, Color { a: (1.0 - left) * wake, ..ink(new) });
                }
                None => draw_legend(&mut f, r, u, now, Color { a: wake, ..ink(new) }),
            }
            let changed = at(&key.changed);
            if changed > 0.0 {
                let dot = Path::circle(Point::new(r.x + r.width - 0.185 * u, r.y + 0.185 * u), 0.065 * u * changed);
                f.fill(&dot, AMBER);
                f.stroke(&dot, Stroke::default().with_color(Color { a: changed, ..INK }).with_width(1.5));
            }
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, _: &Feel, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.key_at(bounds, cursor).is_some() { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

/// The board while its keys are being read: the shapes, with nothing on them yet.
pub struct Blank {
    pub u: f32,
}

impl canvas::Program<Message> for Blank {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let u = self.u;
        let mut f = Frame::new(renderer, bounds.size());
        draw_case(&mut f, u);
        for k in KEYS.iter().filter(|k| !k.iso) {
            let r = cap_rect(k, u);
            f.fill(&Path::rounded_rectangle(r.position(), r.size(), (CORNER * u).into()), PANEL);
        }
        vec![f.into_geometry()]
    }
}

/// Whether the preview of this light moves by itself.
pub fn moves(l: &Lighting) -> bool {
    !matches!(l.effect, 0 | OFF) && l.brightness > 0
}

/// A rough animated preview of a lighting effect: not the firmware's exact pattern.
pub struct Glow {
    pub light: Lighting,
    /// The effect it is fading from, and how much of that still shows.
    pub leaving: Option<(Lighting, f32)>,
    pub u: f32,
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

impl Glow {
    fn light_on(&self, i: usize, k: &PhysKey) -> (Color, f32) {
        let (color, s) = light_at(&self.light, i, k, self.t);
        let Some((was, left)) = self.leaving else { return (color, s) };
        let (from, was_s) = light_at(&was, i, k, self.t);
        let total = was_s * left + s * (1.0 - left);
        // Each effect counts for as much light as it still gives.
        let share = if total > 0.0 { s * (1.0 - left) / total } else { 1.0 };
        (mix(from, color, share), total)
    }
}

impl canvas::Program<Message> for Glow {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let u = self.u;
        let mut f = Frame::new(renderer, bounds.size());
        draw_case(&mut f, u);
        let lit: Vec<_> = KEYS.iter().enumerate().filter(|(_, k)| !k.iso).map(|(i, k)| (k, cap_rect(k, u), self.light_on(i, k))).collect();
        // All the light first: it lies on the plate, under every cap.
        for (_, r, (light, s)) in lit.iter().filter(|(_, _, (_, s))| *s > 0.0) {
            draw_glow(&mut f, *r, u, *light, *s);
        }
        for (k, r, (light, s)) in lit {
            let (cap, ink) = if dark(k) { (MOD, MOD_INK) } else { (CAP, INK) };
            // The caps are solid plastic: their sides catch the light, their tops hardly do.
            draw_cap(&mut f, r, u, mix(cap, light, 0.38 * s), mix(cap, light, 0.05 * s));
            draw_legend(&mut f, r, u, k.legend.to_string(), ink);
        }
        vec![f.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cap_lies_on_whole_pixels_at_any_size() {
        for w in 300..1400 {
            let space = Size::new(w as f32, 500.0);
            let u = unit_for(space);
            let size = size_for(u);
            assert!(size.width <= space.width && size.height <= space.height, "{w}");
            for k in KEYS.iter() {
                let r = cap_rect(k, u);
                assert!([r.x, r.y, r.width, r.height].iter().all(|v| v.fract() == 0.0), "{} at {u}", k.id);
            }
        }
    }
}
