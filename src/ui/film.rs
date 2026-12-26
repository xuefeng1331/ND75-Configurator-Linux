//! Draws the loading screen on the graphics card: the keyboard as a solid model in a small scene of its own, with depth,
//! smooth edges and glow, laid over the window. What is where at any time comes from `intro`.

use std::sync::atomic::{AtomicBool, Ordering};

use iced::advanced::graphics::text::{self, cosmic_text};
use iced::alignment::Vertical;
use iced::widget::shader::{self, Viewport};
use iced::{Color, Point, Rectangle, Size, mouse, wgpu};

use super::board::{self, CORNER, cap_rect, face_of, part, size_for};
use super::color::shade;
use super::desk::bytes;
use super::intro::{BOTTOM, CABLE, GLASS, GUIDE, Intro, PLATE, TOP, VALUES, caps};
use super::style::{BEZEL, CAP, CASE, MOD, SIGNAL, WELL};
use crate::proto::lighting::Lighting;

/// A picture has really been drawn. Without a graphics card there's nothing to wait for.
pub static LIVE: AtomicBool = AtomicBool::new(false);

/// One picture of the loading screen.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
    pub intro: Intro,
    pub light: Lighting,
}

impl<Message> shader::Program<Message> for Shot {
    type State = ();
    type Primitive = Shot;

    fn draw(&self, (): &(), _: mouse::Cursor, _: Rectangle) -> Shot {
        *self
    }
}

// ---- The model, in key units from the keyboard's middle: right, near, up.

/// How high things lie.
const FEET: f32 = 0.08;
const FLOOR: f32 = 0.42;
const PLATE_TOP: f32 = 0.50;
const CASE_TOP: f32 = 0.80;
const CAP_FOOT: f32 = 0.62;
const CAP_TOP: f32 = 1.02;

/// What a face is made of, as the shader knows it.
const PLASTIC: f32 = 0.0;
const CAP_FACE: f32 = 1.0;
const METAL: f32 = 2.0;
const PIERCED: f32 = 3.0;
const GLASSY: f32 = 5.0;

/// A rounded rectangle at one height.
#[derive(Clone, Copy)]
struct Slab {
    r: Rectangle,
    radius: f32,
    z: f32,
}

#[derive(Default)]
struct Model {
    /// Place, normal, colour, then part, material and how far along the part.
    corners: Vec<[f32; 12]>,
    faces: Vec<u32>,
    /// From, to, then part, how far along both ends are, and how bright.
    lines: Vec<[f32; 10]>,
    /// The boxes the light under the caps comes from: middle, half size, part.
    halos: Vec<[f32; 5]>,
}

/// How a block is drawn: its part, the colours of its sides and top, what the top is of, and how bright its lines are.
#[derive(Clone, Copy)]
struct Look {
    part: usize,
    side: Color,
    top: Color,
    sides: f32,
    face: f32,
    wire: f32,
    /// What turns solid together: where it starts and how wide it is, then the same for its height.
    span: [f32; 4],
}

impl Look {
    /// This look for everything between two slabs.
    fn over(self, foot: Slab, top: Slab) -> Look {
        Look { span: [foot.r.x, foot.r.width, foot.z, top.z - foot.z], ..self }
    }

    /// How far along a place is: parts turn solid from the left, and a little from below.
    fn along(&self, p: [f32; 3]) -> f32 {
        let [x, width, z, height] = self.span;
        0.94 * (p[0] - x) / width + 0.06 * (p[2] - z) / height
    }
}

/// The outline of a slab, and which way each point of it faces.
fn outline(s: Slab) -> Vec<([f32; 3], [f32; 2])> {
    const STEPS: usize = 4;
    let radius = s.radius.min(s.r.width / 2.0).min(s.r.height / 2.0);
    let inner = s.r.shrink(radius);
    [(1.0, 1.0, 0.0), (0.0, 1.0, 1.0), (0.0, 0.0, 2.0), (1.0, 0.0, 3.0)]
        .into_iter()
        .flat_map(|(right, near, quarter)| {
            (0..=STEPS).map(move |i| {
                let (y, x) = ((quarter + i as f32 / STEPS as f32) * std::f32::consts::FRAC_PI_2).sin_cos();
                ([inner.x + right * inner.width + radius * x, inner.y + near * inner.height + radius * y, s.z], [x, y])
            })
        })
        .collect()
}

impl Model {
    fn corner(&mut self, at: [f32; 3], normal: [f32; 3], color: Color, look: Look, of: f32) -> u32 {
        self.corners.push([at[0], at[1], at[2], normal[0], normal[1], normal[2], color.r, color.g, color.b, look.part as f32, of, look.along(at)]);
        self.corners.len() as u32 - 1
    }

    /// The faces between two outlines. `inward` for the walls of an opening.
    fn wall(&mut self, foot: Slab, top: Slab, look: Look, inward: bool) {
        // The more a side leans, the more it looks up.
        let lean = ((foot.r.width - top.r.width) / 2.0).atan2(top.z - foot.z).sin();
        let turn = if inward { -1.0 } else { 1.0 };
        let rings: Vec<_> = outline(foot).into_iter().zip(outline(top)).collect();
        let first = self.corners.len() as u32;
        for ((a, n), (b, _)) in &rings {
            let normal = [n[0] * turn, n[1] * turn, lean];
            for p in [*a, *b] {
                self.corner(p, normal, look.side, look, look.sides);
            }
        }
        let n = rings.len() as u32;
        for i in 0..n {
            let (a, b) = (first + 2 * i, first + 2 * ((i + 1) % n));
            self.faces.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }

    fn lid(&mut self, top: Slab, look: Look) {
        let middle = [top.r.center_x(), top.r.center_y(), top.z];
        let up = [0.0, 0.0, 1.0];
        let hub = self.corner(middle, up, look.top, look, look.face);
        let ring = outline(top);
        for (p, _) in &ring {
            self.corner(*p, up, look.top, look, look.face);
        }
        let n = ring.len() as u32;
        for i in 0..n {
            self.faces.extend([hub, hub + 1 + i, hub + 1 + (i + 1) % n]);
        }
    }

    fn line(&mut self, a: [f32; 3], b: [f32; 3], part: usize, along: [f32; 2], bright: f32) {
        self.lines.push([a[0], a[1], a[2], b[0], b[1], b[2], part as f32, along[0], along[1], bright]);
    }

    fn rim(&mut self, s: Slab, look: Look, bright: f32) {
        let ring = outline(s);
        for (i, (a, _)) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()].0;
            self.line(*a, b, look.part, [look.along(*a), look.along(b)], look.wire * bright);
        }
    }

    /// A solid block between two slabs, with its lines.
    fn block(&mut self, foot: Slab, top: Slab, look: Look) {
        let look = look.over(foot, top);
        self.wall(foot, top, look, false);
        self.lid(top, look);
        self.rim(foot, look, 0.6);
        self.rim(top, look, 1.0);
        let (low, high) = (outline(foot), outline(top));
        for i in (2..low.len()).step_by(5) {
            self.line(low[i].0, high[i].0, look.part, [look.along(low[i].0), look.along(high[i].0)], look.wire * 0.8);
        }
    }
}

/// The whole keyboard, with every part where the page draws it at this key unit.
fn model(u: f32) -> Model {
    let size = size_for(u);
    let unit = |r: Rectangle| Rectangle { x: (r.x - size.width / 2.0) / u, y: (r.y - size.height / 2.0) / u, width: r.width / u, height: r.height / u };
    let slab = |r: Rectangle, radius: f32, z: f32| Slab { r, radius, z };
    let full = unit(Rectangle::with_size(size));
    let mut m = Model::default();

    // The lower half of the case, the plate with its switches, and the upper half with the openings.
    let metal = Look { part: BOTTOM, side: CASE, top: shade(CASE, -0.03), sides: METAL, face: METAL, wire: 0.9, span: [0.0, 1.0, 0.0, 1.0] };
    m.block(slab(full.shrink(0.18), 0.30, FEET), slab(full, 0.34, FLOOR), metal);

    let (under, over) = (slab(full.shrink(0.2), 0.2, FLOOR), slab(full.shrink(0.2), 0.2, PLATE_TOP));
    let plate = Look { part: PLATE, side: WELL, top: WELL, sides: METAL, face: METAL, wire: 0.9, span: [0.0, 1.0, 0.0, 1.0] };
    m.block(under, over, plate);
    // The switches turn solid together with the plate they sit in.
    let plate = plate.over(under, Slab { z: 0.80, ..over });
    for (_, k) in caps() {
        let c = unit(cap_rect(k, u)).center();
        let square = |half: Size, z: f32| slab(Rectangle::new(Point::new(c.x - half.width, c.y - half.height), Size::new(2.0 * half.width, 2.0 * half.height)), 0.0, z);
        let house = Look { side: shade(CASE, 0.02), top: shade(CASE, 0.05), sides: METAL, face: METAL, wire: 0.45, ..plate };
        let (foot, top) = (square(Size::new(0.29, 0.29), PLATE_TOP), square(Size::new(0.23, 0.23), 0.68));
        m.wall(foot, top, house, false);
        m.lid(top, house);
        m.rim(top, house, 1.0);
        // The stem every cap sits on: a cross, in the switches' own blue.
        let stem = Look { side: SIGNAL, top: SIGNAL, wire: 0.0, ..house };
        for arm in [Size::new(0.10, 0.032), Size::new(0.032, 0.10)] {
            m.wall(square(arm, 0.68), square(arm, 0.80), stem, false);
            m.lid(square(arm, 0.80), stem);
        }
    }

    let (low, edge, top) = (slab(full, 0.34, FLOOR), slab(full, 0.34, CASE_TOP - 0.07), slab(full.shrink(0.07), 0.28, CASE_TOP));
    let case = Look { part: TOP, side: CASE, top: CASE, sides: METAL, face: PIERCED, wire: 1.0, span: [0.0; 4] }.over(low, top);
    m.wall(low, edge, case, false);
    // The chamfer catches the light.
    m.wall(edge, top, Look { side: shade(CASE, 0.09), ..case }, false);
    m.lid(top, case);
    m.rim(low, case, 0.7);
    m.rim(edge, case, 1.0);
    let (holes, isles) = (board::openings(u), 6);
    for (i, [x, y, w, h]) in holes.into_iter().enumerate() {
        let r = Rectangle::new(Point::new(x - w, y - h), Size::new(2.0 * w, 2.0 * h));
        let radius = if i < isles { 0.10 } else { 0.08 };
        m.wall(slab(r, radius, PLATE_TOP), slab(r, radius, CASE_TOP), Look { side: shade(CASE, -0.05), ..case }, i < isles);
        m.rim(slab(r, radius, CASE_TOP), case, 0.8);
    }

    let glass = unit(part(board::GLASS, u, 0.0));
    let screen = Look { part: GLASS, side: BEZEL, top: BEZEL, sides: METAL, face: GLASSY, wire: 1.0, ..case };
    m.block(slab(glass, 0.06, CASE_TOP - 0.02), slab(glass, 0.06, CASE_TOP + 0.02), screen);

    for (n, (_, k)) in caps().enumerate() {
        let r = cap_rect(k, u);
        let color = if board::dark(k) { MOD } else { CAP };
        let look = Look { part: n, side: color, top: color, sides: PLASTIC, face: CAP_FACE, wire: 1.0, ..case };
        m.block(slab(unit(r), CORNER, CAP_FOOT), slab(unit(face_of(r, u)), 0.075, CAP_TOP), look);
        let c = unit(r);
        m.halos.push([c.center_x(), c.center_y(), c.width / 2.0, c.height / 2.0, n as f32]);
    }

    // The cable, from far behind to its port, in one soft bend.
    let bend = |t: f32| {
        let p = [[-15.0, -21.0], [-11.0, -10.0], [-5.2, -9.5], [-5.2, -3.5]];
        let s = 1.0 - t;
        let weigh = |i: usize| s * s * s * p[0][i] + 3.0 * s * s * t * p[1][i] + 3.0 * s * t * t * p[2][i] + t * t * t * p[3][i];
        [weigh(0), weigh(1), 0.10 + 0.20 * t * t]
    };
    const PIECES: usize = 48;
    for i in 0..PIECES {
        let (a, b) = (i as f32 / PIECES as f32, (i + 1) as f32 / PIECES as f32);
        m.line(bend(a), bend(b), CABLE, [a, b], 1.6);
    }
    // Where the loose parts belong: dashed lines up from the corners of the case.
    let (x, y) = (full.width / 2.0 - 0.3, full.height / 2.0 - 0.3);
    for (x, y) in [(-x, -y), (x, -y), (-x, y), (x, y)] {
        m.line([x, y, FLOOR], [x, y, 5.4], GUIDE, [0.0, 1.0], 0.7);
    }
    m
}

/// Everything printed on the caps, as one picture of the whole keyboard from above: how much ink is where. It's written
/// with the page's own fonts and places, `fine` dots to a pixel.
fn ink(u: f32, fine: f32) -> (u32, u32, Vec<u8>) {
    let size = size_for(u) * fine;
    let (w, h) = (size.width.ceil() as usize, size.height.ceil() as usize);
    let mut dots = vec![0u8; w * h];
    let mut dot = |x: i32, y: i32, v: u8| {
        if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
            let d = &mut dots[y as usize * w + x as usize];
            *d = (*d).max(v);
        }
    };
    let mut fonts = text::font_system().write().expect("the font list");
    let mut pens = cosmic_text::SwashCache::new();
    for (_, k) in caps() {
        let r = cap_rect(k, u);
        let (lines, past) = board::mark(k.id, r, u);
        let half = board::mark_width(u) * fine / 2.0;
        for (points, close) in &lines {
            let ends = points.windows(2).map(|p| (p[0], p[1])).chain(close.then(|| (points[points.len() - 1], points[0])));
            for (a, b) in ends {
                let (a, b) = (Point::new(a.x * fine, a.y * fine), Point::new(b.x * fine, b.y * fine));
                let run = b - a;
                for y in (a.y.min(b.y) - half - 1.0) as i32..=(a.y.max(b.y) + half + 1.0) as i32 {
                    for x in (a.x.min(b.x) - half - 1.0) as i32..=(a.x.max(b.x) + half + 1.0) as i32 {
                        let p = Point::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                        let t = ((p.x * run.x + p.y * run.y) / (run.x * run.x + run.y * run.y).max(1e-6)).clamp(0.0, 1.0);
                        let off = (p.x - run.x * t).hypot(p.y - run.y * t);
                        dot(x, y, ((half + 0.5 - off).clamp(0.0, 1.0) * 255.0) as u8);
                    }
                }
            }
        }
        if k.legend.is_empty() || board::only_mark(k.legend) {
            continue;
        }
        let words = board::lettering(r, u, k.legend, past);
        let tall = words.line_height.to_absolute(words.size).0;
        let mut buffer = cosmic_text::Buffer::new(fonts.raw(), cosmic_text::Metrics::new(words.size.0, tall));
        buffer.set_size(fonts.raw(), words.max_width.is_finite().then_some(words.max_width), None);
        buffer.set_text(fonts.raw(), &words.content, &text::to_attributes(words.font), text::to_shaping(words.shaping, &words.content), None);
        buffer.shape_until_scroll(fonts.raw(), false);
        let rows = buffer.layout_runs().count() as f32;
        let top = words.position.y - if words.align_y == Vertical::Center { rows * tall / 2.0 } else { 0.0 };
        let glyphs: Vec<_> = buffer.layout_runs().flat_map(|run| run.glyphs.iter().map(move |g| g.physical((words.position.x * fine, (top + run.line_y) * fine), fine)).collect::<Vec<_>>()).collect();
        for g in glyphs {
            let Some(image) = pens.get_image(fonts.raw(), g.cache_key) else { continue };
            let wide = image.placement.width as usize;
            if image.data.len() != wide * image.placement.height as usize {
                continue;
            }
            for (i, v) in image.data.iter().enumerate() {
                dot(g.x + image.placement.left + (i % wide) as i32, g.y - image.placement.top + (i / wide) as i32, *v);
            }
        }
    }
    (w as u32, h as u32, dots)
}

// ---- The drawing.

const SMOOTH: u32 = 4;
const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The model as the card holds it, for one key unit.
struct Cast {
    u: f32,
    fine: f32,
    corners: wgpu::Buffer,
    faces: wgpu::Buffer,
    lines: wgpu::Buffer,
    halos: wgpu::Buffer,
    counts: [u32; 3],
    bound: wgpu::BindGroup,
}

/// The pictures in between, for one window size.
struct Plates {
    size: (u32, u32),
    raw: wgpu::TextureView,
    depth: wgpu::TextureView,
    scene: wgpu::TextureView,
    glows: [wgpu::TextureView; 2],
    /// What each step reads: the scene, then one glow, then the other, and the scene with its glow.
    reads: [wgpu::BindGroup; 4],
}

pub struct Studio {
    values: wgpu::Buffer,
    soft: wgpu::Sampler,
    scene_in: wgpu::BindGroupLayout,
    post_in: wgpu::BindGroupLayout,
    ground: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    line: wgpu::RenderPipeline,
    halo: wgpu::RenderPipeline,
    /// Pick what glows, spread it four times, and finish.
    post: [wgpu::RenderPipeline; 6],
    cast: Option<Cast>,
    plates: Option<Plates>,
    used: bool,
}

fn buffer(device: &wgpu::Device, queue: &wgpu::Queue, bytes: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let b = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes.len() as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    queue.write_buffer(&b, 0, bytes);
    b
}

fn floats<const N: usize>(rows: &[[f32; N]]) -> Vec<u8> {
    rows.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
}

fn texture(device: &wgpu::Device, (width, height): (u32, u32), format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

impl Studio {
    fn cast(&self, device: &wgpu::Device, queue: &wgpu::Queue, u: f32, fine: f32) -> Cast {
        let m = model(u);
        let (width, height, dots) = ink(u, fine);
        let print = texture(device, (width, height), wgpu::TextureFormat::R8Unorm, 1, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        queue.write_texture(
            print.as_image_copy(),
            &dots,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width), rows_per_image: None },
            print.size(),
        );
        let faces: Vec<u8> = m.faces.iter().flat_map(|i| i.to_le_bytes()).collect();
        Cast {
            u,
            fine,
            corners: buffer(device, queue, &floats(&m.corners), wgpu::BufferUsages::VERTEX),
            faces: buffer(device, queue, &faces, wgpu::BufferUsages::INDEX),
            lines: buffer(device, queue, &floats(&m.lines), wgpu::BufferUsages::VERTEX),
            halos: buffer(device, queue, &floats(&m.halos), wgpu::BufferUsages::VERTEX),
            counts: [m.faces.len() as u32, m.lines.len() as u32, m.halos.len() as u32],
            bound: self.bind(device, &self.scene_in, &[&print.create_view(&Default::default())]),
        }
    }

    fn bind(&self, device: &wgpu::Device, layout: &wgpu::BindGroupLayout, views: &[&wgpu::TextureView]) -> wgpu::BindGroup {
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let mut entries = vec![entry(0, self.values.as_entire_binding()), entry(2, wgpu::BindingResource::Sampler(&self.soft))];
        entries.extend(views.iter().zip([1, 3]).map(|(v, at)| entry(at, wgpu::BindingResource::TextureView(v))));
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
    }

    fn plates(&self, device: &wgpu::Device, size: (u32, u32)) -> Plates {
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let read = drawn | wgpu::TextureUsages::TEXTURE_BINDING;
        let view = |size, format, samples, usage| texture(device, size, format, samples, usage).create_view(&Default::default());
        let small = (size.0 / 4, size.1 / 4);
        let scene = view(size, LIGHT, 1, read);
        let glows = [view(small, LIGHT, 1, read), view(small, LIGHT, 1, read)];
        let [a, b] = &glows;
        // Where a step reads only one picture, the other place gets one it doesn't draw on.
        let reads = [[&scene, b], [a, &scene], [b, &scene], [&scene, a]].map(|v| self.bind(device, &self.post_in, &v));
        Plates { size, raw: view(size, LIGHT, SMOOTH, drawn), depth: view(size, DEPTH, SMOOTH, drawn), scene, glows, reads }
    }
}

impl shader::Primitive for Shot {
    type Pipeline = Studio;

    fn prepare(&self, s: &mut Studio, device: &wgpu::Device, queue: &wgpu::Queue, _: &Rectangle, view: &Viewport) {
        let window = view.logical_size();
        let values = self.intro.values(window, view.scale_factor(), &self.light);
        queue.write_buffer(&s.values, 0, &bytes(&values));
        let u = values[1][2];
        let fine = view.scale_factor() * 2.0;
        if s.cast.as_ref().is_none_or(|c| c.u != u || c.fine != fine) {
            s.cast = Some(s.cast(device, queue, u, fine));
        }
        // A very big window gets a slightly softer picture instead of a slow one.
        let full = view.physical_size();
        let less = (4.2e6 / (full.width as f32 * full.height as f32)).sqrt().min(1.0);
        let size = ((full.width as f32 * less) as u32, (full.height as f32 * less) as u32);
        if s.plates.as_ref().is_none_or(|p| p.size != size) {
            s.plates = Some(s.plates(device, size));
        }
        s.used = true;
        LIVE.store(true, Ordering::Relaxed);
    }

    fn render(&self, s: &Studio, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, clip: &Rectangle<u32>) {
        let (Some(cast), Some(plates)) = (&s.cast, &s.plates) else { return };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("loading screen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &plates.raw, depth_slice: None, resolve_target: Some(&plates.scene), ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Discard } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &plates.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &cast.bound, &[]);
            pass.set_pipeline(&s.ground);
            pass.draw(0..4, 0..1);
            pass.set_pipeline(&s.solid);
            pass.set_vertex_buffer(0, cast.corners.slice(..));
            pass.set_index_buffer(cast.faces.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..cast.counts[0], 0, 0..1);
            pass.set_pipeline(&s.halo);
            pass.set_vertex_buffer(0, cast.halos.slice(..));
            pass.draw(0..6, 0..cast.counts[2]);
            pass.set_pipeline(&s.line);
            pass.set_vertex_buffer(0, cast.lines.slice(..));
            pass.draw(0..6, 0..cast.counts[1]);
        }
        let [a, b] = &plates.glows;
        for (i, (to, read)) in [(a, 0), (b, 1), (a, 2), (b, 1), (a, 2), (target, 3)].into_iter().enumerate() {
            let last = i == 5;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("loading screen glow"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: if last { wgpu::LoadOp::Load } else { clear }, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if last {
                pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
            }
            pass.set_pipeline(&s.post[i]);
            pass.set_bind_group(0, &plates.reads[read], &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

impl shader::Pipeline for Studio {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Studio {
        let desk = include_str!("desk.wgsl");
        let film = include_str!("film.wgsl");
        // The last steps need the scene's list of values, but none of its drawing.
        let shared = &film[..film.find("const CAPS").expect("film.wgsl has its values first")];
        let compile = |code: String| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("loading screen"), source: wgpu::ShaderSource::Wgsl(code.into()) });
        let scene = compile(format!("{desk}{film}"));
        let glow = compile(format!("{desk}{shared}{}", include_str!("bloom.wgsl")));

        let seen = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: seen, ty, count: None };
        let values = entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None });
        let picture = |at| entry(at, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false });
        let soft = entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering));
        let layout = |entries: &[_]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries });
        let scene_in = layout(&[values, picture(1), soft]);
        let post_in = layout(&[values, picture(1), soft, picture(3)]);

        struct Way<'a> {
            module: &'a wgpu::ShaderModule,
            input: &'a wgpu::BindGroupLayout,
            entries: (&'a str, &'a str),
            buffers: &'a [wgpu::VertexBufferLayout<'a>],
            strip: bool,
            /// Hides what's behind it, for a thing in the scene.
            depth: Option<bool>,
            target: wgpu::ColorTargetState,
            cover: bool,
        }
        let make = |w: Way| {
            let pipes = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[w.input], push_constant_ranges: &[] });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(w.entries.1),
                layout: Some(&pipes),
                vertex: wgpu::VertexState { module: w.module, entry_point: Some(w.entries.0), compilation_options: Default::default(), buffers: w.buffers },
                primitive: wgpu::PrimitiveState { topology: if w.strip { wgpu::PrimitiveTopology::TriangleStrip } else { wgpu::PrimitiveTopology::TriangleList }, ..Default::default() },
                depth_stencil: w.depth.map(|hides| wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: hides, depth_compare: wgpu::CompareFunction::LessEqual, stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState { count: if w.depth.is_some() { SMOOTH } else { 1 }, alpha_to_coverage_enabled: w.cover, ..Default::default() },
                fragment: Some(wgpu::FragmentState { module: w.module, entry_point: Some(w.entries.1), compilation_options: Default::default(), targets: &[Some(w.target)] }),
                multiview: None,
                cache: None,
            })
        };
        // The fourth number of the scene says how much of a colour is light, so things leave it alone.
        let thing = wgpu::ColorTargetState { format: LIGHT, blend: None, write_mask: wgpu::ColorWrites::COLOR };
        let more = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let shine = wgpu::ColorTargetState { format: LIGHT, blend: Some(wgpu::BlendState { color: more, alpha: more }), write_mask: wgpu::ColorWrites::ALL };
        let lists = |stride: u64, step_mode, attributes| wgpu::VertexBufferLayout { array_stride: stride * 4, step_mode, attributes };
        let (corner, each) = (wgpu::VertexStepMode::Vertex, wgpu::VertexStepMode::Instance);
        let corners = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x3];
        let ends = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4];
        let boxes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32];
        let (corners, ends, boxes) = ([lists(12, corner, &corners)], [lists(10, each, &ends)], [lists(5, each, &boxes)]);
        let in_scene = |entries, buffers, strip, hides, target, cover| make(Way { module: &scene, input: &scene_in, entries, buffers, strip, depth: Some(hides), target, cover });
        let ground = in_scene(("ground_corner", "ground"), &[], true, false, thing.clone(), false);
        let solid = in_scene(("solid_corner", "solid"), &corners, false, true, thing, true);
        let line = in_scene(("line_corner", "line"), &ends, false, false, shine.clone(), false);
        let halo = in_scene(("halo_corner", "halo"), &boxes, false, false, shine, false);
        let post = ["pick", "smear_x", "smear_y", "wide_x", "wide_y", "finish"].map(|step| {
            let target = if step == "finish" { wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL } } else { LIGHT.into() };
            make(Way { module: &glow, input: &post_in, entries: ("full", step), buffers: &[], strip: false, depth: None, target, cover: false })
        });

        Studio {
            values: device.create_buffer(&wgpu::BufferDescriptor { label: None, size: VALUES as u64 * 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            soft: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            scene_in,
            post_in,
            ground,
            solid,
            line,
            halo,
            post,
            cast: None,
            plates: None,
            used: false,
        }
    }

    /// After it has played, nothing of it stays on the card.
    fn trim(&mut self) {
        if !std::mem::take(&mut self.used) {
            (self.cast, self.plates) = (None, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::intro::CAPS;
    use super::*;

    #[test]
    fn the_model_is_whole() {
        let m = model(42.0);
        let count = m.corners.len() as u32;
        assert!(m.faces.len().is_multiple_of(3) && m.faces.iter().all(|i| *i < count));
        assert!(m.corners.iter().flatten().chain(m.lines.iter().flatten()).all(|v| v.is_finite()));
        assert_eq!(m.halos.len(), CAPS);
    }

    #[test]
    fn every_printed_cap_has_ink_and_the_space_bar_has_none() {
        for f in super::super::style::FONTS {
            text::font_system().write().unwrap().load_font(f.into());
        }
        let (u, fine) = (42.0, 2.0);
        let (w, _, dots) = ink(u, fine);
        for (_, k) in caps() {
            let r = face_of(cap_rect(k, u), u) * fine;
            let inked = (r.y as u32..(r.y + r.height) as u32).any(|y| (r.x as u32..(r.x + r.width) as u32).any(|x| dots[(y * w + x) as usize] > 128));
            assert_eq!(inked, !k.legend.is_empty(), "{}", k.id);
        }
    }
}
