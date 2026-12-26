//! What lies behind the opening in the window's case: the desk the keyboard stands on, drawn by the graphics card.

use iced::widget::shader::{self, Viewport};
use iced::{Rectangle, Size, mouse, wgpu};

use super::board;
use super::style::BAR;

/// The desk as it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Desk {
    /// The opening reaches to the window's right edge: there is no panel.
    pub wide: bool,
    /// How much of a keyboard lies there: its shadow, 0 to 1.
    pub board: f32,
}

/// One drawing of the desk. Less than solid, it covers what is drawn on the desk with the desk itself.
#[derive(Debug, Clone, Copy)]
pub struct Sheet {
    pub desk: Desk,
    pub alpha: f32,
}

/// The shared part of the shaders' values, for a window of this size.
pub fn room(window: Size, scale: f32, desk: Desk) -> [[f32; 4]; 4] {
    let stage = super::stage(window, desk.wide);
    // The desk stays put when the opening grows, so the keyboard's place is always the narrow one's.
    let (board, u) = super::board_in(window);
    let half = board::size_for(u);
    [
        [stage.x, stage.y, stage.width, stage.height],
        [board.x + half.width / 2.0, board.y + half.height / 2.0, u, desk.board],
        [half.width / 2.0 / u, half.height / 2.0 / u, scale, super::OPENING],
        [BAR.r, BAR.g, BAR.b, 1.0],
    ]
}

pub fn bytes(values: &[[f32; 4]]) -> Vec<u8> {
    values.as_flattened().iter().flat_map(|v| v.to_le_bytes()).collect()
}

impl<Message> shader::Program<Message> for Sheet {
    type State = ();
    type Primitive = Sheet;

    fn draw(&self, (): &(), _: mouse::Cursor, _: Rectangle) -> Sheet {
        *self
    }
}

pub struct Printer {
    pipeline: wgpu::RenderPipeline,
    values: wgpu::Buffer,
    bound: wgpu::BindGroup,
}

impl shader::Primitive for Sheet {
    type Pipeline = Printer;

    fn prepare(&self, p: &mut Printer, _: &wgpu::Device, queue: &wgpu::Queue, _: &Rectangle, view: &Viewport) {
        queue.write_buffer(&p.values, 0, &bytes(&room(view.logical_size(), view.scale_factor(), self.desk)));
    }

    fn draw(&self, p: &Printer, pass: &mut wgpu::RenderPass<'_>) -> bool {
        // How solid it is comes with the drawing, so sheets on top of each other share their values.
        pass.set_blend_constant(wgpu::Color { r: self.alpha.into(), g: self.alpha.into(), b: self.alpha.into(), a: self.alpha.into() });
        pass.set_pipeline(&p.pipeline);
        pass.set_bind_group(0, &p.bound, &[]);
        pass.draw(0..3, 0..1);
        true
    }
}

impl shader::Pipeline for Printer {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Printer {
        let code = concat!(include_str!("desk.wgsl"), include_str!("stage.wgsl"));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(code.into()) });
        let over = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::OneMinusConstant, operation: wgpu::BlendOperation::Add };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: None, compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState { color: over, alpha: over }), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview: None,
            cache: None,
        });
        let values = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: values.as_entire_binding() }],
        });
        Printer { pipeline, values, bound }
    }
}
