//! Short messages that slide in at the window's right edge, just above the bottom bar, and leave by themselves.

use std::time::{Duration, Instant};

use iced::animation::Easing;
use iced::widget::{container, float, keyed_column, mouse_area, row, space, text};
use iced::{Animation, Element, Fill, Padding, Vector};

use super::Message;
use super::style::*;

const STAY: Duration = Duration::from_secs(3);
/// More than this at once and the oldest leaves early.
const MOST: usize = 4;
const WIDTH: f32 = 320.0;
/// Kept clear of the window's edge.
const MARGIN: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Good,
    Info,
    Warning,
    Error,
}

struct Toast {
    id: u64,
    kind: Kind,
    text: String,
    shown: Animation<bool>,
    /// When it leaves. None until it is first drawn, and while the pointer rests on it.
    leaves: Option<Instant>,
    held: bool,
}

#[derive(Default)]
pub struct Toasts {
    list: Vec<Toast>,
    next: u64,
}

impl Toasts {
    pub fn push(&mut self, kind: Kind, text: impl Into<String>) {
        let text = text.into();
        // The same message again starts its time over instead of stacking up.
        if let Some(t) = self.list.iter_mut().find(|t| t.text == text) {
            (t.kind, t.leaves) = (kind, None);
            return;
        }
        if self.list.len() >= MOST {
            self.list.remove(0);
        }
        // Messages that arrive together come in one after the other.
        let waiting = self.list.iter().filter(|t| !t.shown.value()).count() as u32;
        let shown = Animation::new(false).duration(Duration::from_millis(220)).easing(Easing::EaseOutCubic).delay(Duration::from_millis(60) * waiting);
        self.list.push(Toast { id: self.next, kind, text, shown, leaves: None, held: false });
        self.next += 1;
    }

    /// Moves time on: new messages come in, old ones leave.
    pub fn tick(&mut self, now: Instant) {
        for t in self.list.iter_mut() {
            match t.leaves {
                None => {
                    if !t.shown.value() {
                        t.shown.go_mut(true, now);
                    }
                    if !t.held {
                        t.leaves = Some(now + STAY);
                    }
                }
                Some(at) if now >= at && t.shown.value() => t.shown.go_mut(false, now),
                Some(_) => {}
            }
        }
        self.list.retain(|t| t.shown.value() || t.shown.is_animating(now));
    }

    /// The pointer came onto a message (it stays) or left it (its time starts over).
    pub fn hold(&mut self, id: u64, on: bool) {
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id) {
            (t.held, t.leaves) = (on, None);
        }
    }

    pub fn dismiss(&mut self, id: u64, now: Instant) {
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id) {
            (t.held, t.leaves) = (false, Some(now));
        }
    }

    /// Another page opened: messages about the last one go. Problems stay their three seconds, so none is missed.
    pub fn page_changed(&mut self) {
        self.list.retain(|t| matches!(t.kind, Kind::Warning | Kind::Error));
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Something is sliding, or about to: the window needs every frame.
    pub fn moving(&self, now: Instant) -> bool {
        self.list.iter().any(|t| !t.shown.value() || t.shown.is_animating(now))
    }

    pub fn view(&self, now: Instant) -> Element<'_, Message> {
        let cards = self.list.iter().map(|t| {
            let color = match t.kind {
                Kind::Good => GOOD,
                Kind::Info => SIGNAL,
                Kind::Warning => AMBER,
                Kind::Error => DANGER,
            };
            let dot = container(space().width(8).height(8)).style(move |_| container::Style {
                background: Some(color.into()),
                border: iced::Border { radius: 4.0.into(), ..Default::default() },
                ..Default::default()
            });
            // The dot is centred on the first line's lowercase letters, not on its box.
            let line = row![container(dot).padding(Padding { top: 7.0, ..Padding::ZERO }), text(glue(&t.text)).size(13.5).line_height(1.45).width(Fill)].spacing(10);
            let card = container(line).width(WIDTH).padding([10, 14]).style(raised);
            let away = (1.0 - t.shown.interpolate(0.0, 1.0, now)) * (WIDTH + MARGIN + 8.0);
            let area = mouse_area(card).on_enter(Message::ToastHold(t.id, true)).on_exit(Message::ToastHold(t.id, false)).on_press(Message::ToastDismiss(t.id));
            (t.id, float(area).translate(move |_, _| Vector::new(away, 0.0)).into())
        });
        container(keyed_column(cards).spacing(8))
            .align_right(Fill)
            .align_bottom(Fill)
            .padding(Padding { right: MARGIN, bottom: STATUS_HEIGHT + 14.0, ..Padding::ZERO })
            .into()
    }

    #[cfg(test)]
    pub fn texts(&self) -> Vec<&str> {
        self.list.iter().map(|t| t.text.as_str()).collect()
    }

    #[cfg(test)]
    pub fn kinds(&self) -> Vec<Kind> {
        self.list.iter().map(|t| t.kind).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_message_leaves_after_three_seconds() {
        let (mut t, start) = (Toasts::default(), Instant::now());
        t.push(Kind::Good, "Saved to keyboard");
        t.tick(start);
        t.tick(start + ms(2900));
        assert_eq!(t.texts(), ["Saved to keyboard"]);
        t.tick(start + ms(3000)); // starts sliding out
        t.tick(start + ms(3500));
        assert!(t.is_empty());
    }

    #[test]
    fn the_time_starts_when_it_is_first_drawn() {
        let (mut t, start) = (Toasts::default(), Instant::now());
        t.push(Kind::Error, "Your settings file was damaged.");
        t.tick(start + ms(10_000)); // the window took this long to open
        t.tick(start + ms(12_900));
        assert_eq!(t.texts().len(), 1);
    }

    #[test]
    fn resting_the_pointer_on_a_message_keeps_it() {
        let (mut t, start) = (Toasts::default(), Instant::now());
        t.push(Kind::Info, "a");
        t.tick(start);
        t.hold(0, true);
        t.tick(start + ms(60_000));
        assert_eq!(t.texts(), ["a"]);
        t.hold(0, false);
        t.tick(start + ms(60_010));
        t.tick(start + ms(62_900));
        assert_eq!(t.texts(), ["a"]);
        t.tick(start + ms(63_100));
        t.tick(start + ms(63_600));
        assert!(t.is_empty());
    }

    #[test]
    fn the_same_message_twice_shows_once_and_few_show_at_a_time() {
        let mut t = Toasts::default();
        for _ in 0..3 {
            t.push(Kind::Error, "Couldn't change the lighting");
        }
        assert_eq!(t.texts().len(), 1);
        for i in 0..9 {
            t.push(Kind::Info, format!("{i}"));
        }
        assert_eq!(t.texts(), ["5", "6", "7", "8"]);
    }

    #[test]
    fn a_click_sends_it_away() {
        let (mut t, start) = (Toasts::default(), Instant::now());
        t.push(Kind::Info, "a");
        t.tick(start);
        t.dismiss(0, start + ms(500));
        t.tick(start + ms(500));
        t.tick(start + ms(900));
        assert!(t.is_empty());
    }
}
