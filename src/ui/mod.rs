//! The app window: mockup A (pages on the left, keyboard in the middle, settings on the right).

mod board;
mod keys;
mod lighting;
mod style;

use std::time::{Duration, Instant};

use iced::widget::{button, canvas, center, column, container, opaque, responsive, row, space, stack, text};
use iced::{Alignment, Element, Fill, Size, Subscription, Task, clipboard, window};

use crate::device::DeviceError;
use crate::proto::codes::Category;
use crate::proto::{Action, Layer, LayerId};
use crate::store::{self, State};
use crate::worker::{Conn, Job, Reply, Worker};
use board::{Board, Glow};
use style::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Keys,
    Lighting,
    Macros,
    Screen,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Reply(Reply),
    Page(Page),
    Layer(LayerId),
    KeyClicked { key: usize, add: bool },
    UndoAll,
    CopyCommand,
    Search(String),
    Category(Category),
    /// Put this action on the selected keys.
    Pick(Action),
    Save,
    Saved(Result<(), DeviceError>),
    AskReset,
    Confirm,
    Cancel,
    ResetDone(Result<(), DeviceError>),
    SetLighting(crate::proto::lighting::Lighting),
    LightDone(Result<(), DeviceError>),
    /// Animation tick for the lighting preview.
    Frame(Instant),
}

/// A question that needs a yes before something hard to undo.
struct Dialog {
    title: &'static str,
    body: &'static str,
    yes: &'static str,
    then: Message,
}

struct App {
    worker: Worker,
    page: Page,
    conn: Conn,
    /// A probe is on its way; don't queue another.
    probing: bool,
    reading: bool,
    layer: LayerId,
    /// Each layer as last read from the keyboard; None if it couldn't be read.
    keyboard: [Option<Layer>; 2],
    /// The same layers with the changes not saved yet.
    edit: [Option<Layer>; 2],
    /// Indices into KEYS.
    selected: Vec<usize>,
    state: State,
    notice: Option<String>,
    search: String,
    category: Category,
    dialog: Option<Dialog>,
    /// A write is on its way; Save waits.
    saving: bool,
    live: lighting::Live,
    started: Instant,
    /// Seconds since start, for the lighting preview.
    t: f32,
}

const RULE: &str = include_str!("../../assets/70-nd75.rules");

fn udev_command() -> String {
    format!(
        "echo '{}' | sudo tee /etc/udev/rules.d/70-nd75.rules && sudo udevadm control --reload && sudo udevadm trigger",
        RULE.trim()
    )
}

pub fn run() -> iced::Result {
    let mut app = iced::application(App::boot, App::update, App::view)
        .title("ND75")
        .theme(|_: &App| theme())
        .window(window::Settings {
            size: Size::new(1240.0, 720.0),
            min_size: Some(Size::new(1000.0, 620.0)),
            platform_specific: window::settings::PlatformSpecific { application_id: "nd75".into(), ..Default::default() },
            ..Default::default()
        })
        .default_font(BODY)
        .subscription(App::subscription);
    for f in FONTS {
        app = app.font(f);
    }
    app.run()
}

fn index(id: LayerId) -> usize {
    match id {
        LayerId::Main => 0,
        LayerId::Fn => 1,
    }
}

/// How many key slots differ from what the keyboard holds, over the layers that were read.
fn pending(keyboard: &[Option<Layer>; 2], edit: &[Option<Layer>; 2]) -> usize {
    keyboard
        .iter()
        .zip(edit)
        .filter_map(|(k, e)| Some(k.as_ref()?.0.iter().zip(e.as_ref()?.0.iter()).filter(|(a, b)| a != b).count()))
        .sum()
}

impl App {
    fn boot() -> (App, Task<Message>) {
        let app = App {
            worker: Worker::start(),
            page: Page::Keys,
            conn: Conn::Missing,
            probing: true,
            reading: false,
            layer: LayerId::Main,
            keyboard: [None, None],
            edit: [None, None],
            selected: vec![],
            state: store::load(&store::config_dir()),
            notice: None,
            search: String::new(),
            category: Category::LettersNumbers,
            dialog: None,
            saving: false,
            live: lighting::Live::default(),
            started: Instant::now(),
            t: 0.0,
        };
        let probe = app.ask(Job::Probe);
        (app, probe)
    }

    fn ask(&self, job: Job) -> Task<Message> {
        Task::perform(self.worker.request(job), Message::Reply)
    }

    fn connected(&self) -> bool {
        matches!(self.conn, Conn::Connected { .. })
    }

    fn subscription(&self) -> Subscription<Message> {
        let probe = iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick);
        if self.page == Page::Lighting {
            Subscription::batch([probe, iced::time::every(Duration::from_millis(33)).map(Message::Frame)])
        } else {
            probe
        }
    }

    fn write_lighting(&self, l: crate::proto::lighting::Lighting) -> Task<Message> {
        Task::perform(self.worker.request(Job::WriteLighting(l)), |r| match r {
            Reply::Done(r) => Message::LightDone(r),
            _ => Message::LightDone(Ok(())),
        })
    }

    fn remember(&mut self) {
        if let Err(e) = store::save(&store::config_dir(), &self.state) {
            self.notice = Some(format!("Couldn't save the app's settings: {e}"));
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick if !self.probing => {
                self.probing = true;
                return self.ask(Job::Probe);
            }
            Message::Tick => {}
            Message::Reply(Reply::Status(conn)) => {
                self.probing = false;
                let fresh = !self.connected() && matches!(conn, Conn::Connected { .. });
                self.conn = conn;
                if fresh {
                    self.reading = true;
                    return self.ask(Job::ReadAll);
                }
            }
            Message::Reply(Reply::Layers { main, fn_ }) => {
                self.reading = false;
                for (i, read) in [main, fn_].into_iter().enumerate() {
                    match read {
                        Ok(layer) => {
                            // Changes made before a reconnect stay, so Save can be retried.
                            if self.edit[i].is_none() {
                                self.edit[i] = Some(layer.clone());
                            }
                            self.keyboard[i] = Some(layer);
                        }
                        Err(e) => {
                            self.keyboard[i] = None;
                            self.notice = Some(format!("Couldn't read the {}: {e}", if i == 0 { "main layer" } else { "Fn layer" }));
                        }
                    }
                }
            }
            Message::Reply(Reply::Done(_)) => {}
            Message::Page(p) => self.page = p,
            Message::Layer(id) => self.layer = id,
            Message::KeyClicked { key, add } => {
                if add {
                    if let Some(at) = self.selected.iter().position(|&k| k == key) {
                        self.selected.remove(at);
                    } else {
                        self.selected.push(key);
                    }
                } else {
                    self.selected = vec![key];
                }
            }
            Message::UndoAll => {
                self.edit = self.keyboard.clone();
                self.notice = None;
            }
            Message::CopyCommand => return clipboard::write(udev_command()),
            Message::Search(s) => self.search = s,
            Message::Category(c) => {
                self.category = c;
                self.search.clear();
            }
            Message::Pick(a) => {
                if let Some(edit) = &mut self.edit[index(self.layer)] {
                    keys::apply(edit, &self.selected, a);
                }
            }
            Message::Save => {
                let jobs = keys::layers_to_save(&self.keyboard, &self.edit);
                if jobs.is_empty() || self.saving {
                    return Task::none();
                }
                self.saving = true;
                self.notice = Some("Saving…".into());
                let worker = self.worker.clone();
                return Task::perform(
                    async move {
                        for (id, layer) in jobs {
                            if let Reply::Done(Err(e)) = worker.request(Job::WriteLayer(id, layer)).await {
                                return Err(e);
                            }
                        }
                        Ok(())
                    },
                    Message::Saved,
                );
            }
            Message::Saved(result) => {
                self.saving = false;
                match result {
                    // Read back, so the screen shows what the keyboard really holds now.
                    Ok(()) => {
                        self.notice = Some("Saved to keyboard".into());
                        self.reading = true;
                        return self.ask(Job::ReadAll);
                    }
                    Err(e) => self.notice = Some(format!("Couldn't save: {e}")),
                }
            }
            Message::AskReset => {
                self.dialog = Some(Dialog {
                    title: "Reset the keyboard?",
                    body: "Reset all keys on both layers to the factory layout? Your key changes on the keyboard are lost.",
                    yes: "Reset keyboard",
                    then: Message::Confirm,
                })
            }
            Message::Cancel => self.dialog = None,
            Message::Confirm => {
                self.dialog = None;
                self.saving = true;
                self.notice = Some("Resetting…".into());
                let worker = self.worker.clone();
                return Task::perform(
                    async move {
                        for id in [LayerId::Main, LayerId::Fn] {
                            if let Reply::Done(Err(e)) = worker.request(Job::WriteLayer(id, Layer::defaults())).await {
                                return Err(e);
                            }
                        }
                        Ok(())
                    },
                    Message::ResetDone,
                );
            }
            Message::SetLighting(l) => {
                self.state.effect = l.effect;
                self.state.lighting[l.effect as usize] = l;
                self.remember();
                // Newest change wins: write now, or after the write in flight.
                if let Some(l) = self.connected().then(|| self.live.queue(l)).flatten() {
                    return self.write_lighting(l);
                }
            }
            Message::LightDone(result) => {
                if let Err(e) = result {
                    self.notice = Some(format!("Couldn't change the lighting: {e}"));
                }
                if let Some(next) = self.live.done() {
                    return self.write_lighting(next);
                }
            }
            Message::Frame(now) => self.t = (now - self.started).as_secs_f32(),
            Message::ResetDone(result) => {
                self.saving = false;
                match result {
                    Ok(()) => {
                        self.notice = Some("The keyboard is back to its factory layout".into());
                        self.edit = [None, None];
                        self.selected.clear();
                        self.reading = true;
                        return self.ask(Job::ReadAll);
                    }
                    Err(e) => self.notice = Some(format!("Couldn't reset: {e}")),
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let top = container(
            row![
                text("ND75").font(SEMIBOLD).size(15),
                space().width(Fill),
                button(text("Import").size(13.5)).style(plain).padding([5, 12]),
                button(text("Export").size(13.5)).style(plain).padding([5, 12]),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .height(46)
        .padding([0, 16])
        .align_y(Alignment::Center)
        .style(fill(BAR));

        let middle: Element<Message> = match &self.conn {
            Conn::Connected { .. } => row![self.center(), vrule(), self.inspector()].into(),
            Conn::Missing => self.away(DeviceError::NotFound, false),
            Conn::NoPermission => self.away(DeviceError::NoPermission, true),
        };

        let base = column![top, hrule(), row![self.rail(), vrule(), middle].height(Fill), hrule(), self.status()];
        match &self.dialog {
            None => base.into(),
            Some(d) => {
                let card = container(
                    column![
                        text(d.title).font(SEMIBOLD).size(19),
                        text(d.body).size(14).color(MUTED),
                        row![
                            space().width(Fill),
                            button(text("Cancel").size(13.5).font(SEMIBOLD)).style(plain).padding([7, 14]).on_press(Message::Cancel),
                            button(text(d.yes).size(13.5).font(SEMIBOLD)).style(danger).padding([7, 14]).on_press(d.then.clone()),
                        ]
                        .spacing(10),
                    ]
                    .spacing(14),
                )
                .max_width(440)
                .padding(22)
                .style(dialog);
                let scrim = container(center(card)).style(fill(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.45)));
                stack![base, opaque(scrim)].into()
            }
        }
    }

    fn rail(&self) -> Element<'_, Message> {
        let link = |page: Page, name: &'static str| {
            button(text(name).font(MEDIUM).size(15)).width(Fill).padding([9, 12]).style(tab(self.page == page)).on_press(Message::Page(page))
        };
        let foot: Element<Message> = match &self.conn {
            Conn::Connected { version } => column![
                row![text("●").size(10).color(GOOD), text("Connected").size(12.5).color(MUTED)].spacing(6).align_y(Alignment::Center),
                text(format!("Firmware {version}")).size(12.5).color(MUTED),
            ]
            .into(),
            Conn::Missing => text("Not connected").size(12.5).color(MUTED).into(),
            Conn::NoPermission => text("No permission").size(12.5).color(MUTED).into(),
        };
        column![
            link(Page::Keys, "Keys"),
            link(Page::Lighting, "Lighting"),
            link(Page::Macros, "Macros"),
            link(Page::Screen, "Screen"),
            space().height(Fill),
            container(foot).padding([10, 12]),
        ]
        .spacing(3)
        .padding([14, 10])
        .width(168)
        .into()
    }

    fn center(&self) -> Element<'_, Message> {
        let content: Element<Message> = match self.page {
            Page::Keys => self.keys_center(),
            Page::Lighting => self.lighting_center(),
            _ => center(text("")).into(),
        };
        container(content).width(Fill).height(Fill).padding(24).into()
    }

    fn keys_center(&self) -> Element<'_, Message> {
        let i = index(self.layer);
        let (Some(layer), Some(baseline)) = (&self.edit[i], &self.keyboard[i]) else {
            let why = if self.reading { "Reading the keyboard…" } else { "This layer couldn't be read. Unplug the keyboard and plug it in again." };
            return center(text(why).color(MUTED)).into();
        };
        let names: Vec<String> = self.state.macros.iter().map(|m| m.name.clone()).collect();
        let (selected, id) = (&self.selected, self.layer);
        responsive(move |space| {
            let seg = |to: LayerId, name: &'static str| {
                button(text(name).font(MEDIUM).size(14)).padding([6, 18]).style(segment(id == to)).on_press(Message::Layer(to))
            };
            // Room left for the drawing after the layer switch, the hint and the gaps between them.
            let size = board::size_for(board::unit_for(Size::new(space.width, (space.height - 110.0).max(60.0))));
            let board = Board { layer, id, baseline, selected, macro_names: names.clone() };
            center(
                column![
                    container(row![seg(LayerId::Main, "Main layer"), seg(LayerId::Fn, "Fn layer")]).padding(3).style(card),
                    canvas(board).width(size.width).height(size.height),
                    text("Click a key to change what it does. Shift-click to pick several.").size(13.5).color(MUTED),
                ]
                .spacing(18)
                .align_x(Alignment::Center),
            )
            .into()
        })
        .into()
    }

    fn lighting_center(&self) -> Element<'_, Message> {
        let light = self.state.lighting[self.state.effect as usize];
        let t = self.t;
        responsive(move |space| {
            let size = board::size_for(board::unit_for(Size::new(space.width, (space.height - 60.0).max(60.0))));
            center(
                column![
                    canvas(Glow { light, t }).width(size.width).height(size.height),
                    text(lighting::caption(&light)).size(13.5).color(MUTED),
                ]
                .spacing(18)
                .align_x(Alignment::Center),
            )
            .into()
        })
        .into()
    }

    fn inspector(&self) -> Element<'_, Message> {
        let body: Element<Message> = match self.page {
            Page::Keys => keys::panel(self),
            Page::Lighting => lighting::panel(self),
            _ => space().into(),
        };
        container(body).width(330).height(Fill).padding(18).style(fill(BAR)).into()
    }

    /// Shown instead of the pages while the keyboard can't be used.
    fn away(&self, why: DeviceError, command: bool) -> Element<'_, Message> {
        let mut body = column![text(why.to_string()).font(SEMIBOLD).size(19)].spacing(12).max_width(560);
        if command {
            body = body.push(text("Run this once in a terminal. It lets your user account open the ND75 and nothing else.").size(14).color(MUTED));
            body = body.push(container(text(udev_command()).font(iced::Font::MONOSPACE).size(12.5)).padding(12).width(Fill).style(well));
            body = body.push(button(text("Copy command").size(13.5)).style(plain).padding([6, 14]).on_press(Message::CopyCommand));
        } else {
            body = body.push(text("The app finds it by itself once it's plugged in.").size(14).color(MUTED));
        }
        center(body).padding(24).into()
    }

    fn status(&self) -> Element<'_, Message> {
        let n = pending(&self.keyboard, &self.edit);
        let changes: Element<Message> = match n {
            0 => space().into(),
            1 => text("● 1 change not saved").size(13.5).font(MEDIUM).color(AMBER).into(),
            n => text(format!("● {n} changes not saved")).size(13.5).font(MEDIUM).color(AMBER).into(),
        };
        let hint = (self.page == Page::Lighting).then_some("Lighting changes show on the keyboard right away.");
        let notice = text(self.notice.clone().or(hint.map(String::from)).unwrap_or_default()).size(13).color(MUTED);
        container(
            row![
                changes,
                notice,
                space().width(Fill),
                button(text("Undo all").size(13.5).font(SEMIBOLD)).style(plain).padding([7, 14]).on_press_maybe((n > 0).then_some(Message::UndoAll)),
                button(text("Save to keyboard").size(13.5).font(SEMIBOLD))
                    .style(primary)
                    .padding([7, 14])
                    .on_press_maybe((n > 0 && self.connected() && !self.saving).then_some(Message::Save)),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .height(52)
        .padding([0, 16])
        .align_y(Alignment::Center)
        .style(fill(BAR))
        .into()
    }
}

fn hrule<'a>() -> Element<'a, Message> {
    container(space()).width(Fill).height(1).style(fill(LINE)).into()
}

fn vrule<'a>() -> Element<'a, Message> {
    container(space()).width(1).height(Fill).style(fill(LINE)).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Action;

    #[test]
    fn pending_count_counts_changed_slots() {
        let base = Layer::defaults();
        let mut changed = base.clone();
        changed.0[1] = Action::Media(0xE2);
        changed.0[20] = Action::Key { mods: 1, usage: 6 };
        let keyboard = [Some(base.clone()), Some(base.clone())];
        assert_eq!(pending(&keyboard, &[Some(base.clone()), Some(base.clone())]), 0);
        assert_eq!(pending(&keyboard, &[Some(changed.clone()), Some(base.clone())]), 2);
        assert_eq!(pending(&keyboard, &[Some(changed.clone()), Some(changed.clone())]), 4);
        // A layer that couldn't be read has nothing to compare against, so it never counts.
        assert_eq!(pending(&[None, Some(base.clone())], &[Some(changed), None]), 0);
    }
}
