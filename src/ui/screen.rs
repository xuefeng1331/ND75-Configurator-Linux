//! The Screen page: the picture on the keyboard's 135×240 screen, and its clock.

use std::path::{Path, PathBuf};

use iced::futures::channel::oneshot;
use iced::widget::canvas::{self, Frame, Stroke};
use iced::widget::image::Handle;
use iced::widget::{canvas as canvas_widget, column, container, image, progress_bar, row, space, stack, text};
use iced::{Alignment, Color, Element, Event, Fill, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};

use super::motion::{STILL, appear};
use super::style::*;
use super::{App, Message};
use crate::picture::{self, Crop, MAX_ZOOM, Picture};
use crate::proto::screen::{CHUNK, H, W, screen_chunks};

/// A picture opened for the screen.
pub struct Loaded {
    pub name: String,
    pub picture: Picture,
    /// Each whole frame, scaled down for the preview.
    pub frames: Vec<Handle>,
    /// The size of the frames kept, which the crop is measured in.
    pub size: (u32, u32),
    /// In the screen's 2 ms units.
    pub delays: Vec<u8>,
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

pub fn open(path: &Path, name: String) -> Result<Loaded, String> {
    let picture = picture::load(path)?;
    // One still can afford more detail than up to 60 frames.
    let detail = if picture.frames.len() == 1 { 3.0 } else { 1.5 };
    let frames = picture.frames.iter().map(|f| picture::preview(f, detail)).map(|s| Handle::from_rgba(s.width(), s.height(), s.into_raw())).collect();
    Ok(Loaded { name, delays: picture::delays(&picture), size: picture.frames[0].dimensions(), picture, frames })
}

/// The website's own screen GIF, copied here at install.
pub fn original() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("nd75/original-screen.gif")).filter(|p| p.exists())
}

/// Run slow work (decoding, scaling) off the window's thread.
pub async fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.await.ok()
}

pub fn chunks(p: &Picture, crop: Crop) -> Vec<Box<[u8; CHUNK]>> {
    let (frames, delays) = picture::render(p, crop);
    screen_chunks(&frames, &delays)
}

/// How many chunks `chunks` makes for `frames` frames: a 256-byte header, then 2 bytes a pixel.
pub fn chunk_count(frames: usize) -> usize {
    (256 + frames * W * H * 2).div_ceil(CHUNK)
}

/// The frame showing `ms` into the animation, which loops.
pub fn frame_at(delays: &[u8], ms: u64) -> usize {
    let cycle: u64 = delays.iter().map(|&d| d as u64 * 2).sum();
    if delays.len() < 2 || cycle == 0 {
        return 0;
    }
    let mut t = ms % cycle;
    for (i, &d) in delays.iter().enumerate() {
        if t < d as u64 * 2 {
            return i;
        }
        t -= d as u64 * 2;
    }
    0
}

/// The pan that puts the crop `px` screen pixels from the left or top, out of `spare`.
fn pan_at(px: f32, spare: f32) -> f32 {
    if spare > 0.0 { (px / spare * 2.0 - 1.0).clamp(-1.0, 1.0) } else { 0.0 }
}

/// How far from the left or top the crop is, in whole screen pixels.
fn px_at(pan: f32, spare: f32) -> f32 {
    ((1.0 + pan) / 2.0 * spare).round()
}

/// How opaque the picture is outside the screen's frame.
const OUTSIDE: f32 = 0.28;

/// Where the screen's frame sits on the stage, and how big one screen pixel is there.
fn frame_on(stage: Size) -> (Rectangle, f32) {
    let k = ((stage.height - 40.0) / H as f32).min((stage.width - 40.0) / W as f32).clamp(1.0, 2.5);
    let size = Size::new((W as f32 * k).round(), (H as f32 * k).round());
    (Rectangle::new(Point::new(((stage.width - size.width) / 2.0).round(), ((stage.height - size.height) / 2.0).round()), size), k)
}

/// The whole picture, see-through where the screen won't show it. Dragging moves it, the wheel zooms.
struct Stage {
    frame: Handle,
    size: (u32, u32),
    crop: Crop,
}

impl canvas::Program<Message> for Stage {
    /// Where a drag began, and the crop then.
    type State = Option<(Point, Crop)>;

    fn update(&self, drag: &mut Self::State, event: &Event, b: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                *drag = Some((cursor.position_in(b)?, self.crop));
                Some(canvas::Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (from, start) = (*drag)?;
                let moved = (cursor.position_from(b.position())? - from) * (1.0 / frame_on(b.size()).1);
                let (sx, sy) = picture::spare(self.size, start);
                // Dragging the picture right shows more of its left side.
                let pan = |spare: f32, start: f32, moved: f32| pan_at(px_at(start, spare) - moved.round(), spare);
                Some(canvas::Action::publish(Message::Crop(Crop { pan: (pan(sx, start.pan.0, moved.x), pan(sy, start.pan.1, moved.y)), ..start })))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => drag.take().map(|_| canvas::Action::capture()),
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(b) => {
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
                };
                let zoom = (self.crop.zoom * 1.08_f32.powf(lines)).clamp(1.0, MAX_ZOOM);
                Some(canvas::Action::publish(Message::Crop(Crop { zoom, ..self.crop })).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &Self::State, renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = Frame::new(renderer, b.size());
        let (at, k) = frame_on(b.size());
        let (x, y, w, _) = picture::window(self.size, self.crop);
        // Stage pixels per picture pixel.
        let s = W as f32 * k / w;
        let whole = Rectangle::new(at.position() - Vector::new(x * s, y * s), Size::new(self.size.0 as f32 * s, self.size.1 as f32 * s));
        let faint = canvas::Image::new(self.frame.clone()).opacity(OUTSIDE);
        f.with_clip(Rectangle::new(Point::ORIGIN, b.size()), |f| f.draw_image(whole, faint));
        f.with_clip(at, |f| f.draw_image(whole, &self.frame));
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, drag: &Self::State, b: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let (sx, sy) = picture::spare(self.size, self.crop);
        match (drag, sx + sy >= 1.0 && cursor.is_over(b)) {
            (Some(_), _) => mouse::Interaction::Grabbing,
            (None, true) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}

/// The screen's outline, in a layer of its own: a canvas draws its lines under its pictures.
struct Outline {
    /// The screen's fill while there is no picture: 0 for off, up to 1 while one is opening.
    blank: Option<f32>,
}

impl canvas::Program<Message> for Outline {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = Frame::new(renderer, b.size());
        let (at, _) = frame_on(b.size());
        if let Some(glow) = self.blank {
            f.fill_rectangle(at.position(), at.size(), super::color::mix(BEZEL, SEG_ON, glow));
        }
        let edge = |grow: f32, color, width| (canvas::Path::rectangle(at.position() - Vector::new(grow, grow), Size::new(at.width + 2.0 * grow, at.height + 2.0 * grow)), Stroke::default().with_color(color).with_width(width));
        // A dark line outside a light one shows on any picture.
        for (path, stroke) in [edge(2.5, Color::from_rgba(0.0, 0.0, 0.0, 0.55), 1.0), edge(1.0, TEXT, 2.0)] {
            f.stroke(&path, stroke);
        }
        // The stage's own rounded edge, over the picture's square corners.
        let edge = canvas::Path::rounded_rectangle(Point::new(-0.5, -0.5), Size::new(b.width + 1.0, b.height + 1.0), 7.5.into());
        let corners = canvas::Path::new(|p| {
            p.rectangle(Point::new(-1.0, -1.0), Size::new(b.width + 2.0, b.height + 2.0));
            p.rounded_rectangle(Point::new(-1.0, -1.0), Size::new(b.width + 2.0, b.height + 2.0), 8.0.into());
        });
        f.fill(&corners, canvas::Fill { style: DESK.into(), rule: canvas::fill::Rule::EvenOdd });
        f.stroke(&edge, Stroke::default().with_color(LINE).with_width(1.0));
        vec![f.into_geometry()]
    }
}

/// The three sliders' height, and the gap over them.
const CONTROLS: f32 = 3.0 * 28.0;
const GAP: f32 = 16.0;

/// The picture's place, with its outline over it.
fn stage<'a>(under: impl Into<Element<'a, Message>>, blank: Option<f32>, over: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let outline = canvas_widget(Outline { blank }).width(Fill).height(Fill);
    container(stack![under.into(), outline, over.into()]).padding(1).style(well).width(Fill).height(Fill).into()
}

pub fn center(app: &App) -> Element<'_, Message> {
    let Some(p) = &app.screen else {
        let opening = app.screen_loading.is_some();
        // A slow pulse where the picture is about to be.
        let blank = Some(if !opening { 0.0 } else if *STILL { 0.35 } else { 0.35 + 0.25 * (app.t * 4.0).sin() });
        let words: Element<Message> = if opening {
            space().into()
        } else {
            let what = column![
                t("No picture yet", 16).font(SEMIBOLD),
                t("PNG, JPEG, GIF,\nWebP, BMP or TIFF", 13).color(MUTED).align_x(Alignment::Center),
                space().height(8),
                small("Choose picture…", primary).press(app.sending.is_none().then_some(Message::ChoosePicture)),
            ];
            appear("no picture", what.spacing(4).align_x(Alignment::Center), BEZEL).into()
        };
        // The sliders' place is kept, so the frame doesn't change size when a picture opens.
        return column![stage(space().width(Fill).height(Fill), blank, container(words).center(Fill)), space().height(CONTROLS)].spacing(GAP).into();
    };
    let now = frame_at(&p.delays, (app.t * 1000.0) as u64);
    let crop = app.screen_crop;
    let picture = canvas_widget(Stage { frame: p.frames[now].clone(), size: p.size, crop }).width(Fill).height(Fill);
    // Each picture fades in; its frames don't.
    let which = std::sync::Arc::as_ptr(p) as usize;
    let mut page = column![stage(appear(which, picture, DESK), None, space())].spacing(GAP).align_x(Alignment::Center);
    if p.frames.len() > 1 {
        let thumb = |i: usize, h: &Handle| -> Element<Message> {
            let on = i == now;
            container(image(h.clone()).width(24).height(42).content_fit(iced::ContentFit::Cover))
                .padding(3)
                .style(move |_| container::Style { border: iced::Border { color: if on { SIGNAL } else { Color::TRANSPARENT }, width: 2.0, radius: 4.0.into() }, ..Default::default() })
                .into()
        };
        page = page.push(scroll_across(row(p.frames.iter().enumerate().map(|(i, h)| thumb(i, h))).spacing(2)));
    }

    // Whole screen pixels, so one step moves the crop by exactly one.
    let (sx, sy) = picture::spare(p.size, crop);
    let along = |name: &'static str, pan: f32, spare: f32, set: fn(&mut Crop, f32)| {
        let (px, last) = (px_at(pan, spare), spare.round());
        let bar: Element<Message> = if last < 1.0 {
            // Nothing to move this way.
            container(container(space()).width(Fill).height(4).style(|_| pill(PANEL, 2.0))).center_y(20).into()
        } else {
            slide(0.0..=last, px, 1.0, move |v| {
                let mut c = crop;
                set(&mut c, pan_at(v, last));
                Message::Crop(c)
            })
        };
        control(name, bar, format!("{px:.0} px"))
    };
    let zoom = slide(1.0..=MAX_ZOOM, crop.zoom, 0.01, move |zoom| Message::Crop(Crop { zoom, ..crop }));
    let controls = column![
        along("Left / right", crop.pan.0, sx, |c, v| c.pan.0 = v),
        along("Up / down", crop.pan.1, sy, |c, v| c.pan.1 = v),
        control("Zoom", zoom, format!("{:.0}%", crop.zoom * 100.0)),
    ]
    .height(CONTROLS)
    .max_width(520);
    page.push(appear("sliders", controls, DESK)).into()
}

/// A named slider with its value in a column of its own.
fn control<'a>(name: &'a str, bar: Element<'a, Message>, value: String) -> Element<'a, Message> {
    row![quiet(name).width(84), container(bar).width(Fill), t(value, 14).width(56).align_x(Alignment::End)].spacing(12).height(28).align_y(Alignment::Center).into()
}

/// Whether the page changes by itself: a picture that plays, opens or is being sent.
pub fn moves(app: &App) -> bool {
    app.screen_loading.is_some() || app.sending.is_some() || app.screen.as_ref().is_some_and(|p| p.frames.len() > 1)
}

pub fn panel(app: &App) -> Element<'_, Message> {
    let idle = app.screen_loading.is_none() && app.sending.is_none();
    let about: Element<Message> = match &app.screen {
        Some(p) => {
            let kind = match (p.frames.len(), p.picture.total) {
                (_, 1) => "Still picture".into(),
                (kept, total) if kept < total => format!("{kept} of {total} frames"),
                (_, total) => format!("{total} frames"),
            };
            let (w, h) = p.picture.size;
            let words = column![t(&p.name, 14).font(MEDIUM).wrapping(text::Wrapping::None), t(format!("{kind}, {w} × {h} px"), 13).color(MUTED)];
            appear(std::sync::Arc::as_ptr(p) as usize, words, BAR).into()
        }
        None => app.screen_loading.map_or_else(|| space().into(), |s| prose(s).into()),
    };
    let pick = row![
        small("Choose picture…", plain).press(idle.then_some(Message::ChoosePicture)),
        small("Original picture", plain).press((idle && original().is_some()).then_some(Message::OriginalPicture)),
    ]
    .spacing(8);
    // The progress bar takes the button's place at the same height.
    let send: Element<Message> = match app.sending {
        Some(total) => {
            let sent = (app.worker.progress.load(std::sync::atomic::Ordering::Relaxed) as usize).min(total);
            let bar = progress_bar(0.0..=total as f32, sent as f32).girth(6).style(|_| progress_bar::Style { background: LINE.into(), bar: SIGNAL.into(), border: iced::Border { radius: 3.0.into(), ..Default::default() } });
            column![bar, t(format!("Sending {sent} of {total}"), 13).color(MUTED)].spacing(4).into()
        }
        None => {
            let ready = idle && app.screen.is_some() && app.connected() && !app.saving;
            big("Send to keyboard", primary).press(ready.then_some(Message::SendPicture)).into()
        }
    };
    let body = column![
        column![caption("Picture"), pick].spacing(8),
        container(appear(app.sending.is_some(), container(send).height(CONTROL).align_y(Alignment::Center), BAR)).height(CONTROL),
        // Its place is kept, so nothing below moves when a picture opens.
        container(about).height(40).clip(true),
        column![caption("Clock"), small("Sync clock", plain).press((app.sending.is_none() && app.connected()).then_some(Message::SyncClock))].spacing(8),
    ];
    scroll("screen-panel", body.spacing(16))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::image::{Rgba, RgbaImage};

    #[test]
    fn upload_job_has_expected_chunk_count() {
        let p = Picture::still(RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255])));
        assert_eq!(chunks(&p, Crop::default()).len(), 16);
        assert_eq!(chunk_count(1), 16);
    }

    #[test]
    fn the_sliders_move_in_whole_pixels_and_come_back_to_the_same_place() {
        for px in 0..=291 {
            assert_eq!(px_at(pan_at(px as f32, 291.0), 291.0), px as f32);
        }
        assert_eq!(pan_at(5.0, 0.0), 0.0);
        assert_eq!(px_at(0.0, 0.0), 0.0);
    }

    #[test]
    fn the_frame_is_centred_and_never_smaller_than_the_real_screen() {
        let (at, k) = frame_on(Size::new(680.0, 368.0));
        assert_eq!(k, 328.0 / 240.0);
        assert!((at.center_x() - 340.0).abs() <= 0.5 && (at.center_y() - 184.0).abs() <= 0.5);
        assert_eq!(frame_on(Size::new(680.0, 200.0)).1, 1.0);
    }

    #[test]
    fn frames_follow_their_delays() {
        // In 2 ms units: frame 0 shows for 100 ms, frame 1 for 40 ms, then it loops.
        let d = [50, 20];
        assert_eq!(frame_at(&d, 0), 0);
        assert_eq!(frame_at(&d, 99), 0);
        assert_eq!(frame_at(&d, 100), 1);
        assert_eq!(frame_at(&d, 139), 1);
        assert_eq!(frame_at(&d, 140), 0);
        assert_eq!(frame_at(&[0], 5000), 0);
    }
}
