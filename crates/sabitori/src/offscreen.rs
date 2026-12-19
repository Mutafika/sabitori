//! **画面外に描く** — 帳票・印刷・画像の書き出し
//! ([#75](https://github.com/Mutafika/sabitori/issues/75) の 12)。
//!
//! 窓を開かずに、ツリーをそのまま画像にする。業務アプリで「A4 の帳票を出す」に
//! なったとき、これが無いので**帳票だけ HTML を組んでブラウザの印刷に投げる**
//! ことになっていた。画面と帳票で書き方が 2 つに割れる。
//!
//! # 使い方
//!
//! ```ignore
//! // A4 縦、300dpi の PNG
//! let page = offscreen::render(&invoice_view(&order), Sheet::a4().dpi(300.0))?;
//! std::fs::write("請求書.png", page.to_png()?)?;
//! ```
//!
//! レイアウトは **CSS px と同じ論理 px** で回る。`dpi` は書き出す解像度だけを
//! 変えるので、**同じツリーが画面でも紙でも同じ形に組まれる** (72dpi でも
//! 300dpi でも行数は変わらない)。
//!
//! # 分かっていること
//!
//! - GPU が要る。取れなければ [`RenderError::NoGpu`]。
//! - 1 枚ぶん。複数ページに割るのはアプリ側 (どこで切るかは中身次第なので、
//!   フレームワークが決めると必ず外す)。
//! - PDF ではなく画像。印刷に投げるところは OS ごとの話なので、ここでは
//!   「正しい絵を作る」までを持つ。

use sabitori_core::element::Element;
use sabitori_core::Color;
use sabitori_gpu::wgpu;

use crate::bridge::{MeasureCache, OrderedFrame, TextRendererMeasurer, UiRenderers};

/// 書き出す紙の指定。
#[derive(Clone, Copy, Debug)]
pub struct Sheet {
    /// レイアウトに使う幅 (論理 px、CSS px と同じ)。
    pub width: f32,
    /// レイアウトに使う高さ (論理 px)。
    pub height: f32,
    /// 書き出す解像度。96 が等倍 (CSS px = 画像 1px)。
    pub dpi: f32,
    /// 地の色。**既定は白** — 帳票を透明で書き出すと、印刷で黒い紙になる。
    pub background: Color,
}

/// 1 インチあたりの CSS px。紙の mm を論理 px に直す基準。
const CSS_DPI: f32 = 96.0;

impl Sheet {
    /// mm で紙を指定する (96dpi の論理 px に直す)。
    pub fn mm(width_mm: f32, height_mm: f32) -> Self {
        Self {
            width: width_mm / 25.4 * CSS_DPI,
            height: height_mm / 25.4 * CSS_DPI,
            dpi: CSS_DPI,
            background: Color::WHITE,
        }
    }

    /// 論理 px で指定する (画面の一部を切り出すとき)。
    pub fn px(width: f32, height: f32) -> Self {
        Self { width, height, dpi: CSS_DPI, background: Color::WHITE }
    }

    /// A4 縦 (210 × 297mm)。
    pub fn a4() -> Self {
        Self::mm(210.0, 297.0)
    }

    /// A4 横。
    pub fn a4_landscape() -> Self {
        Self::mm(297.0, 210.0)
    }

    /// B5 縦 (182 × 257mm)。納品書・帳票で使う。
    pub fn b5() -> Self {
        Self::mm(182.0, 257.0)
    }

    /// 書き出す解像度。印刷は 300 以上が目安。
    pub fn dpi(mut self, dpi: f32) -> Self {
        self.dpi = dpi.max(1.0);
        self
    }

    /// 地の色 (透過させたいなら `Color::TRANSPARENT`)。
    pub fn background(mut self, color: Color) -> Self {
        self.background = color;
        self
    }

    /// 論理 px → 画像 px の倍率。
    pub fn scale(&self) -> f32 {
        self.dpi / CSS_DPI
    }

    /// 書き出される画像の大きさ (px)。
    pub fn pixel_size(&self) -> (u32, u32) {
        let s = self.scale();
        (
            ((self.width * s).round() as u32).max(1),
            ((self.height * s).round() as u32).max(1),
        )
    }
}

/// 書き出した画像 (RGBA8、上から下)。
#[derive(Clone, Debug)]
pub struct Rendered {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` バイト。
    pub rgba: Vec<u8>,
}

impl Rendered {
    /// PNG に符号化する。
    pub fn to_png(&self) -> Result<Vec<u8>, RenderError> {
        let buf = image::RgbaImage::from_raw(self.width, self.height, self.rgba.clone())
            .ok_or(RenderError::Encode)?;
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(buf)
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|_| RenderError::Encode)?;
        Ok(out.into_inner())
    }

    /// PNG として保存する。
    pub fn save_png(&self, path: impl AsRef<std::path::Path>) -> Result<(), RenderError> {
        std::fs::write(path, self.to_png()?).map_err(RenderError::Io)
    }

    /// 画素を読む (テスト用)。範囲外は `None`。
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y * self.width + x) * 4) as usize;
        Some([self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]])
    }
}

/// 書き出しに失敗した理由。
#[derive(Debug)]
pub enum RenderError {
    /// GPU が取れなかった (CI のコンテナ、リモート端末など)。
    ///
    /// **握りつぶさずに返す** — 帳票が白紙で出てくるより、出せないと言うほうが
    /// まだ気づける。
    NoGpu,
    /// 読み戻しに失敗した。
    Readback,
    /// PNG への符号化に失敗した。
    Encode,
    Io(std::io::Error),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoGpu => write!(f, "GPU が取れないので画面外に描けない"),
            Self::Readback => write!(f, "描いた結果を読み戻せなかった"),
            Self::Encode => write!(f, "PNG に符号化できなかった"),
            Self::Io(e) => write!(f, "書き出しに失敗した: {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// 画面外の device。窓 (surface) を持たない。
fn headless_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    })).ok()?;
    pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor { label: Some("sabitori_offscreen"), ..Default::default() }
    ))
    .ok()
}

/// ツリーを 1 枚の画像にする。
///
/// 文字は**実フォントで測ってから**組むので、折り返しも行数も画面と同じになる。
///
/// 幅の区分ごとの上書き (`.at(..)`) は畳まない — 紙の幅で当てたいなら、先に
/// [`sabitori_core::element::apply_size_rules`]`(&mut view, sheet.width)` を呼ぶ。
pub fn render(view: &Element, sheet: Sheet) -> Result<Rendered, RenderError> {
    render_with(view, sheet, cfg!(target_os = "macos"))
}

/// [`render`] の、文字の滑らか表示 ([`sabitori_text::TextRenderer::set_font_smoothing`])
/// を選べる版。画面と同じく、macOS では入が既定。
fn render_with(view: &Element, sheet: Sheet, smoothing: bool) -> Result<Rendered, RenderError> {
    let (device, queue) = headless_device().ok_or(RenderError::NoGpu)?;
    // 読み戻す前提なので、画面と同じ sRGB で描く。
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let (px_w, px_h) = sheet.pixel_size();
    let scale = sheet.scale();

    let mut ui = sabitori_gpu::UiOverlayRenderer::new(&device, format);
    let mut text = sabitori_text::TextRenderer::new(&device, format, ui.globals_bind_group_layout());
    text.set_scale_factor(scale);
    text.set_font_smoothing(smoothing);
    // 実行時に積まれたフォント (#75 の 13) はここでも積む。入れないと、
    // **画面では出ている字が帳票だけ豆腐になる**。
    for font in crate::fonts::all() {
        text.load_font(font);
    }
    let mut images = sabitori_gpu::ImageRenderer::new(&device, format, ui.globals_bind_group_layout());
    let mut rings = sabitori_gpu::RingRenderer::new(&device, format, ui.globals_bind_group_layout());
    let mut lines = sabitori_gpu::LineRenderer::new(&device, format, ui.globals_bind_group_layout());
    let mut groups = sabitori_gpu::GroupRenderer::new(&device, format, ui.globals_bind_group_layout());
    let mut fills = sabitori_gpu::FillRenderer::new(&device, format, ui.globals_bind_group_layout());

    // 組む。測り手を渡すので、画面と同じ折り返しになる。
    let build = {
        let cache = std::cell::RefCell::new(MeasureCache::new());
        let measurer = TextRendererMeasurer::new(&mut text, &cache);
        sabitori_core::build::build_tree_measured(view, sheet.width, sheet.height, &measurer)
    };

    // 画面と同じく**木の順に** 1 つのパスで描く (層 0 → 上げた層 → 上掛け)。
    let mut lists: Vec<(&sabitori_core::render_list::RenderList, bool)> = vec![(&build.render_list, false)];
    lists.extend(build.layer_lists.iter().map(|(_, l)| (l, false)));
    lists.push((&build.overlay_list, false));
    let mut frame = OrderedFrame::extract(&lists, &mut text);

    ui.update_globals(&queue, sheet.width, sheet.height, scale);
    let mut r = UiRenderers {
        images: Some(&mut images),
        rings: Some(&mut rings),
        lines: Some(&mut lines),
        text: &mut text,
        groups: Some(&mut groups),
        fills: Some(&mut fills),
    };
    frame.upload(&mut ui, &mut r, &device, &queue);

    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sabitori_offscreen_target"),
        size: wgpu::Extent3d { width: px_w, height: px_h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view_tex = texture.create_view(&Default::default());
    let clear = wgpu::Color {
        r: sheet.background.r as f64,
        g: sheet.background.g as f64,
        b: sheet.background.b as f64,
        a: sheet.background.a as f64,
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sabitori_offscreen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view_tex,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        frame.draw(&ui, &r, &mut pass);
    }
    queue.submit(std::iter::once(encoder.finish()));

    read_back(&device, &queue, &texture, px_w, px_h)
}

/// テクスチャを RGBA として読み戻す。
///
/// wgpu は行の先頭を 256 バイトに揃えることを要求するので、**幅によっては
/// 余白が挟まる**。揃えずに読むと、幅が 64px の倍数でない画像が斜めにずれる。
fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<Rendered, RenderError> {
    const ALIGN: u32 = 256;
    let unpadded = width * 4;
    let padded = unpadded.div_ceil(ALIGN) * ALIGN;

    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sabitori_offscreen_readback"),
        size: (padded * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    queue.submit(std::iter::once(encoder.finish()));

    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    // 待ちきれなかった・失われたは、下の `rx` が `Ok(Ok(()))` にならないので分かる。
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    match rx.recv() {
        Ok(Ok(())) => {}
        _ => return Err(RenderError::Readback),
    }

    let Ok(mapped) = slice.get_mapped_range() else {
        return Err(RenderError::Readback);
    };
    let mut rgba = Vec::with_capacity((unpadded * height) as usize);
    for row in 0..height {
        let start = (row * padded) as usize;
        rgba.extend_from_slice(&mapped[start..start + unpadded as usize]);
    }
    drop(mapped);
    buffer.unmap();

    Ok(Rendered { width, height, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sabitori_core::element::{div, path, text, Px};

    /// GPU が無い環境 (CI のコンテナ) では飛ばす。
    macro_rules! gpu_or_skip {
        () => {
            if headless_device().is_none() {
                eprintln!("skip: GPU が無い");
                return;
            }
        };
    }

    #[test]
    fn a4_at_300dpi_is_the_right_number_of_pixels() {
        let sheet = Sheet::a4().dpi(300.0);
        let (w, h) = sheet.pixel_size();
        // 210mm / 25.4 * 300 = 2480、297mm / 25.4 * 300 = 3508 (JIS の A4 と同じ)。
        assert_eq!((w, h), (2480, 3508));

        // 論理 px はどの dpi でも同じ = 組み方が変わらない。
        assert_eq!(Sheet::a4().width, Sheet::a4().dpi(300.0).width);
    }

    /// **描いたものが実際に画素として出る。**
    #[test]
    fn a_filled_box_lands_in_the_image() {
        gpu_or_skip!();
        let view = div()
            .w(Px(200.0))
            .h(Px(100.0))
            .bg(Color::WHITE)
            .child(div().id("box").w(Px(50.0)).h(Px(50.0)).bg(Color::from_hex("#ff0000")));
        let out = render(&view, Sheet::px(200.0, 100.0)).expect("描けなかった");

        assert_eq!((out.width, out.height), (200, 100));
        let inside = out.pixel(25, 25).unwrap();
        assert!(inside[0] > 200 && inside[1] < 60, "赤い箱が出ていない: {inside:?}");
        let outside = out.pixel(150, 80).unwrap();
        assert!(outside[0] > 200 && outside[1] > 200, "地が白くない: {outside:?}");
    }

    /// **重なりは書いた順。** 画像の上に後から置いた箱は画像を隠し、下の文字の上に
    /// 後から置いた箱は文字を隠す (#126)。以前は「矩形 → 画像 → … → 文字」と種類ごとに
    /// まとめて描いていたので、画像が箱を覆い、文字が箱の上に透けていた。
    #[test]
    fn later_siblings_cover_images_and_text() {
        gpu_or_skip!();
        let green = sabitori_core::element::ImageData::new([0u8, 200, 0, 255].repeat(16), 4, 4);
        let view = div().w(Px(200.0)).h(Px(100.0)).children([
            // 画像の上に青い箱
            sabitori_core::element::image("bg", green).pos(0.0, 0.0).w(Px(100.0)).h(Px(100.0)),
            div().pos(20.0, 20.0).w(Px(60.0)).h(Px(60.0)).bg(Color::from_hex("#0000ff")),
            // 大きな黒い文字の上に白い箱
            sabitori_core::element::text("■■").pos(110.0, 10.0).font_size(60.0).color(Color::BLACK),
            div().pos(105.0, 0.0).w(Px(95.0)).h(Px(100.0)).bg(Color::WHITE),
        ]);
        let out = render(&view, Sheet::px(200.0, 100.0)).expect("描けなかった");

        let on_image = out.pixel(50, 50).unwrap();
        assert!(on_image[2] > 200 && on_image[1] < 60, "画像が上の箱を覆っている: {on_image:?}");
        let beside = out.pixel(10, 90).unwrap();
        assert!(beside[1] > 150, "前提: 箱の外には画像が出ている: {beside:?}");
        // 箱の範囲に黒が 1 画素も無い (文字が透けていない)
        for y in (5..95).step_by(3) {
            for x in (110..195).step_by(3) {
                let p = out.pixel(x, y).unwrap();
                assert!(p[0] > 200, "({x}, {y}) に下の文字が透けている: {p:?}");
            }
        }
    }

    /// **goo も描く。** 画面外の描画器には goo の描画器が無く、黙って消えていた。
    #[test]
    fn goo_lands_in_the_image() {
        gpu_or_skip!();
        let view = div().w(Px(200.0)).h(Px(100.0)).child(
            sabitori_core::element::goo(
                sabitori_core::Rect::new(10.0, 10.0, 60.0, 30.0),
                sabitori_core::Rect::new(10.0, 50.0, 120.0, 40.0),
            )
            .pos(0.0, 0.0)
            .goo_radii(8.0, 8.0)
            .goo_smooth(16.0)
            .goo_color(Color::from_hex("#ff0000")),
        );
        let out = render(&view, Sheet::px(200.0, 100.0)).expect("描けなかった");
        let inside = out.pixel(70, 70).unwrap();
        assert!(inside[0] > 200 && inside[1] < 60, "goo が出ていない: {inside:?}");
    }

    /// **画面外でも検索のハイライトとリンクの下線を描く。** 以前は主窓だけが敷いて
    /// いたので、帳票や reel では `.highlight(..)` / `.link_ranges(..)` が黙って消えた。
    #[test]
    fn highlights_and_link_underlines_land_in_the_image() {
        gpu_or_skip!();
        use sabitori_core::element::{HighlightSpec, LinkRange};
        let s = "WWWW WWWW";
        let view = div().w(Px(300.0)).h(Px(80.0)).child(
            text(s)
                .font_size(32.0)
                .color(Color::BLACK)
                .no_select()
                .highlight(HighlightSpec {
                    ranges: vec![(0, 4)],
                    color: Color::from_hex("#ffd400"),
                    ..Default::default()
                })
                .link_ranges(vec![LinkRange {
                    start: 5,
                    end: 9,
                    id: "l".into(),
                    tooltip: None,
                    color: Color::from_hex("#0000ff"),
                }]),
        );
        let out = render(&view, Sheet::px(300.0, 80.0)).expect("描けなかった");

        let yellow = (0..out.height)
            .flat_map(|y| (0..60).map(move |x| (x, y)))
            .any(|(x, y)| {
                let p = out.pixel(x, y).unwrap();
                p[0] > 200 && p[1] > 170 && p[2] < 80
            });
        assert!(yellow, "ハイライトが出ていない");
        // 下線は 1.5px で縁がぼけるので、「はっきり青い」画素があるかで見る。
        let blue = (0..out.height)
            .flat_map(|y| (out.width / 2..out.width).map(move |x| (x, y)))
            .any(|(x, y)| {
                let p = out.pixel(x, y).unwrap();
                p[2] as i32 - p[0] as i32 > 80
            });
        assert!(blue, "リンクの下線が出ていない");
    }

    /// **地の色は既定で白。** 透明のまま印刷に回すと紙が黒くなる。
    #[test]
    fn the_default_background_is_white() {
        gpu_or_skip!();
        let out = render(&div().w(Px(64.0)).h(Px(64.0)), Sheet::px(64.0, 64.0)).unwrap();
        assert_eq!(out.pixel(32, 32).unwrap(), [255, 255, 255, 255]);

        let out = render(
            &div().w(Px(64.0)).h(Px(64.0)),
            Sheet::px(64.0, 64.0).background(Color::TRANSPARENT),
        )
        .unwrap();
        assert_eq!(out.pixel(32, 32).unwrap()[3], 0, "透過を頼んだのに塗られている");
    }

    /// **幅が 64px の倍数でなくてもずれない** (読み戻しの行揃え)。
    #[test]
    fn an_odd_width_reads_back_without_skew() {
        gpu_or_skip!();
        // 左半分だけ黒。幅 101px は 256 バイト境界に乗らない。
        let view = div()
            .w(Px(101.0))
            .h(Px(20.0))
            .flex_row()
            .child(div().w(Px(50.0)).h(Px(20.0)).bg(Color::BLACK));
        let out = render(&view, Sheet::px(101.0, 20.0)).unwrap();

        for y in [3u32, 10, 16] {
            let left = out.pixel(10, y).unwrap();
            let right = out.pixel(90, y).unwrap();
            assert!(left[0] < 40, "{y} 行目の左が黒くない: {left:?}");
            assert!(right[0] > 200, "{y} 行目の右が白くない: {right:?}");
        }
    }

    /// 文字が出ること (実フォントで測って組んだ結果が画になる)。
    #[test]
    fn text_actually_paints() {
        gpu_or_skip!();
        let view = div()
            .w(Px(200.0))
            .h(Px(60.0))
            .p(Px(10.0))
            .child(text("請求書").font_size(24.0).color(Color::BLACK));
        let out = render(&view, Sheet::px(200.0, 60.0)).unwrap();

        let dark = (0..out.height)
            .flat_map(|y| (0..out.width).map(move |x| (x, y)))
            .filter(|&(x, y)| out.pixel(x, y).is_some_and(|p| p[0] < 128))
            .count();
        assert!(dark > 50, "文字が 1 画素も出ていない (暗い画素 {dark})");
    }

    /// **文字ごとに色が変わること** ([#78](https://github.com/Mutafika/sabitori/issues/78))。
    ///
    /// 1 要素のまま左半分が赤、右半分が青になる。ずれていたら「格子の色が
    /// 1 文字ずつずれる」形で出るので、実際の画素で見る。
    #[test]
    fn color_spans_paint_different_glyphs_differently() {
        gpu_or_skip!();
        // 等幅で 2 文字。前半 (1 バイト) を赤、後半を青に。
        let view = div().w(Px(120.0)).h(Px(40.0)).p(Px(4.0)).child(
            text("AB")
                .font_size(28.0)
                .mono()
                .color(Color::from_hex("#0000ff"))
                .color_spans([(0..1, Color::from_hex("#ff0000"))]),
        );
        let out = render(&view, Sheet::px(120.0, 40.0)).unwrap();

        // 画素を色ごとに数える (どこに出るかは書体次第なので、数で見る)。
        let mut red = 0;
        let mut blue = 0;
        for y in 0..out.height {
            for x in 0..out.width {
                let p = out.pixel(x, y).unwrap();
                if p[0] > 150 && p[2] < 100 {
                    red += 1;
                }
                if p[2] > 150 && p[0] < 100 {
                    blue += 1;
                }
            }
        }
        assert!(red > 10, "赤い文字が出ていない (赤 {red} 画素)");
        assert!(blue > 10, "青い文字が出ていない (青 {blue} 画素)");
    }

    /// PNG として保存できること。
    #[test]
    fn it_encodes_to_png() {
        gpu_or_skip!();
        let out = render(&div().w(Px(32.0)).h(Px(32.0)), Sheet::px(32.0, 32.0)).unwrap();
        let png = out.to_png().expect("符号化できない");
        assert_eq!(&png[1..4], b"PNG", "PNG の識別子が無い");
    }

    // -----------------------------------------------------------------
    // 半透明の合成。色は straight で渡し、rgb に alpha を掛けるのは
    // シェーダの 1 か所だけ。linear 0.5 は sRGB の 8bit で 188。
    // -----------------------------------------------------------------

    fn is_half(px: [u8; 4]) -> bool {
        px[..3].iter().all(|&c| (180..=196).contains(&c))
    }

    /// 回帰: 白 α0.5 を黒の上に置くと半分の明るさ。シェーダが自分の alpha を
    /// rgb に掛けていなかった頃は `1 + 0 × 0.5` で**真っ白** (255) になった。
    #[test]
    fn a_half_transparent_color_blends_to_half() {
        gpu_or_skip!();
        let view = div()
            .w(Px(64.0))
            .h(Px(64.0))
            .bg(Color::BLACK)
            .child(div().w(Px(64.0)).h(Px(64.0)).bg(Color::WHITE.with_alpha(0.5)));
        let out = render(&view, Sheet::px(64.0, 64.0)).unwrap();
        let px = out.pixel(32, 32).unwrap();
        assert!(is_half(px), "白 α0.5 on 黒が半分になっていない: {px:?}");
    }

    /// 回帰: `.opacity(0.5)` の黒い箱を白の上に置くと半分の明るさ。rgb と a の
    /// 両方に掛けたうえで a にもう一度掛けていた頃は a が 0.25 になり、白が
    /// 0.75 残って (225) 薄すぎた。
    #[test]
    fn opacity_fades_a_box_by_exactly_that_much() {
        gpu_or_skip!();
        let view = div()
            .w(Px(64.0))
            .h(Px(64.0))
            .bg(Color::WHITE)
            .child(div().w(Px(64.0)).h(Px(64.0)).bg(Color::BLACK).opacity(0.5));
        let out = render(&view, Sheet::px(64.0, 64.0)).unwrap();
        let px = out.pixel(32, 32).unwrap();
        assert!(is_half(px), "opacity 0.5 の黒 on 白が半分になっていない: {px:?}");
    }

    /// 半透明の色に opacity を重ねると、alpha が掛け算で効く (0.5 × 0.5)。
    #[test]
    fn opacity_multiplies_into_a_translucent_color() {
        gpu_or_skip!();
        let view = div()
            .w(Px(64.0))
            .h(Px(64.0))
            .bg(Color::BLACK)
            .child(
                div()
                    .w(Px(64.0))
                    .h(Px(64.0))
                    .bg(Color::WHITE.with_alpha(0.5))
                    .opacity(0.5),
            );
        let out = render(&view, Sheet::px(64.0, 64.0)).unwrap();
        let px = out.pixel(32, 32).unwrap();
        // linear 0.25 → sRGB 137
        assert!(
            px[..3].iter().all(|&c| (129..=145).contains(&c)),
            "0.5 × 0.5 になっていない: {px:?}"
        );
    }

    // -----------------------------------------------------------------
    // 等幅の文字の格子 (#102)
    // -----------------------------------------------------------------

    fn grid_of(cols: usize, marks: &[usize]) -> sabitori_core::CellGrid {
        use sabitori_core::{CellFlags, CellGrid, GridCell};
        let red = Color::from_hex("#ff0000");
        let mut g = CellGrid::new(cols, 1, Color::BLACK);
        for &c in marks {
            g.set(c, 0, GridCell { ch: 'X', fg: Color::BLACK, bg: Some(red), flags: CellFlags::NONE });
        }
        g
    }

    /// **字は行末まで格子に乗る。** `text()` の run はシェープした字送りで並ぶので
    /// セル幅と少しずつずれ、行末ほど背景から離れていた (mearie は 8 セルごとに
    /// 切って置き直していた)。格子は `col * cell_w` に置く。
    #[test]
    fn cell_grid_glyphs_stay_inside_their_cells_to_the_end_of_the_line() {
        gpu_or_skip!();
        // 字の既定の字送りと合わない幅 (8.4) にして、ずれが出る条件にする。
        let (cw, ch) = (8.4_f32, 18.0_f32);
        let marks = [0, 40, 79];
        let view = div().w(Px(700.0)).h(Px(40.0)).child(
            sabitori_core::cell_grid(std::sync::Arc::new(grid_of(80, &marks)), cw, ch).font_size(14.0),
        );
        let out = render(&view, Sheet::px(700.0, 40.0)).expect("描けなかった");
        let mut inked = std::collections::BTreeSet::new();
        for y in 0..18u32 {
            for x in 0..700u32 {
                let p = out.pixel(x, y).unwrap();
                if p[0] < 120 && p[1] < 120 {
                    // 字の墨。どのセルに落ちたか。
                    inked.insert((x as f32 / cw).floor() as usize);
                }
            }
        }
        assert_eq!(inked.into_iter().collect::<Vec<_>>(), marks.to_vec(), "字がセルの外に出ている");
        // 背景もその場所に。
        let red = out.pixel((79.5 * cw) as u32, 2).unwrap();
        assert!(red[0] > 200 && red[1] < 60, "行末の背景が無い: {red:?}");
    }

    fn text_renderer() -> Option<sabitori_text::TextRenderer> {
        let (device, _queue) = headless_device()?;
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let ui = sabitori_gpu::UiOverlayRenderer::new(&device, format);
        Some(sabitori_text::TextRenderer::new(&device, format, ui.globals_bind_group_layout()))
    }

    fn prep(
        tr: &mut sabitori_text::TextRenderer,
        g: &sabitori_core::CellGrid,
        x: f32,
        key: Option<u64>,
    ) -> Vec<sabitori_text::GlyphInstance> {
        tr.prepare_cell_grid(g, 0..g.rows, x, 0.0, 8.0, 18.0, 14.0, 1.0, None, key)
    }

    /// **セルより広い字形は、隣の字に重なるならセルの中に縮めて置く。** 端末は `⌘` を
    /// 1 セルと数えるが、全角幅の字形を持つ字体があり、そのまま置くと隣の字に重なって
    /// いた。縮めるときは縦も同じ割合にして、上下の中央に置く (横だけ縮めると `①` が
    /// 縦長の楕円に潰れて読めない)。次のセルが空いていれば重なる字が無いので、2 セル
    /// まで縮めずに描く。全角のセル (`WIDE`) の字も 2 セルぶん使える。
    #[test]
    fn glyphs_wider_than_their_cell_are_squeezed_into_it() {
        gpu_or_skip!();
        use sabitori_core::{CellFlags, CellGrid, GridCell};
        let mut tr = text_renderer().unwrap();
        let ink = |gs: &[sabitori_text::GlyphInstance]| {
            let l = gs.iter().map(|g| g.position[0]).fold(f32::INFINITY, f32::min);
            let r = gs.iter().map(|g| g.position[0] + g.size[0]).fold(f32::NEG_INFINITY, f32::max);
            (l, r)
        };
        let cell = |ch| GridCell { ch, fg: Color::BLACK, bg: None, flags: CellFlags::NONE };
        let mut g = CellGrid::new(4, 1, Color::BLACK);
        g.set(1, 0, cell('あ'));
        g.set(2, 0, cell('x'));
        // `x` の字形を除いて、`あ` だけの幅を見る (字形の真ん中で分ける)。
        let small: Vec<_> = prep(&mut tr, &g, 0.0, None).into_iter().filter(|g| g.position[0] + g.size[0] / 2.0 < 16.0).collect();
        // 字形の矩形はアンチエイリアスの余白で、字送りより左右に 1px ほど広い (どの字も同じ)。
        let (l, r) = ink(&small);
        assert!(l >= 7.0 - 0.01 && r <= 17.5, "1 セル (8..16) に収まっていない: {l}..{r}");
        // 次のセルが空いていれば、そこまではみ出して描く。
        let mut open = CellGrid::new(4, 1, Color::BLACK);
        open.set(1, 0, cell('あ'));
        let full = prep(&mut tr, &open, 0.0, None);
        let (l, r) = ink(&full);
        assert!(l >= 8.0 - 0.01 && r - l > 9.0 && r <= 24.5, "空いた隣のセルまで使っていない: {l}..{r}");
        // 縮めた字は形を保ったまま小さくなり、上下の中央に残る。等倍では矩形が画素に
        // 丸まり、8px ほどの字だと 1px で縦横比が 1 割以上ぶれるので、4 倍で測る。
        let shape = |gs: &[sabitori_text::GlyphInstance]| {
            let (l, r) = ink(gs);
            let t = gs.iter().map(|g| g.position[1]).fold(f32::INFINITY, f32::min);
            let b = gs.iter().map(|g| g.position[1] + g.size[1]).fold(f32::NEG_INFINITY, f32::max);
            ((r - l) / (b - t), b - t, (t + b) / 2.0)
        };
        tr.set_scale_factor(4.0);
        let small: Vec<_> = prep(&mut tr, &g, 0.0, None).into_iter().filter(|g| g.position[0] + g.size[0] / 2.0 < 16.0).collect();
        let full = prep(&mut tr, &open, 0.0, None);
        tr.set_scale_factor(1.0);
        let ((aspect_s, h_s, mid_s), (aspect_f, h_f, mid_f)) = (shape(&small), shape(&full));
        assert!(h_s < h_f * 0.8, "縦が縮んでいない: {h_s} (元は {h_f})");
        assert!((aspect_s - aspect_f).abs() < aspect_f * 0.25, "形が変わっている: 縦横比 {aspect_s} (元は {aspect_f})");
        assert!((mid_s - mid_f).abs() < 1.5, "上下の中央から外れている: {mid_s} (元は {mid_f})");
        // 右端の列には次のセルが無い。
        let mut edge = CellGrid::new(4, 1, Color::BLACK);
        edge.set(3, 0, cell('あ'));
        let (l, r) = ink(&prep(&mut tr, &edge, 0.0, None));
        assert!(l >= 23.0 - 0.01 && r <= 33.5, "右端のセル (24..32) に収まっていない: {l}..{r}");
        let mut wide = CellGrid::new(4, 1, Color::BLACK);
        wide.set(1, 0, GridCell { ch: 'あ', fg: Color::BLACK, bg: None, flags: CellFlags::WIDE });
        wide.set(2, 0, GridCell { ch: ' ', fg: Color::BLACK, bg: None, flags: CellFlags::WIDE_SPACER });
        let (l, r) = ink(&prep(&mut tr, &wide, 0.0, None));
        assert!(r - l > 9.0, "全角のセルなのに縮めている: {l}..{r}");
    }

    /// **字送りがセルに収まる字は縮めない。** 字形の矩形は左右に 1px ほどの余白を
    /// 持ち、`M` や `W` でも字送りより広い。矩形で決めると、字送りどおりの幅の
    /// 格子でもほぼ全部の字が横に縮んでいた。
    #[test]
    fn glyphs_that_fit_their_cell_by_advance_are_left_alone() {
        gpu_or_skip!();
        use sabitori_core::{CellFlags, CellGrid};
        let mut tr = text_renderer().unwrap();
        let mono = |tr: &mut sabitori_text::TextRenderer, s: &str| {
            tr.measure_text(s, 14.0, false, true, None, None, None, Default::default()).size.width
        };
        // 実際の端末と同じく、セル幅は字送りを測って決める
        let cell_w = mono(&mut tr, "MMMMMMMMMM") / 10.0;
        for ch in "MWXm_".chars() {
            let mut g = CellGrid::new(2, 1, Color::BLACK);
            g.put_str(0, 0, &ch.to_string(), Color::BLACK, None, CellFlags::NONE);
            let at = |tr: &mut sabitori_text::TextRenderer, w: f32| {
                tr.prepare_cell_grid(&g, 0..1, 0.0, 0.0, w, 18.0, 14.0, 1.0, None, None)
                    .iter()
                    .map(|g| g.size[0])
                    .sum::<f32>()
            };
            let (fitted, free) = (at(&mut tr, cell_w), at(&mut tr, 1000.0));
            assert!(free > cell_w, "前提: `{ch}` の矩形は字送り ({cell_w}) より広い ({free})");
            assert_eq!(fitted, free, "`{ch}` は字送りがセルに収まるのに縮めている");
        }
    }

    /// **中身が前と同じ行は組み直さない。** 位置だけ変わっても (格子ごと動かす)
    /// 使い回す。
    #[test]
    fn unchanged_rows_reuse_last_frames_glyphs() {
        gpu_or_skip!();
        let mut tr = text_renderer().unwrap();
        let g = grid_of(10, &[1, 2]);
        let first = prep(&mut tr, &g, 0.0, Some(7));
        assert_eq!((first.len(), tr.grid_rows_built()), (2, 1));
        let moved = prep(&mut tr, &g, 100.0, Some(7));
        assert_eq!(tr.grid_rows_built(), 1, "組み直している");
        assert_eq!(moved[0].position[0], first[0].position[0] + 100.0);
        // 鍵が無ければ毎回組む。
        prep(&mut tr, &g, 0.0, None);
        assert_eq!(tr.grid_rows_built(), 2);
    }

    /// **知らせなくても、中身が変われば組み直す。** 毎フレーム格子を作り直す
    /// アプリ (ログビューア) や、同じ要素に別の端末の格子を渡すタブ切替で、
    /// 前の字が残らない。版番号 (書き込み回数) で見ていたころは、"abc" の次に
    /// "xy " を書いた格子が同じ版 3 になり、"abc" のまま描かれていた。
    #[test]
    fn a_different_grid_under_the_same_key_is_redrawn() {
        gpu_or_skip!();
        use sabitori_core::{CellFlags, CellGrid};
        let mut tr = text_renderer().unwrap();
        let mut a = CellGrid::new(3, 1, Color::BLACK);
        a.put_str(0, 0, "abc", Color::BLACK, None, CellFlags::NONE);
        let mut b = CellGrid::new(3, 1, Color::BLACK);
        b.put_str(0, 0, "xy ", Color::BLACK, None, CellFlags::NONE);
        assert_eq!(prep(&mut tr, &a, 0.0, Some(1)).len(), 3);
        assert_eq!(prep(&mut tr, &b, 0.0, Some(1)).len(), 2);
        // 直接書き換えても。
        b.cells[2].ch = 'z';
        assert_eq!(prep(&mut tr, &b, 0.0, Some(1)).len(), 3);
    }

    /// 描くのは渡した範囲 (見えている行) だけ。
    #[test]
    fn only_the_visible_rows_are_prepared() {
        gpu_or_skip!();
        use sabitori_core::{CellFlags, CellGrid};
        let mut tr = text_renderer().unwrap();
        let mut g = CellGrid::new(4, 1000, Color::BLACK);
        for r in 0..1000 {
            g.put_str(0, r, "ab", Color::BLACK, None, CellFlags::NONE);
        }
        let out = tr.prepare_cell_grid(&g, 10..12, 0.0, 0.0, 8.0, 18.0, 14.0, 1.0, None, Some(3));
        assert_eq!(out.len(), 4);
        assert_eq!(tr.grid_rows_built(), 2);
    }

    /// 字の大きさ・セルの寸法・不透明度が変われば、版が同じでも組み直す。
    #[test]
    fn changing_the_metrics_rebuilds_the_row() {
        gpu_or_skip!();
        let mut tr = text_renderer().unwrap();
        let g = grid_of(10, &[3]);
        // どちらも 14px の字送り (~8.7) より広いセルにする。狭いと字が縮められて
        // (`glyphs_wider_than_their_cell_are_squeezed_into_it`)、位置の差が寸法の差だけでなくなる。
        let a = tr.prepare_cell_grid(&g, 0..1, 0.0, 0.0, 10.0, 18.0, 14.0, 1.0, None, Some(1));
        let b = tr.prepare_cell_grid(&g, 0..1, 0.0, 0.0, 12.0, 18.0, 14.0, 1.0, None, Some(1));
        assert!((b[0].position[0] - a[0].position[0] - 6.0).abs() < 0.01, "3 列目 × 2px");
        let c = tr.prepare_cell_grid(&g, 0..1, 0.0, 0.0, 12.0, 18.0, 14.0, 0.5, None, Some(1));
        assert!((c[0].color[3] - 0.5).abs() < 0.01);
    }

    /// **字形は物理画素の上に置く** ([#103](https://github.com/Mutafika/sabitori/issues/103))。
    /// セル幅は端数を持つ (Hack 13px で ~7.83) ので、`col * cell_w` をそのまま使うと
    /// 画素の途中に置かれ、線形補間で読まれた字がにじんでいた。行を使い回す経路でも
    /// 同じく揃う。
    #[test]
    fn cell_grid_glyphs_land_on_whole_device_pixels() {
        gpu_or_skip!();
        use sabitori_core::{CellFlags, CellGrid};
        let mut tr = text_renderer().unwrap();
        for scale in [1.0_f32, 2.0, 1.25] {
            tr.set_scale_factor(scale);
            let mut g = CellGrid::new(80, 3, Color::BLACK);
            for r in 0..3 {
                g.put_str(0, r, &"日本語abc".repeat(12), Color::BLACK, None, CellFlags::NONE);
            }
            for pass in ["組む", "使い回す"] {
                let out = tr.prepare_cell_grid(&g, 0..3, 10.3, 5.7, 7.83, 18.2, 13.0, 1.0, None, Some(9));
                assert!(!out.is_empty());
                for gl in &out {
                    for v in gl.position {
                        let px = v * scale;
                        assert!((px - px.round()).abs() < 1e-3, "{pass} (倍率 {scale}): 画素の途中 {px}");
                    }
                }
            }
            // 丸めても積み重ならない: 同じ字を並べると、どの字も 1 つ目から列の数 × セル幅
            // だけ離れたまま (字ごとに丸めるので 1 画素まで)。同じ字どうしで比べるのは、
            // 字の矩形がセルの左へ出る量が字体で違うため — 行末の字を絶対位置で見ていた時は、
            // CI の字体が替わって矩形が 1.2px 左へ出ただけで落ちた。
            let mut same = CellGrid::new(80, 1, Color::BLACK);
            same.put_str(0, 0, &"c".repeat(72), Color::BLACK, None, CellFlags::NONE);
            for pass in ["組む", "使い回す"] {
                let out = tr.prepare_cell_grid(&same, 0..1, 10.3, 5.7, 7.83, 18.2, 13.0, 1.0, None, Some(10));
                let mut xs: Vec<f32> = out.iter().map(|gl| gl.position[0]).collect();
                xs.sort_by(f32::total_cmp);
                assert_eq!(xs.len(), 72, "{pass}");
                for (i, x) in xs.iter().enumerate() {
                    let drift = (x - xs[0]) - i as f32 * 7.83;
                    assert!(drift.abs() <= 1.0 / scale + 1e-3, "{pass} (倍率 {scale}): {i} 列目が {drift} ずれる");
                }
            }
        }
    }

    /// 角度 0 (左 → 右) の線形グラデーションも描く。以前は 0 が「無し」の印だったので、
    /// `.gradient(a, b, 0.0)` は黙って単色になった。
    #[test]
    fn a_left_to_right_gradient_is_a_gradient() {
        gpu_or_skip!();
        let view = div().w(Px(100.0)).h(Px(20.0)).gradient(Color::BLACK, Color::WHITE, 0.0);
        let out = render(&view, Sheet::px(100.0, 20.0)).expect("描けなかった");
        let (l, r) = (out.pixel(5, 10).unwrap()[0], out.pixel(94, 10).unwrap()[0]);
        // 色は線形の光で混ざるので、端から 5% の所でも sRGB では 60 台まで上がる。
        assert!(l < 100 && r > 200, "左右で色が変わっていない (左 {l}, 右 {r})");
    }

    /// 放射グラデーションは中心が `inner`、角が `outer`。中心をずらせば明るい所も動く。
    #[test]
    fn radial_gradient_is_bright_at_its_center() {
        gpu_or_skip!();
        let at = |cx: f32| {
            let view = div().w(Px(100.0)).h(Px(100.0)).radial_gradient_at(Color::WHITE, Color::BLACK, cx, 0.5);
            render(&view, Sheet::px(100.0, 100.0)).expect("描けなかった")
        };
        let mid = at(0.5);
        let (c, corner, edge) = (mid.pixel(50, 50).unwrap()[0], mid.pixel(1, 1).unwrap()[0], mid.pixel(1, 50).unwrap()[0]);
        assert!(c > 230, "中心が明るくない: {c}");
        assert!(corner < 70, "角が暗くない: {corner}");
        // 円なので、辺の真ん中は角より中心に近く、明るい。
        assert!(edge > corner + 30, "辺の真ん中と角が同じ (辺 {edge}, 角 {corner})");
        // 横長の箱でも円のまま: 上辺の真ん中は中心から近いので明るく、左辺の真ん中は暗い。
        // 箱の縦横比で楕円に伸ばすと、どちらも同じくらいの暗さになる。
        let wide = div().w(Px(200.0)).h(Px(50.0)).radial_gradient(Color::WHITE, Color::BLACK);
        let wide = render(&wide, Sheet::px(200.0, 50.0)).expect("描けなかった");
        let (top, side) = (wide.pixel(100, 1).unwrap()[0], wide.pixel(1, 25).unwrap()[0]);
        assert!(top > side + 80, "円になっていない (上辺 {top}, 左辺 {side})");
        let left = at(0.1);
        assert!(left.pixel(10, 50).unwrap()[0] > left.pixel(90, 50).unwrap()[0] + 100, "中心が動いていない");
    }

    /// 粒子のノイズは平らな塗りに画素ごとの揺れを足す。種が同じなら同じ模様、違えば別の模様。
    #[test]
    fn grain_speckles_a_flat_fill() {
        gpu_or_skip!();
        let gray = Color::from_hex("#808080");
        let shot = |grain: f32, seed: u32| {
            let view = div().w(Px(64.0)).h(Px(64.0)).bg(gray).grain(grain).grain_seed(seed);
            let out = render(&view, Sheet::px(64.0, 64.0)).expect("描けなかった");
            // 縁の 1px は角を滑らかにする分だけ薄いので、内側だけを見る。
            (4..60).flat_map(|y| (4..60).map(move |x| (x, y))).map(|(x, y)| out.pixel(x, y).unwrap()[0]).collect::<Vec<_>>()
        };
        let flat = shot(0.0, 0);
        assert!(flat.iter().all(|&v| v == flat[0]), "ノイズ無しで揺れている");
        let a = shot(0.1, 1);
        let spread = a.iter().max().unwrap() - a.iter().min().unwrap();
        assert!(spread > 20, "揺れていない (幅 {spread})");
        assert_eq!(a, shot(0.1, 1), "同じ種で模様が変わった");
        assert_ne!(a, shot(0.1, 2), "種を変えても同じ模様");
    }

    /// 粒子は暗い所も明るい所も同じくらいに見える。線形の光に足すと、暗い所ばかり
    /// ざらつき、明るい所では消える。
    #[test]
    fn grain_reads_the_same_in_shadows_and_highlights() {
        gpu_or_skip!();
        let spread = |hex: &str| {
            let view = div().w(Px(64.0)).h(Px(64.0)).bg(Color::from_hex(hex)).grain(0.08).grain_seed(7);
            let out = render(&view, Sheet::px(64.0, 64.0)).expect("描けなかった");
            let v: Vec<u8> = (4..60).flat_map(|y| (4..60).map(move |x| (x, y))).map(|(x, y)| out.pixel(x, y).unwrap()[1]).collect();
            (v.iter().max().unwrap() - v.iter().min().unwrap()) as f32
        };
        let (dark, light) = (spread("#202020"), spread("#d0d0d0"));
        assert!(dark > 0.0 && light > 0.0, "揺れていない (暗 {dark}, 明 {light})");
        assert!(dark / light < 2.0 && light / dark < 2.0, "暗い所と明るい所で揺れ幅が違いすぎる (暗 {dark}, 明 {light})");
    }


    fn is_red(p: [u8; 4]) -> bool {
        p[0] > 200 && p[1] < 60 && p[2] < 60
    }
    fn is_blue(p: [u8; 4]) -> bool {
        p[2] > 200 && p[0] < 60 && p[1] < 60
    }

    /// 左が赤・右が青の箱。
    fn halves() -> Element {
        div()
            .w(Px(100.0))
            .h(Px(100.0))
            .flex_row()
            .child(div().w(Px(50.0)).h(Px(100.0)).bg(Color::from_hex("#ff0000")))
            .child(div().w(Px(50.0)).h(Px(100.0)).bg(Color::from_hex("#0000ff")))
    }

    fn centered(child: Element) -> Element {
        div().w(Px(200.0)).h(Px(200.0)).bg(Color::WHITE).items_center().justify_center().child(child)
    }

    /// `.rotate(..)` は子ごと回す。時計回りに 90° なら、左の赤が上に、右の青が下に来る。
    #[test]
    fn rotate_turns_the_children_too() {
        gpu_or_skip!();
        let out = render(&centered(halves().rotate(std::f32::consts::FRAC_PI_2)), Sheet::px(200.0, 200.0))
            .expect("描けなかった");
        assert!(is_red(out.pixel(100, 65).unwrap()), "上が赤でない: {:?}", out.pixel(100, 65));
        assert!(is_blue(out.pixel(100, 135).unwrap()), "下が青でない: {:?}", out.pixel(100, 135));
    }

    /// 入れ子で回すと角は足される。90° の中で 90° 回すと 180° で、左右が入れ替わる。
    #[test]
    fn nested_rotations_add_up() {
        gpu_or_skip!();
        let q = std::f32::consts::FRAC_PI_2;
        let out = render(&centered(div().rotate(q).child(halves().rotate(q))), Sheet::px(200.0, 200.0))
            .expect("描けなかった");
        assert!(is_blue(out.pixel(65, 100).unwrap()), "左が青でない: {:?}", out.pixel(65, 100));
        assert!(is_red(out.pixel(135, 100).unwrap()), "右が赤でない: {:?}", out.pixel(135, 100));
    }

    /// 回す要素の中の切り抜きは、回した後の箱の形で効く。横長の箱 (100×40) に
    /// はみ出す赤を入れて 90° 回すと、赤は縦長の箱の中にだけ出る。
    #[test]
    fn clipping_inside_a_rotated_box_turns_with_it() {
        gpu_or_skip!();
        let boxed = div()
            .w(Px(100.0))
            .h(Px(40.0))
            .overflow_hidden()
            .child(div().w(Px(300.0)).h(Px(40.0)).bg(Color::from_hex("#ff0000")))
            .rotate(std::f32::consts::FRAC_PI_2);
        let view = div().w(Px(300.0)).h(Px(300.0)).bg(Color::WHITE).items_center().justify_center().child(boxed);
        let out = render(&view, Sheet::px(300.0, 300.0)).expect("描けなかった");
        assert!(is_red(out.pixel(150, 110).unwrap()), "回した箱の中が赤でない");
        assert!(!is_red(out.pixel(110, 150).unwrap()), "回す前の箱の位置に赤が残っている");
        assert!(!is_red(out.pixel(150, 240).unwrap()), "はみ出しが切られていない");
    }

    /// 外の切り抜きは回した絵に掛かる。切る入れ物の中で 45° 回した正方形の角は、
    /// 入れ物の外に出ない。
    #[test]
    fn an_outer_clip_cuts_the_rotated_picture() {
        gpu_or_skip!();
        let view = div().w(Px(200.0)).h(Px(200.0)).bg(Color::WHITE).child(
            div().w(Px(100.0)).h(Px(100.0)).overflow_hidden().child(
                div().w(Px(100.0)).h(Px(100.0)).bg(Color::from_hex("#ff0000")).rotate(std::f32::consts::FRAC_PI_4),
            ),
        );
        let out = render(&view, Sheet::px(200.0, 200.0)).expect("描けなかった");
        assert!(is_red(out.pixel(50, 50).unwrap()), "真ん中が赤でない");
        // 回した正方形の下の角は y ≈ 120 まで届くが、入れ物は 100 で切る。
        assert!(!is_red(out.pixel(50, 110).unwrap()), "入れ物の外に角が出ている");
    }

    /// 回す要素の中の文字にも、検索のハイライトが文字の下に敷かれる (文字の下に敷く
    /// 矩形は、グループの中の並びに差し込む)。
    #[test]
    fn highlights_inside_a_rotated_box_are_drawn() {
        gpu_or_skip!();
        use sabitori_core::element::HighlightSpec;
        let view = div().w(Px(300.0)).h(Px(300.0)).bg(Color::WHITE).items_center().justify_center().child(
            div().rotate(0.3).child(
                text("WWWW WWWW").font_size(32.0).color(Color::BLACK).no_select().highlight(HighlightSpec {
                    ranges: vec![(0, 4)],
                    color: Color::from_hex("#ffd400"),
                    ..Default::default()
                }),
            ),
        );
        let out = render(&view, Sheet::px(300.0, 300.0)).expect("描けなかった");
        let yellow = (0..out.height).flat_map(|y| (0..out.width).map(move |x| (x, y))).any(|(x, y)| {
            let p = out.pixel(x, y).unwrap();
            p[0] > 200 && p[1] > 170 && p[2] < 80
        });
        assert!(yellow, "ハイライトが出ていない");
    }


    /// 白地の左半分に黒い箱。`blur` を掛けると縁がにじむ。
    fn edge(blur: f32) -> Element {
        div()
            .w(Px(200.0))
            .h(Px(100.0))
            .bg(Color::WHITE)
            .child(div().w(Px(100.0)).h(Px(100.0)).bg(Color::BLACK).blur(blur))
    }

    /// `.blur(..)` は縁をにじませる。箱の外 (右) が暗くなり、内 (左) が明るくなる。
    #[test]
    fn blur_softens_the_edge() {
        gpu_or_skip!();
        let sharp = render(&edge(0.0), Sheet::px(200.0, 100.0)).expect("描けなかった");
        let soft = render(&edge(8.0), Sheet::px(200.0, 100.0)).expect("描けなかった");
        let g = |o: &Rendered, x: u32| o.pixel(x, 50).unwrap()[0];
        // 色は線形の光で混ざるので、縁から 0.5σ 外 (黒が 3 割) でも sRGB では 220 前後。
        assert_eq!(g(&sharp, 104), 255, "ぼかし無しで外が白くない");
        assert!(g(&soft, 104) < 235, "外ににじんでいない: {}", g(&soft, 104));
        assert!(g(&soft, 92) > 20, "内が明るくなっていない: {}", g(&soft, 92));
        // 遠い所は元のまま。
        assert!(g(&soft, 180) > 250 && g(&soft, 20) < 5, "遠くまでぼけている");
    }

    /// ぼかしの幅は論理 px。2 倍の解像度で描いても、同じ論理位置は同じ明るさになる。
    #[test]
    fn blur_width_is_in_logical_px() {
        gpu_or_skip!();
        let one = render(&edge(8.0), Sheet::px(200.0, 100.0)).expect("描けなかった");
        let two = render(&edge(8.0), Sheet::px(200.0, 100.0).dpi(192.0)).expect("描けなかった");
        // 縁から 4px 内側 (0.5σ) で比べる。倍率を掛け忘れると 2 倍では幅が半分 (1σ) に
        // なり、ここは 40 ほど暗くなる。
        let a = one.pixel(96, 50).unwrap()[0] as i32;
        let b = two.pixel(192, 100).unwrap()[0] as i32;
        assert!((a - b).abs() < 15, "倍率で幅が変わった (1 倍 {a}, 2 倍 {b})");
    }

    /// 色の付いた物をぼかしても、透明な所との境目が黒ずまない (前乗算のまま混ぜる)。
    #[test]
    fn blurred_color_does_not_darken_at_the_rim() {
        gpu_or_skip!();
        let view = div()
            .w(Px(200.0))
            .h(Px(100.0))
            .bg(Color::WHITE)
            .child(div().w(Px(100.0)).h(Px(100.0)).bg(Color::from_hex("#ff0000")).blur(8.0));
        let out = render(&view, Sheet::px(200.0, 100.0)).expect("描けなかった");
        for x in 95..115 {
            let p = out.pixel(x, 50).unwrap();
            assert!(p[0] > 240, "x={x} の縁が黒ずんでいる: {p:?}");
        }
    }


    /// **隙間なく並べた四角の継ぎ目に地が透けない** (#163)。縁が画素の境目に乗って
    /// いれば、縁の内側の画素は塗り切る。以前は縁を 0.75px ぼかしていたので、境目の
    /// 両側の画素が 9 割ほどしか塗られず、白い地が細い線になって透けていた。倍率 2 でも同じ。
    #[test]
    fn abutting_boxes_leave_no_seam() {
        gpu_or_skip!();
        for dpi in [96.0, 192.0] {
            let black = || div().bg(Color::BLACK);
            let view = div().w(Px(100.0)).h(Px(60.0)).bg(Color::WHITE).children([
                black().pos(20.0, 10.0).w(Px(30.0)).h(Px(20.0)),
                black().pos(50.0, 10.0).w(Px(30.0)).h(Px(20.0)),
                black().pos(20.0, 30.0).w(Px(60.0)).h(Px(20.0)),
            ]);
            let out = render(&view, Sheet::px(100.0, 60.0).dpi(dpi)).expect("描けなかった");
            let s = (dpi / 96.0) as u32;
            // 左右の継ぎ目 (x = 50) と上下の継ぎ目 (y = 30) の両側、外周の縁のすぐ内側。
            let inside = [
                (50 * s - 1, 20 * s),
                (50 * s, 20 * s),
                (35 * s, 30 * s - 1),
                (35 * s, 30 * s),
                (20 * s, 20 * s),
                (80 * s - 1, 40 * s),
            ];
            for (x, y) in inside {
                let p = out.pixel(x, y).unwrap();
                assert!(p[0] < 4, "倍率 {s}: ({x}, {y}) に地が透けている: {p:?}");
            }
            // 縁のすぐ外側は白のまま (ぼかしが外へはみ出さない)。
            let p = out.pixel(20 * s - 1, 20 * s).unwrap();
            assert!(p[0] > 250, "倍率 {s}: 縁の外側が塗られている: {p:?}");
        }
    }

    /// 角を丸めた画像も、まっすぐな辺は塗り切る (#163 と同じ縁の計算)。
    #[test]
    fn rounded_images_side_by_side_leave_no_seam() {
        gpu_or_skip!();
        let red = sabitori_core::element::ImageData::new([255u8, 0, 0, 255].repeat(16), 4, 4);
        let view = div().w(Px(100.0)).h(Px(60.0)).bg(Color::WHITE).children([
            sabitori_core::element::image("a", red.clone()).pos(20.0, 10.0).w(Px(30.0)).h(Px(40.0)).rounded_px(6.0),
            sabitori_core::element::image("b", red).pos(50.0, 10.0).w(Px(30.0)).h(Px(40.0)).rounded_px(6.0),
        ]);
        let out = render(&view, Sheet::px(100.0, 60.0)).expect("描けなかった");
        for x in [49, 50] {
            let p = out.pixel(x, 30).unwrap();
            assert!(p[1] < 4 && p[2] < 4, "({x}, 30) に地が透けている: {p:?}");
        }
        // 前提: 角は丸めてある (角の画素は地の白)。
        assert!(out.pixel(20, 10).unwrap()[1] > 200, "角が丸まっていない");
    }

    /// `.mask(..)` は、マスクの不透明な所だけを見せる。丸いマスクなら角は消え、
    /// マスクそのもの (緑) はどこにも描かれない。
    #[test]
    fn mask_shows_only_where_the_mask_is_opaque() {
        gpu_or_skip!();
        let circle = div().w(Px(100.0)).h(Px(100.0)).rounded_px(50.0).bg(Color::from_hex("#00ff00"));
        let view = div()
            .w(Px(100.0))
            .h(Px(100.0))
            .bg(Color::WHITE)
            .child(div().w(Px(100.0)).h(Px(100.0)).bg(Color::from_hex("#ff0000")).mask(circle));
        let out = render(&view, Sheet::px(100.0, 100.0)).expect("描けなかった");
        assert!(is_red(out.pixel(50, 50).unwrap()), "真ん中が赤でない");
        assert_eq!(out.pixel(4, 4).unwrap()[..3], [255, 255, 255], "角が消えていない");
        let green = (0..100).flat_map(|y| (0..100).map(move |x| (x, y))).any(|(x, y)| {
            let p = out.pixel(x, y).unwrap();
            p[1] > 100 && p[0] < 100
        });
        assert!(!green, "マスクそのものが描かれている");
    }

    /// マスクの不透明度は途中の値も効く。左が透明・右が不透明のグラデーションなら、
    /// 左は地の白、右は赤。
    #[test]
    fn a_gradient_mask_fades_the_content() {
        gpu_or_skip!();
        let fade = div().w(Px(100.0)).h(Px(20.0)).gradient(Color::TRANSPARENT, Color::BLACK, 0.0);
        let view = div()
            .w(Px(100.0))
            .h(Px(20.0))
            .bg(Color::WHITE)
            .child(div().w(Px(100.0)).h(Px(20.0)).bg(Color::from_hex("#ff0000")).mask(fade));
        let out = render(&view, Sheet::px(100.0, 20.0)).expect("描けなかった");
        let (l, r) = (out.pixel(2, 10).unwrap(), out.pixel(97, 10).unwrap());
        assert!(l[1] > 230, "左が白くない: {l:?}");
        assert!(r[1] < 60 && r[0] > 230, "右が赤くない: {r:?}");
    }

    /// 重ね方。灰色 (#808080) の地に同じ灰色を重ねると、ふつうは同じ灰色、足すと
    /// 明るく、スクリーンも明るく、掛けると暗くなる (色は線形の光で混ぜる)。
    #[test]
    fn blend_modes_mix_with_what_is_below() {
        gpu_or_skip!();
        use sabitori_core::BlendMode;
        let shot = |mode: BlendMode| {
            let gray = Color::from_hex("#808080");
            let view = div().w(Px(40.0)).h(Px(40.0)).bg(gray).child(div().w(Px(40.0)).h(Px(40.0)).bg(gray).blend(mode));
            render(&view, Sheet::px(40.0, 40.0)).expect("描けなかった").pixel(20, 20).unwrap()[0] as i32
        };
        let normal = shot(BlendMode::Normal);
        let (add, screen, multiply) = (shot(BlendMode::Add), shot(BlendMode::Screen), shot(BlendMode::Multiply));
        assert!((normal - 128).abs() <= 2, "ふつう: {normal}");
        // 線形で 0.216 + 0.216 = 0.432 → 175、1 − (1 − 0.216)² = 0.385 → 166、0.216² = 0.047 → 61。
        assert!((add - 175).abs() <= 4, "足す: {add}");
        assert!((screen - 166).abs() <= 4, "スクリーン: {screen}");
        assert!((multiply - 61).abs() <= 4, "掛ける: {multiply}");
    }


    /// 黒い画素が囲む箱 (x0, y0, x1, y1)。`xs` の範囲だけを見る。
    fn ink_box(out: &Rendered, xs: std::ops::Range<u32>) -> Option<(u32, u32, u32, u32)> {
        let mut b: Option<(u32, u32, u32, u32)> = None;
        for y in 0..out.height {
            for x in xs.clone() {
                if out.pixel(x, y).unwrap()[0] < 128 {
                    b = Some(match b {
                        None => (x, y, x, y),
                        Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                    });
                }
            }
        }
        b
    }

    /// `.per_glyph(..)` は字ごとに動かす。2 字目だけ下へずらし、1 字目は消す。
    #[test]
    fn per_glyph_moves_each_character_on_its_own() {
        gpu_or_skip!();
        use sabitori_core::GlyphMotion;
        let shot = |moved: bool| {
            let t = text("MMMM").font_size(32.0).color(Color::BLACK);
            let t = if moved {
                t.per_glyph(|i, _| match i {
                    0 => GlyphMotion { opacity: 0.0, ..Default::default() },
                    1 => GlyphMotion { dy: 60.0, ..Default::default() },
                    _ => GlyphMotion::default(),
                })
            } else {
                t
            };
            render(&div().w(Px(300.0)).h(Px(120.0)).bg(Color::WHITE).child(t), Sheet::px(300.0, 120.0))
                .expect("描けなかった")
        };
        let still = shot(false);
        let moved = shot(true);
        let (x0, _, x1, y1) = ink_box(&still, 0..300).expect("文字が無い");
        let w = (x1 - x0) / 4;
        assert!(y1 < 50, "動かす前から下に字がある");
        // 2 字目の列だけが下に出る。
        let second = ink_box(&moved, x0 + w..x0 + 2 * w).expect("2 字目が無い");
        assert!(second.1 > 55, "2 字目が下がっていない: {second:?}");
        // 1 字目は消える。
        assert!(ink_box(&moved, x0..x0 + w - 2).is_none(), "1 字目が消えていない");
        // 3 字目は元のまま。
        assert_eq!(ink_box(&moved, x0 + 2 * w + 2..x0 + 3 * w - 2), ink_box(&still, x0 + 2 * w + 2..x0 + 3 * w - 2));
    }

    /// 字は自分の真ん中を中心に回る。縦長の「I」を 90° 回すと横長になり、真ん中は動かない。
    #[test]
    fn glyph_rotation_turns_each_character_about_its_center() {
        gpu_or_skip!();
        use sabitori_core::GlyphMotion;
        let shot = |r: f32| {
            let t = text("I").font_size(80.0).color(Color::BLACK).per_glyph(|_, _| GlyphMotion { rotation: r, ..Default::default() });
            render(&div().w(Px(200.0)).h(Px(200.0)).bg(Color::WHITE).p(Px(50.0)).child(t), Sheet::px(200.0, 200.0))
                .expect("描けなかった")
        };
        let (a, b) = (ink_box(&shot(0.0), 0..200).unwrap(), ink_box(&shot(std::f32::consts::FRAC_PI_2), 0..200).unwrap());
        let (aw, ah, bw, bh) = (a.2 - a.0, a.3 - a.1, b.2 - b.0, b.3 - b.1);
        assert!(ah > aw * 2 && bw > bh * 2, "縦長が横長にならない (前 {aw}×{ah}, 後 {bw}×{bh})");
        let c = |b: (u32, u32, u32, u32)| ((b.0 + b.2) as i32 / 2, (b.1 + b.3) as i32 / 2);
        let (ca, cb) = (c(a), c(b));
        assert!((ca.0 - cb.0).abs() <= 3 && (ca.1 - cb.1).abs() <= 3, "真ん中が動いた ({ca:?} → {cb:?})");
    }


    fn on_white(child: Element, w: f32, h: f32) -> Rendered {
        render(&div().w(Px(w)).h(Px(h)).bg(Color::WHITE).child(child), Sheet::px(w, h)).expect("描けなかった")
    }

    /// `path()` の塗り: 三角形の中は塗られ、外は地のまま。
    #[test]
    fn a_path_fill_paints_inside_its_outline() {
        gpu_or_skip!();
        let tri = path()
            .move_to(10.0, 10.0)
            .line_to(90.0, 10.0)
            .line_to(50.0, 90.0)
            .close_path()
            .fill(Color::from_hex("#ff0000"))
            .w(Px(100.0))
            .h(Px(100.0));
        let out = on_white(tri, 100.0, 100.0);
        assert!(is_red(out.pixel(50, 40).unwrap()), "中が塗られていない");
        assert_eq!(out.pixel(12, 80).unwrap()[..3], [255, 255, 255], "外が塗られている");
    }

    /// 斜めの縁は滑らか (中間の色の画素がある)。縁に細い線を重ねて ぎざぎざ を消している。
    #[test]
    fn a_path_fill_has_smooth_edges() {
        gpu_or_skip!();
        let tri = path()
            .move_to(0.0, 0.0)
            .line_to(100.0, 37.0)
            .line_to(0.0, 100.0)
            .close_path()
            .fill(Color::BLACK)
            .w(Px(100.0))
            .h(Px(100.0));
        let out = on_white(tri, 100.0, 100.0);
        // 上の斜めの縁 (y = 0.37 x) を横切る列で、中間の明るさの画素を数える。
        let mid = (5..95)
            .filter(|&x| {
                let y = (x as f32 * 0.37).round() as u32;
                (y.saturating_sub(2)..y + 3).any(|yy| (5..250).contains(&out.pixel(x, yy).unwrap()[0]))
            })
            .count();
        // 縁に線を重ねないと 0 列 (塗りの三角形だけでは中間の色が出ない)。
        assert!(mid > 50, "縁がぎざぎざ (中間の画素がある列 {mid}/90)");
    }

    /// 塗りの規則。同じ向きの四角を入れ子にすると、非ゼロでは穴が埋まり、偶奇では穴が空く。
    #[test]
    fn fill_rules_differ_on_nested_outlines() {
        gpu_or_skip!();
        let d = "M10 10 H90 V90 H10 Z M30 30 H70 V70 H30 Z";
        let shot = |even_odd: bool| {
            let p = path().svg_path(d).fill(Color::from_hex("#ff0000")).w(Px(100.0)).h(Px(100.0));
            on_white(if even_odd { p.fill_even_odd() } else { p }, 100.0, 100.0)
        };
        assert!(is_red(shot(false).pixel(50, 50).unwrap()), "非ゼロで穴が空いている");
        assert_eq!(shot(true).pixel(50, 50).unwrap()[..3], [255, 255, 255], "偶奇で穴が空いていない");
        assert!(is_red(shot(true).pixel(20, 50).unwrap()), "偶奇で外側が塗られていない");
    }

    /// `view_box` はパスの座標系を箱いっぱいに引き伸ばす。10×10 の三角形を 100×100 の箱に。
    #[test]
    fn view_box_stretches_the_path_to_the_box() {
        gpu_or_skip!();
        let tri = path()
            .svg_path("M0 0 L10 0 L10 10 Z")
            .view_box(0.0, 0.0, 10.0, 10.0)
            .fill(Color::from_hex("#ff0000"))
            .w(Px(100.0))
            .h(Px(100.0));
        let out = on_white(tri, 100.0, 100.0);
        assert!(is_red(out.pixel(80, 20).unwrap()), "右上が塗られていない");
        assert_eq!(out.pixel(20, 80).unwrap()[..3], [255, 255, 255], "左下が塗られている");
    }

    /// 線は `trim` で途中まで、`dash` で点線になる。
    #[test]
    fn strokes_trim_and_dash() {
        gpu_or_skip!();
        let line = || path().move_to(0.0, 10.0).line_to(100.0, 10.0).w(Px(100.0)).h(Px(20.0));
        let ink = |o: &Rendered, x: u32| o.pixel(x, 10).unwrap()[0] < 100;
        let half = on_white(line().stroke(Color::BLACK, 4.0).trim(0.0, 0.5), 100.0, 20.0);
        assert!(ink(&half, 25) && !ink(&half, 75), "途中までになっていない");
        let dashed = on_white(line().stroke(Color::BLACK, 4.0).dash(10.0, 10.0), 100.0, 20.0);
        assert!(ink(&dashed, 5) && !ink(&dashed, 15) && ink(&dashed, 25), "点線になっていない");
    }



    /// `.zoom(k)` は描いた絵を中心まわりに `k` 倍する。2 倍なら、元は箱の外だった左端も赤い。
    #[test]
    fn zoom_enlarges_the_picture() {
        gpu_or_skip!();
        let out = render(&centered(halves().zoom(2.0)), Sheet::px(200.0, 200.0)).expect("描けなかった");
        assert!(is_red(out.pixel(15, 100).unwrap()), "左端が赤でない: {:?}", out.pixel(15, 100));
        assert!(is_blue(out.pixel(185, 100).unwrap()), "右端が青でない: {:?}", out.pixel(185, 100));
    }

    /// 少しずつ寄せた文字の、墨の重心 (縦) の 1 段ごとの動き。
    fn zoom_steps(zoomed: bool) -> Vec<f32> {
        // `zoomed == false` は `.scaled` で同じことをする (比べるとき用)。
        let centroid = |k: f32| {
            let col = div()
                .w(Px(200.0))
                .h(Px(300.0))
                .child(text("あ\nい\nう").font_size(40.0).line_height(1.1).color(Color::BLACK));
            let col = if zoomed { col.zoom(k) } else { col.scaled(k) };
            let out = render(&div().w(Px(200.0)).h(Px(300.0)).bg(Color::WHITE).child(col), Sheet::px(200.0, 300.0))
                .expect("描けなかった");
            let (mut sy, mut n) = (0.0f64, 0.0f64);
            for y in 0..out.height {
                for x in 0..out.width {
                    // 光の量で重み付けする (sRGB の値のままだと、細い線をなめらかに
                    // 伸ばしたときに重心がぶれる)。
                    let c = out.pixel(x, y).unwrap()[0] as f64 / 255.0;
                    let lin = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
                    let v = 1.0 - lin;
                    sy += y as f64 * v;
                    n += v;
                }
            }
            (sy / n) as f32
        };
        let c: Vec<f32> = (0..16).map(|i| centroid(1.0 + i as f32 * 0.002)).collect();
        c.windows(2).map(|w| w[1] - w[0]).collect()
    }

    /// `.zoom` でゆっくり寄せた文字は揺れない: 1 段ごとの動きがほぼ一定。`.scaled` は字を
    /// 描き直すので、画素の刻みで 1px 前後跳ねる (方丈記の作例で見えた揺れ)。
    #[test]
    fn zooming_text_is_smooth() {
        gpu_or_skip!();
        let spread = |d: &[f32]| {
            let mean = d.iter().sum::<f32>() / d.len() as f32;
            d.iter().map(|v| (v - mean).abs()).fold(0.0, f32::max)
        };
        let zoom = spread(&zoom_steps(true));
        assert!(zoom < 0.08, "zoom で揺れている (平均からの最大のずれ {zoom:.3}px)");
    }


    /// 縦書きを 200×200 の白地に描く (字は 40px、列の送りは 64px)。
    fn vertical_shot(t: Element) -> Rendered {
        let view = div()
            .w(Px(200.0))
            .h(Px(200.0))
            .bg(Color::WHITE)
            .flex_row()
            .justify_end()
            .items_start()
            .child(t.font_size(40.0).color(Color::BLACK));
        render(&view, Sheet::px(200.0, 200.0)).expect("描けなかった")
    }

    /// 矩形の中の墨の量と重心 (x, y)。
    fn ink(out: &Rendered, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> (f32, f32, f32) {
        let (mut n, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32);
        for y in ys {
            for x in xs.clone() {
                let v = (255 - out.pixel(x, y).unwrap()[0]) as f32;
                n += v;
                sx += x as f32 * v;
                sy += y as f32 * v;
            }
        }
        (n, sx / n.max(1.0), sy / n.max(1.0))
    }

    /// 縦書き: 字は上から下、列は右から左。右の列は 160..200、次の列は 96..136。
    #[test]
    fn vertical_text_runs_down_then_leftward() {
        gpu_or_skip!();
        let out = vertical_shot(text("あい\nう").vertical());
        assert!(ink(&out, 160..200, 0..40).0 > 2000.0, "右の列の 1 字目が無い");
        assert!(ink(&out, 160..200, 40..80).0 > 2000.0, "右の列の 2 字目が無い");
        assert!(ink(&out, 96..136, 0..40).0 > 2000.0, "次の列が右から 2 番目に無い");
        assert!(ink(&out, 96..136, 40..80).0 < 100.0, "次の列に余計な字がある");
    }

    /// 句読点は升目の右上。横書きの形のままだと左下に落ちる。
    #[test]
    fn vertical_punctuation_sits_top_right() {
        gpu_or_skip!();
        let out = vertical_shot(text("あ、").vertical());
        let (n, x, y) = ink(&out, 160..200, 40..80);
        assert!(n > 200.0, "読点が無い");
        assert!(x > 180.0 && y < 60.0, "読点が右上に無い (重心 {x:.1}, {y:.1})");
    }

    /// 括弧は 90° 回して縦の形にする。横書きの「 は縦長 (縦の線が長い) なので、回すと
    /// 横長になる。
    #[test]
    fn vertical_brackets_turn() {
        gpu_or_skip!();
        let out = vertical_shot(text("「").vertical());
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..60 {
            for x in 140..200 {
                if out.pixel(x, y).unwrap()[0] < 128 {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
            }
        }
        assert!(x1 >= x0, "括弧が無い");
        let (w, h) = (x1 - x0, y1 - y0);
        assert!(w > h, "括弧が縦の形になっていない ({w}×{h})");
    }

    /// 高さを決めると、収まらない字は次の列へ送る。80px の高さに 40px の字は 2 字まで。
    #[test]
    fn vertical_text_wraps_at_the_box_height() {
        gpu_or_skip!();
        let out = vertical_shot(text("あいう").vertical().h(Px(80.0)));
        assert!(ink(&out, 160..200, 80..120).0 < 100.0, "高さを越えて 3 字目が下に出た");
        assert!(ink(&out, 96..136, 0..40).0 > 2000.0, "3 字目が次の列に来ていない");
    }

    /// 1 字ずつの動きも縦書きで効く (字の番号は横書きと同じ)。
    #[test]
    fn per_glyph_works_on_vertical_text() {
        gpu_or_skip!();
        use sabitori_core::GlyphMotion;
        let out = vertical_shot(text("あい").vertical().per_glyph(|i, _| GlyphMotion {
            opacity: if i == 0 { 0.0 } else { 1.0 },
            ..Default::default()
        }));
        assert!(ink(&out, 160..200, 0..40).0 < 100.0, "1 字目が消えていない");
        assert!(ink(&out, 160..200, 40..80).0 > 2000.0, "2 字目まで消えた");
    }


    /// SVG の絵は、変形とグループを畳んで、指定の幅に合わせて描かれる。100×50 の絵を
    /// 幅 200 で描くと 2 倍: 赤い四角 (10,10)-(30,30) は (20,20)-(60,60) に、
    /// 平行移動したグループの青い円 (中心 70,20) は (140,40) に出る。
    #[test]
    fn svg_draws_at_the_requested_width() {
        gpu_or_skip!();
        let src = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 50">
            <rect x="10" y="10" width="20" height="20" fill="#ff0000"/>
            <g id="moved" transform="translate(50 0)"><circle cx="20" cy="20" r="10" fill="#0000ff"/></g>
        </svg>"##;
        let svg = sabitori_core::svg::Svg::parse(src).unwrap();
        let view = div().w(Px(200.0)).h(Px(100.0)).bg(Color::WHITE).child(svg.element(200.0));
        let out = render(&view, Sheet::px(200.0, 100.0)).expect("描けなかった");
        assert!(is_red(out.pixel(40, 40).unwrap()), "四角が無い: {:?}", out.pixel(40, 40));
        assert_eq!(out.pixel(70, 40).unwrap()[..3], [255, 255, 255], "四角が大きすぎる");
        assert!(is_blue(out.pixel(140, 40).unwrap()), "円が平行移動していない: {:?}", out.pixel(140, 40));
        assert_eq!(out.pixel(40, 90).unwrap()[..3], [255, 255, 255]);
    }

    /// 部品ごとに手を加えられる: id の付いたグループだけを薄くする。
    #[test]
    fn svg_parts_can_be_changed_by_id() {
        gpu_or_skip!();
        let src = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50">
            <rect x="10" y="10" width="20" height="20" fill="#ff0000"/>
            <g id="fade"><rect x="60" y="10" width="20" height="20" fill="#ff0000"/></g>
        </svg>"##;
        let svg = sabitori_core::svg::Svg::parse(src).unwrap();
        let el = svg.element_with(100.0, |part, e| if part.id == "fade" { e.opacity(0.0) } else { e });
        let out = render(&div().w(Px(100.0)).h(Px(50.0)).bg(Color::WHITE).child(el), Sheet::px(100.0, 50.0))
            .expect("描けなかった");
        assert!(is_red(out.pixel(20, 20).unwrap()), "手を加えていない方まで消えた");
        assert_eq!(out.pixel(70, 20).unwrap()[..3], [255, 255, 255], "id のグループが消えていない");
    }

    /// 同じ字を `ground` の上に `ink` で描いた画像。
    fn glyph_shot(ink: Color, ground: Option<Color>, sheet: Color, smoothing: bool) -> Rendered {
        let line = text("Allowed by auto mode 0Oil1 字").pos(4.0, 4.0).font_size(14.0).color(ink);
        let view = match ground {
            Some(g) => div().w(Px(240.0)).h(Px(24.0)).bg(g).child(line),
            None => div().w(Px(240.0)).h(Px(24.0)).child(line),
        };
        render_with(&view, Sheet::px(240.0, 24.0).background(sheet), smoothing).expect("描けなかった")
    }

    /// **字の縁は sRGB の値のまま地と混ぜた濃さになる** (#165)。CoreText などの普通の
    /// 描き方と同じで、黒地の白い字と白地の黒い字は**ちょうど裏返し**になる (どの
    /// 画素でも 2 つを足すと 255)。以前は縁を光の量で混ぜた上に明るい字の縁を持ち
    /// 上げていたので、黒地の白い字は縁が太ってにじみ、白地の黒い字は縁が薄くやせた。
    ///
    /// 文字の滑らか表示 (macOS の既定) では太らせる量が字の色で違うので裏返しに
    /// ならない。ここは混ぜ方だけを見るので切って描く。
    #[test]
    fn glyph_edges_blend_like_srgb_values_on_any_ground() {
        gpu_or_skip!();
        let on_black = glyph_shot(Color::WHITE, Some(Color::BLACK), Color::BLACK, false);
        let on_white = glyph_shot(Color::BLACK, Some(Color::WHITE), Color::WHITE, false);
        // 灰色の字を暗い灰色の地に: 縁の値は地と字の値の間を、覆い率の割合で取る。
        let (ground, ink) = (0x20_u8, 0xa0_u8);
        let gray = glyph_shot(
            Color::from_srgb8(ink, ink, ink, 255),
            Some(Color::from_srgb8(ground, ground, ground, 255)),
            Color::BLACK,
            false,
        );
        let mut edges = 0;
        for y in 0..on_black.height {
            for x in 0..on_black.width {
                let w = on_black.pixel(x, y).unwrap()[1] as i32;
                let b = on_white.pixel(x, y).unwrap()[1] as i32;
                assert!((w + b - 255).abs() <= 3, "({x}, {y}) 黒地の白 {w} と白地の黒 {b} が裏返しでない");
                let want = ground as f32 + w as f32 / 255.0 * (ink - ground) as f32;
                let got = gray.pixel(x, y).unwrap()[1] as f32;
                assert!((got - want).abs() <= 3.0, "({x}, {y}) 灰色の字の縁 {got} (期待 {want})");
                if (40..215).contains(&w) {
                    edges += 1;
                }
            }
        }
        assert!(edges > 100, "前提: 縁の画素がある ({edges})");
    }

    /// **文字の滑らか表示では、字を Mac と同じだけ太らせる** (macOS の既定)。太らせる
    /// 量は字の色で決まり、明るい字ほど太い — 黒地の白い字は、白地の黒い字より濃く
    /// なる。切ったときの 2 つは同じ濃さ (裏返し、上のテスト)。
    #[test]
    fn light_text_is_thickened_more_than_dark_text() {
        gpu_or_skip!();
        let ink = |smoothing: bool| {
            let on_black = glyph_shot(Color::WHITE, Some(Color::BLACK), Color::BLACK, smoothing);
            let on_white = glyph_shot(Color::BLACK, Some(Color::WHITE), Color::WHITE, smoothing);
            let (mut white, mut black) = (0.0, 0.0);
            for y in 0..on_black.height {
                for x in 0..on_black.width {
                    white += f32::from(on_black.pixel(x, y).unwrap()[1]) / 255.0;
                    black += 1.0 - f32::from(on_white.pixel(x, y).unwrap()[1]) / 255.0;
                }
            }
            (white, black)
        };
        let (white, black) = ink(false);
        let (thick_white, thick_black) = ink(true);
        assert!(thick_black > black * 1.05, "黒い字も太る ({black} → {thick_black})");
        assert!(thick_white > thick_black * 1.1, "白い字の方が太る (白 {thick_white} / 黒 {thick_black})");
        assert!((white - black).abs() < white * 0.02, "太らせなければ同じ濃さ (白 {white} / 黒 {black})");
    }

    /// 地の分からない明るい字は、暗い地の上とみなす (背景を持つ祖先が無い字)。
    #[test]
    fn light_text_on_an_unknown_ground_is_drawn_as_on_a_dark_one() {
        gpu_or_skip!();
        let known = glyph_shot(Color::WHITE, Some(Color::BLACK), Color::BLACK, true);
        let unknown = glyph_shot(Color::WHITE, None, Color::BLACK, true);
        for y in 0..known.height {
            for x in 0..known.width {
                let (k, u) = (known.pixel(x, y).unwrap()[1] as i32, unknown.pixel(x, y).unwrap()[1] as i32);
                assert!((k - u).abs() <= 2, "({x}, {y}) 地が分かる {k} / 分からない {u}");
            }
        }
    }

    /// **字は物理画素の上に置く** (#165)。レイアウトは整数に丸めてあっても、スクロールの
    /// 端数や `translate` はその後に足されるので、字の左上が画素の途中に来る。そのまま
    /// 置くとアトラスが線形補間で読まれて字がにじむ (格子は #103 で丸めていた)。
    #[test]
    fn text_glyphs_land_on_whole_device_pixels() {
        gpu_or_skip!();
        let mut tr = text_renderer().unwrap();
        let typo = sabitori_core::Typography::default();
        for scale in [1.0_f32, 2.0, 1.25] {
            tr.set_scale_factor(scale);
            let on_pixels = |gs: &[sabitori_text::GlyphInstance], what: &str| {
                assert!(!gs.is_empty(), "{what}: 字が無い");
                for g in gs.iter().filter(|g| g.rotation == 0.0) {
                    for v in g.position {
                        let px = v * scale;
                        assert!((px - px.round()).abs() < 1e-3, "{what} (倍率 {scale}): 画素の途中 {px}");
                    }
                }
            };
            // 2 回目はシェーピングのキャッシュから (組んだときと違う端数の位置へ)。
            for (x, y) in [(10.3, 5.7), (20.55, 7.1)] {
                let white = Color::WHITE;
                let gs = tr.prepare_text_spans("Allowed 字", x, y, 14.0, white, &[], None, false, false, None, None, typo);
                on_pixels(&gs, "横書き");
                let (gs, _) =
                    tr.prepare_text_with_hits_spans("Allowed 字", x, y, 14.0, white, &[], None, false, false, None, None, typo);
                on_pixels(&gs, "当たり付き");
                let (gs, _) = tr.prepare_vertical("縦書き、ゃ", x, y, 40.0, 200.0, 14.0, white, &[], false, None, typo);
                on_pixels(&gs, "縦書き");
            }
        }
    }

    /// 格子のセルが自分の地の色を持てば、字の縁はその色の上として描く。持たないセルは
    /// 要素の地を後から入れる (`fill_backdrop`)。
    #[test]
    fn grid_glyphs_take_their_cells_background_as_ground() {
        gpu_or_skip!();
        use sabitori_core::{CellFlags, CellGrid};
        let mut tr = text_renderer().unwrap();
        let red = Color::from_hex("#ff0000");
        let mut g = CellGrid::new(4, 1, Color::WHITE);
        g.put_str(0, 0, "a", Color::WHITE, Some(red), CellFlags::NONE);
        g.put_str(1, 0, "b", Color::WHITE, None, CellFlags::NONE);
        let mut gs = prep(&mut tr, &g, 0.0, None);
        assert_eq!(gs.len(), 2);
        assert_eq!(gs[0].backdrop, red.to_array());
        assert_eq!(gs[1].backdrop[3], 0.0, "地の色が無いセルは分からないまま");
        sabitori_text::fill_backdrop(&mut gs, Some(Color::BLACK));
        assert_eq!(gs[0].backdrop, red.to_array(), "セルの地は上書きしない");
        assert_eq!(gs[1].backdrop, Color::BLACK.to_array());
    }

    /// **線・パス・アークの縁のぼかしは、倍率によらず約 1 物理 px。** 箱の縁
    /// (`rect.wgsl`) や文字と同じ。
    ///
    /// 以前は縁のぼかしを論理 px で ±0.75 と決めていたので、倍率 2.125 (Galaxy Tab S8)
    /// では縁ごとに約 3 物理 px ぼけていた。太さ 2 の線 (約 4 物理 px) は、色が出きる
    /// 芯が真ん中の 1px しかなく (縦に切ると 245, 188, 87, 0, 49, 165, 234)、帯の
    /// アイコンが文字より眠く見えた。不透明な塗りも、縁に重ねる細い線 (`bridge.rs` の
    /// PathFill) で同じようにぼけていた。
    #[test]
    fn stroke_edges_are_about_one_device_pixel_at_any_scale() {
        gpu_or_skip!();
        use sabitori_core::element::{arc, polyline};
        let black = Color::from_hex("#000000");
        let scale = 2.125;
        let sheet = Sheet::px(48.0, 48.0).dpi(96.0 * scale);
        // 白地に黒なので、赤の値で濃さが分かる。
        let red = |out: &Rendered, pts: Vec<(u32, u32)>| -> Vec<u8> {
            pts.into_iter().map(|(x, y)| out.pixel(x, y).unwrap()[0]).collect()
        };
        let soft = |v: &[u8]| v.iter().filter(|&&v| (6..=249).contains(&v)).count();
        let solid = |v: &[u8]| v.iter().filter(|&&v| v <= 5).count();
        let mid = (24.0 * scale) as u32;
        let down = |out: &Rendered| red(out, (0..out.height).map(|y| (mid, y)).collect());
        let across = |out: &Rendered| red(out, (0..out.width).map(|x| (x, mid)).collect());
        let on_white = |e: Element| div().w(Px(48.0)).h(Px(48.0)).bg(Color::WHITE).child(e.w(Px(48.0)).h(Px(48.0)));

        // 横の線を縦に切る。縁は上下 2 か所で、1 か所 2 画素まで。芯は 2 画素以上。
        let out = render(
            &on_white(polyline().points(vec![(4.0, 24.3), (44.0, 24.3)]).stroke_width(2.0).stroke_color(black)),
            sheet,
        )
        .expect("描けなかった");
        let v = down(&out);
        assert!(soft(&v) <= 4 && solid(&v) >= 2, "polyline の縁がぼけている (倍率 {scale}): {v:?}");

        // パスの線 (アイコンの描き方: 24 の箱に太さ 1 = 画面で 2)。
        let out = render(
            &on_white(path().view_box(0.0, 0.0, 24.0, 24.0).svg_path("M 2 12.15 L 22 12.15").stroke(black, 1.0)),
            sheet,
        )
        .expect("描けなかった");
        let v = down(&out);
        assert!(soft(&v) <= 4 && solid(&v) >= 2, "path の線の縁がぼけている (倍率 {scale}): {v:?}");

        // 不透明な塗りの縁を横に切る。左右 2 か所で、1 か所 1 画素まで。
        let out = render(&on_white(path().svg_path("M 8.3 8 L 40.3 8 L 40.3 40 L 8.3 40 Z").fill(black)), sheet)
            .expect("描けなかった");
        let v = across(&out);
        assert!(soft(&v) <= 2, "塗りの縁がぼけている (倍率 {scale}): {v:?}");
        // 締めても、斜めの縁は階段にならない (`a_path_fill_has_smooth_edges` の倍率 2.125 版)。
        let out = render(&on_white(path().svg_path("M 0 0 L 48 17.76 L 0 48 Z").fill(black)), sheet)
            .expect("描けなかった");
        let cols = 5..out.width - 5;
        let total = cols.len();
        let smooth = cols
            .filter(|&x| {
                let y = (x as f32 * 0.37).round() as u32;
                (y.saturating_sub(2)..y + 3).any(|yy| (6..=249).contains(&out.pixel(x, yy).unwrap()[0]))
            })
            .count();
        assert!(smooth * 10 >= total * 6, "斜めの塗りの縁がぎざぎざ (中間の画素がある列 {smooth}/{total})");

        // アーク (進み具合の輪) を横に切る。外と内の縁が左右で 4 か所、1 か所 2 画素まで。
        let out = render(
            &on_white(
                arc().arc_thickness(6.0).arc_sweep(0.0, std::f32::consts::TAU).arc_value(1.0).arc_colors(black, black),
            ),
            sheet,
        )
        .expect("描けなかった");
        let v = across(&out);
        assert!(soft(&v) <= 8, "アークの縁がぼけている (倍率 {scale}): {v:?}");
    }
}
