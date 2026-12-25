//! The Lighting page: effect, brightness, speed, colour and direction, sent to the keyboard as you change them.

use iced::widget::{button, canvas, column, container, row, scrollable, slider, space, text, text_input, toggler};
use iced::{Alignment, Color, Element, Fill};

use super::style::*;
use super::{App, Message, color};
use crate::proto::lighting::{EFFECTS, Lighting, OFF};

/// Live sending with "latest change wins": one write in flight, and only the newest change waiting behind it.
#[derive(Default)]
pub struct Live {
    busy: bool,
    pending: Option<Lighting>,
}

impl Live {
    /// The lighting to send now, or None if a write is in flight (then this one waits, replacing any older one).
    pub fn queue(&mut self, l: Lighting) -> Option<Lighting> {
        if self.busy {
            self.pending = Some(l);
            None
        } else {
            self.busy = true;
            Some(l)
        }
    }

    /// The write finished: the waiting change to send next, if any.
    pub fn done(&mut self) -> Option<Lighting> {
        let next = self.pending.take();
        self.busy = next.is_some();
        next
    }
}

const SWATCHES: [[u8; 3]; 16] = [
    [255, 0, 0], [255, 90, 0], [255, 180, 0], [255, 255, 0], [140, 255, 0], [0, 255, 0], [0, 255, 140], [0, 255, 255],
    [0, 150, 255], [0, 60, 255], [0, 0, 255], [130, 0, 255], [255, 0, 255], [255, 0, 120], [255, 255, 255], [255, 190, 110],
];

/// The draft field id of the hex code.
pub const HEX_FIELD: usize = usize::MAX - 2;

fn label<'a>(name: &'a str) -> Element<'a, Message> {
    text(name).size(13).color(MUTED).into()
}

pub fn panel(app: &App) -> Element<'_, Message> {
    let l = app.state.lighting[app.state.effect as usize];
    let effect = &EFFECTS[l.effect as usize];
    let set = move |f: &dyn Fn(&mut Lighting)| {
        let mut n = l;
        f(&mut n);
        Message::SetLighting(n)
    };

    // Two columns of effect names, in the website's order.
    let pick = |i: usize| {
        let on = i == l.effect as usize;
        button(text(EFFECTS[i].name).size(12.5).font(MEDIUM))
            .width(Fill)
            .padding([5, 8])
            .style(move |_, status| effect_button(on)(status))
            .on_press(Message::SetLighting(app.state.lighting[i]))
    };
    let effects = column((0..EFFECTS.len()).step_by(2).map(|i| row![pick(i), pick(i + 1)].spacing(4).into())).spacing(4);

    let mut body = column![label("Effect"), effects].spacing(8);
    if l.effect != OFF {
        body = body.push(space().height(4));
        body = body.push(column![label("Brightness"), slider(0..=5u8, l.brightness, move |b| set(&|n| n.brightness = b))].spacing(6));
        body = body.push(column![label("Speed"), slider(0..=5u8, l.speed, move |v| set(&|n| n.speed = v))].spacing(6));
    }
    if !effect.directions.is_empty() {
        let ways = row(effect.directions.iter().map(|&(value, name)| {
            button(text(name).size(13.5).font(MEDIUM))
                .padding([6, 16])
                .style(segment(l.direction == value))
                .on_press(set(&|n| n.direction = value))
                .into()
        }));
        body = body.push(column![label("Direction"), container(ways).padding(3).style(card)].spacing(6));
    }
    if effect.color {
        body = body.push(toggler(l.multicolor).label("Multicolour").text_size(14).on_toggle(move |m| set(&|n| n.multicolor = m)));
        if !l.multicolor {
            let swatch = |rgb: [u8; 3]| {
                let on = rgb == l.rgb;
                button(space().width(22).height(22))
                    .padding(0)
                    .style(move |_, _| button::Style {
                        background: Some(Color::from_rgb8(rgb[0], rgb[1], rgb[2]).into()),
                        border: iced::Border { color: if on { TEXT } else { LINE }, width: if on { 2.0 } else { 1.0 }, radius: 6.0.into() },
                        ..Default::default()
                    })
                    .on_press(set(&|n| n.rgb = rgb))
                    .into()
            };
            let swatches = column(SWATCHES.chunks(8).map(|c| row(c.iter().map(|&rgb| swatch(rgb))).spacing(6).into())).spacing(6);
            let channel = |i: usize, name: &'static str| {
                row![
                    text(name).size(13).color(MUTED).width(14),
                    slider(0..=255u8, l.rgb[i], move |v| set(&|n| n.rgb[i] = v)),
                    text(l.rgb[i].to_string()).size(13).color(MUTED).width(28),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            };
            let hex = match &app.draft {
                Some((f, s)) if *f == HEX_FIELD => s.clone(),
                _ => color::hex(l.rgb),
            };
            let now = container(space().width(30).height(30)).style(move |_| container::Style {
                background: Some(Color::from_rgb8(l.rgb[0], l.rgb[1], l.rgb[2]).into()),
                border: iced::Border { color: LINE, width: 1.0, radius: 7.0.into() },
                ..Default::default()
            });
            let code = row![now, text_input("#RRGGBB", &hex).on_input(Message::LightHex).size(14).padding([6, 9]).width(112)].spacing(10).align_y(Alignment::Center);
            body = body.push(
                column![
                    label("Colour"),
                    canvas(color::ColorBoard { light: l }).width(Fill).height(170),
                    code,
                    swatches,
                    column((0..3).map(|i| channel(i, ["R", "G", "B"][i]))).spacing(4),
                ]
                .spacing(10),
            );
        }
    }
    if l.effect == OFF {
        body = body.push(text("The lights are off. Pick an effect to turn them on.").size(13.5).color(MUTED));
    }
    scrollable(body.spacing(14)).direction(thin()).height(Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::lighting::Lighting;

    #[test]
    fn lighting_queue_keeps_only_latest() {
        let mut live = Live::default();
        let at = |speed| Lighting { speed, ..Lighting::default_for(10) };
        assert_eq!(live.queue(at(1)), Some(at(1)), "nothing in flight: send now");
        assert_eq!(live.queue(at(2)), None);
        assert_eq!(live.queue(at(3)), None);
        assert_eq!(live.queue(at(4)), None);
        assert_eq!(live.done(), Some(at(4)), "after the write, only the latest goes");
        assert_eq!(live.done(), None);
        assert_eq!(live.queue(at(5)), Some(at(5)));
    }
}
