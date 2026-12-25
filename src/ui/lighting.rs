//! The Lighting page: effect, brightness, speed, colour and direction, sent to the keyboard as you change them.

use iced::widget::{button, canvas, column, container, row, space, text_input};
use iced::{Alignment, Border, Color, Element, Fill};

use super::motion::{Feel, appear};
use super::style::*;
use super::{App, Message, Thumb, color};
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

fn rgb8(rgb: [u8; 3]) -> Color {
    Color::from_rgb8(rgb[0], rgb[1], rgb[2])
}

/// A ready-made colour. The chosen one gets a ring with a gap, so it shows on white too.
fn swatch<'a>(rgb: [u8; 3], on: bool, press: Message) -> Element<'a, Message> {
    let feel = Feel::default();
    let look = feel.clone();
    let gap = container(space()).width(Fill).height(Fill).style(move |_| container::Style {
        border: Border { color: Color { a: look.get().on, ..BAR }, width: 2.0, radius: 4.0.into() },
        ..Default::default()
    });
    act(container(gap).padding(2), move |l| button::Style {
        background: Some(rgb8(rgb).into()),
        border: Border { color: blend(blend(LINE, MUTED, l.hover), TEXT, l.on), width: 1.0 + l.on, radius: 6.0.into() },
        ..Default::default()
    })
    .feel(feel)
    .side(0.0)
    .wide(30.0)
    .tall(24.0)
    .on(on)
    .press(press)
    .into()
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
    let pick = |i: usize| act(t(EFFECTS[i].name, 13).font(MEDIUM), effect_button).wide(Fill).tall(28.0).side(8.0).on(i == l.effect as usize).press(Message::SetLighting(app.state.lighting[i]));
    let effects = column((0..EFFECTS.len()).step_by(2).map(|i| row![pick(i), pick(i + 1)].spacing(4).into())).spacing(4);

    // Controls the last effect didn't have fade in.
    let mut body = column![column![caption("Effect"), effects].spacing(8)].spacing(16);
    if l.effect != OFF {
        body = body.push(appear("Brightness", group("Brightness", slide(0.0..=5.0, l.brightness as f32, 1.0, move |b| set(&|n| n.brightness = b as u8))), BAR));
        body = body.push(appear("Speed", group("Speed", slide(0.0..=5.0, l.speed as f32, 1.0, move |v| set(&|n| n.speed = v as u8))), BAR));
    }
    if !effect.directions.is_empty() {
        let ways = effect.directions.iter().map(|&(value, name)| (name, Some(set(&|n| n.direction = value))));
        let on = effect.directions.iter().position(|d| d.0 == l.direction).unwrap_or(0);
        body = body.push(appear("Direction", column![caption("Direction"), segments(ways, on, app.thumb(Thumb::Direction), 72.0)].spacing(8), BAR));
    }
    if effect.color {
        body = body.push(appear("Multicolour", switch("Multicolour", app.thumb(Thumb::Multicolour), set(&|n| n.multicolor = !n.multicolor)), BAR));
        if !l.multicolor {
            let swatches = column(SWATCHES.chunks(8).map(|c| row(c.iter().map(|&rgb| swatch(rgb, rgb == l.rgb, set(&|n| n.rgb = rgb)))).spacing(8).into())).spacing(8);
            let channel = |i: usize, name: &'static str| {
                row![
                    quiet(name).width(12),
                    slide(0.0..=255.0, l.rgb[i] as f32, 1.0, move |v| set(&|n| n.rgb[i] = v as u8)),
                    t(l.rgb[i].to_string(), 14).width(28).align_x(Alignment::End),
                ]
                .spacing(8)
                .height(28)
                .align_y(Alignment::Center)
                .into()
            };
            let hex = match &app.draft {
                Some((f, s)) if *f == HEX_FIELD => s.clone(),
                _ => color::hex(l.rgb),
            };
            let now = container(space().width(CONTROL).height(CONTROL)).style(move |_| container::Style { border: Border { color: LINE, width: 1.0, radius: 8.0.into() }, ..pill(rgb8(l.rgb), 8.0) });
            let code = row![now, field(text_input("#RRGGBB", &hex).on_input(Message::LightHex).padding([6, 10]).width(112), 14)].spacing(8).align_y(Alignment::Center);
            let colour = column![
                column![caption("Colour"), canvas(color::ColorBoard { light: l }).width(Fill).height(168)].spacing(8),
                code,
                swatches,
                column((0..3).map(|i| channel(i, ["R", "G", "B"][i]))),
            ]
            .spacing(12);
            body = body.push(appear("Colour", colour, BAR));
        }
    }
    scroll("lighting-panel", body)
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
