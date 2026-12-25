//! The Macros page: record keystrokes with their delays, pick how a macro runs.

use std::sync::LazyLock;
use std::time::Instant;

use iced::keyboard::key::Code;
use iced::widget::{column, container, mouse_area, opaque, row, space, stack, text_input};
use iced::{Alignment, Animation, Element, Fill, Padding, Vector, mouse};

use super::motion::{appear, flash, popup, settling, wrap};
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
const ROW: f32 = 32.0;
/// A key event, a little taller for the fields in it.
const EVENT: f32 = 36.0;
/// A row in the key picker, and how many show.
const OFFER: f32 = 32.0;
const OFFERS_SHOWN: usize = 5;
/// The strip under the events that holds the +.
const FOOT: f32 = 48.0;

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

/// How each event's row still differs from its place at rest, in the events' order.
#[derive(Default)]
pub struct Rows {
    of: Option<usize>,
    rows: Vec<Sliding>,
}

struct Sliding {
    /// Rows it still is below its place.
    off: Animation<f32>,
    /// Just added: 1, fading to 0.
    fresh: Animation<f32>,
}

impl Sliding {
    fn at_rest() -> Sliding {
        Sliding { off: settling(0.0), fresh: settling(0.0) }
    }

    /// Its place moved `by` rows: it is still drawn where it was, and slides from there.
    fn moved(&mut self, by: f32, now: Instant) {
        self.off = settling(self.off.interpolate_with(|v| v, now) - by).go(0.0, now);
    }
}

impl Rows {
    /// Follows the open macro: events added at its end light up; another macro starts at rest.
    pub fn follow(&mut self, open: Option<usize>, len: usize, now: Instant) {
        if self.of != open {
            (self.of, self.rows) = (open, (0..len).map(|_| Sliding::at_rest()).collect());
        }
        self.rows.truncate(len);
        while self.rows.len() < len {
            self.rows.push(Sliding { fresh: flash(now), ..Sliding::at_rest() });
        }
    }

    pub fn dragged(&mut self, from: usize, to: usize, now: Instant) {
        let row = self.rows.remove(from);
        self.rows.insert(to, row);
        self.rows[to].moved(to as f32 - from as f32, now);
        let (passed, by) = if from < to { (from..to, -1.0) } else { (to + 1..from + 1, 1.0) };
        for r in &mut self.rows[passed] {
            r.moved(by, now);
        }
    }

    pub fn removed(&mut self, k: usize, now: Instant) {
        self.rows.remove(k);
        for r in &mut self.rows[k..] {
            r.moved(-1.0, now);
        }
    }

    /// How many rows below its place event `k` is, and how fresh it is.
    fn at(&self, k: usize, now: Instant) -> (f32, f32) {
        self.rows.get(k).map_or((0.0, 0.0), |r| (r.off.interpolate_with(|v| v, now), r.fresh.interpolate_with(|v| v, now)))
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.rows.iter().any(|r| r.off.is_animating(now) || r.fresh.is_animating(now))
    }
}

/// The + popup: which key to add, and whether it goes down or up.
#[derive(Clone, Default)]
pub struct Adder {
    pub query: String,
    /// The chosen row in the keys found.
    pub at: usize,
    /// The way the user picked for the next event; None lets the macro decide.
    pub way: Option<bool>,
}

impl Adder {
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

/// A number field `tall` pixels high, showing what's being typed even while it isn't a valid number yet.
fn number<'a>(app: &App, id: usize, tall: f32, value: impl ToString, on: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    let shown = match &app.draft {
        Some((f, s)) if *f == id => s.clone(),
        _ => value.to_string(),
    };
    field(text_input("", &shown).on_input(on).padding([(tall - 20.0) / 2.0, 8.0]).width(56).align_x(Alignment::End), 14)
}

/// The field in a row, greyed out, so rows keep their height when a pause can't be edited.
fn fixed<'a>(value: impl ToString) -> Element<'a, Message> {
    field_off(text_input("", &value.to_string()).padding([4, 8]).width(56).align_x(Alignment::End), 14)
}

/// What the page shows when no macro is open.
fn empty<'a>(title: &'a str, what: &'a str, new: &'a str) -> Element<'a, Message> {
    container(column![t(title, 20).font(SEMIBOLD), prose(what), space().height(8), big(new, primary).press(Message::MacroAdd)].spacing(8).align_x(Alignment::Center)).center(Fill).into()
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
        field(text_input("Name", &m.name).on_input(Message::MacroRename).font(SEMIBOLD).padding([4, 12]).width(280), 16)
    } else {
        container(t(&m.name, 16).font(SEMIBOLD)).padding([4, 12]).into()
    };
    let word = if app.recording { "Stop" } else if m.events.is_empty() { "Record" } else { "Record again" };
    let record = big(word, recording).wide(128.0).side(0.0).on(app.recording).press(Message::Record);

    let stuck = unreleased(&m.events);
    let rows = m.events.iter().enumerate().map(|(k, e)| {
        let delay = match m.even {
            Some(ms) => fixed(ms),
            None if editing => number(app, k, 28.0, e.delay_ms, move |s| Message::EventDelay(k, s)),
            None => fixed(e.delay_ms),
        };
        let mut handle = mouse_area(container(grip()).padding([10, 8]));
        if editing {
            handle = handle.on_press(Message::DragStart(k)).interaction(mouse::Interaction::Grab);
        }
        // Amber marks a key that goes down and never comes up again.
        let way = if stuck.contains(&k) { AMBER } else if e.down { SIGNAL } else { MUTED };
        let line = row![
            level(handle),
            t(if e.down { "Key down" } else { "Key up" }, 14).color(way).width(72),
            t(key_name(e.usage), 14).font(MEDIUM).width(Fill),
            quiet("Delay time"),
            delay,
            quiet("ms"),
            level(mark(true, 28.0, remove).press(editing.then_some(Message::EventDelete(k)))),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .height(EVENT)
        .padding([0, 8]);
        let (off, fresh) = app.rows.at(k, app.now);
        let held = app.drag == Some(k);
        let mut area = mouse_area(container(line).style(move |theme| if held { lifted(theme) } else { pill(iced::Color { a: HERE.a * fresh, ..HERE }, 6.0) })).on_enter(Message::DragOver(k));
        if app.drag.is_some() {
            area = area.interaction(mouse::Interaction::Grabbing);
        }
        wrap(area).placed(Vector::new(0.0, (off * EVENT).round()), 1.0, 0.5).lifted(held).into()
    });
    let events: Element<Message> = if m.events.is_empty() {
        let why = if app.recording { "Press the keys you want the macro to type." } else { "Press Record and type the keys, or add them one at a time with +." };
        appear(why, container(prose(why)).center(Fill), PANEL).into()
    } else {
        // The lane on the right is balanced by the grip's own space on the left.
        container(scroll(EVENTS, column(rows))).padding(Padding { left: 8.0, ..Padding::ZERO }).into()
    };
    let room = editing && m.events.len() < MAX_EVENTS;
    let foot = row![
        space().width(Fill),
        mark(false, CONTROL, round).press(room.then_some(Message::AdderOpen)),
        container(t(format!("{} of {MAX_EVENTS} key events", m.events.len()), 13).color(MUTED)).align_right(Fill),
    ]
    .height(FOOT)
    .padding([0, 16])
    .align_y(Alignment::Center);

    let ways = [("Manual", editing.then_some(Message::MacroEven(None))), ("Auto-Sync", editing.then(|| Message::MacroEven(Some(m.even.unwrap_or(10)))))];
    let mut delays = row![quiet("Key delay"), segments(ways, usize::from(m.even.is_some()), app.thumb(Thumb::Delay), 88.0)].spacing(12).height(CONTROL).align_y(Alignment::Center);
    if let Some(ms) = m.even {
        delays = delays.push(appear("even", row![number(app, EVEN_FIELD, CONTROL, ms, Message::MacroEvenMs), quiet("ms")].spacing(8).align_y(Alignment::Center), DESK));
    }
    let page = container(
        column![
            row![name, space().width(Fill), record].align_y(Alignment::Center),
            delays,
            container(column![container(events).height(Fill).padding([8, 0]), super::hrule(), foot]).padding(1).style(card).width(Fill).height(Fill),
        ]
        .spacing(16)
        .max_width(720),
    )
    .center_x(Fill);
    // Always two layers, so opening the popup doesn't rebuild the page under it.
    let above: Element<Message> = match app.adder_over.view(app.now) {
        Some((a, open)) => adder(app, a, m, open),
        None => space().into(),
    };
    stack![page, above].into()
}

/// The key picker over the +: type to find a key, Enter adds it.
fn adder<'a>(app: &'a App, a: &'a Adder, m: &'a Macro, open: f32) -> Element<'a, Message> {
    let found = offers(&a.query);
    let list: Element<Message> = if found.is_empty() {
        container(prose("No key by that name.")).padding([6, 8]).into()
    } else {
        let rows = found.iter().enumerate().map(|(i, &(_, name))| act(t(name, 14), list_row).wide(Fill).tall(OFFER).side(8.0).row().on(i == a.at).press(Message::AdderChoose(i)).into());
        scroll(OFFERS, column(rows))
    };
    let room = m.events.len() < MAX_EVENTS;
    let down = a.down(&m.events);
    let body = column![
        field(text_input("Type a key, e.g. A or Shift", &a.query).id(SEARCH).on_input(Message::AdderSearch).on_submit(Message::AddEvent).padding([6, 8]), 14),
        container(list).height(OFFER * OFFERS_SHOWN as f32),
        row![
            segments([("Key down", Some(Message::AdderWay(true))), ("Key up", Some(Message::AdderWay(false)))], usize::from(!down), app.thumb(Thumb::Way), 84.0),
            big("Add", primary).wide(98.0).side(0.0).press((room && !found.is_empty()).then_some(Message::AddEvent)),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(280);
    // It grows out of the + under it.
    let card = popup(opaque(body), 12.0, raised, RAISED, open, 1.0);
    let place = container(opaque(card)).center_x(Fill).align_bottom(Fill).padding(Padding { bottom: FOOT + 4.0, ..Padding::ZERO });
    wrap(mouse_area(place).on_press(Message::AdderClose)).inert(app.adder.is_none()).into()
}

pub fn panel(app: &App) -> Element<'_, Message> {
    let sel = app.macro_at();
    let free = !app.recording;
    let read = app.keys_ready();
    let rows = column(app.state.macros.iter().enumerate().map(|(i, m)| {
        act(row![t(&m.name, 14).width(Fill), quiet(m.events.len().to_string())].align_y(Alignment::Center), list_row)
            .wide(Fill)
            .tall(ROW)
            .side(8.0)
            .row()
            .on(sel == Some(i))
            .press(free.then_some(Message::MacroSelect(i)))
            .into()
    }));
    // Always five rows tall. The bar beside it is grey until there is something to scroll.
    let list: Element<Message> = if app.state.macros.len() <= SHOWN { row![container(rows).width(Fill), idle_lane()].into() } else { scroll(LIST, rows) };
    let mut body = column![
        column![caption("Macros"), container(list).height(ROW * SHOWN as f32)].spacing(8),
        row![
            small("Add macro", plain).press((free && app.state.macros.len() < 100).then_some(Message::MacroAdd)),
            small("Delete macro", danger).press((free && read && sel.is_some()).then_some(Message::AskDeleteMacro)),
        ]
        .spacing(8),
    ]
    .spacing(12);
    if let Some(i) = sel {
        let m = &app.state.macros[i];
        let modes = column(MODES.iter().enumerate().map(|(v, name)| option(name, m.mode == v as u8, Message::MacroMode(v as u8))));
        body = body.push(space().height(0)).push(appear("modes", group("When its key is pressed", modes), BAR));
        if m.mode == 1 {
            body = body.push(appear("count", row![t("Play it", 14), number(app, COUNT_FIELD, CONTROL, m.count, Message::MacroCount), t("times", 14)].spacing(8).align_y(Alignment::Center), BAR));
        }
        if !read {
            body = body.push(prose("Connect the keyboard to delete a macro: keys point at macros by their place in this list."));
        }
    }
    scroll("macros-panel", body)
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
        let mut a = Adder { query: "a".into(), ..Default::default() };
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
        let mut a = Adder::default();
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
    fn rows_slide_to_their_new_places() {
        let now = Instant::now();
        let mut r = Rows::default();
        r.follow(Some(0), 4, now);
        assert!(!r.moving(now), "opening a macro moves nothing");
        r.dragged(0, 2, now);
        // Each is still drawn where it was.
        assert_eq!([0, 1, 2, 3].map(|k| r.at(k, now).0), [1.0, 1.0, -2.0, 0.0]);
        assert!(!r.moving(now + ms(200)));
        r.dragged(2, 0, now + ms(200));
        assert_eq!([0, 1, 2, 3].map(|k| r.at(k, now + ms(200)).0), [2.0, -1.0, -1.0, 0.0]);
        r.removed(1, now + ms(400));
        assert_eq!([0, 1, 2].map(|k| r.at(k, now + ms(400)).0), [0.0, 1.0, 1.0]);
    }

    #[test]
    fn a_new_event_lights_up_and_an_opened_macro_does_not() {
        let now = Instant::now();
        let mut r = Rows::default();
        r.follow(Some(0), 2, now);
        r.follow(Some(0), 3, now);
        assert_eq!([0, 1, 2].map(|k| r.at(k, now).1), [0.0, 0.0, 1.0]);
        assert_eq!(r.at(2, now + ms(301)).1, 0.0);
        r.follow(Some(1), 5, now);
        assert!((0..5).all(|k| r.at(k, now).1 == 0.0));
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
