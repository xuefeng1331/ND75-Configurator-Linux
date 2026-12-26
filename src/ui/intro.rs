//! The loading screen's clock: the keyboard hangs in the dark as lines of light, its parts lock in as its memory is
//! really read, its lights come on, and it lies down exactly where the page draws it. `film` draws what's worked out here.

use std::time::Instant;

use iced::{Color, Point, Size, Vector};

use super::board::{self, light_at};
use super::desk::{Desk, room};
use super::style::SIGNAL;
use crate::proto::lighting::Lighting;
use crate::proto::{KEYS, PhysKey};

/// In seconds: the light comes up the cable, everything is read, the lights come on while it lies down, the app appears.
const LEAD: f32 = 0.40;
const READ: f32 = 1.35;
const LIGHTS: f32 = 0.95;
const CLEAR: f32 = 0.30;
/// What is read from the keyboard: its name, and two layers of nine packets.
pub const STEPS: usize = 19;

/// How much of the reading a part is on its way for, and how long it takes to turn from lines into the real thing.
const FLIGHT: f32 = 0.27;
const PRINT: f32 = 0.10;

/// The parts that aren't caps, after them in the list.
pub const CAPS: usize = 80;
pub const BOTTOM: usize = CAPS;
pub const PLATE: usize = CAPS + 1;
pub const TOP: usize = CAPS + 2;
pub const GLASS: usize = CAPS + 3;
pub const CABLE: usize = CAPS + 4;
pub const GUIDE: usize = CAPS + 5;
pub const PARTS: usize = CAPS + 6;

/// The shader's values: the desk's four, seven of its own, the openings in the case, and four for each part.
pub const VALUES: usize = 4 + 7 + 8 + 4 * PARTS;

pub fn caps() -> impl Iterator<Item = (usize, &'static PhysKey)> {
    KEYS.iter().enumerate().filter(|(_, k)| !k.iso)
}

/// When a cap lands, and when it's plastic, in parts of the whole reading: in the order of the keyboard's memory.
fn times(k: &PhysKey) -> (f32, f32) {
    let place = k.index() as f32 / 128.0;
    (0.38 + 0.24 * place, 0.66 + 0.34 * place)
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// A tube that catches: on, off, on.
fn catches(t: f32) -> f32 {
    match t {
        t if t < 0.0 => 0.0,
        t if t < 0.05 => 0.8,
        t if t < 0.10 => 0.1,
        t if t < 0.15 => 0.9,
        t if t < 0.19 => 0.3,
        t => 1.0 + 0.4 * (-(t - 0.19) / 0.14).exp(),
    }
}

/// Where the loading screen is.
#[derive(Debug, Clone, Copy, Default)]
pub struct Intro {
    last: Option<Instant>,
    /// Since it started.
    pub time: f32,
    /// How much of the keyboard is shown as read, 0 to 1. Never more than there is.
    pub read: f32,
    /// Since all of it was.
    after: f32,
    /// Since it turned out there is no keyboard to read.
    gone: f32,
    pub skip: bool,
}

impl Intro {
    /// One that has already played.
    pub fn over() -> Intro {
        Intro { after: LIGHTS + CLEAR, ..Default::default() }
    }

    /// Goes on to `now`. `read` is how much was really read, `known` whether it's all here, `here` whether there's a keyboard.
    pub fn step(&mut self, now: Instant, read: f32, known: bool, here: bool) {
        // A slow picture holds it up instead of being jumped over.
        let by = self.last.map_or(0.0, |l| now.saturating_duration_since(l).as_secs_f32().min(0.05));
        self.last = Some(now);
        self.time += by;
        if !here {
            self.gone += by;
            return;
        }
        if self.skip {
            self.read = self.read.max(read);
        } else if self.time > LEAD {
            self.read = self.read.max(read.min(self.read + by / READ));
        }
        if self.read >= 1.0 && known {
            self.after = if self.skip { self.after.max(LIGHTS) } else { self.after } + by;
        }
    }

    /// The page can be used.
    pub fn ready(&self) -> bool {
        self.after >= LIGHTS
    }
    pub fn done(&self) -> bool {
        self.after >= LIGHTS + CLEAR || self.gone >= CLEAR
    }
    /// It left because the keyboard was missing, so it starts over when there is one.
    pub fn cut_short(&self) -> bool {
        self.gone > 0.0
    }
    /// How strong its words are. They leave when the lights come on.
    pub fn words(&self) -> f32 {
        ((self.time - 0.1) / 0.25).clamp(0.0, 1.0) * (1.0 - (self.after / 0.2).min(1.0)) * (1.0 - (self.gone / 0.15).min(1.0))
    }
    fn fade(&self) -> f32 {
        1.0 - ease(((self.after - LIGHTS) / CLEAR).max(self.gone / CLEAR))
    }

    /// The view in a window of this size: from over the near left corner at first, and in the end straight down on the
    /// page's own keyboard.
    pub fn camera(&self, window: Size) -> Camera {
        let go = ease((self.after - 0.12) / (LIGHTS - 0.14));
        let drift = ease(self.time / 2.6);
        let (board, u) = super::board_in(window);
        let half = board::size_for(u);
        let rest = board + Vector::new(half.width / 2.0, half.height / 2.0);
        // It comes closer as the parts lock in and it needs less room.
        let near = (window.width / 19.6).min(window.height / 11.2) * (0.80 + 0.03 * drift + 0.15 * ease((self.read - 0.25) * 1.7));
        let at = |a: f32, b: f32| a + (b - a) * go;
        Camera {
            center: Point::new(at(window.width * 0.5, rest.x), at(window.height * 0.625, rest.y)),
            u: at(near, u),
            tilt: at(0.98 - 0.07 * drift, 0.0),
            yaw: at(-0.52 + 0.17 * drift, 0.0),
            near: at(0.030, 0.0),
            tilted: 1.0 - go,
        }
    }

    /// Everything the shader needs for one picture.
    pub fn values(&self, window: Size, scale: f32, light: &Lighting) -> Vec<[f32; 4]> {
        let c = self.camera(window);
        // The last cap is done with the last of the memory; from then on the clock runs by itself.
        let clock = self.read + self.after / READ;
        let u = room(window, scale, Desk { wide: false, board: 0.0 })[1][2];
        let spread = 0.74 + 0.26 * ease(self.time / 0.9);

        let mut parts = [[[0.0f32; 4]; 4]; PARTS];
        let mut set = |i: usize, lands: f32, ends: f32, to: [f32; 3], wire: f32, lamp: [f32; 4], center: [f32; 3]| -> f32 {
            let t = ((clock - lands) / FLIGHT + 1.0).clamp(0.0, 1.0);
            // Pulled in like by a magnet: slow at first, fastest at the end.
            let away = 1.0 - t * t * t;
            let n = i as f32;
            let sway = |speed: f32| away * (self.time * speed + n * 1.7).sin();
            let since = (clock - lands) * READ;
            let flash = if since >= 0.0 { (-since / 0.10).exp() } else { 0.0 };
            let lean = if i < CAPS { [0.16 * sway(1.3), 0.12 * sway(1.7)] } else { [0.0; 2] };
            parts[i] = [
                [to[0] * away * spread, to[1] * away * spread, to[2] * away * spread + 0.07 * sway(2.1), ((clock - ends) / PRINT + 1.0).clamp(0.0, 1.0)],
                lamp,
                [flash, wire, lean[0], lean[1]],
                [center[0], center[1], center[2], 0.0],
            ];
            1.0 - away
        };
        set(BOTTOM, 0.0, 0.16, [0.0; 3], 0.8, [0.0; 4], [0.0; 3]);
        set(PLATE, 0.22, 0.32, [0.0, 0.0, 1.5], 0.6, [0.0; 4], [0.0; 3]);
        set(TOP, 0.34, 0.44, [0.0, 0.0, 3.1], 1.0, [0.0; 4], [0.0; 3]);
        set(GLASS, 0.42, 0.52, [0.5, 0.0, 4.3], 1.0, [0.0; 4], [0.0; 3]);
        let (mut landed, mut lamps, mut all) = (0.0, [0.0; 3], 0.0);
        for (n, (i, k)) in caps().enumerate() {
            let (x, y) = (k.x + k.w / 2.0 - 8.0, k.y + 0.5 - 3.125);
            let (lands, ends) = times(k);
            let (color, s) = light_at(light, i, k, self.time);
            let s = s * catches(self.after - 0.06 - 0.010 * x.hypot(y));
            // Each hangs at a height of its own, so the cloud of caps has some depth.
            let high = 4.9 + 1.5 * ((n as f32 * 0.618).fract() - 0.5);
            landed += set(n, lands, ends, [0.13 * x, 0.16 * y, high], 0.55, [color.r, color.g, color.b, s], [x, y, 0.8]);
            for (sum, part) in lamps.iter_mut().zip([color.r, color.g, color.b]) {
                *sum += part * s;
            }
            all += s;
        }
        let landed = landed / CAPS as f32;
        parts[CABLE] = [[0.0; 4], [0.0; 4], [0.0, c.tilted * (1.0 - ease(self.after / 0.5)), 0.0, 0.0], [0.0; 4]];
        parts[GUIDE] = [[0.0; 4], [0.0; 4], [0.0, 0.5 * (1.0 - landed), 0.0, 0.0], [0.0; 4]];

        let lit = 0.10 + 0.30 * landed + 0.60 * ease(self.after / 0.6);
        let rgb = |c: Color, a: f32| [c.r, c.g, c.b, a];
        // Its own light, or the switches' blue when its lights are off.
        let glow = if all > 0.01 { Color::from_rgb(lamps[0] / all, lamps[1] / all, lamps[2] / all) } else { SIGNAL };
        let ring = if self.after > 0.0 { 0.55 * (-self.after / 0.42).exp() * c.tilted.max(0.25) } else { 0.0 };
        let mut values = room(window, scale, Desk { wide: false, board: 0.25 + 0.75 * landed }).to_vec();
        values.extend([
            [c.center.x, c.center.y, c.u, c.near],
            [c.tilt.cos(), c.tilt.sin(), c.yaw.cos(), c.yaw.sin()],
            [window.width, window.height, scale, self.time],
            [self.after, lit, self.fade(), c.tilted],
            rgb(glow, (all / CAPS as f32).min(1.0)),
            rgb(SIGNAL, 0.0),
            // How far the first light has come from the cable, and the ring that runs over the desk.
            [26.0 * (self.time / LEAD).powf(1.4), 3.0 + 34.0 * self.after, ring, 0.0],
        ]);
        values.extend(board::openings(u));
        values.extend(parts.into_iter().flatten());
        values
    }
}

/// Where the keyboard is looked at from. Places are in key units from its middle: right, near, up.
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    /// The keyboard's middle in the window, and a key unit's size there.
    center: Point,
    u: f32,
    tilt: f32,
    yaw: f32,
    /// How much bigger near things are.
    near: f32,
    tilted: f32,
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    impl Camera {
        /// What `place` in the shader does.
        fn see(&self, [x, y, z]: [f32; 3]) -> Point {
            let (a, b) = (x * self.yaw.cos() - y * self.yaw.sin(), x * self.yaw.sin() + y * self.yaw.cos());
            let (down, close) = (b * self.tilt.cos() - z * self.tilt.sin(), b * self.tilt.sin() + z * self.tilt.cos());
            let w = 1.0 - close * self.near;
            Point::new(self.center.x + a * self.u / w, self.center.y + down * self.u / w)
        }
    }

    /// Plays it with `read` telling how much is really read at a time, until it's done or `until` seconds.
    fn play(until: f32, read: impl Fn(f32) -> f32) -> Vec<Intro> {
        let (start, mut i, mut all) = (Instant::now(), Intro::default(), vec![]);
        for n in 0..(until * 60.0) as u32 {
            let t = n as f32 / 60.0;
            i.step(start + Duration::from_secs_f32(t), read(t), read(t) >= 1.0, true);
            all.push(i);
            if i.done() {
                break;
            }
        }
        all
    }

    #[test]
    fn it_never_shows_more_than_was_read() {
        for i in play(9.0, |t| (t / 6.0).min(1.0)) {
            assert!(i.read <= (i.time / 6.0).min(1.0) + 1e-4);
        }
        // A keyboard that stops answering holds it.
        assert!(play(9.0, |_| 0.5).iter().all(|i| i.read <= 0.5 && !i.ready()));
    }

    #[test]
    fn a_fast_keyboard_takes_three_seconds() {
        let all = play(9.0, |_| 1.0);
        assert!(all.last().unwrap().done());
        assert!((2.9..3.2).contains(&all.last().unwrap().time), "{}", all.last().unwrap().time);
    }

    #[test]
    fn a_cap_lands_after_its_packet_and_is_plastic_after_the_fn_layers() {
        for (_, k) in caps() {
            let packet = k.page as f32;
            let (lands, ends) = times(k);
            assert!(lands >= (2.0 + packet) / STEPS as f32, "{}", k.id);
            assert!(ends >= (11.0 + packet) / STEPS as f32, "{}", k.id);
            assert!(lands < ends - PRINT && ends <= 1.0, "{}", k.id);
        }
        assert_eq!(caps().count(), CAPS);
    }

    #[test]
    fn it_ends_exactly_on_the_drawn_keyboard() {
        for (w, h) in [(1240.0, 720.0), (1000.0, 620.0), (1920.0, 1060.0)] {
            let window = Size::new(w, h);
            let all = play(9.0, |_| 1.0);
            let camera = all.iter().find(|i| i.ready()).unwrap().camera(window);
            let (board, u) = super::super::board_in(window);
            let size = board::size_for(u);
            for (_, k) in caps() {
                let r = board::cap_rect(k, u);
                // Whatever its height, a corner lies on its pixel.
                let seen = camera.see([(r.x - size.width / 2.0) / u, (r.y - size.height / 2.0) / u, 0.9]);
                assert!((seen.x - board.x - r.x).abs() < 0.02 && (seen.y - board.y - r.y).abs() < 0.02, "{} {seen:?}", k.id);
            }
        }
    }

    #[test]
    fn at_the_end_every_part_is_in_place_and_solid() {
        let last = *play(9.0, |_| 1.0).iter().find(|i| i.ready()).unwrap();
        let v = last.values(Size::new(1240.0, 720.0), 1.0, &Lighting::default_for(0));
        assert_eq!(v.len(), VALUES);
        for p in v[VALUES - 4 * PARTS..].chunks(4).take(CABLE) {
            assert_eq!(p[0], [0.0, 0.0, 0.0, 1.0]);
        }
    }

    #[test]
    fn a_click_skips_it_once_everything_is_here() {
        let (start, mut i) = (Instant::now(), Intro { skip: true, ..Default::default() });
        i.step(start, 0.4, false, true);
        assert!(!i.ready());
        i.step(start + Duration::from_millis(16), 1.0, true, true);
        assert!(i.ready() && !i.done());
    }

    #[test]
    fn without_a_keyboard_it_leaves() {
        let (start, mut i) = (Instant::now(), Intro::default());
        for n in 0..30 {
            i.step(start + Duration::from_millis(16 * n), 0.0, false, false);
        }
        assert!(i.done() && !i.ready() && i.cut_short());
    }
}
