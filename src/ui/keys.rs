//! The Keys page's right panel: what the selected keys do, and the picker that changes it.

use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Alignment, Element, Fill};

use super::board::changeable;
use super::style::*;
use super::{App, Message, index};
use crate::proto::codes::{CHOICES, Category, label, matches};
use crate::proto::{Action, KEYS, Layer, LayerId, PhysKey};

/// Puts `a` on every selected key (indices into KEYS) that can be changed.
pub fn apply(edit: &mut Layer, keys: &[usize], a: Action) {
    for k in keys.iter().map(|&i| &KEYS[i]).filter(|k| changeable(k)) {
        edit.0[k.index()] = a;
    }
}

/// The layers Save sends: read from the keyboard this connection, and changed since.
pub fn layers_to_save(keyboard: &[Option<Layer>; 2], edit: &[Option<Layer>; 2]) -> Vec<(LayerId, Layer)> {
    [LayerId::Main, LayerId::Fn]
        .into_iter()
        .zip(keyboard.iter().zip(edit))
        .filter_map(|(id, (k, e))| match (k, e) {
            (Some(k), Some(e)) if k != e => Some((id, e.clone())),
            _ => None,
        })
        .collect()
}

/// A key's own name, from what it does out of the box ("Caps Lock").
fn name(k: &PhysKey) -> String {
    match k.default {
        Action::Default => k.legend.replace('\n', " "),
        a => label(a, &[]),
    }
}

/// What a slot makes the key do, spelling out "Default".
fn does(k: &PhysKey, id: LayerId, a: Action, names: &[String]) -> String {
    match (a, id) {
        (Action::Default, LayerId::Main) => name(k),
        (Action::Default, LayerId::Fn) => k.fn_legend.replace('\n', " "),
        (a, _) => label(a, names),
    }
}

const CATEGORIES: [Category; 7] =
    [Category::LettersNumbers, Category::FKeysNav, Category::Modifiers, Category::Numpad, Category::Media, Category::Mouse, Category::Macros];

pub fn panel(app: &App) -> Element<'_, Message> {
    let id = app.layer;
    let Some(layer) = &app.edit[index(id)] else { return space().into() };
    let names: Vec<String> = app.state.macros.iter().map(|m| m.name.clone()).collect();
    let keys: Vec<&PhysKey> = app.selected.iter().map(|&i| &KEYS[i]).collect();
    let layer_name = if id == LayerId::Main { "Main layer" } else { "Fn layer" };
    let reset = button(text("Reset keyboard…").size(13.5)).style(plain).padding([6, 14]).on_press(Message::AskReset);

    if keys.is_empty() {
        return column![text("Click a key to change what it does.").size(13.5).color(MUTED), space().height(Fill), reset].spacing(14).into();
    }
    let title = match keys.as_slice() {
        [k] => format!("{} key", name(k)),
        many => format!("{} keys", many.len()),
    };
    let current: Vec<Action> = keys.iter().map(|k| layer.0[k.index()]).collect();
    let now = if current.iter().all(|a| *a == current[0]) { does(keys[0], id, current[0], &names) } else { "Different things".into() };
    let restorable = current.iter().any(|a| *a != Action::Default);

    let heading = column![text(title).font(SEMIBOLD).size(19), text(layer_name).size(13.5).color(MUTED)].spacing(2);
    let now_card = container(
        row![
            column![text("Does now").size(12.5).color(MUTED), text(now).font(SEMIBOLD).size(15)].spacing(1),
            space().width(Fill),
            button(text("Restore default").size(13).font(SEMIBOLD))
                .style(plain)
                .padding([6, 12])
                .on_press_maybe(restorable.then_some(Message::Pick(Action::Default))),
        ]
        .align_y(Alignment::Center)
        .spacing(8),
    )
    .padding([10, 12])
    .style(card);

    let search = text_input("Search, e.g. volume, mouse, macro", &app.search)
        .on_input(Message::Search)
        .padding([9, 12])
        .size(14)
        .style(|_, status| text_input::Style {
            background: DESK.into(),
            border: iced::Border { color: if matches!(status, text_input::Status::Focused { .. }) { SIGNAL } else { LINE }, width: 1.0, radius: 8.0.into() },
            icon: MUTED,
            placeholder: MUTED,
            value: TEXT,
            selection: iced::Color { a: 0.35, ..SIGNAL },
        });

    let chips = row(CATEGORIES.iter().map(|&c| {
        let on = app.search.trim().is_empty() && app.category == c;
        button(text(c.title()).size(13).font(MEDIUM))
            .padding([4, 10])
            .style(move |_, status| chip(on)(status))
            .on_press(Message::Category(c))
            .into()
    }))
    .spacing(6)
    .wrap()
    .vertical_spacing(6);

    // Every offered action, filtered by the search words or else by the chosen category.
    let macros: Vec<(String, Action)> = app
        .state
        .macros
        .iter()
        .enumerate()
        .map(|(i, m)| (format!("Macro: {}", m.name), Action::Macro { index: i as u8, mode: m.mode, count: m.count }))
        .collect();
    let query = app.search.trim();
    let offered: Vec<(String, Action)> = if query.is_empty() {
        if app.category == Category::Macros {
            macros
        } else {
            CHOICES.iter().filter(|c| c.category == app.category).map(|c| (c.label.to_string(), c.action)).collect()
        }
    } else {
        let q = query.to_lowercase();
        CHOICES
            .iter()
            .filter(|c| matches(c, query))
            .map(|c| (c.label.to_string(), c.action))
            .chain(macros.into_iter().filter(|(n, _)| n.to_lowercase().contains(&q) || "macro".contains(&q)))
            .collect()
    };
    let list: Element<Message> = if offered.is_empty() {
        let why = if query.is_empty() { "No macros yet. Make one on the Macros page." } else { "Nothing matches. Try another word." };
        text(why).size(13.5).color(MUTED).into()
    } else {
        let rows = offered.into_iter().map(|(text_label, action)| {
            // Where else this action sits, among keys changed on this layer.
            let elsewhere = KEYS
                .iter()
                .enumerate()
                .find(|(i, k)| !app.selected.contains(i) && layer.0[k.index()] == action && action != k.default)
                .map(|(_, k)| format!("on {}", name(k)));
            let here = current.len() == 1 && current[0] == action;
            button(
                row![text(text_label).size(14), space().width(Fill), text(elsewhere.unwrap_or_default()).size(12.5).color(MUTED)]
                    .align_y(Alignment::Center),
            )
            .width(Fill)
            .padding([8, 12])
            .style(move |_, status| list_row(here)(status))
            .on_press(Message::Pick(action))
            .into()
        });
        scrollable(column(rows).spacing(1)).direction(thin()).height(Fill).into()
    };

    column![heading, now_card, search, chips, container(list).height(Fill).padding(1).style(card), reset].spacing(14).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Action, KEYS, Layer, LayerId};

    fn key(id: &str) -> usize {
        KEYS.iter().position(|k| k.id == id).unwrap()
    }

    #[test]
    fn apply_sets_all_selected() {
        let mut l = Layer::defaults();
        let mute = Action::Media(0xE2);
        apply(&mut l, &[key("caps"), key("insert")], mute);
        assert_eq!(l.0[KEYS[key("caps")].index()], mute);
        assert_eq!(l.0[KEYS[key("insert")].index()], mute);
        assert_eq!(l.0.iter().filter(|a| **a == mute).count(), 2);
    }

    #[test]
    fn apply_refuses_fn_key() {
        let mut l = Layer::defaults();
        apply(&mut l, &[key("fn"), key("q")], Action::Media(0xE2));
        assert_eq!(l.0[KEYS[key("fn")].index()], Action::Default);
        assert_eq!(l.0[KEYS[key("q")].index()], Action::Media(0xE2));
    }

    #[test]
    fn save_skips_unread_layer() {
        let base = Layer::defaults();
        let mut changed = base.clone();
        changed.0[1] = Action::Media(0xE2);
        let out = layers_to_save(&[Some(base.clone()), None], &[Some(changed.clone()), Some(changed.clone())]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, LayerId::Main);
        assert_eq!(out[0].1, changed);
    }

    #[test]
    fn save_skips_unchanged_layer() {
        let base = Layer::defaults();
        let mut changed = base.clone();
        changed.0[1] = Action::Media(0xE2);
        let out = layers_to_save(&[Some(base.clone()), Some(base.clone())], &[Some(base.clone()), Some(changed.clone())]);
        assert_eq!(out.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [LayerId::Fn]);
    }
}
