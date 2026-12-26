//! Colours, type, sizes and widget styles. Styles read how far along each state is, so they fade between looks.

use iced::font::{Family, Weight};
use iced::widget::{Text, button, canvas, column, container, row, scrollable, slider, space, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Fill, Font, Length, Padding, Pixels, Theme};

use super::Message;
use super::color::{dim, mix};
use super::motion::{self, Eased, Feel, Look, Wheel};

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

// The window is the keyboard's own case. Everything is taken from photos of the Jet Black ND75: matte black
// metal, warm-white caps with dark letters, black caps with white ones.
/// Inside every opening: under the page, in fields and lists.
pub const DESK: Color = hex(0x141415);
/// The case itself.
pub const BAR: Color = hex(0x1F1F20);
pub const PANEL: Color = hex(0x252526);
/// One step above PANEL, for what lies over the page.
pub const RAISED: Color = hex(0x2B2B2C);
pub const LINE: Color = hex(0x39393A);
/// The drawn keyboard: its case, the openings in it, its caps and what's printed on them.
pub const CASE: Color = hex(0x1D1D1E);
pub const WELL: Color = hex(0x0B0B0C);
pub const CAP: Color = hex(0xE9E8E4);
pub const MOD: Color = hex(0x2D2D2F);
pub const INK: Color = hex(0x1B1B1C);
pub const MOD_INK: Color = hex(0xE6E6E3);
/// A cap whose key isn't known yet.
pub const BLANK: Color = hex(0x1C1C1D);
/// The little screen right of Enter.
pub const BEZEL: Color = hex(0x08080A);
pub const TEXT: Color = hex(0xECEBE7);
pub const MUTED: Color = hex(0xA19F9A);
/// The one colour of its own: the Blue Lotus switches under the caps.
pub const SIGNAL: Color = hex(0x8DBDEB);
pub const AMBER: Color = hex(0xE6B450);
pub const GOOD: Color = hex(0x5FCB8C);
pub const DANGER: Color = hex(0xE5735F);
pub const ON_DANGER: Color = hex(0x2A0F0A);
pub const SEG_ON: Color = hex(0x434345);
/// The chosen row in a list: see-through, so it stands out as much on any panel.
pub const HERE: Color = Color { a: 0.16, ..SIGNAL };
/// The scrollbar, and the scrollbar under the pointer.
pub const THUMB: Color = hex(0x58585A);
pub const THUMB_ON: Color = hex(0x858587);
/// A changed legend, on a light cap and on a dark one.
pub const NEW_ON_CAP: Color = hex(0x175A9C);
pub const NEW_ON_MOD: Color = SIGNAL;

pub const FONTS: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/Barlow-Regular.ttf"),
    include_bytes!("../../assets/fonts/Barlow-Medium.ttf"),
    include_bytes!("../../assets/fonts/Barlow-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/BarlowSemiCondensed-SemiBold.ttf"),
];

const fn barlow(weight: Weight) -> Font {
    Font { family: Family::Name("Barlow"), weight, ..Font::DEFAULT }
}
pub const BODY: Font = barlow(Weight::Normal);
pub const MEDIUM: Font = barlow(Weight::Medium);
pub const SEMIBOLD: Font = barlow(Weight::Semibold);
pub const CAP_FONT: Font = Font { family: Family::Name("Barlow Semi Condensed"), weight: Weight::Semibold, ..Font::DEFAULT };

/// The top and bottom bars, and every control in them and elsewhere: 8 px clear above and below.
pub const BAR_HEIGHT: f32 = 48.0;
pub const CONTROL: f32 = 32.0;
/// From the window's edge to what lines up along it. The left edge is the page links' first letter.
pub const LEFT: f32 = 20.0;
pub const RIGHT: f32 = 16.0;

/// Text in one of the five sizes. Lines are whole pixels tall, so what's around them stays sharp.
pub fn t<'a>(s: impl text::IntoFragment<'a>, size: u16) -> Text<'a> {
    text(s).size(size as f32).line_height(Pixels(line(size)))
}

fn line(size: u16) -> f32 {
    match size {
        12 => 16.0,
        13 | 14 => 20.0,
        16 => 24.0,
        20 => 28.0,
        _ => unreachable!("not one of the sizes"),
    }
}

/// The small grey name over a group of controls.
pub fn caption<'a>(name: &'a str) -> Text<'a> {
    t(name, 13).color(MUTED)
}

/// Quiet words in a row with others: the same size, so they stand on the same line.
pub fn quiet<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    t(s, 14).color(MUTED)
}

/// A mark beside text: level with the letters, which sit a pixel under the middle of their line.
pub fn level<'a>(mark: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(mark).padding(Padding { top: 2.0, ..Padding::ZERO }).into()
}

/// Keeps the last two words together, so no paragraph ends in a line with a single word.
pub fn glue(s: &str) -> String {
    match s.trim_end().rsplit_once(' ') {
        Some((most, last)) => format!("{most}\u{a0}{last}"),
        None => s.to_string(),
    }
}

/// A sentence of help text.
pub fn prose<'a>(s: &str) -> Text<'a> {
    t(glue(s), 14).color(MUTED)
}

/// The scrollbar's lane is the panel's whole right margin, and all of it grabs; a slim bar shows in its middle.
const LANE: f32 = RIGHT;
const SLIM: f32 = 4.0;

fn scrollbar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new().width(LANE).scroller_width(LANE)
}

/// Content that scrolls. Its lane is always kept free, so nothing moves when the bar appears.
pub fn scroll<'a>(id: &'static str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let content = container(content).width(Fill).padding(Padding { right: LANE, ..Padding::ZERO });
    motion::ease(|feel| scrollable(content).id(id).height(Fill).direction(scrollable::Direction::Vertical(scrollbar())).style(rails(feel)).into()).lane(LANE).rolls(Wheel::Down).into()
}

/// The same, sideways.
pub fn scroll_across<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let content = container(content).padding(Padding { bottom: LANE, ..Padding::ZERO });
    motion::ease(|feel| scrollable(content).direction(scrollable::Direction::Horizontal(scrollbar())).style(rails(feel)).into()).rolls(Wheel::Across).into()
}

/// What stands in the lane when everything already fits: the same bar, greyed out.
pub fn idle_lane<'a>() -> Element<'a, Message> {
    let bar = container(space()).width(SLIM).height(Fill).style(|_| pill(LINE, SLIM / 2.0));
    container(bar).width(LANE).center_x(LANE).into()
}

fn rails(feel: Feel) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let look = feel.get();
        // A see-through border narrows the bar that shows without narrowing what grabs.
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: mix(mix(THUMB, THUMB_ON, look.hover), SIGNAL, look.press).into(),
                border: Border { color: Color::TRANSPARENT, width: (LANE - SLIM) / 2.0, radius: (LANE / 2.0).into() },
            },
        };
        scrollable::Style { vertical_rail: rail, horizontal_rail: rail, ..scrollable::default(theme, status) }
    }
}

pub fn theme() -> Theme {
    Theme::custom(
        "ND75",
        iced::theme::Palette { background: DESK, text: TEXT, primary: SIGNAL, success: GOOD, warning: AMBER, danger: DANGER },
    )
}

pub fn fill(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(color.into()), ..Default::default() }
}

pub fn pill(color: Color, radius: f32) -> container::Style {
    container::Style { background: Some(color.into()), border: Border { radius: radius.into(), ..Default::default() }, ..Default::default() }
}

/// A small round light.
pub fn dot<'a>(color: Color) -> Element<'a, Message> {
    container(space().width(8).height(8)).style(move |_| pill(color, 4.0)).into()
}

/// A raised box with a hairline border.
pub fn card(_: &Theme) -> container::Style {
    container::Style { border: Border { color: LINE, width: 1.0, radius: 8.0.into() }, ..pill(PANEL, 8.0) }
}

pub fn well(_: &Theme) -> container::Style {
    container::Style { border: Border { color: LINE, width: 1.0, radius: 8.0.into() }, ..pill(DESK, 8.0) }
}

fn shadow(alpha: f32, y: f32) -> iced::Shadow {
    iced::Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, alpha), offset: iced::Vector::new(0.0, y), blur_radius: y * 3.0 }
}

/// A box lying above the page: messages and the key picker.
pub fn raised(_: &Theme) -> container::Style {
    container::Style { border: Border { color: SEG_ON, width: 1.0, radius: 8.0.into() }, shadow: shadow(0.4, 6.0), ..pill(RAISED, 8.0) }
}

/// A row picked up to be moved: solid, so what it passes over doesn't show through.
pub fn lifted(_: &Theme) -> container::Style {
    container::Style { shadow: shadow(0.4, 4.0), ..pill(mix(PANEL, SIGNAL, HERE.a), 6.0) }
}

/// The confirmation dialog's box.
pub fn dialog(_: &Theme) -> container::Style {
    container::Style { border: Border { color: LINE, width: 1.0, radius: 12.0.into() }, shadow: shadow(0.5, 10.0), ..pill(PANEL, 12.0) }
}

/// Part of the way from one colour to another, see-through ones included.
pub fn blend(from: Color, to: Color, k: f32) -> Color {
    // Clear has no colour of its own to pass through.
    let (a, b) = (if from.a == 0.0 { to } else { from }, if to.a == 0.0 { from } else { to });
    Color { a: from.a + (to.a - from.a) * k, ..mix(a, b, k) }
}

/// A colour with the light a hover and a press lay over it.
fn lit(base: Color, look: &Look) -> Color {
    let by = (0.06 * look.hover + 0.06 * look.press) * look.live;
    let a = by + base.a * (1.0 - by);
    if a == 0.0 {
        return base;
    }
    let over = |c: f32| (by + c * base.a * (1.0 - by)) / a;
    Color::from_rgba(over(base.r), over(base.g), over(base.b), a)
}

const CLEAR: Color = Color::TRANSPARENT;
const OFF: Color = Color { a: 0.5, ..MUTED };
/// Corner of every cap and field.
const CORNER: f32 = 6.0;

fn face(background: Color, text_color: Color, border: Color, radius: f32) -> button::Style {
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border { color: border, width: if border.a > 0.0 { 1.0 } else { 0.0 }, radius: radius.into() },
        ..Default::default()
    }
}

/// How far a cap stands over what it's in. That much of its front shows, and that far it goes down.
pub const FOOT: f32 = 2.0;

/// A keycap. A button that can't be used now is an empty place for one.
fn cap(top: Color, ink: Color, l: &Look) -> button::Style {
    let live = l.live;
    let edge = blend(LINE, mix(top, CAP, 0.10), live);
    button::Style {
        shadow: iced::Shadow { color: Color { a: live, ..dim(top, 0.62) }, offset: iced::Vector::new(0.0, FOOT * (1.0 - l.press) * live), blur_radius: 0.0 },
        ..face(blend(Color { a: 0.0, ..top }, lit(top, l), live), blend(OFF, ink, live), edge, CORNER)
    }
}

/// One of a few places to choose from: see-through, over the cap that slides between them.
pub fn segment(l: &Look) -> button::Style {
    face(CLEAR, blend(OFF, blend(blend(MUTED, TEXT, l.hover), INK, l.on), l.live), CLEAR, CORNER)
}

/// The cap that lies under what's chosen, and slides there.
pub fn chosen(_: &Theme) -> container::Style {
    container::Style { shadow: iced::Shadow { color: dim(CAP, 0.62), offset: iced::Vector::new(0.0, FOOT), blur_radius: 0.0 }, ..pill(CAP, CORNER) }
}

/// An ordinary button: a black cap.
pub fn plain(l: &Look) -> button::Style {
    cap(MOD, TEXT, l)
}

/// The one thing to do: a white cap.
pub fn primary(l: &Look) -> button::Style {
    cap(CAP, INK, l)
}

pub fn danger(l: &Look) -> button::Style {
    cap(DANGER, ON_DANGER, l)
}

/// Record, turning into Stop while it runs.
pub fn recording(l: &Look) -> button::Style {
    cap(mix(CAP, DANGER, l.on), mix(INK, ON_DANGER, l.on), l)
}

/// One cap of many, of which one is chosen: categories, light effects.
pub fn chip(l: &Look) -> button::Style {
    cap(mix(MOD, CAP, l.on), mix(mix(MUTED, TEXT, l.hover), INK, l.on), l)
}

/// A row in a list.
pub fn list_row(l: &Look) -> button::Style {
    face(lit(blend(CLEAR, HERE, l.on), l), TEXT, CLEAR, 4.0)
}

/// The × that removes a row: quiet until the pointer is on it, then the delete colour.
pub fn remove(l: &Look) -> button::Style {
    let on = l.hover * l.live;
    face(blend(CLEAR, lit(DANGER, &Look { hover: 0.0, ..*l }), on), blend(blend(LINE, MUTED, l.live), ON_DANGER, on), CLEAR, CORNER)
}

/// The small arrow at the end of a list that opens. It flips over as the list does.
struct Chevron(Feel);

impl canvas::Program<Message> for Chevron {
    type State = ();

    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &Theme, b: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, b.size());
        let (w, h) = (b.width, b.height);
        let Look { on, live, .. } = self.0.get();
        let dip = (h / 2.0 - 1.0) * (1.0 - 2.0 * on);
        let line = canvas::Path::new(|p| {
            p.move_to(iced::Point::new(1.0, h / 2.0 - dip));
            p.line_to(iced::Point::new(w / 2.0, h / 2.0 + dip));
            p.line_to(iced::Point::new(w - 1.0, h / 2.0 - dip));
        });
        f.stroke(&line, canvas::Stroke::default().with_color(blend(OFF, MUTED, live)).with_width(1.5));
        vec![f.into_geometry()]
    }
}

/// A field that opens a list under it: the name of what is chosen, or a hint.
pub fn picker<'a>(chosen: Option<&'a str>, hint: &'a str, open: bool) -> Act<'a> {
    let feel = Feel::default();
    let name = container(t(chosen.unwrap_or(hint), 14).wrapping(text::Wrapping::None)).width(Fill).clip(true);
    let words = if chosen.is_some() { TEXT } else { MUTED };
    let paint = move |l: &Look| face(DESK, blend(OFF, words, l.live), blend(blend(LINE, THUMB, l.hover), SIGNAL, l.on), CORNER);
    act(row![name, level(canvas(Chevron(feel.clone())).width(10).height(6))].spacing(8).align_y(Alignment::Center), paint).feel(feel).on(open).row()
}

/// A + or ×, drawn in lines so it sits exactly in the middle. It takes the button's own text colour.
struct Mark {
    cross: bool,
    feel: Feel,
    paint: fn(&Look) -> button::Style,
}

impl canvas::Program<Message> for Mark {
    type State = ();

    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &Theme, b: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, b.size());
        let (c, w) = (b.width / 2.0, b.width);
        let ends = if self.cross { [(1.0, 1.0, w - 1.0, w - 1.0), (1.0, w - 1.0, w - 1.0, 1.0)] } else { [(c, 0.0, c, w), (0.0, c, w, c)] };
        let stroke = canvas::Stroke::default().with_color((self.paint)(&self.feel.get()).text_color).with_width(if self.cross { 1.5 } else { 2.0 });
        for (x0, y0, x1, y1) in ends {
            f.stroke(&canvas::Path::line(iced::Point::new(x0, y0), iced::Point::new(x1, y1)), stroke);
        }
        vec![f.into_geometry()]
    }
}

/// A square button with nothing but a + or × on it.
pub fn mark<'a>(cross: bool, size: f32, paint: fn(&Look) -> button::Style) -> Act<'a> {
    let feel = Feel::default();
    let side = if cross { 10.0 } else { 14.0 };
    act(canvas(Mark { cross, feel: feel.clone(), paint }).width(side).height(side), paint).feel(feel).side(0.0).wide(size).tall(size)
}

/// A button that eases between its looks and goes down when clicked.
pub struct Act<'a> {
    content: Element<'a, Message>,
    paint: Box<dyn Fn(&Look) -> button::Style + 'a>,
    feel: Option<Feel>,
    size: (Length, f32),
    side: f32,
    press: Option<Message>,
    on: bool,
    sinks: bool,
}

pub fn act<'a>(content: impl Into<Element<'a, Message>>, paint: impl Fn(&Look) -> button::Style + 'a) -> Act<'a> {
    Act { content: content.into(), paint: Box::new(paint), feel: None, size: (Length::Shrink, CONTROL), side: 12.0, press: None, on: false, sinks: true }
}

/// A button with a word or two on it.
pub fn small<'a>(name: &'a str, paint: impl Fn(&Look) -> button::Style + 'a) -> Act<'a> {
    act(t(name, 14).font(MEDIUM), paint)
}

/// A button that is the one thing to do.
pub fn big<'a>(name: &'a str, paint: impl Fn(&Look) -> button::Style + 'a) -> Act<'a> {
    act(t(name, 14).font(SEMIBOLD), paint).side(16.0)
}

impl<'a> Act<'a> {
    pub fn wide(self, width: impl Into<Length>) -> Self {
        Act { size: (width.into(), self.size.1), ..self }
    }

    pub fn tall(self, height: f32) -> Self {
        Act { size: (self.size.0, height), ..self }
    }

    /// The space at each end.
    pub fn side(self, side: f32) -> Self {
        Act { side, ..self }
    }

    pub fn on(self, on: bool) -> Self {
        Act { on, ..self }
    }

    /// What it does; None when it can't now.
    pub fn press(self, press: impl Into<Option<Message>>) -> Self {
        Act { press: press.into(), ..self }
    }

    /// A row rather than a button: it lights up but doesn't go down.
    pub fn row(self) -> Self {
        Act { sinks: false, ..self }
    }

    /// For content that follows the button's states itself.
    pub fn feel(self, feel: Feel) -> Self {
        Act { feel: Some(feel), ..self }
    }

    pub fn build(self) -> Eased<'a> {
        let (live, on, (width, height)) = (self.press.is_some(), self.on, self.size);
        let make = |feel: Feel| {
            let content = container(self.content).height(Fill).align_y(Alignment::Center);
            // A set width centres its word; rows fill theirs and lay themselves out.
            let content = if let Length::Fixed(_) = width { content.center_x(Fill) } else { content };
            let paint = self.paint;
            button(content).width(width).height(height).padding([0.0, self.side]).on_press_maybe(self.press).style(move |_, _| paint(&feel.get())).into()
        };
        let e = match self.feel {
            Some(feel) => motion::ease_with(feel, make),
            None => motion::ease(make),
        };
        let e = e.live(live).on(on);
        if self.sinks { e.sinks() } else { e }
    }
}

impl<'a> From<Act<'a>> for Element<'a, Message> {
    fn from(a: Act<'a>) -> Self {
        a.build().into()
    }
}

/// One choice out of a few. `at` is where the thumb is, in segments: it slides when the choice changes.
pub fn segments<'a>(choices: impl IntoIterator<Item = (&'a str, Option<Message>)>, on: usize, at: f32, width: f32) -> Element<'a, Message> {
    const TALL: f32 = CONTROL - 6.0 - FOOT;
    let buttons: Vec<Element<Message>> =
        choices.into_iter().enumerate().map(|(i, (name, msg))| small(name, segment).wide(width).tall(TALL).side(0.0).row().on(i == on).press(msg).into()).collect();
    let thumb = container(space()).width(width).height(TALL).style(chosen);
    let track = container(thumb).width(width * buttons.len() as f32).padding(Padding { left: (at * width).round(), ..Padding::ZERO });
    container(stack![track, row(buttons)]).padding(Padding { bottom: 3.0 + FOOT, ..Padding::new(3.0) }).style(well).into()
}

/// An on-off switch with its name. `at` is where the knob is, 0 to 1.
pub fn switch<'a>(name: &'a str, at: f32, press: Message) -> Element<'a, Message> {
    let knob = container(space()).width(16).height(14).style(move |_| container::Style {
        shadow: iced::Shadow { color: dim(mix(SEG_ON, CAP, at), 0.62), offset: iced::Vector::new(0.0, FOOT), blur_radius: 0.0 },
        ..pill(mix(SEG_ON, CAP, at), 4.0)
    });
    let track = container(knob).width(36).height(20).padding(Padding { left: 2.0 + (16.0 * at).round(), ..Padding::new(2.0) }).style(move |_| container::Style {
        border: Border { color: LINE, width: 1.0 - at, radius: CORNER.into() },
        ..pill(mix(DESK, SIGNAL, at), CORNER)
    });
    act(row![level(track), t(name, 14)].spacing(8).align_y(Alignment::Center), |_| face(CLEAR, TEXT, CLEAR, 0.0)).side(0.0).tall(24.0).row().press(press).into()
}

/// One of several ways, only one of which holds.
pub fn option<'a>(name: &'a str, on: bool, press: Message) -> Element<'a, Message> {
    let feel = Feel::default();
    let (ring, middle) = (feel.clone(), feel.clone());
    let inner = container(space()).width(8).height(8).style(move |_| pill(Color { a: ring.get().on, ..SIGNAL }, 4.0));
    let circle = container(inner).width(16).height(16).padding(4).style(move |_| {
        let l = middle.get();
        container::Style { border: Border { color: mix(mix(THUMB, THUMB_ON, l.hover), SIGNAL, l.on), width: 1.5, radius: 8.0.into() }, ..Default::default() }
    });
    act(row![level(circle), t(name, 14)].spacing(8).align_y(Alignment::Center), |l| face(CLEAR, blend(blend(MUTED, TEXT, l.hover), TEXT, l.on), CLEAR, 0.0))
        .feel(feel)
        .side(0.0)
        .wide(Fill)
        .tall(28.0)
        .row()
        .on(on)
        .press(press)
        .into()
}

/// A slider with a cap for a knob.
pub fn slide<'a>(range: std::ops::RangeInclusive<f32>, value: f32, step: f32, on: impl Fn(f32) -> Message + 'a) -> Element<'a, Message> {
    let bar = slider(range, value, on).step(step).height(20);
    motion::ease(|feel| {
        bar.style(move |_, _| {
            let l = feel.get();
            slider::Style {
                rail: slider::Rail { backgrounds: (SIGNAL.into(), DESK.into()), width: 4.0, border: Border { radius: 2.0.into(), ..Default::default() } },
                handle: slider::Handle { shape: slider::HandleShape::Rectangle { width: 12, border_radius: 4.0.into() }, background: mix(dim(CAP, 0.9), Color::WHITE, l.hover.max(l.press)).into(), border_width: 1.0, border_color: dim(CAP, 0.55) },
            }
        })
        .into()
    })
    .into()
}

/// A text field: its outline brightens under the pointer and takes the signal colour while typing.
pub fn field<'a>(input: text_input::TextInput<'a, Message>, size: u16) -> Element<'a, Message> {
    let input = input.size(size as f32).line_height(Pixels(line(size)));
    motion::ease(|feel| {
        input
            .style(move |_, _| {
                let l = feel.get();
                text_input::Style { border: Border { color: mix(mix(LINE, THUMB, l.hover), SIGNAL, l.focus), width: 1.0, radius: CORNER.into() }, ..typed(DESK, TEXT) }
            })
            .into()
    })
    .typed()
    .into()
}

/// The same field when it can't be typed in.
pub fn field_off<'a>(input: text_input::TextInput<'a, Message>, size: u16) -> Element<'a, Message> {
    input.size(size as f32).line_height(Pixels(line(size))).style(|_, _| typed(CLEAR, MUTED)).into()
}

fn typed(background: Color, value: Color) -> text_input::Style {
    text_input::Style { background: background.into(), border: Border::default(), icon: MUTED, placeholder: MUTED, value, selection: Color { a: 0.35, ..SIGNAL } }
}

/// A group of controls under its name.
pub fn group<'a>(name: &'a str, body: impl Into<Element<'a, Message>>) -> iced::widget::Column<'a, Message> {
    column![caption(name), body.into()].spacing(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIVE: Look = Look { hover: 0.0, press: 0.0, on: 0.0, live: 1.0, focus: 0.0 };

    fn background(s: button::Style) -> Color {
        match s.background {
            Some(iced::Background::Color(c)) => c,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn looks_at_rest_are_the_exact_colours() {
        assert_eq!(background(primary(&LIVE)), CAP);
        assert_eq!(background(primary(&Look::default())).a, 0.0);
        assert_eq!(background(chip(&Look { on: 1.0, ..LIVE })), CAP);
        assert_eq!(background(chip(&LIVE)), MOD);
        // Blended with the see-through ground, so the last bit may differ.
        assert_eq!(background(list_row(&Look { on: 1.0, ..LIVE })).into_rgba8(), HERE.into_rgba8());
        assert_eq!(background(list_row(&LIVE)).a, 0.0);
        assert_eq!(plain(&LIVE).text_color, TEXT);
    }

    #[test]
    fn a_disabled_button_does_not_light_up() {
        let off = Look { live: 0.0, ..LIVE };
        for paint in [primary, danger, plain, remove] {
            assert_eq!(background(paint(&Look { hover: 1.0, press: 1.0, ..off })), background(paint(&off)));
        }
    }

    #[test]
    fn every_line_of_text_is_whole_and_even_pixels() {
        for size in [12, 13, 14, 16, 20] {
            // Even, so it centres in the 32 px controls without a half pixel.
            assert_eq!(line(size) % 2.0, 0.0);
        }
    }
}
