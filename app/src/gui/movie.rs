use crate::gui::MENU_HEIGHT;
use ruffle_render_wgpu::descriptors::Descriptors;
use ruffle_render_wgpu::target::{RenderTarget, RenderTargetFrame};
use std::borrow::Cow;
use std::sync::Arc;
use wgpu::util::DeviceExt;

#[derive(Debug)]
pub struct MovieViewRenderer {
    bind_group_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    vertices: wgpu::Buffer,
}

fn get_vertices(has_menu: bool, height: u32, scale_factor: f64) -> [[f32; 4]; 6] {
    let top = if has_menu {
        let menu_height = MENU_HEIGHT as f64 * scale_factor;
        1.0 - ((menu_height / height as f64) * 2.0) as f32
    } else {
        1.0
    };
    // x y u v
    [
        [-1.0, top, 0.0, 0.0],  // tl
        [1.0, top, 1.0, 0.0],   // tr
        [1.0, -1.0, 1.0, 1.0],  // br
        [1.0, -1.0, 1.0, 1.0],  // br
        [-1.0, -1.0, 0.0, 1.0], // bl
        [-1.0, top, 0.0, 0.0],  // tl
    ]
}

impl MovieViewRenderer {
    pub fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        has_menu: bool,
        height: u32,
        scale_factor: f64,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("blit.wgsl"))),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                entry_point: Some("vs_main"),
                module: &module,
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 4 * 4,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    // 0: vec2 position
                    // 1: vec2 texture coordinates
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                })],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                unclipped_depth: false,
                conservative: false,
                cull_mode: None,
                front_face: wgpu::FrontFace::default(),
                polygon_mode: wgpu::PolygonMode::default(),
                strip_index_format: None,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                alpha_to_coverage_enabled: false,
                count: 1,
                mask: !0,
            },

            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(if surface_format.is_srgb() {
                    "fs_main_srgb_framebuffer"
                } else {
                    "fs_main_linear_framebuffer"
                }),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&get_vertices(has_menu, height, scale_factor)),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            bind_group_layout,
            pipeline,
            sampler,
            vertices,
        }
    }

    pub fn update_resolution(
        &self,
        descriptors: &Descriptors,
        has_menu: bool,
        height: u32,
        scale_factor: f64,
    ) {
        descriptors.queue.write_buffer(
            &self.vertices,
            0,
            bytemuck::cast_slice(&get_vertices(has_menu, height, scale_factor)),
        );
    }
}

#[derive(Debug)]
pub struct MovieView {
    renderer: Arc<MovieViewRenderer>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    #[cfg(feature = "tracy_images")]
    tracy_frame_captures: crate::tracy::FrameCapturesHolder,
}

impl MovieView {
    pub fn new(
        renderer: Arc<MovieViewRenderer>,
        device: &wgpu::Device,
        width: u32,
        height: u32,
        #[cfg(feature = "tracy_images")] tracy_frame_captures: crate::tracy::FrameCapturesHolder,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &renderer.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&renderer.sampler),
                },
            ],
        });
        #[cfg(feature = "tracy_images")]
        tracy_frame_captures.set_target(device, Some(&texture));
        Self {
            renderer,
            texture,
            view,
            bind_group,
            #[cfg(feature = "tracy_images")]
            tracy_frame_captures,
        }
    }

    /// AQW build: what draws this view's texture (see `blit`), for a window frame drawn from
    /// the present thread after this view may have been resized.
    pub fn bind_group(&self) -> wgpu::BindGroup {
        self.bind_group.clone()
    }

    /// Uploads a contiguous horizontal band of premultiplied RGBA8 pixels into this view's
    /// texture (used by `ruffle_render_software::SoftwareRenderBackend` on CPU adapters).
    pub fn upload_rgba_rows(
        &self,
        queue: &wgpu::Queue,
        width: u32,
        y_offset: u32,
        rows_height: u32,
        rgba_rows: &[u8],
    ) {
        if width == 0 || rows_height == 0 {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: y_offset,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rgba_rows,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(rows_height),
            },
            wgpu::Extent3d {
                width,
                height: rows_height,
                depth_or_array_layers: 1,
            },
        );
    }
}

/// Bridges [`MovieView`] to [`ruffle_render_software::SoftwareTarget`] so the 2D CPU renderer
/// uploads only changed scanline bands into the existing `MovieView` presentation texture.
#[derive(Debug)]
pub struct MovieViewSoftwareTarget {
    view: MovieView,
    descriptors: Arc<Descriptors>,
}

impl MovieViewSoftwareTarget {
    pub fn new(view: MovieView, descriptors: Arc<Descriptors>) -> Self {
        Self { view, descriptors }
    }

    pub fn bind_group(&self) -> wgpu::BindGroup {
        self.view.bind_group()
    }
}

impl ruffle_render_software::SoftwareTarget for MovieViewSoftwareTarget {
    fn resize(&mut self, width: u32, height: u32) {
        if self.view.width() != width || self.view.height() != height {
            self.view.resize(&self.descriptors.device, width, height);
        }
    }

    fn present_rgba(
        &mut self,
        width: u32,
        _height: u32,
        y_offset: u32,
        rows_height: u32,
        rgba_rows: &[u8],
    ) {
        self.view
            .upload_rgba_rows(&self.descriptors.queue, width, y_offset, rows_height, rgba_rows);
    }
}

/// AQW build: draws a movie view's texture (`bind_group`) into `render_pass`.
pub fn blit(
    renderer: &MovieViewRenderer,
    bind_group: &wgpu::BindGroup,
    render_pass: &mut wgpu::RenderPass<'static>,
) {
    render_pass.set_pipeline(&renderer.pipeline);
    render_pass.set_bind_group(0, bind_group, &[]);
    render_pass.set_vertex_buffer(0, renderer.vertices.slice(..));
    render_pass.draw(0..6, 0..1);
}

impl RenderTarget for MovieView {
    type Frame = MovieViewFrame;

    fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        *self = MovieView::new(
            self.renderer.clone(),
            device,
            width,
            height,
            #[cfg(feature = "tracy_images")]
            self.tracy_frame_captures.clone(),
        );
    }

    fn format(&self) -> wgpu::TextureFormat {
        self.texture.format()
    }

    fn width(&self) -> u32 {
        self.texture.width()
    }

    fn height(&self) -> u32 {
        self.texture.height()
    }

    fn get_next_texture(&mut self) -> Option<Self::Frame> {
        // `TextureView` is a ref-counted handle; cloning avoids allocating a new RTV descriptor
        // on DX12/Vulkan every frame (recreated automatically when `resize` rebuilds `MovieView`).
        Some(MovieViewFrame(self.view.clone()))
    }

    fn submit<I: IntoIterator<Item = wgpu::CommandBuffer>>(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        command_buffers: I,
        _frame: Self::Frame,
    ) -> wgpu::SubmissionIndex {
        queue.submit(command_buffers)
    }

    /// AQW build: the texture is shown by the window's frame, drawn on the same thread after
    /// this (see `GuiController::render`).
    fn submit_later(
        &self,
        _frame: Self::Frame,
    ) -> Result<ruffle_render_wgpu::target::LaterSubmit, Self::Frame> {
        Ok(Box::new(|queue, command_buffers| {
            queue.submit(command_buffers)
        }))
    }
}

#[derive(Debug)]
pub struct MovieViewFrame(wgpu::TextureView);

impl RenderTargetFrame for MovieViewFrame {
    fn into_view(self) -> wgpu::TextureView {
        self.0
    }

    fn view(&self) -> &wgpu::TextureView {
        &self.0
    }
}
