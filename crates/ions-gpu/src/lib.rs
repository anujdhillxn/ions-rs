//! Puts an ions frame on screen with the GPU: every shape in one instanced draw. The same code
//! draws into a browser's canvas (WebGPU or WebGL 2) and a native window or lock screen (Vulkan).

use bytemuck::{Pod, Zeroable};
use ions::{Rgba, Shape};
use wgpu::util::DeviceExt;

/// Draws frames on a surface: a window, a lock screen or a canvas.
pub struct Painter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}

impl Painter {
    /// Draws on [surface], which is [size] device pixels.
    pub async fn new(instance: &wgpu::Instance, surface: wgpu::Surface<'static>, size: [u32; 2]) -> Result<Painter, String> {
        let (adapter, device, queue) = connect(instance, Some(&surface)).await?;
        let capabilities = surface.get_capabilities(&adapter);
        // Blending in the colours' own (non-linear) space, as a 2D canvas does, so the glows look the same.
        let format = capabilities.formats.iter().copied().find(|f| !f.is_srgb()).or(capabilities.formats.first().copied());
        let format = format.ok_or("the surface takes no formats")?;
        let alpha_mode = [wgpu::CompositeAlphaMode::PreMultiplied, wgpu::CompositeAlphaMode::Opaque]
            .into_iter()
            .find(|mode| capabilities.alpha_modes.contains(mode))
            .unwrap_or(capabilities.alpha_modes[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size[0].max(1),
            height: size[1].max(1),
            desired_maximum_frame_latency: 2,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&device, &config);
        let renderer = Renderer::new(&device, format);
        Ok(Painter { device, queue, surface, config, renderer })
    }

    /// The surface is now [size] device pixels.
    pub fn resize(&mut self, size: [u32; 2]) {
        let size = size.map(|s| s.max(1));
        if size != [self.config.width, self.config.height] {
            (self.config.width, self.config.height) = (size[0], size[1]);
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Clears to [background] and draws [shapes], which are placed in logical pixels: [scale]
    /// device pixels each. Waits for the screen's next refresh when it's ahead.
    pub fn paint(&mut self, shapes: &[Shape], background: Rgba, scale: f32) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let size = [self.config.width, self.config.height];
        let commands = self.renderer.render(&self.device, &self.queue, &view, size, shapes, background, scale);
        self.queue.submit([commands]);
        self.queue.present(frame);
    }
}

async fn connect(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let options = wgpu::RequestAdapterOptions { compatible_surface: surface, ..Default::default() };
    let adapter = instance.request_adapter(&options).await.map_err(|e| format!("no graphics adapter: {e}"))?;
    let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
    let descriptor = wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() };
    let (device, queue) = adapter.request_device(&descriptor).await.map_err(|e| format!("no graphics device: {e}"))?;
    Ok((adapter, device, queue))
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    size: [f32; 2],
    pixel: f32,
    _pad: f32,
}

/// The pipeline and buffers that draw shapes into a texture of one format.
struct Renderer {
    pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    shapes: wgpu::Buffer,
}

impl Renderer {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Renderer {
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        let module = device.create_shader_module(wgpu::include_wgsl!("shapes.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shapes"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32, 5 => Float32, 6 => Uint32
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shapes"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Shape>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let shapes = shape_buffer(device, 1024);
        Renderer { pipeline, globals, bind_group, shapes }
    }

    /// The commands that clear [view] ([size] device pixels) to [background] and draw [shapes] on it.
    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        size: [u32; 2],
        shapes: &[Shape],
        background: Rgba,
        scale: f32,
    ) -> wgpu::CommandBuffer {
        let globals = Globals { size: size.map(|s| s as f32 / scale), pixel: 1.0 / scale, _pad: 0.0 };
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        if self.shapes.size() < size_of_val(shapes) as u64 {
            self.shapes = shape_buffer(device, shapes.len().next_power_of_two());
        }
        queue.write_buffer(&self.shapes, 0, bytemuck::cast_slice(shapes));

        let [r, g, b, a] = background.0.map(f64::from);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: r * a, g: g * a, b: b * a, a }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if !shapes.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_vertex_buffer(0, self.shapes.slice(..));
                pass.draw(0..6, 0..shapes.len() as u32);
            }
        }
        encoder.finish()
    }
}

fn shape_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("shapes"),
        contents: bytemuck::cast_slice(&vec![Shape::zeroed(); count]),
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
    })
}

#[cfg(test)]
mod tests {
    use ions::{CIRCLE, LINE};

    use super::*;

    const SIDE: u32 = 64;
    const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

    /// [shapes] drawn on a black 64×64 texture by this machine's GPU, as the red channel of each
    /// pixel (row by row); None without a GPU.
    fn drawn(shapes: &[Shape], scale: f32) -> Option<Vec<u8>> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (_, device, queue) = pollster::block_on(connect(&instance, None)).ok()?;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let commands = Renderer::new(&device, format).render(&device, &queue, &view, [SIDE; 2], shapes, Rgba::BLACK, scale);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(SIDE * SIDE * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIDE * 4), rows_per_image: None },
            },
            wgpu::Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: 1 },
        );
        queue.submit([commands, encoder.finish()]);
        readback.map_async(wgpu::MapMode::Read, .., |result| result.expect("readable"));
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let pixels = readback.get_mapped_range(..).unwrap();
        Some(pixels.chunks(4).map(|rgba| rgba[0]).collect())
    }

    fn at(pixels: &[u8], x: u32, y: u32) -> u8 {
        pixels[(y * SIDE + x) as usize]
    }

    fn solid(kind: u32, a: [f32; 2], b: [f32; 2], width: f32) -> Shape {
        Shape { a, b, color_a: WHITE, color_b: WHITE, width, alpha: 1.0, kind, _pad: 0 }
    }

    #[test]
    fn a_circle_fills_its_radius_and_no_more() {
        let Some(pixels) = drawn(&[solid(CIRCLE, [32.0, 32.0], [32.0, 32.0], 10.0)], 1.0) else {
            return eprintln!("skipped: no GPU");
        };

        let across: Vec<u8> = (20..45).map(|x| at(&pixels, x, 32)).collect();
        // Pixels 22 to 41 have their centres within 10 of 32.5: the two at the edge only just.
        assert_eq!([at(&pixels, 23, 32), at(&pixels, 32, 32), at(&pixels, 40, 32)], [255; 3], "{across:?}");
        assert!(at(&pixels, 22, 32) > 240 && at(&pixels, 41, 32) > 240, "{across:?}");
        assert_eq!([at(&pixels, 21, 32), at(&pixels, 42, 32)], [0, 0], "{across:?}");
    }

    #[test]
    fn a_circle_is_shaded_from_its_centre_to_its_edge() {
        let shape = Shape { color_b: [0.0, 0.0, 0.0, 1.0], ..solid(CIRCLE, [32.0, 32.0], [32.0, 32.0], 20.0) };
        let Some(pixels) = drawn(&[shape], 1.0) else { return eprintln!("skipped: no GPU") };

        let outward: Vec<u8> = (32..50).map(|x| at(&pixels, x, 32)).collect();
        assert!(outward.windows(2).all(|w| w[0] >= w[1]), "{outward:?}");
        assert!((120..=135).contains(&at(&pixels, 42, 32)), "{outward:?}");
    }

    #[test]
    fn a_line_runs_between_its_ends_as_wide_as_it_is() {
        let Some(pixels) = drawn(&[solid(LINE, [8.0, 40.0], [56.0, 40.0], 4.0)], 1.0) else {
            return eprintln!("skipped: no GPU");
        };

        let down: Vec<u8> = (35..46).map(|y| at(&pixels, 32, y)).collect();
        assert_eq!([at(&pixels, 32, 38), at(&pixels, 32, 41)], [255, 255], "{down:?}");
        assert_eq!([at(&pixels, 32, 36), at(&pixels, 32, 43)], [0, 0], "{down:?}");
        assert_eq!([at(&pixels, 4, 40), at(&pixels, 60, 40)], [0, 0]);
    }

    #[test]
    fn a_hairline_shows_faintly_rather_than_vanishing() {
        let Some(pixels) = drawn(&[solid(LINE, [8.0, 40.5], [56.0, 40.5], 0.25)], 1.0) else {
            return eprintln!("skipped: no GPU");
        };

        assert!((50..=80).contains(&at(&pixels, 32, 40)), "{}", at(&pixels, 32, 40));
    }

    #[test]
    fn shapes_are_placed_in_logical_pixels() {
        // At 2 device pixels each, a circle of radius 5 at (16, 16) covers device pixels 22 to 42.
        let Some(pixels) = drawn(&[solid(CIRCLE, [16.0, 16.0], [16.0, 16.0], 5.0)], 2.0) else {
            return eprintln!("skipped: no GPU");
        };

        assert_eq!([at(&pixels, 23, 32), at(&pixels, 40, 32)], [255, 255]);
        assert_eq!([at(&pixels, 20, 32), at(&pixels, 43, 32)], [0, 0]);
    }
}
