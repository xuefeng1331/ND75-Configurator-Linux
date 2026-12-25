//! The app window: mockup A (pages on the left, keyboard in the middle, settings on the right).

mod board;
mod color;
mod screen;
mod keys;
mod lighting;
mod macros;
mod style;

use std::time::{Duration, Instant};

use iced::widget::{button, canvas, center, column, container, opaque, pick_list, responsive, row, space, stack, text, text_input};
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

// Holds whole key layers (~0.9 KB), moved once per user action: boxing them buys nothing.
#[allow(clippy::large_enum_variant)]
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
    MacroAdd,
    MacroSelect(usize),
    MacroRename(String),
    AskDeleteMacro,
    DeleteMacro,
    /// Start or stop recording.
    Record,
    KeyEvent(iced::keyboard::key::Code, bool),
    EventDelay(usize, String),
    EventDelete(usize),
    MacroMode(u8),
    MacroCount(String),
    /// None: play the pauses as recorded; Some(ms): the same pause after every event.
    MacroEven(Option<u16>),
    MacroEvenMs(String),
    /// Save after the first-time macro warning was accepted.
    SaveNow,
    ChoosePicture,
    OriginalPicture,
    /// None when the file dialog was closed without a choice.
    PictureLoaded(Option<Result<std::sync::Arc<screen::Loaded>, String>>),
    Pan((f32, f32)),
    SendPicture,
    PictureSent(Result<(), DeviceError>),
    SyncClock,
    ClockSet(Result<(), DeviceError>),
    DragStart(usize),
    DragOver(usize),
    DragEnd,
    AddKey(u8),
    AddEvent(bool),
    LightHex(String),
    LoadSetup(String),
    /// Show the name field for "Save as…".
    NameSetup,
    SetupName(String),
    SaveSetup,
    AskDeleteSetup,
    DeleteSetup,
    Import,
    /// None when the file dialog was closed without a choice.
    Imported(Option<Result<store::Setup, String>>),
    Export,
    Exported(Option<Result<(), String>>),
    /// Try reading a layer that couldn't be read.
    ReadAgain,
    /// Undo all after the question about unsaved macros.
    UndoAllNow,
    /// Load a setup after the question about unsaved changes: the setup, "Loaded" or "Imported", and
    /// its place in the saved list.
    ApplySetup(Box<store::Setup>, &'static str, Option<usize>),
    /// The window's close button.
    CloseRequested,
    Quit,
}

/// A question that needs a yes before something hard to undo.
struct Dialog {
    title: String,
    body: String,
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
    macro_sel: usize,
    recording: bool,
    last_key: Option<Instant>,
    macro_note: Option<&'static str>,
    /// A number field being typed in: (field, text).
    draft: Option<(usize, String)>,
    /// The macros a save in flight is writing.
    writing_macros: Option<Vec<crate::proto::macros::Macro>>,
    /// The event being dragged to a new place.
    drag: Option<usize>,
    /// The key the "Add key down / up" buttons add.
    add_key: u8,
    screen: Option<std::sync::Arc<screen::Loaded>>,
    /// Where the crop sits, -1..1 each way.
    screen_offset: (f32, f32),
    /// "Opening…" while a picture is being read.
    screen_loading: Option<&'static str>,
    screen_error: Option<String>,
    /// Chunks in the picture being sent.
    sending: Option<usize>,
    /// The saved setup last loaded or saved, into state.setups.
    setup_sel: Option<usize>,
    /// The name being typed for "Save as…".
    naming: Option<String>,
    /// Where the app's settings are kept.
    config: std::path::PathBuf,
}


const RULE: &str = include_str!("../../assets/70-nd75.rules");

/// The "Save as…" name field, so it can take the keyboard focus when it opens.
const SETUP_NAME: &str = "setup-name";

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
        .exit_on_close_request(false)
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

/// A setup's two layers, in the form `edit` holds them. Only keys the user can change come from the
/// setup; every other slot (the Fn key, unused slots, the trailer) keeps what the keyboard holds.
fn setup_layers(s: &store::Setup, keyboard: &[Option<Layer>; 2]) -> [Option<Layer>; 2] {
    [LayerId::Main, LayerId::Fn].map(|id| {
        let (from, mut layer) = (s.layer(id), keyboard[index(id)].clone().unwrap_or_else(Layer::defaults));
        for k in crate::proto::KEYS.iter().filter(|k| k.changeable()) {
            layer.0[k.index()] = from.0[k.index()];
        }
        Some(layer)
    })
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
        let app = App::new(store::config_dir());
        let probe = app.ask(Job::Probe);
        (app, probe)
    }

    /// `config` is where the app's settings live: the real folder, or a temporary one in tests.
    fn new(config: std::path::PathBuf) -> App {
        let (state, kept) = store::load(&config);
        App {
            worker: Worker::start(),
            page: Page::Keys,
            conn: Conn::Missing,
            probing: true,
            reading: false,
            layer: LayerId::Main,
            keyboard: [None, None],
            edit: [None, None],
            selected: vec![],
            state,
            config,
            notice: kept.map(|p| format!("Your settings file was damaged. It was kept as {} and the app started with fresh settings.", p.display())),
            search: String::new(),
            category: Category::LettersNumbers,
            dialog: None,
            saving: false,
            live: lighting::Live::default(),
            started: Instant::now(),
            t: 0.0,
            macro_sel: 0,
            recording: false,
            last_key: None,
            macro_note: None,
            draft: None,
            writing_macros: None,
            drag: None,
            add_key: 0x04,
            screen: None,
            screen_offset: (0.0, 0.0),
            screen_loading: None,
            screen_error: None,
            sending: None,
            setup_sel: None,
            naming: None,
        }
    }

    fn ask(&self, job: Job) -> Task<Message> {
        Task::perform(self.worker.request(job), Message::Reply)
    }

    fn connected(&self) -> bool {
        matches!(self.conn, Conn::Connected { .. })
    }

    fn subscription(&self) -> Subscription<Message> {
        use iced::keyboard::{Event as Key, key::Physical};
        let mut subs = vec![iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick), window::close_requests().map(|_| Message::CloseRequested)];
        if matches!(self.page, Page::Lighting | Page::Screen) {
            subs.push(iced::time::every(Duration::from_millis(33)).map(Message::Frame));
        }
        if self.drag.is_some() {
            subs.push(iced::event::listen_with(|e, _, _| match e {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Message::DragEnd),
                _ => None,
            }));
        }
        if self.recording {
            subs.push(iced::event::listen_with(|e, _, _| match e {
                iced::Event::Keyboard(Key::KeyPressed { physical_key: Physical::Code(c), repeat: false, .. }) => Some(Message::KeyEvent(c, true)),
                iced::Event::Keyboard(Key::KeyReleased { physical_key: Physical::Code(c), .. }) => Some(Message::KeyEvent(c, false)),
                _ => None,
            }));
        }
        Subscription::batch(subs)
    }

    fn macro_at(&self) -> Option<usize> {
        (!self.state.macros.is_empty()).then(|| self.macro_sel.min(self.state.macros.len() - 1))
    }

    /// Key slots that differ from the keyboard, plus one if the macros do.
    fn changes(&self) -> usize {
        pending(&self.keyboard, &self.edit) + usize::from(self.macros_unsaved())
    }

    fn macros_unsaved(&self) -> bool {
        self.state.macros != self.state.macros_on_keyboard || self.state.macros_unknown
    }

    /// A lost keyboard counts as unplugged, so the next probe that finds it reads it afresh.
    fn note_lost(&mut self, e: &DeviceError) {
        if *e == DeviceError::Disconnected {
            self.conn = Conn::Missing;
        }
    }

    /// After a failed save or reset a layer may be half-written: read the keyboard again now,
    /// or when it comes back if it was lost.
    fn reread_after(&mut self, e: &DeviceError) -> Task<Message> {
        self.note_lost(e);
        if !self.connected() {
            return Task::none();
        }
        self.reading = true;
        self.ask(Job::ReadAll)
    }

    fn sync_modes(&mut self) {
        for layer in self.edit.iter_mut().flatten() {
            macros::sync_modes(layer, &self.state.macros);
        }
    }

    fn stop_recording(&mut self) {
        if let Some(i) = self.macro_at() {
            macros::finish(&mut self.state.macros[i].events);
        }
        self.recording = false;
        self.remember();
    }

    fn write_lighting(&self, l: crate::proto::lighting::Lighting) -> Task<Message> {
        Task::perform(self.worker.request(Job::WriteLighting(l)), |r| match r {
            Reply::Done(r) => Message::LightDone(r),
            _ => Message::LightDone(Ok(())),
        })
    }

    /// Both layers have been read, so there is something to save, load over or export.
    fn keys_ready(&self) -> bool {
        self.edit.iter().all(Option::is_some)
    }

    /// Puts a setup's keys and macros in as changes not saved yet; `how` is "Loaded" or "Imported".
    fn load_setup(&mut self, s: &store::Setup, how: &str) {
        self.edit = setup_layers(s, &self.keyboard);
        self.state.macros = s.macros.clone();
        (self.macro_sel, self.recording, self.draft, self.drag) = (0, false, None, None);
        self.selected.clear();
        let next = if self.changes() == 0 { "It matches the keyboard." } else { "Press Save to keyboard to use it." };
        self.notice = Some(format!("{how} \u{201c}{}\u{201d}. {next}", s.name));
        self.remember();
    }

    /// Loads a setup, asking first if that would drop unsaved changes.
    fn confirm_load(&mut self, s: store::Setup, how: &'static str, sel: Option<usize>) -> Task<Message> {
        let macros = self.state.macros != self.state.macros_on_keyboard && self.state.macros != s.macros;
        let title = format!("Replace your changes with \u{201c}{}\u{201d}?", s.name);
        let then = Message::ApplySetup(Box::new(s), how, sel);
        if !macros && pending(&self.keyboard, &self.edit) == 0 {
            return self.update(then);
        }
        let body = if macros {
            "Key changes and macros you haven't saved to the keyboard are lost."
        } else {
            "Key changes you haven't saved to the keyboard are lost."
        };
        self.dialog = Some(Dialog { title, body: body.into(), yes: "Replace changes", then });
        Task::none()
    }

    /// The keys and macros as they stand now, unsaved changes included.
    fn current_setup(&self, name: String) -> Option<store::Setup> {
        let [Some(main), Some(fn_)] = &self.edit else { return None };
        Some(store::Setup::new(name, main, fn_, self.state.macros.clone()))
    }

    /// Writes the settings file. On failure the status bar says so, replacing any success message
    /// set just before, so set those first.
    fn remember(&mut self) {
        if let Err(e) = store::save(&self.config, &self.state) {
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
                            self.sync_modes();
                        }
                        Err(e) => {
                            self.keyboard[i] = None;
                            self.note_lost(&e);
                            self.notice = Some(format!("Couldn't read the {}: {e}", if i == 0 { "main layer" } else { "Fn layer" }));
                        }
                    }
                }
            }
            Message::Reply(Reply::Done(_)) => {}
            Message::ReadAgain if self.connected() && !self.reading && !self.saving => {
                self.reading = true;
                return self.ask(Job::ReadAll);
            }
            Message::ReadAgain => {}
            Message::CloseRequested => {
                // Macro edits are written to the settings file as they're made; only key changes live in memory.
                let keys = pending(&self.keyboard, &self.edit);
                self.dialog = Some(if self.saving || self.sending.is_some() {
                    Dialog {
                        title: "The keyboard is still saving".into(),
                        body: "Quitting now can leave it half-written. Wait a few seconds, or quit anyway.".into(),
                        yes: "Quit anyway",
                        then: Message::Quit,
                    }
                } else if keys > 0 {
                    let what = if keys == 1 { "1 key change isn't".into() } else { format!("{keys} key changes aren't") };
                    Dialog {
                        title: "Quit without saving?".into(),
                        body: format!("{what} saved to the keyboard and will be lost. Macro edits are kept for next time."),
                        yes: "Quit without saving",
                        then: Message::Quit,
                    }
                } else {
                    return iced::exit();
                });
            }
            Message::Quit => return iced::exit(),
            Message::Page(p) => {
                if self.recording {
                    self.stop_recording();
                }
                self.page = p;
            }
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
                if self.state.macros == self.state.macros_on_keyboard {
                    return self.update(Message::UndoAllNow);
                }
                self.dialog = Some(Dialog {
                    title: "Undo all changes?".into(),
                    body: "Your macros go back to the ones last saved to the keyboard. Anything you recorded or edited since then is lost.".into(),
                    yes: "Undo all",
                    then: Message::UndoAllNow,
                });
            }
            Message::UndoAllNow => {
                self.dialog = None;
                if self.recording {
                    self.stop_recording();
                }
                self.edit = self.keyboard.clone();
                self.state.macros = self.state.macros_on_keyboard.clone();
                self.draft = None;
                self.notice = None;
                self.remember();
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
                if self.state.macros != self.state.macros_on_keyboard && !self.state.macros_written_once {
                    self.dialog = Some(Dialog {
                        title: "Replace the keyboard's macros?".into(),
                        body: "Saving replaces any macros already on the keyboard (they can't be read back). Continue?".into(),
                        yes: "Save to keyboard",
                        then: Message::SaveNow,
                    });
                    return Task::none();
                }
                return self.update(Message::SaveNow);
            }
            Message::SaveNow => {
                self.dialog = None;
                if self.recording {
                    self.stop_recording();
                }
                let jobs = keys::layers_to_save(&self.keyboard, &self.edit);
                let macros = self.macros_unsaved().then(|| self.state.macros.clone());
                if (jobs.is_empty() && macros.is_none()) || self.saving {
                    return Task::none();
                }
                self.saving = true;
                self.writing_macros = macros.clone();
                self.notice = Some("Saving…".into());
                let worker = self.worker.clone();
                return Task::perform(
                    async move {
                        // Macros first: the keys point at them.
                        if let Some(m) = macros
                            && let Reply::Done(Err(e)) = worker.request(Job::WriteMacros(m)).await
                        {
                            return Err(e);
                        }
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
                        if let Some(m) = self.writing_macros.take() {
                            self.state.macros_on_keyboard = m;
                            (self.state.macros_written_once, self.state.macros_unknown) = (true, false);
                            self.remember();
                        }
                        self.reading = true;
                        return self.ask(Job::ReadAll);
                    }
                    Err(e) => {
                        if self.writing_macros.take().is_some() {
                            self.state.macros_unknown = true;
                            self.remember();
                        }
                        self.notice = Some(format!("Couldn't save: {e}"));
                        return self.reread_after(&e);
                    }
                }
            }
            Message::MacroAdd => {
                let n = self.state.macros.len();
                self.state.macros.push(crate::proto::macros::Macro { name: format!("Macro {}", n + 1), events: vec![], mode: 0, count: 0, even: None });
                self.macro_sel = n;
                (self.draft, self.macro_note) = (None, None);
                self.remember();
            }
            Message::MacroSelect(i) => {
                self.macro_sel = i;
                (self.draft, self.macro_note) = (None, None);
            }
            Message::MacroRename(name) => {
                // The website allows 1 to 12 characters.
                if let Some(i) = self.macro_at()
                    && (1..=12).contains(&name.chars().count())
                {
                    self.state.macros[i].name = name;
                    self.remember();
                }
            }
            Message::AskDeleteMacro => {
                if let Some(i) = self.macro_at() {
                    let users = self
                        .edit
                        .iter()
                        .flatten()
                        .flat_map(|l| l.0.iter())
                        .filter(|a| matches!(a, crate::proto::Action::Macro { index, .. } if *index as usize == i))
                        .count();
                    let body = match users {
                        0 => "No key uses it.".to_string(),
                        1 => "1 key uses it. That key goes back to what it did by default.".to_string(),
                        n => format!("{n} keys use it. Those keys go back to what they did by default."),
                    };
                    self.dialog = Some(Dialog { title: format!("Delete \u{201c}{}\u{201d}?", self.state.macros[i].name), body, yes: "Delete macro", then: Message::DeleteMacro });
                }
            }
            Message::DeleteMacro => {
                self.dialog = None;
                if let Some(i) = self.macro_at() {
                    for layer in self.edit.iter_mut().flatten() {
                        macros::drop_macro(layer, i as u8);
                    }
                    self.state.macros.remove(i);
                    (self.draft, self.macro_note) = (None, None);
                    self.remember();
                }
            }
            Message::Record => {
                if self.recording {
                    self.stop_recording();
                } else if let Some(i) = self.macro_at() {
                    self.state.macros[i].events.clear();
                    self.recording = true;
                    (self.last_key, self.draft, self.macro_note) = (None, None, None);
                }
            }
            Message::KeyEvent(code, down) => {
                if self.recording
                    && let Some(i) = self.macro_at()
                {
                    match macros::record(&mut self.state.macros[i].events, &mut self.last_key, code, down, Instant::now()) {
                        macros::RecordResult::Added { shortened: true } => self.macro_note = Some("Delays over 255 ms were shortened to 255 ms."),
                        macros::RecordResult::Full => {
                            self.stop_recording();
                            self.macro_note = Some("Recording stopped: a macro holds at most 60 key events.");
                        }
                        _ => {}
                    }
                }
            }
            Message::EventDelay(k, s) => {
                if let Some(i) = self.macro_at()
                    && let Some(e) = self.state.macros[i].events.get_mut(k)
                {
                    if let Ok(ms) = s.parse::<u16>()
                        && (1..=255).contains(&ms)
                    {
                        e.delay_ms = ms;
                        self.remember();
                    }
                    self.draft = Some((k, s));
                }
            }
            Message::EventDelete(k) => {
                if let Some(i) = self.macro_at()
                    && k < self.state.macros[i].events.len()
                {
                    self.state.macros[i].events.remove(k);
                    self.draft = None;
                    self.remember();
                }
            }
            Message::MacroMode(mode) => {
                if let Some(i) = self.macro_at() {
                    let m = &mut self.state.macros[i];
                    // As the website does: only "Play several times" keeps a count.
                    (m.mode, m.count) = (mode, if mode == 1 { m.count.max(1) } else { 0 });
                    self.draft = None;
                    self.sync_modes();
                    self.remember();
                }
            }
            Message::ChoosePicture | Message::OriginalPicture => {
                self.screen_loading = Some("Opening…");
                self.screen_error = None;
                let original = matches!(message, Message::OriginalPicture);
                return Task::perform(
                    async move {
                        let (path, name) = if original {
                            (screen::original()?, "Original picture".to_string())
                        } else {
                            let file = rfd::AsyncFileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "gif"]).pick_file().await?;
                            (file.path().to_path_buf(), file.file_name())
                        };
                        screen::in_background(move || screen::open(&path, name).map(std::sync::Arc::new)).await
                    },
                    Message::PictureLoaded,
                );
            }
            Message::PictureLoaded(result) => {
                self.screen_loading = None;
                match result {
                    Some(Ok(p)) => (self.screen, self.screen_offset) = (Some(p), (0.0, 0.0)),
                    Some(Err(e)) => self.screen_error = Some(e),
                    None => {}
                }
            }
            Message::Pan(offset) => self.screen_offset = offset,
            Message::SendPicture => {
                if let (Some(p), true, None) = (self.screen.clone(), self.connected(), self.sending) {
                    self.sending = Some(screen::chunk_count(p.picture.frames.len()));
                    self.worker.progress.store(0, std::sync::atomic::Ordering::Relaxed);
                    self.notice = None;
                    let (offset, worker) = (self.screen_offset, self.worker.clone());
                    return Task::perform(
                        async move {
                            let chunks = screen::in_background(move || screen::chunks(&p.picture, offset)).await.unwrap_or_default();
                            match worker.request(Job::Upload(chunks)).await {
                                Reply::Done(r) => r,
                                _ => Ok(()),
                            }
                        },
                        Message::PictureSent,
                    );
                }
            }
            Message::PictureSent(result) => {
                self.sending = None;
                if let Err(e) = &result {
                    self.note_lost(e);
                }
                self.notice = Some(match result {
                    Ok(()) => "Picture sent to the keyboard".into(),
                    Err(e) => format!("Couldn't send the picture: {e}"),
                });
            }
            Message::SyncClock => {
                return Task::perform(self.worker.request(Job::SetClock), |r| {
                    Message::ClockSet(match r {
                        Reply::Done(r) => r,
                        _ => Ok(()),
                    })
                });
            }
            Message::ClockSet(result) => {
                if let Err(e) = &result {
                    self.note_lost(e);
                }
                let now = crate::proto::local_now();
                self.notice = Some(match result {
                    Ok(()) => format!("Clock set to {:02}:{:02}", now.hour, now.minute),
                    Err(e) => format!("Couldn't set the clock: {e}"),
                });
            }
            Message::DragStart(k) => {
                if !self.recording {
                    (self.drag, self.draft) = (Some(k), None);
                }
            }
            Message::DragOver(k) => {
                if let (Some(from), Some(i)) = (self.drag, self.macro_at())
                    && from != k
                    && k < self.state.macros[i].events.len()
                {
                    macros::move_event(&mut self.state.macros[i].events, from, k);
                    self.drag = Some(k);
                }
            }
            Message::DragEnd => {
                if self.drag.take().is_some() {
                    self.remember();
                }
            }
            Message::AddKey(usage) => self.add_key = usage,
            Message::AddEvent(down) => {
                if let Some(i) = self.macro_at()
                    && !self.recording
                    && self.state.macros[i].events.len() < crate::proto::macros::MAX_EVENTS
                {
                    self.state.macros[i].events.push(crate::proto::macros::MacroEvent { usage: self.add_key, down, delay_ms: 10 });
                    self.draft = None;
                    self.remember();
                }
            }
            Message::LightHex(s) => {
                let mut task = Task::none();
                if let Some(rgb) = color::parse_hex(&s) {
                    let l = self.state.lighting[self.state.effect as usize];
                    task = self.update(Message::SetLighting(crate::proto::lighting::Lighting { rgb, ..l }));
                }
                self.draft = Some((lighting::HEX_FIELD, s));
                return task;
            }
            Message::MacroEven(even) => {
                if let Some(i) = self.macro_at() {
                    self.state.macros[i].even = even;
                    self.draft = None;
                    self.remember();
                }
            }
            Message::MacroEvenMs(s) => {
                if let Some(i) = self.macro_at() {
                    if let Ok(ms) = s.parse::<u16>()
                        && (1..=255).contains(&ms)
                    {
                        self.state.macros[i].even = Some(ms);
                        self.remember();
                    }
                    self.draft = Some((macros::EVEN_FIELD, s));
                }
            }
            Message::MacroCount(s) => {
                if let Some(i) = self.macro_at() {
                    if let Ok(n) = s.parse::<u8>()
                        && n >= 1
                    {
                        self.state.macros[i].count = n;
                        self.sync_modes();
                        self.remember();
                    }
                    self.draft = Some((macros::COUNT_FIELD, s));
                }
            }
            Message::AskReset => {
                self.dialog = Some(Dialog {
                    title: "Reset the keyboard?".into(),
                    body: "Reset all keys on both layers to the factory layout? Your key changes on the keyboard are lost.".into(),
                    yes: "Reset keyboard",
                    then: Message::Confirm,
                })
            }
            Message::Cancel => (self.dialog, self.naming) = (None, None),
            Message::LoadSetup(name) => {
                if let (true, Some(i)) = (self.keys_ready(), self.state.setups.iter().position(|s| s.name == name)) {
                    return self.confirm_load(self.state.setups[i].clone(), "Loaded", Some(i));
                }
            }
            Message::NameSetup => {
                self.naming = Some(self.setup_sel.map(|i| self.state.setups[i].name.clone()).unwrap_or_default());
                use iced::widget::operation::{focus, move_cursor_to_end};
                return focus(SETUP_NAME).chain(move_cursor_to_end(SETUP_NAME));
            }
            Message::SetupName(s) => self.naming = Some(s),
            Message::SaveSetup => {
                let name = self.naming.as_deref().unwrap_or_default().trim().to_string();
                if let (false, Some(s)) = (name.is_empty(), self.current_setup(name.clone())) {
                    let i = match self.state.setups.iter().position(|x| x.name == name) {
                        Some(i) => {
                            self.state.setups[i] = s;
                            i
                        }
                        None => {
                            self.state.setups.push(s);
                            self.state.setups.len() - 1
                        }
                    };
                    (self.setup_sel, self.naming) = (Some(i), None);
                    self.notice = Some(format!("Saved \u{201c}{name}\u{201d} in this app"));
                    self.remember();
                }
            }
            Message::AskDeleteSetup => {
                if let Some(i) = self.setup_sel {
                    self.dialog = Some(Dialog {
                        title: format!("Delete \u{201c}{}\u{201d}?", self.state.setups[i].name),
                        body: "The setup is removed from this app. The keyboard and your current changes stay as they are.".into(),
                        yes: "Delete setup",
                        then: Message::DeleteSetup,
                    });
                }
            }
            Message::DeleteSetup => {
                self.dialog = None;
                if let Some(i) = self.setup_sel.take() {
                    let s = self.state.setups.remove(i);
                    self.notice = Some(format!("Deleted \u{201c}{}\u{201d}", s.name));
                    self.remember();
                }
            }
            Message::Import => {
                return Task::perform(
                    async {
                        let file = rfd::AsyncFileDialog::new().add_filter("ND75 setup", &["json"]).pick_file().await?;
                        Some(store::import_setup(file.path()))
                    },
                    Message::Imported,
                );
            }
            Message::Imported(Some(Ok(s))) => {
                if self.keys_ready() {
                    return self.confirm_load(s, "Imported", None);
                }
            }
            Message::ApplySetup(s, how, sel) => {
                self.dialog = None;
                self.load_setup(&s, how);
                self.setup_sel = sel;
            }
            Message::Imported(Some(Err(e))) => self.notice = Some(e),
            Message::Imported(None) | Message::Exported(None) => {}
            Message::Export => {
                let name = self.setup_sel.map_or("ND75 setup".into(), |i| self.state.setups[i].name.clone());
                if let Some(s) = self.current_setup(name) {
                    return Task::perform(
                        async move {
                            let file = rfd::AsyncFileDialog::new().add_filter("ND75 setup", &["json"]).set_file_name(format!("{}.json", s.name)).save_file().await?;
                            Some(store::export_setup(file.path(), &s).map_err(|e| e.to_string()))
                        },
                        Message::Exported,
                    );
                }
            }
            Message::Exported(Some(r)) => {
                self.notice = Some(match r {
                    Ok(()) => "Setup exported".into(),
                    Err(e) => format!("Couldn't export: {e}"),
                })
            }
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
                if matches!(self.draft, Some((f, _)) if f == lighting::HEX_FIELD) {
                    self.draft = None;
                }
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
                    self.note_lost(&e);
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
                    Err(e) => {
                        self.notice = Some(format!("Couldn't reset: {e}"));
                        return self.reread_after(&e);
                    }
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
                self.setups(),
                space().width(6),
                button(text("Import").size(13.5)).style(plain).padding([5, 12]).on_press_maybe(self.keys_ready().then_some(Message::Import)),
                button(text("Export").size(13.5)).style(plain).padding([5, 12]).on_press_maybe(self.keys_ready().then_some(Message::Export)),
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
                        text(&d.title).font(SEMIBOLD).size(19),
                        text(&d.body).size(14).color(MUTED),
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

    /// The saved-setups list with Save as… and Delete, or the name field while saving.
    fn setups(&self) -> Element<'_, Message> {
        let small = |label: &'static str, on: Option<Message>| button(text(label).size(13.5)).style(plain).padding([5, 12]).on_press_maybe(on);
        match &self.naming {
            Some(name) => row![
                text_input("Name this setup", name).id(SETUP_NAME).on_input(Message::SetupName).on_submit(Message::SaveSetup).size(13.5).padding([5, 10]).width(200).style(field),
                small("Save", (!name.trim().is_empty()).then_some(Message::SaveSetup)),
                small("Cancel", Some(Message::Cancel)),
            ],
            None => {
                let names: Vec<String> = self.state.setups.iter().map(|s| s.name.clone()).collect();
                let chosen = self.setup_sel.map(|i| self.state.setups[i].name.clone());
                row![
                    pick_list(names, chosen, Message::LoadSetup).placeholder("Saved setups").text_size(13.5).padding([5, 10]).width(200),
                    small("Save as…", self.keys_ready().then_some(Message::NameSetup)),
                    small("Delete", self.setup_sel.map(|_| Message::AskDeleteSetup)),
                ]
            }
        }
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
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
            Page::Macros => macros::center(self),
            Page::Screen => screen::center(self),
        };
        container(content).width(Fill).height(Fill).padding(24).into()
    }

    fn keys_center(&self) -> Element<'_, Message> {
        let i = index(self.layer);
        let (Some(layer), Some(baseline)) = (&self.edit[i], &self.keyboard[i]) else {
            if self.reading {
                return center(text("Reading the keyboard…").color(MUTED)).into();
            }
            return center(
                column![
                    text("This layer couldn't be read.").color(MUTED),
                    button(text("Read again").size(13.5)).style(plain).padding([6, 14]).on_press(Message::ReadAgain),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .into();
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
                    text(if id == LayerId::Fn {
                        "Fn combinations stop working? Press Fn+Win once to put the keyboard back in its normal mode."
                    } else {
                        "Click a key to change what it does. Shift-click to pick several."
                    })
                    .size(13.5)
                    .color(MUTED),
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
                canvas(Glow { light, t }).width(size.width).height(size.height),
            )
            .into()
        })
        .into()
    }

    fn inspector(&self) -> Element<'_, Message> {
        let body: Element<Message> = match self.page {
            Page::Keys => keys::panel(self),
            Page::Lighting => lighting::panel(self),
            Page::Macros => macros::panel(self),
            Page::Screen => screen::panel(self),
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
        let n = self.changes();
        let changes: Element<Message> = match n {
            0 => space().into(),
            1 => text("● 1 change not saved").size(13.5).font(MEDIUM).color(AMBER).into(),
            n => text(format!("● {n} changes not saved")).size(13.5).font(MEDIUM).color(AMBER).into(),
        };
        let hint = match self.page {
            _ if self.recording => Some("Recording: type the keys, then press Stop."),
            Page::Lighting => Some("Lighting changes show on the keyboard right away."),
            Page::Macros => Some("Macros go to the keyboard when you press Save."),
            Page::Screen => Some("The picture goes to the keyboard when you press Send to keyboard."),
            _ => None,
        };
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

    /// An app on a fresh settings folder of its own, connected, with both layers read as factory.
    /// Its worker never opens a keyboard, so jobs come back NotFound. Never send Message::Tick in a
    /// test: that probes, and a probe opens the real keyboard.
    fn test_app(name: &str) -> App {
        let dir = std::env::temp_dir().join(format!("nd75-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new(dir);
        app.conn = Conn::Connected { version: "V101".into() };
        app.keyboard = [Some(Layer::defaults()), Some(Layer::defaults())];
        app.edit = app.keyboard.clone();
        app
    }

    #[test]
    fn a_setup_that_could_not_be_stored_is_not_reported_saved() {
        let mut app = test_app("unwritable");
        let blocker = std::env::temp_dir().join(format!("nd75-blocker-{}", std::process::id()));
        std::fs::write(&blocker, "").unwrap();
        app.config = blocker.join("nd75"); // a folder inside a file can't be created
        let _ = app.update(Message::NameSetup);
        let _ = app.update(Message::SetupName("Work".into()));
        let _ = app.update(Message::SaveSetup);
        let notice = app.notice.clone().unwrap_or_default();
        std::fs::remove_file(blocker).unwrap();
        assert!(notice.starts_with("Couldn't save"), "{notice}");
    }

    fn one_macro() -> crate::proto::macros::Macro {
        crate::proto::macros::Macro { name: "m".into(), events: vec![], mode: 0, count: 0, even: None }
    }

    #[test]
    fn undo_all_asks_before_dropping_unsaved_macros() {
        let mut app = test_app("undo-macros");
        app.state.macros = vec![one_macro()];
        let _ = app.update(Message::UndoAll);
        assert!(app.dialog.is_some());
        assert_eq!(app.state.macros, vec![one_macro()]);
        let _ = app.update(Message::UndoAllNow);
        assert!(app.state.macros.is_empty());
    }

    #[test]
    fn undo_all_of_key_changes_needs_no_question() {
        let mut app = test_app("undo-keys");
        app.edit[0].as_mut().unwrap().0[1] = Action::Media(0xE2);
        let _ = app.update(Message::UndoAll);
        assert!(app.dialog.is_none());
        assert_eq!(app.changes(), 0);
    }

    #[test]
    fn loading_or_importing_over_unsaved_changes_asks_first() {
        let mut app = test_app("load-over");
        let setup = store::Setup::new("A".into(), &Layer::defaults(), &Layer::defaults(), vec![]);
        app.state.setups.push(setup.clone());
        app.edit[0].as_mut().unwrap().0[1] = Action::Media(0xE2);
        let _ = app.update(Message::LoadSetup("A".into()));
        assert!(app.dialog.is_some());
        assert_eq!(app.changes(), 1);
        app.dialog = None;
        let _ = app.update(Message::Imported(Some(Ok(setup))));
        assert!(app.dialog.is_some());
        assert_eq!(app.changes(), 1);
    }

    #[test]
    fn closing_with_unsaved_changes_or_mid_save_asks_first() {
        let mut app = test_app("close");
        app.edit[0].as_mut().unwrap().0[1] = Action::Media(0xE2);
        let _ = app.update(Message::CloseRequested);
        assert!(app.dialog.is_some());
        let mut app = test_app("close-busy");
        app.saving = true;
        let _ = app.update(Message::CloseRequested);
        assert!(app.dialog.is_some());
    }

    #[test]
    fn a_lost_keyboard_is_read_again_when_it_comes_back() {
        let mut app = test_app("lost");
        let _ = app.update(Message::Saved(Err(DeviceError::Disconnected)));
        assert_eq!(app.conn, Conn::Missing);
        let _ = app.update(Message::Reply(Reply::Status(Conn::Connected { version: "V101".into() })));
        assert!(app.reading, "the keyboard came back but wasn't read again");
    }

    #[test]
    fn a_failed_save_reads_the_keyboard_again() {
        let mut app = test_app("failed-save");
        let _ = app.update(Message::Saved(Err(DeviceError::BadReply("refused".into()))));
        assert!(app.reading);
        let mut app = test_app("failed-reset");
        let _ = app.update(Message::ResetDone(Err(DeviceError::BadReply("refused".into()))));
        assert!(app.reading);
    }

    #[test]
    fn an_unreadable_layer_can_be_read_again() {
        let mut app = test_app("read-again");
        app.keyboard[1] = None;
        let _ = app.update(Message::ReadAgain);
        assert!(app.reading);
    }

    #[test]
    fn macros_count_as_unsaved_after_a_failed_macro_write() {
        let mut app = test_app("macros-unknown");
        let m = crate::proto::macros::Macro { name: "m".into(), events: vec![], mode: 0, count: 0, even: None };
        (app.state.macros, app.state.macros_on_keyboard) = (vec![m.clone()], vec![]);
        app.writing_macros = Some(vec![m.clone()]);
        let _ = app.update(Message::Saved(Err(DeviceError::BadReply("refused".into()))));
        app.state.macros_on_keyboard = vec![m]; // even if the list matches, the keyboard may hold half of it
        assert_eq!(app.changes(), 1);
    }

    #[test]
    fn a_setup_never_changes_the_fn_key_or_the_trailer() {
        let fn_key = crate::proto::KEYS.iter().find(|k| k.id == "fn").unwrap().index();
        let mut main = Layer::defaults();
        main.0[fn_key] = Action::Key { mods: 0, usage: 4 };
        main.0[143] = Action::Key { mods: 0, usage: 5 };
        let setup = store::Setup::new("Odd".into(), &main, &main, vec![]);
        let keyboard = [Some(Layer::defaults()), Some(Layer::defaults())];
        let loaded = setup_layers(&setup, &keyboard);
        assert_eq!(pending(&keyboard, &loaded), 0);
    }

    #[test]
    fn setup_load_marks_pending() {
        let mut main = Layer::defaults();
        main.0[1] = Action::Media(0xE2);
        main.0[20] = Action::Key { mods: 1, usage: 6 };
        let setup = store::Setup::new("Games".into(), &main, &Layer::defaults(), vec![]);
        let keyboard = [Some(Layer::defaults()), Some(Layer::defaults())];
        assert_eq!(pending(&keyboard, &setup_layers(&setup, &keyboard)), 2);
    }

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
