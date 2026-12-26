//! How the window moves: one set of durations and curves, and a wrapper that eases any widget.
//!
//! Only position, scale, opacity and colour ever move. Sizes don't, so nothing pushes its neighbours
//! around, and every movement can turn round halfway.

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use iced::advanced::widget::operation::{Focusable, Scrollable, scrollable::AbsoluteOffset};
use iced::advanced::widget::{Id, Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, overlay, renderer};
use iced::animation::{Easing, Float};
use iced::widget::{container, shader};
use iced::{Animation, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Transformation, Vector, mouse, touch, window};

use super::Message;
use super::desk::{Desk, Sheet};
use super::style::FOOT;

/// Feedback under the pointer.
const FAST: u64 = 100;
/// Leaving, and settling into a new place or colour.
const SOFT: u64 = 150;
/// Arriving.
const ENTER: u64 = 200;
/// Pointing something new out.
const SHOW: u64 = 300;
const FRAME: Duration = Duration::from_millis(16);
/// How far a page or a popup travels as it arrives.
const TRAVEL: f32 = 8.0;

/// The desktop's own "no animations" setting: with it, everything changes at once.
pub static STILL: LazyLock<bool> = LazyLock::new(|| {
    !cfg!(test)
        && std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
            .is_ok_and(|o| o.stdout.starts_with(b"false"))
});

fn timed<T: Clone + Copy + PartialEq + Float>(from: T, ms: u64, easing: Easing) -> Animation<T> {
    Animation::new(from).duration(Duration::from_millis(if *STILL { 0 } else { ms })).easing(easing)
}

pub fn quick<T: Clone + Copy + PartialEq + Float>(from: T) -> Animation<T> {
    timed(from, FAST, Easing::EaseOutCubic)
}

pub fn settling<T: Clone + Copy + PartialEq + Float>(from: T) -> Animation<T> {
    timed(from, SOFT, Easing::EaseOutCubic)
}

pub fn arriving<T: Clone + Copy + PartialEq + Float>(from: T) -> Animation<T> {
    timed(from, ENTER, Easing::EaseOutQuint)
}

/// Starts at one and fades to nothing.
pub fn flash(now: Instant) -> Animation<f32> {
    timed(1.0, SHOW, Easing::EaseOutCubic).go(0.0, now)
}

/// What lies over the page: how far in it is, and the last of it while it leaves.
pub struct Over<T> {
    shown: Animation<bool>,
    last: Option<T>,
}

impl<T: Clone> Over<T> {
    pub fn new() -> Over<T> {
        Over { shown: arriving(false), last: None }
    }

    /// Follows `open`, which the app sets and clears at once.
    pub fn follow(&mut self, open: &Option<T>, now: Instant) {
        turn(&mut self.shown, open.is_some(), now);
        if open.is_some() || !self.shown.is_animating(now) {
            self.last.clone_from(open);
        }
    }

    /// What to draw, and how far in it is.
    pub fn view(&self, now: Instant) -> Option<(&T, f32)> {
        self.last.as_ref().map(|l| (l, self.shown.interpolate(0.0, 1.0, now)))
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.shown.is_animating(now)
    }
}

/// What something fades in over.
#[derive(Clone, Copy)]
pub enum Ground {
    Flat(Color),
    Desk(Desk),
}

impl From<Color> for Ground {
    fn from(c: Color) -> Ground {
        Ground::Flat(c)
    }
}

impl From<Desk> for Ground {
    fn from(d: Desk) -> Ground {
        Ground::Desk(d)
    }
}

/// A key for `Eased::shows`.
pub fn key(of: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

/// Something that fades in when it first shows, and again when it becomes something else.
pub fn appear<'a>(what: impl Hash, content: impl Into<Element<'a, Message>>, ground: impl Into<Ground>) -> Eased<'a> {
    wrap(content).shows(key(what), 0, ground)
}

/// Shows or hides something: it arrives slowing down, and leaves sooner, speeding up.
pub fn turn(a: &mut Animation<bool>, on: bool, now: Instant) {
    if a.value() == on {
        return;
    }
    if !a.is_animating(now) {
        *a = if on { arriving(false) } else { timed(true, SOFT, Easing::EaseInCubic) };
    }
    a.go_mut(on, now);
}

/// How far along each of a widget's states is, 0 to 1. Its style reads this instead of on-or-off.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Look {
    pub hover: f32,
    pub press: f32,
    /// Chosen, switched on.
    pub on: f32,
    /// It can be used.
    pub live: f32,
    /// Being typed in.
    pub focus: f32,
}

pub type Feel = Rc<Cell<Look>>;

/// Which way the wheel moves what scrolls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wheel {
    Down,
    Across,
}

/// A list on its way to where the wheel sent it.
struct Roll {
    from: Vector,
    to: Vector,
    /// Where it was last put.
    set: Vector,
    along: Animation<bool>,
}

impl Roll {
    fn new(from: Vector, to: Vector, now: Instant) -> Roll {
        Roll { from, to, set: from, along: timed(false, ENTER, Easing::EaseOutCubic).go(true, now) }
    }

    /// In whole pixels, so the text stays sharp on the way.
    fn at(&self, now: Instant) -> Vector {
        let v = self.from + (self.to - self.from) * self.along.interpolate(0.0, 1.0, now);
        Vector::new(v.x.round(), v.y.round())
    }
}

/// Reads how far a list is scrolled, and scrolls it if told where to.
struct Place {
    at: Vector,
    to: Option<Vector>,
}

impl Operation for Place {
    /// Lists inside the list look after themselves.
    fn traverse(&mut self, _: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(&mut self, _: Option<&Id>, _: Rectangle, _: Rectangle, at: Vector, list: &mut dyn Scrollable) {
        self.at = at;
        if let Some(to) = self.to {
            list.scroll_to(AbsoluteOffset { x: Some(to.x), y: Some(to.y) });
        }
    }
}

/// Where `list` is scrolled to, before it is scrolled to `to`.
fn place(list: &mut Element<'_, Message>, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, to: Option<Vector>) -> Vector {
    let mut place = Place { at: Vector::ZERO, to };
    list.as_widget_mut().operate(tree, layout, renderer, &mut place);
    place.at
}

/// What a widget's states should be now.
#[derive(Clone, Copy, Default)]
struct Want {
    hover: bool,
    press: bool,
    on: bool,
    live: bool,
    focus: bool,
    /// Where it lies, if it should slide when that changes.
    y: Option<f32>,
    /// What it shows and its place in the order of pages, if it should fade when that changes.
    shows: Option<(u64, i32)>,
}

struct State {
    hover: Animation<bool>,
    press: Animation<bool>,
    on: Animation<bool>,
    live: Animation<bool>,
    focus: Animation<bool>,
    y: Option<f32>,
    /// How far it still is from its place.
    away: Animation<f32>,
    shows: Option<(u64, i32)>,
    enter: Animation<bool>,
    from: f32,
    roll: Option<Roll>,
    held: bool,
    now: Instant,
}

impl State {
    fn new(on: bool, live: bool) -> State {
        State {
            hover: quick(false),
            press: quick(false),
            on: settling(on),
            live: settling(live),
            focus: settling(false),
            y: None,
            away: settling(0.0),
            shows: None,
            enter: arriving(true),
            from: 0.0,
            roll: None,
            held: false,
            now: Instant::now(),
        }
    }

    /// Heads for `want`, each part from wherever it is. True while anything still moves.
    fn head_for(&mut self, want: Want, now: Instant) -> bool {
        self.now = now;
        for (a, to) in [(&mut self.hover, want.hover), (&mut self.press, want.press), (&mut self.on, want.on), (&mut self.live, want.live), (&mut self.focus, want.focus)] {
            if a.value() != to {
                a.go_mut(to, now);
            }
        }
        if let (Some(old), Some(y)) = (self.y, want.y)
            && old != y
        {
            self.away = settling(self.away() + old - y).go(0.0, now);
        }
        self.y = want.y;
        if let Some((key, place)) = want.shows
            && self.shows.map(|s| s.0) != Some(key)
        {
            // Pages further down the list come up from below.
            self.from = self.shows.map_or(0.0, |(_, was)| (place - was).signum() as f32 * TRAVEL);
            // One frame in already, so there is never an empty one.
            self.enter = arriving(false).go(true, now.checked_sub(FRAME).unwrap_or(now));
        }
        self.shows = want.shows;
        [&self.hover, &self.press, &self.on, &self.live, &self.focus, &self.enter].iter().any(|a| a.is_animating(now)) || self.away.is_animating(now)
    }

    fn look(&self) -> Look {
        let at = |a: &Animation<bool>| a.interpolate(0.0, 1.0, self.now);
        Look { hover: at(&self.hover), press: at(&self.press), on: at(&self.on), live: at(&self.live), focus: at(&self.focus) }
    }

    fn away(&self) -> f32 {
        self.away.interpolate_with(|v| v, self.now)
    }

    /// How much of it still hides behind the page's colour.
    fn hidden(&self) -> f32 {
        self.enter.interpolate(1.0, 0.0, self.now)
    }
}

/// A widget whose changes are eased.
pub struct Eased<'a> {
    content: Element<'a, Message>,
    feel: Feel,
    on: bool,
    live: bool,
    /// Only this much of the right edge counts as being under the pointer.
    lane: Option<f32>,
    sinks: bool,
    typed: bool,
    glides: bool,
    wheel: Option<Wheel>,
    shows: Option<(u64, i32, Ground)>,
    shift: Vector,
    scale: f32,
    /// The height that stays put while it scales: 0 top, 1 bottom.
    origin: f32,
    veil: Option<(Ground, f32)>,
    inert: bool,
    lifted: bool,
}

/// Eases what `make` builds; styles in it read the state they are given.
pub fn ease<'a>(make: impl FnOnce(Feel) -> Element<'a, Message>) -> Eased<'a> {
    ease_with(Feel::default(), make)
}

/// The same, for a state something else reads too.
pub fn ease_with<'a>(feel: Feel, make: impl FnOnce(Feel) -> Element<'a, Message>) -> Eased<'a> {
    Eased {
        content: make(feel.clone()),
        feel,
        on: false,
        live: true,
        lane: None,
        sinks: false,
        typed: false,
        glides: false,
        wheel: None,
        shows: None,
        shift: Vector::ZERO,
        scale: 1.0,
        origin: 0.5,
        veil: None,
        inert: false,
        lifted: false,
    }
}

pub fn wrap<'a>(content: impl Into<Element<'a, Message>>) -> Eased<'a> {
    ease(|_| content.into())
}

impl<'a> Eased<'a> {
    pub fn on(self, on: bool) -> Self {
        Eased { on, ..self }
    }

    pub fn live(self, live: bool) -> Self {
        Eased { live, ..self }
    }

    pub fn lane(self, width: f32) -> Self {
        Eased { lane: Some(width), ..self }
    }

    /// Goes down under a click, like a key.
    pub fn sinks(self) -> Self {
        Eased { sinks: true, ..self }
    }

    /// Follows whether something in it is being typed in.
    pub fn typed(self) -> Self {
        Eased { typed: true, ..self }
    }

    /// Slides when its place changes.
    pub fn glide(self) -> Self {
        Eased { glides: true, ..self }
    }

    /// Around a list: the wheel rolls it along instead of making it jump.
    pub fn rolls(self, wheel: Wheel) -> Self {
        Eased { wheel: Some(wheel), ..self }
    }

    /// Fades in over `ground` when it first shows and whenever `key` changes; if `place` changed
    /// too, it comes from that side.
    pub fn shows(self, key: u64, place: i32, ground: impl Into<Ground>) -> Self {
        Eased { shows: Some((key, place, ground.into())), ..self }
    }

    /// Drawn moved and scaled.
    pub fn placed(self, shift: Vector, scale: f32, origin: f32) -> Self {
        Eased { shift, scale, origin, ..self }
    }

    /// Covered by `ground`: 0 shows it, 1 hides it.
    fn veil(self, ground: Color, hidden: f32) -> Self {
        Eased { veil: Some((ground.into(), hidden)), ..self }
    }

    /// Drawn over its neighbours, later ones too.
    pub fn lifted(self, lifted: bool) -> Self {
        Eased { lifted, ..self }
    }

    /// On its way out: drawn, but no longer there for the pointer or the keyboard.
    pub fn inert(self, inert: bool) -> Self {
        Eased { inert, ..self }
    }
}

/// A box over the page, `p` of the way in: the box comes first, what's in it right behind.
/// It comes from the side it hangs on: `origin` 0 is its top, 1 its bottom.
pub fn popup<'a>(content: impl Into<Element<'a, Message>>, padding: f32, paint: fn(&Theme) -> container::Style, ground: Color, p: f32, origin: f32) -> Eased<'a> {
    let (outer, inner) = ((p * 2.0).min(1.0), (p * 2.0 - 1.0).max(0.0));
    let content = wrap(content).veil(ground, 1.0 - inner);
    let paint = move |t: &Theme| {
        let s = paint(t);
        let fade = |c: Color| Color { a: c.a * outer, ..c };
        container::Style {
            background: s.background.map(|b| b.scale_alpha(outer)),
            border: iced::Border { color: fade(s.border.color), ..s.border },
            shadow: iced::Shadow { color: fade(s.shadow.color), ..s.shadow },
            ..s
        }
    };
    let from = if origin == 0.0 { -TRAVEL } else { TRAVEL };
    wrap(container(content).padding(padding).style(paint)).placed(Vector::new(0.0, (1.0 - p) * from), 0.98 + 0.02 * p, origin)
}

/// Finds out whether a text field has the keyboard.
struct Typing(bool);

impl Operation for Typing {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }
}

impl Widget<Message, Theme, Renderer> for Eased<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(self.on, self.live))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        if !self.inert {
            self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        }
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let cursor = if self.inert { mouse::Cursor::Unavailable } else { cursor };
        let b = layout.bounds();
        let child = &mut tree.children[0];
        let list = &mut self.content;
        let roll = &mut tree.state.downcast_mut::<State>().roll;
        // A mouse wheel turns in steps. Touchpads send every pixel and need no help.
        let mut turn = None;
        if let (Some(wheel), Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x, y } })) = (self.wheel, event)
            && cursor.is_over(b)
        {
            // The list works out itself where the turn leads, from where the last one does.
            let at = place(list, child, layout, renderer, None);
            let to = roll.as_ref().map_or(at, |r| r.to);
            place(list, child, layout, renderer, Some(to));
            // Sideways lists follow the wheel with and without Shift, which swaps the two.
            let (x, y) = if wheel == Wheel::Across { (x + y, x + y) } else { (*x, *y) };
            turn = Some((at, to, Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x, y } })));
        }
        if let (Some(r), Event::Window(window::Event::RedrawRequested(now))) = (&mut *roll, event) {
            let going = r.along.is_animating(*now);
            if place(list, child, layout, renderer, None) == r.set {
                r.set = r.at(*now);
                place(list, child, layout, renderer, Some(r.set));
                if going {
                    shell.request_redraw();
                } else {
                    *roll = None;
                }
            } else {
                // Something else moved it: the bar, a touchpad, a new search.
                *roll = None;
            }
        }
        if !self.inert || matches!(event, Event::Window(_)) {
            let event = turn.as_ref().map_or(event, |t| &t.2);
            list.as_widget_mut().update(child, event, layout, cursor, renderer, clipboard, shell, viewport);
        }
        if let Some((at, to, _)) = turn {
            let next = place(list, child, layout, renderer, None);
            place(list, child, layout, renderer, Some(at));
            if next != to {
                *roll = Some(Roll::new(at, next, Instant::now()));
                shell.request_redraw();
            }
        }
        let zone = self.lane.map_or(b, |w| Rectangle { x: b.x + b.width - w, width: w, ..b });
        let over = self.live && cursor.is_over(zone);
        let s = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Touch(touch::Event::FingerPressed { .. }) => s.held = over,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => s.held = false,
            // A window being resized moves everything; nothing should trail behind.
            Event::Window(window::Event::Resized(_)) => s.y = None,
            _ => {}
        }
        let (hover, press) = (over || (s.held && self.lane.is_some()), s.held && self.live);
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let mut typing = Typing(false);
            if self.typed {
                self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, &mut typing);
            }
            let want = Want { hover, press, on: self.on, live: self.live, focus: typing.0, y: self.glides.then_some(b.y), shows: self.shows.map(|(key, place, _)| (key, place)) };
            if s.head_for(want, *now) {
                shell.request_redraw();
            }
        } else if s.hover.value() != hover || s.press.value() != press {
            shell.request_redraw();
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let s = tree.state.downcast_ref::<State>();
        let look = s.look();
        self.feel.set(look);
        let veil = self.veil.or(self.shows.map(|(_, _, ground)| (ground, s.hidden()))).filter(|v| v.1 > 0.0);
        if veil.is_some_and(|v| v.1 >= 1.0) {
            return;
        }
        let b = layout.bounds();
        let cursor = if self.inert { mouse::Cursor::Unavailable } else { cursor };
        let scale = self.scale;
        let sunk = if self.sinks { FOOT * look.press } else { 0.0 };
        let shift = self.shift + Vector::new(0.0, s.away() + s.from * s.hidden() + sunk);
        let paint = |r: &mut Renderer| self.content.as_widget().draw(&tree.children[0], r, theme, style, layout, cursor, viewport);
        if self.lifted {
            return renderer.with_layer(*viewport, |r| r.with_translation(shift, paint));
        }
        if scale == 1.0 && shift == Vector::ZERO {
            paint(renderer);
        } else {
            let still = Vector::new(b.x + b.width / 2.0, b.y + b.height * self.origin);
            let to = still * (1.0 - scale) + shift;
            renderer.with_transformation(Transformation::translate(to.x, to.y) * Transformation::scale(scale), paint);
        }
        // The veil stays put, so it never reaches over what lies beside it.
        if let Some((ground, hidden)) = veil {
            renderer.with_layer(b, |r| match ground {
                Ground::Flat(c) => r.fill_quad(renderer::Quad { bounds: b, ..Default::default() }, Color { a: hidden, ..c }),
                Ground::Desk(desk) => {
                    let sheet: Element<Message> = shader(Sheet { desk, alpha: hidden }).width(Length::Fill).height(Length::Fill).into();
                    let place = layout::Node::new(b.size()).move_to(b.position());
                    sheet.as_widget().draw(&Tree::new(&sheet), r, theme, style, Layout::new(&place), cursor, viewport);
                }
            });
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if self.inert { mouse::Interaction::default() } else { self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer) }
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a> From<Eased<'a>> for Element<'a, Message> {
    fn from(e: Eased<'a>) -> Self {
        Element::new(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    #[test]
    fn hover_eases_in_and_turns_round_without_a_jump() {
        let t0 = Instant::now();
        let mut s = State::new(false, true);
        let (over, off) = (Want { hover: true, live: true, ..Default::default() }, Want { live: true, ..Default::default() });
        assert!(s.head_for(over, t0));
        assert_eq!(s.look().hover, 0.0);
        s.head_for(over, at(t0, 40));
        let halfway = s.look().hover;
        assert!(halfway > 0.1 && halfway < 0.95, "{halfway}");
        // The pointer leaves early: it goes back from where it is.
        s.head_for(off, at(t0, 40));
        assert!((s.look().hover - halfway).abs() < 0.01);
        assert!(!s.head_for(off, at(t0, 400)));
        assert_eq!(s.look().hover, 0.0);
    }

    #[test]
    fn what_starts_on_is_not_animated_on() {
        let mut s = State::new(true, true);
        assert!(!s.head_for(Want { on: true, live: true, ..Default::default() }, Instant::now()));
        assert_eq!((s.look().on, s.look().live), (1.0, 1.0));
    }

    #[test]
    fn a_new_place_is_reached_from_the_old_one() {
        let t0 = Instant::now();
        let mut s = State::new(false, true);
        let place = |y| Want { live: true, y: Some(y), ..Default::default() };
        assert!(!s.head_for(place(100.0), t0), "the first place is no move");
        assert!(s.head_for(place(136.0), t0));
        assert_eq!(s.away(), -36.0); // still drawn where it was
        s.head_for(place(136.0), at(t0, 50));
        let left = s.away();
        assert!(left < 0.0 && left > -36.0);
        // Moved again on the way: no jump either.
        s.head_for(place(172.0), at(t0, 50));
        assert!((s.away() - (left - 36.0)).abs() < 0.01);
        assert!(!s.head_for(place(172.0), at(t0, 400)));
        assert_eq!(s.away(), 0.0);
    }

    #[test]
    fn pages_come_from_the_side_they_are_listed_on() {
        let t0 = Instant::now();
        let mut s = State::new(false, true);
        let page = |n: u64| Want { live: true, shows: Some((n, n as i32)), ..Default::default() };
        s.head_for(page(1), t0);
        assert!(s.from == 0.0 && s.hidden() > 0.5 && s.hidden() < 1.0, "no empty first frame");
        s.head_for(page(3), at(t0, 500));
        assert!(s.from == TRAVEL && s.hidden() > 0.5);
        s.head_for(page(0), at(t0, 1000));
        assert_eq!(s.from, -TRAVEL);
        assert!(!s.head_for(page(0), at(t0, 1500)));
        assert_eq!(s.hidden(), 0.0);
    }

    #[test]
    fn what_closes_is_drawn_until_it_has_left() {
        let t0 = Instant::now();
        let mut o = Over::new();
        o.follow(&Some("a"), t0);
        assert_eq!(o.view(t0), Some((&"a", 0.0)));
        o.follow(&None, at(t0, 300));
        assert_eq!(o.view(at(t0, 300)), Some((&"a", 1.0)));
        o.follow(&None, at(t0, 400));
        assert!(o.moving(at(t0, 400)) && o.view(at(t0, 400)).is_some());
        o.follow(&None, at(t0, 460));
        assert_eq!(o.view(at(t0, 460)), None);
    }

    #[test]
    fn leaving_is_quicker_than_arriving_and_both_can_turn_round() {
        let t0 = Instant::now();
        let mut a = arriving(false);
        turn(&mut a, true, t0);
        assert!(a.is_animating(at(t0, 190)) && !a.is_animating(at(t0, 210)));
        turn(&mut a, false, at(t0, 300));
        assert!(a.is_animating(at(t0, 440)) && !a.is_animating(at(t0, 460)));
        let mut b = arriving(false);
        turn(&mut b, true, t0);
        let mid = b.interpolate(0.0, 1.0, at(t0, 30));
        turn(&mut b, false, at(t0, 30));
        assert!((b.interpolate(0.0, 1.0, at(t0, 30)) - mid).abs() < 0.01);
    }

    #[test]
    fn a_turned_list_rolls_to_its_place_in_whole_pixels_and_never_back() {
        let t0 = Instant::now();
        let r = Roll::new(Vector::new(0.0, 10.0), Vector::new(0.0, 70.0), t0);
        let ys: Vec<f32> = (0..=ENTER).step_by(10).map(|ms| r.at(at(t0, ms)).y).collect();
        assert_eq!((ys[0], ys[ys.len() - 1]), (10.0, 70.0));
        assert!(ys.windows(2).all(|w| w[0] <= w[1]) && ys.iter().all(|y| y.fract() == 0.0), "{ys:?}");
        assert!(ys[5] > 40.0, "most of the way comes first: {ys:?}");
    }
}
