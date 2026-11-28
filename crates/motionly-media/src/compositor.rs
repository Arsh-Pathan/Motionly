use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use motionly_core::EvaluatedFrame;
use std::collections::HashMap;
use std::path::PathBuf;
use wgpu::util::DeviceExt;

use crate::decoder::VideoFrameCache;
use crate::text_render::{FontLibrary, rasterize_text_overlay};

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct LayerUniforms {
    // cx, cy, zoom, motion_blur
    cam_center_zoom: [f32; 4],
    // vx, vy, aspect, wipe_progress
    cam_velocity: [f32; 4],
    // left, top, right, bottom
    crop: [f32; 4],
    // scale, offset_x, offset_y, rotation_rad
    transform: [f32; 4],
    // slide_x, slide_y, opacity, transition_scale
    slide_opacity: [f32; 4],
    // brightness, contrast, saturation, vignette
    color_fx: [f32; 4],
    // blur_radius, texel_w, texel_h, chroma_enabled
    blur_params: [f32; 4],
    // key_r, key_g, key_b, similarity
    chroma_key: [f32; 4],
    // smoothness, spill_reduction, bg_r, bg_g
    chroma_extra: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct OverlayUniforms {
    // center_x, center_y, half_w, half_h in NDC (-1..1) or normalized (0..1)
    rect: [f32; 4],
    // mode: 0 = texture, 1 = ripple ring; arg1 = opacity/age
    params: [f32; 4],
}

const COMPOSITOR_WGSL: &str = r#"
struct LayerUniforms {
    cam_center_zoom: vec4<f32>,
    cam_velocity: vec4<f32>,
    crop: vec4<f32>,
    transform: vec4<f32>,
    slide_opacity: vec4<f32>,
    color_fx: vec4<f32>,
    blur_params: vec4<f32>,
    chroma_key: vec4<f32>,
    chroma_extra: vec4<f32>,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_samp: sampler;
@group(0) @binding(2) var<uniform> u: LayerUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 6>(
        vec2<f32>(-1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0)
    );
    var uvs = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0)
    );
    var out: VsOut;
    out.pos = vec4<f32>(positions[vid], 0.0, 1.0);
    out.uv = uvs[vid];
    return out;
}

fn sample_fx(uv: vec2<f32>) -> vec4<f32> {
    let blur = u.blur_params.x;
    let texel = vec2<f32>(u.blur_params.y, u.blur_params.z);
    let mblur = u.cam_center_zoom.w;
    let vel = vec2<f32>(u.cam_velocity.x, u.cam_velocity.y) * mblur * 0.018;

    if (blur <= 0.15 && length(vel) <= 0.0005) {
        return textureSampleLevel(src_tex, src_samp, uv, 0.0);
    }

    var acc = vec4<f32>(0.0);
    var total_w = 0.0;

    if (blur > 0.15) {
        let r = blur * texel;
        let offsets = array<vec2<f32>, 9>(
            vec2<f32>(0.0, 0.0),
            vec2<f32>(-1.0, -1.0), vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0),
            vec2<f32>(-1.0,  0.0),                       vec2<f32>(1.0,  0.0),
            vec2<f32>(-1.0,  1.0), vec2<f32>(0.0,  1.0), vec2<f32>(1.0,  1.0)
        );
        let weights = array<f32, 9>(
            0.22,
            0.09, 0.11, 0.09,
            0.11,       0.11,
            0.09, 0.11, 0.09
        );
        for (var i = 0u; i < 9u; i++) {
            let suv = clamp(uv + offsets[i] * r, vec2<f32>(0.0), vec2<f32>(1.0));
            acc += textureSampleLevel(src_tex, src_samp, suv, 0.0) * weights[i];
            total_w += weights[i];
        }
    } else {
        for (var i = -2; i <= 2; i++) {
            let suv = clamp(uv + vel * (f32(i) * 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
            acc += textureSampleLevel(src_tex, src_samp, suv, 0.0);
            total_w += 1.0;
        }
    }
    return acc / max(total_w, 0.0001);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let wipe = u.cam_velocity.w;
    if (in.uv.x > wipe) {
        discard;
    }

    // Apply Camera Zoom & Pan
    let cam_c = vec2<f32>(u.cam_center_zoom.x, u.cam_center_zoom.y);
    let cam_z = max(u.cam_center_zoom.z, 1.0);
    var p = (in.uv - vec2<f32>(0.5, 0.5)) / cam_z + cam_c;

    // Apply Slide transition
    p = p - vec2<f32>(u.slide_opacity.x, u.slide_opacity.y);

    // Apply Layer Transform (scale, offset, rotation)
    let scale = max(u.transform.x * u.slide_opacity.w, 0.05);
    let offset = vec2<f32>(u.transform.y, u.transform.z);
    let ang = u.transform.w;
    var q = (p - vec2<f32>(0.5, 0.5) - offset) / scale;
    if (abs(ang) > 0.0001) {
        let ca = cos(-ang);
        let sa = sin(-ang);
        let aspect = max(u.cam_velocity.z, 0.1);
        q.x *= aspect;
        q = vec2<f32>(q.x * ca - q.y * sa, q.x * sa + q.y * ca);
        q.x /= aspect;
    }
    let uv = q + vec2<f32>(0.5, 0.5);

    // Crop bounds
    let c_left = u.crop.x;
    let c_top = u.crop.y;
    let c_right = 1.0 - u.crop.z;
    let c_bottom = 1.0 - u.crop.w;
    if (uv.x < c_left || uv.x > c_right || uv.y < c_top || uv.y > c_bottom) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    var col = sample_fx(uv);

    // Chroma Key (Green Screen)
    if (u.blur_params.w > 0.5) {
        let key = u.chroma_key.xyz;
        let sim = u.chroma_key.w;
        let smooth_v = max(u.chroma_extra.x, 0.01);
        let spill = u.chroma_extra.y;
        let d = distance(col.rgb, key);
        let alpha_key = smoothstep(sim, sim + smooth_v, d);
        col.a *= alpha_key;
        if (spill > 0.01) {
            let max_rb = max(col.r, col.b);
            let green_excess = max(col.g - max_rb, 0.0);
            col.g -= green_excess * spill * (1.0 - alpha_key * 0.5);
        }
    }

    // Color adjustments (brightness, contrast, saturation)
    let brightness = u.color_fx.x;
    let contrast = u.color_fx.y;
    let saturation = u.color_fx.z;
    let vignette = u.color_fx.w;

    var rgb = col.rgb + vec3<f32>(brightness);
    rgb = (rgb - vec3<f32>(0.5)) * contrast + vec3<f32>(0.5);
    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    rgb = mix(vec3<f32>(luma), rgb, saturation);

    if (vignette > 0.005) {
        let dist_c = distance(in.uv, vec2<f32>(0.5, 0.5)) * 1.4142;
        let vig = 1.0 - smoothstep(0.45, 1.05, dist_c) * vignette;
        rgb *= vig;
    }

    let final_alpha = clamp(col.a * u.slide_opacity.z, 0.0, 1.0);
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), final_alpha);
}
"#;

const OVERLAY_WGSL: &str = r#"
struct OverlayUniforms {
    rect: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var ov_tex: texture_2d<f32>;
@group(0) @binding(1) var ov_samp: sampler;
@group(0) @binding(2) var<uniform> u: OverlayUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(-1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0)
    );
    var uvs = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0)
    );
    let q = quad[vid];
    // u.rect = (cx_ndc, cy_ndc, half_w_ndc, half_h_ndc)
    let p = vec2<f32>(u.rect.x + q.x * u.rect.z, u.rect.y + q.y * u.rect.w);
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = uvs[vid];
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (u.params.x > 0.5) {
        // Click ripple circle
        let d = distance(in.uv, vec2<f32>(0.5, 0.5)) * 2.0;
        let age = u.params.y;
        let r = mix(0.15, 0.92, age);
        let ring = 1.0 - smoothstep(0.0, 0.14, abs(d - r));
        let alpha = ring * (1.0 - age) * 0.85;
        return vec4<f32>(0.48, 0.36, 0.99, alpha);
    }
    return textureSample(ov_tex, ov_samp, in.uv);
}
"#;

pub struct GpuCompositor {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target_format: wgpu::TextureFormat,
    layer_pipeline: wgpu::RenderPipeline,
    layer_bgl: wgpu::BindGroupLayout,
    overlay_pipeline: wgpu::RenderPipeline,
    overlay_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    dummy_tex: wgpu::Texture,
    source_textures: HashMap<PathBuf, (wgpu::Texture, u32, u32)>,
    pub fonts: FontLibrary,
}

impl GpuCompositor {
    pub fn new_headless() -> anyhow::Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|e| anyhow::anyhow!("No GPU adapter found for wgpu compositor: {e:?}"))?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Motionly Headless Compositor"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
        }))?;

        Ok(Self::from_device(device, queue, wgpu::TextureFormat::Bgra8Unorm))
    }

    pub fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Motionly Linear Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let layer_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Layer BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let layer_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Motionly Layer WGSL"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITOR_WGSL.into()),
        });

        let layer_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Layer Pipeline Layout"),
            bind_group_layouts: &[Some(&layer_bgl)],
            immediate_size: 0,
        });

        let layer_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Layer Pipeline"),
            layout: Some(&layer_pl_layout),
            vertex: wgpu::VertexState {
                module: &layer_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &layer_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let overlay_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Overlay BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let overlay_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Motionly Overlay WGSL"),
            source: wgpu::ShaderSource::Wgsl(OVERLAY_WGSL.into()),
        });

        let ov_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Overlay Pipeline Layout"),
            bind_group_layouts: &[Some(&overlay_bgl)],
            immediate_size: 0,
        });

        let overlay_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Overlay Pipeline"),
            layout: Some(&ov_pl_layout),
            vertex: wgpu::VertexState {
                module: &overlay_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &overlay_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Dummy 1x1"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        Self {
            device,
            queue,
            target_format,
            layer_pipeline,
            layer_bgl,
            overlay_pipeline,
            overlay_bgl,
            sampler,
            dummy_tex,
            source_textures: HashMap::new(),
            fonts: FontLibrary::load_system_fonts(),
        }
    }

    pub fn create_render_target(&self, width: u32, height: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Motionly Composite Target"),
            size: wgpu::Extent3d {
                width: width.max(2),
                height: height.max(2),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    pub fn render_frame(
        &mut self,
        eval: &EvaluatedFrame,
        cache: &VideoFrameCache,
        target: &wgpu::Texture,
        out_w: u32,
        out_h: u32,
        bg_rgba: [u8; 4],
    ) {
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Motionly Render Encoder"),
            });

        // Clear background
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Clear Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg_rgba[0] as f64 / 255.0,
                            g: bg_rgba[1] as f64 / 255.0,
                            b: bg_rgba[2] as f64 / 255.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }

        // Draw Video Layers
        for layer in &eval.video_layers {
            let Ok(frame) = cache.get_frame(&layer.clip.source_path, layer.source_time_sec) else {
                continue;
            };
            let key = layer.clip.source_path.clone();
            let need_realloc = match self.source_textures.get(&key) {
                Some((_, w, h)) => *w != frame.width || *h != frame.height,
                None => true,
            };
            if need_realloc {
                let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("Video Frame Texture"),
                    size: wgpu::Extent3d {
                        width: frame.width,
                        height: frame.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                self.source_textures
                    .insert(key.clone(), (tex, frame.width, frame.height));
            }
            let (src_tex, fw, fh) = self.source_textures.get(&key).unwrap();
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: src_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &frame.bgra,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(fw * 4),
                    rows_per_image: Some(*fh),
                },
                wgpu::Extent3d {
                    width: *fw,
                    height: *fh,
                    depth_or_array_layers: 1,
                },
            );

            let c = &layer.clip;
            let fx = &c.effects;
            let uniforms = LayerUniforms {
                cam_center_zoom: [
                    eval.camera.center_x,
                    eval.camera.center_y,
                    eval.camera.zoom,
                    fx.motion_blur,
                ],
                cam_velocity: [
                    eval.camera.velocity_x,
                    eval.camera.velocity_y,
                    out_w as f32 / out_h.max(1) as f32,
                    layer.wipe_progress,
                ],
                crop: [c.crop.left, c.crop.top, c.crop.right, c.crop.bottom],
                transform: [
                    c.transform.scale,
                    c.transform.offset_x,
                    c.transform.offset_y,
                    c.transform.rotation_deg.to_radians(),
                ],
                slide_opacity: [
                    layer.slide_offset[0],
                    layer.slide_offset[1],
                    layer.effective_opacity,
                    layer.transition_scale,
                ],
                color_fx: [fx.brightness, fx.contrast, fx.saturation, fx.vignette],
                blur_params: [
                    fx.blur_radius,
                    1.0 / (*fw).max(1) as f32,
                    1.0 / (*fh).max(1) as f32,
                    if fx.chroma_key.enabled { 1.0 } else { 0.0 },
                ],
                chroma_key: [
                    fx.chroma_key.key_color[0],
                    fx.chroma_key.key_color[1],
                    fx.chroma_key.key_color[2],
                    fx.chroma_key.similarity,
                ],
                chroma_extra: [
                    fx.chroma_key.smoothness,
                    fx.chroma_key.spill_reduction,
                    0.0,
                    0.0,
                ],
            };

            let ubuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Layer Uniform Buffer"),
                    contents: bytemuck::bytes_of(&uniforms),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let src_view = src_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Layer BG"),
                layout: &self.layer_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&src_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: ubuf.as_entire_binding(),
                    },
                ],
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Layer Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.layer_pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..6, 0..1);
        }

        // Draw Click Ripples (projected through camera!)
        let dummy_view = self
            .dummy_tex
            .create_view(&wgpu::TextureViewDescriptor::default());
        for &(rx, ry, age) in &eval.active_ripples {
            let sx = (rx - eval.camera.center_x) * eval.camera.zoom + 0.5;
            let sy = (ry - eval.camera.center_y) * eval.camera.zoom + 0.5;
            let cx_ndc = sx * 2.0 - 1.0;
            let cy_ndc = 1.0 - sy * 2.0;
            let size_px = 70.0 * eval.camera.zoom.clamp(1.0, 2.5);
            let hw = size_px / out_w.max(1) as f32;
            let hh = size_px / out_h.max(1) as f32;

            let ov_u = OverlayUniforms {
                rect: [cx_ndc, cy_ndc, hw, hh],
                params: [1.0, age, 0.0, 0.0],
            };
            let ubuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Ripple UBuf"),
                    contents: bytemuck::bytes_of(&ov_u),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Ripple BG"),
                layout: &self.overlay_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&dummy_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: ubuf.as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Ripple Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.overlay_pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..6, 0..1);
        }

        // Draw Text / Subtitle Overlays
        let mut temp_textures = Vec::new();
        for txt in &eval.text_overlays {
            let Some(rast) = rasterize_text_overlay(&self.fonts, txt, out_w, out_h) else {
                continue;
            };
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Text Overlay Tex"),
                size: wgpu::Extent3d {
                    width: rast.width,
                    height: rast.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &rast.bgra,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(rast.width * 4),
                    rows_per_image: Some(rast.height),
                },
                wgpu::Extent3d {
                    width: rast.width,
                    height: rast.height,
                    depth_or_array_layers: 1,
                },
            );

            let cx_ndc = txt.overlay.x * 2.0 - 1.0;
            let cy_ndc = 1.0 - (txt.overlay.y + txt.offset_y) * 2.0;
            let hw = rast.width as f32 / out_w.max(1) as f32;
            let hh = rast.height as f32 / out_h.max(1) as f32;

            let ov_u = OverlayUniforms {
                rect: [cx_ndc, cy_ndc, hw, hh],
                params: [0.0, 0.0, 0.0, 0.0],
            };
            let ubuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Text UBuf"),
                    contents: bytemuck::bytes_of(&ov_u),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let tex_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Text BG"),
                layout: &self.overlay_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&tex_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: ubuf.as_entire_binding(),
                    },
                ],
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Text Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.overlay_pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..6, 0..1);

            temp_textures.push(tex);
        }

        self.queue.submit(Some(encoder.finish()));
    }

    pub fn readback_bgra(&self, target: &wgpu::Texture, width: u32, height: u32) -> Vec<u8> {
        let bytes_per_row_unpadded = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let bytes_per_row_padded = ((bytes_per_row_unpadded + align - 1) / align) * align;
        let size = (bytes_per_row_padded * height) as u64;

        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Export Readback Buffer"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Readback Encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row_padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        let _ = rx.recv();

        let data = slice.get_mapped_range().expect("mapped staging buffer");
        let mut out = vec![0u8; (bytes_per_row_unpadded * height) as usize];
        for y in 0..height as usize {
            let src = &data[y * bytes_per_row_padded as usize
                ..y * bytes_per_row_padded as usize + bytes_per_row_unpadded as usize];
            let dst = &mut out
                [y * bytes_per_row_unpadded as usize..(y + 1) * bytes_per_row_unpadded as usize];
            dst.copy_from_slice(src);
        }
        drop(data);
        staging.unmap();
        out
    }
}
