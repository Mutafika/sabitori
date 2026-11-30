use bytemuck::{Pod, Zeroable};
use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping};
use sabitori_core::{Color, Typography};

use crate::atlas::GlyphAtlas;
use crate::shaper::{apply_align, quantize_font_size, resolve_family, TextShaper};

/// Hit-test info for a single laid-out glyph. Pairs the glyph's logical-pixel
/// rect with its byte range in the source string and a 0-based line index.
/// Used by the runtime to map mouse points to text positions for selection.
///
/// `byte_start` / `byte_end` are byte offsets into the **whole** source string
/// (UTF-8 aware): cosmic-text's `glyph.start` / `glyph.end` plus the start of the
/// glyph's logical line. cosmic-text's own values are relative to that line, so
/// using them as-is gives every line after the first the same offsets as the
/// first. One source byte sequence may produce multiple glyphs (ligatures) —
/// handle by treating glyphs with the same byte_start as a single hit target.
#[derive(Clone, Copy, Debug)]
pub struct GlyphHit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub byte_start: usize,
    pub byte_end: usize,
    pub line_index: u32,
}

/// GPU instance data for a single glyph quad.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GlyphInstance {
    /// Screen position in logical pixels.
    pub position: [f32; 2],
    /// Size in pixels.
    pub size: [f32; 2],
    /// UV rect in atlas: u, v, u_size, v_size.
    pub uv_rect: [f32; 4],
    /// Text color (linear RGBA).
    pub color: [f32; 4],
    /// Per-instance scissor clip rect in logical pixels: x, y, w, h.
    /// `w == 0 || h == 0` disables the test (no clipping). The bridge
    /// fills this in from the active overflow_hidden / overflow_scroll
    /// container so glyphs that straddle the container's edge get
    /// fragment-discarded instead of leaking past it.
    pub clip_rect: [f32; 4],
    /// `1.0` for a color (emoji) glyph, `0.0` for an alpha-mask glyph. The
    /// shader branches on this: color glyphs output the atlas RGBA directly
    /// (only `color.a` still attenuates them), mask glyphs tint by `color.rgb`.
    /// A float — not a uint — so the whole instance stays one Pod f32 block and
    /// no `@interpolate(flat)` is needed (it's per-instance constant anyway).
    pub is_color: f32,
    /// Quad rotation in radians, around this glyph's own `position` (top-left).
    /// `0.0` = axis-aligned (the default, bit-identical to the old behavior).
    ///
    /// This turns the glyph's *bitmap*; turning the whole run also requires
    /// moving each glyph's `position` along the same arc, which
    /// [`rotate_glyphs`] does on the CPU. Set it through that function rather
    /// than by hand — writing only this field spins each glyph in place and
    /// leaves the baseline horizontal.
    pub rotation: f32,
    /// 字の下に見える地の色 (linear RGBA、[#165])。`a == 1.0` = 分かっている、
    /// `a == 0.0` = 分からない (シェーダが字の明るさから地を推す)。入れるのは
    /// [`fill_backdrop`]。
    ///
    /// シェーダは字の縁の覆い率をこの地に合わせて付け替える。面は光の量で混ぜる
    /// ので、そのままだと暗い地の明るい字は縁が明るく太り、明るい地の暗い字は
    /// 縁が薄くやせる。
    ///
    /// [#165]: https://github.com/Mutafika/sabitori/issues/165
    pub backdrop: [f32; 4],
}

/// Rotate an already-laid-out glyph run around `origin` (logical px).
///
/// Sign convention matches `RectDraw::rotation` / `rect.wgsl`: screen space is
/// Y-down, so a positive angle turns the text **clockwise** on screen. Passing
/// `0.0` is a no-op.
///
/// `origin` is the text's own origin (its `TextDraw::position` — the top-left
/// of the laid-out box), not its center. `RectDraw` pivots around the rect
/// *center* instead, so a rotated element with both a background and a label
/// will not keep them glued together.
///
/// Two things have to turn for text to look rotated: each glyph's *placement*
/// (its top-left, done here) and each glyph's own *quad* (done in
/// `glyph.wgsl`, driven by the `rotation` field this writes). Splitting it that
/// way is what keeps the shaping cache angle-independent — the cache stores
/// origin-relative positions, so the same string at a new angle is still a
/// cache hit and never re-shapes.
///
/// Not idempotent: each call composes another rotation onto the placement
/// while *overwriting* the per-quad angle, so calling it twice bends the run.
/// Apply it once to a freshly prepared run.
pub fn rotate_glyphs(glyphs: &mut [GlyphInstance], origin: (f32, f32), radians: f32) {
    if radians == 0.0 {
        return;
    }
    let (sin, cos) = radians.sin_cos();
    for g in glyphs.iter_mut() {
        let dx = g.position[0] - origin.0;
        let dy = g.position[1] - origin.1;
        g.position = [
            origin.0 + dx * cos - dy * sin,
            origin.1 + dx * sin + dy * cos,
        ];
        // 足す (1 字ずつ回した角の上に、文字ごと回した角を重ねる)。
        g.rotation += radians;
    }
}

/// 地の分からない字形に、地の色を入れる ([`GlyphInstance::backdrop`])。
///
/// 自分で地を知っている字形 (地の色を持つ格子のセル) はそのまま。`None` なら
/// 何もしない (シェーダが字の明るさから地を推す)。
pub fn fill_backdrop(glyphs: &mut [GlyphInstance], backdrop: Option<Color>) {
    let Some(b) = backdrop else { return };
    let b = b.with_alpha(1.0).to_array();
    for g in glyphs.iter_mut().filter(|g| g.backdrop[3] == 0.0) {
        g.backdrop = b;
    }
}

/// 字形を物理画素の上に置く ([#103]、[#165])。字形の中の位置はもともと物理画素の
/// 整数なので、画面上の位置を丸めればアトラスの 1 画素が画面の 1 画素にそのまま
/// 乗る。端数のまま置くとアトラスが線形補間で読まれて字がにじむ — レイアウトは
/// 整数に丸めてあっても、スクロールの端数・`translate`・`scale` はその後に足される。
///
/// 丸めは字ごとで積み重ならない。回した字形は丸めない (斜めの四角は画素に揃わない)。
///
/// [#103]: https://github.com/Mutafika/sabitori/issues/103
/// [#165]: https://github.com/Mutafika/sabitori/issues/165
fn snap_to_pixels(g: &mut GlyphInstance, scale: f32) {
    if g.rotation != 0.0 {
        return;
    }
    g.position = [(g.position[0] * scale).round() / scale, (g.position[1] * scale).round() / scale];
}

/// 太らせる量の刻み: 1 px をこの数に分ける。
pub(crate) const THICKEN_STEPS: f32 = 32.0;

/// 字の外形を太らせる段 ([`THICKEN_STEPS`] 分の 1 px 単位)。macOS の文字の滑らか表示
/// (Core Text) を測って合わせた:
///
/// - 縦の線も横の線も、`字の大きさ (物理 px) × (3 + 5 × 明るさ) / 256` px 太らせる。
///   0.6 px で頭打ち。14 px の白い字で 0.44 px、黒い字で 0.16 px (太らせ方の形は
///   [`crate::atlas`] の `widen`)
/// - 明るさは字の色の線形の値で、赤 1/4・緑 3/4 (青は効かない)。地の色には依らない
///
/// 字の形はそのまま (縁を地と sRGB の値で混ぜる、#165) だと、Mac の他のアプリより
/// 細く薄く見える。
pub(crate) fn thicken_level(font_px: f32, color: [f32; 4]) -> u8 {
    let light = (0.25 * color[0] + 0.75 * color[1]).clamp(0.0, 1.0);
    let px = (font_px * (3.0 + 5.0 * light) / 256.0).min(0.6);
    (px * THICKEN_STEPS).round() as u8
}

/// 太らせる段も字形を変えるので、組んだ結果の鍵に足す。色そのものは足さない —
/// 段が同じになる色どうしは同じ字形を使い回す。文字の滑らか表示が切なら鍵はそのまま。
fn weigh_key(key: u64, smoothing: bool, font_px: f32, color: [f32; 4], spans: &[ColorSpan]) -> u64 {
    if !smoothing {
        return key;
    }
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    thicken_level(font_px, color).hash(&mut h);
    for sp in spans {
        (sp.start, sp.end, thicken_level(font_px, sp.color)).hash(&mut h);
    }
    h.finish()
}

impl GlyphInstance {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: &[wgpu::VertexAttribute] = &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0, // position
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 8,
                shader_location: 1, // size
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 16,
                shader_location: 2, // uv_rect
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 32,
                shader_location: 3, // color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 48,
                shader_location: 4, // clip_rect
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32,
                offset: 64,
                shader_location: 5, // is_color
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32,
                offset: 68,
                shader_location: 6, // rotation
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 72,
                shader_location: 7, // backdrop
            },
        ];

        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GlyphInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: ATTRS,
        }
    }
}

/// Text rendering system.
pub struct TextRenderer {
    /// The font stack plus everything answerable without a GPU. Shared with
    /// headless callers via [`TextShaper`], so on-screen text and off-screen
    /// measurement resolve through the same faces, locale and quantization.
    pub shaper: TextShaper,
    pub atlas: GlyphAtlas,
    pub pipeline: wgpu::RenderPipeline,
    pub atlas_texture: wgpu::Texture,
    pub atlas_bind_group: wgpu::BindGroup,
    pub instance_buffer: wgpu::Buffer,
    pub instance_capacity: usize,
    /// Device scale factor (DPR) the glyph atlas rasterizes at. `1.0` = logical
    /// size (soft/upscaled on HiDPI); set to the window's scale (e.g. `2.0` on
    /// Retina) so glyph bitmaps are baked at physical resolution and stay crisp.
    /// Layout stays logical — only rasterization scales. The app updates this
    /// each frame from the renderer's `scale_factor`.
    pub scale_factor: f32,
    /// macOS の文字の滑らか表示と同じに描くか: ヒンティングせず、字の色で決まる量
    /// ([`thicken_level`]) だけ太らせる。macOS では既定で入。変えるのは
    /// [`TextRenderer::set_font_smoothing`]。
    smoothing: bool,
    /// Per-frame-persistent shaping cache. cosmic-text "Advanced" shaping
    /// (`Buffer::new` + `set_text` + `shape_until_scroll`) is expensive and the
    /// scene loop re-tessellates the whole UI every frame, so an unchanged label
    /// would otherwise be re-shaped ~60×/s. Keyed by a 64-bit hash of the
    /// shaping inputs (text + size + width + bold/mono + family + max_lines);
    /// the stored glyphs are positioned **relative to the text origin** so a hit
    /// only re-adds `(x, y)` and overwrites the color — no reshape. Invalidated
    /// whenever scale / font family / loaded fonts change (those alter shaping).
    ///
    /// Serves **both** public entry points. `prepare_text_with_hits` used to
    /// bypass this entirely and re-shape every frame, which meant any app with
    /// text selection re-shaped its whole UI at frame rate — about half of
    /// draw time (#49). Both now go through [`TextRenderer::ensure_shaped`].
    glyph_cache: std::collections::HashMap<u64, ShapedRun>,
    /// 最後に組んだ (`prepare_text_*` に渡した) 文字の鍵。[`TextRenderer::last_glyph_bytes`] が引く。
    last_run: Option<u64>,
    /// 格子のセル 1 つ分の字形 ([#102])。鍵は文字と太さ・斜体・大きさだけ —
    /// 格子は文字列をシェーピングしないので、端末の行が 1 字変わってもここに当たる。
    ///
    /// 字形と一緒に字送り (シェーピングの advance) を持つ — セルからはみ出すかは
    /// 字形の矩形ではなくこれで決める。
    ///
    /// [#102]: https://github.com/Mutafika/sabitori/issues/102
    cell_glyphs: std::collections::HashMap<CellGlyphKey, (Vec<GlyphInstance>, f32)>,
    /// 格子の行ごとの字形 (格子の左上からの相対位置・色込み)。版番号が同じ行は
    /// 組み直さずにこれを使う。
    grid_rows: std::collections::HashMap<(u64, usize), GridRow>,
    /// 格子の行を組み直した回数 (テスト用。使い回しが効いているかを見る)。
    grid_rows_built: usize,
}

/// [`TextRenderer::cell_glyphs`] の鍵。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CellGlyphKey {
    ch: char,
    bold: bool,
    italic: bool,
    /// 文字の滑らか表示の太らせる段 (字の色で変わる)。切なら `None`。
    smoothing: Option<u8>,
    font_bits: u32,
    line_bits: u32,
    family: u64,
}

/// [`TextRenderer::grid_rows`] の 1 行。
struct GridRow {
    /// 組んだときの行の中身。同じなら字形を使い回す。
    cells: Vec<sabitori_core::GridCell>,
    /// 字の大きさ・セルの寸法・不透明度・書体。どれか変われば組み直す。
    metrics: [u32; 5],
    glyphs: Vec<GlyphInstance>,
}

/// 行の使い回しを捨てる目安。格子が消えても鍵が残るので、溜まりすぎたら空ける。
/// 描くのは見えている行だけなので、ふつうはここまで溜まらない。
const GRID_ROWS_MAX: usize = 16384;

/// One shaped text run, stored **relative to the text origin** so it can be
/// replayed at any `(x, y)`.
///
/// `hits` is always populated even though `prepare_text_styled` discards it:
/// the data is already in hand while walking the shaped buffer, so building it
/// costs nothing, and keeping one cache (rather than one per entry point) means
/// a label drawn through either function warms the other.
///
/// `glyphs` and `hits` are **not** index-aligned. A hit is recorded for every
/// shaped glyph, while a glyph instance is emitted only if the atlas had room
/// for it and it survived the `max_width` clip — so `hits.len() >= glyphs.len()`.
struct ShapedRun {
    glyphs: Vec<GlyphInstance>,
    /// `glyphs[i]` が出た本文のバイト範囲。**`glyphs` と添字が揃っている**
    /// (`hits` は揃っていない — あちらはアトラスに入らなかった分も持つ)。
    ///
    /// 前景色のスパン ([#78]) を引くのに要る。シェーピングの結果は色を含まない
    /// ので、キャッシュはこれまでどおり 1 本で足りる — 色は毎回この範囲から
    /// 塗り分けるだけ。
    ///
    /// [#78]: https://github.com/Mutafika/sabitori/issues/78
    glyph_bytes: Vec<(u32, u32)>,
    hits: Vec<GlyphHit>,
}

/// The CPU-side state shaping needs, borrowed out of [`TextRenderer`].
///
/// Shaping touches no GPU object — only the font system, the swash rasterizer
/// and the atlas *pixel buffer*, all of which are plain memory. Bundling them
/// as a borrow instead of reaching through `&mut self` is what lets the shaping
/// path and the cache in front of it be unit-tested: `TextRenderer::new`
/// demands a `wgpu::Device`, so anything written as a method on it is
/// unreachable from a test without an adapter.
struct ShapeCtx<'a> {
    font_system: &'a mut FontSystem,
    atlas: &'a mut GlyphAtlas,
    scale_factor: f32,
    /// 文字の滑らか表示で描くか。太らせる段は字の色で決まる — スパンに当たる字は
    /// スパンの色、他は `color`。
    smoothing: bool,
    color: [f32; 4],
    spans: &'a [ColorSpan],
    preferred_family: &'a Option<String>,
    preferred_monospace_family: &'a Option<String>,
}

/// Hash every input that changes the shaped result.
///
/// Deliberately excludes `x` / `y` / `color`: a [`ShapedRun`] is stored relative
/// to the text origin and recolored on the way out, so the same label at a new
/// position or in a new color is a cache *hit*. Anything that would alter glyph
/// selection, advances or wrapping must be in here — leaving a field out means
/// silently reusing stale glyphs.
fn run_cache_key(
    text: &str,
    font_size: f32,
    max_width: Option<f32>,
    bold: bool,
    monospace: bool,
    family_override: Option<&str>,
    max_lines: Option<u32>,
    typo: Typography,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    font_size.to_bits().hash(&mut h);
    match max_width {
        Some(w) => {
            1u8.hash(&mut h);
            w.to_bits().hash(&mut h);
        }
        None => 0u8.hash(&mut h),
    }
    bold.hash(&mut h);
    monospace.hash(&mut h);
    // Extended typography participates in the shaping key — otherwise a
    // weight/tracking/leading change would reuse stale cached glyphs.
    typo.weight.unwrap_or(0).hash(&mut h);
    typo.letter_spacing.to_bits().hash(&mut h);
    // 斜体と行揃えもグリフの形と位置を変えるので、 鍵に入れないと
    // 「同じ文字列だから」で前の見た目が使い回される。
    typo.italic.hash(&mut h);
    (typo.align as u8).hash(&mut h);
    match typo.line_height {
        Some(m) => {
            1u8.hash(&mut h);
            m.to_bits().hash(&mut h);
        }
        None => 0u8.hash(&mut h),
    }
    match family_override {
        Some(f) => {
            1u8.hash(&mut h);
            f.hash(&mut h);
        }
        None => 0u8.hash(&mut h),
    }
    max_lines.hash(&mut h);
    h.finish()
}

/// Shape `text` into the cache under `key` if it is not already there.
///
/// Split out so both public entry points share one shaping path *and* one
/// cache. On a miss this shapes at the caller's `(x, y)` and stores the
/// result origin-relative; on a hit it does nothing.
///
/// `(x, y)` matters on a miss even though the stored run is origin-relative:
/// cosmic-text derives each glyph's sub-pixel bin (`x_bin` / `y_bin`) from
/// the pen position, so shaping at the real coordinates keeps the
/// rasterization identical to what the uncached path produced. Shaping at
/// `(0, 0)` would pin every run to bin 0 and change how text looks today.
///
/// The flip side, and the trade this fix accepts: the bin is now frozen at
/// whatever position the run was *first* shaped at, so text sliding across
/// fractional coordinates no longer re-bins every frame. That is already
/// how `prepare_text_styled` has always behaved, and it buys removing the
/// dominant per-frame CPU cost.
fn ensure_shaped(
    cache: &mut std::collections::HashMap<u64, ShapedRun>,
    ctx: &mut ShapeCtx<'_>,
    key: u64,
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    max_width: Option<f32>,
    bold: bool,
    monospace: bool,
    family_override: Option<&str>,
    max_lines: Option<u32>,
    typo: Typography,
) {
    if cache.contains_key(&key) {
        return;
    }
    let run = shape_run(
        ctx, text, x, y, font_size, max_width, bold, monospace, family_override, max_lines, typo,
    );
    // Bound memory: clock/scroll trickle unique keys; a flat cap + clear is
    // fine (the visible UI re-warms in one frame).
    if cache.len() >= 16_384 {
        cache.clear();
    }
    cache.insert(key, run);
}

/// Run cosmic-text over `text` and collect both the glyph quads and the
/// per-glyph hitboxes, positioned **relative to the text origin**.
///
/// This is the only place shaping happens. Callers go through
/// [`TextRenderer::ensure_shaped`] so the result lands in the cache.
fn shape_run(
    ctx: &mut ShapeCtx<'_>,
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    max_width: Option<f32>,
    bold: bool,
    monospace: bool,
    family_override: Option<&str>,
    max_lines: Option<u32>,
    typo: Typography,
) -> ShapedRun {
    let metrics = Metrics::new(font_size, typo.line_height_px(font_size));
    let mut buffer = Buffer::new(ctx.font_system, metrics);
    let width = max_width.unwrap_or(f32::MAX);
    buffer.set_size(ctx.font_system, Some(width), None);

    // Only log when max_lines is set OR text is long enough to
    // likely be a shelf/notif preview — clock numbers and bell
    // glyphs are noise.
    if std::env::var_os("SABITORI_TEXT_DEBUG").is_some()
        && (max_lines.is_some() || text.len() > 24)
    {
        eprintln!(
            "[sabitori-text] prepare width={} max_lines={:?} text_len={}",
            width,
            max_lines,
            text.len()
        );
    }

    let family = resolve_family(
        ctx.preferred_family,
        ctx.preferred_monospace_family,
        monospace,
        family_override,
    );
    let weight = crate::shaper::matched_weight(ctx.font_system.db(), &family, typo.resolved_weight(bold));
    let mut attrs = Attrs::new().family(family).weight(weight);
    if typo.italic {
        attrs = attrs.style(cosmic_text::Style::Italic);
    }

    // 行数の上限: 収まらなければ、最後の行を字の単位で詰めて「…」を付ける
    // (`clamp_last_line`、#110)。
    let owned;
    let final_text: &str = match max_lines {
        Some(n) if n > 0 => {
            buffer.set_text(ctx.font_system, text, attrs, Shaping::Advanced);
            apply_align(&mut buffer, typo.align);
            buffer.shape_until_scroll(ctx.font_system, false);
            crate::shaper::fit_letter_spacing(ctx.font_system, &mut buffer, width, typo.letter_spacing);
            if buffer.layout_runs().count() <= n as usize {
                text
            } else {
                owned = crate::shaper::clamp_last_line(
                    ctx.font_system,
                    &buffer,
                    metrics,
                    &attrs,
                    text,
                    width,
                    n as usize,
                    typo.letter_spacing,
                );
                owned.as_str()
            }
        }
        _ => text,
    };
    // Final shape pass with whatever the clamp logic decided on. 字間で詰めた幅が
    // 残っているかもしれないので、箱の幅から組み直す。
    buffer.set_size(ctx.font_system, Some(width), None);
    buffer.set_text(ctx.font_system, final_text, attrs, Shaping::Advanced);
    apply_align(&mut buffer, typo.align);
    buffer.shape_until_scroll(ctx.font_system, false);
    crate::shaper::fit_letter_spacing(ctx.font_system, &mut buffer, width, typo.letter_spacing);

    let mut glyphs: Vec<GlyphInstance> = Vec::new();
    let mut glyph_bytes: Vec<(u32, u32)> = Vec::new();
    let mut hits: Vec<GlyphHit> = Vec::new();
    // cosmic-text のグリフのバイト位置 (`glyph.start` / `glyph.end`) は、その論理行
    // (`\n` で割った行) の中での位置。当たり・字の色はどちらも本文全体のバイトで
    // 突き合わせるので、行の始まりを足して直す。足さないと 2 行目以降が 1 行目と
    // 同じ番号になり、選択の塗り・リンク・色の範囲が行ごとにずれる。
    let starts = crate::shaper::logical_line_starts(&buffer);

    for (line_idx, run) in buffer.layout_runs().enumerate() {
        let pen_y = y + run.line_y;
        let line_h = run.line_height;
        let base = starts.get(run.line_i).copied().unwrap_or(0);
        // Cumulative letter-spacing offset within the line: glyph N shifts
        // right by N*spacing. cosmic-text shapes with natural advances, so
        // the tracking is applied here at emit time.
        let mut ls_off = 0.0_f32;
        for glyph in run.glyphs.iter() {
            // Hit info — independent of atlas resolution。 advance box 全体で
            // 取る (= ligatures / 合成 glyph も byte 範囲が分かる粒度)。
            // letter-spacing shifts the hit box with the glyph so selection
            // stays aligned.
            //
            // Recorded *before* the atlas lookup on purpose: a glyph the
            // atlas had no room for, or one clipped by `max_width`, still
            // occupies its byte range for selection and caret math.
            hits.push(GlyphHit {
                x: glyph.x + ls_off,
                y: run.line_top,
                w: glyph.w,
                h: line_h,
                byte_start: base + glyph.start,
                byte_end: base + glyph.end,
                line_index: line_idx as u32,
            });

            // Pass the pen position as offset so cosmic-text encodes
            // sub-pixel alignment (x_bin / y_bin) into the cache key.
            // This yields per-alignment glyph rasterizations in the
            // atlas — sharper text when the pen sits between pixels.
            // Rasterize at the device scale factor (HiDPI: a 2× display
            // bakes a 2× bitmap), then emit the quad in *logical* coords so
            // layout is unchanged — the projection scales it back onto the
            // physical surface, sampling the hi-res bitmap 1:1. `scale == 1.0`
            // is a no-op (identical to the old behavior).
            let scale = ctx.scale_factor;
            // cosmic-text's `physical()` scales the glyph's own coords by
            // `scale` but adds `offset` as-is (physical px). The pen origin
            // here is LOGICAL, so scale it up; the `/ scale` below returns the
            // quad to logical. Passing a logical offset put every glyph at
            // origin/scale → text collapsed to the top-left on HiDPI (scale>1).
            let physical = glyph.physical(((x + ls_off) * scale, pen_y * scale), scale);
            ls_off += typo.letter_spacing;

            let smoothing = ctx.smoothing.then(|| {
                let color = span_color(ctx.spans, (base + glyph.start) as u32, (base + glyph.end) as u32).unwrap_or(ctx.color);
                thicken_level(f32::from_bits(physical.cache_key.font_size_bits), color)
            });
            if let Some(entry) = ctx.atlas.get_or_insert(physical.cache_key, smoothing, ctx.font_system) {
                let gx = (physical.x as f32 + entry.offset_x) / scale;
                let gy = (physical.y as f32 - entry.offset_y) / scale;

                // Clip glyphs that extend beyond max_width
                if gx - x > width {
                    continue;
                }

                glyph_bytes.push(((base + glyph.start) as u32, (base + glyph.end) as u32));
                glyphs.push(GlyphInstance {
                    // Origin-relative: the caller re-adds its own (x, y).
                    position: [gx - x, gy - y],
                    size: [entry.width / scale, entry.height / scale],
                    uv_rect: entry.uv_rect,
                    // Placeholder — every read path overwrites this with the
                    // caller's color, which is why color is not in the key.
                    color: [0.0; 4],
                    // Caller (bridge) overwrites with the active
                    // clip rect after this returns. Sentinel = no
                    // clip so direct callers (no overflow context)
                    // still render unclipped.
                    clip_rect: [0.0, 0.0, 0.0, 0.0],
                    is_color: if entry.color { 1.0 } else { 0.0 },
                    // Shaping is angle-independent, so the run is always
                    // laid out flat here (and cached that way). The caller
                    // applies rotation afterwards via `rotate_glyphs`.
                    rotation: 0.0,
                    // 地は描く側が知っている (`fill_backdrop`)。
                    backdrop: [0.0; 4],
                });
            }
        }
    }

    ShapedRun { glyphs, glyph_bytes, hits }
}

/// 前景色のスパン — 本文のバイト範囲に別の色を塗る ([#78])。
///
/// 範囲は**本文のバイト**で、`text()` に渡した文字列に対する位置。折り返しても
/// 切り詰められても、範囲の意味は変わらない (範囲外になった分は塗られないだけ)。
///
/// [#78]: https://github.com/Mutafika/sabitori/issues/78
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorSpan {
    pub start: usize,
    pub end: usize,
    /// linear RGBA。`Color::to_array()` の形。
    pub color: [f32; 4],
}

/// glyph のバイト範囲に当たるスパンの色を返す。無ければ `None`。
///
/// **glyph の開始バイトが入っている最初のスパン**を採る。スパンが重なって
/// いるときは先に書いたほうが勝つ (`HighlightSpec` と同じ規則)。
fn span_color(spans: &[ColorSpan], start: u32, end: u32) -> Option<[f32; 4]> {
    let (s, e) = (start as usize, end as usize);
    spans
        .iter()
        .find(|sp| sp.start <= s && (s < sp.end || (s == e && s <= sp.end)))
        .map(|sp| sp.color)
}

impl TextRenderer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        globals_bind_group_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        // Font stack, locale normalization and preferred families all live in
        // `TextShaper` so a headless caller resolves text through exactly the
        // same rules — see `TextShaper::new`.
        let shaper = TextShaper::new();
        let atlas = GlyphAtlas::new();

        // Atlas texture
        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph_atlas"),
            size: wgpu::Extent3d {
                width: atlas.size,
                height: atlas.size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let atlas_view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glyph_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let atlas_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("atlas_bind_group_layout"),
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
                ],
            });

        let atlas_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas_bind_group"),
            layout: &atlas_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
            ],
        });

        // Shader
        let shader_source = include_str!("../../../shaders/glyph.wgsl");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glyph_shader"),
            source: wgpu::ShaderSource::Wgsl(shader_source.into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glyph_pipeline_layout"),
            bind_group_layouts: &[Some(globals_bind_group_layout), Some(&atlas_bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glyph_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(GlyphInstance::layout())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let instance_capacity = 4096;
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glyph_instance_buffer"),
            size: (instance_capacity * std::mem::size_of::<GlyphInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            shaper,
            atlas,
            pipeline,
            atlas_texture,
            atlas_bind_group,
            instance_buffer,
            instance_capacity,
            scale_factor: 1.0,
            smoothing: cfg!(target_os = "macos"),
            glyph_cache: std::collections::HashMap::new(),
            last_run: None,
            cell_glyphs: std::collections::HashMap::new(),
            grid_rows: std::collections::HashMap::new(),
            grid_rows_built: 0,
        }
    }

    /// 字形を丸めて置く倍率 (物理画素 / 論理 px)。
    fn pixel_scale(&self) -> f32 {
        if self.scale_factor > 0.0 { self.scale_factor } else { 1.0 }
    }

    /// シェーピングの結果を全部捨てる。字形の位置・アトラスの座標を焼き込んで
    /// いるので、書体・倍率・アトラスが変わったら 3 つとも一緒に捨てる。
    fn clear_shaped(&mut self) {
        self.glyph_cache.clear();
        self.cell_glyphs.clear();
        self.grid_rows.clear();
    }

    /// **等幅の文字の格子の字形** ([#102](https://github.com/Mutafika/sabitori/issues/102))。
    ///
    /// 文字列をシェーピングしない。セルごとに文字単位のキャッシュから字形を引き、
    /// `(x + col * cell_w, y + row * cell_h)` に置く (字送りのズレは起きない)。
    /// 行の中では上下の中央。描くのは `rows` の範囲の行だけ (見えている行)。
    ///
    /// `cache_key` があれば、**中身が前のフレームと同じ行**は組み直さずに前の字形を
    /// 使う。版番号のような「変えたら上げる」約束には頼らない — 毎フレーム格子を
    /// 作り直すアプリや、同じ要素に別の格子を渡すアプリでも、古い字が残らない。
    pub fn prepare_cell_grid(
        &mut self,
        grid: &sabitori_core::CellGrid,
        rows: std::ops::Range<usize>,
        x: f32,
        y: f32,
        cell_w: f32,
        cell_h: f32,
        font_size: f32,
        opacity: f32,
        family: Option<&str>,
        cache_key: Option<u64>,
    ) -> Vec<GlyphInstance> {
        use sabitori_core::CellFlags;
        let font_size = quantize_font_size(font_size);
        let family_hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            family.hash(&mut h);
            h.finish()
        };
        let metrics = [
            font_size.to_bits(),
            cell_w.to_bits(),
            cell_h.to_bits(),
            opacity.to_bits(),
            family_hash as u32 ^ (family_hash >> 32) as u32,
        ];
        if self.grid_rows.len() > GRID_ROWS_MAX {
            self.grid_rows.clear();
        }
        // 字形は物理画素の上に置く ([#103](https://github.com/Mutafika/sabitori/issues/103))。
        // `col * cell_w` は端数を持つので、そのまま置くとアトラスが線形補間で読まれて
        // 字がにじむ (text() は呼ぶ側が整数の位置に置くので起きない)。字形の中の位置は
        // もともと物理画素の整数なので、最後の画面上の位置だけを丸めれば揃う。丸めは
        // 字ごとで積み重ならないので、行末でも格子からずれない。
        let scale = self.pixel_scale();
        let place = |g: &GlyphInstance| {
            let mut g = *g;
            g.position = [g.position[0] + x, g.position[1] + y];
            snap_to_pixels(&mut g, scale);
            g
        };
        let mut out = Vec::new();
        for row in rows.start..rows.end.min(grid.rows) {
            let cells = grid.row(row);
            let cached = cache_key
                .and_then(|key| self.grid_rows.get(&(key, row)))
                .filter(|c| c.metrics == metrics && c.cells.as_slice() == cells);
            if let Some(cached) = cached {
                out.extend(cached.glyphs.iter().map(place));
                continue;
            }
            self.grid_rows_built += 1;
            let mut line = Vec::new();
            for (col, cell) in cells.iter().enumerate() {
                if cell.ch == ' ' || cell.ch == '\0' || cell.flags.contains(CellFlags::WIDE_SPACER) {
                    continue;
                }
                let bold = cell.flags.contains(CellFlags::BOLD);
                let italic = cell.flags.contains(CellFlags::ITALIC);
                let mut color = cell.fg;
                if cell.flags.contains(CellFlags::DIM) {
                    color.a *= 0.5;
                }
                color.a *= opacity;
                let color = color.to_array();
                // 地の色を持つセルは、その色の上として縁の濃さを決める (#165)。持たない
                // セルは要素の地 (描く側が `fill_backdrop` で入れる)。
                let backdrop = cell.bg.filter(|b| b.a >= 1.0).map_or([0.0; 4], Color::to_array);
                let (cx, cy) = (col as f32 * cell_w, row as f32 * cell_h);
                // 字形がセルより広いときは小さく描いて収める。端末は `⌘` を 1 セルの字と
                // 数えるが、HackGen などは全角幅の字形を持っていて、そのまま置くと隣の字に
                // 重なる。ただし次のセルが空いていれば 2 セルまでははみ出して描く: 重なる字が
                // 無いのに縮めることはない。縮めるときは縦も同じ割合にする: 横だけ縮めると
                // `①` が縦長の楕円に潰れ、中の数字まで読めない。小さい字の大きさで字形を
                // 作り直すので、縮めた字も画素に揃ってにじまない。
                let next_blank = cells.get(col + 1).is_some_and(|n| matches!(n.ch, ' ' | '\0'));
                let span = if cell.flags.contains(CellFlags::WIDE) || next_blank { 2.0 * cell_w } else { cell_w };
                let advance = self.cell_glyph(cell.ch, bold, italic, color, font_size, cell_h, family, family_hash).1;
                let size = fit_to_cell(advance, span).map_or(font_size, |k| font_size * k);
                let (glyphs, _) = self.cell_glyph(cell.ch, bold, italic, color, size, cell_h, family, family_hash);
                for g in glyphs {
                    let mut g = *g;
                    g.position = [g.position[0] + cx, g.position[1] + cy];
                    g.color = color;
                    g.backdrop = backdrop;
                    line.push(g);
                }
            }
            out.extend(line.iter().map(place));
            if let Some(key) = cache_key {
                self.grid_rows
                    .insert((key, row), GridRow { cells: cells.to_vec(), metrics, glyphs: line });
            }
        }
        out
    }

    /// 格子の行を組み直した回数。使い回しが効いているかをテストで見るための口。
    #[doc(hidden)]
    pub fn grid_rows_built(&self) -> usize {
        self.grid_rows_built
    }

    /// 1 字ぶんの字形 (セルの左上からの相対位置)。無ければ 1 字だけシェーピングして
    /// 覚える。行の高さを `cell_h` にするので、字は行の中で上下の中央に来る。
    fn cell_glyph(
        &mut self,
        ch: char,
        bold: bool,
        italic: bool,
        color: [f32; 4],
        font_size: f32,
        cell_h: f32,
        family: Option<&str>,
        family_hash: u64,
    ) -> (&[GlyphInstance], f32) {
        let font_px = font_size * self.pixel_scale();
        let key = CellGlyphKey {
            ch,
            bold,
            italic,
            smoothing: self.smoothing.then(|| thicken_level(font_px, color)),
            font_bits: font_size.to_bits(),
            line_bits: cell_h.to_bits(),
            family: family_hash,
        };
        if !self.cell_glyphs.contains_key(&key) {
            let mut buf = [0u8; 4];
            let text = ch.encode_utf8(&mut buf);
            let typo = Typography {
                italic,
                line_height: Some(if font_size > 0.0 { cell_h / font_size } else { 1.0 }),
                ..Typography::default()
            };
            let run_key = run_cache_key(text, font_size, None, bold, true, family, Some(1), typo);
            let run_key = weigh_key(run_key, self.smoothing, font_px, color, &[]);
            let mut ctx = ShapeCtx {
                font_system: &mut self.shaper.font_system,
                atlas: &mut self.atlas,
                scale_factor: self.scale_factor,
                smoothing: self.smoothing,
                color,
                spans: &[],
                preferred_family: &self.shaper.preferred_family,
                preferred_monospace_family: &self.shaper.preferred_monospace_family,
            };
            ensure_shaped(
                &mut self.glyph_cache, &mut ctx, run_key, text, 0.0, 0.0, font_size, None, bold,
                true, family, Some(1), typo,
            );
            let run = &self.glyph_cache[&run_key];
            let glyphs = run.glyphs.clone();
            // 字送りはペンの進んだ幅 (字形の矩形はアンチエイリアスの余白などで
            // 左右に 1px ほど広く、普通の字でも字送りを超える)。
            let advance = run.hits.iter().map(|h| h.x + h.w).fold(0.0, f32::max);
            // アトラスが溢れて字形が落ちた結果は覚えない (次のフレームで復旧してから取り直す)。
            if !self.atlas.exhausted {
                self.cell_glyphs.insert(key, (glyphs, advance));
            } else {
                return (&[], 0.0);
            }
        }
        let (glyphs, advance) = &self.cell_glyphs[&key];
        (glyphs, *advance)
    }

    /// Override the generic sans-serif family. When set, proportional text
    /// (non-monospace) is shaped with `Family::Name(&name)` instead of
    /// `Family::SansSerif`, which on macOS otherwise routes Japanese kanji
    /// through Chinese-styled system fonts.
    /// Returns whether the value actually changed, so the caller can
    /// invalidate a size cache keyed on the old face — same contract as
    /// [`set_preferred_monospace_family`](Self::set_preferred_monospace_family),
    /// so a font picker can drive both from one place.
    pub fn set_preferred_family(&mut self, family: Option<String>) -> bool {
        // The shaper owns the value and reports whether it moved; dropping the
        // shaped-glyph cache stays here because the shaper has no caches.
        if self.shaper.set_preferred_family(family) {
            self.clear_shaped(); // resolved face changed → reshape
            true
        } else {
            false
        }
    }

    /// Override the generic monospace family. When set, monospace text is shaped
    /// with `Family::Name(&name)` instead of `Family::Monospace`, letting an app
    /// switch the fixed-width face at runtime (font picker). Returns whether the
    /// value actually changed, so the caller can invalidate any size cache keyed
    /// on the old face (the measure cache doesn't include the family).
    pub fn set_preferred_monospace_family(&mut self, family: Option<String>) -> bool {
        if self.shaper.set_preferred_monospace_family(family) {
            self.clear_shaped(); // resolved monospace face changed → reshape
            true
        } else {
            false
        }
    }

    /// Load a font from raw TTF/OTF data. Can be called multiple times
    /// to register additional fonts (e.g. Regular + Bold weights).
    ///
    /// ```ignore
    /// let font_data = include_bytes!("../assets/fonts/Hack-Regular.ttf");
    /// text_renderer.load_font(font_data.to_vec());
    /// ```
    pub fn load_font(&mut self, data: Vec<u8>) {
        self.shaper.load_font(data);
        self.clear_shaped(); // new face may change fallback/shaping
    }

    /// 渡した user fonts を system fonts より先に DB に入れ直す。
    ///
    /// cosmic_text の script フォールバックは fontdb の挿入順で最初にグリフを
    /// 持つフォントを採用するため、user font を先に積むと macOS の Hiragino 等
    /// のシステム JP フォントよりバンドル済みの Noto などが優先される。
    pub fn prefer_user_fonts(&mut self, user_fonts: &[Vec<u8>]) {
        self.shaper.prefer_user_fonts(user_fonts);
        self.clear_shaped(); // font_system rebuilt → reshape everything
    }

    /// Update the rasterization scale factor, flushing the glyph atlas when it
    /// actually changes. Bitmaps baked at the old scale are unreachable after
    /// the change (the scale is baked into each cache key), so without the
    /// flush a window moving between displays of different DPR (e.g. a 1×
    /// external ↔ a 2× Retina panel) accumulates dead glyphs until the atlas
    /// fills and new ones silently render as blanks. Use this instead of
    /// writing the `scale_factor` field directly.
    pub fn set_scale_factor(&mut self, scale: f32) {
        if scale != self.scale_factor {
            self.scale_factor = scale;
            self.atlas.clear();
            self.clear_shaped(); // glyph size/pos baked at the old scale
        }
    }

    /// macOS の文字の滑らか表示と同じに描くか: ヒンティングせず、字の色で決まる量
    /// ([`thicken_level`]) だけ外形を太らせる。macOS では既定で入、他では切。
    /// 変わったかを返す。
    pub fn set_font_smoothing(&mut self, on: bool) -> bool {
        if on == self.smoothing {
            return false;
        }
        self.smoothing = on;
        // 段ごとの字形はアトラスに残るので、捨てるのは組んだ結果だけでよい。
        self.clear_shaped();
        true
    }

    /// Self-heal after glyph-atlas exhaustion. The atlas is a fixed-size texture
    /// with no eviction; once it fills (a long session accumulates stale glyphs
    /// — old numbers, closed panels, sub-pixel bin variants, large color emoji),
    /// `get_or_insert` starts returning `None` and glyphs silently drop out.
    /// The shaping cache then bakes the incomplete result in permanently — the
    /// label stays broken until a scale/font change. Call this once per frame
    /// *before* shaping the frame's text: if the atlas overflowed last frame,
    /// evict everything and drop the shaping cache so the now-visible glyph set
    /// re-rasterizes into a fresh atlas (one glitch frame, then clean). Returns
    /// whether a flush happened. Cheap no-op when the atlas is healthy.
    pub fn maybe_recover_atlas(&mut self) -> bool {
        if self.atlas.exhausted {
            self.atlas.clear();
            self.clear_shaped();
            true
        } else {
            false
        }
    }

    /// Whether the glyph atlas overflowed (dropped glyphs) during the last
    /// shaping pass. The runtime reads this after rendering: under
    /// `lazy_render` it must force one more frame so [`maybe_recover_atlas`]
    /// can flush + re-shape (otherwise the loop parks on the broken frame and
    /// the missing glyphs stay on screen until the user interacts).
    pub fn atlas_overflowed(&self) -> bool {
        self.atlas.exhausted
    }

    /// Measure text dimensions without generating glyph instances.
    ///
    /// `max_width` constrains the shaping pass. When `Some(w)`, text wraps at
    /// `w` and the returned height reflects the actual wrapped line count.
    /// When `None`, measures the natural (single-line) width.
    ///
    /// `max_lines`, when `Some(n)`, caps the reported height at `n` lines —
    /// the actual content may wrap to more lines but the layout treats only
    /// the first `n` as visible (subsequent lines get truncated at render
    /// time by `prepare_text_styled`).
    ///
    /// Line height is `font_size * 1.4` (matches `Metrics::new(font_size, font_size * 1.4)`
    /// used throughout for rendering).
    /// Measure text via the shared [`TextShaper`].
    ///
    /// Kept on the renderer for convenience; the shaper is public
    /// (`renderer.shaper`) and needs no GPU, so headless hosts call it directly.
    pub fn measure_text(
        &mut self,
        text: &str,
        font_size: f32,
        bold: bool,
        monospace: bool,
        family_override: Option<&str>,
        max_width: Option<f32>,
        max_lines: Option<u32>,
        typo: Typography,
    ) -> sabitori_core::TextMetrics {
        self.shaper.measure_text(
            text,
            font_size,
            bold,
            monospace,
            family_override,
            max_width,
            max_lines,
            typo,
        )
    }

    /// Shape and layout text, returning glyph instances ready for rendering.
    pub fn prepare_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        max_width: Option<f32>,
    ) -> Vec<GlyphInstance> {
        self.prepare_text_styled(
            text, x, y, font_size, color, max_width, false, false, None, None,
            Typography::default(),
        )
    }

    /// Shape and layout text with font style options.
    ///
    /// `max_lines`, when `Some(n)`, hard-caps the visible line count.
    /// If the natural wrap produces more than `n` lines, the source
    /// string is iteratively trimmed and `…` appended until it fits
    /// — Excel/Finder-style wrap with a configurable line cap.
    pub fn prepare_text_styled(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        max_width: Option<f32>,
        bold: bool,
        monospace: bool,
        family_override: Option<&str>,
        max_lines: Option<u32>,
        typo: Typography,
    ) -> Vec<GlyphInstance> {
        self.prepare_text_spans(
            text, x, y, font_size, color, &[], max_width, bold, monospace, family_override,
            max_lines, typo,
        )
    }

    /// [`TextRenderer::prepare_text_styled`] の**文字ごとに色を変えられる**版
    /// ([#78](https://github.com/Mutafika/sabitori/issues/78))。
    ///
    /// `spans` は本文のバイト範囲と色。当たらなかった glyph は `color` で塗る。
    /// **シェーピングのキャッシュは共有する** — 鍵に色は入っていないので、
    /// 同じ文字列なら色違いでも 1 回しか組まない。端末や差分表示のように
    /// 「1 行の中で色が何度も変わる」画面が、1 行 1 要素で書ける。
    pub fn prepare_text_spans(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        spans: &[ColorSpan],
        max_width: Option<f32>,
        bold: bool,
        monospace: bool,
        family_override: Option<&str>,
        max_lines: Option<u32>,
        typo: Typography,
    ) -> Vec<GlyphInstance> {
        // Snap size *before* it feeds the cache key, the shaped Buffer, and
        // cosmic-text's physical/atlas key — a continuously-drifting size
        // otherwise misses every cache each frame (reshape + re-raster + full
        // atlas re-upload). See `quantize_font_size` / `FONT_SIZE_QUANTUM`.
        let font_size = quantize_font_size(font_size);
        let key = run_cache_key(
            text, font_size, max_width, bold, monospace, family_override, max_lines, typo,
        );
        let key = weigh_key(key, self.smoothing, font_size * self.pixel_scale(), color.to_array(), spans);
        // Borrowed field-by-field so `glyph_cache` stays independently borrowable
        // — the whole point of `ShapeCtx` over a `&mut self` method.
        let mut ctx = ShapeCtx {
            font_system: &mut self.shaper.font_system,
            atlas: &mut self.atlas,
            scale_factor: self.scale_factor,
            smoothing: self.smoothing,
            color: color.to_array(),
            spans,
            preferred_family: &self.shaper.preferred_family,
            preferred_monospace_family: &self.shaper.preferred_monospace_family,
        };
        ensure_shaped(
            &mut self.glyph_cache, &mut ctx, key, text, x, y, font_size, max_width, bold,
            monospace, family_override, max_lines, typo,
        );

        let color_arr = color.to_array();
        let scale = self.pixel_scale();
        self.last_run = Some(key);
        let run = &self.glyph_cache[&key];
        let mut out = Vec::with_capacity(run.glyphs.len());
        for (i, g) in run.glyphs.iter().enumerate() {
            let mut gi = *g;
            gi.position = [g.position[0] + x, g.position[1] + y];
            snap_to_pixels(&mut gi, scale);
            // 既定は単色。スパンに当たった glyph だけ塗り替える (#78)。
            gi.color = match run.glyph_bytes.get(i) {
                Some(&(s, e)) => span_color(spans, s, e).unwrap_or(color_arr),
                None => color_arr,
            };
            out.push(gi);
        }
        out
    }

    /// `prepare_text_styled` の selection 用 sibling。 同じ shaping ロジックで
    /// GPU instance を生成しつつ、 各 glyph の hitbox (advance space, byte 範囲)
    /// を `GlyphHit` として並べて返す。 declarative runtime が hit_test に使う。
    ///
    /// Shares the shaping cache with `prepare_text_styled` — both are thin
    /// translate-and-recolor wrappers over the same [`ShapedRun`], so the two
    /// can no longer drift apart in layout (they used to be parallel copies of
    /// the same ~150 lines, held in sync only by a comment).
    pub fn prepare_text_with_hits(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        max_width: Option<f32>,
        bold: bool,
        monospace: bool,
        family_override: Option<&str>,
        max_lines: Option<u32>,
        typo: Typography,
    ) -> (Vec<GlyphInstance>, Vec<GlyphHit>) {
        self.prepare_text_with_hits_spans(
            text, x, y, font_size, color, &[], max_width, bold, monospace, family_override,
            max_lines, typo,
        )
    }

    /// [`TextRenderer::prepare_text_with_hits`] の**文字ごとに色を変えられる**版
    /// ([#78](https://github.com/Mutafika/sabitori/issues/78))。
    pub fn prepare_text_with_hits_spans(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        spans: &[ColorSpan],
        max_width: Option<f32>,
        bold: bool,
        monospace: bool,
        family_override: Option<&str>,
        max_lines: Option<u32>,
        typo: Typography,
    ) -> (Vec<GlyphInstance>, Vec<GlyphHit>) {
        // Snap to match the cached/measured paths so hit-test glyph advances stay
        // identical to what `prepare_text_styled` shapes for the same label.
        let font_size = quantize_font_size(font_size);
        let key = run_cache_key(
            text, font_size, max_width, bold, monospace, family_override, max_lines, typo,
        );
        let key = weigh_key(key, self.smoothing, font_size * self.pixel_scale(), color.to_array(), spans);
        // Borrowed field-by-field so `glyph_cache` stays independently borrowable
        // — the whole point of `ShapeCtx` over a `&mut self` method.
        let mut ctx = ShapeCtx {
            font_system: &mut self.shaper.font_system,
            atlas: &mut self.atlas,
            scale_factor: self.scale_factor,
            smoothing: self.smoothing,
            color: color.to_array(),
            spans,
            preferred_family: &self.shaper.preferred_family,
            preferred_monospace_family: &self.shaper.preferred_monospace_family,
        };
        ensure_shaped(
            &mut self.glyph_cache, &mut ctx, key, text, x, y, font_size, max_width, bold,
            monospace, family_override, max_lines, typo,
        );

        let color_arr = color.to_array();
        let scale = self.pixel_scale();
        self.last_run = Some(key);
        let run = &self.glyph_cache[&key];
        let mut instances = Vec::with_capacity(run.glyphs.len());
        for (i, g) in run.glyphs.iter().enumerate() {
            let mut gi = *g;
            gi.position = [g.position[0] + x, g.position[1] + y];
            snap_to_pixels(&mut gi, scale);
            gi.color = match run.glyph_bytes.get(i) {
                Some(&(s, e)) => span_color(spans, s, e).unwrap_or(color_arr),
                None => color_arr,
            };
            instances.push(gi);
        }
        let mut hits = Vec::with_capacity(run.hits.len());
        for h in &run.hits {
            let mut hit = *h;
            hit.x += x;
            hit.y += y;
            hits.push(hit);
        }
        (instances, hits)
    }

    /// 縦書き ([`sabitori_core::Element::vertical`]) の字を並べる。箱 (`x`, `y` から
    /// `box_w` × `box_h`) の右上から、列を右から左へ。升目の決め方と縦書きの形は
    /// [`sabitori_core::vertical`]。1 字ずつ横書きと同じ方法で組み、升目の真ん中に置く。
    ///
    /// グリフと、それぞれの本文のバイト範囲 (1 字ずつ動かすとき用) を返す。
    pub fn prepare_vertical(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        box_w: f32,
        box_h: f32,
        font_size: f32,
        color: Color,
        spans: &[ColorSpan],
        bold: bool,
        family_override: Option<&str>,
        typo: Typography,
    ) -> (Vec<GlyphInstance>, Vec<(u32, u32)>) {
        use sabitori_core::vertical::{vertical_cells, vertical_pitch, VerticalPlacement};
        let (step, column) = vertical_pitch(font_size, &typo);
        let max_height = (box_h > 0.0).then_some(box_h);
        let cells = vertical_cells(text, font_size, &typo, max_height);
        // 1 字は升目と同じ高さの 1 行として組む (字送りと行間は升目の側で持つ)。
        let one = Typography { letter_spacing: 0.0, line_height: Some(1.0), ..typo };
        let right = x + box_w;
        let scale = self.pixel_scale();
        let mut glyphs = Vec::new();
        let mut bytes = Vec::new();
        let mut buf = [0u8; 4];
        for cell in cells {
            let cx = right - cell.column as f32 * column - font_size;
            let cy = y + cell.row as f32 * step;
            let form: &str = cell.form.encode_utf8(&mut buf);
            let tint = span_color(spans, cell.byte_start as u32, cell.byte_end as u32);
            // 太らせる量が字の色で決まるので、スパンの色で組む。
            let ink = tint.map_or(color, |[r, g, b, a]| Color::linear(r, g, b, a));
            let (mut gs, hits) = self.prepare_text_with_hits_spans(
                form, cx, cy, font_size, ink, &[], None, bold, false, family_override, None, one,
            );
            // 字幅が升目より狭い字 (かな・記号) は、升目の真ん中へ寄せる。
            let advance = hits.first().map_or(font_size, |h| h.w);
            let dx = (font_size - advance) * 0.5;
            let (pivot_x, pivot_y) = (cx + font_size * 0.5, cy + font_size * 0.5);
            for g in gs.iter_mut() {
                g.position[0] += dx;
                match cell.placement {
                    VerticalPlacement::Upright => {}
                    VerticalPlacement::Small => {
                        g.position[0] += font_size * 0.1;
                        g.position[1] -= font_size * 0.1;
                    }
                    VerticalPlacement::Punct => {
                        // 横書きの句読点は升目の左下にある。右上へ同じだけ動かす。
                        g.position[0] += font_size * 0.55;
                        g.position[1] -= font_size * 0.55;
                    }
                    VerticalPlacement::Rotated => {
                        // 升目の真ん中で時計回りに 90°。グリフの四角は左上まわりに回るので、
                        // 真ん中の行き先から左上を求め直す。
                        let (hx, hy) = (g.size[0] * 0.5, g.size[1] * 0.5);
                        let (gx, gy) = (g.position[0] + hx - pivot_x, g.position[1] + hy - pivot_y);
                        let (ncx, ncy) = (pivot_x - gy, pivot_y + gx);
                        g.rotation += std::f32::consts::FRAC_PI_2;
                        let (sin, cos) = g.rotation.sin_cos();
                        g.position = [ncx - (hx * cos - hy * sin), ncy - (hx * sin + hy * cos)];
                    }
                }
                if let Some(c) = tint {
                    g.color = c;
                }
                // 升目へ寄せた端数を落とす (横に倒した字は丸めない)。
                snap_to_pixels(g, scale);
                glyphs.push(*g);
                bytes.push((cell.byte_start as u32, cell.byte_end as u32));
            }
        }
        (glyphs, bytes)
    }

    /// 直前の `prepare_text_spans` / `prepare_text_with_hits_spans` が返したグリフの、
    /// それぞれの本文のバイト範囲 (同じ順)。1 字ずつ動かすときに、グリフから字を引く。
    pub fn last_glyph_bytes(&self) -> &[(u32, u32)] {
        self.last_run
            .and_then(|k| self.glyph_cache.get(&k))
            .map_or(&[], |r| r.glyph_bytes.as_slice())
    }

    /// Upload the atlas rows that changed since the last call.
    ///
    /// Copies only the pending row band (see [`GlyphAtlas::dirty_rows`]), not
    /// the whole texture. Adding one glyph used to cost a full 2048² × 4 B =
    /// 16 MiB transfer; now it costs that glyph's height in rows, which for a
    /// 12px glyph is ~96 KB.
    pub fn upload_atlas(&mut self, queue: &wgpu::Queue) {
        let Some((min_y, max_y)) = self.atlas.dirty_rows() else {
            return;
        };
        let size = self.atlas.size;
        let rows = max_y - min_y + 1;
        // `pixels` is row-major, so the band starts at a whole-row offset and
        // runs contiguously — one copy, no per-row striding.
        let row_bytes = size as u64 * 4;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: min_y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &self.atlas.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: min_y as u64 * row_bytes,
                bytes_per_row: Some(size * 4),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d {
                width: size,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
        self.atlas.mark_uploaded();
    }

    /// 全部の文字の instance と、グリフの atlas を 1 回で上げる。続く
    /// [`Self::draw_glyphs`] は、この並びの中の範囲を描く。
    ///
    /// `queue.write_buffer` は 1 回の提出につき最後の書き込みしか効かない
    /// (コマンドより先にまとめて当たる)。描く順に何度も上げると前の分が上書きされるので、
    /// 1 枚ぶんを先に全部上げ、描くときは範囲で指す。
    pub fn upload_glyphs(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        instances: &[GlyphInstance],
    ) {
        if instances.is_empty() {
            return;
        }

        // Grow buffer if needed
        if instances.len() > self.instance_capacity {
            self.instance_capacity = instances.len().next_power_of_two();
            self.instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glyph_instance_buffer"),
                size: (self.instance_capacity * std::mem::size_of::<GlyphInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(instances));
        self.upload_atlas(queue);
    }

    /// [`Self::upload_glyphs`] で上げた並びの `range` を描く。
    pub fn draw_glyphs(
        &self,
        render_pass: &mut wgpu::RenderPass<'_>,
        globals_bind_group: &wgpu::BindGroup,
        range: std::ops::Range<u32>,
    ) {
        if range.is_empty() {
            return;
        }
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, globals_bind_group, &[]);
        render_pass.set_bind_group(1, &self.atlas_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.instance_buffer.slice(..));
        render_pass.draw(0..6, range);
    }

    /// Upload glyph instances and render them ([`Self::upload_glyphs`] +
    /// [`Self::draw_glyphs`])。1 回の提出で 1 度だけ呼べる。
    pub fn render_glyphs(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        instances: &[GlyphInstance],
        render_pass: &mut wgpu::RenderPass<'_>,
        globals_bind_group: &wgpu::BindGroup,
    ) {
        self.upload_glyphs(device, queue, instances);
        self.draw_glyphs(render_pass, globals_bind_group, 0..instances.len() as u32);
    }
}

#[cfg(test)]
mod rotate_tests {
    use super::{rotate_glyphs, GlyphInstance};

    fn glyph(x: f32, y: f32) -> GlyphInstance {
        GlyphInstance {
            position: [x, y],
            size: [10.0, 20.0],
            uv_rect: [0.0; 4],
            color: [1.0; 4],
            clip_rect: [0.0; 4],
            is_color: 0.0,
            rotation: 0.0,
            backdrop: [0.0; 4],
        }
    }

    /// `0.0` must leave the run bit-identical — that's what keeps every
    /// existing (unrotated) app's pixels unchanged.
    #[test]
    fn zero_angle_is_a_no_op() {
        let mut gs = [glyph(100.0, 50.0), glyph(112.0, 50.0)];
        let before = gs;
        rotate_glyphs(&mut gs, (100.0, 50.0), 0.0);
        assert_eq!(gs[0].position, before[0].position);
        assert_eq!(gs[1].position, before[1].position);
        assert_eq!(gs[0].rotation, 0.0);
    }

    /// Screen space is Y-down, so +90° must sweep a glyph that sits to the
    /// RIGHT of the origin down BELOW it — clockwise on screen, same lean as
    /// `RectDraw::rotation`. Getting this backwards mirrors every rotated
    /// annotation, which is exactly the failure DXF import would show.
    #[test]
    fn positive_angle_turns_clockwise_on_screen() {
        let mut gs = [glyph(112.0, 50.0)]; // 12px right of the origin
        rotate_glyphs(&mut gs, (100.0, 50.0), std::f32::consts::FRAC_PI_2);
        assert!((gs[0].position[0] - 100.0).abs() < 1e-3, "{:?}", gs[0].position);
        assert!((gs[0].position[1] - 62.0).abs() < 1e-3, "{:?}", gs[0].position);
        assert_eq!(gs[0].rotation, std::f32::consts::FRAC_PI_2);
    }

    /// The pivot is the origin itself: a glyph sitting exactly on it never
    /// moves, at any angle.
    #[test]
    fn glyph_on_the_pivot_stays_put() {
        for angle in [0.3_f32, 1.0, -2.5, std::f32::consts::PI] {
            let mut gs = [glyph(80.0, 40.0)];
            rotate_glyphs(&mut gs, (80.0, 40.0), angle);
            assert!((gs[0].position[0] - 80.0).abs() < 1e-3, "angle {angle}");
            assert!((gs[0].position[1] - 40.0).abs() < 1e-3, "angle {angle}");
        }
    }

    /// Rotation is rigid: the baseline keeps its length and the glyphs keep
    /// their spacing, so a rotated run doesn't stretch or bunch up.
    #[test]
    fn preserves_distances_from_the_pivot() {
        let origin = (100.0, 50.0);
        let mut gs = [glyph(100.0, 50.0), glyph(112.0, 50.0), glyph(124.0, 50.0)];
        let dist = |g: &GlyphInstance| {
            ((g.position[0] - origin.0).powi(2) + (g.position[1] - origin.1).powi(2)).sqrt()
        };
        let before: Vec<f32> = gs.iter().map(dist).collect();
        rotate_glyphs(&mut gs, origin, 0.7);
        for (g, d0) in gs.iter().zip(&before) {
            assert!((dist(g) - d0).abs() < 1e-3, "{} vs {d0}", dist(g));
        }
        // Adjacent advance is unchanged (12px apart before and after).
        let gap = ((gs[1].position[0] - gs[0].position[0]).powi(2)
            + (gs[1].position[1] - gs[0].position[1]).powi(2))
        .sqrt();
        assert!((gap - 12.0).abs() < 1e-3, "{gap}");
    }
}

#[cfg(test)]
mod family_probe_tests {
    /// Ad-hoc probe (machine-dependent, run with --nocapture): does
    /// Family::Name resolve to the named face, for Latin AND Han glyphs?
    /// Mirrors the runtime `FontSystem` exactly: locale-normalized +
    /// user fonts loaded ahead of system fonts (`prefer_user_fonts`).
    #[test]
    fn probe_family_resolution() {
        let mut db = cosmic_text::fontdb::Database::new();
        if let Ok(hack) = std::fs::read("/Users/kubo/Desktop/mutafika/mearie/assets/fonts/Hack-Regular.ttf") {
            db.load_font_data(hack);
        }
        db.load_system_fonts();
        let mut font_system = cosmic_text::FontSystem::new_with_locale_and_db("ja".into(), db);
        let metrics = cosmic_text::Metrics::new(16.0, 22.4);
        for fam_name in ["Menlo", "Monaco", "HackGen", "HackGen Console", "Nonexistent"] {
            let mut buffer = cosmic_text::Buffer::new(&mut font_system, metrics);
            let attrs = cosmic_text::Attrs::new().family(cosmic_text::Family::Name(fam_name));
            buffer.set_text(&mut font_system, "a漢", attrs, cosmic_text::Shaping::Advanced);
            buffer.shape_until_scroll(&mut font_system, false);
            for run in buffer.layout_runs() {
                let names: Vec<String> = run
                    .glyphs
                    .iter()
                    .map(|g| {
                        font_system
                            .db()
                            .face(g.font_id)
                            .map(|i| i.families[0].0.clone())
                            .unwrap_or_else(|| "?".into())
                    })
                    .collect();
                println!("{fam_name:20} -> {names:?}");
            }
        }
    }
}

/// Shaping-cache behaviour (#49).
///
/// These drive [`ensure_shaped`] / [`shape_run`] directly rather than going
/// through [`TextRenderer`], because `TextRenderer::new` needs a `wgpu::Device`
/// and shaping needs no GPU at all. That split is why [`ShapeCtx`] exists.
#[cfg(test)]
mod shaping_cache_tests {
    use super::*;
    use std::collections::HashMap;
    use sabitori_core::element::TextAlign;

    struct Fixture {
        cache: HashMap<u64, ShapedRun>,
        font_system: FontSystem,
        atlas: GlyphAtlas,
        family: Option<String>,
        mono_family: Option<String>,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_atlas(GlyphAtlas::new())
        }

        fn with_atlas(atlas: GlyphAtlas) -> Self {
            Self {
                cache: HashMap::new(),
                font_system: FontSystem::new(),
                atlas,
                family: None,
                mono_family: None,
            }
        }

        /// Mirror of what `prepare_text_with_hits` does: key, get-or-shape,
        /// then translate the stored origin-relative run to `(x, y)`.
        fn with_hits(
            &mut self,
            text: &str,
            x: f32,
            y: f32,
            font_size: f32,
            max_lines: Option<u32>,
            typo: Typography,
            bold: bool,
        ) -> (Vec<GlyphInstance>, Vec<GlyphHit>) {
            let font_size = quantize_font_size(font_size);
            let key = run_cache_key(text, font_size, None, bold, false, None, max_lines, typo);
            let mut ctx = ShapeCtx {
                font_system: &mut self.font_system,
                atlas: &mut self.atlas,
                scale_factor: 1.0,
                smoothing: false,
                color: [1.0; 4],
                spans: &[],
                preferred_family: &self.family,
                preferred_monospace_family: &self.mono_family,
            };
            ensure_shaped(
                &mut self.cache,
                &mut ctx,
                key,
                text,
                x,
                y,
                font_size,
                None,
                bold,
                false,
                None,
                max_lines,
                typo,
            );
            let run = &self.cache[&key];
            let glyphs = run
                .glyphs
                .iter()
                .map(|g| {
                    let mut gi = *g;
                    gi.position = [g.position[0] + x, g.position[1] + y];
                    gi
                })
                .collect();
            let hits = run
                .hits
                .iter()
                .map(|h| {
                    let mut hit = *h;
                    hit.x += x;
                    hit.y += y;
                    hit
                })
                .collect();
            (glyphs, hits)
        }

        fn plain(&mut self, text: &str, x: f32, y: f32) -> (Vec<GlyphInstance>, Vec<GlyphHit>) {
            self.with_hits(text, x, y, 14.0, None, Typography::default(), false)
        }

        /// 幅を与えて折り返させる版。 行揃えは `Buffer` の幅に対して効くので、
        /// 幅を渡さない [`Fixture::with_hits`] では検証にならない。
        fn wrapped(&mut self, text: &str, width: f32, typo: Typography) -> Vec<GlyphHit> {
            let font_size = quantize_font_size(14.0);
            let key = run_cache_key(text, font_size, Some(width), false, false, None, None, typo);
            let mut ctx = ShapeCtx {
                font_system: &mut self.font_system,
                atlas: &mut self.atlas,
                scale_factor: 1.0,
                smoothing: false,
                color: [1.0; 4],
                spans: &[],
                preferred_family: &self.family,
                preferred_monospace_family: &self.mono_family,
            };
            ensure_shaped(
                &mut self.cache,
                &mut ctx,
                key,
                text,
                0.0,
                0.0,
                font_size,
                Some(width),
                false,
                false,
                None,
                None,
                typo,
            );
            self.cache[&key].hits.clone()
        }
    }

    /// 行の左端 (= 最初のグリフの x) を行ごとに拾う。
    fn line_lefts(hits: &[GlyphHit]) -> Vec<f32> {
        let mut per_line: std::collections::BTreeMap<u32, f32> = std::collections::BTreeMap::new();
        for h in hits {
            let e = per_line.entry(h.line_index).or_insert(f32::MAX);
            *e = e.min(h.x);
        }
        per_line.into_values().collect()
    }

    const PARA: &str = "the quick brown fox jumps over the lazy dog again and again";

    /// **2 行目から先も、字の位置は本文全体のバイト。** `hits` (選択・キャレット・
    /// リンク・ハイライトの当たり) も `glyph_bytes` (字の色) も。
    ///
    /// cosmic-text の `glyph.start` / `glyph.end` は**その行 (`\n` で割った論理行)
    /// の中での位置**なので、行の始まりを足さないと、2 行目以降は 1 行目と同じ
    /// 番号を持つ。先頭から数十バイトを選ぶと、どの行も「行頭から同じバイト数」
    /// だけ塗られた (日本語の行は 17 字、英数字の行は 51 字、のように)。
    #[test]
    fn byte_ranges_are_offsets_into_the_whole_text() {
        let mut f = Fixture::new();
        // 空行 (グリフの無い行) と、全角・英数字の混じる行を挟む。
        let text = "ab\ncd\n\nＷＥＢ予約 url";
        let (_, hits) = f.plain(text, 0.0, 0.0);
        let picked: String = hits.iter().map(|h| &text[h.byte_start..h.byte_end]).collect();
        assert_eq!(picked, "abcdＷＥＢ予約 url", "当たりのバイト範囲が、その字を指していない");
        let run = f.cache.values().next().expect("組んだもの");
        let colored: String = run.glyph_bytes.iter().map(|&(s, e)| &text[s as usize..e as usize]).collect();
        assert_eq!(colored, "abcdＷＥＢ予約url", "字の色のバイト範囲が、その字を指していない");
    }

    /// `text_align: center` が行を実際に動かすこと。 型と builder だけ足して
    /// 描画に届いていない、 がこのリポジトリの定番の失敗なので、 グリフの
    /// 座標で見る。
    #[test]
    fn centering_actually_moves_the_glyphs() {
        let mut f = Fixture::new();
        let start = line_lefts(&f.wrapped(PARA, 200.0, Typography::default()));
        let centered = line_lefts(&f.wrapped(
            PARA,
            200.0,
            Typography { align: TextAlign::Center, ..Typography::default() },
        ));

        assert!(start.len() >= 2, "200px に収まってしまい折り返していない");
        assert_eq!(start.len(), centered.len(), "揃えで行数は変わらない");
        assert!(
            start.iter().all(|x| *x < 1.0),
            "既定は左端に揃うはずが {start:?}"
        );
        assert!(
            centered.iter().any(|x| *x > 1.0),
            "中央揃えなのに全行が左端のまま: {centered:?}"
        );
    }

    /// 右揃えは**行の右端**が揃うこと。 中央揃えとの区別が付かないと、
    /// 「動いた」だけ見て通してしまう。
    #[test]
    fn end_alignment_lines_up_the_right_edges() {
        let mut f = Fixture::new();
        let hits = f.wrapped(
            PARA,
            200.0,
            Typography { align: TextAlign::End, ..Typography::default() },
        );

        let mut rights: std::collections::BTreeMap<u32, f32> = std::collections::BTreeMap::new();
        for h in &hits {
            let e = rights.entry(h.line_index).or_insert(f32::MIN);
            *e = e.max(h.x + h.w);
        }
        let rights: Vec<f32> = rights.into_values().collect();
        assert!(rights.len() >= 2);
        let max = rights.iter().cloned().fold(f32::MIN, f32::max);
        let min = rights.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            max - min < 2.0,
            "右端が {min}〜{max} に散っている — 揃っていない"
        );
    }

    /// 斜体がキャッシュ鍵に入っていること。 入っていないと、 同じ文字列の
    /// 直立版と斜体版が**先に来た方の見た目で両方描かれる**。
    #[test]
    fn italic_is_part_of_the_shaping_key() {
        let mut f = Fixture::new();
        f.with_hits("Roman", 0.0, 0.0, 14.0, None, Typography::default(), false);
        assert_eq!(f.cache.len(), 1);
        f.with_hits(
            "Roman",
            0.0,
            0.0,
            14.0,
            None,
            Typography { italic: true, ..Typography::default() },
            false,
        );
        assert_eq!(f.cache.len(), 2, "斜体が鍵に入っていないので直立版が使い回された");
    }

    /// 行揃えも同じく鍵に入っていること。
    #[test]
    fn alignment_is_part_of_the_shaping_key() {
        let mut f = Fixture::new();
        f.wrapped(PARA, 200.0, Typography::default());
        assert_eq!(f.cache.len(), 1);
        f.wrapped(
            PARA,
            200.0,
            Typography { align: TextAlign::Center, ..Typography::default() },
        );
        assert_eq!(f.cache.len(), 2, "行揃えが鍵に入っていない");
    }

    /// The bug this fixes: the hits path re-shaped from scratch every frame.
    /// A second identical request must add no cache entry and must not touch
    /// cosmic-text at all.
    #[test]
    fn second_identical_request_hits_the_cache() {
        let mut f = Fixture::new();
        let (g1, h1) = f.plain("選択できるラベル", 10.0, 20.0);
        assert_eq!(f.cache.len(), 1, "first call must populate the cache");
        assert!(!g1.is_empty() && !h1.is_empty());

        let (g2, h2) = f.plain("選択できるラベル", 10.0, 20.0);
        assert_eq!(f.cache.len(), 1, "a repeat must not add an entry");
        assert_eq!(g2.len(), g1.len());
        assert_eq!(h2.len(), h1.len());
        for (a, b) in g1.iter().zip(&g2) {
            assert_eq!(a.position, b.position);
            assert_eq!(a.uv_rect, b.uv_rect);
        }

        // Decisive: poison the stored run. If the third call re-shaped instead
        // of reading the cache, it would come back full of glyphs again. An
        // unchanged entry count alone would not prove where the answer came
        // from — this does.
        let key = *f.cache.keys().next().unwrap();
        f.cache.get_mut(&key).unwrap().glyphs.clear();
        let (g3, _) = f.plain("選択できるラベル", 10.0, 20.0);
        assert!(
            g3.is_empty(),
            "re-shaped instead of reading the cache ({} glyphs came back)",
            g3.len()
        );
    }

    /// Hits are stored origin-relative, so drawing the same string somewhere
    /// else must shift every box by exactly the origin delta and change
    /// nothing else. Getting this wrong shows up as selection landing on the
    /// wrong characters.
    #[test]
    fn cached_hits_translate_with_the_origin() {
        let mut f = Fixture::new();
        let (_, near) = f.plain("Selectable text", 10.0, 20.0);
        let (_, far) = f.plain("Selectable text", 100.0, 200.0);
        assert_eq!(f.cache.len(), 1, "same shaping inputs → one entry");
        assert_eq!(near.len(), far.len());

        for (a, b) in near.iter().zip(&far) {
            assert!((b.x - a.x - 90.0).abs() < 1e-3, "x: {} vs {}", a.x, b.x);
            assert!((b.y - a.y - 180.0).abs() < 1e-3, "y: {} vs {}", a.y, b.y);
            assert!((a.w - b.w).abs() < 1e-6, "width must not move with origin");
            assert!((a.h - b.h).abs() < 1e-6, "height must not move with origin");
            assert_eq!(a.byte_start, b.byte_start);
            assert_eq!(a.byte_end, b.byte_end);
            assert_eq!(a.line_index, b.line_index);
        }
    }

    /// Glyph quads translate the same way — the two output vectors have to
    /// stay consistent with each other, not just internally.
    #[test]
    fn cached_glyphs_translate_with_the_origin() {
        let mut f = Fixture::new();
        let (near, _) = f.plain("Selectable text", 10.0, 20.0);
        let (far, _) = f.plain("Selectable text", 100.0, 200.0);
        assert_eq!(near.len(), far.len());
        for (a, b) in near.iter().zip(&far) {
            assert!((b.position[0] - a.position[0] - 90.0).abs() < 1e-3);
            assert!((b.position[1] - a.position[1] - 180.0).abs() < 1e-3);
            assert_eq!(a.size, b.size);
            assert_eq!(a.uv_rect, b.uv_rect);
        }
    }

    /// A hit is recorded for every shaped glyph, an instance only for glyphs
    /// the atlas had room for. With a tiny atlas most glyphs get dropped, but
    /// selection must still know where every character sits — so the two
    /// vectors are deliberately not index-aligned.
    #[test]
    fn hits_outlive_glyphs_dropped_by_a_full_atlas() {
        // 32² holds almost nothing at 14px.
        let mut f = Fixture::with_atlas(GlyphAtlas::with_size(32));
        let (glyphs, hits) = f.plain("dropped glyphs still hit-test", 0.0, 0.0);
        assert!(
            hits.len() > glyphs.len(),
            "a full atlas dropped no glyphs ({} hits, {} glyphs) — test is not exercising the path",
            hits.len(),
            glyphs.len()
        );
        assert!(f.atlas.exhausted, "the tiny atlas should have overflowed");
    }

    /// Byte ranges must describe the string that is actually drawn. With
    /// `max_lines` the run is truncated and "…" appended, so no hit may point
    /// past the visible text.
    #[test]
    fn max_lines_truncation_is_reflected_in_hits() {
        let long = "This sentence is deliberately long enough that it wraps across several lines when the width is small.";
        let mut f = Fixture::new();
        let (_, hits) = f.with_hits(long, 0.0, 0.0, 14.0, Some(1), Typography::default(), false);
        assert!(!hits.is_empty());
        let lines = hits.iter().map(|h| h.line_index).max().unwrap();
        assert_eq!(lines, 0, "max_lines(1) must leave exactly one line");
    }

    /// 幅と行数の上限を与えて組み、描かれる文字列 (「…」込み) と右端を返す。
    fn clamped(f: &mut Fixture, text: &str, width: f32, max_lines: u32) -> (String, f32, u32) {
        let font_size = quantize_font_size(12.0);
        let typo = Typography::default();
        let key = run_cache_key(text, font_size, Some(width), false, false, None, Some(max_lines), typo);
        let mut ctx = ShapeCtx {
            font_system: &mut f.font_system,
            atlas: &mut f.atlas,
            scale_factor: 1.0,
            smoothing: false,
            color: [1.0; 4],
            spans: &[],
            preferred_family: &f.family,
            preferred_monospace_family: &f.mono_family,
        };
        ensure_shaped(
            &mut f.cache, &mut ctx, key, text, 0.0, 0.0, font_size, Some(width), false, false, None,
            Some(max_lines), typo,
        );
        let hits = &f.cache[&key].hits;
        // 最後の字形が「…」。その前までが本文の前置き。
        let last = hits.iter().max_by_key(|h| h.byte_start).unwrap();
        let shown = format!("{}…", &text[..last.byte_start]);
        let right = hits.iter().map(|h| h.x + h.w).fold(0.0_f32, f32::max);
        let lines = hits.iter().map(|h| h.line_index).max().unwrap() + 1;
        (shown, right, lines)
    }

    /// 行幅を超える塊を含む文字も、最後の行は**字の単位で**入るだけ詰める (#110)。
    /// 以前は語の切れ目 (`-` の後ろ) で塊ごと落ちて `sabun-…` になっていた。
    #[test]
    fn the_last_line_is_filled_character_by_character() {
        let mut f = Fixture::new();
        let width = 120.0;
        for name in ["sabun-gacha-4222703072-07_7-2", "sabun-sabun-nawamahou_-yurikochokubi"] {
            let (shown, right, lines) = clamped(&mut f, name, width, 1);
            assert_eq!(lines, 1, "{name}: {shown}");
            assert!(right <= width + 0.5, "{name}: 幅を越えた {right}");
            assert!(shown.chars().count() > "sabun-…".chars().count() + 4, "{name}: 先頭で切れた {shown:?}");
            // もう 1 字足すと入らない (= 入るだけ詰めてある)。
            let head = shown.trim_end_matches('…');
            let one_more: String = name.chars().take(head.chars().count() + 1).collect();
            let (_, natural, _) = clamped(&mut f, &format!("{one_more}…"), 10_000.0, 1);
            assert!(natural > width, "{name}: まだ入る ({shown:?}、1 字足して {natural})");
        }
        // 2 行: 1 行目は語の切れ目で折り返したまま、2 行目を字の単位で詰める。
        let (shown, right, lines) = clamped(&mut f, "sabun outputs-lucy-suke_5200-extra-long-chunk-name-here", 90.0, 2);
        assert_eq!(lines, 2, "{shown}");
        assert!(right <= 90.5);
        assert!(shown.starts_with("sabun outputs-"), "{shown:?}");
    }

    /// Everything that changes shaping has to be in the key. If any of these
    /// collided, a bold or tracked label would silently reuse the plain run.
    #[test]
    fn shaping_inputs_are_separate_cache_entries() {
        let mut f = Fixture::new();
        let td = Typography::default();
        f.with_hits("Cache key", 0.0, 0.0, 14.0, None, td, false);
        assert_eq!(f.cache.len(), 1);

        f.with_hits("Cache key", 0.0, 0.0, 14.0, None, td, true); // bold
        assert_eq!(f.cache.len(), 2, "bold must not reuse the regular run");

        f.with_hits("Cache key", 0.0, 0.0, 28.0, None, td, false); // size
        assert_eq!(f.cache.len(), 3, "font size must not reuse");

        let spaced = Typography { letter_spacing: 2.0, ..Typography::default() };
        f.with_hits("Cache key", 0.0, 0.0, 14.0, None, spaced, false);
        assert_eq!(f.cache.len(), 4, "letter-spacing must not reuse");

        // …but position is deliberately NOT in the key.
        f.with_hits("Cache key", 500.0, 500.0, 14.0, None, td, false);
        assert_eq!(f.cache.len(), 4, "position must never add an entry");
    }
}

#[cfg(test)]
mod letter_spacing_wrap_tests {
    //! 字間 (`letter_spacing`) を付けた文を折り返すと、行が箱からはみ出していた。
    //! cosmic-text は字間を知らないので、箱の幅で折り返したあとに 1 字ごとに字間ずつ
    //! ずらすと、行は `字間 × (字数 − 1)` だけ長くなる。描く道と測る道の両方を見る。
    use super::*;
    use crate::shaper::TextShaper;

    const SENTENCE: &str = "Move this window over something busy. The stage turns see-through here, so the desktop shows sharp around the panels and blurred behind them.";
    const WIDTH: f32 = 320.0;

    fn spaced() -> Typography {
        Typography { letter_spacing: 1.5, ..Typography::default() }
    }

    fn shaped(text: &str, typo: Typography) -> ShapedRun {
        let mut font_system = FontSystem::new();
        let mut atlas = GlyphAtlas::new();
        let mut ctx = ShapeCtx {
            font_system: &mut font_system,
            atlas: &mut atlas,
            scale_factor: 1.0,
            smoothing: false,
            color: [1.0; 4],
            spans: &[],
            preferred_family: &None,
            preferred_monospace_family: &None,
        };
        shape_run(&mut ctx, text, 0.0, 0.0, 14.0, Some(WIDTH), false, false, None, None, typo)
    }

    /// 描いた字 (字間でずらした後の位置) は、どの行も箱の幅に収まる。
    #[test]
    fn spaced_lines_stay_inside_the_box() {
        let run = shaped(SENTENCE, spaced());
        let right = run.hits.iter().map(|h| h.x + h.w).fold(0.0_f32, f32::max);
        assert!(right <= WIDTH + 0.5, "行の右端 {right} が箱 {WIDTH} を越えた");
        // 字間が無いときより行は増える (詰めて折り返した) が、文は全部描かれる。
        let lines = run.hits.iter().map(|h| h.line_index).max().unwrap_or(0) + 1;
        let plain = shaped(SENTENCE, Typography::default());
        let plain_lines = plain.hits.iter().map(|h| h.line_index).max().unwrap_or(0) + 1;
        assert!(lines >= plain_lines);
        let last = run.hits.iter().map(|h| h.byte_end).max().unwrap_or(0);
        assert_eq!(last, SENTENCE.len(), "後ろが欠けた");
    }

    /// 測った箱と描いた行が同じ折り返しになる (行数が揃う)。
    #[test]
    fn measured_box_matches_the_drawn_lines() {
        let typo = spaced();
        let run = shaped(SENTENCE, typo);
        let lines = run.hits.iter().map(|h| h.line_index).max().unwrap_or(0) + 1;
        let mut shaper = TextShaper::new();
        let m = shaper.measure_text(SENTENCE, 14.0, false, false, None, Some(WIDTH), None, typo);
        // 計測は行の幅に 2px の余白を足す。
        assert!(m.width() <= WIDTH + 2.0, "測った幅 {} が箱 {WIDTH} を越えた", m.width());
        let line_h = typo.line_height_px(crate::shaper::quantize_font_size(14.0));
        assert_eq!((m.height() / line_h).round() as u32, lines, "測った行数と描いた行数が違う");
    }
}

#[cfg(test)]
mod color_span_tests {
    //! **前景色のスパンが、どの glyph に当たるか** ([#78])。
    //!
    //! 境界を 1 バイト間違えると「行の色が 1 文字ずつずれる」形で出る。
    //! 端末の格子ではそれが全行に出るので、ここで境界を固定する。
    //!
    //! [#78]: https://github.com/Mutafika/sabitori/issues/78

    use super::{span_color, ColorSpan};

    const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
    const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    fn spans() -> Vec<ColorSpan> {
        vec![
            ColorSpan { start: 0, end: 2, color: RED },
            ColorSpan { start: 3, end: 6, color: BLUE },
        ]
    }

    #[test]
    fn a_glyph_inside_a_span_takes_its_color() {
        assert_eq!(span_color(&spans(), 0, 1), Some(RED));
        assert_eq!(span_color(&spans(), 1, 2), Some(RED));
        assert_eq!(span_color(&spans(), 3, 4), Some(BLUE));
        assert_eq!(span_color(&spans(), 5, 6), Some(BLUE));
    }

    /// **終端は含まない** (`start..end` の半開区間)。含めると隣の範囲と
    /// 1 文字ぶん重なる。
    #[test]
    fn the_end_of_a_span_is_exclusive() {
        assert_eq!(span_color(&spans(), 2, 3), None, "2 は最初の範囲の外");
        assert_eq!(span_color(&spans(), 6, 7), None, "6 は 2 つ目の範囲の外");
    }

    /// どの範囲にも当たらない glyph は `None` (呼び出し側が既定色で塗る)。
    #[test]
    fn a_glyph_outside_every_span_has_no_color() {
        assert_eq!(span_color(&[], 0, 1), None);
        assert_eq!(span_color(&spans(), 10, 11), None);
    }

    /// 重なったら**先に書いたほうが勝つ** (`HighlightSpec` と同じ規則)。
    #[test]
    fn the_first_span_wins_when_they_overlap() {
        let overlapping = vec![
            ColorSpan { start: 0, end: 4, color: RED },
            ColorSpan { start: 2, end: 6, color: BLUE },
        ];
        assert_eq!(span_color(&overlapping, 3, 4), Some(RED));
    }
}


/// 1 セルぶんの字の字送り `advance` が `span` (セルの幅) からはみ出すなら、字を
/// 縮める倍率を返す。字の大きさにその倍率を掛けて描けば、字送りがセルに収まる。
/// はみ出さなければ `None`。
///
/// 見るのは字送りで、字形の矩形ではない。矩形は左右に 1px ほどの余白を持ち、
/// `M` や `W` でも字送りより広いので、矩形で決めると格子のほぼ全部の字が縮む。
/// 0.5px までは丸めの差として許す (セル幅は字送りを端数ごと測った値)。
fn fit_to_cell(advance: f32, span: f32) -> Option<f32> {
    (advance > span + 0.5 && span > 0.0).then(|| span / advance)
}

#[cfg(test)]
mod thicken_tests {
    //! **字を太らせる量** — macOS の文字の滑らか表示 (Core Text) を測った値に合わせる。
    use super::*;
    use std::collections::HashMap;

    const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
    const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

    /// Core Text で測った太らせる量 (px): 14 px で白 0.44・黒 0.16・赤 0.23・緑 0.37・
    /// 青 0.16、28 px で白 0.60 (頭打ち)・黒 0.33。
    #[test]
    fn the_amount_follows_core_text() {
        let px = |size, color| f32::from(thicken_level(size, color)) / THICKEN_STEPS;
        for (size, color, want) in [
            (14.0, WHITE, 0.44),
            (14.0, BLACK, 0.16),
            (14.0, [1.0, 0.0, 0.0, 1.0], 0.23),
            (14.0, [0.0, 1.0, 0.0, 1.0], 0.37),
            (14.0, [0.0, 0.0, 1.0, 1.0], 0.16),
            (28.0, WHITE, 0.60),
            (28.0, BLACK, 0.33),
        ] {
            let got = px(size, color);
            assert!((got - want).abs() <= 0.02, "{size}px {color:?}: {got} px, Core Text {want} px");
        }
    }

    fn shape(
        cache: &mut HashMap<u64, ShapedRun>,
        font_system: &mut FontSystem,
        atlas: &mut GlyphAtlas,
        none: &Option<String>,
        color: [f32; 4],
    ) -> u64 {
        let typo = Typography::default();
        let key = run_cache_key("|", 14.0, None, false, false, None, None, typo);
        let key = weigh_key(key, true, 14.0, color, &[]);
        let mut ctx = ShapeCtx {
            font_system,
            atlas,
            scale_factor: 1.0,
            smoothing: true,
            color,
            spans: &[],
            preferred_family: none,
            preferred_monospace_family: none,
        };
        ensure_shaped(cache, &mut ctx, key, "|", 0.0, 0.0, 14.0, None, false, false, None, None, typo);
        key
    }

    /// 字形の塗られた量 (覆い率の合計)。
    fn ink(atlas: &GlyphAtlas, g: &GlyphInstance) -> f32 {
        let n = atlas.size as f32;
        let [u, v, w, h] = g.uv_rect.map(|c| (c * n).round() as usize);
        let mut sum = 0.0;
        for y in v..v + h {
            for x in u..u + w {
                sum += f32::from(atlas.pixels[(y * atlas.size as usize + x) * 4 + 3]) / 255.0;
            }
        }
        sum
    }

    /// 明るい字は暗い字より太い字形になる。段が同じになる色どうしは、組んだ結果を
    /// 使い回す (色ごとに組み直さない)。
    #[test]
    fn light_text_gets_a_thicker_glyph_than_dark() {
        let (mut cache, mut fs, mut atlas, none) = (HashMap::new(), FontSystem::new(), GlyphAtlas::new(), None);
        let white = shape(&mut cache, &mut fs, &mut atlas, &none, WHITE);
        let black = shape(&mut cache, &mut fs, &mut atlas, &none, BLACK);
        assert_ne!(white, black);
        let near_white = shape(&mut cache, &mut fs, &mut atlas, &none, [0.98, 0.98, 0.98, 1.0]);
        assert_eq!(near_white, white, "the same step must reuse the shaped run");
        assert_eq!(cache.len(), 2);

        let (w, b) = (ink(&atlas, &cache[&white].glyphs[0]), ink(&atlas, &cache[&black].glyphs[0]));
        assert!(w > b * 1.1, "white ink {w} should exceed black ink {b}");
    }
}
