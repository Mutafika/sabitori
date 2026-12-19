use bytemuck::{Pod, Zeroable};

/// GPU instance data for one goo — two rounded rects fused by a smooth
/// union. Layout must match the `GooInstance` struct in `goo.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GooInstance {
    /// Shape A: x, y, w, h (logical px).
    pub rect_a: [f32; 4],    // offset 0,  size 16
    /// Shape B: x, y, w, h (logical px).
    pub rect_b: [f32; 4],    // offset 16, size 16
    /// Corner radius A, corner radius B, smooth radius, padding.
    pub params: [f32; 4],    // offset 32, size 16
    /// Fill color (straight linear RGBA).
    pub color: [f32; 4],     // offset 48, size 16
    /// Per-instance scissor clip rect in logical pixels: x, y, w, h.
    /// `w == 0 || h == 0` → no clipping. See `RectInstance::clip_rect`.
    pub clip_rect: [f32; 4], // offset 64, size 16
    /// Fill color at the bottom of shape B; `color` is the top.
    pub color_end: [f32; 4], // offset 80, size 16
    /// Rim color (straight linear RGBA).
    pub border_color: [f32; 4], // offset 96, size 16
    /// Shadow color (straight linear RGBA). `a == 0` → no shadow.
    pub shadow_color: [f32; 4], // offset 112, size 16
    /// Rim width, shadow blur, shadow offset x, shadow offset y.
    pub surface: [f32; 4],   // offset 128, size 16
}
// Total: 144 bytes

impl GooInstance {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
            0 => Float32x4, // rect_a
            1 => Float32x4, // rect_b
            2 => Float32x4, // params
            3 => Float32x4, // color
            4 => Float32x4, // clip_rect
            5 => Float32x4, // color_end
            6 => Float32x4, // border_color
            7 => Float32x4, // shadow_color
            8 => Float32x4, // surface
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GooInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: ATTRS,
        }
    }
}

/// GPU instance data for one arc / ring segment. Layout must match the
/// `RingInstance` struct in `arc.wgsl`. One instance renders both the
/// active ("fill") arc and the inactive ("track") arc as a single
/// composited draw — `value` controls the split between them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct RingInstance {
    /// Center x, center y, outer radius, inner radius (logical px).
    pub center_radii: [f32; 4],   // offset 0,  size 16
    /// Start angle (radians), total sweep (radians), value in [0, 1],
    /// padding.
    pub arc_params: [f32; 4],     // offset 16, size 16
    /// Active fill color (linear RGBA).
    pub fill_color: [f32; 4],     // offset 32, size 16
    /// Inactive track color (linear RGBA).
    pub track_color: [f32; 4],    // offset 48, size 16
    /// Per-instance scissor clip rect in logical pixels: x, y, w, h.
    /// `w == 0 || h == 0` → no clipping. See `RectInstance::clip_rect`.
    pub clip_rect: [f32; 4],      // offset 64, size 16
}
// Total: 80 bytes

impl RingInstance {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: &[wgpu::VertexAttribute] = &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 0, // center_radii
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 16,
                shader_location: 1, // arc_params
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 32,
                shader_location: 2, // fill_color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 48,
                shader_location: 3, // track_color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 64,
                shader_location: 4, // clip_rect
            },
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<RingInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: ATTRS,
        }
    }
}

/// GPU instance data for one anti-aliased line segment, rendered as an
/// SDF capsule (the region within `half_width` of the segment, with
/// round end caps). Layout must match `LineInstance` in `line.wgsl`. A
/// polyline is drawn as N-1 of these; round caps keep thin joints
/// seamless.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LineInstance {
    /// Segment endpoints: x0, y0, x1, y1 (logical px).
    pub endpoints: [f32; 4],   // offset 0,  size 16
    /// half_width (logical px), aa edge softness (**physical** px: half the
    /// width of the fade, at least 0.5 — 0.5 is a 1-device-px edge like text
    /// and rects), unused, unused.
    pub params: [f32; 4],      // offset 16, size 16
    /// Stroke color (linear RGBA, un-premultiplied).
    pub color: [f32; 4],       // offset 32, size 16
    /// Per-instance scissor clip rect (x, y, w, h) in logical px.
    /// `w == 0 || h == 0` → no clipping. See `RectInstance::clip_rect`.
    pub clip_rect: [f32; 4],   // offset 48, size 16
}
// Total: 64 bytes

impl LineInstance {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: &[wgpu::VertexAttribute] = &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 0, // endpoints
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 16,
                shader_location: 1, // params
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 32,
                shader_location: 2, // color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 48,
                shader_location: 3, // clip_rect
            },
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: ATTRS,
        }
    }
}

/// GPU instance data for a single rounded rectangle.
/// Must match the layout in `rect.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct RectInstance {
    /// Bounds: x, y, width, height (logical pixels)
    pub rect: [f32; 4],              // offset 0,  size 16
    /// Corner radii: top-left, top-right, bottom-right, bottom-left
    pub corner_radii: [f32; 4],      // offset 16, size 16
    /// Fill color (linear RGBA)
    pub fill_color: [f32; 4],        // offset 32, size 16
    /// Border color (linear RGBA)
    pub border_color: [f32; 4],      // offset 48, size 16
    /// Border width in logical pixels
    pub border_width: f32,           // offset 64, size 4
    /// Gradient angle in radians (0 = no gradient)
    pub gradient_angle: f32,         // offset 68, size 4
    /// Rotation angle in radians (rotates rect around its center)
    pub rotation: f32,               // offset 72, size 4
    pub _pad0: f32,                  // offset 76, size 4
    /// Shadow color (linear RGBA)
    pub shadow_color: [f32; 4],      // offset 80, size 16
    /// Shadow offset (x, y)
    pub shadow_offset: [f32; 2],     // offset 96, size 8
    /// Shadow params: blur radius, spread
    pub shadow_params: [f32; 2],     // offset 104, size 8
    /// Gradient end color (linear RGBA). Used when gradient_angle != 0.
    pub gradient_end_color: [f32; 4], // offset 112, size 16
    /// Per-instance scissor clip rect in logical pixels: x, y, w, h.
    /// Sentinel `w == 0 || h == 0` disables the test (no clipping).
    /// Walking the RenderCommand clip stack on the CPU side and writing
    /// the running intersection here lets the fragment shader discard
    /// pixels outside the active overflow_hidden / overflow_scroll
    /// container — the previous CPU-only `is_clipped` cull only handled
    /// the entirely-outside case so partial overflows leaked.
    ///
    /// IMPORTANT: because of the sentinel, the CPU side must NEVER write a
    /// genuinely degenerate clip (zero-area intersection) here — that would
    /// read as "unclipped" and leak the instance over the whole screen.
    /// Instances whose effective clip is degenerate are culled CPU-side
    /// (`is_clipped` in sabitori's bridge treats a zero-sized clip as
    /// "clips everything").
    pub clip_rect: [f32; 4],          // offset 128, size 16
    /// Gradient shape: kind (`0` = by `gradient_angle` alone, the older
    /// encoding where `0` means none; `1` = linear, so angle `0` works;
    /// `2` = radial), then the radial center x, y as fractions of the rect.
    pub paint: [f32; 4],              // offset 144, size 16
    /// Film grain: amount (perceived brightness, full swing; `0` = off), seed.
    pub grain: [f32; 4],              // offset 160, size 16
}
// Total: 176 bytes

impl RectInstance {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: &[wgpu::VertexAttribute] = &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 0, // rect
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 16,
                shader_location: 1, // corner_radii
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 32,
                shader_location: 2, // fill_color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 48,
                shader_location: 3, // border_color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32,
                offset: 64,
                shader_location: 4, // border_width
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32,
                offset: 68,
                shader_location: 5, // gradient_angle
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 80,
                shader_location: 6, // shadow_color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 96,
                shader_location: 7, // shadow_offset
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 104,
                shader_location: 8, // shadow_params
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 112,
                shader_location: 9, // gradient_end_color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32,
                offset: 72,
                shader_location: 10, // rotation
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 128,
                shader_location: 11, // clip_rect
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 144,
                shader_location: 12, // paint
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 160,
                shader_location: 13, // grain
            },
        ];

        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<RectInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: ATTRS,
        }
    }
}

/// グループ (要素とその子孫を先に描いた 1 枚の絵) の貼り方。`group.wgsl` と同じ並び。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct GroupInstance {
    /// 回す中心 x, y (論理 px)、回転 (ラジアン、画面上で時計回り)、不透明度。
    pub pivot_rot: [f32; 4],
    /// 祖先の切り抜き (論理 px の x, y, w, h)。`w == 0 || h == 0` → 切らない。
    pub clip_rect: [f32; 4],
    /// 効果: ぼかしの標準偏差 (論理 px、`0` = 無し)、重ね方の番号、貼る絵の倍率
    /// (`0` は 1 と同じ)、空き。ぼかしと重ね方は [`GroupRenderer`](crate::GroupRenderer)
    /// が受け持ち、倍率は貼るシェーダが読む。
    pub effect: [f32; 4],
}

impl GroupInstance {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
            0 => Float32x4, // pivot_rot
            1 => Float32x4, // clip_rect
            2 => Float32x4, // effect
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GroupInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: ATTRS,
        }
    }
}

/// パスの塗りの頂点 1 つ (`fill.wgsl`)。3 つで三角形 1 つ。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct FillVertex {
    /// 画面座標 (論理 px)。
    pub position: [f32; 2],
    /// 色 (straight の線形 RGBA)。
    pub color: [f32; 4],
    /// 切り抜き (論理 px の x, y, w, h)。`w == 0 || h == 0` → 切らない。
    pub clip_rect: [f32; 4],
}

impl FillVertex {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
            0 => Float32x2, // position
            1 => Float32x4, // color
            2 => Float32x4, // clip_rect
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<FillVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: ATTRS,
        }
    }
}
