//! The app window: the keyboard's own case, with the pages on the left, the keyboard in an opening in the middle
//! and its settings on the right.

mod board;
mod color;
mod desk;
mod film;
mod intro;
mod screen;
mod keys;
mod lighting;
mod macros;
mod motion;
mod style;
mod toast;

use std::time::{Duration, Instant};

use iced::widget::{canvas, center, column, container, mouse_area, opaque, responsive, row, shader, space, stack, text, text_input};
use iced::{Alignment, Animation, Element, Fill, Point, Rectangle, Size, Subscription, Task, Vector, clipboard, window};

use crate::device::DeviceError;
use crate::proto::codes::Category;
use crate::proto::{Action, Layer, LayerId};
use crate::store::{self, State};
use crate::worker::{Conn, Job, Reply, Worker};
use crate::proto::lighting::Lighting;
use board::{Blank, Board, Glow, Side};
use desk::{Desk, Sheet};
use film::Shot;
use intro::Intro;
use motion::{Over, appear, arriving, ease, popup, settling, turn, wrap};
use style::*;
use toast::{Kind, Toasts};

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
    /// Let go of the selected keys.
    Unselect,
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
    SkipIntro,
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
    Crop(crate::picture::Crop),
    SendPicture,
    /// With what to remember it by, if the app could copy it.
    PictureSent(Result<(), DeviceError>, Option<store::Sent>),
    SyncClock,
    ClockSet(Result<(), DeviceError>),
    DragStart(usize),
    DragOver(usize),
    DragEnd,
    /// The + under a macro's keys, and the popup it opens.
    AdderOpen,
    AdderClose,
    AdderSearch(String),
    AdderChoose(usize),
    /// Up or down the keys found.
    AdderStep(i32),
    /// Key down (true) or Key up.
    AdderWay(bool),
    AddEvent,
    /// The pointer came onto a message, or left it.
    ToastHold(u64, bool),
    ToastDismiss(u64),
    LightHex(String),
    /// Opens or closes the saved-setups list.
    SetupsMenu(bool),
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
#[derive(Clone)]
struct Dialog {
    title: String,
    body: String,
    yes: &'static str,
    then: Message,
}

/// What slides from one choice to the next, by its place in `App::thumbs`.
#[derive(Clone, Copy)]
enum Thumb {
    Layer,
    Delay,
    Way,
    Direction,
    Multicolour,
    Page,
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
    toasts: Toasts,
    /// The time the window is drawn for.
    now: Instant,
    thumbs: [Animation<f32>; 6],
    /// The question and the key picker, drawn until they have left.
    dialog_over: Over<Dialog>,
    adder_over: Over<macros::Adder>,
    setups_open: bool,
    setups_over: Over<()>,
    /// The caps coming up out of the blank board once their layer is read.
    awake: Animation<bool>,
    /// The light the drawing shows, the one it fades from, and how much of that is left.
    light: Lighting,
    light_was: Lighting,
    light_left: Animation<f32>,
    /// The open macro's rows, sliding.
    rows: macros::Rows,
    /// The last count of unsaved changes, still shown while it fades out.
    last_changes: usize,
    /// The first look for the keyboard is done.
    looked: bool,
    /// The loading screen.
    intro: Intro,
    search: String,
    category: Category,
    dialog: Option<Dialog>,
    /// A write is on its way; Save waits.
    saving: bool,
    live: lighting::Live,
    started: Instant,
    /// Seconds since start, for the lighting preview.
    t: f32,
    /// The macro that is open; none until one is clicked.
    macro_sel: Option<usize>,
    recording: bool,
    last_key: Option<Instant>,
    /// A number field being typed in: (field, text).
    draft: Option<(usize, String)>,
    /// The macros a save in flight is writing.
    writing_macros: Option<Vec<crate::proto::macros::Macro>>,
    /// The event being dragged to a new place.
    drag: Option<usize>,
    /// The + popup, while it is open.
    adder: Option<macros::Adder>,
    screen: Option<std::sync::Arc<screen::Loaded>>,
    screen_crop: crate::picture::Crop,
    /// "Opening…" while a picture is being read.
    screen_loading: Option<&'static str>,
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
        let mut toasts = Toasts::default();
        if let Some(p) = kept {
            toasts.push(Kind::Warning, format!("Your settings file was damaged. It was kept as {} and the app started with fresh settings.", p.display()));
        }
        let now = Instant::now();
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
            toasts,
            now,
            thumbs: std::array::from_fn(|_| settling(0.0)),
            dialog_over: Over::new(),
            adder_over: Over::new(),
            setups_open: false,
            setups_over: Over::new(),
            awake: arriving(false),
            light: Lighting::default_for(crate::proto::lighting::OFF),
            light_was: Lighting::default_for(crate::proto::lighting::OFF),
            light_left: settling(0.0),
            rows: Default::default(),
            last_changes: 0,
            looked: false,
            intro: if *motion::STILL { Intro::over() } else { Intro::default() },
            search: String::new(),
            category: Category::LettersNumbers,
            dialog: None,
            saving: false,
            live: lighting::Live::default(),
            started: now,
            t: 0.0,
            macro_sel: None,
            recording: false,
            last_key: None,
            draft: None,
            writing_macros: None,
            drag: None,
            adder: None,
            screen: None,
            screen_crop: Default::default(),
            screen_loading: None,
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
        if self.ticking() {
            subs.push(iced::time::every(Duration::from_millis(33)).map(Message::Frame));
        }
        // Every frame while something moves; now and then while messages only wait for their time.
        if self.moving() {
            subs.push(window::frames().map(Message::Frame));
        } else if !self.toasts.is_empty() {
            subs.push(iced::time::every(Duration::from_millis(100)).map(Message::Frame));
        }
        if !self.intro.done() {
            subs.push(iced::event::listen_with(|e, _, _| match e {
                iced::Event::Keyboard(Key::KeyPressed { .. }) | iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => Some(Message::SkipIntro),
                _ => None,
            }));
        } else if self.dialog.is_some() || self.naming.is_some() || self.setups_open {
            subs.push(iced::event::listen_with(|e, _, _| match e {
                iced::Event::Keyboard(Key::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), .. }) => Some(Message::Cancel),
                _ => None,
            }));
        } else if self.adder.is_some() {
            use iced::keyboard::key::Named;
            subs.push(iced::event::listen_with(|e, _, _| match e {
                iced::Event::Keyboard(Key::KeyPressed { key: iced::keyboard::Key::Named(k), .. }) => match k {
                    Named::ArrowUp => Some(Message::AdderStep(-1)),
                    Named::ArrowDown => Some(Message::AdderStep(1)),
                    Named::Escape => Some(Message::AdderClose),
                    _ => None,
                },
                _ => None,
            }));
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

    /// The open macro.
    fn macro_at(&self) -> Option<usize> {
        self.macro_sel.filter(|&i| i < self.state.macros.len())
    }

    /// Where a switch's thumb is now, in segments.
    fn thumb(&self, which: Thumb) -> f32 {
        self.thumbs[which as usize].interpolate_with(|at| at, self.now)
    }

    /// Goes on with the loading screen, never past what has really been read.
    fn play(&mut self, now: Instant) {
        if self.intro.done() {
            return;
        }
        let known = self.connected() && !self.reading;
        let read = if known { 1.0 } else { self.steps() as f32 / intro::STEPS as f32 };
        self.intro.step(now, read, known, !self.looked || self.connected());
        // Without a graphics card there's nothing to see, so nothing to wait for.
        if self.intro.time > 0.5 && !film::LIVE.load(std::sync::atomic::Ordering::Relaxed) {
            self.intro = Intro::over();
        }
    }

    /// How much has been read of the keyboard, of `intro::STEPS`.
    fn steps(&self) -> usize {
        if self.connected() { self.worker.read.load(std::sync::atomic::Ordering::Relaxed) as usize } else { 0 }
    }

    /// The preview or the picture is playing.
    fn ticking(&self) -> bool {
        match self.page {
            Page::Lighting => board::moves(&self.light),
            Page::Screen => screen::moves(self),
            _ => false,
        }
    }

    /// Something is on its way to its place: the window needs every frame.
    fn moving(&self) -> bool {
        let now = self.now;
        !self.intro.done()
            || self.toasts.moving(now)
            || self.thumbs.iter().any(|t| t.is_animating(now))
            || self.dialog_over.moving(now)
            || self.adder_over.moving(now)
            || self.setups_over.moving(now)
            || self.awake.is_animating(now)
            || self.light_left.is_animating(now)
            || self.rows.moving(now)
    }

    /// Sends everything that moves to where it belongs now; what is on its way turns round from where it is.
    fn settle(&mut self) {
        let now = self.now;
        let open = self.macro_at().map(|i| &self.state.macros[i]);
        let light = self.state.lighting[self.state.effect as usize];
        let direction = crate::proto::lighting::EFFECTS[light.effect as usize].directions.iter().position(|d| d.0 == light.direction);
        // A popup on its way out keeps the switch it had.
        let up = open.zip(self.adder.as_ref()).map(|(m, a)| usize::from(!a.down(&m.events)));
        let to = [
            Some(index(self.layer)),
            Some(usize::from(open.is_some_and(|m| m.even.is_some()))),
            up,
            Some(direction.unwrap_or(0)),
            Some(usize::from(light.multicolor)),
            Some(self.page as usize),
        ];
        let events = open.map_or(0, |m| m.events.len());
        for (thumb, to) in self.thumbs.iter_mut().zip(to) {
            if let Some(to) = to {
                thumb.go_mut(to as f32, now);
            }
        }
        self.dialog_over.follow(&self.dialog, now);
        self.adder_over.follow(&self.adder, now);
        self.setups_over.follow(&self.setups_open.then_some(()), now);
        self.rows.follow(self.macro_at(), events, now);
        let i = index(self.layer);
        turn(&mut self.awake, self.edit[i].is_some() && self.keyboard[i].is_some(), now);
        // The drawing is the same keyboard on both pages: its light comes on with the Lighting page.
        let light = if self.page == Page::Lighting { light } else { Lighting { effect: crate::proto::lighting::OFF, ..light } };
        if light.effect != self.light.effect {
            self.light_was = self.light;
            self.light_left = settling(1.0).go(0.0, now);
        }
        self.light = light;
        if self.changes() > 0 {
            self.last_changes = self.changes();
        }
    }

    /// Opens a macro, or none.
    fn open_macro(&mut self, i: Option<usize>) {
        (self.macro_sel, self.draft, self.drag, self.adder) = (i, None, None, None);
    }

    /// Says so if the open macro would leave a key held down.
    fn warn_stuck(&mut self) {
        if let Some(w) = self.macro_at().and_then(|i| macros::stuck_warning(&self.state.macros[i])) {
            self.toasts.push(Kind::Warning, w);
        }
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
        self.recording = false;
        self.open_macro(None);
        self.selected.clear();
        let next = if self.changes() == 0 { "It matches the keyboard." } else { "Press Save to keyboard to use it." };
        self.toasts.push(Kind::Good, format!("{how} \u{201c}{}\u{201d}. {next}", s.name));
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

    /// Writes the settings file and says so if that fails. True if it worked.
    fn remember(&mut self) -> bool {
        let saved = store::save(&self.config, &self.state);
        if let Err(e) = &saved {
            self.toasts.push(Kind::Error, format!("Couldn't save the app's settings: {e}"));
        }
        saved.is_ok()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        self.now = Instant::now();
        // Anything done from the top bar closes the setups list that hangs from it.
        if matches!(message, Message::Cancel | Message::LoadSetup(_) | Message::NameSetup | Message::AskDeleteSetup | Message::Import | Message::Export) {
            self.setups_open = false;
        }
        let task = self.handle(message);
        self.settle();
        task
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick if !self.probing => {
                self.probing = true;
                return self.ask(Job::Probe);
            }
            Message::Tick => {}
            Message::Reply(Reply::Status(conn)) => {
                (self.probing, self.looked) = (false, true);
                let fresh = !self.connected() && matches!(conn, Conn::Connected { .. });
                self.conn = conn;
                if fresh {
                    if self.intro.cut_short() {
                        self.intro = Intro::default();
                    }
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
                            self.toasts.push(Kind::Error, format!("Couldn't read the {}: {e}", if i == 0 { "main layer" } else { "Fn layer" }));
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
                self.adder = None;
                self.toasts.page_changed();
                if let (Page::Screen, None, None, Some(last)) = (p, &self.screen, self.screen_loading, self.state.picture.clone()) {
                    self.screen_loading = Some("Opening…");
                    let file = store::picture_file(&self.config);
                    // Nobody asked for it, so a copy that can't be read brings no message.
                    return Task::perform(screen::in_background(move || screen::open(&file, last.name, last.crop).ok()), |p| Message::PictureLoaded(p.flatten().map(|p| Ok(std::sync::Arc::new(p)))));
                }
            }
            Message::Layer(id) => self.layer = id,
            Message::Unselect => self.selected.clear(),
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
                (self.draft, self.adder) = (None, None);
                self.remember();
            }
            Message::CopyCommand => return clipboard::write(udev_command()),
            Message::Search(s) => {
                self.search = s;
                return iced::widget::operation::snap_to(keys::CHOICE_LIST, iced::widget::scrollable::RelativeOffset::START);
            }
            Message::Category(c) => {
                self.category = c;
                self.search.clear();
                return iced::widget::operation::snap_to(keys::CHOICE_LIST, iced::widget::scrollable::RelativeOffset::START);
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
                self.adder = None;
                for w in macros.iter().flatten().filter_map(macros::stuck_warning) {
                    self.toasts.push(Kind::Warning, w);
                }
                self.writing_macros = macros.clone();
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
                        self.toasts.push(Kind::Good, "Saved to keyboard");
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
                        self.toasts.push(Kind::Error, format!("Couldn't save: {e}"));
                        return self.reread_after(&e);
                    }
                }
            }
            Message::MacroAdd => {
                let n = self.state.macros.len();
                self.state.macros.push(crate::proto::macros::Macro { name: format!("Macro {}", n + 1), events: vec![], mode: 0, count: 0, even: None });
                self.open_macro(Some(n));
                self.remember();
                return iced::widget::operation::snap_to_end(macros::LIST);
            }
            Message::MacroSelect(i) => {
                self.open_macro(Some(i));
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
                    self.open_macro(None);
                    self.remember();
                }
            }
            Message::Record => {
                if self.recording {
                    self.stop_recording();
                } else if let Some(i) = self.macro_at() {
                    self.state.macros[i].events.clear();
                    self.recording = true;
                    (self.last_key, self.draft, self.adder) = (None, None, None);
                    self.toasts.push(Kind::Info, "Recording. Type the keys, then press Stop.");
                }
            }
            Message::KeyEvent(code, down) => {
                if self.recording
                    && let Some(i) = self.macro_at()
                {
                    match macros::record(&mut self.state.macros[i].events, &mut self.last_key, code, down, Instant::now()) {
                        macros::RecordResult::Added { shortened: true } => self.toasts.push(Kind::Warning, "Delays over 255 ms are shortened to 255 ms."),
                        macros::RecordResult::Full => {
                            self.stop_recording();
                            self.toasts.push(Kind::Warning, "Recording stopped: a macro holds at most 60 key events.");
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
                    self.rows.removed(k, self.now);
                    self.draft = None;
                    self.remember();
                    self.warn_stuck();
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
                let original = matches!(message, Message::OriginalPicture);
                return Task::perform(
                    async move {
                        let (path, name) = if original {
                            (screen::original()?, "Original picture".to_string())
                        } else {
                            // The chooser tells PHOTO.JPG from photo.jpg, so it is given both.
                            let endings: Vec<String> = crate::picture::ENDINGS.iter().flat_map(|e| [e.to_string(), e.to_uppercase()]).collect();
                            let file = rfd::AsyncFileDialog::new().add_filter("Pictures", &endings).pick_file().await?;
                            (file.path().to_path_buf(), file.file_name())
                        };
                        screen::in_background(move || screen::open(&path, name, Default::default()).map(std::sync::Arc::new)).await
                    },
                    Message::PictureLoaded,
                );
            }
            Message::PictureLoaded(result) => {
                self.screen_loading = None;
                match result {
                    Some(Ok(p)) => (self.screen_crop, self.screen) = (p.crop, Some(p)),
                    Some(Err(e)) => self.toasts.push(Kind::Error, e),
                    None => {}
                }
            }
            Message::Crop(crop) => self.screen_crop = crop,
            Message::SendPicture => {
                if let (Some(p), true, None) = (self.screen.clone(), self.connected(), self.sending) {
                    self.sending = Some(screen::chunk_count(p.picture.frames.len()));
                    self.worker.progress.store(0, std::sync::atomic::Ordering::Relaxed);
                    let (crop, worker, dir) = (self.screen_crop, self.worker.clone(), self.config.clone());
                    return Task::perform(
                        async move {
                            let sent = store::Sent { name: p.name.clone(), crop };
                            let prepare = move || (screen::chunks(&p.picture, crop), store::copy_picture(&dir, &p.path).is_ok());
                            let (chunks, copied) = screen::in_background(prepare).await.unwrap_or_default();
                            let result = match worker.request(Job::Upload(chunks)).await {
                                Reply::Done(r) => r,
                                _ => Ok(()),
                            };
                            (result, copied.then_some(sent))
                        },
                        |(result, sent)| Message::PictureSent(result, sent),
                    );
                }
            }
            Message::PictureSent(result, sent) => {
                self.sending = None;
                let kept = store::keep_picture(&self.config, result.is_ok()).is_ok();
                if let Err(e) = &result {
                    self.note_lost(e);
                }
                match result {
                    Ok(()) => {
                        self.toasts.push(Kind::Good, "Picture sent to the keyboard");
                        self.state.picture = sent.filter(|_| kept);
                        if self.state.picture.is_none() {
                            self.toasts.push(Kind::Warning, "The app couldn't keep a copy of the picture, so it won't be here next time.");
                        }
                        self.remember();
                    }
                    Err(e) => self.toasts.push(Kind::Error, format!("Couldn't send the picture: {e}")),
                }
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
                match result {
                    Ok(()) => self.toasts.push(Kind::Good, format!("Clock set to {:02}:{:02}", now.hour, now.minute)),
                    Err(e) => self.toasts.push(Kind::Error, format!("Couldn't set the clock: {e}")),
                }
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
                    self.rows.dragged(from, k, self.now);
                    self.drag = Some(k);
                }
            }
            Message::DragEnd => {
                if self.drag.take().is_some() {
                    self.remember();
                    self.warn_stuck();
                }
            }
            Message::AdderOpen => {
                if self.macro_at().is_some() && !self.recording {
                    self.adder = Some(macros::Adder::default());
                    return iced::widget::operation::focus(macros::SEARCH);
                }
            }
            Message::AdderClose => {
                if self.adder.take().is_some() {
                    self.warn_stuck();
                }
            }
            Message::AdderSearch(query) => {
                if let Some(a) = &mut self.adder {
                    (a.query, a.at) = (query, 0);
                    return iced::widget::operation::snap_to(macros::OFFERS, iced::widget::scrollable::RelativeOffset::START);
                }
            }
            Message::AdderChoose(i) => {
                if let Some(a) = &mut self.adder {
                    a.at = i;
                }
            }
            Message::AdderStep(by) => {
                if let Some(a) = &mut self.adder {
                    let y = a.step(by);
                    return iced::widget::operation::scroll_to(macros::OFFERS, iced::widget::scrollable::AbsoluteOffset { x: 0.0, y });
                }
            }
            Message::AdderWay(down) => {
                if let Some(a) = &mut self.adder {
                    a.way = Some(down);
                }
            }
            Message::AddEvent => {
                if let (Some(i), Some(a)) = (self.macro_at(), &mut self.adder)
                    && let Some(usage) = a.key()
                    && self.state.macros[i].events.len() < crate::proto::macros::MAX_EVENTS
                {
                    let events = &mut self.state.macros[i].events;
                    events.push(crate::proto::macros::MacroEvent { usage, down: a.down(events), delay_ms: 10 });
                    // The next one is the macro's to suggest: after a key goes down, letting it go.
                    a.way = None;
                    self.draft = None;
                    self.remember();
                    use iced::widget::operation::{focus, select_all, snap_to_end};
                    // Ready for the next key: Enter lets this one go, typing replaces it.
                    return Task::batch([snap_to_end(macros::EVENTS), focus(macros::SEARCH), select_all(macros::SEARCH)]);
                }
            }
            Message::ToastHold(id, on) => self.toasts.hold(id, on),
            Message::ToastDismiss(id) => self.toasts.dismiss(id, self.now),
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
            Message::SetupsMenu(open) => self.setups_open = open,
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
                    if self.remember() {
                        self.toasts.push(Kind::Good, format!("Saved \u{201c}{name}\u{201d} in this app"));
                    }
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
                    if self.remember() {
                        self.toasts.push(Kind::Good, format!("Deleted \u{201c}{}\u{201d}", s.name));
                    }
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
            Message::Imported(Some(Err(e))) => self.toasts.push(Kind::Error, e),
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
                match r {
                    Ok(()) => self.toasts.push(Kind::Good, "Setup exported"),
                    Err(e) => self.toasts.push(Kind::Error, format!("Couldn't export: {e}")),
                }
            }
            Message::Confirm => {
                self.dialog = None;
                self.saving = true;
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
                    self.toasts.push(Kind::Error, format!("Couldn't change the lighting: {e}"));
                }
                if let Some(next) = self.live.done() {
                    return self.write_lighting(next);
                }
            }
            Message::SkipIntro => self.intro.skip = true,
            Message::Frame(now) => {
                self.play(now);
                self.t = now.saturating_duration_since(self.started).as_secs_f32();
                self.toasts.tick(self.now);
            }
            Message::ResetDone(result) => {
                self.saving = false;
                match result {
                    Ok(()) => {
                        self.toasts.push(Kind::Good, "The keyboard is back to its factory layout");
                        self.edit = [None, None];
                        self.selected.clear();
                        self.reading = true;
                        return self.ask(Job::ReadAll);
                    }
                    Err(e) => {
                        self.toasts.push(Kind::Error, format!("Couldn't reset: {e}"));
                        return self.reread_after(&e);
                    }
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let files = |name, on: Message| small(name, plain).press(self.keys_ready().then_some(on));
        // Over the page, so the setups list can hang down from it.
        let title = container(t("ND75", 16).font(SEMIBOLD)).height(CONTROL).align_y(Alignment::Center);
        let top = container(row![title, space().width(Fill), self.setups(), files("Import", Message::Import), files("Export", Message::Export)].spacing(8))
            .padding(iced::Padding { top: (BAR_HEIGHT - CONTROL) / 2.0, left: LEFT, right: RIGHT, bottom: 0.0 });
        let outside: Element<Message> = if self.setups_open {
            opaque(mouse_area(space().width(Fill).height(Fill)).on_press(Message::SetupsMenu(false)))
        } else {
            space().into()
        };

        let desk = self.desk();
        let away = |why, command| container(appear("away", self.away(why, command), desk)).padding(PAD).into();
        let page = || row![self.center(), self.inspector()].into();
        let middle: Element<Message> = match &self.conn {
            Conn::Connected { .. } => page(),
            // Not looked yet: show the page, not a "plug it in" that is gone a moment later.
            Conn::Missing if !self.looked => page(),
            Conn::Missing => away(DeviceError::NotFound, false),
            Conn::NoPermission => away(DeviceError::NoPermission, true),
        };
        let page = column![space().height(BAR_HEIGHT), row![self.rail(), middle].height(Fill), self.status()];
        // The window is one piece of metal with an opening in it.
        let metal = container(shader(Sheet { desk, alpha: 1.0 }).width(Fill).height(Fill)).style(fill(BAR));
        let base = stack![metal, page];
        let dialog: Element<Message> = match self.dialog_over.view(self.now) {
            None => space().into(),
            Some((d, open)) => {
                let body = column![
                    column![t(&d.title, 20).font(SEMIBOLD), prose(&d.body)].spacing(8),
                    row![space().width(Fill), small("Cancel", plain).press(Message::Cancel), small(d.yes, danger).press(d.then.clone())].spacing(8),
                ]
                .spacing(24)
                .width(392);
                let card = popup(body, 24.0, style::dialog, PANEL, open, 0.5);
                let shade = container(center(card)).style(fill(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.5 * open)));
                wrap(opaque(shade)).inert(self.dialog.is_none()).into()
            }
        };
        // Always the same layers, so a message or a question never resets the page under it.
        let film: Element<Message> = if self.intro.done() { space().into() } else { self.film() };
        stack![base, outside, top, self.toasts.view(self.now), dialog, film].into()
    }

    /// The loading screen, with what's being read right now and a small cap for each packet of it.
    fn film(&self) -> Element<'_, Message> {
        let a = self.intro.words();
        let read = (self.intro.read * intro::STEPS as f32) as usize;
        let words = match read {
            0 => "Finding your keyboard",
            1..=9 => "Reading the main layer",
            _ => "Reading the Fn layer",
        };
        let faded = |c: iced::Color, by: f32| iced::Color { a: by * a, ..c };
        let ticks = row((0..intro::STEPS).map(|i| {
            let (top, foot) = if i < read { (faded(CAP, 1.0), faded(color::dim(CAP, 0.62), 1.0)) } else { (faded(SEG_ON, 0.6), iced::Color::TRANSPARENT) };
            container(space()).width(12).height(9).style(move |_| container::Style { shadow: iced::Shadow { color: foot, offset: Vector::new(0.0, FOOT), blur_radius: 0.0 }, ..pill(top, 2.5) }).into()
        }))
        .spacing(4);
        let text = column![t(words, 16).font(MEDIUM).color(faded(TEXT, 1.0)), ticks].spacing(12).align_x(Alignment::Center);
        let words = container(text).center_x(Fill).align_bottom(Fill).padding(iced::Padding { bottom: 36.0, ..iced::Padding::ZERO });
        let shot = Shot { intro: self.intro, light: self.state.lighting[self.state.effect as usize] };
        let picture = stack![shader(shot).width(Fill).height(Fill), words];
        // Once the page is fading in, it can be used.
        if self.intro.ready() { picture.into() } else { opaque(picture) }
    }

    /// The saved-setups list with Save as… and Delete, or the name field while saving.
    fn setups(&self) -> Element<'_, Message> {
        let controls = match &self.naming {
            Some(name) => row![
                field(text_input("Name this setup", name).id(SETUP_NAME).on_input(Message::SetupName).on_submit(Message::SaveSetup).padding([6, 12]).width(200), 14),
                small("Save", primary).press((!name.trim().is_empty()).then_some(Message::SaveSetup)),
                small("Cancel", plain).press(Message::Cancel),
            ],
            None => {
                let chosen = self.setup_sel.map(|i| self.state.setups[i].name.as_str());
                let list = picker(chosen, "Saved setups", self.setups_open).wide(200.0).press(self.keys_ready().then_some(Message::SetupsMenu(!self.setups_open)));
                row![
                    column![list].push(self.setups_over.view(self.now).map(|(_, open)| self.setups_menu(open))).spacing(4),
                    small("Save as…", plain).press(self.keys_ready().then_some(Message::NameSetup)),
                    small("Delete", plain).press(self.setup_sel.map(|_| Message::AskDeleteSetup)),
                ]
            }
        };
        appear(self.naming.is_some(), controls.spacing(8), BAR).into()
    }

    /// The saved setups under their field, `open` of the way out.
    fn setups_menu(&self, open: f32) -> Element<'_, Message> {
        const ROW: f32 = 32.0;
        const SHOWN: usize = 8;
        let rows = column(self.state.setups.iter().enumerate().map(|(i, s)| {
            let name = container(t(&s.name, 14).wrapping(text::Wrapping::None)).width(Fill).clip(true);
            act(name, list_row).wide(Fill).tall(ROW).side(8.0).row().on(self.setup_sel == Some(i)).press(Message::LoadSetup(s.name.clone())).into()
        }));
        let list: Element<Message> = match self.state.setups.len() {
            0 => container(quiet("Nothing saved yet")).padding([6, 8]).into(),
            n if n > SHOWN => container(scroll("setups", rows)).height(ROW * SHOWN as f32).into(),
            _ => rows.into(),
        };
        let body = container(list).width(192);
        wrap(popup(opaque(body), 4.0, raised, RAISED, open, 0.0)).inert(!self.setups_open).into()
    }

    /// The pages, over a mark that slides to the open one.
    fn rail(&self) -> Element<'_, Message> {
        const LINK: f32 = 34.0;
        const GAP: f32 = 4.0;
        let link = |page: Page, name: &'static str| act(t(name, 14).font(MEDIUM), segment).wide(Fill).tall(LINK).side(8.0).row().on(self.page == page).press(Message::Page(page));
        let links = column![link(Page::Keys, "Keys"), link(Page::Lighting, "Lighting"), link(Page::Macros, "Macros"), link(Page::Screen, "Screen")].spacing(GAP);
        let mark = container(space()).width(Fill).height(LINK).style(chosen);
        let track = container(mark).padding(iced::Padding { top: (self.thumb(Thumb::Page) * (LINK + GAP)).round(), ..iced::Padding::ZERO });
        let well = container(stack![links].push_under(track)).padding(iced::Padding { bottom: 4.0 + FOOT, ..iced::Padding::new(4.0) }).style(well);
        // The names line up with the title over them.
        container(well).padding(iced::Padding { left: LEFT - 12.0, right: 12.0, ..iced::Padding::ZERO }).width(RAIL).into()
    }

    fn center(&self) -> Element<'_, Message> {
        let content: Element<Message> = match self.page {
            Page::Keys => self.keys_center(),
            Page::Lighting => self.lighting_center(),
            Page::Macros => macros::center(self),
            Page::Screen => screen::center(self),
        };
        // Keys and Lighting show the same keyboard in the same place, so it stays put between them.
        let which = match self.page {
            Page::Keys | Page::Lighting => ("board", None),
            Page::Macros => ("macros", self.macro_at()),
            Page::Screen => ("screen", None),
        };
        let page = container(wrap(container(content).width(Fill).height(Fill)).shows(motion::key(which), self.page as i32, self.desk())).padding(PAD);
        let area = mouse_area(page);
        if self.page == Page::Keys && !self.selected.is_empty() { area.on_press(Message::Unselect).into() } else { area.into() }
    }

    fn desk(&self) -> Desk {
        let away = self.looked && !self.connected();
        // The keyboard lies there on the first two pages.
        Desk { wide: away, board: if away { 0.0 } else { (2.0 - self.thumb(Thumb::Page)).clamp(0.0, 1.0) } }
    }

    fn keys_center(&self) -> Element<'_, Message> {
        let side = |id: LayerId| Some(Side { layer: self.edit[index(id)].as_ref()?, id, baseline: self.keyboard[index(id)].as_ref()? });
        let Some(now) = side(self.layer) else {
            if self.reading || !self.looked {
                return self.keys_page(|u| canvas(Blank { u }), Some("Reading the keyboard…"));
            }
            let words = column![t("This layer couldn't be read.", 14).color(MUTED), small("Read again", plain).press(Message::ReadAgain)].spacing(16).align_x(Alignment::Center);
            return center(words).into();
        };
        let names: std::rc::Rc<[String]> = self.state.macros.iter().map(|m| m.name.clone()).collect();
        let selected = &self.selected;
        // The switch's thumb also says how much of the other layer still shows.
        let left = (self.thumb(Thumb::Layer) - index(self.layer) as f32).abs();
        let other = if self.layer == LayerId::Main { LayerId::Fn } else { LayerId::Main };
        let leaving = side(other).map(|s| (s, left)).filter(|_| left > 0.0);
        let wake = self.awake.interpolate(0.0, 1.0, self.now);
        self.keys_page(move |u| canvas(Board { side: now, leaving, selected, macro_names: names.clone(), wake, u }), None)
    }

    /// The layer switch, a drawing of the board and a line of help, all in the same places whatever the drawing shows.
    fn keys_page<'a, P: canvas::Program<Message> + 'a>(&self, board: impl Fn(f32) -> canvas::Canvas<P, Message> + 'a, instead: Option<&'static str>) -> Element<'a, Message> {
        let (at, on) = (self.thumb(Thumb::Layer), index(self.layer));
        // The Fn layer's help fades in along with the switch.
        let (help, strong) = match instead {
            Some(what) => (what, 1.0),
            None => ("Fn combinations stop working? Press Fn+Win once to put the keyboard back in its normal mode.", at),
        };
        board_page(move |u| {
            let layers = segments([("Main layer", Some(Message::Layer(LayerId::Main))), ("Fn layer", Some(Message::Layer(LayerId::Fn)))], on, at, 104.0);
            (layers, board(u), prose(help).color(iced::Color { a: strong, ..MUTED }).into())
        })
    }

    fn lighting_center(&self) -> Element<'_, Message> {
        let (light, t) = (self.light, self.t);
        let left = self.light_left.interpolate_with(|v| v, self.now);
        let leaving = (left > 0.0).then_some((self.light_was, left));
        board_page(move |u| (space().height(CONTROL).into(), canvas(Glow { light, leaving, t, u }), space().height(HINT).into()))
    }

    fn inspector(&self) -> Element<'_, Message> {
        let body: Element<Message> = match self.page {
            Page::Keys => keys::panel(self),
            Page::Lighting => lighting::panel(self),
            Page::Macros => macros::panel(self),
            Page::Screen => screen::panel(self),
        };
        let which = (self.page as usize, self.page == Page::Keys && self.selected.is_empty());
        // Where the whole panel scrolls, its scrollbar's lane is the right margin.
        let right = if self.page == Page::Keys { RIGHT } else { 0.0 };
        let body = container(body).width(Fill).height(Fill).padding(iced::Padding { right, top: 8.0, left: 16.0, bottom: FOOT });
        container(wrap(body).shows(motion::key(which), self.page as i32, BAR)).width(PANEL_WIDTH).height(Fill).into()
    }

    /// Shown instead of the pages while the keyboard can't be used.
    fn away(&self, why: DeviceError, command: bool) -> Element<'_, Message> {
        let mut body = column![t(why.to_string(), 20).font(SEMIBOLD)].spacing(12).max_width(560);
        if command {
            body = body.push(prose("Run this once in a terminal. It lets your user account open the ND75 and nothing else."));
            body = body.push(container(t(udev_command(), 13).font(iced::Font::MONOSPACE)).padding(12).width(Fill).style(well));
            body = body.push(small("Copy command", plain).press(Message::CopyCommand));
        } else {
            body = body.push(prose("The app finds it by itself once it's plugged in."));
        }
        center(body).padding(24).into()
    }

    /// The bottom bar: the connection on the left, unsaved changes and what to do with them on the right.
    fn status(&self) -> Element<'_, Message> {
        let n = self.changes();
        let changes = match self.last_changes {
            1 => "1 change not saved".into(),
            n => format!("{n} changes not saved"),
        };
        // The dot turns green, and back, rather than jumping.
        let (off, state, version) = match &self.conn {
            Conn::Connected { version } => (MUTED, "Connected", format!("Firmware {version}")),
            Conn::Missing if !self.looked => (MUTED, "Looking for the keyboard…", String::new()),
            Conn::Missing => (MUTED, "Not connected", String::new()),
            Conn::NoPermission => (AMBER, "No permission", String::new()),
        };
        let light = ease(|feel| container(space().width(8).height(8)).style(move |_| pill(blend(off, GOOD, feel.get().on), 4.0)).into()).on(self.connected());
        let changes = ease(|feel| t(changes, 14).font(MEDIUM).style(move |_| text::Style { color: Some(iced::Color { a: feel.get().on, ..AMBER }) }).into()).on(n > 0);
        let save = small(if self.saving { "Saving…" } else { "Save to keyboard" }, primary).wide(144.0).side(0.0).press((n > 0 && self.connected() && !self.saving).then_some(Message::Save));
        container(
            row![
                level(light),
                appear(state, row![t(state, 14).font(MEDIUM), quiet(version)].spacing(8), BAR),
                space().width(Fill),
                changes,
                space().width(8),
                small("Undo all", plain).press((n > 0).then_some(Message::UndoAll)),
                save,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .height(BAR_HEIGHT)
        .padding(iced::Padding { left: LEFT, right: RIGHT, ..iced::Padding::ZERO })
        .align_y(Alignment::Center)
        .into()
    }
}

/// The page links' column and the panel, left and right of the opening in the case.
const RAIL: f32 = 140.0;
const PANEL_WIDTH: f32 = 328.0;
/// The opening's corner, and the room kept clear inside it.
const OPENING: f32 = 12.0;
const PAD: f32 = 20.0;
/// The line of help under the keyboard, and the gap between it, the keyboard and what's over it.
const HINT: f32 = 20.0;
const GAP: f32 = 24.0;

/// The opening in the case, in a window of this size. Without a panel it reaches to the window's edge.
fn stage(window: Size, wide: bool) -> Rectangle {
    let right = if wide { 8.0 } else { PANEL_WIDTH };
    Rectangle { x: RAIL, y: BAR_HEIGHT, width: (window.width - RAIL - right).max(1.0), height: (window.height - 2.0 * BAR_HEIGHT).max(1.0) }
}

/// Where the keyboard lies in the room of its page, and its key unit: in the middle, on whole pixels.
fn board_at(room: Size) -> (Point, f32) {
    let (over, under) = (CONTROL + GAP, GAP + HINT);
    let u = board::unit_for(Size::new(room.width, room.height - over - under));
    let size = board::size_for(u);
    let half = |room: f32, size: f32| ((room - size) / 2.0).max(0.0).floor();
    (Point::new(half(room.width, size.width), over + half(room.height - over - under, size.height)), u)
}

/// The same, in the window.
fn board_in(window: Size) -> (Point, f32) {
    let stage = stage(window, false).shrink(PAD);
    let (at, u) = board_at(stage.size());
    (at + Vector::new(stage.x, stage.y), u)
}

/// What's over the keyboard, the keyboard, and what's under it: in the same place on every page that draws it.
/// `parts` is given the key unit that fits.
fn board_page<'a, P: canvas::Program<Message> + 'a>(parts: impl Fn(f32) -> (Element<'a, Message>, canvas::Canvas<P, Message>, Element<'a, Message>) + 'a) -> Element<'a, Message> {
    responsive(move |room| {
        let (at, u) = board_at(room);
        let size = board::size_for(u);
        let (over, board, under) = parts(u);
        let board = container(board.width(size.width).height(size.height)).padding(iced::Padding { left: at.x, ..iced::Padding::ZERO });
        column![container(over).center_x(Fill), board, container(under).center_x(Fill)].spacing(GAP).padding(iced::Padding { top: at.y - GAP - CONTROL, ..iced::Padding::ZERO }).into()
    })
    .into()
}

fn hrule<'a>() -> Element<'a, Message> {
    container(space()).width(Fill).height(1).style(fill(LINE)).into()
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
        app.intro = Intro::over(); // it has been open for a while
        app
    }

    #[test]
    fn the_film_waits_for_a_first_keyboard_but_not_for_a_replug() {
        let mut app = test_app("film-again");
        let here = || Message::Reply(Reply::Status(Conn::Connected { version: "V101".into() }));
        app.conn = Conn::Missing;
        let _ = app.update(here());
        assert!(app.intro.done(), "a replug goes on where it was");

        (app.conn, app.intro) = (Conn::Missing, Intro::default());
        let start = Instant::now();
        (0..30).for_each(|n| app.intro.step(start + Duration::from_millis(16 * n), 0.0, false, false));
        assert!(app.intro.done(), "nothing to read, nothing to show");
        let _ = app.update(here());
        assert!(!app.intro.done() && app.moving());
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
        std::fs::remove_file(blocker).unwrap();
        let said = app.toasts.texts();
        assert!(!said.is_empty() && said.iter().all(|t| t.starts_with("Couldn't save")), "{said:?}");
    }

    fn one_macro() -> crate::proto::macros::Macro {
        crate::proto::macros::Macro { name: "m".into(), events: vec![], mode: 0, count: 0, even: None }
    }

    fn with_macros(name: &str, names: &[&str]) -> App {
        let mut app = test_app(name);
        app.state.macros = names.iter().map(|n| crate::proto::macros::Macro { name: n.to_string(), ..one_macro() }).collect();
        app
    }

    #[test]
    fn no_macro_is_open_until_one_is_clicked() {
        let mut app = with_macros("open-macro", &["hello", "world"]);
        let _ = app.update(Message::Page(Page::Macros));
        assert_eq!(app.macro_at(), None);
        let _ = app.update(Message::MacroSelect(1));
        assert_eq!(app.macro_at(), Some(1));
        let _ = app.update(Message::DeleteMacro);
        assert_eq!(app.macro_at(), None, "deleting a macro must not open another one");
        let _ = app.update(Message::MacroAdd);
        assert_eq!(app.macro_at(), Some(1));
    }

    #[test]
    fn enter_twice_adds_a_key_going_down_and_up() {
        let mut app = with_macros("adder", &["hello"]);
        let _ = app.update(Message::MacroSelect(0));
        let _ = app.update(Message::AdderOpen);
        for q in ["h", "e"] {
            let _ = app.update(Message::AdderSearch(q.into()));
            let _ = app.update(Message::AddEvent);
            let _ = app.update(Message::AddEvent);
        }
        let got: Vec<_> = app.state.macros[0].events.iter().map(|e| (e.usage, e.down)).collect();
        assert_eq!(got, [(0x0B, true), (0x0B, false), (0x08, true), (0x08, false)]);
        assert!(app.adder.is_some(), "the popup stays open for the next key");
    }

    #[test]
    fn the_adder_obeys_the_switch_and_the_limit() {
        let mut app = with_macros("adder-limit", &["m"]);
        let _ = app.update(Message::MacroSelect(0));
        let _ = app.update(Message::AdderOpen);
        let _ = app.update(Message::AdderWay(false));
        let _ = app.update(Message::AddEvent);
        assert!(!app.state.macros[0].events[0].down);
        for _ in 0..80 {
            let _ = app.update(Message::AddEvent);
        }
        assert_eq!(app.state.macros[0].events.len(), 60);
    }

    #[test]
    fn leaving_the_macro_closes_the_adder() {
        for leave in [Message::MacroSelect(1), Message::Page(Page::Keys), Message::Record, Message::AdderClose, Message::UndoAllNow] {
            let mut app = with_macros("adder-leave", &["a", "b"]);
            let _ = app.update(Message::MacroSelect(0));
            let _ = app.update(Message::AdderOpen);
            let _ = app.update(leave);
            assert!(app.adder.is_none());
        }
    }

    #[test]
    fn changing_pages_brings_no_messages_and_clears_all_but_problems() {
        let mut app = test_app("page-messages");
        app.toasts.push(Kind::Good, "Clock set");
        app.toasts.push(Kind::Error, "The keyboard was unplugged");
        for p in [Page::Lighting, Page::Macros, Page::Screen, Page::Keys] {
            let _ = app.update(Message::Page(p));
            assert_eq!(app.toasts.texts(), ["The keyboard was unplugged"]);
        }
    }

    #[test]
    fn a_click_beside_the_keys_lets_go_of_them() {
        let mut app = test_app("let-go");
        let _ = app.update(Message::KeyClicked { key: 3, add: false });
        let _ = app.update(Message::KeyClicked { key: 5, add: true });
        assert_eq!(app.selected, [3, 5]);
        let _ = app.update(Message::Unselect);
        assert!(app.selected.is_empty());
    }

    #[test]
    fn the_last_picture_sent_is_back_after_a_restart() {
        let mut app = test_app("last-picture");
        let file = app.config.with_extension("png");
        image::RgbaImage::from_pixel(270, 960, image::Rgba([9, 8, 7, 255])).save(&file).unwrap();
        let crop = crate::picture::Crop { zoom: 2.0, pan: (0.0, 0.5) };
        let sent = || Some(store::Sent { name: "cat.png".into(), crop });

        // One that didn't arrive is not remembered.
        store::copy_picture(&app.config, &file).unwrap();
        let _ = app.update(Message::PictureSent(Err(DeviceError::BadReply("refused".into())), sent()));
        assert_eq!(app.state.picture, None);

        store::copy_picture(&app.config, &file).unwrap();
        let _ = app.update(Message::PictureSent(Ok(()), sent()));
        std::fs::remove_file(&file).unwrap(); // the app has its own copy

        let mut app = App::new(app.config.clone());
        assert_eq!(app.state.picture, sent());
        let _ = app.update(Message::Page(Page::Screen));
        assert!(app.screen_loading.is_some(), "opened with the page");
        let last = screen::open(&store::picture_file(&app.config), "cat.png".into(), crop).unwrap();
        assert_eq!(last.size, (270, 960));
        let _ = app.update(Message::PictureLoaded(Some(Ok(std::sync::Arc::new(last)))));
        assert_eq!(app.screen_crop, crop);

        // Without a copy the old one would show the wrong picture.
        let _ = app.update(Message::PictureSent(Ok(()), None));
        assert_eq!(app.state.picture, None);
    }

    #[test]
    fn a_question_is_gone_at_once_but_drawn_while_it_leaves() {
        let mut app = test_app("dialog-leaves");
        let _ = app.update(Message::AskReset);
        assert!(app.moving() && app.dialog_over.view(app.now).is_some());
        std::thread::sleep(Duration::from_millis(220));
        let _ = app.update(Message::Frame(Instant::now()));
        assert!(!app.moving(), "a question at rest needs no frames");
        let _ = app.update(Message::Cancel);
        assert!(app.dialog.is_none() && app.dialog_over.view(app.now).is_some());
        std::thread::sleep(Duration::from_millis(170));
        let _ = app.update(Message::Frame(Instant::now()));
        assert!(app.dialog_over.view(app.now).is_none() && !app.moving());
    }

    #[test]
    fn the_setups_list_closes_on_any_choice_and_is_drawn_while_it_leaves() {
        let mut app = test_app("setups-menu");
        app.state.setups.push(store::Setup::new("A".into(), &Layer::defaults(), &Layer::defaults(), vec![]));
        for choice in [Message::LoadSetup("A".into()), Message::NameSetup, Message::Cancel, Message::SetupsMenu(false)] {
            app.naming = None;
            let _ = app.update(Message::SetupsMenu(true));
            assert!(app.setups_open && app.moving());
            std::thread::sleep(Duration::from_millis(60));
            let _ = app.update(choice.clone());
            assert!(!app.setups_open && app.setups_over.view(app.now).is_some(), "{choice:?}");
            std::thread::sleep(Duration::from_millis(220));
            let _ = app.update(Message::Frame(Instant::now()));
            assert!(app.setups_over.view(app.now).is_none(), "{choice:?}");
        }
    }

    #[test]
    fn only_a_light_that_moves_keeps_the_window_busy() {
        let mut app = test_app("ticking");
        app.conn = Conn::Missing; // nothing is sent
        let _ = app.update(Message::Page(Page::Lighting));
        for (effect, busy) in [(10, true), (0, false), (crate::proto::lighting::OFF, false)] {
            let l = app.state.lighting[effect as usize];
            let _ = app.update(Message::SetLighting(l));
            assert_eq!(app.ticking(), busy, "effect {effect}");
        }
        let _ = app.update(Message::Page(Page::Screen));
        assert!(!app.ticking(), "no picture, nothing to play");
    }

    #[test]
    fn the_unsaved_count_stays_readable_while_it_fades() {
        let mut app = test_app("count-fades");
        app.edit[0].as_mut().unwrap().0[1] = Action::Media(0xE2);
        let _ = app.update(Message::Layer(LayerId::Main));
        let _ = app.update(Message::UndoAll);
        assert_eq!((app.changes(), app.last_changes), (0, 1));
    }

    #[test]
    fn saving_a_macro_that_holds_a_key_warns() {
        let mut app = with_macros("stuck", &["hello"]);
        app.state.macros[0].events = vec![crate::proto::macros::MacroEvent { usage: 4, down: true, delay_ms: 10 }];
        let _ = app.update(Message::SaveNow);
        assert_eq!(app.toasts.kinds(), [Kind::Warning]);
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
