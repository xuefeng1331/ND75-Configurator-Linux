//! Colours, fonts and widget styles from mockup A.

use iced::font::{Family, Weight};
use iced::overlay::menu;
use iced::widget::{Scrollable, Text, button, container, pick_list, row, scrollable, space, stack, text};
use iced::{Border, Color, Element, Fill, Font, Padding, Theme};

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const DESK: Color = hex(0x1B1F24);
pub const BAR: Color = hex(0x1F242A);
pub const PANEL: Color = hex(0x232830);
/// One step above PANEL, for what lies over the page.
pub const RAISED: Color = hex(0x2A303A);
pub const LINE: Color = hex(0x343B45);
/// The user's Jet Black ND75: black anodised case, warm-white alphas, black modifiers.
pub const CASE: Color = hex(0x141518);
pub const CAP: Color = hex(0xE9E8E4);
pub const MOD: Color = hex(0x2C2D31);
pub const INK: Color = hex(0x1C1D20);
pub const MOD_INK: Color = hex(0xE6E6E3);
/// The little screen right of Enter.
pub const BEZEL: Color = hex(0x08090B);
pub const TEXT: Color = hex(0xE7E9EC);
pub const MUTED: Color = hex(0x9AA3AE);
pub const SIGNAL: Color = hex(0x7FD1C7);
pub const ON_SIGNAL: Color = hex(0x0F2A27);
pub const AMBER: Color = hex(0xE6B450);
pub const GOOD: Color = hex(0x5FCB8C);
pub const DANGER: Color = hex(0xE5735F);
pub const ON_DANGER: Color = hex(0x2A0F0A);
pub const SEG_ON: Color = hex(0x3A424D);
/// The scrollbar, and the scrollbar under the pointer.
pub const THUMB: Color = hex(0x4C5663);
pub const THUMB_ON: Color = hex(0x76818F);
/// A changed legend, on a light cap and on a grey one.
pub const NEW_ON_CAP: Color = hex(0x0E5E56);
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

/// The bottom bar's height: messages stay above it.
pub const STATUS_HEIGHT: f32 = 52.0;

/// The scrollbar's lane, and the slim bar that shows in it. The whole lane grabs.
const LANE: f32 = 10.0;
const SLIM: f32 = 4.0;

fn scrollbar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new().width(LANE).scroller_width(LANE)
}

/// Content with a slim scrollbar beside it. Its lane is always kept free, so nothing moves when the bar appears.
pub fn scroll<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Scrollable<'a, M> {
    let content = container(content).width(Fill).padding(Padding { right: LANE + 4.0, ..Padding::ZERO });
    scrollable(content).direction(scrollable::Direction::Vertical(scrollbar())).style(rails)
}

/// The same, sideways.
pub fn scroll_across<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Scrollable<'a, M> {
    let content = container(content).padding(Padding { bottom: LANE + 2.0, ..Padding::ZERO });
    scrollable(content).direction(scrollable::Direction::Horizontal(scrollbar())).style(rails)
}

/// What stands in the lane when everything already fits: the same bar, greyed out.
pub fn idle_lane<'a, M: 'a>() -> Element<'a, M> {
    let bar = container(space()).width(SLIM).height(Fill).style(|_| container::Style {
        background: Some(LINE.into()),
        border: Border { radius: (SLIM / 2.0).into(), ..Default::default() },
        ..Default::default()
    });
    container(bar).width(LANE).center_x(LANE).into()
}

fn rails(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let (x, y) = match status {
        scrollable::Status::Active { .. } => (THUMB, THUMB),
        scrollable::Status::Hovered { is_horizontal_scrollbar_hovered: x, is_vertical_scrollbar_hovered: y, .. } => (if x { THUMB_ON } else { THUMB }, if y { THUMB_ON } else { THUMB }),
        scrollable::Status::Dragged { is_horizontal_scrollbar_dragged: x, is_vertical_scrollbar_dragged: y, .. } => (if x { SIGNAL } else { THUMB }, if y { SIGNAL } else { THUMB }),
    };
    // A see-through border narrows the bar that shows without narrowing what grabs.
    let rail = |color: Color| scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller { background: color.into(), border: Border { color: Color::TRANSPARENT, width: (LANE - SLIM) / 2.0, radius: (LANE / 2.0).into() } },
    };
    scrollable::Style { vertical_rail: rail(y), horizontal_rail: rail(x), ..scrollable::default(theme, status) }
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
    text(glue(s)).size(13.5).line_height(1.45).color(MUTED)
}

/// One choice out of a few. `at` is where the thumb is, in segments: it slides when the choice changes.
pub fn segments<'a, M: Clone + 'a>(choices: impl IntoIterator<Item = (&'a str, Option<M>)>, at: f32, width: f32) -> Element<'a, M> {
    const TALL: f32 = 30.0;
    let on = at.round() as usize;
    let buttons: Vec<Element<M>> = choices
        .into_iter()
        .enumerate()
        .map(|(i, (name, msg))| button(text(name).size(13.5).font(MEDIUM).center()).padding(0).width(width).height(TALL).style(segment(i == on)).on_press_maybe(msg).into())
        .collect();
    let thumb = container(space()).width(width).height(TALL).style(|_| container::Style {
        background: Some(SEG_ON.into()),
        border: Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    });
    let track = container(thumb).width(width * buttons.len() as f32).padding(Padding { left: at * width, ..Padding::ZERO });
    container(stack![track, row(buttons)]).padding(3).style(card).into()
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

/// A raised box with a hairline border, like the mockup's "Does now" card.
pub fn card(_: &Theme) -> container::Style {
    container::Style { background: Some(PANEL.into()), border: Border { color: LINE, width: 1.0, radius: 9.0.into() }, ..Default::default() }
}

pub fn well(_: &Theme) -> container::Style {
    container::Style { background: Some(DESK.into()), border: Border { color: LINE, width: 1.0, radius: 8.0.into() }, ..Default::default() }
}

fn lift(c: Color, status: button::Status) -> Color {
    let by = match status {
        button::Status::Hovered => 0.06,
        button::Status::Pressed => 0.12,
        _ => return c,
    };
    if c.a == 0.0 {
        Color::from_rgba(1.0, 1.0, 1.0, by)
    } else {
        Color::from_rgb(c.r + (1.0 - c.r) * by, c.g + (1.0 - c.g) * by, c.b + (1.0 - c.b) * by)
    }
}

/// Left-rail page link and segmented-control button.
pub fn tab(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(lift(if on { PANEL } else { Color::TRANSPARENT }, status).into()),
        text_color: if on { TEXT } else { MUTED },
        border: Border { radius: 8.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// See-through, over the sliding thumb.
fn segment(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(lift(Color::TRANSPARENT, status).into()),
        text_color: match (on, status) {
            (_, button::Status::Disabled) => Color { a: 0.45, ..MUTED },
            (true, _) => TEXT,
            (false, _) => MUTED,
        },
        border: Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// Outlined button (Import, Undo all, Restore default).
pub fn plain(_: &Theme, status: button::Status) -> button::Style {
    let off = status == button::Status::Disabled;
    button::Style {
        background: Some(lift(Color::TRANSPARENT, status).into()),
        text_color: if off { Color { a: 0.45, ..MUTED } } else { TEXT },
        border: Border { color: LINE, width: 1.0, radius: 7.0.into() },
        ..Default::default()
    }
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let off = status == button::Status::Disabled;
    button::Style {
        background: Some(if off { LINE } else { lift(SIGNAL, status) }.into()),
        text_color: if off { MUTED } else { ON_SIGNAL },
        border: Border { radius: 7.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// Category chip in the key picker.
pub fn chip(on: bool) -> impl Fn(button::Status) -> button::Style {
    move |status| button::Style {
        background: Some(if on { lift(SIGNAL, status) } else { lift(Color::TRANSPARENT, status) }.into()),
        text_color: if on { ON_SIGNAL } else { MUTED },
        border: Border { color: if on { SIGNAL } else { LINE }, width: 1.0, radius: 20.0.into() },
        ..Default::default()
    }
}

/// A row in a list; `here` marks the current choice.
pub fn list_row(here: bool) -> impl Fn(button::Status) -> button::Style {
    move |status| button::Style {
        background: Some(lift(if here { hex(0x2A3A3A) } else { Color::TRANSPARENT }, status).into()),
        text_color: TEXT,
        border: Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn danger(_: &Theme, status: button::Status) -> button::Style {
    let off = status == button::Status::Disabled;
    button::Style {
        background: Some(if off { Color { a: 0.25, ..DANGER } } else { lift(DANGER, status) }.into()),
        text_color: if off { MUTED } else { ON_DANGER },
        border: Border { radius: 7.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// The × that removes a row: quiet until the pointer is on it, then the delete colour.
pub fn remove(theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Hovered | button::Status::Pressed => danger(theme, status),
        _ => button::Style { text_color: if status == button::Status::Disabled { LINE } else { MUTED }, ..Default::default() },
    }
}

/// The round + that opens the key picker.
pub fn round(_: &Theme, status: button::Status) -> button::Style {
    let off = status == button::Status::Disabled;
    button::Style {
        background: Some(if off { LINE } else { lift(SIGNAL, status) }.into()),
        text_color: if off { MUTED } else { ON_SIGNAL },
        border: Border { radius: 17.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// A box lying above the page: messages and the key picker.
pub fn raised(_: &Theme) -> container::Style {
    container::Style {
        background: Some(RAISED.into()),
        border: Border { color: SEG_ON, width: 1.0, radius: 9.0.into() },
        shadow: iced::Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.4), offset: iced::Vector::new(0.0, 4.0), blur_radius: 16.0 },
        ..Default::default()
    }
}

/// The saved-setups list, closed and open.
pub fn picker(_: &Theme, status: pick_list::Status) -> pick_list::Style {
    let on = !matches!(status, pick_list::Status::Active);
    pick_list::Style {
        text_color: TEXT,
        placeholder_color: MUTED,
        handle_color: MUTED,
        background: DESK.into(),
        border: Border { color: if on { THUMB } else { LINE }, width: 1.0, radius: 7.0.into() },
    }
}

pub fn picker_menu(_: &Theme) -> menu::Style {
    menu::Style {
        background: RAISED.into(),
        border: Border { color: SEG_ON, width: 1.0, radius: 7.0.into() },
        text_color: TEXT,
        selected_text_color: TEXT,
        selected_background: SEG_ON.into(),
        shadow: iced::Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.4), offset: iced::Vector::new(0.0, 4.0), blur_radius: 16.0 },
    }
}

/// The confirmation dialog's box.
pub fn dialog(_: &Theme) -> container::Style {
    container::Style {
        background: Some(PANEL.into()),
        border: Border { color: LINE, width: 1.0, radius: 12.0.into() },
        shadow: iced::Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.5), offset: iced::Vector::new(0.0, 8.0), blur_radius: 24.0 },
        ..Default::default()
    }
}

/// An effect in the Lighting page's grid.
pub fn effect_button(on: bool) -> impl Fn(button::Status) -> button::Style {
    move |status| button::Style {
        background: Some(lift(if on { SIGNAL } else { PANEL }, status).into()),
        text_color: if on { ON_SIGNAL } else { MUTED },
        border: Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// A text field: desk-coloured, outlined in the signal colour while typing.
pub fn field(_: &Theme, status: iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    use iced::widget::text_input::{Status, Style};
    Style {
        background: DESK.into(),
        border: iced::Border { color: if matches!(status, Status::Focused { .. }) { SIGNAL } else { LINE }, width: 1.0, radius: 7.0.into() },
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: iced::Color { a: 0.35, ..SIGNAL },
    }
}

/// The same field when it can't be typed in.
pub fn field_off(theme: &Theme, status: iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    iced::widget::text_input::Style { background: Color::TRANSPARENT.into(), value: MUTED, border: Border { color: Color::TRANSPARENT, ..field(theme, status).border }, ..field(theme, status) }
}
