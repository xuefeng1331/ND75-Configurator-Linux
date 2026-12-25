//! Colours, fonts and widget styles from mockup A.

use iced::font::{Family, Weight};
use iced::widget::{button, container, scrollable};
use iced::{Border, Color, Font, Theme};

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const DESK: Color = hex(0x1B1F24);
pub const BAR: Color = hex(0x1F242A);
pub const PANEL: Color = hex(0x232830);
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
pub const SEG_ON: Color = hex(0x3A424D);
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

/// A scrollbar in its own lane beside the content, so it never covers it; wide enough to grab easily.
pub fn thin() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(9).scroller_width(9).spacing(6))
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

pub fn segment(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(lift(if on { SEG_ON } else { Color::TRANSPARENT }, status).into()),
        text_color: if on { TEXT } else { MUTED },
        border: Border { radius: 7.0.into(), ..Default::default() },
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
        border: Border::default(),
        ..Default::default()
    }
}

pub fn danger(_: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: Some(lift(DANGER, status).into()),
        text_color: hex(0x2A0F0A),
        border: Border { radius: 7.0.into(), ..Default::default() },
        ..Default::default()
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
        border: iced::Border { color: if matches!(status, Status::Focused { .. }) { SIGNAL } else { LINE }, width: 1.0, radius: 8.0.into() },
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: iced::Color { a: 0.35, ..SIGNAL },
    }
}
