//! The Macros page: record keystrokes with their delays, pick how a macro runs.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use iced::animation::Easing;
use iced::keyboard::key::Code;
use iced::widget::{button, column, container, float, mouse_area, opaque, radio, row, space, stack, text, text_input};
use iced::{Alignment, Animation, Element, Fill, Padding, Vector, mouse};

use super::style::*;
use super::{App, Message, Thumb};
use crate::proto::codes::{CHOICES, Choice, label, matches};
use crate::proto::hid_usage::usage_for;
use crate::proto::macros::{MAX_EVENTS, Macro, MacroEvent};
use crate::proto::{Action, Layer};

/// Run modes, listed by the value the keyboard takes.
const MODES: [&str; 5] = ["Play once", "Play several times", "Stop when pressed again", "Release to stop", "Click to play"];

/// Draft field ids of the play count and the even pause (delay fields use their event's index).
pub const COUNT_FIELD: usize = usize::MAX;
pub const EVEN_FIELD: usize = usize::MAX - 1;

/// The scrolling lists and the search field, so the app can move and focus them.
pub const EVENTS: &str = "macro-events";
pub const LIST: &str = "macro-list";
pub const OFFERS: &str = "adder-offers";
pub const SEARCH: &str = "adder-search";

/// How many macros the list shows before it scrolls.
const SHOWN: usize = 5;
const ROW: f32 = 34.0;
/// A row in the key picker, and how many show.
const OFFER: f32 = 30.0;
const OFFERS_SHOWN: usize = 5;
/// The strip under the events that holds the +.
const FOOT: f32 = 50.0;

/// Every plain key and modifier from the Keys page's list, as keyboard usages.
static KEY_CHOICES: LazyLock<Vec<(u8, &'static Choice)>> = LazyLock::new(|| {
    CHOICES
        .iter()
        .filter_map(|c| match c.action {
            Action::Key { mods: 0, usage } if usage != 0 => Some((usage, c)),
            Action::Key { mods, usage: 0 } if mods.count_ones() == 1 => Some((0xE0 + mods.trailing_zeros() as u8, c)),
            _ => None,
        })
        .collect()
});

/// The keys a search finds, best first: the exact name, names starting with it, a later word starting with it, the rest.
fn offers(query: &str) -> Vec<(u8, &'static str)> {
    let q = query.trim().to_lowercase();
    let mut found: Vec<_> = KEY_CHOICES.iter().filter(|(_, c)| matches(c, &q)).collect();
    found.sort_by_key(|(_, c)| {
        let name = c.label.to_lowercase();
        (name != q, !name.starts_with(&q), !name.split(' ').any(|w| w.starts_with(&q)))
    });
    found.into_iter().map(|&(usage, c)| (usage, c.label)).collect()
}

/// The + popup: which key to add, and whether it goes down or up.
pub struct Adder {
    pub query: String,
    /// The chosen row in the keys found.
    pub at: usize,
    /// The way the user picked for the next event; None lets the macro decide.
    pub way: Option<bool>,
    /// Growing out of the +.
    pub open: Animation<bool>,
}

impl Adder {
    pub fn new(now: Instant) -> Adder {
        let open = Animation::new(false).duration(Duration::from_millis(160)).easing(Easing::EaseOutCubic).go(true, now);
        Adder { query: String::new(), at: 0, way: None, open }
    }

    pub fn key(&self) -> Option<u8> {
        offers(&self.query).get(self.at).map(|o| o.0)
    }

    /// Down, unless the user chose otherwise or the macro is still holding this key.
    pub fn down(&self, events: &[MacroEvent]) -> bool {
        self.way.unwrap_or_else(|| self.key().is_none_or(|k| !held(events, k)))
    }

    /// Moves the choice up or down the keys found; returns how far the list must scroll to show it.
    pub fn step(&mut self, by: i32) -> f32 {
        let last = offers(&self.query).len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(by as isize).min(last);
        (self.at as f32 - (OFFERS_SHOWN / 2) as f32).max(0.0) * OFFER
    }
}

/// Six dots: the handle a row is dragged by.
fn grip<'a>() -> Element<'a, Message> {
    let dot = || -> Element<'a, Message> { container(space().width(3).height(3)).style(fill(MUTED)).into() };
    column((0..3).map(|_| row![dot(), dot()].spacing(3).into())).spacing(3).into()
}

/// "A", "Left Shift": the name of a recorded key.
fn key_name(usage: u8) -> String {
    let a = match usage {
        0xE0..=0xE7 => Action::Key { mods: 1 << (usage - 0xE0), usage: 0 },
        _ => Action::Key { mods: 0, usage },
    };
    label(a, &[])
}

/// A number field showing what's being typed, even while it isn't a valid number yet.
fn number<'a>(app: &App, id: usize, value: impl ToString, on: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    let shown = match &app.draft {
        Some((f, s)) if *f == id => s.clone(),
        _ => value.to_string(),
    };
    text_input("", &shown).on_input(on).size(13.5).padding([5, 8]).width(56).align_x(Alignment::End).style(field).into()
}

/// The same field, greyed out, so rows keep their height when a pause can't be edited.
fn fixed<'a>(value: impl ToString) -> Element<'a, Message> {
    text_input("", &value.to_string()).size(13.5).padding([5, 8]).width(56).align_x(Alignment::End).style(field_off).into()
}

/// What the page shows when no macro is open.
fn empty<'a>(title: &'a str, what: &'a str, new: &'a str) -> Element<'a, Message> {
    container(
        column![
            text(title).size(20).font(SEMIBOLD),
            prose(what),
            space().height(4),
            button(text(new).size(14).font(SEMIBOLD)).style(primary).padding([8, 18]).on_press(Message::MacroAdd),
        ]
        .spacing(8)
        .align_x(Alignment::Center),
    )
    .center(Fill)
    .into()
}

pub fn center(app: &App) -> Element<'_, Message> {
    let Some(i) = app.macro_at() else {
        return if app.state.macros.is_empty() {
            empty("No macros yet", "A macro types a series of keystrokes when you press one key.", "Add macro")
        } else {
            empty("Choose a macro", "Click one in the list to see and change its keys.", "Add another macro")
        };
    };
    let m = &app.state.macros[i];
    let editing = !app.recording;
    // Text fields are swapped for plain text while recording, so typed keys can't land in them.
    let name: Element<Message> = if editing {
        text_input("Name", &m.name).on_input(Message::MacroRename).size(18).font(SEMIBOLD).padding([6, 10]).width(280).style(field).into()
    } else {
        container(text(&m.name).size(18).font(SEMIBOLD)).padding([7, 11]).into()
    };
    let record = if app.recording {
        button(text("Stop").size(14).font(SEMIBOLD).center().width(Fill)).style(danger)
    } else {
        button(text(if m.events.is_empty() { "Record" } else { "Record again" }).size(14).font(SEMIBOLD).center().width(Fill)).style(primary)
    }
    .width(124)
    .padding([8, 0])
    .on_press(Message::Record);

    let stuck = unreleased(&m.events);
    let rows = m.events.iter().enumerate().map(|(k, e)| {
        let delay = match m.even {
            Some(ms) => fixed(ms),
            None if editing => number(app, k, e.delay_ms, move |s| Message::EventDelay(k, s)),
            None => fixed(e.delay_ms),
        };
        let mut handle = mouse_area(container(grip()).padding([10, 6]));
        if editing {
            handle = handle.on_press(Message::DragStart(k)).interaction(mouse::Interaction::Grab);
        }
        // Amber marks a key that goes down and never comes up again.
        let way = if stuck.contains(&k) { AMBER } else if e.down { SIGNAL } else { MUTED };
        let line = row![
            handle,
            text(if e.down { "Key down" } else { "Key up" }).size(13.5).color(way).width(72),
            text(key_name(e.usage)).size(14).font(MEDIUM).width(Fill),
            text("Delay time").size(13).color(MUTED),
            delay,
            text("ms").size(13).color(MUTED),
            button(text("×").size(19).line_height(1.0).center()).style(remove).padding(Padding { bottom: 2.0, ..Padding::ZERO }).width(28).height(28).on_press_maybe(editing.then_some(Message::EventDelete(k))),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .height(ROW)
        .padding([0, 10]);
        let lifted = app.drag == Some(k);
        let mut area = mouse_area(container(line).style(move |t| if lifted { fill(SEG_ON)(t) } else { container::Style::default() })).on_enter(Message::DragOver(k));
        if app.drag.is_some() {
            area = area.interaction(mouse::Interaction::Grabbing);
        }
        area.into()
    });
    let events: Element<Message> = if m.events.is_empty() {
        let why = if app.recording { "Press the keys you want the macro to type." } else { "Press Record and type the keys, or add them one at a time with +." };
        container(prose(why)).center(Fill).into()
    } else {
        scroll(column(rows)).id(EVENTS).height(Fill).into()
    };
    let room = editing && m.events.len() < MAX_EVENTS;
    let count = format!("{} of {MAX_EVENTS} key events", m.events.len());
    let foot = row![
        text(count).size(13).color(MUTED).width(Fill),
        button(text("+").size(24).line_height(1.0).center()).style(round).padding(Padding { bottom: 3.0, ..Padding::ZERO }).width(34).height(34).on_press_maybe(room.then_some(Message::AdderOpen)),
        space().width(Fill),
    ]
    .height(FOOT)
    .padding([0, 16])
    .align_y(Alignment::Center);

    let mut delays = row![
        text("Key delay").size(13.5).color(MUTED),
        segments([("Manual", editing.then_some(Message::MacroEven(None))), ("Auto-Sync", editing.then(|| Message::MacroEven(Some(m.even.unwrap_or(10)))))], app.thumb(Thumb::Delay), 92.0),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if let Some(ms) = m.even {
        delays = delays.push(number(app, EVEN_FIELD, ms, Message::MacroEvenMs)).push(text("ms").size(13).color(MUTED));
    }
    let page = container(
        column![
            row![name, space().width(Fill), record].align_y(Alignment::Center),
            delays,
            container(column![container(events).height(Fill).padding([6, 0]), super::hrule(), foot]).style(card).width(Fill).height(Fill),
        ]
        .spacing(14)
        .max_width(720),
    )
    .center_x(Fill);
    // Always two layers, so opening the popup doesn't rebuild the page under it.
    let above: Element<Message> = match &app.adder {
        Some(a) => adder(app, a, m),
        None => space().into(),
    };
    stack![page, above].into()
}

/// The key picker over the +: type to find a key, Enter adds it.
fn adder<'a>(app: &'a App, a: &'a Adder, m: &'a Macro) -> Element<'a, Message> {
    let found = offers(&a.query);
    let list: Element<Message> = if found.is_empty() {
        container(prose("No key by that name.")).padding([6, 10]).into()
    } else {
        let rows = found.iter().enumerate().map(|(i, &(_, name))| {
            let here = i == a.at;
            button(text(name).size(14).height(Fill).align_y(Alignment::Center)).width(Fill).height(OFFER).padding([0, 10]).style(move |_, status| list_row(here)(status)).on_press(Message::AdderChoose(i)).into()
        });
        scroll(column(rows)).id(OFFERS).height(Fill).into()
    };
    let room = m.events.len() < MAX_EVENTS;
    let body = column![
        text_input("Type a key, e.g. A or Shift", &a.query).id(SEARCH).on_input(Message::AdderSearch).on_submit(Message::AddEvent).size(14).padding([7, 10]).style(field),
        container(list).height(OFFER * OFFERS_SHOWN as f32),
        row![
            segments([("Key down", Some(Message::AdderWay(true))), ("Key up", Some(Message::AdderWay(false)))], app.thumb(Thumb::Way), 82.0),
            button(text("Add").size(14).font(SEMIBOLD).center().width(Fill)).style(primary).width(Fill).padding([8, 0]).on_press_maybe((room && !found.is_empty()).then_some(Message::AddEvent)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(10);
    let open = a.open.interpolate(0.0, 1.0, app.now);
    let scale = 0.92 + 0.08 * open;
    // It grows out of the +, so its bottom edge stays put while it does.
    let popup = float(opaque(container(body).width(300).padding(12).style(raised))).scale(scale).translate(move |b, _| Vector::new(0.0, (1.0 - scale) * b.height / 2.0 + (1.0 - open) * 10.0));
    let place = container(popup).center_x(Fill).align_bottom(Fill).padding(Padding { bottom: FOOT + 4.0, ..Padding::ZERO });
    mouse_area(place).on_press(Message::AdderClose).into()
}

pub fn panel(app: &App) -> Element<'_, Message> {
    let sel = app.macro_at();
    let free = !app.recording;
    let read = app.keys_ready();
    let rows = column(app.state.macros.iter().enumerate().map(|(i, m)| {
        button(row![text(&m.name).size(14).width(Fill), text(m.events.len()).size(13).color(MUTED)].height(Fill).align_y(Alignment::Center))
            .style(move |_, status| list_row(sel == Some(i))(status))
            .width(Fill)
            .height(ROW)
            .padding([0, 10])
            .on_press_maybe(free.then_some(Message::MacroSelect(i)))
            .into()
    }));
    // Always five rows tall. The bar beside it is grey until there is something to scroll.
    let list: Element<Message> = if app.state.macros.is_empty() {
        container(prose("Macros you add are listed here.")).padding([6, 10]).into()
    } else if app.state.macros.len() <= SHOWN {
        row![container(rows).width(Fill), idle_lane()].spacing(4).into()
    } else {
        scroll(rows).id(LIST).height(Fill).into()
    };
    let mut body = column![
        text("Macros").size(13).color(MUTED),
        container(list).height(ROW * SHOWN as f32),
        row![
            button(text("Add macro").size(13.5).font(SEMIBOLD)).style(plain).padding([7, 14]).on_press_maybe((free && app.state.macros.len() < 100).then_some(Message::MacroAdd)),
            button(text("Delete macro").size(13.5).font(SEMIBOLD)).style(danger).padding([7, 14]).on_press_maybe((free && read && sel.is_some()).then_some(Message::AskDeleteMacro)),
        ]
        .spacing(8),
    ]
    .spacing(10);
    if let Some(i) = sel {
        let m = &app.state.macros[i];
        let modes = column(MODES.iter().enumerate().map(|(v, name)| radio(*name, v as u8, Some(m.mode), Message::MacroMode).size(16).text_size(14).spacing(10).into())).spacing(11);
        body = body.push(space().height(4)).push(column![text("When its key is pressed").size(13).color(MUTED), modes].spacing(10));
        if m.mode == 1 {
            body = body.push(row![text("Play it").size(14), number(app, COUNT_FIELD, m.count, Message::MacroCount), text("times").size(14)].spacing(8).align_y(Alignment::Center));
        }
        if !read {
            body = body.push(prose("Connect the keyboard to delete a macro: keys point at macros by their place in this list."));
        }
    }
    body = body.push(space().height(4)).push(prose("To use a macro, pick it for a key on the Keys page, under Macros."));
    scroll(body).height(Fill).into()
}

#[derive(Debug, PartialEq)]
pub enum RecordResult {
    Added { shortened: bool },
    Skipped,
    Full,
}

fn held(events: &[MacroEvent], usage: u8) -> bool {
    events.iter().rev().find(|e| e.usage == usage).is_some_and(|e| e.down)
}

/// Adds one key event; the event before it waits for the time that passed since it.
pub fn record(events: &mut Vec<MacroEvent>, last: &mut Option<Instant>, code: Code, down: bool, now: Instant) -> RecordResult {
    let Some(usage) = usage_for(code) else { return RecordResult::Skipped };
    // A held key repeating, or a key released that went down before recording began.
    if held(events, usage) == down {
        return RecordResult::Skipped;
    }
    if events.len() >= MAX_EVENTS {
        return RecordResult::Full;
    }
    let mut shortened = false;
    if let (Some(prev), Some(at)) = (events.last_mut(), *last) {
        let ms = now.duration_since(at).as_millis();
        shortened = ms > 255;
        prev.delay_ms = ms.clamp(1, 255) as u16;
    }
    // 10 ms is what the website writes for the last event.
    events.push(MacroEvent { usage, down, delay_ms: 10 });
    *last = Some(now);
    RecordResult::Added { shortened }
}

/// Where keys are pressed and never released afterwards: playing that leaves the key stuck down on the computer.
pub fn unreleased(events: &[MacroEvent]) -> Vec<usize> {
    (0..events.len()).filter(|&i| events[i].down && !events[i + 1..].iter().any(|e| e.usage == events[i].usage && !e.down)).collect()
}

/// Drops presses that are never released (used when a recording stops).
pub fn finish(events: &mut Vec<MacroEvent>) {
    for i in unreleased(events).into_iter().rev() {
        events.remove(i);
    }
}

/// "hello keeps L held down": what playing this macro would leave pressed, if anything.
pub fn stuck_warning(m: &Macro) -> Option<String> {
    let keys: Vec<String> = unreleased(&m.events).into_iter().map(|i| key_name(m.events[i].usage)).collect();
    (!keys.is_empty()).then(|| format!("\u{201c}{}\u{201d} leaves {} held down. Add a Key up after the last Key down.", m.name, keys.join(" and ")))
}

pub fn move_event(events: &mut Vec<MacroEvent>, from: usize, to: usize) {
    let e = events.remove(from);
    events.insert(to, e);
}

/// Macro `gone` is deleted: its keys go back to their default, keys on later macros follow them down one place.
pub fn drop_macro(layer: &mut Layer, gone: u8) {
    for a in layer.0.iter_mut() {
        if let Action::Macro { index, .. } = a {
            if *index == gone {
                *a = Action::Default;
            } else if *index > gone {
                *index -= 1;
            }
        }
    }
}

/// The run mode lives in each key's slot: copy every macro's current mode onto its keys. True if any key changed.
pub fn sync_modes(layer: &mut Layer, macros: &[Macro]) -> bool {
    let mut changed = false;
    for a in layer.0.iter_mut() {
        if let Action::Macro { index, mode, count } = a
            && let Some(m) = macros.get(*index as usize)
            && (*mode, *count) != (m.mode, m.count)
        {
            (*mode, *count) = (m.mode, m.count);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::macros::{Macro, MacroEvent};
    use crate::proto::{Action, Layer};
    use iced::keyboard::key::Code;
    use std::time::{Duration, Instant};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn record_stops_at_60() {
        let (mut ev, mut last, t) = (vec![], None, Instant::now());
        for i in 0..30 {
            record(&mut ev, &mut last, Code::KeyA, true, t + ms(i * 100));
            record(&mut ev, &mut last, Code::KeyA, false, t + ms(i * 100 + 30));
        }
        assert_eq!(ev.len(), 60);
        assert_eq!(record(&mut ev, &mut last, Code::KeyB, true, t + ms(10_000)), RecordResult::Full);
        assert_eq!(ev.len(), 60);
    }

    #[test]
    fn record_skips_unknown_keys() {
        let (mut ev, mut last) = (vec![], None);
        assert_eq!(record(&mut ev, &mut last, Code::F35, true, Instant::now()), RecordResult::Skipped);
        assert!(ev.is_empty() && last.is_none());
    }

    #[test]
    fn record_ignores_repeats() {
        let (mut ev, mut last, t) = (vec![], None, Instant::now());
        record(&mut ev, &mut last, Code::KeyA, true, t);
        assert_eq!(record(&mut ev, &mut last, Code::KeyA, true, t + ms(500)), RecordResult::Skipped);
        record(&mut ev, &mut last, Code::KeyA, false, t + ms(600));
        assert_eq!(ev.iter().map(|e| e.down).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn record_times_delays() {
        let (mut ev, mut last, t) = (vec![], None, Instant::now());
        assert_eq!(record(&mut ev, &mut last, Code::KeyA, true, t), RecordResult::Added { shortened: false });
        assert_eq!(record(&mut ev, &mut last, Code::KeyA, false, t + ms(40)), RecordResult::Added { shortened: false });
        assert_eq!(record(&mut ev, &mut last, Code::KeyB, true, t + ms(1040)), RecordResult::Added { shortened: true });
        assert_eq!((ev[0].delay_ms, ev[1].delay_ms, ev[2].delay_ms), (40, 255, 10));
        // Releasing a key that was already down when recording started records nothing.
        assert_eq!(record(&mut ev, &mut last, Code::KeyC, false, t + ms(1100)), RecordResult::Skipped);
    }

    #[test]
    fn finish_drops_unreleased_keys() {
        let ev = |usage, down| MacroEvent { usage, down, delay_ms: 10 };
        let mut events = vec![ev(4, true), ev(5, true), ev(4, false)];
        finish(&mut events);
        assert_eq!(events, [ev(4, true), ev(4, false)]);
    }

    #[test]
    fn a_search_offers_the_closest_name_first() {
        assert_eq!(offers("a")[0].1, "A");
        assert_eq!(offers(" Shift ")[0], (0xE1, "Left Shift"));
        assert_eq!(offers("ent")[0].1, "Enter");
        // The start of a later word beats the middle of one ("Backslash").
        assert_eq!(offers("sh")[0].1, "Left Shift");
        assert_eq!(offers("").len(), KEY_CHOICES.len());
        assert!(offers("no such key").is_empty());
    }

    #[test]
    fn the_adder_suggests_letting_go_of_a_held_key() {
        let ev = |usage, down| MacroEvent { usage, down, delay_ms: 10 };
        let mut a = Adder::new(Instant::now());
        a.query = "a".into();
        assert!(a.down(&[]));
        assert!(!a.down(&[ev(4, true)]));
        assert!(a.down(&[ev(4, true), ev(4, false)]));
        // Another key held down doesn't matter, and the user's own choice always wins.
        assert!(a.down(&[ev(0xE1, true)]));
        a.way = Some(true);
        assert!(a.down(&[ev(4, true)]));
    }

    #[test]
    fn arrows_stay_inside_the_keys_found() {
        let mut a = Adder::new(Instant::now());
        a.step(-1);
        assert_eq!(a.at, 0);
        a.query = "shift".into();
        for _ in 0..9 {
            a.step(1);
        }
        assert_eq!(a.at, offers("shift").len() - 1);
        a.query = "no such key".into();
        a.step(1);
        assert_eq!(a.key(), None);
    }

    #[test]
    fn a_macro_that_holds_a_key_is_warned_about() {
        let ev = |usage, down| MacroEvent { usage, down, delay_ms: 10 };
        let mut m = Macro { name: "hello".into(), events: vec![ev(4, true), ev(4, false)], mode: 0, count: 0, even: None };
        assert_eq!(stuck_warning(&m), None);
        m.events.pop();
        assert!(stuck_warning(&m).unwrap().contains("leaves A held down"));
    }

    #[test]
    fn move_event_reorders() {
        let ev = |usage| MacroEvent { usage, down: true, delay_ms: 10 };
        let mut events = vec![ev(4), ev(5), ev(6)];
        move_event(&mut events, 0, 2);
        assert_eq!(events, [ev(5), ev(6), ev(4)]);
        move_event(&mut events, 2, 0);
        assert_eq!(events, [ev(4), ev(5), ev(6)]);
    }

    #[test]
    fn unreleased_lists_presses_without_a_later_release() {
        let ev = |usage, down| MacroEvent { usage, down, delay_ms: 10 };
        // A released, B never released, C released before it was pressed.
        let events = [ev(4, true), ev(5, true), ev(4, false), ev(6, false), ev(6, true)];
        assert_eq!(unreleased(&events), [1, 4]);
    }

    #[test]
    fn drop_macro_shifts_later_indices() {
        let m = |index| Action::Macro { index, mode: 0, count: 0 };
        let mut l = Layer::defaults();
        (l.0[1], l.0[2], l.0[3]) = (m(0), m(1), m(2));
        drop_macro(&mut l, 1);
        assert_eq!(l.0[1..4], [m(0), Action::Default, m(1)]);
    }

    #[test]
    fn sync_modes_follows_run_mode() {
        let mut l = Layer::defaults();
        l.0[5] = Action::Macro { index: 0, mode: 0, count: 0 };
        // A macro the app doesn't know (set some other way) is left alone.
        l.0[6] = Action::Macro { index: 3, mode: 0, count: 0 };
        let macros = [Macro { name: "a".into(), events: vec![], mode: 1, count: 3, even: None }];
        assert!(sync_modes(&mut l, &macros));
        assert_eq!(l.0[5], Action::Macro { index: 0, mode: 1, count: 3 });
        assert_eq!(l.0[6], Action::Macro { index: 3, mode: 0, count: 0 });
        assert!(!sync_modes(&mut l, &macros));
    }
}
