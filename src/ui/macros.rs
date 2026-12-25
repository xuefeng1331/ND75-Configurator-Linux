//! The Macros page: record keystrokes with their delays, pick how a macro runs.

use std::time::Instant;

use iced::keyboard::key::Code;
use std::sync::LazyLock;

use iced::widget::{button, column, container, mouse_area, pick_list, radio, row, scrollable, space, text, text_input};
use iced::{Alignment, Element, Fill, mouse};

use super::style::*;
use super::{App, Message};
use crate::proto::codes::{CHOICES, label};
use crate::proto::hid_usage::usage_for;
use crate::proto::macros::{MAX_EVENTS, Macro, MacroEvent};
use crate::proto::{Action, Layer};

/// Run modes, listed by the value the keyboard takes.
const MODES: [&str; 5] = ["Play once", "Play several times", "Stop when pressed again", "Release to stop", "Click to play"];

/// Draft field ids of the play count and the even pause (delay fields use their event's index).
pub const COUNT_FIELD: usize = usize::MAX;
pub const EVEN_FIELD: usize = usize::MAX - 1;

/// A key the "Add" row can add, shown by name in its list.
#[derive(Clone, Copy, PartialEq)]
pub struct KeyChoice(u8);

impl std::fmt::Display for KeyChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&key_name(self.0))
    }
}

/// Every plain key and modifier from the Keys page's list, as keyboard usages.
static KEY_CHOICES: LazyLock<Vec<KeyChoice>> = LazyLock::new(|| {
    CHOICES
        .iter()
        .filter_map(|c| match c.action {
            Action::Key { mods: 0, usage } if usage != 0 => Some(KeyChoice(usage)),
            Action::Key { mods, usage: 0 } if mods.count_ones() == 1 => Some(KeyChoice(0xE0 + mods.trailing_zeros() as u8)),
            _ => None,
        })
        .collect()
});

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
fn number<'a>(app: &App, field: usize, value: impl ToString, on: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    let shown = match &app.draft {
        Some((f, s)) if *f == field => s.clone(),
        _ => value.to_string(),
    };
    text_input("", &shown).on_input(on).size(13.5).padding([3, 6]).width(52).into()
}

/// The same field, greyed out, so rows keep their height when a pause can't be edited.
fn fixed<'a>(value: impl ToString) -> Element<'a, Message> {
    text_input("", &value.to_string()).size(13.5).padding([3, 6]).width(52).into()
}

pub fn center(app: &App) -> Element<'_, Message> {
    let Some(i) = app.macro_at() else {
        return container(
            column![
                text("No macros yet").size(20).font(SEMIBOLD),
                text("A macro types a series of keystrokes when you press one key.").size(14).color(MUTED),
                button(text("Add macro").size(14).font(SEMIBOLD)).style(primary).padding([8, 18]).on_press(Message::MacroAdd),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Fill)
        .into();
    };
    let m = &app.state.macros[i];
    let editing = !app.recording;
    // Text fields are swapped for plain text while recording, so typed keys can't land in them.
    let name: Element<Message> = if editing {
        text_input("Name", &m.name).on_input(Message::MacroRename).size(18).font(SEMIBOLD).padding([6, 10]).width(280).into()
    } else {
        text(&m.name).size(20).font(SEMIBOLD).into()
    };
    let record = if app.recording {
        button(text("Stop").size(14).font(SEMIBOLD)).style(danger)
    } else {
        button(text(if m.events.is_empty() { "Record" } else { "Record again" }).size(14).font(SEMIBOLD)).style(primary)
    }
    .padding([8, 18])
    .on_press(Message::Record);

    let rows = m.events.iter().enumerate().map(|(k, e)| {
        let delay = match m.even {
            Some(ms) => fixed(ms),
            None if editing => number(app, k, e.delay_ms, move |s| Message::EventDelay(k, s)),
            None => fixed(e.delay_ms),
        };
        let mut handle = mouse_area(container(grip()).padding([6, 4]));
        if editing {
            handle = handle.on_press(Message::DragStart(k)).interaction(mouse::Interaction::Grab);
        }
        let line = row![
            handle,
            text(if e.down { "Key down" } else { "Key up" }).size(13).color(if e.down { SIGNAL } else { MUTED }).width(72),
            text(key_name(e.usage)).size(14).font(MEDIUM).width(Fill),
            text("Delay time").size(13).color(MUTED),
            delay,
            text("ms").size(13).color(MUTED),
            button(text("×").size(17)).style(plain).padding([0, 8]).on_press_maybe(editing.then_some(Message::EventDelete(k))),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding([2, 12]);
        let held = app.drag == Some(k);
        let mut area = mouse_area(container(line).style(move |t| if held { fill(SEG_ON)(t) } else { container::Style::default() })).on_enter(Message::DragOver(k));
        if app.drag.is_some() {
            area = area.interaction(mouse::Interaction::Grabbing);
        }
        area.into()
    });
    let events: Element<Message> = if m.events.is_empty() {
        let why = if app.recording { "Press the keys you want the macro to type." } else { "Nothing recorded yet. Press Record, then type the keys." };
        container(text(why).size(14).color(MUTED)).center(Fill).into()
    } else {
        scrollable(column(rows)).direction(thin()).height(Fill).into()
    };
    let count = format!("{} of {MAX_EVENTS} key events", m.events.len());
    let foot = match app.macro_note {
        Some(note) => format!("{count}. {note}"),
        None => count,
    };
    let stuck: Vec<String> = unreleased(&m.events).into_iter().map(|i| key_name(m.events[i].usage)).collect();
    let warning = (!stuck.is_empty()).then(|| text(format!("No key up after the last key down of {}: it stays held down after the macro.", stuck.join(", "))).size(13).color(AMBER));
    let room = editing && m.events.len() < MAX_EVENTS;
    let add = row![
        text("Add").size(13).color(MUTED),
        pick_list(&KEY_CHOICES[..], Some(KeyChoice(app.add_key)), |c: KeyChoice| Message::AddKey(c.0)).text_size(13.5).padding([5, 10]).width(170),
        button(text("Key down").size(13.5)).style(plain).padding([6, 12]).on_press_maybe(room.then_some(Message::AddEvent(true))),
        button(text("Key up").size(13.5)).style(plain).padding([6, 12]).on_press_maybe(room.then_some(Message::AddEvent(false))),
        space().width(Fill),
        text(foot).size(13).color(MUTED),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let choice = |label, on, msg| button(text(label).size(13.5).font(MEDIUM)).padding([6, 14]).style(segment(on)).on_press_maybe(editing.then_some(msg));
    let mut pauses = row![
        text("Key delay").size(13).color(MUTED),
        container(row![
            choice("Manual", m.even.is_none(), Message::MacroEven(None)),
            choice("Auto-Sync", m.even.is_some(), Message::MacroEven(Some(m.even.unwrap_or(10)))),
        ])
        .padding(3)
        .style(card),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if let Some(ms) = m.even {
        pauses = pauses.push(number(app, EVEN_FIELD, ms, Message::MacroEvenMs)).push(text("ms").size(13).color(MUTED));
    }
    let mut page = column![
        row![name, space().width(Fill), record].align_y(Alignment::Center),
        pauses,
        container(events).padding([6, 0]).style(card).width(Fill).height(Fill),
    ];
    // Above the Add row, so the Add buttons don't move under the pointer when it appears.
    if let Some(w) = warning {
        page = page.push(w);
    }
    container(page.push(add).spacing(14).max_width(720))
    .padding(24)
    .center_x(Fill)
    .into()
}

pub fn panel(app: &App) -> Element<'_, Message> {
    let sel = app.macro_at();
    let free = !app.recording;
    let read = app.edit.iter().all(Option::is_some);
    let rows = app.state.macros.iter().enumerate().map(|(i, m)| {
        button(row![text(&m.name).size(14).width(Fill), text(m.events.len()).size(12.5).color(MUTED)])
            .style(move |_, status| list_row(sel == Some(i))(status))
            .width(Fill)
            .padding([7, 10])
            .on_press_maybe(free.then_some(Message::MacroSelect(i)))
            .into()
    });
    let mut body = column![
        text("Macros").size(13).color(MUTED),
        column(rows).spacing(1),
        row![
            button(text("Add macro").size(13.5)).style(plain).padding([6, 12]).on_press_maybe((free && app.state.macros.len() < 100).then_some(Message::MacroAdd)),
            button(text("Delete…").size(13.5)).style(plain).padding([6, 12]).on_press_maybe((free && read && sel.is_some()).then_some(Message::AskDeleteMacro)),
        ]
        .spacing(8),
    ]
    .spacing(10);
    if let Some(i) = sel {
        let m = &app.state.macros[i];
        let modes = column(MODES.iter().enumerate().map(|(v, name)| radio(*name, v as u8, Some(m.mode), Message::MacroMode).size(16).text_size(14).spacing(8).into())).spacing(10);
        body = body.push(column![text("When its key is pressed").size(13).color(MUTED), modes].spacing(10));
        if m.mode == 1 {
            body = body.push(row![text("Play it").size(14), number(app, COUNT_FIELD, m.count, Message::MacroCount), text("times").size(14)].spacing(8).align_y(Alignment::Center));
        }
        if !read {
            body = body.push(text("Connect the keyboard to delete a macro: keys point at macros by their place in this list.").size(13).color(MUTED));
        }
    }
    body = body.push(text("To use a macro, pick it for a key on the Keys page, under Macros.").size(13).color(MUTED));
    scrollable(body.spacing(18)).direction(thin()).height(Fill).into()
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
