//! The Screen page: the picture on the keyboard's 135×240 screen, and its clock.

use std::path::{Path, PathBuf};

use iced::futures::channel::oneshot;
use iced::widget::canvas::{self, Frame};
use iced::widget::image::Handle;
use iced::widget::{button, canvas as canvas_widget, column, container, image, progress_bar, row, space, text};
use iced::{Alignment, Element, Event, Fill, Point, Rectangle, Renderer, Size, Theme, mouse};

use super::style::*;
use super::{App, Message};
use crate::picture::{self, Picture};
use crate::proto::screen::{CHUNK, H, W, screen_chunks};

/// A picture opened for the screen.
pub struct Loaded {
    pub name: String,
    pub picture: Picture,
    /// Each frame scaled to cover the screen, for the preview.
    pub scaled: Vec<Handle>,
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
    let scaled: Vec<_> = picture.frames.iter().map(picture::scaled).collect();
    let size = scaled[0].dimensions();
    let scaled = scaled.into_iter().map(|s| Handle::from_rgba(s.width(), s.height(), s.into_raw())).collect();
    Ok(Loaded { name, delays: picture::delays(&picture), picture, scaled, size })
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

pub fn chunks(p: &Picture, offset: (f32, f32)) -> Vec<Box<[u8; CHUNK]>> {
    let (frames, delays) = picture::render(p, offset);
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

/// The preview: the scaled frame behind a 135×240 window; dragging moves the crop.
struct Preview {
    frame: Handle,
    size: (u32, u32),
    offset: (f32, f32),
}

impl Preview {
    fn spare(&self) -> (f32, f32) {
        ((self.size.0 as usize - W) as f32, (self.size.1 as usize - H) as f32)
    }
}

impl canvas::Program<Message> for Preview {
    type State = Option<(Point, (f32, f32))>;

    fn update(&self, drag: &mut Self::State, event: &Event, b: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(b)?;
                *drag = Some((at, self.offset));
                Some(canvas::Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (from, start) = (*drag)?;
                let at = cursor.position_from(b.position())?;
                let (sx, sy) = self.spare();
                // Dragging the picture right shows more of its left side.
                let pan = |spare: f32, start: f32, moved: f32| if spare > 0.0 { (start - moved / (spare / 2.0)).clamp(-1.0, 1.0) } else { 0.0 };
                Some(canvas::Action::publish(Message::Pan((pan(sx, start.0, at.x - from.x), pan(sy, start.1, at.y - from.y)))))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                drag.take().map(|_| canvas::Action::capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &Self::State, renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = Frame::new(renderer, b.size());
        let (x, y) = picture::crop_origin(self.size, self.offset);
        let whole = Rectangle::new(Point::new(-(x as f32), -(y as f32)), Size::new(self.size.0 as f32, self.size.1 as f32));
        f.with_clip(Rectangle::new(Point::ORIGIN, b.size()), |f| f.draw_image(whole, &self.frame));
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, drag: &Self::State, b: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let (sx, sy) = self.spare();
        match (drag, sx + sy > 0.0 && cursor.is_over(b)) {
            (Some(_), _) => mouse::Interaction::Grabbing,
            (None, true) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}

pub fn center(app: &App) -> Element<'_, Message> {
    let screen: Element<Message> = match &app.screen {
        Some(p) => {
            let i = frame_at(&p.delays, (app.t * 1000.0) as u64);
            canvas_widget(Preview { frame: p.scaled[i].clone(), size: p.size, offset: app.screen_offset }).width(W as f32).height(H as f32).into()
        }
        None => container(text("No picture chosen").size(13).color(MUTED)).center(Fill).width(W as f32).height(H as f32).into(),
    };
    let bezel = container(screen).padding(8).style(|_| container::Style {
        background: Some(BEZEL.into()),
        border: iced::Border { color: LINE, width: 1.0, radius: 10.0.into() },
        ..Default::default()
    });
    let mut page = column![bezel].spacing(18).align_x(Alignment::Center);
    if let Some(p) = app.screen.as_ref().filter(|p| p.scaled.len() > 1) {
        let now = frame_at(&p.delays, (app.t * 1000.0) as u64);
        let thumb = |i: usize, h: &Handle| -> Element<Message> {
            let on = i == now;
            container(image(h.clone()).width(27).height(48).content_fit(iced::ContentFit::Cover))
                .padding(2)
                .style(move |_| container::Style { border: iced::Border { color: if on { SIGNAL } else { LINE }, width: 1.0, radius: 3.0.into() }, ..Default::default() })
                .into()
        };
        page = page.push(container(row(p.scaled.iter().enumerate().map(|(i, h)| thumb(i, h))).spacing(4).wrap()).max_width(560));
    }
    let hint = match &app.screen {
        Some(p) if p.size != (W as u32, H as u32) => "Drag the picture to choose which part shows.",
        Some(_) => "",
        None => "The keyboard can't send its current picture back, so the preview starts empty.",
    };
    page = page.push(text(hint).size(13.5).color(MUTED));
    container(page).center(Fill).into()
}

fn label<'a>(name: &'a str) -> Element<'a, Message> {
    text(name).size(13).color(MUTED).into()
}

pub fn panel(app: &App) -> Element<'_, Message> {
    let idle = app.screen_loading.is_none() && app.sending.is_none();
    let about: Element<Message> = match &app.screen {
        Some(p) => column![
            text(&p.name).size(15).font(MEDIUM),
            text(if p.scaled.len() > 1 { format!("{} frames", p.scaled.len()) } else { "Still picture".into() }).size(13).color(MUTED),
        ]
        .spacing(2)
        .into(),
        None => text(app.screen_loading.as_deref().unwrap_or("Choose a PNG, JPEG or GIF up to 5 MB.")).size(13.5).color(MUTED).into(),
    };
    let pick = row![
        button(text("Choose picture…").size(13.5)).style(plain).padding([6, 12]).on_press_maybe(idle.then_some(Message::ChoosePicture)),
        button(text("Original picture").size(13.5)).style(plain).padding([6, 12]).on_press_maybe((idle && original().is_some()).then_some(Message::OriginalPicture)),
    ]
    .spacing(8);
    let mut body = column![label("Picture"), about, pick].spacing(10);
    if let Some(e) = &app.screen_error {
        body = body.push(text(e).size(13.5).color(DANGER));
    }
    body = body.push(space().height(6));
    match app.sending {
        Some(total) => {
            let sent = (app.worker.progress.load(std::sync::atomic::Ordering::Relaxed) as usize).min(total);
            body = body.push(column![
                progress_bar(0.0..=total as f32, sent as f32).girth(6),
                text(format!("Sending… {sent} of {total}")).size(13).color(MUTED),
            ]
            .spacing(6));
        }
        None => {
            let ready = idle && app.screen.is_some() && app.connected() && !app.saving;
            body = body.push(button(text("Send to keyboard").size(14).font(MEDIUM)).style(primary).padding([8, 16]).on_press_maybe(ready.then_some(Message::SendPicture)));
        }
    }
    body = body.push(text("Sending replaces the picture on the keyboard, which can't be read back. Original picture brings back the one it came with.").size(13).color(MUTED));
    body = body.push(space().height(14));
    body = body.push(label("Clock"));
    body = body.push(text("Sets the keyboard's clock to this computer's time.").size(13.5).color(MUTED));
    body = body.push(button(text("Sync clock").size(13.5)).style(plain).padding([6, 12]).on_press_maybe((app.sending.is_none() && app.connected()).then_some(Message::SyncClock)));
    iced::widget::scrollable(body.spacing(10)).direction(thin()).height(Fill).into()
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::image::{Rgba, RgbaImage};

    #[test]
    fn upload_job_has_expected_chunk_count() {
        let p = Picture { frames: vec![RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255]))], delays_ms: vec![0] };
        assert_eq!(chunks(&p, (0.0, 0.0)).len(), 16);
        assert_eq!(chunk_count(1), 16);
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
